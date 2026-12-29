const test = require('node:test')
const assert = require('node:assert/strict')
const check = require('./apple-result.cjs')

const capacity = {
  annotation_level: 'failure',
  message: 'The job was not acquired by Runner of type hosted even after multiple attempts'
}
const missed = { conclusion: 'cancelled', runner_id: 0, steps: [] }
const passed = { conclusion: 'success' }

async function run(first, second = passed, errors = [capacity], conclusion = 'failure') {
  let failed = false
  let warnings = 0
  const jobs = [{ name: 'iOS', ...first }, { name: 'macOS', ...second }]
  const github = {
    rest: {
      actions: {
        getWorkflowRun: async () => ({ data: { status: 'completed', conclusion } }),
        listJobsForWorkflowRunAttempt: () => jobs
      },
      checks: { listAnnotations: () => errors }
    },
    paginate: method => method()
  }
  const core = {
    info() {},
    warning() { warnings++ },
    setFailed() { failed = true },
    summary: { addRaw: () => ({ write() {} }) }
  }
  await check({ github, core, context: {} })
  return { failed, warnings }
}

test('successful builds and isolated capacity misses pass', async () => {
  assert.deepEqual(await run(passed, passed, [], 'success'), { failed: false, warnings: 0 })
  assert.deepEqual(await run(missed), { failed: false, warnings: 1 })
  assert.deepEqual(await run(missed, missed), { failed: false, warnings: 2 })
})

test('other failures still block CI alongside a capacity miss', async () => {
  for (const conclusion of ['failure', 'timed_out', 'skipped']) {
    assert.equal((await run(missed, { conclusion })).failed, true)
  }
  assert.equal((await run(missed, missed, [capacity], 'cancelled')).failed, true)
  assert.equal((await run({ ...missed, runner_id: 1 })).failed, true)
  assert.equal((await run({ ...missed, steps: [{}] })).failed, true)
})

test('missing, unrelated and mixed annotations fail closed', async () => {
  const other = { ...capacity, message: 'Cancelled by user' }
  for (const errors of [[], [other], [capacity, other]]) {
    assert.equal((await run(missed, passed, errors)).failed, true)
  }
})
