import { expect, type Page } from '@playwright/test'

/** The web app's localStorage prefix (web/src/config.ts). */
export const STORAGE_PREFIX = 'seed-seeker-v2-'

/**
 * Opens the app on a clean slate: light theme, reduced motion, and only the
 * given localStorage entries (keys without the prefix). Storage is cleared
 * once per test, so reloads keep what the app wrote. The GPU is off unless
 * `storage` says otherwise, so no spec depends on the machine's GPU.
 */
export async function openApp(
  page: Page,
  storage: Record<string, string> = {}
): Promise<void> {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' })
  await page.addInitScript(
    ({ prefix, entries }) => {
      const marker = `${prefix}visual-test-initialized`
      if (sessionStorage.getItem(marker) === 'true') return
      localStorage.clear()
      for (const [key, value] of Object.entries(entries)) {
        localStorage.setItem(prefix + key, value)
      }
      sessionStorage.setItem(marker, 'true')
    },
    { prefix: STORAGE_PREFIX, entries: { gpu: 'off', ...storage } }
  )
  await page.goto('/')
}

/** Freeze the results before reading their order. */
export async function settleSearchResults(
  page: Page,
  count = 2
): Promise<void> {
  await expect(page.getByTestId('result-row').nth(count - 1)).toBeVisible()
  // The search can hit its result limit between rendering a row and pausing.
  await page
    .getByRole('button', { name: 'Pause search', exact: true })
    .evaluateAll(([button]) => {
      // A narrow panel only renders the first word of the label.
      if (
        button instanceof HTMLButtonElement &&
        !button.disabled &&
        button.getAttribute('aria-label') === 'Pause search'
      )
        button.click()
    })
  await expect(page.getByText(/^(Paused|Completed)$/)).toBeVisible()
}
