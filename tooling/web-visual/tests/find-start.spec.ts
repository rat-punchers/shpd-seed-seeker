import { openApp, settleSearchResults } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { expect, type Page, test } from './helpers/test'

const quick = (page: Page) =>
  page.getByRole('combobox', { name: 'Search all items' })
const start = (page: Page) =>
  page.getByRole('button', { name: 'Find seeds', exact: true })
const chip = (page: Page) => page.locator('[data-slot=chip]')
const comparison = (page: Page) =>
  page.getByRole('region', { name: 'Estimated odds by floor limit' })

test('a fresh editor loads only the small editor engine and keeps shortcuts local to the active control', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  const wasm: string[] = []
  const workers: string[] = []
  page.on('request', (request) => {
    if (request.url().endsWith('.wasm')) wasm.push(request.url())
  })
  page.on('worker', (worker) => workers.push(worker.url()))
  await openApp(page)
  await expect(quick(page)).toHaveAttribute('aria-expanded', 'false')
  await expect(start(page)).toBeDisabled()
  await page.keyboard.press('?')
  const guide = page.getByRole('dialog', { name: 'Seed Seeker guide' })
  await expect(guide).toContainText('Undo a search edit')
  await page.keyboard.press('Escape')
  await expect(guide).toBeHidden()
  await page.keyboard.press('/')
  await expect(quick(page)).toBeFocused()
  await quick(page).fill('wealth ring')
  await expect(page.getByRole('option')).toHaveText(['Ring of Wealth'])
  await expect(quick(page)).toHaveAttribute('aria-expanded', 'true')
  expect(wasm).toHaveLength(1)
  expect(wasm[0]).toContain('seedfinder_editor_bg')
  expect(workers).toEqual([])
  await quick(page).press('Enter')
  await expect(chip(page)).toBeFocused()
  await expect(chip(page)).toContainText('Ring of Wealth')
  await expect(comparison(page)).toHaveCount(0)
  expect(workers).toHaveLength(0)
  await page.getByRole('button', { name: 'Compare floor limits' }).click()
  await expect(
    comparison(page).getByRole('button', { name: /Sewers Floor 4/ })
  ).toContainText('1 in')
  expect(wasm.some((url) => url.includes('seedfinder_bg'))).toBe(true)
  expect(workers.every((url) => url.includes('floor-odds'))).toBe(true)
  await page.keyboard.press('Control+z')
  await expect(chip(page)).toHaveCount(0)
  await page.keyboard.press('Control+Shift+z')
  await expect(chip(page)).toHaveCount(1)
  await page.getByRole('button', { name: 'Reset search' }).click()
  await expect(chip(page)).toHaveCount(0)
  await page.getByRole('button', { name: 'Undo search edit' }).click()
  await expect(chip(page)).toHaveCount(1)
  await quick(page).fill('nothing matches this')
  await expect(page.getByText(/No items found/)).toBeVisible()
  await quick(page).press('Enter')
  await expect(quick(page)).toBeFocused()
  await expect(chip(page)).toHaveCount(1)
  await quick(page).press('Escape')
  await expect(quick(page)).toHaveAttribute('aria-expanded', 'false')
  await expect(quick(page)).toBeFocused()
  await quick(page).press('Control+Enter')
  await expect(start(page)).toBeEnabled()
  await quick(page).press('Tab')
  await expect(page.getByRole('listbox')).toHaveCount(0)
  expectNoBrowserErrors(errors)
})

