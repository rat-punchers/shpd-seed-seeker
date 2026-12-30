import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { resolve } from 'node:path'
import { createInterface } from 'node:readline'
import type { Page } from './test'

const root = resolve(import.meta.dirname, '../../../..')

export async function withCluster(run: (url: string) => Promise<void>) {
  const host = spawn(
    'bun',
    ['web/scripts/cluster/host.ts', '--host', '127.0.0.1', '--port', '0'],
    {
      cwd: root,
      stdio: ['ignore', 'pipe', 'inherit'],
    }
  )
  const closed = once(host, 'exit')
  try {
    for await (const line of createInterface({ input: host.stdout })) {
      if (line.startsWith('http://127.0.0.1:') && line.includes('#host='))
        return await run(line)
    }
    throw new Error('Cluster host exited before startup')
  } finally {
    host.kill()
    await closed
  }
}

export async function openPrivateLink(page: Page, link: string) {
  try {
    await page.goto(link)
  } catch (error) {
    throw new Error(String(error).replaceAll(link, '[private cluster link]'))
  }
}
