import { expect, type Page } from '@playwright/test'

/** Simple row `number`'s item picker: opens the limits for the current item. */
export const itemPicker = (page: Page, number: number) =>
  page.getByRole('button', { name: new RegExp(`^Item ${number},`) })

/**
 * Edits Simple row `number` through its picker: searches for and picks
 * `item` (an option's visible name), then sets the upgrade and floor in the
 * dialog and saves the changes.
 */
export async function editItem(
  page: Page,
  number: number,
  edit: { item?: string; upgrade?: number; floor?: number }
): Promise<void> {
  await itemPicker(page, number).click()
  const dialog = page.getByRole('dialog')
  if (edit.item) {
    await dialog.getByRole('button', { name: /Change$/ }).click()
    const search = dialog.getByLabel(`Search item ${number}`)
    await search.fill(edit.item)
    await page.getByRole('option', { name: edit.item, exact: true }).click()
  }
  if (edit.upgrade !== undefined)
    await page
      .getByRole('radio', { name: `At least +${edit.upgrade}`, exact: true })
      .click()
  if (edit.floor !== undefined)
    await page
      .getByRole('radio', { name: `By floor ${edit.floor}`, exact: true })
      .click()
  await dialog.getByRole('button', { name: 'Save changes' }).click()
  await expect(dialog).toBeHidden()
}
