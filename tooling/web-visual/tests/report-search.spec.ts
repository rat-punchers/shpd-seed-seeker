import { expect, test } from '@playwright/test'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'

test('search jumps to an exact drop, finds a landmark and returns to the seed', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.goto('/analyze?seed=AAA-AAA-AAA')
  const trigger = page.getByRole('button', { name: 'Search report' })
  const search = page.getByRole('combobox', { name: 'Search this seed' })
  const dialog = page.getByRole('dialog', { name: 'Search report' })
  await expect(trigger).toBeVisible()
  await page.keyboard.press('/')
  await expect(search).toBeFocused()
  await search.fill('missing item')
  await expect(dialog).toContainText('No matches in this report')
  await search.fill('healing potion shop prison')
  await expect(dialog.getByRole('option')).toHaveCount(3)
  await search.press('ArrowDown')
  await search.press('Enter')

  const shop = page
    .locator('[data-floor-depth="6"]')
    .getByRole('region', { name: 'Shop' })
  const healing = shop.getByRole('button', { name: /Potion of healing/ })
  await expect(healing.nth(1)).toBeFocused()
  await expect(healing.nth(1)).toBeInViewport()
  await expect(page.locator('[data-slot="item-detail"]')).toContainText(
    'Floor 6, Shop'
  )
  await page.keyboard.press('/')
  await expect(search).toHaveValue('healing potion shop prison')
  await search.fill('secret laboratory')
  await expect(dialog.getByRole('option')).toContainText('Alchemy pot')
  await search.press('Enter')
  await expect(page.locator('[data-rail-depth="17"]')).toHaveAttribute(
    'aria-current',
    'location'
  )
  await expect(
    page.locator('[data-floor-depth="17"] [data-alchemy-pot]')
  ).toBeInViewport()

  await page.getByRole('button', { name: 'Back to seed' }).click()
  await expect(page.locator('[data-seed-title]')).toBeFocused()
  await expect(page.locator('[data-seed-title]')).toBeInViewport()
  const first = page.locator('[data-rail-depth="1"]')
  await first.focus()
  await first.press('ArrowRight')
  await expect(page.locator('[data-rail-depth="2"]')).toBeFocused()
  await page.keyboard.press('End')
  const last = page.locator('[data-rail-depth="24"]')
  await expect(last).toBeFocused()
  await last.press('Enter')
  await expect(page.locator('[data-floor-depth="24"]')).toBeInViewport()
  await expect(last).toHaveAttribute('aria-current', 'location')
  expectNoBrowserErrors(errors)
})

test.describe('on a narrow phone', () => {
  test.use({ viewport: { width: 320, height: 568 }, hasTouch: true })

  test('an unidentified gem finds the right treasure and its details fit', async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await page.goto('/analyze?seed=AAA-AAA-AAA')
    await page.getByRole('button', { name: 'Search report' }).tap()
    await page
      .getByRole('combobox', { name: 'Search this seed' })
      .fill('quartz')
    await page.getByRole('option', { name: /Ring of arcana/i }).tap()
    const panel = page.locator('[data-slot="item-detail"]')
    await expect(panel).toContainText('Floor 19, Vault Treasure')
    await expect(panel).toBeInViewport({ ratio: 1 })
    await panel.getByRole('button', { name: 'Close details' }).tap()
    await expect(panel).toHaveCount(0)
    await expect(page.locator('[data-rail-depth="19"]')).toBeInViewport()
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
    expect(overflow).toBeLessThanOrEqual(0)
    expectNoBrowserErrors(errors)
  })
})
