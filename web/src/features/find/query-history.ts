import { $findView, setFindView } from '../../app/store/find-view'
import { $query, setQuery } from '../../app/store/query'
import type { QueryState } from '../../engine/types'
import { hasOpenOverlay } from '../../shared/keyboard'
import { AppStore } from '../../shared/store/persistent'
import { typingOrModal } from '../analyze/navigation'
import { toQueryJson } from '../query/query'
import { anySearchActive } from '../search/tabs'
import { isSimpleRepresentable } from './simple'

/** Immutable queries make a bounded undo stack inexpensive. Never persisted. */
const past: QueryState[] = []
const future: QueryState[] = []
const LIMIT = 40
export const $history = new AppStore({ undo: false, redo: false })
let restoring = false
let floorDrag: 'started' | 'changed' | undefined

function publish() {
  $history.set({ undo: past.length > 0, redo: future.length > 0 })
}

/** Record a slider drag as one edit. Other changes always get their own step. */
export function beginFloorDrag() {
  floorDrag = 'started'
}

export function endFloorDrag() {
  floorDrag = undefined
}

export function moveHistory(direction: 'undo' | 'redo') {
  if (anySearchActive() || hasOpenOverlay()) return
  const from = direction === 'undo' ? past : future
  const to = direction === 'undo' ? future : past
  const target = from.pop()
  if (!target) return
  to.push($query.get())
  restoring = true
  try {
    setQuery(target)
    if ($findView.get() === 'simple' && !isSimpleRepresentable(target))
      setFindView('advanced')
  } finally {
    restoring = false
    endFloorDrag()
    publish()
  }
}

export function initQueryHistory() {
  let previous = $query.get()
  const subscription = $query.subscribe((current) => {
    const before = previous
    previous = current
    if (restoring || toQueryJson(before) === toQueryJson(current)) return
    const dragging =
      floorDrag &&
      before.maxDepth !== current.maxDepth &&
      toQueryJson({ ...before, maxDepth: current.maxDepth }) ===
        toQueryJson(current)
    if (!dragging || floorDrag !== 'changed') {
      past.push(before)
      if (past.length > LIMIT) past.shift()
    }
    floorDrag = dragging ? 'changed' : undefined
    if (dragging && past.at(-1)?.maxDepth === current.maxDepth) {
      // Dragging back to the starting point should leave no extra undo step.
      past.pop()
      beginFloorDrag()
    }
    future.length = 0
    publish()
  })
  return () => {
    subscription.unsubscribe()
    past.length = future.length = 0
    endFloorDrag()
    publish()
  }
}

export function historyShortcut(event: KeyboardEvent) {
  if (
    event.repeat ||
    event.altKey ||
    !(event.metaKey || event.ctrlKey) ||
    typingOrModal(event) ||
    hasOpenOverlay() ||
    anySearchActive()
  )
    return
  const key = event.key.toLowerCase()
  if (key !== 'z' && key !== 'y') return
  const direction = key === 'y' || event.shiftKey ? 'redo' : 'undo'
  if (!$history.get()[direction]) return
  event.preventDefault()
  moveHistory(direction)
}
