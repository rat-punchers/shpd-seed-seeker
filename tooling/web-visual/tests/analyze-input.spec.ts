import { expect, type Page, test } from '@playwright/test'
import { openApp } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'

/** The open-seed tabs above the report. */
const seedTabs = (page: Page) =>
  page.getByRole('tablist', { name: 'Open seeds' })
const seedTitle = (page: Page) => page.locator('[data-seed-title]')
const seedField = (page: Page) => page.getByLabel('Enter your seed')

test('incomplete seeds and impossible dates stay editable, and invalid links can be fixed', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, { mode: 'analyze' })
  const analyzeButton = page.getByRole('button', {
    name: 'Analyze',
    exact: true,
  })

  await seedField(page).pressSequentially('abc')
  await expect(seedField(page)).toHaveValue('ABC')
  await expect(analyzeButton).toBeDisabled()
  await page.keyboard.press('Enter')
  await expect(
    page.getByRole('heading', { name: 'Explore a dungeon' })
  ).toBeVisible()

  await seedField(page).fill('')
  await seedField(page).pressSequentially('20261345')
  await expect(seedField(page)).toHaveValue('2026-13-45')
  await expect(seedField(page)).toHaveAttribute('aria-invalid', 'true')
  await expect(analyzeButton).toBeDisabled()
  await expect(page.getByRole('alert')).toContainText('YYYY-MM-DD')
  await expect(seedTabs(page)).toHaveCount(0)

  await page.goto('/analyze?seed=2026-13-45')
  await expect(page.getByRole('alert')).toContainText(
    'daily date must be a real YYYY-MM-DD date'
  )

  // A link is grouped like typed text, so `nope` asks for `NOP-E`.
  await page.goto('/?scout=nope')
  await expect(seedTabs(page).getByRole('tab', { name: 'NOP-E' })).toBeVisible()
  await expect(
    page.getByRole('alert').filter({ hasText: 'Analysis failed' })
  ).toContainText('seed code must contain nine A-Z characters')
  await page.getByRole('button', { name: 'Edit seed' }).click()
  await expect(seedField(page)).toBeFocused()
  await expect(seedField(page)).toHaveValue('NOP-E')
  await seedField(page).fill('aaaaaaaaa')
  await seedField(page).press('Enter')
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  expectNoBrowserErrors(errors)
})

test('pasting a shared seed retains its replay settings until the code changes', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, { mode: 'analyze' })
  const field = seedField(page)
  const paste = (text: string) =>
    field.evaluate((input, link) => {
      const clipboardData = new DataTransfer()
      clipboardData.setData('text/plain', link)
      input.dispatchEvent(
        new ClipboardEvent('paste', {
          clipboardData,
          bubbles: true,
          cancelable: true,
        })
      )
    }, text)

  await paste('https://example.org/')
  await expect(field).toHaveValue('')
  await expect(page.getByRole('alert')).toContainText('Analyze link')
  const replay = new URL(
    '/analyze?seed=AAA-AAA-AAA&challenge=into_darkness&lore=1&trinket=mimic_tooth',
    page.url()
  )
  await paste(replay.href)
  await expect(field).toHaveValue('AAA-AAA-AAA')
  await expect(page.getByText('Using the shared run settings.')).toBeVisible()
  await expect(seedTabs(page)).toHaveCount(0)
  await field.press('Enter')
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  await expect(page).toHaveURL(replay.href)
  await page.getByRole('button', { name: 'New seed' }).click()
  await paste(replay.href)
  await field.fill('rznlkuefs')
  await expect(page.getByText('Using the shared run settings.')).toHaveCount(0)
  await field.press('Enter')
  await expect(seedTitle(page)).toHaveText('RZN-LKU-EFS')
  await expect(page).toHaveURL(/\/analyze\?seed=RZN-LKU-EFS$/)
  expectNoBrowserErrors(errors)
})

