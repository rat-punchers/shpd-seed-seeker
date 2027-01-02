import type { Locator, Page } from '@playwright/test'
import { openApp, STORAGE_PREFIX } from './helpers/app'
import {
  collectBrowserErrors,
  expectNoBrowserErrors,
} from './helpers/browser-errors'
import { installFakeGpuWorker, stubWebGpu } from './helpers/fake-gpu'
import { closeSettings, openSettingsPage } from './helpers/settings'
import { expect, test } from './helpers/test'

// Two rows that rarely meet, so the search is still scanning when asserted.
const QUERY = JSON.stringify({
  auto_apply_trinket: true,
  max_depth: 4,
  requirements: [
    { kind: 'weapon', item: 'longsword', upgrade: { at_least: 3 } },
    { kind: 'ring', item: 'ring_wealth' },
  ],
})
const HELP =
  'Speeds up searches your graphics chip can help with. Results stay the same.'
const THEMES = ['light', 'dark'] as const

const openAdvanced = (page: Page, storage: Record<string, string> = {}) =>
  openApp(page, {
    mode: 'find',
    'find-view': 'advanced',
    query: QUERY,
    workers: '2',
    gpu: 'on',
    ...storage,
  })

const openPerformance = (page: Page) => openSettingsPage(page, 'Performance')

async function stopAndOpenPerformance(page: Page): Promise<void> {
  await pause(page)
  await openPerformance(page)
}

/** Back from Settings to the query, to run it again. */
async function returnToQuery(page: Page): Promise<void> {
  await closeSettings(page)
  await page.getByRole('button', { name: 'Edit search' }).click()
}

async function startSearch(page: Page): Promise<void> {
  await expect(page.getByTestId('query-estimate')).toContainText('1 in')
  await page.getByRole('button', { name: 'Find seeds', exact: true }).click()
  await expect(searching(page)).toBeVisible()
}

const pause = (page: Page) =>
  page.getByRole('button', { name: 'Pause search', exact: true }).click()
const searching = (page: Page) =>
  page.getByRole('status').filter({ hasText: /^Searching$/ })
const gpuSwitch = (page: Page) =>
  page.getByRole('switch', { name: 'GPU acceleration' })
