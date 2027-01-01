import type { WebSocketRoute } from '@playwright/test'
import { serveCommunity } from './helpers/community'
import { expect, type Page, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

async function openGuild(page: Page, volunteers = 1, searches = 1) {
  const sockets: WebSocketRoute[] = []
  const signups: { cores: number; proof?: string }[] = []
  const done: string[] = []
  await serveCommunity(page)
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'hardwareConcurrency', { value: 4 })
  })
  await page.route('**/cluster/pool/status', (route) =>
    route.fulfill({ json: { volunteers, searches } })
  )
  await page.routeWebSocket('**/cluster/pool', (socket) => {
    sockets.push(socket)
    socket.onMessage((raw) => {
      if (raw === 'ping') return
      const msg = JSON.parse(String(raw))
      if (msg.type === 'volunteer') {
        signups.push(msg)
        socket.send(JSON.stringify({ type: 'idle', volunteers: 2 }))
      }
      if (msg.type === 'done') done.push(msg.jobId)
    })
  })
  await page.goto('/community')
  const guild = page.getByRole('region', { name: 'Seed Guild' })
  const volunteer = guild.getByRole('button', { name: 'Volunteer' })
  const dialog = page.getByRole('dialog', { name: 'Join the Seed Guild' })
  const start = dialog.getByRole('button', { name: 'Start volunteering' })
  const stop = guild.getByRole('button', { name: 'Stop' })
  const workers = page.getByRole('combobox', { name: 'Volunteer workers' })
  await expect(volunteer).toBeVisible()
  return {
    guild,
    volunteer,
    dialog,
    start,
    stop,
    workers,
    sockets,
    signups,
    done,
  }
}

test('keeps the invitation and signup inside the screen without starting work', async ({
  page,
}) => {
  const { guild, volunteer, dialog, workers, sockets } = await openGuild(page)
  await expect(guild).toContainText('1 volunteer online')
  await expect(guild).toContainText('1 boosted search')
  const scene = guild.locator('img')
  const cover = dialog.getByRole('img', { name: /Rogue, Huntress and Warrior/ })
  const nearest = /^(crisp-edges|pixelated)$/
  await scene.evaluate((img: HTMLImageElement) => img.decode())
  await page.evaluate(() => document.fonts.ready)
  for (const width of [320, 390, 640, 960, 1440]) {
    await page.setViewportSize({ width, height: 720 })
    expect(await guild.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true
    )
    await expect(scene).toHaveCSS('image-rendering', nearest)
    await volunteer.click()
    await expect(dialog).toBeVisible()
    await expect(cover).toHaveCSS('image-rendering', nearest)
    await expect(workers).toHaveValue('2')
    await workers.selectOption('1')
    expect(
      await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)
    ).toBe(true)
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(volunteer).toBeFocused()
  }
  expect(sockets).toHaveLength(0)
})

async function searching(page: Page, busy: boolean) {
  await page.evaluate((searching) => {
    const channel = new BroadcastChannel('seed-seeker-pool-pause')
    channel.postMessage({ searching })
    channel.close()
  }, busy)
}

test('volunteers as a guest, runs a real packet and pauses for Find', async ({
  page,
}) => {
  const { guild, volunteer, start, workers, sockets, signups, stop, done } =
    await openGuild(page, 0, 1)
  await expect(guild).toContainText('1 waiting search')
  await volunteer.click()
  await workers.selectOption('1')
  expect(sockets).toHaveLength(0)
  await start.click()
  await expect(guild).toContainText('Waiting for the next search')
  await expect(stop).toBeFocused()
  expect(signups[0]?.cores).toBe(1)
  expect(signups[0]?.proof).toBeUndefined()
  await workers.selectOption('2')
  await expect.poll(() => signups[1]?.cores).toBe(2)

  const work = {
    type: 'work',
    startSeed: 0,
    endSeedExclusive: 64,
    queryJson: JSON.stringify({
      max_depth: 1,
      requirements: [{ kind: 'ring' }],
    }),
  }
  const socket = sockets[1]
  socket?.send(JSON.stringify({ ...work, jobId: '__canary__', leaseId: 1 }))
  await expect.poll(() => done[0]).toBe('__canary__')
  await expect(guild).toContainText('0 tested')
  socket?.send(JSON.stringify({ ...work, jobId: 'search', leaseId: 2 }))
  await expect.poll(() => done[1]).toBe('search')
  await expect(guild).toContainText('64 tested')
  await expect(guild).toContainText('Boosting searches')
  await searching(page, true)
  await expect(guild).toContainText('Paused until your Find search ends')
  await searching(page, false)
  await expect(guild).toContainText('Waiting for the next search')
  expect(signups[2]?.cores).toBe(2)
  await stop.click()
  await expect(volunteer).toBeFocused()
  await expect(guild).toContainText('You tested 64 seeds')
})

