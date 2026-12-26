import { afterEach, beforeEach, describe, expect, it } from 'bun:test'
import { $query, setQuery } from '../../../src/app/store/query'
import { toSimple } from '../../../src/features/find/simple'
import {
  clearQuery,
  MAX_SIMPLE_ROWS,
  newRowDepth,
  removeSimpleRow,
  saveSimpleRow,
  setMatchMode,
} from '../../../src/features/find/simple-edit'
import {
  defaultQueryState,
  toQueryDocument,
} from '../../../src/features/query/query'
import { initialCoordinatorState } from '../../../src/features/search/coordinator-state'
import { searchStore } from '../../../src/features/search/store'

const simple = () => {
  const view = toSimple($query.get())
  if (!view) throw new Error('the query left the Simple view')
  return view
}
const keys = () => simple().constraints.map((row) => row.key)

const ring = { kind: 'ring', item: 'ring_wealth' } as const
const addRing = () => saveSimpleRow(ring, newRowDepth(simple()))

beforeEach(() => {
  searchStore.setState(() => initialCoordinatorState())
  setQuery(defaultQueryState())
})
afterEach(() => {
  searchStore.setState(() => initialCoordinatorState())
  setQuery(defaultQueryState())
  localStorage.clear()
})

describe('rows', () => {
  it('adds a Ring of Wealth row by floor 4 to an empty query', () => {
    addRing()
    expect(simple()).toMatchObject({
      matchMode: 'all',
      maxDepth: 4,
      constraints: [{ kind: 'ring', item: 'ring_wealth' }],
    })
    expect(simple().constraints[0]?.maxDepth).toBeUndefined()
  })

  it('gives every new row a fresh key and the deepest row floor', () => {
    addRing()
    const [first = 0] = keys()
    saveSimpleRow(ring, 12, undefined, first)
    addRing()
    removeSimpleRow(first)
    addRing()
    const fresh = keys()
    expect(new Set(fresh).size).toBe(2)
    expect(fresh).not.toContain(first)
    expect(simple().maxDepth).toBe(12)
  })

  it('makes the deepest row the query floor limit', () => {
    addRing()
    addRing()
    const [first = 0, second = 0] = keys()
    saveSimpleRow(ring, 9, undefined, first)
    saveSimpleRow(ring, 2, undefined, second)
    expect(simple().maxDepth).toBe(9)
    expect(simple().constraints.map((row) => row.maxDepth)).toEqual([
      undefined,
      2,
    ])
    expect(toQueryDocument($query.get())).toMatchObject({
      max_depth: 9,
      requirements: [
        { kind: 'ring', item: 'ring_wealth' },
        { kind: 'ring', item: 'ring_wealth', max_depth: 2 },
      ],
    })
    // Removing the deepest row hands the limit to the rows that remain.
    removeSimpleRow(first)
    expect(simple()).toMatchObject({
      maxDepth: 2,
      constraints: [{ key: second }],
    })
    expect(simple().constraints[0]?.maxDepth).toBeUndefined()
  })

  it('applies a complete row in one change, ignoring stale and unchanged edits', () => {
    let changes = 0
    const subscription = $query.subscribe(() => {
      changes++
    })
    try {
      saveSimpleRow({ kind: 'wand', item: 'wand_frost' }, 7, 2)
      const row = simple().constraints[0]
      if (!row) throw new Error('missing row')
      expect(row).toMatchObject({ item: 'wand_frost', minUpgrade: 2 })
      expect(simple().maxDepth).toBe(7)
      saveSimpleRow(row, 7, 2, row.key)
      saveSimpleRow(ring, 1, undefined, row.key + 1)
      expect(changes).toBe(1)
    } finally {
      subscription.unsubscribe()
    }
  })

  it('keeps existing items editable when the list is full', () => {
    for (let i = 0; i <= MAX_SIMPLE_ROWS; i++) addRing()
    expect(simple().constraints).toHaveLength(MAX_SIMPLE_ROWS)
    saveSimpleRow({ kind: 'wand' }, 8, 1, keys()[0])
    expect(simple().constraints[0]).toMatchObject({
      kind: 'wand',
      minUpgrade: 1,
    })
  })

  it('writes "Match any" as one group and back', () => {
    addRing()
    addRing()
    setMatchMode('any')
    expect(simple().matchMode).toBe('any')
    expect(toQueryDocument($query.get()).requirements).toHaveLength(1)
    setMatchMode('all')
    expect(toQueryDocument($query.get()).requirements).toHaveLength(2)
  })
})

describe('row fields', () => {
  let key = 0
  beforeEach(() => {
    addRing()
    key = keys()[0] ?? 0
  })
  const row = () => simple().constraints[0]

  it('switches to any item of another kind, keeping a still-valid upgrade', () => {
    saveSimpleRow({ kind: 'wand' }, 4, 3, key)
    expect(row()).toEqual({ key, kind: 'wand', minUpgrade: 3 })
  })

  it('names an item of a kind the engine searches by name only', () => {
    saveSimpleRow({ kind: 'trinket', item: 'chaotic_censer' }, 4, 3, key)
    expect(row()).toEqual({ key, kind: 'trinket', item: 'chaotic_censer' })
  })

  it('drops an upgrade the new item cannot reach', () => {
    saveSimpleRow({ kind: 'melee_weapon', item: 'longsword' }, 4, 5, key)
    expect(row()?.minUpgrade).toBe(5)
    saveSimpleRow({ kind: 'melee_weapon', item: 'sword' }, 4, 5, key)
    expect(row()?.minUpgrade).toBeUndefined()
  })

  it('clears the item back to any', () => {
    saveSimpleRow({ kind: 'ring' }, 4, undefined, key)
    expect(row()).toEqual({ key, kind: 'ring' })
  })
})

it('refuses edits while a search runs', () => {
  addRing()
  const before = $query.get()
  searchStore.setState((state) => ({ ...state, state: 'running' }))
  addRing()
  setMatchMode('any')
  clearQuery()
  expect($query.get()).toBe(before)
})

it('clears an Advanced query back to the empty Simple query', () => {
  setQuery({ ...defaultQueryState(), requireBlacksmith: true })
  expect(toSimple($query.get())).toBeNull()
  clearQuery()
  expect(simple()).toEqual({ matchMode: 'all', maxDepth: 24, constraints: [] })
})