const setting = (page: Page) => page.getByTestId('gpu-setting')
const tag = (page: Page) =>
  page.getByRole('button', { name: /is ruling out seeds that can't match\.$/ })
const note = (page: Page) =>
  page.getByRole('alert').filter({ hasText: 'Sped up by your GPU' })
const saved = (page: Page, key: string) =>
  page.evaluate((name) => localStorage.getItem(name), STORAGE_PREFIX + key)

/** Requests for the GPU worker or its package. */
function gpuDownloads(page: Page): string[] {
  const urls: string[] = []
  page.on('request', (request) => {
    if (/gpu\.worker|seedfinder_gpu/.test(request.url()))
      urls.push(request.url())
  })
  return urls
}

/** WCAG contrast of an element's text on what is painted behind it. */
const contrast = (element: Locator) =>
  element.evaluate((node) => {
    const canvas = new OffscreenCanvas(1, 1)
    const context = canvas.getContext('2d') as OffscreenCanvasRenderingContext2D
    const luminance = () => {
      const [r = 0, g = 0, b = 0] = [
        ...context.getImageData(0, 0, 1, 1).data,
      ].map((byte) => {
        const value = byte / 255
        return value <= 0.04045
          ? value / 12.92
          : ((value + 0.055) / 1.055) ** 2.4
      })
      return 0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    const layers: Element[] = []
    for (let at: Element | null = node; at; at = at.parentElement)
      layers.unshift(at)
    for (const layer of layers) {
      context.fillStyle = getComputedStyle(layer).backgroundColor
      context.fillRect(0, 0, 1, 1)
    }
    const behind = luminance()
    context.fillStyle = getComputedStyle(node).color
    context.fillRect(0, 0, 1, 1)
    const text = luminance()
    return (Math.max(text, behind) + 0.05) / (Math.min(text, behind) + 0.05)
  })

for (const theme of THEMES) {
  test(`a search the GPU speeds up says so in the ${theme} theme`, async ({
    page,
  }) => {
    const errors = collectBrowserErrors(page)
    await stubWebGpu(page, true)
    await installFakeGpuWorker(page, ['active'])
    await openAdvanced(page, { theme })
    await expect(page.locator('html')).toHaveClass(
      theme === 'dark' ? /dark/ : /^((?!dark).)*$/
    )
    await openPerformance(page)
    await expect(setting(page)).toHaveText(
      `GPU acceleration${HELP}Apple M4 Pro`
    )
    await closeSettings(page)
    await startSearch(page)
    await expect(tag(page)).toHaveText('GPU')
    // The page background fades in, so wait for it to settle.
    await expect.poll(() => contrast(tag(page))).toBeGreaterThan(4.5)
    // The tag fits the label row: the figures below stay on one line.
    const tops = await tag(page).evaluate((node) => {
      const stats = node.closest('.grid')?.children ?? []
      return [...stats].slice(0, 2).map((stat) => {
        const value = stat.lastElementChild?.getBoundingClientRect()
        return Math.round(value?.top ?? -1)
      })
    })
    expect(tops[0]).toBe(tops[1])
    await tag(page).focus()
    await expect(page.getByRole('tooltip')).toHaveText(
      "Apple M4 Pro is ruling out seeds that can't match."
    )

    await expect(note(page)).toContainText(
      'Results stay the same. You can turn this off in Settings.'
    )
    expect(await contrast(note(page).getByText('Sped up'))).toBeGreaterThan(4.5)
    const spill = await note(page).evaluate(
      (node) => node.scrollWidth - node.clientWidth
    )
    expect(spill).toBeLessThanOrEqual(0)
    expect(await saved(page, 'gpu-intro-seen')).toBe('true')
    await note(page).getByRole('button', { name: 'Got it' }).click()
    await expect(note(page)).toBeHidden()

    await stopAndOpenPerformance(page)
    await expect(tag(page)).toBeHidden()
    await expect(setting(page)).toContainText(
      'Apple M4 Pro · sped up the last search'
    )
    expectNoBrowserErrors(errors)
  })
}

test('a driver problem leaves the search running and offers Try Again', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await stubWebGpu(page, true)
  await installFakeGpuWorker(page, ['deviceLost', 'active'])
  await openAdvanced(page)
  await startSearch(page)
  await expect(page.getByText(/\d.*\/s$/)).toBeVisible()
  await expect(tag(page)).toBeHidden()
  await expect(page.getByText('Search failed')).toBeHidden()
  await stopAndOpenPerformance(page)
  await expect(setting(page)).toContainText(
    'Stopped after a graphics driver problem. Searches use the CPU.'
  )
  await expect(gpuSwitch(page)).toBeEnabled()
  const retry = setting(page).getByRole('button', { name: 'Try Again' })
  await retry.click()
  await expect(setting(page)).toHaveText(`GPU acceleration${HELP}Apple M4 Pro`)
  await returnToQuery(page)
  await startSearch(page)
  await expect(tag(page)).toBeVisible()
  await pause(page)
  expectNoBrowserErrors(errors)
})

test('a browser without WebGPU shows the switch off', async ({ page }) => {
  const errors = collectBrowserErrors(page)
  const downloads = gpuDownloads(page)
  await stubWebGpu(page, false)
  await openAdvanced(page)
  await openPerformance(page)
  await expect(setting(page)).toHaveText(
    `GPU acceleration${HELP}This browser doesn't offer WebGPU.`
  )
  await expect(gpuSwitch(page)).toBeDisabled()
  await expect(gpuSwitch(page)).not.toBeChecked()
  await closeSettings(page)
  await startSearch(page)
  await expect(page.getByText(/\d.*\/s$/)).toBeVisible()
  await expect(tag(page)).toBeHidden()
  await pause(page)
  // The saved choice stays, and nothing was downloaded for a GPU.
  expect(await saved(page, 'gpu')).toBe('on')
  expect(downloads).toEqual([])
  expectNoBrowserErrors(errors)
})

test('the switch keeps searches on the CPU, and saves its choice', async ({
  page,
}) => {
  const errors = collectBrowserErrors(page)
  await stubWebGpu(page, true)
  await installFakeGpuWorker(page, ['active'])
  await openAdvanced(page)
  await openPerformance(page)
  await gpuSwitch(page).click()
  await expect(setting(page)).toHaveText(`GPU acceleration${HELP}`)
  await closeSettings(page)
  await startSearch(page)
  await expect(page.getByText(/\d.*\/s$/)).toBeVisible()
  await expect(tag(page)).toBeHidden()
  await pause(page)
  await page.reload()
  await openPerformance(page)
  await expect(gpuSwitch(page)).not.toBeChecked()
  // Whoever used the switch needs no note about it.
  expect(await saved(page, 'gpu-intro-seen')).toBe('true')
  expectNoBrowserErrors(errors)
})

for (const [outcome, line] of [
  [
    'idle',
    "Apple M4 Pro · not used for the last search, because it wouldn't be faster",
  ],
  [
    'checkFailed',
    'Apple M4 Pro gave different results in a check, so searches use the CPU.',
  ],
] as const)
  test(`${outcome} only changes the line in Settings`, async ({ page }) => {
    await stubWebGpu(page, true)
    await installFakeGpuWorker(page, [outcome])
    await openAdvanced(page)
    await startSearch(page)
    await expect(page.getByText(/\d.*\/s$/)).toBeVisible()
    await expect(tag(page)).toBeHidden()
    await stopAndOpenPerformance(page)
    await expect(setting(page)).toHaveText(`GPU acceleration${HELP}${line}`)
    await expect(gpuSwitch(page)).toBeEnabled()
  })

test('the real GPU package loads only when Settings open', async ({ page }) => {
  const downloads = gpuDownloads(page)
  // What it finds depends on the machine, but it must start and answer.
  await stubWebGpu(page, true)
  await openAdvanced(page)
  await expect(page.getByTestId('query-estimate')).toContainText('1 in')
  expect(downloads).toEqual([])
  await openPerformance(page)
  await expect
    .poll(() => downloads.some((url) => url.endsWith('.wasm')))
    .toBe(true)
  const line = setting(page).locator('p').last()
  await expect(line).not.toHaveText(HELP)
  await expect(line).not.toContainText('Stopped')
})
