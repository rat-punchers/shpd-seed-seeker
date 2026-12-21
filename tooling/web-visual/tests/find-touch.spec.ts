import { expect, type Page, test } from '@playwright/test'
import { openApp, settleSearchResults } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'

test.use({ hasTouch: true, isMobile: true })

const start = (page: Page) =>
  page.getByRole('button', { name: 'Find seeds', exact: true })
const overflow = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - innerWidth)

for (const viewport of [
  { width: 320, height: 568 },
  { width: 390, height: 844 },
]) {
  test(`quick add and comparison stay usable at ${viewport.width}px with touch input`, async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await page.setViewportSize(viewport)
    await openApp(page)
    const input = page.getByLabel('Search all items')
    await expect(input).toBeInViewport()
    expect(await overflow(page)).toBe(0)
    const categories = page.getByRole('group', {
      name: 'Browse by item category',
    })
    const positions = await categories
      .getByRole('button')
      .evaluateAll((buttons) =>
        buttons.map((button) => button.getBoundingClientRect().top)
      )
    expect(positions).toHaveLength(6)
    expect(new Set(positions).size).toBe(1)
    await expect(
      page.getByRole('slider', { name: 'Floor limit' })
    ).toBeInViewport()
    await input.tap()
    await input.fill('frost wand')
    const entry = page.getByRole('option', { name: 'Wand of Frost' })
    await expect(entry).toBeInViewport()
    await entry.tap()
    const chip = page.locator('[data-slot=chip]')
    await expect(chip).toBeFocused()
    await expect(chip).toContainText('Wand of Frost')
    await expect(start(page)).toBeInViewport()
    await page.getByRole('button', { name: 'Compare floor limits' }).tap()
    const comparison = page.getByRole('region', {
      name: 'Estimated odds by floor limit',
    })
    const prison = comparison.getByRole('button', { name: /Prison Floor 9/ })
    await expect(prison).toContainText('1 in')
    // The last choice must be clear of the sticky Find action without
    // needing a second swipe after the comparison opens.
    const panel = await comparison.boundingBox()
    const estimate = await page.getByTestId('query-estimate').boundingBox()
    expect(panel).toBeTruthy()
    expect(estimate).toBeTruthy()
    if (panel && estimate)
      expect(panel.y + panel.height).toBeLessThanOrEqual(estimate.y)
    await prison.tap()
    await expect(prison).toHaveAttribute('aria-pressed', 'true')
    await expect(
      page.getByRole('slider', { name: 'Floor limit' })
    ).toHaveAttribute('aria-valuetext', '9')
    expect(await overflow(page)).toBe(0)
    await chip.tap()
    await expect(page.getByRole('dialog')).toBeVisible()
    expect(await overflow(page)).toBe(0)
    await page.getByRole('button', { name: 'Cancel' }).tap()
    await expect(chip).toBeFocused()
    await page.getByRole('button', { name: 'Reset search' }).tap()
    await page.getByText('Presets & files', { exact: true }).tap()
    await page.getByRole('button', { name: /Ethereal Chains By floor 4/ }).tap()
    await expect(chip).toContainText('Ethereal Chains')
    await expect(
      page.getByRole('slider', { name: 'Floor limit' })
    ).toHaveAttribute('aria-valuetext', '4')
    expectNoBrowserErrors(errors)
  })
}

test('a mobile search moves to results and returns to the inspected row after Analyze', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await openApp(page)
  await page.getByLabel('Search all items').fill('any ring')
  await page.getByRole('option', { name: 'Any ring', exact: true }).tap()
  await start(page).tap()
  await expect(page.getByRole('tab', { name: 'Results #1' })).toBeInViewport()
  await settleSearchResults(page, 20)
  const edit = page.getByRole('button', { name: 'Edit search' })
  await expect(edit).toBeInViewport()
  await edit.tap()
  await expect(
    page.getByRole('heading', { name: 'Find a seed' })
  ).toBeInViewport()
  await page.getByRole('button', { name: 'Results', exact: true }).tap()
  await expect(edit).toBeInViewport()
  const row = page.getByTestId('result-row').nth(18)
  const code = (await row.getByRole('heading').textContent())?.trim() ?? ''
  const open = row.getByRole('button', { name: `Analyze seed ${code}` })
  await open.tap()
  await expect(page.locator('[data-seed-title]')).toContainText(code)
  const back = page.getByRole('button', { name: 'Back to results' })
  await expect(back).toBeInViewport()
  await back.tap()
  await expect(open).toBeFocused()
  await expect(open).toBeInViewport()
  await expect(row).toHaveAttribute('data-selected', 'true')
  expect(await overflow(page)).toBe(0)
  expectNoBrowserErrors(errors)
})

test('a long item list opens suggestions above the field clear of the Find action', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 568 })
  await openApp(page, {
    query: JSON.stringify({
      max_depth: 24,
      auto_apply_trinket: true,
      requirements: [
        { kind: 'weapon', item: 'katana' },
        { kind: 'wand', item: 'wand_frost' },
        { kind: 'ring', item: 'ring_wealth' },
        { kind: 'armor', item: 'plate_armor' },
        { kind: 'ring', item: 'ring_haste' },
        { kind: 'wand', item: 'wand_fireblast' },
      ],
    }),
  })
  const input = page.getByLabel('Search all items')
  await input.evaluate((node) => node.scrollIntoView({ block: 'end' }))
  await input.tap()
  const list = page.getByRole('listbox')
  await expect(list).toBeInViewport({ ratio: 1 })
  await expect(list.getByRole('option').nth(3)).toBeInViewport({ ratio: 1 })
  const bounds = await list.boundingBox()
  const area = await input.boundingBox()
  if (!area || !bounds) throw new Error('The suggestions or field are hidden')
  expect(bounds.y + bounds.height).toBeLessThan(area.y)
  await input.fill('chalice')
  await list.getByRole('option', { name: 'Chalice of Blood' }).tap()
  await expect(page.locator('[data-slot=chip]').last()).toContainText(
    'Chalice of Blood'
  )
  await expect(list).toBeHidden()
  expect(await overflow(page)).toBe(0)
})

test('slash reveals the item field below a long draft when the results tab is open', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 568 })
  await openApp(page)
  const field = page.getByLabel('Search all items')
  await field.fill('any ring')
  await field.press('Enter')
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  await settleSearchResults(page)
  await page.getByRole('button', { name: 'Edit search' }).click()
  const names = [
    'katana',
    'plate armor',
    'ring of haste',
    'wand of frost',
    'wand of fireblast',
    'chalice of blood',
  ]
  const chips = page.locator('[data-slot=chip]')
  for (const [index, name] of names.entries()) {
    await field.fill(name)
    await field.press('Enter')
    // Saving moves focus to the new chip on the next animation frame.
    await expect(chips.nth(index + 1)).toBeFocused()
  }
  await expect(chips).toHaveCount(7)
  await page.getByRole('button', { name: 'Results', exact: true }).click()
  await page.keyboard.press('/')
  await expect(field).toBeFocused()
  await expect(field).toBeInViewport({ ratio: 1 })
  await expect(page.getByRole('option').first()).toBeInViewport({ ratio: 1 })
})
