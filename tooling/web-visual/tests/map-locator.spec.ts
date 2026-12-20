import { expect, test } from '@playwright/test'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { waitForCanvasPaint } from './helpers/canvas'
import { openMap, panXOf, zoomOf } from './helpers/map-dialog'

const floor = { kind: 'main', depth: 4 } as const

test('the map locator searches, reveals and pins a sprite by keyboard', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await page.goto('/analyze?seed=AAA-AAA-AAA')
  const { dialog, stage, canvas } = await openMap(page, floor)
  await waitForCanvasPaint(canvas)
  const fitted = await zoomOf(stage)
  const centered = await panXOf(stage)
  const search = page.getByLabel('Search this map')
  const details = dialog.getByRole('dialog', { name: 'Tile details' })
  const fit = dialog.getByRole('button', { name: 'Fit whole map' })

  await expect(fit).toBeDisabled()
  await stage.focus()
  await page.keyboard.press('/')
  await expect(search).toBeFocused()
  await search.fill('not on this floor')
  await expect(
    page.getByText('Nothing on this floor matches your search.')
  ).toBeVisible()
  await search.fill('crystal energy')
  await expect(
    page.getByRole('option', { name: /Energy crystal ×5/ })
  ).toBeVisible()
  await search.press('Enter')
  await expect(search).toBeHidden()
  await expect(stage).toBeFocused()
  await expect(details).toContainText('Column 14, row 3')
  await expect(details).toContainText('Energy crystal ×5')
  await expect(details).toHaveAttribute('data-pinned', 'true')
  await expect.poll(() => zoomOf(stage)).toBeGreaterThan(fitted)
  await fit.click()
  await expect(details).toBeHidden()
  await expect.poll(() => zoomOf(stage)).toBeCloseTo(fitted, 3)
  await expect.poll(() => panXOf(stage)).toBeCloseTo(centered, 2)
  await expect(dialog.locator('[data-map-scale]')).toHaveText('1.0×')

  // Floor shortcuts stay in the dialog and never hijack typing in its search.
  await page.keyboard.press('/')
  await search.press(']')
  await expect(search).toHaveValue(']')
  await page.keyboard.press('Escape')
  await expect(search).toBeHidden()
  // The modal locator returns focus after its exit transition.
  await expect(dialog.getByRole('button', { name: 'Locate' })).toBeFocused()
  await page.keyboard.press(']')
  await expect(page.getByRole('dialog', { name: 'Floor 5' })).toBeVisible()
  await page.keyboard.press('[')
  await expect(dialog).toBeVisible()
  expectNoBrowserErrors(errors)
})

test.describe('touch map locator', () => {
  test.use({
    viewport: { width: 320, height: 640 },
    hasTouch: true,
    isMobile: true,
  })

  test('a secret tile can be located and dismissed without tapping a small sprite', async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await page.goto('/analyze?seed=AAA-AAA-AAA')
    const { dialog, stage, canvas } = await openMap(page, {
      kind: 'main',
      depth: 2,
    })
    await waitForCanvasPaint(canvas)
    const locate = dialog.getByRole('button', { name: 'Locate' })
    const details = dialog.getByRole('dialog', { name: 'Tile details' })
    await expect(locate).toBeInViewport({ ratio: 1 })
    await locate.tap()
    const search = page.getByLabel('Search this map')
    await expect(search).toBeVisible()
    await search.fill('secret golden key')
    await page
      .getByRole('option', { name: /Golden key.*Column 11, row 4/ })
      .tap()
    await expect(details).toHaveAttribute('data-pinned', 'true')
    await expect(details).toContainText('Golden key')
    await expect(details).toContainText('Secret')
    await expect(details).toBeInViewport({ ratio: 1 })
    await expect(locate).toBeInViewport({ ratio: 1 })
    await details.getByRole('button', { name: 'Unpin tile' }).tap()
    await expect(details).toBeHidden()
    await expect(stage).toBeFocused()
    await expect(dialog).toBeVisible()
    expectNoBrowserErrors(errors)
  })
})
