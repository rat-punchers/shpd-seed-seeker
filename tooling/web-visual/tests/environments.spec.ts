import { mkdirSync } from 'node:fs'
import { openApp } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { serveCommunity } from './helpers/community'
import { openSettingsPage, settingsButton } from './helpers/settings'
import { expect, type Page, test } from './helpers/test'

const peer = (id: string, name: string, change = {}) => ({
  id,
  name,
  kind: 'browser',
  capacity: 8,
  workers: 4,
  enabled: true,
  online: true,
  ...change,
})

/** A cloud room in which two devices accept the first invitation. */
async function serveRoom(page: Page) {
  let peers = [
    peer('pocket', 'Pocket'),
    peer('attic', 'Attic server', { kind: 'headless', online: false }),
  ]
  await page.route('**/cluster/rooms', (route) =>
    route.fulfill({
      json: { room: 'w'.repeat(24), token: 't'.repeat(32), engine: 'wasm' },
    })
  )
  await page.routeWebSocket('**/cluster/socket*', (socket) => {
    const send = (data: unknown) => socket.send(JSON.stringify(data))
    const roster = () => send({ type: 'roster', peers })
    socket.onMessage((data) => {
      if (data === 'ping') return socket.send('pong')
      const { type, id, enabled, ...change } = JSON.parse(String(data))
      if (type === 'hello') send({ type: 'roster', peers: [] })
      if (type === 'community') {
        const invite = enabled ? { token: 'b'.repeat(32) } : null
        send({ type, listed: false, title: '', invite })
        setTimeout(roster, 300)
      }
      if (type === 'configure') {
        peers = peers.map((entry) =>
          entry.id === id
            ? { ...entry, ...change, enabled: enabled ?? entry.enabled }
            : entry
        )
        roster()
      }
      if (type === 'forget') {
        peers = peers.filter((entry) => entry.id !== id)
        roster()
      }
    })
  })
}

const fits = (page: Page) =>
  page.evaluate(
    () =>
      document.documentElement.scrollWidth <= innerWidth &&
      [...document.querySelectorAll('[role="dialog"]')].every(
        (dialog) => dialog.scrollWidth <= dialog.clientWidth
      )
  )

