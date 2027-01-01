import { afterEach, beforeEach, expect, it } from 'bun:test'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { App } from '../../src/app/App'
import { resetGitHubStarsCache } from '../../src/app/github-stars'
import { APP_VERSION } from '../../src/app/SiteFooter'
import { setMode } from '../../src/app/store/mode'
import { preloadWorkspace } from '../../src/app/workspaces'

let root: Root | undefined
let container: HTMLDivElement
let originalFetch: typeof globalThis.fetch

beforeEach(async () => {
  await preloadWorkspace('analyze')
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  localStorage.clear()
  resetGitHubStarsCache()
  originalFetch = globalThis.fetch
  globalThis.fetch = Object.assign(
    async () =>
      new Response(JSON.stringify({ stargazers_count: 20 }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      }),
    { preconnect: originalFetch.preconnect }
  )
  setMode('analyze')
  container = document.createElement('div')
  document.body.append(container)
  await act(async () => {
    root = createRoot(container)
    root.render(<App />)
  })
})

afterEach(() => {
  act(() => root?.unmount())
  document.body.innerHTML = ''
  globalThis.fetch = originalFetch
  localStorage.clear()
  resetGitHubStarsCache()
})

function heading(level: number): string | undefined {
  return (
    container.querySelector(`main h${level}, main [aria-level="${level}"]`)
      ?.textContent ?? undefined
  )
}

it('shows the app name and links the supported game version', () => {
  expect(container.querySelector('h1')?.textContent).toBe('Seed Seeker')
  const subtitle = container.querySelector('h1 + p')
  expect(subtitle?.textContent).toBe('Shattered Pixel Dungeon v4.0.4')
  expect(subtitle?.querySelector('a')?.getAttribute('href')).toBe(
    'https://github.com/00-Evan/shattered-pixel-dungeon'
  )
})

it('shows the workspace for the stored mode', async () => {
  expect(heading(2)).toBe('Explore a dungeon')
  await act(async () => {
    setMode('find')
    await preloadWorkspace('find')
  })
  expect(heading(2)).toBe('Find a seed')
  const selected = container.querySelector('[role="tab"][aria-selected="true"]')
  expect(selected?.textContent).toBe('Find')
})

it('links the license, attribution and app version', () => {
  const footer = container.querySelector('footer')
  expect(footer?.textContent).toContain(`Seed Seeker v${APP_VERSION}`)
  expect(footer?.textContent).toContain('GPL-3.0-or-later')
  const links = Object.fromEntries(
    [...(footer?.querySelectorAll('a') ?? [])].map((a) => [
      a.textContent,
      a.getAttribute('href'),
    ])
  )
  expect(links[`Seed Seeker v${APP_VERSION}`]).toBe(
    'https://github.com/rat-punchers/shpd-seed-seeker/releases'
  )
  expect(links.License).toBe('/licenses/COPYING.txt')
  expect(links['Asset attribution']).toBe(
    '/third_party/shattered-pixel-dungeon/ATTRIBUTION.md'
  )
})

it('shows the fetched GitHub star count in the desktop header', () => {
  const link = container.querySelector<HTMLAnchorElement>(
    'header a[href="https://github.com/rat-punchers/shpd-seed-seeker"]'
  )
  expect(link?.getAttribute('aria-label')).toBe(
    'Star Seed Seeker on GitHub (20 stars)'
  )
  expect(
    link?.querySelector('[data-slot="github-star-count"]')?.textContent
  ).toBe('20')
})
