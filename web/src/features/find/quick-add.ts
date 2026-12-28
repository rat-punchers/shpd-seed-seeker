import { $findView } from '../../app/store/find-view'
import { $query } from '../../app/store/query'
import type { QueryState } from '../../engine/types'
import { $savedFocus, applyBoardEdits } from '../advanced/store'
import { defaultQueryState, toQueryJson } from '../query/query'
import { anySearchActive } from '../search/tabs'
import { type SimpleQuery, toSimple } from './simple'
import { MAX_SIMPLE_ROWS, newRowDepth, saveSimpleRow } from './simple-edit'
import type { ItemChoice } from './simple-items'

const initial = toQueryJson(defaultQueryState())
export const isPristine = (query: QueryState) =>
  !query.requirements.length && toQueryJson(query) === initial

export function simpleAddProblem(simple: SimpleQuery | null) {
  if (!simple) return 'Use Advanced to edit this search.'
  if (simple.constraints.length >= MAX_SIMPLE_ROWS)
    return 'Switch to Advanced to add more items.'
  return null
}

/** Add through the current editor so grouping and per-item floors are kept. */
export function quickAdd({ kind, item }: ItemChoice): string | null {
  if (anySearchActive())
    return 'Wait for the search to finish or cancel it first.'
  const query = $query.get()
  if ($findView.get() === 'simple') {
    const simple = toSimple(query)
    const problem = simpleAddProblem(simple)
    if (problem || !simple) return problem
    saveSimpleRow({ kind, item }, newRowDepth(simple))
    return null
  }
  const { notice, focus } = applyBoardEdits([
    {
      type: 'save',
      key: null,
      requirement: { kind, ...(item ? { item } : {}) },
      count: 1,
      total: null,
      copy_depth: null,
    },
  ])
  if (!notice && focus != null) $savedFocus.set({ key: focus })
  return notice
}
