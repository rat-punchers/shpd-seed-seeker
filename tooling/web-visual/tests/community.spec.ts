import {
  communityFixture,
  prepareRoomSearch,
  serveCommunity,
} from './helpers/community'
import { expect, type Page, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

const button = (page: Page, name: string | RegExp) =>
  page.getByRole('button', { name }).first()

async function fits(page: Page) {
  await expect
    .poll(() =>
      page.evaluate(() => {
        const board = document
          .querySelector('.community-board')
          ?.getBoundingClientRect()
        return (
          !!board &&
          document.documentElement.scrollWidth <= innerWidth &&
          [
            ...document.querySelectorAll('.community-panel, .community-row'),
          ].every((el) => {
            const { left, right } = el.getBoundingClientRect()
            return (
              left >= board.left &&
              right <= board.right &&
              el.scrollWidth <= el.clientWidth
            )
          })
        )
      })
    )
    .toBe(true)
}

test('centers navigation and keeps public searches and stats inside the board', async ({
  page,
}) => {
  await serveCommunity(page)
  await page.goto('/community')
  await expect(page.getByText('A fortune in the sewers')).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  for (const width of [320, 390, 640, 960, 1024, 1440]) {
    await page.setViewportSize({ width, height: 844 })
    const mobile = width < 960
    if (mobile) await button(page, /Searches/).click()
    await expect(button(page, 'Stats')).toHaveCount(mobile ? 1 : 0)
    await fits(page)
    const modes = page.getByRole('tablist', { name: 'Mode' })
    const offset = await modes.evaluate((el) => {
      const { left, right } = el.getBoundingClientRect()
      return Math.abs((left + right - innerWidth) / 2)
    })
    expect(offset).toBeLessThan(1)
    if (mobile) await button(page, 'Stats').click()
    await expect(
      page.getByRole('figure', { name: /Public search speed/ })
    ).toBeVisible()
    await expect(page.getByText('Curious Pewter Giant Piranha')).toBeVisible()
    await fits(page)
  }
  const graph = page.getByRole('slider', {
    name: 'Inspect search speed by minute',
  })
  await graph.press('ArrowLeft')
  await expect(graph).toHaveAttribute(
    'aria-valuetext',
    /02:34 PM · [0-9,]+ seeds\/sec/
  )
  await graph.press('Home')
  await expect(graph).toHaveAttribute('aria-valuetext', /No report/)
})

test('filters searches and opens shared discoveries with their challenge settings', async ({
  page,
}) => {
  await serveCommunity(page)
  await page.goto('/community')
  const filter = page.getByRole('searchbox')
  const status = page.getByRole('combobox', { name: 'Search status' })
  await status.selectOption('help')
  await expect(
    page.getByRole('list', { name: 'Public searches' }).getByRole('listitem')
  ).toHaveCount(1)
  await filter.fill('Regrowth')
  await button(page, 'Clear filters').click()
  await status.selectOption('found')
  await expect(page.getByText('A fortune in the sewers')).toHaveCount(0)
  await button(page, '2 found').click()
  const analyze = page.getByRole('link', { name: 'Analyze ABC-DEF-GHI' })
  const href = '/analyze?seed=ABC-DEF-GHI&challenge=into_darkness'
  await expect(analyze).toHaveAttribute('href', href)
  await button(page, /Found seeds/).click()
  await filter.fill('regrowth wand')
  await expect(analyze).toBeVisible()
  await filter.fill('abcdef')
  await expect(page.getByText('Blood and chains')).toHaveCount(0)
  await analyze.click()
  await expect(page).toHaveURL(href)
})

test('handles offline, older, and empty lobbies without inventing statistics', async ({
  page,
}) => {
  const path = '**/cluster/lobby?view=community'
  let mode = 'offline'
  await page.route(path, (route) => {
    if (mode === 'offline') return route.fulfill({ status: 503 })
    const old = {
      title: 'Old client',
      room: 'a'.repeat(24),
      joinToken: 'b'.repeat(32),
      helpers: 1,
      searching: true,
    }
    return route.fulfill({ json: { searches: mode === 'old' ? [old] : [] } })
  })
  await page.goto('/community')
  await expect(page.getByRole('alert')).toContainText('unavailable')
  mode = 'old'
  await button(page, 'Retry').click()
  await expect(button(page, 'Help Old client')).toBeVisible()
  await expect(page.getByText(/graph starts/)).toBeVisible()
  mode = 'empty'
  await button(page, 'Refresh community').click()
  await expect(page.getByText('No public searches right now')).toBeVisible()
  await button(page, 'Host the first search').click()
  await expect(button(page, 'Create private room')).toBeVisible()
  await page.keyboard.press('Escape')
  await button(page, 'Join by link').click()
  await page.getByLabel('Invitation link').fill('https://example.org/join')
  await button(page, 'Open link').click()
  await expect(page.getByRole('alert')).toContainText('only open links')
  await button(page, 'Scan QR').click()
  await expect(button(page, 'Scan QR from image')).toBeVisible()
})

test.describe('private helper identity', () => {
  test.use({
    viewport: { width: 320, height: 760 },
  })
  test('links devices, confirms CPU use, and allows unranked sessions', async ({
    page,
  }) => {
    const fixture = communityFixture()
    await serveCommunity(page, fixture)
    const messages: { type: string; proof?: string }[] = []
    await page.routeWebSocket('**/cluster/socket*', (socket) =>
      socket.onMessage((text) => {
        const msg = JSON.parse(String(text))
        messages.push(msg)
        if (msg.type === 'hello')
          socket.send(
            JSON.stringify({
              type: 'paired',
              token: 'a'.repeat(32),
              peer: {
                ...msg.device,
                id: 'peer',
                workers: 1,
                online: true,
                enabled: true,
              },
            })
          )
      })
    )
    await page.goto('/community')
    await button(page, 'Helper profile').click()
    const dialog = page.getByRole('dialog')
    const noOverflow = () =>
      dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)
    expect(await noOverflow()).toBe(true)
    await button(page, 'Create anonymous profile').click()
    const code = dialog.locator('code')
    await expect(code).toContainText('•••')
    const name = (await dialog.locator('strong').textContent()) ?? ''
    expect(await noOverflow()).toBe(true)
    await button(page, 'Reveal').click()
    const saved = (await code.textContent()) ?? ''
    await button(page, 'Forget on this device').click()
    await button(page, 'Remove profile').click()
    const input = page.getByLabel('Already have a private code?')
    await input.fill('mistyped')
    await button(page, 'Link this device').click()
    await expect(page.getByRole('alert')).toContainText(
      'Check your private code'
    )
    await input.fill(saved)
    await button(page, 'Link this device').click()
    await expect(dialog.locator('strong')).toHaveText(name)
    await page.reload()
    for (const ranked of [true, false]) {
      await button(page, 'Help Garden of wonders').click()
      await expect(dialog.getByText(name)).toBeVisible()
      await expect(page.getByRole('checkbox')).toBeChecked()
      if (!ranked) await page.getByRole('checkbox').uncheck()
      expect(await noOverflow()).toBe(true)
      expect(messages).toHaveLength(0)
      await button(page, 'Start helping').click()
      await expect.poll(() => messages[0]?.type).toBe('hello')
      if (ranked) expect(messages[0]?.proof).toMatch(/^[a-f0-9]{64}$/)
      else expect(messages[0]?.proof).toBeUndefined()
      expect(JSON.stringify(messages).includes(saved)).toBe(false)
      await button(page, 'Stop helping').click()
      await expect.poll(() => messages.at(-1)?.type).toBe('leave')
      await button(page, 'Back to searches').click()
      messages.length = 0
    }
  })
})

