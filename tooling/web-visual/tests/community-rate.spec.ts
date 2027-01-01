import type { WebSocketRoute } from '@playwright/test'
import { loadPreset } from './helpers/advanced'
import { openApp } from './helpers/app'
import { expect, test } from './helpers/test'

test('Find shows only helpers contributing to this search and expires silent boosts', async ({
  page,
}) => {
  let pool: WebSocketRoute | undefined
  await page.clock.install()
  await page.route('**/cluster/pool/challenge', (route) =>
    route.fulfill({ json: { challenge: 'test', bits: 1 } })
  )
  await page.routeWebSocket('**/cluster/pool', (socket) => {
    socket.onMessage((raw) => {
      if (raw === 'ping' || JSON.parse(String(raw)).type !== 'submit') return
      socket.send(
        JSON.stringify({ type: 'accepted', jobId: 'search', volunteers: 12 })
      )
      pool = socket
    })
  })
  await openApp(page, { 'community-boost': '1', workers: '1' })
  await page.emulateMedia({ colorScheme: 'dark' })
  await loadPreset(page, 'Blood Berserker')
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  const stats = page.locator('.run-stats')
  await expect(stats).toBeVisible()
  await page.clock.fastForward(21_000)
  await expect.poll(() => !!pool).toBe(true)
  await expect(stats).not.toContainText('helper')
  const report = (helpers: number) =>
    pool?.send(
      JSON.stringify({
        type: 'batch',
        jobId: 'search',
        leaseId: helpers,
        tested: 210_000,
        helpers,
        rate: 7000,
        matches: [],
      })
    )
  await page.clock.fastForward(30_000)
  report(1)
  await expect(stats).toContainText('1 helper')
  await expect(stats).toContainText(/Community 6\.\d+K\/s|Community 7K\/s/)
  for (const width of [390, 320, 1440]) {
    await page.setViewportSize({ width, height: 850 })
    await expect(stats).toBeVisible()
    // The first read after a resize can land before the layout settles.
    await expect
      .poll(() => stats.evaluate((el) => el.scrollWidth <= el.clientWidth))
      .toBe(true)
  }
  await page.clock.fastForward(30_000)
  report(2)
  await expect(stats).toContainText('2 helpers')
  await page.clock.fastForward(120_000)
  await expect(stats).not.toContainText('helper')
  await expect(stats).not.toContainText('Community')
})