test('the sample opens a real report and the tab bar works from the keyboard', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.setViewportSize({ width: 320, height: 740 })
  await openApp(page, { mode: 'analyze' })
  await page.getByRole('button', { name: /AAA-AAA-AAA/ }).click()
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  await expect(
    page.locator('[data-floor-depth="7"]').getByRole('button', {
      name: /^Blazing katana/,
    })
  ).toBeAttached()
  await page.getByRole('button', { name: 'New seed' }).click()
  await expect(seedField(page)).toBeFocused()
  await seedField(page).fill('  rzn lku efs ')
  await expect(seedField(page)).toHaveValue('RZN-LKU-EFS')
  await seedField(page).press('Enter')
  await expect(seedTitle(page)).toHaveText('RZN-LKU-EFS')
  const second = seedTabs(page).getByRole('tab', { name: 'RZN-LKU-EFS' })
  await expect(second).toBeInViewport()
  await second.press('Delete')
  await expect(
    seedTabs(page).getByRole('tab', { name: 'AAA-AAA-AAA' })
  ).toBeFocused()
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth)
  ).toBeLessThanOrEqual(320)
  expectNoBrowserErrors(errors)
})

test.describe('UTC daily runs', () => {
  test.use({ timezoneId: 'America/Los_Angeles' })

  test('Today reads UTC at click time and the date picker keeps the typed draft', async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await page.clock.setFixedTime(new Date('2026-06-30T23:59:59Z'))
    await openApp(page, { mode: 'analyze' })
    await seedField(page).fill('def')
    await expect(page.getByText('6 more letters.')).toBeVisible()

    await page.clock.setFixedTime(new Date('2026-07-01T00:00:01Z'))
    await page.getByRole('button', { name: 'Today (UTC)' }).click()
    await expect(seedTitle(page)).toHaveText('2026-07-01')
    await page.getByRole('button', { name: 'New seed' }).click()
    await page.getByRole('button', { name: 'Choose date' }).click()
    const date = page.getByLabel('Daily run date (UTC)')
    await expect(date).toHaveValue('2026-07-01')
    await date.fill('2028-02-29')
    await page.getByRole('button', { name: 'Analyze date' }).click()
    await expect(seedTitle(page)).toHaveText('2028-02-29')
    await page.getByRole('button', { name: 'New seed' }).click()
    await expect(seedField(page)).toHaveValue('DEF')
    await page.getByRole('button', { name: 'Clear seed' }).click()
    await expect(seedField(page)).toHaveValue('')
    await expect(seedField(page)).toBeFocused()
    expectNoBrowserErrors(errors)
  })
})

test('a cancelled report retries in place without retyping the seed', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  let release = () => {}
  const held = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route(/\/report[.-]worker-[^/]+\.js$/, async (route) => {
    await held
    await route.continue()
  })
  try {
    await openApp(page, { mode: 'analyze' })
    await page.getByRole('button', { name: /AAA-AAA-AAA/ }).click()
    await page.getByRole('button', { name: 'Cancel analysis' }).click()
    await expect(page.getByRole('alert')).toContainText('Analysis cancelled')
    await page.getByRole('button', { name: 'Retry analysis' }).click()
  } finally {
    release()
  }
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  await expect(seedTabs(page).getByRole('tab')).toHaveCount(1)
  expectNoBrowserErrors(errors)
})

test('Delete and Backspace move over an automatic separator', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, { mode: 'analyze' })
  const field = seedField(page)
  for (const [cursor, key, expected] of [
    [3, 'Delete', 'ABC-EFG-HI'],
    [4, 'Backspace', 'ABD-EFG-HI'],
  ] as const) {
    await field.fill('abcdefghi')
    await expect(field).toHaveValue('ABC-DEF-GHI')
    await field.evaluate((input, position) => {
      if (input instanceof HTMLInputElement)
        input.setSelectionRange(position, position)
    }, cursor)
    await field.press(key)
    await expect(field).toHaveValue(expected)
  }
  expectNoBrowserErrors(errors)
})

test('a failed formatter leaves manual entry usable when the connection returns', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, { mode: 'analyze' })
  const field = seedField(page)
  await expect(field).toBeVisible()
  await page.route('**/*.wasm', (route) => route.abort())
  await field.focus()
  await expect(page.getByRole('alert')).toContainText('automatic formatting')
  // Each edit retries the download. Keep it blocked through manual validation.
  const analyze = page.getByRole('button', { name: 'Analyze', exact: true })
  await field.fill('aaaaaaaaa')
  await expect(analyze).toBeDisabled()
  await field.fill('AAA-AAA-AAA')
  await expect(analyze).toBeEnabled()
  await page.unroute('**/*.wasm')
  await field.press('Enter')
  await expect(seedTitle(page)).toHaveText('AAA-AAA-AAA')
  expect(errors.page).toEqual([])
  expect(errors.console.filter((text) => !text.includes('net::'))).toEqual([])
})
