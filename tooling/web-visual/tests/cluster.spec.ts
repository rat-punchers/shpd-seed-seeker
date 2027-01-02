import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { STORAGE_PREFIX } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { openPrivateLink, withCluster } from './helpers/cluster'
import { closeSettings } from './helpers/settings'
import { test as base, expect, type Page } from './helpers/test'

const environments = (page: Page) =>
  page.getByRole('button', { name: /^Environments/ })
const devices = (page: Page) =>
  page.getByRole('region', { name: 'Environments', exact: true })

async function openHost(page: Page, link: string) {
  // A paused tab with two 256-seed assignments and one slot per device.
  await page.addInitScript((prefix) => {
    const key = `${prefix}results-tabs`
    if (localStorage.getItem(key)) return
    localStorage.setItem(`${prefix}gpu`, 'off')
    localStorage.setItem(`${prefix}workers`, '1')
    const query = { max_depth: 1, requirements: [{ kind: 'ring' }] }
    const search = {
      state: 'cancelled',
      query,
      queryJson: JSON.stringify(query),
      total: 512,
      segments: [[{ startSeed: 0, endSeedExclusive: 512 }]],
    }
    localStorage.setItem(
      key,
      JSON.stringify({
        version: 1,
        activeId: 1,
        nextId: 2,
        tabs: [{ id: 1, search }],
      })
    )
  }, STORAGE_PREFIX)
  await openPrivateLink(page, link)
  await expect(environments(page)).toContainText('1 ready')
  expect(new URL(page.url()).hash.length).toBe(0)
}

const test = base.extend<{ phone: Page }>({
  phone: async ({ page, browser }, use) => {
    await withCluster(async (link) => {
      const errors = collectBrowserErrors(page)
      const phone = await browser.newPage({
        viewport: { width: 320, height: 568 },
        hasTouch: true,
      })
      const mobileErrors = collectBrowserErrors(phone)
      try {
        await openHost(page, link)
        await use(phone)
        expectNoBrowserErrors(errors)
        expectNoBrowserErrors(mobileErrors)
      } finally {
        await Promise.all([phone.close(), page.close()])
      }
    })
  },
})

// Pairing links and WebSocket handshakes carry temporary credentials.
test.use({ trace: 'off', screenshot: 'off' })

async function pairPhone(page: Page, phone: Page) {
  await environments(page).click()
  await devices(page).getByRole('button', { name: 'Phone or computer' }).click()
  const guide = page.getByRole('dialog', { name: 'Add a device' })
  const joinUrl = await guide
    .getByRole('textbox', { name: 'Helper join URL' })
    .inputValue()
  await expect(guide).toContainText('Waiting for a device')
  await phone.goto(joinUrl)
  await phone.getByLabel('Device name').fill('Pocket')
  await phone.getByRole('button', { name: 'Join cluster' }).click()
  await expect(phone.getByRole('status')).toContainText('Ready for searches')
  await expect(guide).toContainText('Pocket connected')
  await guide.getByRole('button', { name: 'See your devices' }).click()
  await expect(devices(page)).toContainText('2 ready')
}

test('a phone joins, supplies real matches to Find and can be disabled and removed', async ({
  page,
  phone,
}) => {
  await pairPhone(page, phone)
  await closeSettings(page)
  await page.getByRole('button', { name: 'Resume search' }).click()
  await expect(page.getByTitle('512 seeds tested')).toBeVisible()
  await expect(page.getByText('Completed', { exact: true })).toBeVisible()
  await expect(page.getByTestId('result-row').first()).toContainText(
    'AAA-AAA-AAH'
  )
  await environments(page).click()
  const pocket = devices(page).getByRole('region', { name: 'Pocket' })
  await expect(pocket).toContainText('256 tested')
  await expect(pocket).toContainText('35 matches')
  await expect(
    devices(page).getByRole('region', { name: 'This device' })
  ).toContainText('37 matches')
  const use = pocket.getByRole('switch')
  await use.click()
  await expect(phone.getByRole('status')).toContainText(
    'Disabled by controller'
  )
  await pocket.getByRole('button', { name: 'Manage Pocket' }).click()
  await devices(page).getByLabel('Device name').fill('Pocket II')
  await devices(page).getByRole('button', { name: 'Rename' }).click()
  await expect(phone.getByRole('status')).toContainText('Pocket II')
  await page.setViewportSize({ width: 320, height: 568 })
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
  ).toBeLessThanOrEqual(0)
  await devices(page).getByRole('button', { name: 'Forget…' }).click()
  await devices(page).getByRole('button', { name: 'Forget device' }).click()
  await expect(phone.getByRole('alert')).toContainText('Removed')
  await expect(devices(page)).not.toContainText('Pocket')
  // The helper's final discovery survived in the ordinary saved tab.
  await expect
    .poll(() =>
      page.evaluate((prefix) => {
        const tabs = JSON.parse(
          localStorage.getItem(`${prefix}results-tabs`) ?? '{}'
        )
        return tabs.tabs?.[0].search.matches?.at(-1)
      }, STORAGE_PREFIX)
    )
    .toEqual({ value: 510, code: 'AAA-AAA-ATQ', selectedTrinket: null })
})

