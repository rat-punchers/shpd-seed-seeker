import { openApp, settleSearchResults } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { editItem, itemPicker } from './helpers/item-picker'
import { expect, type Page, test } from './helpers/test'

/** Opens Find with an empty query and adds one item row. */
async function openFindWithOneRow(page: Page) {
  await openApp(page, { mode: 'find', 'find-view': 'simple' })
  const search = page.getByLabel('Search all items')
  await search.fill('wealth ring')
  await search.press('Enter')
  await expect(itemPicker(page, 1)).toBeVisible()
}

test('the first match previews beside the list and a click previews another', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openFindWithOneRow(page)
  // Any ring by floor 24: every seed holds one, so results come at once.
  await editItem(page, 1, { item: 'Any ring', floor: 24 })
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  const second = page.getByTestId('result-row').nth(1)
  await settleSearchResults(page)

  const first = page.getByTestId('result-row').first()
  const code = (await first.getByRole('heading').textContent()) ?? ''
  expect(code).toMatch(/^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/)
  const preview = page.getByRole('complementary', { name: 'Seed preview' })
  await expect(preview.locator('[data-preview-seed]')).toHaveText(code)
  await expect(preview).toContainText('Result 1 of')
  await expect(preview.locator(`[data-seed-preview="${code}"]`)).toBeVisible()
  const secondCode = (await second.getByRole('heading').textContent()) ?? ''
  await second.getByRole('button', { name: `Preview ${secondCode}` }).click()
  await expect(preview.locator('[data-preview-seed]')).toHaveText(secondCode)
  await expect(second).toHaveAttribute('data-selected', 'true')

  await preview.getByRole('button', { name: 'Analyze seed' }).click()
  await expect(
    page
      .getByRole('tablist', { name: 'Mode' })
      .getByRole('tab', { name: 'Analyze' })
  ).toHaveAttribute('aria-selected', 'true')
  expectNoBrowserErrors(errors)
})

test('Ctrl+Enter starts and pauses a search, and leaving asks first', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  // Two rows that rarely meet, so the search is still scanning when paused.
  await openApp(page, {
    mode: 'find',
    'find-view': 'simple',
    query: JSON.stringify({
      auto_apply_trinket: true,
      max_depth: 4,
      requirements: [
        { kind: 'weapon', item: 'longsword', upgrade: { at_least: 3 } },
        { kind: 'ring', item: 'ring_wealth' },
      ],
    }),
  })
  await expect(itemPicker(page, 2)).toContainText('Ring of Wealth')
  await expect(page.getByTestId('query-estimate')).toContainText('1 in')

  await page.keyboard.press('Control+Enter')
  await expect(page.getByRole('button', { name: 'Pause search' })).toBeVisible()
  await expect(page.getByText('Searching', { exact: true })).toBeVisible()
  // The editor is unavailable while the search runs.
  await expect(itemPicker(page, 1)).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Edit search' })).toHaveCount(0)

  const dialog = page.waitForEvent('dialog')
  void page.close({ runBeforeUnload: true }).catch(() => undefined)
  const leave = await dialog
  expect(leave.type()).toBe('beforeunload')
  await leave.dismiss()
  expect(page.isClosed()).toBe(false)

  await page.keyboard.press('Control+Enter')
  await expect(page.getByText('Paused', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Edit search' }).click()
  await expect(itemPicker(page, 1)).toBeEnabled()
  expectNoBrowserErrors(errors)
})

for (const viewport of [
  { width: 1440, height: 1200 },
  { width: 390, height: 844 },
]) {
  test(`an impossible query explains why and cannot start at ${viewport.width}px`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport)
    const errors = collectBrowserErrors(page)
    await openFindWithOneRow(page)
    // Wand of Lightning +3 first generates on floor 7.
    await editItem(page, 1, {
      item: 'Wand of Lightning',
      upgrade: 3,
      floor: 6,
    })

    const alert = page
      .getByRole('alert')
      .filter({ hasText: 'Impossible query' })
    await expect(alert).toBeVisible()
    await expect(alert).toContainText(
      'Requirement 1 (Wand of lightning) needs floor 7 or later, beyond its floor limit.'
    )
    await expect(
      page.getByRole('button', { name: 'Find seeds', exact: true })
    ).toBeDisabled()
    await page.keyboard.press('Control+Enter')
    await expect(
      page.getByRole('heading', { name: 'Find a seed' })
    ).toBeVisible()

    // One floor deeper the query is possible again.
    await editItem(page, 1, { floor: 7 })
    await expect(alert).toBeHidden()
    await expect(
      page.getByRole('button', { name: 'Find seeds', exact: true })
    ).toBeEnabled()
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
    expect(overflow).toBeLessThanOrEqual(0)
    expectNoBrowserErrors(errors)
  })
}

