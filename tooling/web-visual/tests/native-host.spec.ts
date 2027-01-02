import { type ChildProcess, spawn } from 'node:child_process'
import { once } from 'node:events'
import { readFile } from 'node:fs/promises'
import { createInterface } from 'node:readline'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { waitForCanvasPaint } from './helpers/canvas'
import { editItem } from './helpers/item-picker'
import { openMap } from './helpers/map-dialog'
import {
  addSimpleItem,
  pauseIfRunning,
  spawnNativeHost,
  trackNativeRequests,
} from './helpers/native-host'
import { openSettingsPage } from './helpers/settings'
import { expect, test } from './helpers/test'

test.use({ trace: 'off', screenshot: 'off' })

test('the CLI serves the real web app for native searches, reports, maps, and reloads without search WASM', async ({
  page,
}) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires a native CLI build')
  const host = await spawnNativeHost(cli ?? '', 2)
  try {
    await page.setViewportSize({ width: 1280, height: 860 })
    await page.goto(`${host.origin}/`)
    await expect(
      page.getByRole('heading', { name: 'Native host locked' })
    ).toBeVisible()
    await expect(page.getByRole('alert')).toContainText('private link')
    await expect(page.getByRole('button', { name: 'Find seeds' })).toHaveCount(
      0
    )
    await expect(page.getByRole('tablist', { name: 'Mode' })).toHaveCount(0)

    const errors = collectBrowserErrors(page)
    const { wasm, mapApi } = trackNativeRequests(page)

    await page.goto(host.link)
    await expect(
      page.getByRole('heading', { name: 'Find a seed' })
    ).toBeVisible()
    expect(new URL(page.url()).hash).toBe('')

    await addSimpleItem(page, 'wand of fireblast')
    await expect(page.getByTestId('query-estimate')).toContainText('1 in')
    await page.getByRole('button', { name: 'Find seeds', exact: true }).click()

    const firstRow = page.getByTestId('result-row').first()
    await expect(firstRow).toBeVisible({ timeout: 30_000 })
    await pauseIfRunning(page)
    const seedCode = (await firstRow.getByRole('heading').textContent()) ?? ''
    expect(seedCode).toMatch(/^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/)

    await page.reload()
    expect(new URL(page.url()).hash).toBe('')
    await expect(
      page.getByRole('heading', { name: 'Native host locked' })
    ).toHaveCount(0)
    await expect(page.getByTestId('result-row').first()).toContainText(seedCode)
    await expect(page.getByText(/^(Paused|Completed)$/)).toBeVisible()

    const downloadPromise = page.waitForEvent('download')
    await page.getByRole('button', { name: 'Export results to a file' }).click()
    const download = await downloadPromise
    expect(download.suggestedFilename()).toBe('seed-seeker-results.json')
    const exported = JSON.parse(
      await readFile((await download.path()) ?? '', 'utf8')
    ) as {
      format: string
      query: { requirements: unknown[] }
      results: { seed: string }[]
    }
    expect(exported.format).toBe('seed-seeker-results')
    expect(exported.results.map((entry) => entry.seed)).toContain(seedCode)
    expect(exported.query.requirements.length).toBeGreaterThan(0)

    await page
      .getByRole('complementary', { name: 'Seed preview' })
      .getByRole('button', { name: 'Analyze seed' })
      .click()
    await expect(page.locator('[data-seed-title]')).toHaveText(seedCode)
    await expect(page.locator('[data-identities] button')).toHaveCount(36)
    await expect(
      page.getByRole('navigation', { name: 'Floors' }).getByRole('button')
    ).toHaveCount(24)
    await expect(page.locator('[data-trinket-choice]')).toBeVisible()

    const { dialog, canvas } = await openMap(page, { kind: 'main', depth: 4 })
    await waitForCanvasPaint(canvas)
    expect(mapApi.levelMap).toBeGreaterThan(0)
    expect(mapApi.assets).toBeGreaterThan(0)
    await dialog.getByRole('button', { name: 'Close', exact: true }).click()
    await expect(dialog).toBeHidden()

    await page.setViewportSize({ width: 390, height: 840 })
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
    expect(overflow).toBeLessThanOrEqual(0)
    expect(wasm).toEqual([])
    expectNoBrowserErrors(errors)
  } finally {
    host.child.kill()
    await host.ended
  }
})

