import { $query, setQuery } from '../../app/store/query'
import { defaultQueryState, MAX_DEPTH } from '../query/query'
import { nextKeyHint, noteNextKey } from '../query/requirements/board'
import { anySearchActive } from '../search/tabs'
import {
  fromSimple,
  type MatchMode,
  type SimpleConstraint,
  type SimpleQuery,
  toSimple,
} from './simple'
import { DEFAULT_ROW_DEPTH, upgradeLevels } from './simple-items'

/** The most rows Simple offers; Advanced has no such cap. */
export const MAX_SIMPLE_ROWS = 32

/** The floor a row searches to: its own limit, else the query's. */
export const rowDepth = (simple: SimpleQuery, row: SimpleConstraint): number =>
  row.maxDepth ?? simple.maxDepth

/** Respect a custom scope from Advanced, otherwise start in the Sewers. */
export function newRowDepth(simple: SimpleQuery): number {
  return simple.constraints.length
    ? Math.max(...simple.constraints.map((row) => rowDepth(simple, row)))
    : simple.maxDepth === MAX_DEPTH
      ? DEFAULT_ROW_DEPTH
      : simple.maxDepth
}

/** Compress absolute item floors back into a query limit and earlier stops. */
function withDepths(simple: SimpleQuery): SimpleQuery {
  if (simple.constraints.length === 0) return simple
  const maxDepth = newRowDepth(simple)
  return {
    ...simple,
    maxDepth,
    constraints: simple.constraints.map((row) => {
      const { maxDepth: _, ...rest } = row
      const depth = rowDepth(simple, row)
      return depth < maxDepth ? { ...rest, maxDepth: depth } : rest
    }),
  }
}

/** Applies a Simple edit to the saved query. Refused while a search runs. */
function editSimple(change: (simple: SimpleQuery) => SimpleQuery): void {
  if (anySearchActive()) return
  const simple = toSimple($query.get())
  if (!simple) return
  const next = change(simple)
  if (next !== simple) setQuery(fromSimple(next))
}

type Item = Pick<SimpleConstraint, 'kind' | 'item'>

/** Changing the item keeps the chosen upgrade only if it still fits. */
export function keptUpgrade(
  { kind, item }: Item,
  level?: number
): number | undefined {
  return level !== undefined && upgradeLevels(kind, item).includes(level)
    ? level
    : undefined
}

/** The dialog commits its choice and both limits together, never a placeholder. */
export function saveSimpleRow(
  choice: Item,
  depth: number,
  minUpgrade?: number,
  existingKey?: number
): void {
  editSimple((simple) => {
    const rows = simple.constraints
    const existing = rows.find((row) => row.key === existingKey)
    if (existingKey !== undefined && !existing) return simple
    if (!existing && rows.length >= MAX_SIMPLE_ROWS) return simple
    const { kind, item } = choice
    const upgrade = keptUpgrade(choice, minUpgrade)
    if (
      existing &&
      existing.kind === kind &&
      existing.item === item &&
      existing.minUpgrade === upgrade &&
      rowDepth(simple, existing) === depth
    )
      return simple

    const key =
      existing?.key ??
      Math.max(nextKeyHint(), ...rows.map((row) => row.key + 1))
    noteNextKey(key + 1)
    const saved = {
      key,
      kind,
      ...(item ? { item } : {}),
      ...(upgrade !== undefined ? { minUpgrade: upgrade } : {}),
      maxDepth: depth,
    }
    const constraints = existing
      ? rows.map((row) => (row.key === key ? saved : row))
      : [...rows, saved]
    return withDepths({ ...simple, constraints })
  })
}

export function removeSimpleRow(key: number): void {
  editSimple((simple) =>
    withDepths({
      ...simple,
      constraints: simple.constraints.filter((row) => row.key !== key),
    })
  )
}

export function setMatchMode(matchMode: MatchMode): void {
  editSimple((simple) => ({ ...simple, matchMode }))
}

/** Replaces the saved query with an empty one, from any view. */
export function clearQuery(): void {
  if (anySearchActive()) return
  setQuery(defaultQueryState())
}