test('rooms start private and only publish new matches from a listed Find run', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 720 })
  await serveCommunity(page)
  await prepareRoomSearch(page)
  const changes: {
    enabled: boolean
    listed?: boolean
    summary?: { phase: string; tested: number; seeds: unknown[] }
  }[] = []
  await page.route('**/cluster/rooms', (route) =>
    route.fulfill({
      json: {
        room: 'w'.repeat(24),
        token: 't'.repeat(32),
        engine: 'wasm',
      },
    })
  )
  await page.routeWebSocket('**/cluster/socket*', (socket) => {
    let listed = false
    socket.onMessage((data) => {
      const msg = JSON.parse(String(data))
      if (msg.type === 'hello')
        socket.send(JSON.stringify({ type: 'roster', peers: [] }))
      if (msg.type !== 'community') return
      changes.push(msg)
      listed = msg.listed ?? listed
      socket.send(
        JSON.stringify({
          type: 'community',
          listed,
          title: msg.title ?? 'Early ring',
          invite: msg.enabled ? { token: 'b'.repeat(32) } : null,
        })
      )
    })
  })
  await page.goto('/community')
  await button(page, 'Host a search').click()
  await button(page, 'Create private room').click()
  await expect(button(page, 'List in Community')).toBeVisible()
  expect(changes).toEqual([])
  await button(page, 'Create reusable link').click()
  await expect(page.getByLabel('Community join link')).toBeVisible()
  expect(changes[0]?.listed).toBe(false)
  await page.getByLabel('Public search title').fill('Early ring')
  await button(page, 'List in Community').click()
  await expect(button(page, 'Unlist and disable link')).toBeVisible()
  expect(
    await page
      .getByRole('dialog')
      .evaluate((el) => el.scrollWidth <= el.clientWidth)
  ).toBe(true)
  expect(changes[1]).toMatchObject({ listed: true, title: 'Early ring' })
  await button(page, 'Choose items in Find').click()
  await button(page, 'Resume search').click()
  await expect.poll(() => changes.at(-1)?.summary?.phase).toBe('completed')
  expect(changes.at(-1)?.summary).toMatchObject({
    tested: 32,
    depth: 1,
    target: 'Any ring',
  })
  expect(changes.at(-1)?.summary?.seeds.length).toBeGreaterThan(0)
  expect(changes.at(-1)?.summary).not.toHaveProperty('queryJson')
  await page.getByRole('tab', { name: 'Community' }).click()
  await button(page, 'Your room').click()
  await button(page, 'Unlist and disable link').click()
  await expect(page.getByLabel('Community join link')).toHaveCount(0)
  expect(changes.at(-1)).toMatchObject({ enabled: false, listed: false })
})
