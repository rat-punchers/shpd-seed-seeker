import { openApp } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { expect, test } from './helpers/test'

test('the extra-copy toggle survives a reload and can be turned off', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await openApp(page, {
    query: JSON.stringify({
      max_depth: 19,
      auto_apply_trinket: true,
      requirements: [
        { item: 'wand_disintegration', upgrade: 4 },
        { item: 'wand_disintegration' },
        { item: 'wand_disintegration' },
        { item: 'ring_energy', upgrade: 2 },
        { item: 'eye_of_newt' },
        { item: 'mail_armor', upgrade: 3, max_depth: 4 },
      ],
    }),
  })
  const sheet = page.getByRole('dialog')
  const allowCopies = sheet.getByRole('switch', {
    name: 'Allow matching extra copies',
  })
  await page
    .getByRole('button', { name: 'Custom item', exact: true })
    .first()
    .click()
  await sheet.getByRole('radio', { name: 'Wand' }).click()
  await sheet.getByRole('radio', { name: 'At least' }).click()
  await sheet.getByRole('slider', { name: 'Minimum upgrade' }).press('Home')
  await expect(allowCopies).not.toBeChecked()
  await allowCopies.click()
  await expect(allowCopies).toBeChecked()
  await sheet.getByRole('button', { name: 'Add Requirement' }).click()
  const wand = page
    .locator('[data-slot="chip"]')
    .filter({ hasText: 'Any wand' })
  await expect(wand).toContainText('≥+1')
  await page.reload()
  await expect(wand).toContainText('Copies OK')
  await expect(page.getByTestId('query-estimate')).toContainText(
    'Match probability'
  )
  await wand.click()
  await expect(allowCopies).toBeChecked()
  await expect(
    sheet.getByRole('slider', { name: 'Minimum upgrade' })
  ).toHaveAttribute('aria-valuetext', '1')
  await allowCopies.click()
  await sheet.getByRole('button', { name: 'Save Changes' }).click()
  await expect(wand).toContainText('≥+1')
  await expect(wand).not.toContainText('Copies OK')
  expectNoBrowserErrors(errors)
})
