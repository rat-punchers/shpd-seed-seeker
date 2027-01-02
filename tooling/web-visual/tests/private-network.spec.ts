import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { readFile } from 'node:fs/promises'
import { createInterface } from 'node:readline'
import { serveCommunity } from './helpers/community'
import { expect, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

test('a private control link opens on its own host only after confirmation', async ({
  page,
  context,
}) => {
  await serveCommunity(page)
  await page.goto('/settings')
  await page.getByRole('button', { name: 'Help it from here' }).click()
  const address = page.getByLabel('Link or address from the other device')
  await address.fill('192.168.2.10:46003')
  await expect(page.getByRole('alert')).toContainText(
    'forward its cluster port'
  )
  await address.fill('https://box.example.ts.net')
  await expect(
    page.getByRole('button', { name: 'Start helping' })
  ).toBeVisible()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Server or faster PC' }).click()
  const field = page.getByLabel('Private link')
  const origin = 'http://127.0.0.1:46004'
  const link = `${origin}/#${'a'.repeat(32)}`
  let contacted = false
  await context.route(`${origin}/**`, (route) => {
    contacted = true
    expect(route.request().headers().referer).toBeUndefined()
    expect(route.request().url()).toBe(`${origin}/`)
    return route.fulfill({ body: 'Control center' })
  })
  await field.fill(link)
  await expect(page.getByText('127.0.0.1:46004', { exact: true })).toBeVisible()
  expect(contacted).toBe(false)
  const opened = context.waitForEvent('page')
  await page.getByRole('button', { name: 'Open control center' }).click()
  const center = await opened
  await expect(center).toHaveURL(link)
  await expect(field).toHaveValue('')
  expect(await center.evaluate(() => window.opener === null)).toBe(true)
  await center.close()
})

test('the public HTTPS interface helps a real native cluster over loopback', async ({
  page,
  baseURL,
  context,
  request,
}) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires the native CLI')
  const server = spawn(cli ?? '', [
    'serve',
    '--local',
    '--workers',
    '1',
    '--port',
    '0',
    '--no-gpu',
  ])
  const ended = once(server, 'exit')
  let link = ''
  createInterface({ input: server.stderr }).on('line', (line) => {
    if (line.includes('http://')) link = line.slice(line.indexOf('http://'))
  })
  try {
    await expect.poll(() => Boolean(link)).toBe(true)
    const control = new URL(link)
    async function api(action: string, data?: unknown) {
      const result = await request.post(
        new URL(`/api/${action}`, control).href,
        {
          headers: { authorization: `Bearer ${control.hash.slice(1)}` },
          data: data ? JSON.stringify(data) : '',
        }
      )
      expect(result.ok()).toBe(true)
      return result.json()
    }
    const cluster = await api('host', { host: '127.0.0.1', port: 0 })
    await expect
      .poll(async () => (await api('community')).stats.state)
      .toBe('online')
    await api('configure', { type: 'local', enabled: false })
    const origin = 'https://seedseeker.nerdcoder.xyz'
    const headers = await readFile('../../web/dist/_headers', 'utf8')
    const policy = headers.match(/Content-Security-Policy: (.+)/)?.[1]
    if (!policy) throw new Error('Missing production policy')
    await context.grantPermissions(['local-network-access'], { origin })
    // Fulfil the production origin entirely from local build artifacts. Only
    // the same-origin browser checks and the native socket use this origin.
    await page.route(`${origin}/**`, async (route) => {
      const { pathname } = new URL(route.request().url())
      if (pathname.startsWith('/cluster/'))
        return route.fulfill({ json: { searches: [] } })
      const response = await request.get(new URL(pathname, baseURL).href)
      await route.fulfill({
        response,
        headers: { ...response.headers(), 'content-security-policy': policy },
      })
    })
    await page.goto(`${origin}/settings`)
    await page.getByRole('button', { name: 'Help it from here' }).click()
    await page
      .getByLabel('Link or address from the other device')
      .fill(cluster.stats.origin)
    await page.getByRole('button', { name: 'Start helping' }).click()
    await expect(page.getByText('Ready for searches')).toBeVisible()
    // Helping outlives the guide, and the page that started it.
    await expect(page.getByRole('dialog')).toHaveCount(0)
    await page.getByRole('tab', { name: 'Community' }).click()
    await api('start-cluster', {
      max_depth: 1,
      requirements: [{ kind: 'ring' }],
    })
    await expect
      .poll(async () => (await api('status')).matches.length)
      .toBeGreaterThan(0)
    await api('stop')
    await page.getByRole('button', { name: /^Settings \(helping/ }).click()
    await page.getByRole('button', { name: 'Stop helping' }).click()
    await expect
      .poll(async () => (await api('community')).stats.peers.length)
      .toBe(0)
  } finally {
    server.kill()
    await ended
  }
})
