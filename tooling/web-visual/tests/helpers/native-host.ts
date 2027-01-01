import { type ChildProcess, spawn } from 'node:child_process'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { expect, type Page } from '@playwright/test'
import { itemPicker } from './item-picker'

export interface HostProc {
  child: ChildProcess
  ended: Promise<unknown[]>
  link: string
  origin: string
}

/** Spawns `seed-seeker serve --local --port 0` and resolves its private link. */
export async function spawnNativeHost(
  cli: string,
  workers: number,
  env?: NodeJS.ProcessEnv
): Promise<HostProc> {
  const args = [
    'serve',
    '--local',
    '--port',
    '0',
    '--workers',
    String(workers),
    '--no-gpu',
  ]
  const child = spawn(cli, args, {
    env: env ? { ...process.env, ...env } : process.env,
  })
  const ended = once(child, 'exit')
  let link = ''
  createInterface({ input: child.stderr }).on('line', (line) => {
    if (line.includes('http://')) link = line.slice(line.indexOf('http://'))
  })
  await expect.poll(() => Boolean(link)).toBe(true)
  return { child, ended, link, origin: new URL(link).origin }
}

/** Records forbidden search/GPU WASM requests and native level-map API hits. */
export function trackNativeRequests(page: Page) {
  const wasm: string[] = []
  const mapApi = { levelMap: 0, assets: 0 }
  page.on('request', (req) => {
    const url = req.url()
    if (/seedfinder(_gpu)?_bg\.wasm/.test(url)) wasm.push(url)
    if (url.includes('/api/level-map-asset/')) mapApi.assets++
    else if (url.includes('/api/level-map')) mapApi.levelMap++
  })
  return { wasm, mapApi }
}

/** Switches Find to Simple view if needed and quick-adds one item row. */
export async function addSimpleItem(page: Page, query: string): Promise<void> {
  const simple = page.getByRole('tab', { name: 'Simple' })
  if ((await simple.getAttribute('aria-selected')) !== 'true')
    await simple.click()
  const search = page.getByLabel('Search all items')
  await search.fill(query)
  await search.press('Enter')
  await expect(itemPicker(page, 1)).toBeVisible()
}

/** Pauses an active search if it has not already completed. */
export async function pauseIfRunning(page: Page): Promise<void> {
  const pause = page.getByRole('button', { name: 'Pause search', exact: true })
  if (await pause.isVisible()) {
    await pause.evaluate((btn) => {
      if (btn instanceof HTMLButtonElement && !btn.disabled) btn.click()
    })
  }
  await expect(page.getByText(/^(Paused|Completed)$/)).toBeVisible()
}
