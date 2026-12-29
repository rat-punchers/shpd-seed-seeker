import { openApp } from './helpers/app'
import { expect, test } from './helpers/test'

for (const screen of ['boot', 'workspace']) {
  test(`${screen} spinner lights eight fixed spokes clockwise and respects reduced motion`, async ({
    page,
  }) => {
    // Hold the relevant bundle so the loading state stays on screen.
    if (screen === 'boot') {
      await page.route('**/assets/*.css', (route) => route.abort())
      await page.route('**/assets/*.js', (route) => route.abort())
    } else {
      await page.route('**/assets/analyze-chunk-*.js', () => {})
    }
    await openApp(page)
    if (screen === 'workspace') {
      await page.getByRole('tab', { name: 'Analyze' }).click()
    }
    const spinner = page.locator(
      screen === 'boot' ? '.boot-loading svg' : 'main [data-slot="spinner"]'
    )
    await expect(spinner).toBeVisible()
    await expect(spinner.locator('path')).toHaveCount(8)
    await expect(spinner).toHaveAttribute('aria-hidden', 'true')
    await expect(spinner).toHaveCSS('transform', 'none')
    expect(
      await spinner.evaluate(
        (svg) => svg.getAnimations({ subtree: true }).length
      )
    ).toBe(0)

    await page.emulateMedia({ reducedMotion: 'no-preference' })
    const frames = await spinner.evaluate((svg) => {
      const spokes = Array.from(svg.querySelectorAll('path'))
      const animations = svg.getAnimations({ subtree: true })
      for (const animation of animations) animation.pause()
      // Sample inside each step and once more after the cycle wraps.
      return Array.from({ length: 9 }, (_, frame) => {
        for (const animation of animations)
          animation.currentTime = frame * 125 + 60
        const opacity = spokes.map((path) =>
          Number(getComputedStyle(path).opacity)
        )
        return {
          brightest: opacity.indexOf(Math.max(...opacity)),
          positions: spokes.map((path) =>
            path.getBoundingClientRect().toJSON()
          ),
        }
      })
    })
    expect(frames.map((frame) => frame.brightest)).toEqual([
      0, 1, 2, 3, 4, 5, 6, 7, 0,
    ])
    for (const frame of frames)
      expect(frame.positions).toEqual(frames[0]?.positions)
  })
}