test('a remote-only search shows live rate and finishes its unconfirmed range after reconnect', async ({
  page,
  phone,
}) => {
  // Lose the second assignment's progress in transit. Even a fast helper
  // can't finish the search before we inspect the live counters.
  let droppedProgress = false
  await phone.routeWebSocket('**/cluster/socket', (socket) => {
    const host = socket.connectToServer()
    if (droppedProgress) return
    socket.onMessage((data) => {
      if (typeof data === 'string' && data.startsWith('{')) {
        const report = JSON.parse(data)
        if (report.type === 'progress' && report.to > 256) {
          droppedProgress = true
          return
        }
      }
      host.send(data)
    })
  })

  await pairPhone(page, phone)
  const local = devices(page).getByRole('region', { name: 'This device' })
  const pocket = devices(page).getByRole('region', { name: 'Pocket' })
  await local.getByRole('switch').click()
  await expect(local).toContainText('Disabled')
  await closeSettings(page)
  await page.getByRole('button', { name: 'Resume search' }).click()
  await expect(page.getByTitle('256 seeds tested')).toBeVisible()
  await expect(
    page.getByRole('heading', { name: 'Matching seeds 37', exact: true })
  ).toBeVisible()
  await environments(page).click()
  await expect(pocket).toContainText('256 tested')
  await expect(pocket.getByText(/^[1-9][\d.]*[KMBT]? seeds\/s$/)).toBeVisible()
  await expect(local).not.toContainText('tested')

  await expect.poll(() => droppedProgress).toBe(true)
  await phone.reload()
  await expect(devices(page)).toContainText('Waiting for workers')
  await expect(pocket).toContainText('Offline')
  await expect(pocket.getByText('0 seeds/s', { exact: true })).toBeVisible()
  await phone.getByRole('button', { name: 'Reconnect' }).click()
  await expect(pocket).toContainText('512 tested')
  await expect(pocket).toContainText('72 matches')
  await expect(phone.getByText('256', { exact: true })).toBeVisible()
  await expect(local).not.toContainText('tested')
  await closeSettings(page)
  await expect(page.getByText('Completed', { exact: true })).toBeVisible()
  await expect(page.getByTitle('512 seeds tested')).toBeVisible()
  await expect(
    page.getByRole('heading', { name: 'Matching seeds 72', exact: true })
  ).toBeVisible()
})

test('closing the previous controller cannot roll back the new controller’s results', async ({
  page,
  context,
}) => {
  await withCluster(async (link) => {
    await openHost(page, link)
    const next = await context.newPage()
    try {
      await openHost(next, link)
      await expect(page.getByRole('alert')).toContainText('another tab')
      await next.getByRole('button', { name: 'Resume search' }).click()
      await expect(next.getByTitle('512 seeds tested')).toBeVisible()
      const saved = () =>
        next.evaluate((key) => {
          const tabs = JSON.parse(localStorage.getItem(key) ?? '{}')
          return tabs.tabs?.[0].search.tested
        }, `${STORAGE_PREFIX}results-tabs`)
      await expect.poll(saved).toBe(512)
      await page.goto('about:blank')
      expect(await saved()).toBe(512)
    } finally {
      await next.close()
    }
  })
})

// Opt in with the absolute path to a native CLI from this build. CI sets it.
const cli = process.env.SEED_SEEKER_CLUSTER_CLI
test('a native CLI contributes real matches and unpairs on Ctrl+C', async ({
  page,
}) => {
  test.skip(!cli || process.platform === 'win32', 'Requires a POSIX CLI build')
  await withCluster(async (link) => {
    await openHost(page, link)
    await environments(page).click()
    const panel = devices(page)
    await panel.getByRole('button', { name: 'Phone or computer' }).click()
    const guide = page.getByRole('dialog', { name: 'Add a device' })
    const joinUrl = await guide
      .getByRole('textbox', { name: 'Helper join URL' })
      .inputValue()
    await page.keyboard.press('Escape')
    const worker = spawn(
      cli ?? '',
      ['--cluster-worker', '--host', joinUrl, '--name', 'Native'],
      {
        stdio: ['ignore', 'ignore', 'ignore'],
      }
    )
    const ended = once(worker, 'exit')
    try {
      const native = panel.getByRole('region', { name: 'Native' })
      await expect(native).toContainText('Ready')
      await closeSettings(page)
      await page.getByRole('button', { name: 'Resume search' }).click()
      await expect(page.getByTitle('512 seeds tested')).toBeVisible()
      await expect(
        page.getByRole('heading', { name: 'Matching seeds 72', exact: true })
      ).toBeVisible()
      await environments(page).click()
      await expect(native).toContainText('256 tested')
      await expect(native).toContainText('35 matches')
      worker.kill('SIGINT')
      await expect(native).toHaveCount(0)
      expect((await ended)[0]).toBe(0)
    } finally {
      if (worker.exitCode === null) worker.kill('SIGKILL')
      await ended
    }
  })
})