test('the item picker filters by category and discards a cancelled draft', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.setViewportSize({ width: 320, height: 568 })
  await openApp(page, { mode: 'find', 'find-view': 'simple' })
  const add = page.getByRole('button', { name: 'Add item', exact: true })
  await add.click()
  const dialog = page.getByRole('dialog')
  const search = dialog.getByLabel('Search item 1')
  await expect(search).toBeFocused()
  await dialog.getByRole('radio', { name: 'Rings' }).click()
  await search.fill('frost wand')
  await expect(dialog.getByText(/No matching items/)).toBeVisible()
  await dialog.getByRole('radio', { name: 'All' }).click()
  await expect(dialog.getByRole('option')).toHaveText(['Wand of Frost'])
  await search.fill('frost wa')
  await search.press('Enter')
  await expect(dialog.getByRole('button', { name: /Change$/ })).toBeFocused()
  const fourth = dialog.getByRole('radio', { name: 'By floor 4' })
  await expect(fourth).toBeChecked()
  await fourth.press('ArrowDown')
  const ninth = dialog.getByRole('radio', { name: 'By floor 9' })
  await expect(ninth).toBeFocused()
  await ninth.press('Space')
  await expect(ninth).toBeChecked()
  expect(
    await dialog.evaluate((node) => node.scrollWidth - node.clientWidth)
  ).toBeLessThanOrEqual(0)
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(itemPicker(page, 1)).toHaveCount(0)
  await expect(add).toBeFocused()

  await add.click()
  await search.fill('wealth ring')
  await dialog.getByRole('option', { name: 'Ring of Wealth' }).click()
  await dialog.getByRole('button', { name: 'Add item' }).click()
  await expect(itemPicker(page, 1)).toContainText('Ring of Wealth')
  await page.getByRole('button', { name: 'Remove item 1' }).click()
  await expect(add).toBeFocused()
  expectNoBrowserErrors(errors)
})

test.describe('touch item picker', () => {
  test.use({ hasTouch: true, viewport: { width: 360, height: 640 } })

  test('browsing leaves the keyboard closed and changing families drops incompatible upgrades', async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await openApp(page, { mode: 'find', 'find-view': 'simple' })
    await page.getByRole('button', { name: 'Add item', exact: true }).tap()
    const dialog = page.getByRole('dialog')
    const search = dialog.getByLabel('Search item 1')
    await expect(search).toBeVisible()
    await expect(search).not.toBeFocused()
    await dialog.getByRole('radio', { name: 'Wands' }).tap()
    await dialog.getByRole('option', { name: 'Wand of Frost' }).tap()
    await dialog.getByRole('radio', { name: 'At least +2' }).tap()
    await dialog.getByRole('button', { name: /Change$/ }).tap()
    await search.fill('no such item')
    await dialog.getByRole('button', { name: 'Clear filter' }).tap()
    await expect(search).toHaveValue('')
    await dialog.getByRole('radio', { name: 'Trinkets' }).tap()
    await dialog.getByRole('option').first().tap()
    await expect(dialog.getByText('Minimum upgrade')).toHaveCount(0)
    await dialog.getByRole('button', { name: 'Add item' }).tap()
    await expect(itemPicker(page, 1)).toContainText('By floor 4')
    await expect(itemPicker(page, 1)).not.toContainText('At least +2')
    expectNoBrowserErrors(errors)
  })
})

test('a cursed match keeps its green check, red slot and skull badge', async ({
  page,
}) => {
  const query = {
    max_depth: 14,
    requirements: [{ kind: 'armor', item: 'plate_armor', upgrade: 3 }],
  }
  // The real report has cursed +3 plate armor in a tomb on floor 12.
  const search = {
    state: 'completed',
    query,
    queryJson: JSON.stringify(query),
    matches: [{ code: 'EDP-SWA-ZRD', value: 864261361057 }],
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
  const floor = page.locator('[data-floor-depth="12"]')
  const armor = floor.getByRole('button', {
    name: /Plate armor of corrosion \+3, cursed, matches the query/i,
  })
  await expect(armor).toHaveCSS('background-color', 'rgb(114, 41, 35)')
  await expect(armor.locator('.preview-check')).toBeVisible()
  const source = floor.locator('.match-source').filter({ hasText: 'Tomb' })
  const badge = source.getByText('Cursed', { exact: true })
  await expect(badge).toBeVisible()
  await expect(badge.locator('.curse-mark')).toBeVisible()
  await expect(floor.getByText('Floor 12', { exact: true })).toHaveCSS(
    'color',
    'rgb(241, 244, 239)'
  )
  await armor.click()
  const detail = page.locator('[data-slot="item-detail"]')
  await expect(detail).toContainText('Cursed')
  await expect(detail.locator('.curse-mark')).toBeVisible()
  await expect(detail).toContainText('Matches the query')
})

test('a matching Catalyst offer leads its floor and stands out in the offers', async ({
  page,
}) => {
  const query = {
    max_depth: 4,
    requirements: [{ item: 'dimensional_sundial' }],
  }
  const search = {
    state: 'completed',
    query,
    queryJson: JSON.stringify(query),
    matches: [{ code: 'AAA-AAA-AAA', value: 0 }],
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
  const preview = page.getByRole('complementary', { name: 'Seed preview' })
  await expect(
    preview.getByRole('heading', { name: 'Dimensional Sundial' })
  ).toBeVisible()
  await expect(
    preview.getByRole('button', { name: /^Magical catalyst/ })
  ).toHaveCount(0)
  const offers = preview.getByRole('list', { name: 'Catalyst offers' })
  await expect(offers.getByRole('listitem')).toHaveCount(4)
  await expect(offers.locator('[data-matched]')).toHaveText(
    'Dimensional Sundial, matches the query'
  )
})
