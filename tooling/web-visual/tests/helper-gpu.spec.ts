import type { WebSocketRoute } from '@playwright/test'
import { STORAGE_PREFIX } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { serveCommunity } from './helpers/community'
import {
  type FakeGpuOutcome,
  fakeGpuUse,
  installFakeGpuWorker,
  stubWebGpu,
} from './helpers/fake-gpu'
import { expect, type Page, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

// Rare enough to stay under the guild's match limit, which ends a packet early.
const queryJson = JSON.stringify({
  max_depth: 4,
  requirements: [
    { kind: 'ring', item: 'ring_wealth', upgrade: { at_least: 2 } },
  ],
})
const SIZE = 6_000
const JOBS = 3
const TOKEN = 'b'.repeat(32)

interface Work {
  /** Every tested seed up to here, without a gap. */
  tested: number
  matches: { value: number; selectedTrinket: string | null }[]
  failed: boolean
}

/** A host that hands out one lease or packet after another. */
function host(send: (job: number, start: number, end: number) => void) {
  const work: Work = { tested: 0, matches: [], failed: false }
  let job = 0
  const next = () => {
    if (job < JOBS) send(++job, work.tested, work.tested + SIZE)
  }
  const report = (message: { from: number; to: number } & Work) => {
    if (message.from !== work.tested) work.failed = true
    work.tested = message.to
    work.matches.push(...message.matches)
    if (work.tested === job * SIZE) next()
  }
  return { work, next, report }
}

async function helpRoom(page: Page): Promise<Work> {
  let socket: WebSocketRoute | undefined
  const room = host((job, startSeed, endSeedExclusive) =>
    socket?.send(
      JSON.stringify({
        type: 'scan',
        job: -job,
        slot: 0,
        range: { startSeed, endSeedExclusive },
        queryJson,
      })
    )
  )
  await page.routeWebSocket('**/cluster/socket*', (opened) => {
    socket = opened
    opened.onMessage((raw) => {
      if (raw === 'ping') return opened.send('pong')
      const message = JSON.parse(String(raw))
      if (message.type === 'progress') room.report(message)
      if (message.type === 'failed') room.work.failed = true
      if (message.type !== 'hello') return
      const peer = { ...message.device, id: 'me', workers: 1 }
      opened.send(
        JSON.stringify({
          type: 'paired',
          token: TOKEN,
          peer: { ...peer, online: true, enabled: true },
        })
      )
      room.next()
    })
  })
  await page.goto(`/join?room=${'w'.repeat(24)}#join=${TOKEN}`)
  await page.getByRole('button', { name: /Join cluster|Start helping/ }).click()
  return room.work
}

async function volunteer(page: Page): Promise<Work> {
  let socket: WebSocketRoute | undefined
  const guild = host((leaseId, startSeed, endSeedExclusive) =>
    socket?.send(
      JSON.stringify({
        type: 'work',
        jobId: 'job',
        leaseId,
        startSeed,
        endSeedExclusive,
        queryJson,
      })
    )
  )
  await serveCommunity(page)
  await page.route('**/cluster/pool/status', (route) =>
    route.fulfill({ json: { volunteers: 1, searches: 1 } })
  )
  await page.routeWebSocket('**/cluster/pool', (opened) => {
    socket = opened
    opened.onMessage((raw) => {
      if (raw === 'ping') return
      const message = JSON.parse(String(raw))
      if (message.type === 'done') guild.report(message)
      if (message.type === 'failed') guild.work.failed = true
      if (message.type === 'volunteer') guild.next()
    })
  })
  await page.goto('/community')
  await page.getByRole('button', { name: 'Volunteer' }).click()
  await page
    .getByRole('combobox', { name: 'Volunteer workers' })
    .selectOption('1')
  await page.getByRole('button', { name: 'Start volunteering' }).click()
  return guild.work
}

async function help(
  page: Page,
  start: (page: Page) => Promise<Work>,
  outcome?: FakeGpuOutcome
) {
  await stubWebGpu(page, true)
  await installFakeGpuWorker(page, [outcome ?? 'active'])
  await page.addInitScript(
    ([key, value]) => localStorage.setItem(key as string, value as string),
    [`${STORAGE_PREFIX}gpu`, outcome ? 'on' : 'off']
  )
  const work = await start(page)
  await expect.poll(() => work.tested).toBe(JOBS * SIZE)
  expect(work.failed).toBe(false)
  const use = await fakeGpuUse(page)
  await page.getByRole('button', { name: /^Stop/ }).click()
  await expect.poll(async () => (await fakeGpuUse(page)).running).toBe(0)
  return { matches: work.matches, use }
}

for (const [name, start] of [
  ['a room helper', helpRoom],
  ['a Seed Guild volunteer', volunteer],
] as const)
  test(`${name} finds the same seeds with the GPU, without it and after losing it`, async ({
    browser,
  }) => {
    const run = async (outcome?: FakeGpuOutcome) => {
      const page = await browser.newPage()
      const errors = collectBrowserErrors(page)
      const result = await help(page, start, outcome)
      expectNoBrowserErrors(errors)
      await page.close()
      return result
    }
    const [cpu, gpu, lost] = await Promise.all([
      run(),
      run('active'),
      run('deviceLost'),
    ])
    expect(cpu.matches.length).toBeGreaterThan(0)
    expect(cpu.use).toEqual({ setups: 0, windows: 0, running: 0 })
    // One setup serves every lease.
    expect(gpu.use.setups).toBe(1)
    expect(gpu.use.windows).toBeGreaterThanOrEqual(JOBS - 1)
    expect(gpu.matches).toEqual(cpu.matches)
    expect(lost.use).toEqual({ setups: 1, windows: 1, running: 0 })
    expect(lost.matches).toEqual(cpu.matches)
  })
