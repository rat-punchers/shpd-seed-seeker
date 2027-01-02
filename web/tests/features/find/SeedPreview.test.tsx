import { afterEach, beforeAll, beforeEach, expect, it, mock } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { $mode, setMode } from '../../../src/app/store/mode'
import type { QueryDocument, SeedReport } from '../../../src/engine/types'
import { requestReport } from '../../../src/features/analyze/report-client'
import { matchedOutcomes } from '../../../src/features/find/preview/PreviewOutcomes'
import { SeedPreview } from '../../../src/features/find/preview/SeedPreview'
import {
  $previewPicks,
  initPreviewKeys,
} from '../../../src/features/find/preview/selection'
import { setPreviewReportClient } from '../../../src/features/find/preview/use-preview-report'
import { searchStore } from '../../../src/features/search/store'
import { resetResultsTabs } from '../../../src/features/search/tabs'
import { loadEngine, reportOf } from '../../engine/engine'

const first = 'AAA-AAA-AAA'
const second = 'AAA-AAA-AAB'
const query: QueryDocument = {
  max_depth: 19,
  requirements: [
    { item: 'mimic_tooth' },
    { item: 'chaotic_censer', trinket_transmutations: 1 },
    { item: 'salt_cube', trinket_transmutations: 13 },
    { item: 'alchemists_toolkit', artifact_transmutations: 1 },
  ],
  floor_requirements: [{ depth: 8, feeling: 'none' }],
}
let firstReport: SeedReport
let secondReport: SeedReport
let host: HTMLDivElement
let root: Root
const previousMode = $mode.get()
const writeText = mock<(code: string) => Promise<void>>()

beforeAll(async () => {
  await loadEngine()
  firstReport = reportOf({ seed: first, query })
  secondReport = reportOf({ seed: second, query })
})

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText },
  })
  writeText.mockReset()
  writeText.mockResolvedValue(undefined)
  setMode('find')
  resetResultsTabs()
  searchStore.setState((state) => ({
    ...state,
    state: 'completed',
    query,
    matches: [
      { code: first, value: 0 },
      { code: second, value: 1 },
    ],
  }))
  setPreviewReportClient(({ seed }) => ({
    promise: Promise.resolve(seed === first ? firstReport : secondReport),
    cancel: () => {},
  }))
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  act(() => {
    root.render(
      <TooltipProvider>
        <SeedPreview />
      </TooltipProvider>
    )
  })
})

afterEach(() => {
  act(() => root.unmount())
  host.remove()
  Reflect.deleteProperty(navigator, 'clipboard')
  setPreviewReportClient(requestReport)
  $previewPicks.set({})
  resetResultsTabs()
  setMode(previousMode)
  localStorage.clear()
})

const named = (name: string) =>
  host.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)
const shown = () => host.querySelector('[data-preview-seed]')?.textContent
const settle = () =>
  act(async () => {
    await Bun.sleep(160)
  })

it('shows each matched transmutation once, with its position in the relevant deck', async () => {
  await settle()
  const outcomes = matchedOutcomes(firstReport)
  expect(outcomes.map(({ item, route }) => [item.id, route])).toEqual([
    ['chaotic_censer', 'Trinket transmutation 1'],
    ['salt_cube', 'Trinket transmutation 13'],
    ['alchemists_toolkit', 'Artifact draw 1 after floor 19'],
  ])
  expect(matchedOutcomes({ ...firstReport, sections: [] })).toEqual([])
  const list = host.querySelector('[aria-label="Matched transmutations"]')
  expect(list?.textContent).toContain('Salt Cube')
  expect(list?.children.length).toBe(3)
  const offers = host.querySelector('[aria-label="Catalyst offers"]')
  expect(offers?.textContent).toContain('Mimic Tooth')
  expect(offers?.children.length).toBe(4)
})

it('shows the matching Catalyst offer as the match, not the Catalyst', async () => {
  await settle()
  expect(named('Mimic Tooth, matches the query')).not.toBeNull()
  expect(host.querySelector('[aria-label^="Magical catalyst"]')).toBeNull()
  const offers = host.querySelector('[aria-label="Catalyst offers"]')
  const marked = [...(offers?.querySelectorAll('[data-matched]') ?? [])]
  expect(marked.map((offer) => offer.textContent)).toEqual([
    'Mimic Tooth, matches the query',
  ])
  const source = offers?.parentElement?.querySelector('.match-source')
  expect(source?.textContent).toContain('Magical catalyst')
})

it('makes the requested normal floor reachable and offers quest maps', async () => {
  await settle()
  const jump = named('Jump to Floor 8, Normal floor')
  expect(jump).not.toBeNull()
  act(() => jump?.click())
  expect(document.activeElement?.getAttribute('data-floor-depth')).toBe('8')
  expect(document.activeElement?.textContent).toContain('Normal floor')
  expect(named('Expand Crystal Mine floor 13 map')).not.toBeNull()
  expect(named('Expand Imp Vault floor 19 map')).not.toBeNull()
})

it('clears old maps on a step and retries the selected seed after a worker error', async () => {
  await settle()
  expect(named('Previous result')?.getAttribute('aria-disabled')).toBe('true')
  expect(named('Next result')?.getAttribute('aria-keyshortcuts')).toBe('J')
  let attempts = 0
  setPreviewReportClient(({ seed }) => {
    expect(seed).toBe(second)
    attempts++
    if (attempts === 1) throw new Error('Worker unavailable')
    return { promise: Promise.resolve(secondReport), cancel: () => {} }
  })
  act(() => named('Next result')?.click())
  expect(shown()).toBe(second)
  expect(host.querySelector('[data-seed-preview]')).toBeNull()
  expect(named('Next result')?.getAttribute('aria-disabled')).toBe('true')
  await settle()
  expect(host.querySelector('[role="alert"]')?.textContent).toContain(
    'Worker unavailable'
  )
  const retry = host.querySelector<HTMLButtonElement>('[role="alert"] button')
  act(() => retry?.click())
  expect(host.querySelector('[role="alert"]')).toBeNull()
  await settle()
  expect(attempts).toBe(2)
  expect(
    host.querySelector('[data-seed-preview]')?.getAttribute('data-seed-preview')
  ).toBe(second)
})

it('leaves J and K to menus, composition and already-handled events', () => {
  const cleanup = initPreviewKeys()
  const menu = document.createElement('div')
  menu.setAttribute('role', 'menu')
  document.body.append(menu)
  try {
    act(() => {
      menu.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'j', bubbles: true })
      )
      const consumed = new KeyboardEvent('keydown', {
        key: 'j',
        cancelable: true,
      })
      consumed.preventDefault()
      window.dispatchEvent(consumed)
      window.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'j', isComposing: true })
      )
    })
    expect(shown()).toBe(first)
  } finally {
    cleanup()
    menu.remove()
  }
})

it('confirms the copied code and offers manual copy when permission is denied', async () => {
  await act(async () => named(`Copy seed ${first}`)?.click())
  expect(writeText).toHaveBeenCalledWith(first)
  expect(host.textContent).toContain(`Copied ${first}`)
  act(() => named('Next result')?.click())
  expect(host.textContent).not.toContain('Copied')
  writeText.mockRejectedValueOnce(new DOMException('Denied', 'NotAllowedError'))
  await act(async () => named(`Copy seed ${second}`)?.click())
  const input = document.querySelector<HTMLInputElement>(
    '[aria-label="Seed code to copy"]'
  )
  expect(input?.value).toBe(second)
  expect(input?.readOnly).toBe(true)
})
