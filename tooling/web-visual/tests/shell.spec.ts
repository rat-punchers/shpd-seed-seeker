import { expect, type Page, test } from '@playwright/test'
import { loadPreset, openOptions, sectionToggle } from './helpers/advanced'
import { openApp, STORAGE_PREFIX } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'

const stored = (page: Page, key: string) =>
  page.evaluate((name) => localStorage.getItem(name), STORAGE_PREFIX + key)

const isDark = (page: Page) =>
  page.evaluate(() => document.documentElement.classList.contains('dark'))

test('the mode tabs switch workspaces and the choice survives a reload', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const tabs = page.getByRole('tablist', { name: 'Mode' })
  const analyze = tabs.getByRole('tab', { name: 'Analyze' })
  const find = tabs.getByRole('tab', { name: 'Find' })

  await expect(find).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('tab', { name: 'Advanced' })).toHaveAttribute(
    'aria-selected',
    'true'
  )
  await expect(page).toHaveURL(/\/find\/advanced$/)
  await expect(page.getByRole('heading', { name: 'Find a seed' })).toBeVisible()

  await analyze.click()
  await expect(analyze).toHaveAttribute('aria-selected', 'true')
  await expect(
    page.getByRole('heading', { name: 'Explore a dungeon' })
  ).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Find a seed' })).toBeHidden()
  expect(await stored(page, 'mode')).toBe('analyze')

  await page.reload()
  await expect(analyze).toHaveAttribute('aria-selected', 'true')
  await expect(
    page.getByRole('heading', { name: 'Explore a dungeon' })
  ).toBeVisible()

  await analyze.focus()
  await page.keyboard.press('ArrowLeft')
  await expect(find).toHaveAttribute('aria-selected', 'true')
  expect(await stored(page, 'mode')).toBe('find')
  expectNoBrowserErrors(errors)
})

test('opening in Find shows a loading screen until Find has loaded', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  let release = () => {}
  const held = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route('**/assets/find-chunk-*.js', async (route) => {
    await held
    await route.continue()
  })
  await openApp(page, { mode: 'find' })

  await expect(
    page.getByRole('status').filter({ hasText: 'Loading Seed Seeker…' })
  ).toBeVisible()
  release()
  await expect(page.getByRole('heading', { name: 'Find a seed' })).toBeVisible()
  await expect(page.getByText('Loading Seed Seeker…')).toBeHidden()
  expectNoBrowserErrors(errors)
})

test('the loading screen stays centered and keeps its light colors as CSS loads', async ({
  page,
}) => {
  // The dev server applies the app stylesheet only once the module graph has
  // loaded. Block the entry script to keep the same boot screen on both loads.
  await page.route('**/assets/*.css', (route) => route.abort())
  await page.route('**/assets/*.js', (route) => route.abort())
  await openApp(page, { mode: 'find' })

  await expect(
    page.getByRole('status').filter({ hasText: 'Loading Seed Seeker…' })
  ).toBeVisible()
  const spinner = await page.locator('.boot-loading svg').boundingBox()
  const viewport = page.viewportSize()
  if (!spinner || !viewport) throw new Error('no spinner or viewport box')
  expect(spinner.width).toBe(24)
  expect(spinner.height).toBe(24)
  const middle = spinner.y + spinner.height / 2
  expect(Math.abs(middle - viewport.height / 2)).toBeLessThanOrEqual(2)
  expect(spinner.x).toBeGreaterThan(viewport.width / 4)
  expect(spinner.x).toBeLessThan(viewport.width / 2)

  const boot = page.locator('.boot-loading')
  const fallback = await boot.evaluate((node) => {
    const { backgroundColor, color } = getComputedStyle(node)
    return { backgroundColor, color }
  })
  await page.unroute('**/assets/*.css')
  await page.reload()
  await expect(page.locator('body')).toHaveCSS(
    'background-color',
    fallback.backgroundColor
  )
  await expect(boot).toHaveCSS('color', fallback.color)
})

test('the theme toggle cycles system → light → dark and persists', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const toggle = () => page.getByRole('button', { name: /^Theme: / })

  await expect(toggle()).toHaveAccessibleName('Theme: System. Click for Light.')
  expect(await isDark(page)).toBe(false)

  await toggle().click()
  await expect(toggle()).toHaveAccessibleName('Theme: Light. Click for Dark.')
  expect(await isDark(page)).toBe(false)
  expect(await stored(page, 'theme')).toBe('light')

  await toggle().click()
  await expect(toggle()).toHaveAccessibleName('Theme: Dark. Click for System.')
  expect(await isDark(page)).toBe(true)
  expect(await stored(page, 'theme')).toBe('dark')

  // The pre-paint script applies the stored theme before the app loads.
  await page.route('**/assets/*.js', (route) => route.abort())
  await page.reload()
  expect(await isDark(page)).toBe(true)
  await page.unrouteAll()
  await page.reload()
  await expect(toggle()).toHaveAccessibleName('Theme: Dark. Click for System.')

  await toggle().click()
  await expect(toggle()).toHaveAccessibleName('Theme: System. Click for Light.')
  expect(await isDark(page)).toBe(false)
  // System follows the OS setting.
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(() => isDark(page)).toBe(true)
  expect(errors.page).toEqual([])
  // Only the aborted bundle requests may log errors.
  expect(errors.console.filter((text) => !text.includes('net::'))).toEqual([])
})

