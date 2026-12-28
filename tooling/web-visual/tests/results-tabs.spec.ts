import { openApp, settleSearchResults } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { expect, type Page, test } from './helpers/test'

const resultsTabs = (page: Page) =>
  page.getByRole('tablist', { name: 'Results', exact: true })
const seedTabs = (page: Page) =>
  page.getByRole('tablist', { name: 'Open seeds' })
const modeTab = (page: Page, name: 'Analyze' | 'Find') =>
  page.getByRole('tablist', { name: 'Mode' }).getByRole('tab', { name })
const seedTitle = (page: Page) => page.locator('[data-seed-title]')
const cardCode = async (page: Page, index: number) =>
  (await page
    .getByTestId('result-row')
    .nth(index)
    .getByRole('heading')
    .textContent()) ?? ''

test('results tabs keep their searches, survive a reload and name the Analyze tab', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, {
    mode: 'find',
    query: JSON.stringify({
      auto_apply_trinket: true,
      max_depth: 24,
      requirements: [{ kind: 'ring' }],
    }),
  })
  await expect(page.getByLabel('Search all items')).toBeVisible()
  await expect(resultsTabs(page)).toHaveCount(0)
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  await expect(
    resultsTabs(page).getByRole('tab', { name: 'Results #1' })
  ).toHaveAttribute('aria-selected', 'true')
  await settleSearchResults(page, 3)
  const first = await cardCode(page, 0)
  const third = await cardCode(page, 2)

  await page
    .getByTestId('result-row')
    .first()
    .getByRole('button', { name: 'Analyze seed' })
    .click()
  await expect(seedTabs(page).getByRole('tab')).toHaveText(['Results #1'])
  await expect(seedTitle(page)).toHaveText(first)

  await modeTab(page, 'Find').click()
  await page.getByRole('button', { name: 'New results tab' }).click()
  await expect(
    resultsTabs(page).getByRole('tab', { name: 'Results #2' })
  ).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('heading', { name: 'Find a seed' })).toBeVisible()
  await resultsTabs(page).getByRole('tab', { name: 'Results #1' }).click()
  await expect(page.getByTestId('result-row').first()).toHaveText(
    new RegExp(first)
  )

  await page.reload()
  for (const id of [1, 2]) {
    const tab = resultsTabs(page).getByRole('tab', { name: `Results #${id}` })
    await expect(tab).toContainText(`#${id}`)
    await expect(tab).not.toContainText('Results')
  }
  await expect(page.getByTestId('result-row').first()).toHaveText(
    new RegExp(first)
  )
  // Another seed of the same results replaces the seed in its Analyze tab.
  await page
    .getByTestId('result-row')
    .nth(2)
    .getByRole('button', { name: 'Analyze seed' })
    .click()
  await expect(seedTabs(page).getByRole('tab')).toHaveText(['Results #1'])
  await expect(seedTitle(page)).toHaveText(third)
  expectNoBrowserErrors(errors)
})

test('a search shows on the Find tab from Analyze and resumes after a reload', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  // Two rows that rarely meet, so the search is still scanning.
  await openApp(page, {
    mode: 'find',
    query: JSON.stringify({
      auto_apply_trinket: true,
      max_depth: 4,
      requirements: [
        { kind: 'weapon', item: 'longsword', upgrade: { at_least: 3 } },
        { kind: 'ring', item: 'ring_wealth' },
      ],
    }),
  })
  await expect(page.getByTestId('query-estimate')).toContainText('1 in')
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  const status = page.getByRole('status').filter({ hasText: /^Searching$/ })
  await expect(status).toBeVisible()

  await modeTab(page, 'Analyze').click()
  await expect(page.getByTestId('find-searching')).toBeVisible()
  await expect(modeTab(page, 'Find')).toHaveAccessibleName(/searching/)
  // Let a progress save land, then leave mid-search.
  await page.waitForTimeout(1_500)
  page.on('dialog', (dialog) => void dialog.accept())
  await page.reload()

  await expect(page.getByTestId('find-searching')).toHaveCount(0)
  await modeTab(page, 'Find').click()
  const paused = page.getByRole('status').filter({ hasText: /^Paused$/ })
  await expect(paused).toBeVisible()
  const tested = async () => {
    const title = await page
      .locator('[title$=" seeds tested"]')
      .getAttribute('title')
    return Number(title?.replace(/\D/g, ''))
  }
  const saved = await tested()
  expect(saved).toBeGreaterThan(0)
  await page.getByRole('button', { name: 'Resume search', exact: true }).click()
  await expect(status).toBeVisible()
  await expect.poll(tested).toBeGreaterThan(saved)
  await page.getByRole('button', { name: 'Pause search', exact: true }).click()
  await expect(paused).toBeVisible()
  expect(await tested()).toBeGreaterThan(saved)
  expectNoBrowserErrors(errors)
})