test('two native hosts share work through a public room, volunteer for Seed Guild with schedule, and run a LAN cluster', async ({
  browser,
  request,
}) => {
  const cli = process.env.SEED_SEEKER_CLUSTER_CLI
  test.skip(!cli, 'Requires a native CLI build')
  const relay = spawn('bun', ['../../web/scripts/cluster/test-relay.ts'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const children: ChildProcess[] = [relay]
  const exits: Promise<unknown[]>[] = [once(relay, 'exit')]
  let relayOrigin = ''
  createInterface({ input: relay.stdout }).on('line', (line) => {
    relayOrigin = line.trim()
  })
  const launch = async () => {
    const proc = await spawnNativeHost(cli ?? '', 1, {
      SEED_SEEKER_CLOUD_ORIGIN: relayOrigin,
    })
    children.push(proc.child)
    exits.push(proc.ended)
    const page = await browser.newPage({
      viewport: { width: 1280, height: 860 },
    })
    const errors = collectBrowserErrors(page)
    const { wasm } = trackNativeRequests(page)
    await page.goto(proc.link)
    await expect(page.getByRole('tablist', { name: 'Mode' })).toBeVisible()
    return { page, errors, wasm }
  }

  try {
    await expect.poll(() => relayOrigin).toMatch(/^http:\/\/127\.0\.0\.1:/)
    const a = await launch()
    const b = await launch()
    const [host, helper] = [a.page, b.page]

    // Public room flow
    await host.getByRole('tab', { name: 'Community' }).click()
    await host.getByRole('button', { name: 'Host a search' }).click()
    const hostDialog = host.getByRole('dialog')
    await hostDialog
      .getByRole('button', { name: 'Create private room' })
      .click()
    await hostDialog.getByRole('button', { name: 'List in Community' }).click()
    await expect(hostDialog.getByLabel('Community join link')).toHaveValue(
      /\/join\?room=.+#join=/
    )

    await helper.getByRole('tab', { name: 'Community' }).click()
    await expect
      .poll(async () => {
        const list = helper.getByRole('list', { name: 'Public searches' })
        if ((await list.getByRole('listitem').count()) > 0) return true
        const refresh = helper.getByRole('button', {
          name: 'Refresh community',
        })
        if (await refresh.isEnabled()) await refresh.click()
        return false
      })
      .toBe(true)
    await helper
      .getByRole('list', { name: 'Public searches' })
      .getByRole('button', { name: /^(Help|Join) / })
      .first()
      .click()
    const joinDialog = helper.getByRole('dialog')
    await joinDialog.getByRole('button', { name: 'Start helping' }).click()
    await expect(
      joinDialog.getByRole('button', { name: 'Stop helping' })
    ).toBeVisible()
    await helper.keyboard.press('Escape')

    await expect(hostDialog).toContainText('2 ready')
    await hostDialog
      .getByRole('button', { name: 'Choose items in Find' })
      .click()
    await addSimpleItem(host, 'wand of fireblast')
    await host.getByRole('button', { name: 'Find seeds', exact: true }).click()

    const helping = helper.getByRole('region', { name: 'Helping a search' })
    await expect(helping).toContainText(/[1-9][\d.,\sKkMm]* tested/, {
      timeout: 30_000,
    })
    await expect
      .poll(
        async () =>
          (await (await request.get(`${relayOrigin}/cluster/lobby`)).json())
            .searches[0]?.summary?.target
      )
      .toBe('Wand of Fireblast')
    await pauseIfRunning(host)
    await host.getByRole('button', { name: /^Environments/ }).click()
    await host.getByRole('button', { name: 'Disconnect' }).click()
    await helping.getByRole('button', { name: 'Stop helping' }).click()
    await expect(helping).toHaveCount(0)

    // Seed Guild + schedule flow
    const guild = helper.getByRole('region', { name: 'Seed Guild' })
    await guild.getByRole('button', { name: 'Volunteer' }).click()
    const signup = helper.getByRole('dialog', { name: 'Join the Seed Guild' })
    await signup.getByRole('checkbox', { name: 'Limit to a schedule' }).check()
    await signup.getByRole('button', { name: 'Every day' }).click()
    await signup.getByLabel('Start', { exact: true }).fill('00:00')
    await signup.getByLabel('End', { exact: true }).fill('00:00')
    await signup.getByRole('button', { name: 'Start volunteering' }).click()
    await expect(guild).toContainText('16 tested', { timeout: 20_000 })
    await expect(guild).toContainText('Every day · all day')
    expect((await guild.textContent()) ?? '').not.toMatch(/\bmatch(es)?\b/i)

    await guild.getByRole('button', { name: 'Schedule' }).click()
    const sched = helper.getByRole('dialog', { name: 'Volunteer schedule' })
    await sched.getByRole('button', { name: 'Weekdays' }).click()
    await expect(sched).toContainText('Mon–Fri · all day')
    await sched.getByRole('checkbox', { name: 'Limit to a schedule' }).uncheck()
    await helper.keyboard.press('Escape')
    await expect(guild).not.toContainText('Mon–Fri')
    expect((await guild.textContent()) ?? '').not.toMatch(/\bmatch(es)?\b/i)
    await guild.getByRole('button', { name: 'Stop' }).click()
    await expect(guild.getByRole('button', { name: 'Volunteer' })).toBeVisible()

    // LAN cluster flow
    const lanHost = await openSettingsPage(host, 'Environments')
    await lanHost.getByRole('button', { name: 'Phone or computer' }).click()
    const guide = host.getByRole('dialog', { name: 'Add a device' })
    await guide.getByText('Network address').click()
    await guide.getByLabel('Listen on IPv4').fill('127.0.0.1')
    await guide.getByLabel('Port', { exact: true }).fill('0')
    await guide.getByRole('button', { name: 'Let nearby devices join' }).click()
    const urlField = guide.getByRole('textbox', { name: 'Helper join URL' })
    await expect(urlField).toHaveValue(/^http:\/\/127\.0\.0\.1:\d+$/)
    const lanOrigin = await urlField.inputValue()

    const lanHelper = await openSettingsPage(helper, 'Environments')
    await lanHelper.getByRole('button', { name: 'Help it from here' }).click()
    await helper.getByLabel('Address or joining link').fill(lanOrigin)
    await helper.getByRole('button', { name: 'Start helping' }).click()
    await expect(
      lanHelper.getByRole('button', { name: 'Stop helping' })
    ).toBeVisible()
    await guide.getByRole('button', { name: 'See your devices' }).click()
    await expect(lanHost).toContainText('2 ready')

    const localSwitch = lanHost.getByRole('switch').first()
    await localSwitch.click()
    await expect(localSwitch).not.toBeChecked()
    await expect(lanHost).toContainText('Only helpers scan new ranges.')
    await host.getByRole('tab', { name: 'Find' }).click()
    await host.getByRole('button', { name: 'Clear results' }).click()
    await editItem(host, 1, { item: 'Any ring', floor: 4 })
    await host.getByRole('button', { name: 'Find seeds', exact: true }).click()

    await expect(lanHelper).toContainText(/Tested\s*[1-9]/, { timeout: 30_000 })
    await expect(lanHelper).toContainText(/Matches sent\s*[1-9]/)
    await expect(host.getByTestId('result-row').first()).toBeVisible({
      timeout: 30_000,
    })

    await pauseIfRunning(host)
    await lanHelper.getByRole('button', { name: 'Stop helping' }).click()
    await host.getByRole('button', { name: /^Environments/ }).click()
    await host.getByRole('button', { name: 'Disconnect' }).click()
    expect(a.wasm).toEqual([])
    expect(b.wasm).toEqual([])
    expectNoBrowserErrors(a.errors)
    expectNoBrowserErrors(b.errors)
    await host.close()
    await helper.close()
  } finally {
    for (const child of children) child.kill()
    await Promise.all(exits)
  }
})
