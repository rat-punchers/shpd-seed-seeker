import { expect, type Page, test } from '@playwright/test'
import { openApp } from './helpers/app'

/** Read the rendered frame of each strip, including the static fallback. */
function frames(page: Page) {
  return page.locator('.green-fire').evaluateAll((fires) =>
    fires.map((fire) => {
      const { transform } = getComputedStyle(fire, '::before')
      const x = transform === 'none' ? 0 : new DOMMatrixReadOnly(transform).m41
      return Math.round(Math.abs(x) / fire.getBoundingClientRect().width)
    })
  )
}

for (const [width, height, cell] of [
  [320, 568, 47],
  [1440, 900, 61],
] as const) {
  test(`the two title fires follow the game's timing and motion preference at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height })
    await openApp(page)
    const fires = page.locator('.green-fire')
    await expect(fires).toHaveCount(2)
    await expect.poll(() => frames(page)).toEqual([0, 12])
    const sheet = await fires.first().evaluate(async (fire) => {
      const style = getComputedStyle(fire, '::before')
      const image = new Image()
      image.src = style.backgroundImage.slice(5, -2)
      await image.decode()
      return [image.naturalWidth, image.naturalHeight, style.animationName]
    })
    expect(sheet).toEqual([24 * cell, cell, 'none'])
    await expect(page.locator('.brazier').last()).toHaveCSS(
      'transform',
      'matrix(-1, 0, 0, 1, 0, 0)'
    )

    await page.emulateMedia({ reducedMotion: 'no-preference' })
    await expect
      .poll(() =>
        page.evaluate(
          () =>
            document
              .getAnimations()
              .filter(
                (a) =>
                  a instanceof CSSAnimation && a.animationName === 'title-fire'
              ).length
        )
      )
      .toBe(2)
    // Seek within each frame so a slow test runner cannot miss a step.
    for (let frame = 0; frame < 24; frame++) {
      await page.evaluate((i) => {
        for (const animation of document.getAnimations()) {
          if (
            animation instanceof CSSAnimation &&
            animation.animationName === 'title-fire'
          ) {
            animation.pause()
            animation.currentTime = ((i + 0.5) * 1000) / 24
          }
        }
      }, frame)
      expect(await frames(page)).toEqual([frame, (frame + 12) % 24])
    }

    await page.emulateMedia({ reducedMotion: 'reduce' })
    await expect.poll(() => frames(page)).toEqual([0, 12])
    await page.getByRole('tab', { name: 'Analyze', exact: true }).click()
    await expect(page.getByLabel('Enter your seed')).toBeVisible()
    await page.evaluate(() => document.fonts.ready)
    const left = await page.locator('.brazier').first().boundingBox()
    const right = await page.locator('.brazier').last().boundingBox()
    const title = await page
      .getByRole('heading', { name: 'Explore a dungeon' })
      .boundingBox()
    if (!left || !right || !title) throw new Error('Missing workbench heading')
    expect(left.x + left.width).toBeLessThan(title.x)
    expect(title.x + title.width).toBeLessThan(right.x)
    expect(await frames(page)).toEqual([0, 12])
  })
}