test('footer links serve the license and asset attribution', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const footer = page.getByRole('contentinfo')
  await expect(footer).toContainText('Shattered Pixel Dungeon v4.0.4')
  await expect(footer).toContainText('GPL-3.0-or-later')
  for (const name of ['License', 'Asset attribution']) {
    const href = await footer.getByRole('link', { name }).getAttribute('href')
    expect(href).toBeTruthy()
    const response = await page.request.get(href ?? '')
    expect(response.status(), href ?? '').toBe(200)
    if (name === 'Asset attribution') {
      const credits = await response.text()
      expect(credits).toContain('items.png')
      expect(credits).toContain('effects/fireball-tall.png')
      expect(credits).toContain('splashes/title/archs.png')
    }
  }
  expectNoBrowserErrors(errors)
})

test('at 390px the search and floor limit fit in one form', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const errors = collectBrowserErrors(page)
  await openApp(page)

  const main = page.getByRole('main')
  await expect(main.getByLabel('Search all items')).toBeInViewport()
  await expect(
    main.getByRole('slider', { name: 'Floor limit' })
  ).toBeInViewport()
  await expect(
    main.getByRole('button', { name: 'Find seeds', exact: true })
  ).toBeInViewport()
  await expect(page.getByRole('complementary')).toHaveCount(0)
  await page.getByRole('tab', { name: 'Find' }).click()
  await expect(page.getByRole('heading', { name: 'Find a seed' })).toBeVisible()
  await page.getByRole('button', { name: /^Theme: / }).click()
  await expect(page.getByRole('contentinfo')).toBeVisible()

  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth
  )
  expect(overflow).toBeLessThanOrEqual(0)
  expectNoBrowserErrors(errors)
})

test('a long Advanced query scrolls with the page and keeps the run action visible', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 700 })
  const errors = collectBrowserErrors(page)
  await openApp(page, { mode: 'find', 'find-view': 'advanced' })
  await loadPreset(page, 'Necromancer')
  await openOptions(page)
  for (const name of ['Wandmaker', 'Challenges'])
    await sectionToggle(page, name).click()

  await page
    .getByRole('switch', { name: 'Barren Land' })
    .scrollIntoViewIfNeeded()
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0)
  await expect(
    page.getByRole('switch', { name: 'Barren Land' })
  ).toBeInViewport()
  await expect(
    page.getByRole('button', { name: 'Find seeds', exact: true })
  ).toBeInViewport()
  expectNoBrowserErrors(errors)
})

test('the header invites users to star the project without leaving their search', async ({
  page,
}) => {
  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  await expect(link).toHaveAttribute(
    'href',
    'https://github.com/rat-punchers/shpd-seed-seeker'
  )
  await expect(link).toHaveAttribute('target', '_blank')
  await expect(link.getByText('Star on GitHub')).toBeVisible()
  const star = link.locator('img')
  await star.evaluate((image: HTMLImageElement) => image.decode())
  await expect(star).toHaveCSS('width', '20px')
  await expect(star).not.toHaveCSS('filter', /hue-rotate/)
  await page.setViewportSize({ width: 320, height: 640 })
  await expect(link).toBeInViewport()
  await expect(star).toHaveCSS('width', '12px')
  await expect(star).toBeInViewport()
  await expect(link.getByText('Star on GitHub')).toBeHidden()
})

test('the GitHub star glints and pulses in place only with motion enabled', async ({
  page,
}) => {
  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  const star = link.locator('.github-star')
  await expect(star).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  const animationCount = () =>
    star.evaluate((element) => element.getAnimations({ subtree: true }).length)

  // Seek the CSS animations together so even a slow runner sees the release.
  const frame = (time: number) =>
    star.evaluate((element, ms) => {
      for (const animation of element.getAnimations({ subtree: true })) {
        animation.pause()
        animation.currentTime = ms
      }
      const image = element.querySelector('img')
      if (!image) throw new Error('Missing star artwork')
      return {
        width: image.getBoundingClientRect().width,
        glints: [...element.querySelectorAll('.star-glint')].map(
          (glint) => Number(getComputedStyle(glint).opacity) > 0.5
        ),
        wave: Number(getComputedStyle(element, '::after').opacity),
      }
    }, time)

  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 844 })
    await expect.poll(animationCount).toBe(0)
    const box = await link.boundingBox()
    await page.emulateMedia({ reducedMotion: 'no-preference' })
    const rest = await frame(0)
    expect(rest.glints).toEqual([false, false, false])
    expect(rest.wave).toBe(0)
    expect((await frame(950)).glints).toEqual([true, false, false])
    expect((await frame(1350)).glints).toEqual([false, true, false])
    expect((await frame(4400)).width).toBeLessThan(rest.width)
    const burst = await frame(4600)
    expect(burst.width).toBeGreaterThan(rest.width)
    expect(burst.glints).toEqual([false, false, true])
    expect(burst.wave).toBeGreaterThan(0.5)
    expect(await link.boundingBox()).toEqual(box)
    expect(await frame(7000)).toEqual(rest)
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await expect.poll(animationCount).toBe(0)
    await expect(star.locator('.star-glint:visible')).toHaveCount(0)
    await expect(star.locator('img')).toHaveCSS('transform', 'none')
  }
})