test('honors leaderboard opt-out across reconnects and shows a failed signup', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 720 })
  const { guild, volunteer, dialog, start, stop, sockets, signups } =
    await openGuild(page, 0, 0)
  await expect(guild).toContainText('Guests welcome')
  await volunteer.click()
  await dialog.getByRole('button', { name: 'Helper profile' }).click()
  await page.getByRole('button', { name: 'Create anonymous profile' }).click()
  await expect(page.getByRole('button', { name: 'Reveal' })).toBeVisible()
  await page.keyboard.press('Escape')
  const credit = dialog.getByRole('checkbox', { name: /public leaderboard/ })
  await expect(credit).toBeChecked()
  await credit.uncheck()
  expect(sockets).toHaveLength(0)
  await start.click()
  await expect(guild).toContainText('Waiting for the next search')
  expect(signups[0]?.proof).toBeUndefined()
  await searching(page, true)
  await expect(guild).toContainText('Paused')
  await searching(page, false)
  await expect.poll(() => signups.length).toBe(2)
  expect(signups[1]?.proof).toBeUndefined()
  await stop.click()
  await volunteer.click()
  await expect(credit).toBeChecked()
  await start.click()
  await expect.poll(() => signups[2]?.proof).toMatch(/^[a-f0-9]{64}$/)
  await sockets[2]?.close({ code: 4004, reason: 'Engine or protocol mismatch' })
  await expect(guild.getByRole('alert')).toContainText(
    'Engine or protocol mismatch'
  )
  await expect(volunteer).toBeVisible()
})

test('waits offline outside the schedule and connects as soon as it is disabled', async ({
  page,
}) => {
  await page.clock.setFixedTime(new Date('2026-01-07T12:00:00Z'))
  const { guild, volunteer, dialog, start, sockets, stop } =
    await openGuild(page)
  await volunteer.click()
  const toggle = { name: 'Limit to a schedule' }
  await dialog.getByRole('checkbox', toggle).check()
  await dialog.getByRole('button', { name: 'Weekends' }).click()
  for (const name of ['Sat', 'Sun']) {
    await dialog.getByRole('button', { name }).click()
  }
  await expect(dialog.getByRole('alert')).toContainText(
    'Select at least one day'
  )
  await expect(start).toBeDisabled()
  await dialog.getByRole('button', { name: 'Weekdays' }).click()
  await dialog.getByLabel('Start', { exact: true }).fill('19:30')
  await dialog.getByLabel('End', { exact: true }).fill('19:30')
  await expect(dialog).toContainText('All day on selected days')
  await dialog.getByLabel('End', { exact: true }).fill('07:00')
  await expect(dialog).toContainText('Crosses midnight')
  const widths = [320, 390, 640, 960, 1440]
  const fits = (el: Element) => el.scrollWidth <= el.clientWidth
  for (const width of widths) {
    await page.setViewportSize({ width, height: 720 })
    expect(await dialog.evaluate(fits)).toBe(true)
  }
  await start.click()
  await expect(guild.getByRole('status')).toHaveText('Paused until 19:30')
  await expect(guild).toContainText('Mon–Fri · 19:30–07:00')
  for (const width of widths) {
    await page.setViewportSize({ width, height: 720 })
    expect(await guild.evaluate(fits)).toBe(true)
  }
  await guild.getByRole('button', { name: 'Schedule' }).click()
  const live = page.getByRole('dialog', { name: 'Volunteer schedule' })
  await expect(live).toBeVisible()
  for (const width of widths) {
    await page.setViewportSize({ width, height: 720 })
    expect(await live.evaluate(fits)).toBe(true)
  }
  expect(sockets).toHaveLength(0)
  await live.getByRole('checkbox', toggle).uncheck()
  await expect.poll(() => sockets.length).toBe(1)
  await page.keyboard.press('Escape')
  await expect(guild).toContainText('Waiting for the next search')
  await stop.click()
})
