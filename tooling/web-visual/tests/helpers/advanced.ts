import type { Locator, Page } from '@playwright/test'

/** Opens a select (`trigger`, a combobox) and picks the option named `name`. */
export async function selectOption(
  page: Page,
  trigger: Locator,
  name: string
): Promise<void> {
  await trigger.click()
  await page.getByRole('option', { name, exact: true }).click()
}

/** Loads an included preset by name. */
export async function loadPreset(page: Page, name: string): Promise<void> {
  await openPresets(page)
  await page
    .getByRole('list', { name: 'Included presets' })
    .getByRole('button', { name })
    .click()
}

// A closing select can still hide the rest of the page from role queries.
// Read the native disclosure state before deciding to toggle it.
async function openPanel(page: Page, label: string) {
  const summary = page.locator('summary').filter({ hasText: label })
  if (!(await summary.evaluate((node) => node.closest('details')?.open)))
    await summary.click()
}

export const openPresets = (page: Page) => openPanel(page, 'Presets & files')

export const openOptions = (page: Page) => openPanel(page, 'More options')

/** The heading button that opens or closes a collapsible section. */
export const sectionToggle = (page: Page, name: string): Locator =>
  page
    .getByRole('region', { name, exact: true })
    .locator('[data-slot="collapsible-trigger"]')