const shots = process.env.SEED_SHOTS
for (const [name, width, height, theme] of [
  ['desktop', 1280, 860, 'dark'],
  ['light', 1024, 768, 'light'],
  ['phone', 320, 640, 'dark'],
] as const)
  test(`a first device joins from Settings and can be managed (${name})`, async ({
    page,
  }) => {
    const shot = async (step: string) => {
      expect(await fits(page)).toBe(true)
      if (!shots) return
      mkdirSync(shots, { recursive: true })
      await page.waitForTimeout(200)
      await page.screenshot({ path: `${shots}/${name}-${step}.png` })
    }
    const errors = collectBrowserErrors(page)
    await page.setViewportSize({ width, height })
    await serveCommunity(page)
    await serveRoom(page)
    await openApp(page, { theme })
    await page.getByRole('tab', { name: 'Community' }).click()
    await expect(
      page.getByRole('button', { name: 'Host a search' })
    ).toBeVisible()
    await shot('0-community')

    const devices = await openSettingsPage(page, 'Environments')
    await expect(page).toHaveURL(/\/settings$/)
    await expect(
      devices.getByRole('region', { name: 'This device' })
    ).toContainText('Ready')
    await shot('1-settings')
    await devices.scrollIntoViewIfNeeded()
    await shot('1b-settings')

    await devices.getByRole('button', { name: 'Server or faster PC' }).click()
    const dialog = page.getByRole('dialog')
    await dialog.getByRole('radio', { name: 'SSH' }).click()
    await expect(
      dialog.getByRole('textbox', { name: 'Start command' })
    ).toHaveValue(/^ssh /)
    await shot('2-remote')
    await page.keyboard.press('Escape')
    await expect(
      devices.getByRole('button', { name: 'Server or faster PC' })
    ).toBeFocused()

    await devices.getByRole('button', { name: 'Help it from here' }).click()
    await dialog
      .getByLabel('Link or address from the other device')
      .fill('box.example.ts.net')
    await expect(
      dialog.getByRole('button', { name: 'Start helping' })
    ).toBeEnabled()
    await shot('3-help')
    await page.keyboard.press('Escape')

    await devices.getByRole('button', { name: 'Phone or computer' }).click()
    await shot('4-add')
    await dialog.getByRole('button', { name: 'Create a joining code' }).click()
    await expect(
      dialog.getByRole('textbox', { name: 'Joining link' })
    ).toHaveValue(/\/join\?room=w+#join=b+$/)
    await expect(
      dialog.getByRole('img', { name: 'Joining QR code' })
    ).toBeVisible()
    await expect(dialog.getByRole('status')).toHaveText('Pocket connected')
    await shot('5-code')
    await dialog.getByRole('button', { name: 'See your devices' }).click()
    await expect(dialog).toHaveCount(0)

    await expect(settingsButton(page)).toHaveAccessibleName(
      'Settings (devices: 2 ready)'
    )
    await expect(
      devices.getByRole('region', { name: 'Attic server' })
    ).toContainText('Offline')
    const pocket = devices.getByRole('region', { name: 'Pocket' })
    await pocket.getByRole('button', { name: 'Manage Pocket' }).click()
    await shot('6-map')
    await devices.getByLabel('Pocket workers').selectOption('2')
    await expect(pocket).toContainText('2 workers')
    await devices.getByLabel('Device name').fill('Kitchen phone')
    await devices.getByRole('button', { name: 'Rename' }).click()
    const renamed = devices.getByRole('region', { name: 'Kitchen phone' })
    await renamed.getByRole('switch').click()
    await expect(renamed).toContainText('Disabled')
    await expect(devices).toContainText('1 ready')
    await devices.getByRole('button', { name: 'Forget…' }).click()
    await devices.getByRole('button', { name: 'Forget device' }).click()
    await expect(renamed).toHaveCount(0)

    await devices.getByRole('button', { name: 'Who can join' }).click()
    await shot('7-sharing')
    await expect(dialog.getByLabel('Community join link')).toBeVisible()
    await page.keyboard.press('Escape')
    await devices.getByRole('button', { name: 'Disconnect' }).click()
    await expect(
      devices.getByRole('button', { name: 'Server or faster PC' })
    ).toBeVisible()
    await page.getByRole('button', { name: 'Close settings' }).click()
    await expect(page).toHaveURL(/\/community$/)
    expectNoBrowserErrors(errors)
  })

test('a private link pasted in Community opens its guide', async ({ page }) => {
  await serveCommunity(page)
  await page.goto('/community')
  await page.getByRole('button', { name: 'Join by link' }).click()
  await page
    .getByLabel('Invitation link')
    .fill(`http://192.168.1.20:46004/#${'a'.repeat(32)}`)
  await page.getByRole('button', { name: 'Open link' }).click()
  const guide = page.getByRole('dialog', { name: 'Search on another machine' })
  await expect(guide).toContainText('192.168.1.20:46004')
  await expect(
    guide.getByRole('button', { name: 'Open control center' })
  ).toBeVisible()
})

test('the keyboard passes the header tabs without leaving Settings', async ({
  page,
}) => {
  await page.goto('/settings')
  await expect(page.getByRole('tabpanel', { name: 'Settings' })).toBeVisible()
  await settingsButton(page).focus()
  for (let step = 0; step < 4; step++) await page.keyboard.press('Shift+Tab')
  await expect(page).toHaveURL(/\/settings$/)
  const analyze = page.getByRole('tab', { name: 'Analyze' })
  await analyze.focus()
  await expect(page).toHaveURL(/\/settings$/)
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/analyze$/)
})

test('a joining link pasted in the guide keeps helping from any page', async ({
  page,
}) => {
  await serveCommunity(page)
  const sent: string[] = []
  await page.routeWebSocket('**/cluster/socket*', (socket) =>
    socket.onMessage((data) => {
      const message = JSON.parse(String(data))
      sent.push(message.type)
      if (message.type !== 'hello') return
      const paired = peer('me', message.device.name, { workers: 1 })
      socket.send(
        JSON.stringify({
          type: 'paired',
          token: 'a'.repeat(32),
          peer: { ...paired, capacity: message.device.capacity },
        })
      )
    })
  )
  await page.goto('/settings')
  await page.getByRole('button', { name: 'Help it from here' }).click()
  const field = page.getByLabel('Link or address from the other device')
  const { origin } = new URL(page.url())
  await field.fill(
    `${origin}/join?room=${'w'.repeat(24)}#join=${'b'.repeat(32)}`
  )
  await expect(field).toHaveAttribute('type', 'password')
  await page.getByRole('button', { name: 'Start helping' }).click()
  await expect(page.getByText('Ready for searches')).toBeVisible()
  await page.getByRole('tab', { name: 'Community' }).click()
  await expect(settingsButton(page)).toHaveAccessibleName(
    'Settings (helping another device)'
  )
  expect(sent).toEqual(['hello'])
  await settingsButton(page).click()
  await page.getByRole('button', { name: 'Stop helping' }).click()
  await expect.poll(() => sent).toEqual(['hello', 'leave'])
})
