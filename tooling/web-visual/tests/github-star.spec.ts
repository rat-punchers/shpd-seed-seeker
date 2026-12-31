import { openApp } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { GITHUB_REPO_API } from './helpers/github-stars'
import { expect, test } from './helpers/test'

test('the header invites users to star the project and shows the star count on desktop', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  const label = link.getByText('Star on GitHub')
  const count = link.locator('[data-slot="github-star-count"]')
  await expect(link).toHaveAttribute(
    'href',
    'https://github.com/rat-punchers/shpd-seed-seeker'
  )
  await expect(link).toHaveAttribute('target', '_blank')
  await expect(label).toBeVisible()
  await expect(count).toHaveText('20')
  await expect(count.locator('picture')).toBeVisible()
  await expect(count).toHaveCSS('font-family', /SPD Pixel/)
  await expect(link).toHaveAccessibleName(
    'Star Seed Seeker on GitHub (20 stars)'
  )
  await expect(link).toHaveAttribute(
    'title',
    'Star Seed Seeker on GitHub (20 stars)'
  )
  const star = link.locator('picture')
  await star
    .locator('img')
    .evaluate((image: HTMLImageElement) => image.decode())
  await expect(star).toHaveCSS('width', '20px')
  await expect(star.locator('img')).not.toHaveCSS('filter', /hue-rotate/)

  for (const width of [1440, 1024]) {
    await page.setViewportSize({ width, height: 844 })
    await expect(label).toBeVisible()
    await expect(count).toBeVisible()
    // Read both edges in the same frame while the header settles after resize.
    const gap = await label.evaluate((text) => {
      const badge = text
        .closest('a')
        ?.querySelector('[data-slot="github-star-count"]')
      if (!badge) throw new Error('Missing GitHub star count')
      return (
        badge.getBoundingClientRect().left - text.getBoundingClientRect().right
      )
    })
    expect(gap).toBeGreaterThan(0)
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
    expect(overflow).toBeLessThanOrEqual(0)
  }

  await page.setViewportSize({ width: 320, height: 640 })
  await expect(link).toBeInViewport()
  await expect(star).toHaveCSS('width', '12px')
  await expect(star).toBeInViewport()
  await expect(label).toBeHidden()
  await expect(count).toHaveCount(0)
  await expect(link).toHaveAccessibleName('Star Seed Seeker on GitHub')
  expectNoBrowserErrors(errors)
})

test('the GitHub star switches between rendered motion and a still in place', async ({
  page,
}) => {
  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  const star = link.locator('img')
  await expect(page.getByLabel('Search all items')).toBeVisible()
  await expect(link.locator('[data-slot="github-star-count"]')).toHaveText('20')
  await page.evaluate(() => document.fonts.ready)
  const source = () =>
    star.evaluate((image: HTMLImageElement) => image.currentSrc)

  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 844 })
    // A trial click can succeed while the previous breakpoint is still painted.
    const starWidth = width === 390 ? '18px' : '30px'
    await expect(star).toHaveCSS('width', starWidth)
    await expect(link.locator('[data-slot="github-star-count"]')).toHaveCount(
      width === 390 ? 0 : 1
    )
    await link.click({ trial: true })
    const box = await link.boundingBox()
    for (const motion of ['no-preference', 'reduce'] as const) {
      await page.emulateMedia({ reducedMotion: motion })
      await expect
        .poll(source)
        .toMatch(
          motion === 'reduce'
            ? /github-star(@2x)?\.png$/
            : /github-star(@2x)?\.webp$/
        )
      await star.evaluate((image: HTMLImageElement) => image.decode())
      await expect(star).toHaveCSS('width', starWidth)
      expect(await link.boundingBox()).toEqual(box)
    }
  }
})

test('the desktop header formats compact star counts and caches them across reloads', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  let requests = 0
  await page.route(GITHUB_REPO_API, (route) => {
    requests++
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ stargazers_count: 1_234 }),
    })
  })

  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  const count = link.locator('[data-slot="github-star-count"]')
  await expect(count).toHaveText('1.2k')
  await expect(link).toHaveAccessibleName(
    'Star Seed Seeker on GitHub (1,234 stars)'
  )
  await expect(link).toHaveAttribute(
    'title',
    'Star Seed Seeker on GitHub (1,234 stars)'
  )
  expect(requests).toBe(1)

  await page.setViewportSize({ width: 1024, height: 844 })
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth
    )
  ).toBeLessThanOrEqual(0)

  await page.reload()
  await expect(count).toHaveText('1.2k')
  expect(requests).toBe(1)
  expectNoBrowserErrors(errors)
})

test('mobile does not fetch the star count until resized to desktop', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  let requests = 0
  await page.route(GITHUB_REPO_API, (route) => {
    requests++
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ stargazers_count: 77 }),
    })
  })

  await page.setViewportSize({ width: 390, height: 844 })
  await openApp(page)
  await expect(page.getByLabel('Search all items')).toBeVisible()
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  const count = link.locator('[data-slot="github-star-count"]')
  await expect(count).toHaveCount(0)
  await expect(link).toHaveAccessibleName('Star Seed Seeker on GitHub')
  expect(requests).toBe(0)

  await page.setViewportSize({ width: 1024, height: 844 })
  await expect(count).toHaveText('77')
  await expect(link).toHaveAccessibleName(
    'Star Seed Seeker on GitHub (77 stars)'
  )
  expect(requests).toBe(1)
  expectNoBrowserErrors(errors)
})

test('the header hides the star count and backs off when the GitHub API fails', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  let requests = 0
  await page.route(GITHUB_REPO_API, (route) => {
    requests++
    return route.fulfill({
      status: 403,
      contentType: 'application/json',
      body: JSON.stringify({ message: 'API rate limit exceeded' }),
    })
  })

  await openApp(page)
  const link = page.getByRole('link', { name: 'Star Seed Seeker on GitHub' })
  await expect(page.getByLabel('Search all items')).toBeVisible()
  await expect.poll(() => requests).toBe(1)
  await expect(link.getByText('Star on GitHub')).toBeVisible()
  await expect(link.locator('[data-slot="github-star-count"]')).toHaveCount(0)
  await expect(link).toHaveAccessibleName('Star Seed Seeker on GitHub')

  await page.reload()
  await expect(page.getByLabel('Search all items')).toBeVisible()
  expect(requests).toBe(1)
  expect(errors.page).toEqual([])
})
