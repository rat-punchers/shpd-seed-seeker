import {
  loadPreset,
  openOptions,
  openPresets,
  sectionToggle,
} from './helpers/advanced'
import { openApp } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { expect, test } from './helpers/test'

test('Share and Copy JSON select their output for manual copying if clipboard access is blocked', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { value: undefined })
  })
  await openApp(page)
  await loadPreset(page, 'Necromancer')
  for (const name of ['Share this search', 'Copy JSON']) {
    const trigger = page.getByRole('button', { name })
    await trigger.click()
    const dialog = page.getByRole('dialog')
    const field = dialog.getByRole('textbox')
    await expect(field).toBeFocused()
    const text = await field.inputValue()
    expect(
      await field.evaluate((node: HTMLTextAreaElement) => [
        node.selectionStart,
        node.selectionEnd,
      ])
    ).toEqual([0, text.length])
    if (name === 'Copy JSON') {
      expect(JSON.parse(text)).toMatchObject({
        max_depth: 14,
        wandmaker_quest: 'corpse_dust',
        requirements: [
          { item: 'wand_corruption', upgrade: 3 },
          { kind: 'melee_weapon', tier: { exact: 5 }, upgrade: 3 },
          { item: 'plate_armor', upgrade: 3 },
        ],
      })
    } else {
      expect(new URL(text).pathname).toBe('/find/advanced')
      expect(new URL(text).hash.startsWith('#q=')).toBe(true)
    }
    await page.keyboard.press('Escape')
    await expect(trigger).toBeFocused()
  }
  expectNoBrowserErrors(errors)
})

test('named presets distinguish saving from replacing and can recover the last change', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.setViewportSize({ width: 320, height: 568 })
  await openApp(page)
  const trigger = page.getByRole('button', { name: 'Save…' })
  const input = page.getByLabel('Preset name')
  const name = 'Necromancer with quest and armor '.repeat(4).trim()
  await loadPreset(page, 'Necromancer')
  await openPresets(page)
  await trigger.click()
  await input.fill(name)
  await input.press('Enter')
  await expect(trigger).toBeFocused()
  const list = page.getByRole('list', { name: 'Saved presets' })
  const preset = list.getByRole('button', { name, exact: true })
  await expect(preset).toBeVisible()
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth)
  ).toBeLessThanOrEqual(320)
  await loadPreset(page, 'Blood Berserker')
  await openPresets(page)
  await trigger.click()
  await input.fill(name.toLowerCase())
  await page.getByRole('button', { name: 'Replace', exact: true }).click()
  const undo = page.getByRole('button', { name: 'Undo preset change' })
  await undo.click()
  await preset.click()
  await expect(page.locator('[data-slot=chip]').first()).toContainText(
    'Wand of Corruption'
  )
  await openPresets(page)
  await list.getByRole('button', { name: /Delete preset/ }).click()
  await expect(list).toHaveCount(0)
  await expect(undo).toBeFocused()
  await undo.click()
  await expect(preset).toBeVisible()
  await page.reload()
  await openPresets(page)
  await expect(preset).toBeVisible()
  await trigger.click()
  await input.fill('Discard me')
  await input.press('Escape')
  await expect(input).toBeHidden()
  await expect(trigger).toBeFocused()
  expectNoBrowserErrors(errors)
})

test('adding a custom floor protects its scope and undo restores the previous limit', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  await page.getByRole('button', { name: 'Limit to floor 4 Sewers' }).click()
  const search = page.getByLabel('Search all items')
  await search.fill('wealth ring')
  await search.press('Enter')
  await openOptions(page)
  await sectionToggle(page, 'Rooms and feelings').click()
  await page.getByRole('button', { name: 'Add floor filter' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Floor', { exact: true }).selectOption('17')
  await dialog.getByLabel('Feeling', { exact: true }).selectOption('dark')
  await dialog.getByRole('combobox', { name: 'All of these rooms' }).click()
  await page.getByLabel('Search all of these rooms').fill('garden')
  await page.getByRole('option', { name: 'Garden', exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(dialog).toContainText(
    'Saving will raise the floor limit from 4 to 17.'
  )
  await dialog.getByRole('button', { name: 'Add filter' }).click()
  const filter = page.getByRole('button', { name: /Edit floor 17 filter/ })
  await expect(filter).toContainText('dark floor · garden')
  const slider = page.getByRole('slider', { name: 'Floor limit' })
  await expect(slider).toHaveAttribute('aria-valuetext', '17')
  await page.getByRole('button', { name: 'Compare floor limits' }).click()
  const comparison = page.getByRole('region', {
    name: 'Estimated odds by floor limit',
  })
  await expect(
    comparison.getByRole('button', { name: /Floor 4/ })
  ).toBeDisabled()
  await comparison.getByRole('button', { name: /Floor 20/ }).click()
  await expect(slider).toHaveAttribute('aria-valuetext', '20')
  await expect(filter).toBeVisible()
  const undo = page.getByRole('button', { name: 'Undo search edit' })
  await undo.click()
  await expect(slider).toHaveAttribute('aria-valuetext', '17')
  await undo.click()
  await expect(slider).toHaveAttribute('aria-valuetext', '4')
  await expect(filter).toHaveCount(0)
  expectNoBrowserErrors(errors)
})
