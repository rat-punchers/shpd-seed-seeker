import type { WebSocketRoute } from '@playwright/test'
import { loadPreset } from './helpers/advanced'
import { openApp } from './helpers/app'
import { serveCommunity } from './helpers/community'
import { expect, test } from './helpers/test'

test('Seed Guild volunteers help a room only while it is listed', async ({
  page,
}) => {
  let pool: WebSocketRoute | undefined
  const requests: string[] = []
  const cards: Array<{ guild?: number; tested: number }> = []
  await page.clock.install()
  await serveCommunity(page)
  await page.route('**/cluster/rooms', (route) =>
    route.fulfill({
      json: { room: 'w'.repeat(24), token: 't'.repeat(32), engine: 'wasm' },
    })
  )
  await page.routeWebSocket('**/cluster/socket*', (socket) => {
    let listed = false
    socket.onMessage((data) => {
      if (data === 'ping') return socket.send('pong')
      const msg = JSON.parse(String(data))
      if (msg.type === 'hello')
        socket.send(JSON.stringify({ type: 'roster', peers: [] }))
      if (msg.type !== 'community') return
      if (msg.summary) return void cards.push(msg.summary)
      listed = msg.listed ?? listed
      socket.send(
        JSON.stringify({
          type: 'community',
          listed,
          title: msg.title ?? 'Blood hunt',
          invite: msg.enabled ? { token: 'b'.repeat(32) } : null,
        })
      )
    })
  })
  await page.route('**/cluster/pool/challenge', (route) =>
    route.fulfill({ json: { challenge: 'test', bits: 1 } })
  )
  await page.routeWebSocket('**/cluster/pool', (socket) => {
    socket.onMessage((raw) => {
      if (raw === 'ping') return
      const { type } = JSON.parse(String(raw))
      requests.push(type)
      if (type !== 'submit') return
      socket.send(
        JSON.stringify({ type: 'accepted', jobId: 'room', volunteers: 2 })
      )
      pool = socket
    })
  })
  // The room drops after 20s without a pong, so let replies in between steps.
  const pass = async (seconds: number) => {
    for (let i = 0; i < seconds; i += 5) {
      await page.clock.runFor(5_000)
      await page.evaluate(() => new Promise(requestAnimationFrame))
    }
  }
  const button = (name: string) =>
    page.getByRole('button', { name, exact: true })

  await openApp(page, { workers: '1' })
  await loadPreset(page, 'Blood Berserker')
  await page.getByRole('tab', { name: 'Community' }).click()
  await button('Host a search').click()
  await button('Create private room').click()
  await expect(button('List in Community')).toBeVisible()
  await button('Choose items in Find').click()
  await button('Find seeds').click()
  const stats = page.locator('.run-stats')
  await expect(stats).toBeVisible()
  await pass(25)
  expect(requests).toEqual([])

  await page.getByRole('tab', { name: 'Community' }).click()
  await button('Your room').click()
  await button('List in Community').click()
  await expect(button('Unlist and disable link')).toBeVisible()
  await page.keyboard.press('Escape')
  await pass(25)
  await expect.poll(() => !!pool).toBe(true)
  await pass(30)
  pool?.send(
    JSON.stringify({
      type: 'batch',
      jobId: 'room',
      leaseId: 1,
      tested: 210_000,
      helpers: 2,
      rate: 7000,
      matches: [],
    })
  )
  await page.getByRole('tab', { name: 'Find' }).click()
  await expect(stats).toContainText('2 helpers')
  await pass(65)
  await expect.poll(() => cards.at(-1)?.guild).toBe(2)
  expect(cards.at(-1)?.tested).toBeGreaterThanOrEqual(210_000)

  await page.getByRole('tab', { name: 'Community' }).click()
  await button('Your room').click()
  await button('Unlist and disable link').click()
  await expect.poll(() => requests).toEqual(['submit', 'withdraw'])
})
