import type { Locator, Page } from '@playwright/test'

/** The header button, whose name also reports connected devices. */
export const settingsButton = (page: Page): Locator =>
  page.getByRole('button', { name: /^Settings/ })

/** Opens Settings and returns one of its sections. */
export async function openSettingsPage(
  page: Page,
  section: 'Performance' | 'Environments'
): Promise<Locator> {
  const button = settingsButton(page)
  if ((await button.getAttribute('aria-pressed')) !== 'true')
    await button.click()
  return page.getByRole('region', { name: section, exact: true })
}

export const closeSettings = (page: Page) =>
  page.getByRole('button', { name: 'Close settings' }).click()
