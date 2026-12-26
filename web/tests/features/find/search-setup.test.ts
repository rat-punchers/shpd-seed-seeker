import { afterEach, beforeEach, describe, expect, it } from 'bun:test'
import { $findView, setFindView } from '../../../src/app/store/find-view'
import { $query, setQuery } from '../../../src/app/store/query'
import { $savedFocus } from '../../../src/features/advanced/store'
import {
  $history,
  beginFloorDrag,
  endFloorDrag,
  initQueryHistory,
  moveHistory,
} from '../../../src/features/find/query-history'
import { isPristine, quickAdd } from '../../../src/features/find/quick-add'
import {
  clearQuery,
  MAX_SIMPLE_ROWS,
  setMatchMode,
} from '../../../src/features/find/simple-edit'
import { choiceFor } from '../../../src/features/find/simple-items'
import {
  defaultQueryState,
  toQueryDocument,
  toQueryJson,
} from '../../../src/features/query/query'
import { searchStore } from '../../../src/features/search/store'
import { resetResultsTabs } from '../../../src/features/search/tabs'

const ring = choiceFor('ring', 'ring_wealth')
const wand = choiceFor('wand', 'wand_frost')
const armor = choiceFor('armor')
let stop: () => void

beforeEach(() => {
  resetResultsTabs()
  setFindView('advanced')
  setQuery(defaultQueryState())
  stop = initQueryHistory()
})

afterEach(() => {
  stop()
  $savedFocus.set(null)
  resetResultsTabs()
  setFindView('advanced')
  setQuery(defaultQueryState())
  localStorage.clear()
})

const depth = (maxDepth: number) => setQuery({ ...$query.get(), maxDepth })

describe('editing history', () => {
  it('undoes Reset, ignores identical documents and discards the abandoned future', () => {
    expect($history.get()).toEqual({ undo: false, redo: false })
    setQuery(defaultQueryState())
    expect($history.get().undo).toBe(false)
    quickAdd(ring)
    const search = $query.get()
    clearQuery()
    expect(isPristine($query.get())).toBe(true)
    moveHistory('undo')
    expect($query.get()).toBe(search)
    moveHistory('redo')
    expect(isPristine($query.get())).toBe(true)
    moveHistory('undo')
    quickAdd(armor)
    expect(search.requirements).toHaveLength(1)
    expect($history.get()).toEqual({ undo: true, redo: false })
    moveHistory('redo')
    expect($query.get().requirements).toHaveLength(2)
  })

  it('brings back the editor that can represent all restored rules', () => {
    const custom = { ...$query.get(), autoApplyTrinket: false }
    setQuery(custom)
    clearQuery()
    setFindView('simple')
    moveHistory('undo')
    expect($query.get()).toBe(custom)
    expect($findView.get()).toBe('advanced')
  })

  it('treats one slider gesture as one edit and separate button taps as separate edits', () => {
    beginFloorDrag()
    depth(19)
    depth(17)
    depth(24)
    endFloorDrag()
    expect($history.get().undo).toBe(false)
    beginFloorDrag()
    depth(17)
    depth(14)
    depth(9)
    endFloorDrag()
    depth(4)
    depth(20)
    for (const expected of [4, 9, 24]) {
      moveHistory('undo')
      expect($query.get().maxDepth).toBe(expected)
    }
    expect($history.get().undo).toBe(false)
    moveHistory('redo')
    expect($query.get().maxDepth).toBe(9)
  })

  it('retains the newest forty edits', () => {
    for (let i = 0; i < 41; i++) depth(i % 2 ? 9 : 4)
    for (let i = 0; i < 40; i++) moveHistory('undo')
    expect($query.get().maxDepth).toBe(4)
    expect($history.get()).toEqual({ undo: false, redo: true })
    stop()
    expect($history.get()).toEqual({ undo: false, redo: false })
  })

  it('leaves the query alone behind an overlay and while a search runs', () => {
    quickAdd(wand)
    const before = $query.get()
    const overlay = document.createElement('div')
    overlay.setAttribute('role', 'dialog')
    document.body.append(overlay)
    try {
      moveHistory('undo')
      expect($query.get()).toBe(before)
    } finally {
      overlay.remove()
    }
    searchStore.setState((state) => ({ ...state, state: 'running' }))
    moveHistory('undo')
    expect(quickAdd(ring)).toContain('search')
    expect($query.get()).toBe(before)
    resetResultsTabs()
    moveHistory('undo')
    expect(isPristine($query.get())).toBe(true)
  })
})

describe('quick add', () => {
  it('preserves advanced settings across item families and follows core chip focus', () => {
    const custom = { ...$query.get(), maxDepth: 14, autoApplyTrinket: false }
    setQuery(custom)
    expect(isPristine(custom)).toBe(false)
    for (const choice of [ring, armor, wand]) {
      expect(quickAdd(choice)).toBeNull()
      const row = $query
        .get()
        .requirements.find(({ key }) => key === $savedFocus.get()?.key)
      expect(row?.kind).toBe(choice.kind)
      expect(row?.item).toBe(choice.item)
    }
    expect($query.get()).toMatchObject({
      maxDepth: 14,
      autoApplyTrinket: false,
    })
    const key = $savedFocus.get()?.key
    expect(quickAdd(wand)).toBeNull()
    expect($savedFocus.get()?.key).toBe(key)
    expect($query.get().requirements).toHaveLength(4)
  })

  it('keeps a custom floor limit when adding the first item from Simple', () => {
    depth(14)
    setFindView('simple')
    quickAdd(ring)
    expect($query.get().maxDepth).toBe(14)
  })

  it('appends to the same Match any group and inherits the deepest Simple item floor', () => {
    setFindView('simple')
    quickAdd(ring)
    depth(9)
    quickAdd(armor)
    setMatchMode('any')
    quickAdd(wand)
    expect(toQueryDocument($query.get())).toMatchObject({
      max_depth: 9,
      requirements: [
        {
          any_of: [
            { item: 'ring_wealth' },
            { kind: 'armor' },
            { item: 'wand_frost' },
          ],
        },
      ],
    })
    expect($findView.get()).toBe('simple')
  })

  it('does not change a hidden advanced query or bypass the Simple item limit', () => {
    setFindView('simple')
    const custom = { ...defaultQueryState(), autoApplyTrinket: false }
    setQuery(custom)
    expect(quickAdd(wand)).toContain('Advanced')
    expect($query.get()).toBe(custom)
    clearQuery()
    for (let i = 0; i < MAX_SIMPLE_ROWS; i++) expect(quickAdd(armor)).toBeNull()
    const previous = toQueryJson($query.get())
    expect(quickAdd(wand)).toContain('Advanced')
    expect(toQueryJson($query.get())).toBe(previous)
    expect($findView.get()).toBe('simple')
  })
})
