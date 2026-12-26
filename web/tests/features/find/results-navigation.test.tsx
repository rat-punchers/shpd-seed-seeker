import { afterEach, beforeEach, expect, it } from 'bun:test'
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { $query, setQuery } from '../../../src/app/store/query'
import {
  $previewPicks,
  pickPreview,
  stepPreview,
} from '../../../src/features/find/preview/selection'
import { ResultsTabs } from '../../../src/features/find/ResultsTabs'
import { ResultList } from '../../../src/features/find/results/ResultList'
import { ResultQuery } from '../../../src/features/find/results/ResultQuery'
import { clearTab } from '../../../src/features/find/results/UndoResults'
import { SearchStatusCard } from '../../../src/features/find/SearchStatusCard'
import {
  defaultQueryState,
  toQueryDocument,
} from '../../../src/features/query/query'
import { RESULT_CAP } from '../../../src/features/search/coordinator-state'
import { searchStore } from '../../../src/features/search/store'
import {
  activeResultsTabId,
  addResultsTab,
  MAX_RESULTS_TABS,
  resetResultsTabs,
  resultsTabsStore,
  tabSearch,
  updateTabSearch,
} from '../../../src/features/search/tabs'
import { baseQuery, match, seedFinishedRun } from '../search/harness'

let root: Root
let host: HTMLDivElement

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
  resetResultsTabs()
  setQuery(defaultQueryState())
  seedFinishedRun(baseQuery)
})

afterEach(() => {
  act(() => root.unmount())
  host.remove()
  resetResultsTabs()
  $previewPicks.set({})
  setQuery(defaultQueryState())
  localStorage.clear()
})

const draw = (content: ReactNode) => act(() => root.render(content))
const button = (name: string) => {
  const found = [...host.querySelectorAll('button')].find(
    (node) =>
      (node.getAttribute('aria-label') ?? node.textContent?.trim()) === name
  )
  if (!found) throw new Error(`Missing button ${name}`)
  return found
}

it('pages a long list without losing the preview position across J/K or a jump', () => {
  searchStore.setState((state) => ({
    ...state,
    matches: Array.from({ length: 65 }, (_, index) => match(index)),
  }))
  draw(<ResultList preview />)
  const selected = () => host.querySelector('[data-selected] h3')?.textContent
  expect(host.querySelectorAll('li')).toHaveLength(32)
  expect(selected()).toBe(match(0).code)
  act(() => pickPreview(match(31).code))
  act(() => {
    stepPreview(1)
  })
  expect(selected()).toBe(match(32).code)
  expect(host.querySelector('ol')?.getAttribute('start')).toBe('33')
  act(() => button('Next page of seeds').click())
  expect(selected()).toBe(match(64).code)
  expect(host.querySelectorAll('li')).toHaveLength(1)
  expect(button('Next page of seeds').disabled).toBe(true)
  act(() => {
    stepPreview(-1)
  })
  expect(selected()).toBe(match(63).code)
  act(() => button('Previous page of seeds').click())
  expect(selected()).toBe(match(0).code)
  expect(button('Previous page of seeds').disabled).toBe(true)
})

it('lets keyboard users bypass the row actions and return to their pick', () => {
  draw(
    <>
      <ResultList preview />
      <aside id="seed-preview" tabIndex={-1} />
    </>
  )
  act(() => pickPreview(match(22).code))
  act(() => button('Skip to seed preview').click())
  expect(document.activeElement?.id).toBe('seed-preview')
  expect(host.querySelector('#selected-result')?.textContent).toBe(
    match(22).code
  )
})

it('can reload the query behind a result tab and undo without dropping results', () => {
  const saved = $query.get()
  const prior = searchStore.state
  draw(<ResultQuery />)
  act(() => button('Load original search').click())
  expect(toQueryDocument($query.get())).toEqual(baseQuery)
  act(() => button('Undo').click())
  expect($query.get()).toBe(saved)
  expect(searchStore.state).toBe(prior)
})

it('undo restores a cleared or closed set with its coverage and identity', () => {
  const prior = searchStore.state
  draw(<ResultsTabs>Results</ResultsTabs>)
  act(() => clearTab())
  expect(searchStore.state.state).toBe('idle')
  act(() => button('Undo').click())
  expect(searchStore.state).toBe(prior)
  act(() => button('New results tab').click())
  expect(activeResultsTabId()).toBe(2)
  act(() => button('Close Results #1').click())
  expect(tabSearch(1)).toBeUndefined()
  act(() => button('Undo').click())
  expect(activeResultsTabId()).toBe(1)
  expect(searchStore.state).toBe(prior)
  expect(resultsTabsStore.state.tabs.map((tab) => tab.id)).toEqual([1, 2])
})

it('shows a running search before offering to stop it from another tab', () => {
  const original = searchStore.state
  const second = addResultsTab()
  updateTabSearch(1, (search) => ({ ...search, state: 'running' }))
  draw(<ResultsTabs>Results</ResultsTabs>)
  expect(activeResultsTabId()).toBe(second)
  expect(host.textContent).not.toContain('Stop search')
  act(() => button('View search').click())
  expect(activeResultsTabId()).toBe(1)
  expect(searchStore.state).toEqual({ ...original, state: 'running' })
  expect(button('Stop search').disabled).toBe(false)
})

it('does not silently replace an old search at the tab limit', () => {
  const original = searchStore.state
  for (let i = 1; i < MAX_RESULTS_TABS; i++) addResultsTab()
  draw(<ResultsTabs>Results</ResultsTabs>)
  expect(button('New results tab').disabled).toBe(true)
  act(() => button('New results tab').click())
  expect(tabSearch(1)).toBe(original)
})

it('distinguishes a user cancellation from reaching a full batch', () => {
  const stopping = (count: number) =>
    searchStore.setState((state) => ({
      ...state,
      state: 'stopping',
      matches: Array.from({ length: count }, (_, index) => match(index)),
    }))
  stopping(1)
  draw(<SearchStatusCard />)
  expect(host.querySelector('[role=status]')?.textContent).toBe('Cancelling')
  act(() => stopping(RESULT_CAP))
  expect(host.querySelector('[role=status]')?.textContent).toBe('Finishing')
})