test('on a narrow screen deleting a results tab and undoing restores the search and focus', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 568 })
  const errors = collectBrowserErrors(page)
  await openApp(page)
  await page.getByLabel('Search all items').fill('any ring')
  await page.getByRole('option', { name: 'Any ring', exact: true }).click()
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  await settleSearchResults(page)
  const first = await cardCode(page, 0)
  const add = page.getByRole('button', { name: 'New results tab' })
  for (let i = 0; i < 4; i++) await add.click()
  const tabs = resultsTabs(page)
  const tab = (id: number) => tabs.getByRole('tab', { name: `Results #${id}` })
  await expect(tab(5)).toBeFocused()
  await expect(
    page.getByRole('button', { name: 'Close Results #5' })
  ).toBeInViewport()
  await expect(tabs.getByRole('button')).toHaveCount(0)
  await tab(5).press('ArrowLeft')
  await expect(tab(4)).toBeFocused()
  await tab(4).press('Home')
  await expect(tab(1)).toBeFocused()
  await tab(1).press('Delete')
  await expect(tab(1)).toHaveCount(0)
  await expect(tab(2)).toBeFocused()
  await page.getByRole('button', { name: 'Undo', exact: true }).click()
  await expect(tab(1)).toBeFocused()
  await expect(tab(1)).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByTestId('result-row').first()).toContainText(first)
  await expect(
    page.getByRole('button', { name: 'Close Results #1' })
  ).toBeInViewport()
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
  ).toBe(0)
  expectNoBrowserErrors(errors)
})

test('a paused search can be cleared before its first match and restored from the editor', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  const query = { max_depth: 14, requirements: [{ item: 'plate_armor' }] }
  const search = {
    state: 'cancelled',
    query,
    queryJson: JSON.stringify(query),
    tested: 125,
    elapsed: 2_000,
    segments: [[{ startSeed: 0, endSeedExclusive: 1000 }]],
    workerScanned: { 0: [125] },
    total: 1000,
  }
  await openApp(page, {
    mode: 'find',
    query: JSON.stringify(query),
    'results-tabs': JSON.stringify({
      version: 1,
      activeId: 1,
      nextId: 2,
      tabs: [{ id: 1, search }],
    }),
  })
  const resume = page.getByRole('button', { name: 'Resume search' })
  await expect(resume).toBeEnabled()
  await expect(page.getByText('Paused', { exact: true })).toHaveCSS(
    'color',
    'rgb(242, 244, 233)'
  )
  await expect(page.getByTestId('result-row')).toHaveCount(0)
  await page.getByRole('button', { name: 'Clear results' }).click()
  const editor = page.getByRole('region', { name: 'Search setup' })
  await expect(editor).toContainText('Plate Armor')
  await expect(resume).toHaveCount(0)
  const undo = editor.getByRole('button', { name: 'Undo', exact: true })
  await expect(undo).toBeFocused()
  await undo.click()
  await expect(resume).toBeEnabled()
  await expect(page.getByTitle('125 seeds tested')).toBeVisible()
  expectNoBrowserErrors(errors)
})
