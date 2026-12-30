import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { writeFile } from 'node:fs/promises'
import { createInterface } from 'node:readline'
import { openPrivateLink, withCluster } from './helpers/cluster'
import { expect, test } from './helpers/test'

// Keep grants out of test artifacts, including when a run fails.
test.use({ trace: 'off', screenshot: 'off' })

test('a native controller pairs a browser helper and receives its matches', async ({
  page,
}, info) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires a native CLI build')
  const query = info.outputPath('ring.json')
  await writeFile(
    query,
    JSON.stringify({ max_depth: 1, requirements: [{ kind: 'ring' }] })
  )
  await withCluster(async (link) => {
    const controller = spawn(cli ?? '', [
      '--cluster-controller',
      '--items',
      query,
      '--workers',
      '1',
      '--seeds',
      '512',
    ])
    const ended = once(controller, 'exit')
    const seeds: string[] = []
    let invitation = ''
    let status = ''
    createInterface({ input: controller.stdout }).on('line', (code) => {
      seeds.push(code)
    })
    createInterface({ input: controller.stderr }).on('line', (line) => {
      if (line.startsWith('Invitation: ')) invitation = line.slice(12)
      else status += `\n${line}`
    })
    try {
      controller.stdin.write(`${link}\ninvite\n`)
      await expect.poll(() => Boolean(invitation)).toBe(true)
      await openPrivateLink(page, invitation)
      await page.getByLabel('Device name').fill('Pocket')
      await page.getByRole('button', { name: 'Join cluster' }).click()
      await expect.poll(() => status).toContain('Pocket · online · enabled')
      const id = status.match(/Helper (\S+) · Pocket/)?.[1]
      if (!id) throw new Error('Missing environment ID')
      controller.stdin.write(`disable ${id}\n`)
      await expect(page.getByRole('status')).toContainText('Disabled')
      controller.stdin.write(`enable ${id}\n`)
      await expect(page.getByRole('status')).toContainText('Ready')
      controller.stdin.write('start\n')
      await expect(page.getByText('256', { exact: true })).toBeVisible()
      await expect(page.getByText('35', { exact: true })).toBeVisible()
      await expect.poll(() => controller.exitCode).toBe(0)
      await expect.poll(() => seeds.length).toBe(72)
      expect(new Set(seeds).size).toBe(72)
      expect(seeds.sort()[0]).toBe('AAA-AAA-AAH')
      expect(seeds.at(-1)).toBe('AAA-AAA-ATQ')
      expect(status).toContain('512 tested · 72 matches')
    } finally {
      if (controller.exitCode === null) controller.kill('SIGKILL')
      await ended
    }
  })
})
