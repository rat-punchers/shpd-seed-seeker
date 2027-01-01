import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { expect, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

test('the CLI hosts a native search across reloads without WebAssembly', async ({
  page,
}) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires a native CLI build')
  const host = spawn(cli ?? '', [
    'serve',
    '--local',
    '--port',
    '0',
    '--workers',
    '1',
    '--no-gpu',
  ])
  const ended = once(host, 'exit')
  let link = ''
  createInterface({ input: host.stderr }).on('line', (line) => {
    if (line.includes('http://')) link = line.slice(line.indexOf('http://'))
  })
  try {
    await expect.poll(() => Boolean(link)).toBe(true)
    await page.addInitScript(() =>
      Reflect.deleteProperty(globalThis, 'WebAssembly')
    )
    await page.setViewportSize({ width: 390, height: 840 })
    await page.goto(link)
    await expect(
      page.getByRole('button', { name: 'Start search' })
    ).toBeEnabled()
    expect(
      await page.evaluate(() => document.body.scrollWidth)
    ).toBeLessThanOrEqual(390)
    await page.getByLabel('Edit query JSON').check()
    await page
      .getByLabel('Query JSON', { exact: true })
      .fill(JSON.stringify({ max_depth: 1, requirements: [{ kind: 'ring' }] }))
    await page.getByRole('button', { name: 'Start search' }).click()
    await expect(page.locator('#state')).toHaveText('Searching')
    await page.reload()
    const first = page.locator('#matches button').first()
    await expect(first).toBeVisible()
    if (await page.locator('#stop').isVisible())
      await page.locator('#stop').click()
    await expect(page.locator('#state')).toHaveText(/Stopped|Complete/)
    await first.click()
    await expect(page.getByRole('dialog')).toContainText(
      '1 of 1 requirements matched'
    )
    await page.getByRole('button', { name: 'Close' }).click()
    const download = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Save results' }).click()
    expect((await download).suggestedFilename()).toBe(
      'seed-seeker-results.json'
    )
  } finally {
    host.kill()
    await ended
  }
})

test('two native hosts share work through a public room and volunteer for the guild', async ({
  browser,
  request,
}) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires a native CLI build')
  const relay = spawn('bun', ['../../web/scripts/cluster/test-relay.ts'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const children = [relay as import('node:child_process').ChildProcess]
  const exits = [once(relay, 'exit')]
  let origin = ''
  createInterface({ input: relay.stdout }).on('line', (line) => {
    origin = line
  })
  const launch = async () => {
    const server = spawn(
      cli ?? '',
      ['serve', '--local', '--port', '0', '--workers', '1', '--no-gpu'],
      { env: { ...process.env, SEED_SEEKER_CLOUD_ORIGIN: origin } }
    )
    children.push(server)
    exits.push(once(server, 'exit'))
    let url = ''
    createInterface({ input: server.stderr }).on('line', (line) => {
      if (line.includes('http://')) url = line.slice(line.indexOf('http://'))
    })
    await expect.poll(() => Boolean(url)).toBe(true)
    const page = await browser.newPage()
    await page.goto(url)
    await page.getByText('Help others or open a room').click()
    return page
  }
  try {
    await expect.poll(() => origin).toMatch(/^http:\/\/127\.0\.0\.1:/)
    const host = await launch()
    const helper = await launch()
    await host.getByText('Open public room').click()
    await expect(host.getByLabel('Helper link')).toHaveValue(
      /\/join\?room=.+#join=/
    )
    await helper.getByText('Browse public rooms').click()
    await helper
      .locator('#rooms')
      .getByRole('button', { name: 'Help', exact: true })
      .click()
    await expect(host.locator('#activity')).toContainText('1 helper online')
    await host.getByText('Start public search').click()
    await expect(helper.locator('#activity')).toContainText(
      /[1-9][\d,]* tested/
    )
    await expect
      .poll(async () => {
        const response = await request.get(`${origin}/cluster/lobby`)
        return (await response.json()).searches[0]?.summary?.target
      })
      .toBe('Wand of Fireblast')
    await host.getByText('Stop search').click()
    await host.getByText('Close room').click()
    await helper.getByRole('button', { name: 'Stop helping' }).click()
    await helper.getByText('Volunteer for Seed Guild').click()
    await expect(helper.locator('#activity')).toContainText('16 tested')
    await expect(helper.locator('#activity')).not.toContainText('matches')
    await helper.getByRole('button', { name: 'Stop helping' }).click()
    await host.getByRole('button', { name: 'Control', exact: true }).click()
    await host.getByLabel('Bind IPv4').fill('127.0.0.1')
    await host.getByLabel('Port', { exact: true }).fill('0')
    await host.getByRole('button', { name: 'Start hosting' }).click()
    await expect(host.locator('#activity')).toContainText('online')
    const address = (await host.locator('#activity').textContent())?.match(
      /http:\/\/127\.0\.0\.1:\d+/
    )?.[0]
    if (!address) throw new Error('Missing LAN address')
    await helper.getByRole('button', { name: 'Help', exact: true }).click()
    await helper.getByLabel('Host address or invitation').fill(address)
    await helper.getByRole('button', { name: 'Start helping' }).click()
    await expect(host.locator('#activity')).toContainText('1 helper online')
    await host.getByLabel('Search on this device too').uncheck()
    await expect(host.getByLabel('Search on this device too')).not.toBeChecked()
    await host.getByText('Start cluster search').click()
    await expect(helper.locator('#activity')).toContainText(
      /[1-9][\d,]* tested/
    )
    await expect(helper.locator('#activity')).toContainText('matches')
    await host.getByText('Stop search').click()
    await helper.getByRole('button', { name: 'Stop helping' }).click()
    await host.getByRole('button', { name: 'Stop hosting' }).click()
    await host.close()
    await helper.close()
  } finally {
    for (const child of children) child.kill()
    await Promise.all(exits)
  }
})