test('the category shortcut opens the right sheet and the board menu returns keyboard focus', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  await page.getByRole('button', { name: 'Wands', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await expect(
    dialog.getByRole('radio', { name: 'Wand', exact: true })
  ).toBeChecked()
  await dialog.getByRole('combobox', { name: 'Item' }).click()
  await page.getByLabel('Search item', { exact: true }).fill('frost')
  await page.getByRole('option', { name: 'Wand of Frost' }).click()
  await expect(dialog.getByRole('combobox', { name: 'Item' })).toContainText(
    'Wand of Frost'
  )
  await page.keyboard.press('Control+Enter')
  await expect(dialog).toBeHidden()
  await expect(chip(page)).toBeFocused()
  await expect(start(page)).toBeEnabled()
  await chip(page).press('Shift+F10')
  const menu = page.getByRole('menu')
  await expect(menu.getByRole('menuitem', { name: /Edit/ })).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await expect(menu.getByRole('menuitem', { name: /Remove/ })).toBeFocused()
  await page.keyboard.press('Home')
  await expect(menu.getByRole('menuitem', { name: /Edit/ })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(
    page.getByRole('button', { name: /Actions for Wand of Frost/ })
  ).toBeFocused()
  expectNoBrowserErrors(errors)
})

test('each region tap can be undone and a continuous floor slider drag takes just one undo', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const slider = page.getByRole('slider', { name: 'Floor limit' })
  await page.getByRole('button', { name: 'Limit to floor 9 Prison' }).click()
  await page.getByRole('button', { name: 'Limit to floor 14 Caves' }).click()
  await page.keyboard.press('Control+z')
  await expect(slider).toHaveAttribute('aria-valuetext', '9')
  const track = await page
    .locator('[data-slot=slider-track]')
    .first()
    .boundingBox()
  const thumb = await slider.boundingBox()
  if (!track || !thumb) throw new Error('Missing floor slider')
  await page.mouse.move(thumb.x + thumb.width / 2, thumb.y + thumb.height / 2)
  await page.mouse.down()
  await page.mouse.move(track.x + track.width, track.y + track.height / 2, {
    steps: 15,
  })
  await page.mouse.up()
  await expect(slider).toHaveAttribute('aria-valuetext', '24')
  await page.keyboard.press('Control+z')
  await expect(slider).toHaveAttribute('aria-valuetext', '9')
  await page.keyboard.press('Control+z')
  await expect(slider).toHaveAttribute('aria-valuetext', '24')
  expectNoBrowserErrors(errors)
})

test('a failed engine download can be retried without losing the chosen search', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  const engine = '**/assets/seedfinder_bg-*.wasm'
  await page.route(engine, (route) => route.abort('failed'))
  await openApp(page)
  await page.getByRole('button', { name: 'Limit to floor 4 Sewers' }).click()
  await quick(page).fill('wealth ring')
  await quick(page).press('Enter')
  await expect(page.getByRole('alert')).toContainText(
    'Couldn’t load the engine'
  )
  await expect(chip(page)).toContainText('Ring of Wealth')
  await page.unroute(engine)
  await start(page).click()
  await settleSearchResults(page)
  await expect(page.getByText('Couldn’t load the engine')).toBeHidden()
  await page.getByRole('button', { name: 'Edit search' }).click()
  await expect(chip(page)).toContainText('Ring of Wealth')
  expect(errors.page).toEqual([])
  expect(
    errors.console.filter((message) => !message.includes('ERR_FAILED'))
  ).toEqual([])
})

test('the root respects Simple and a direct Advanced link still opens the full editor', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page, { 'find-view': 'simple' })
  await expect(page.getByRole('tab', { name: 'Simple' })).toHaveAttribute(
    'aria-selected',
    'true'
  )
  await quick(page).fill('frost wand')
  await quick(page).press('Enter')
  await expect(page.locator('[data-item-index="0"]')).toBeFocused()
  await page.goto('/find/advanced')
  await expect(page.getByRole('tab', { name: 'Advanced' })).toHaveAttribute(
    'aria-selected',
    'true'
  )
  await expect(chip(page)).toContainText('Wand of Frost')
  await page.goto('/find')
  await expect(page.getByRole('tab', { name: 'Simple' })).toHaveAttribute(
    'aria-selected',
    'true'
  )
  expectNoBrowserErrors(errors)
})

test('slash from a result goes straight to item search and keeps the selected seed', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  await quick(page).fill('any ring')
  await quick(page).press('Enter')
  await start(page).click()
  await settleSearchResults(page)
  const row = page.getByTestId('result-row').nth(1)
  const preview = row.getByRole('button', { name: /^Preview / })
  const seed = (await preview.textContent()) ?? ''
  await preview.click()
  // The hidden query must not accept edits while the user browses results.
  await page.keyboard.press('Control+z')
  await page.keyboard.press('/')
  await expect(chip(page)).toContainText('Any ring')
  await expect(quick(page)).toBeFocused()
  await expect(quick(page)).toHaveAttribute('aria-expanded', 'true')
  await quick(page).fill('frost wand')
  await quick(page).press('Escape')
  await page.getByRole('button', { name: 'Results', exact: true }).click()
  await expect(row).toHaveAttribute('data-selected', 'true')
  await expect(page.locator('[data-preview-seed]')).toHaveText(seed)
  await expect(page.getByRole('tab', { name: 'Results #1' })).toBeFocused()
  expectNoBrowserErrors(errors)
})

test('a preset keeps its exact limit between regions and undo restores its selection', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const tools = page.locator('summary').filter({ hasText: 'Presets & files' })
  await tools.press('Enter')
  const list = page.getByRole('list', { name: 'Included presets' })
  const build = list.getByRole('button', { name: /DISINTEGRATE By floor 19/ })
  await build.press('Enter')
  await expect(tools).toBeFocused()
  await expect(tools).toContainText('DISINTEGRATE')
  const slider = page.getByRole('slider', { name: 'Floor limit' })
  await expect(slider).toHaveAttribute('aria-valuetext', '19')
  const city = page.getByRole('button', { name: 'Limit to floor 20 City' })
  await expect(city).toHaveAttribute('aria-pressed', 'false')
  await city.click()
  await expect(city).toHaveAttribute('aria-pressed', 'true')
  await expect(tools).not.toContainText('DISINTEGRATE')
  await page.keyboard.press('Control+z')
  await expect(slider).toHaveAttribute('aria-valuetext', '19')
  await tools.click()
  await expect(build).toHaveAttribute('aria-current', 'true')
  await page.keyboard.press('Control+z')
  await expect(build).toHaveAttribute('aria-current', 'false')
  await expect(chip(page)).toHaveCount(0)
  expectNoBrowserErrors(errors)
})
