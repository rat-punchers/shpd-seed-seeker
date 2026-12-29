const { setTimeout: sleep } = require('node:timers/promises')

const unassigned = 'The job was not acquired by Runner of type hosted even after multiple attempts'

async function checkAppleRun({ github, context, core }) {
  const repo = context.repo
  const run = { ...repo, run_id: process.env.APPLE_RUN_ID }
  const { actions, checks } = github.rest
  let result
  do {
    const { data } = await actions.getWorkflowRun(run)
    result = data
    if (result.status !== 'completed') await sleep(30000)
  } while (result.status !== 'completed')

  const link = `[Apple workflow](${result.html_url})`
  core.info(result.html_url)
  const jobs = await github.paginate(actions.listJobsForWorkflowRunAttempt, {
    ...run, attempt_number: result.run_attempt
  })
  if (jobs.length !== 2 || !['iOS', 'macOS'].every(name => jobs.some(job => job.name === name))) {
    throw Error(`Unexpected Apple jobs in ${result.html_url}`)
  }

  let missed = 0
  const lines = [link, '']
  for (const job of jobs) {
    let outcome = job.conclusion
    if (outcome === 'cancelled' && job.runner_id === 0 && job.steps?.length === 0) {
      const annotations = await github.paginate(checks.listAnnotations, {
        ...repo, check_run_id: job.id
      })
      const errors = annotations.filter(a => a.annotation_level === 'failure')
      if (errors.length && errors.every(a => a.message === unassigned)) {
        missed++
        outcome = 'Skipped because GitHub could not allocate a hosted runner'
        core.warning(`${job.name} did not run. ${job.html_url}`)
      }
    }
    lines.push(`- [${job.name}](${job.html_url}) — ${outcome}`)
  }
  await core.summary.addRaw(lines.join('\n')).write()
  // GitHub reports an acquisition timeout as a failed workflow with cancelled jobs.
  const passed = jobs.filter(job => job.conclusion === 'success').length
  if (passed + missed !== 2 || result.conclusion !== (missed ? 'failure' : 'success')) {
    core.setFailed(`Apple builds did not pass. See ${result.html_url}`)
  }
}

module.exports = checkAppleRun
