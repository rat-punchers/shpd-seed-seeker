import {
  type PointerEvent as ReactPointerEvent,
  type RefObject,
  useEffect,
  useRef,
  useState,
} from 'react'
import { scrollDrag } from './drag-scroll'
import { type DragSource, type DropTarget, targetAt } from './drop'

const DRAG_THRESHOLD = 5
const LONG_PRESS_MS = 480

/** A chip in flight: what it is, where it is held, and over which target. */
export interface DragState {
  source: DragSource
  x: number
  y: number
  over: DropTarget | null
}

interface Press {
  key: DragSource
  id: number
  x: number
  y: number
  timer: number | undefined
  canDrag: boolean
  dragging: boolean
}

/** What a press on a chip turns into. */
export interface PointerActions {
  /** A touch held still: the chip's menu at the press. */
  onLongPress: (key: DragSource, x: number, y: number) => void
  /** A press that moved far enough to become a drag. */
  onDragStart: () => void
  /** A drag released over `state.over`. */
  onDrop: (state: DragState) => void
}

/**
 * Taps and keyboard activation use the edit button's native click. Dragging
 * works across its face with a mouse and from its grip on a touchscreen,
 * leaving the rest of a long board available for scrolling.
 */
export function usePointer(
  wrapRef: RefObject<HTMLDivElement | null>,
  actions: PointerActions
) {
  const [drag, setDrag] = useState<DragState | null>(null)
  const pressRef = useRef<Press | null>(null)
  const dragRef = useRef<DragState | null>(null)
  const suppressClick = useRef(false)

  useEffect(() => () => window.clearTimeout(pressRef.current?.timer), [])

  const updateDrag = (next: DragState | null) => {
    dragRef.current = next
    setDrag(next)
  }

  // Recheck the drop target as the rows move under a stationary pointer.
  useEffect(() => {
    const board = wrapRef.current
    if (!drag || !board) return
    const frame = requestAnimationFrame(() => {
      if (dragRef.current !== drag || !scrollDrag(board, drag.x, drag.y)) return
      const next = {
        ...drag,
        over: targetAt(board, drag.x, drag.y, drag.source),
      }
      dragRef.current = next
      setDrag(next)
    })
    return () => cancelAnimationFrame(frame)
  }, [drag, wrapRef])

  const onPointerDown =
    (key: DragSource) => (event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0 || pressRef.current) return
      const target = event.target as HTMLElement
      if (target.closest('[data-no-drag]')) return
      suppressClick.current = false
      // Capture on the button itself so a short press still clicks it.
      const button = target.closest('button') ?? event.currentTarget
      button.setPointerCapture(event.pointerId)
      const timer =
        event.pointerType === 'mouse'
          ? undefined
          : window.setTimeout(() => {
              const press = pressRef.current
              if (!press || press.dragging) return
              pressRef.current = null
              suppressClick.current = true
              actions.onLongPress(key, press.x, press.y)
            }, LONG_PRESS_MS)
      pressRef.current = {
        key,
        id: event.pointerId,
        x: event.clientX,
        y: event.clientY,
        timer,
        canDrag:
          event.pointerType !== 'touch' ||
          Boolean(target.closest('[data-drag-handle]')),
        dragging: false,
      }
    }

  const onPointerMove = (event: ReactPointerEvent<HTMLElement>) => {
    const press = pressRef.current
    if (!press || press.id !== event.pointerId) return
    if (!press.dragging) {
      const moved = Math.hypot(event.clientX - press.x, event.clientY - press.y)
      if (moved < (event.pointerType === 'touch' ? 10 : DRAG_THRESHOLD)) return
      window.clearTimeout(press.timer)
      suppressClick.current = true
      if (!press.canDrag) {
        pressRef.current = null
        return
      }
      press.dragging = true
      actions.onDragStart()
    }
    updateDrag({
      source: press.key,
      x: event.clientX,
      y: event.clientY,
      over: targetAt(wrapRef.current, event.clientX, event.clientY, press.key),
    })
  }

  const onPointerUp = (event: ReactPointerEvent<HTMLElement>) => {
    const press = pressRef.current
    if (!press || press.id !== event.pointerId) return
    pressRef.current = null
    window.clearTimeout(press.timer)
    if (!press.dragging) return
    const state = dragRef.current
    updateDrag(null)
    if (state)
      actions.onDrop({
        ...state,
        over: targetAt(
          wrapRef.current,
          event.clientX,
          event.clientY,
          state.source
        ),
      })
  }

  /** Drops the press or drag in progress without acting on it. */
  const cancel = () => {
    const press = pressRef.current
    pressRef.current = null
    if (press) {
      window.clearTimeout(press.timer)
      suppressClick.current = true
    }
    updateDrag(null)
  }

  return {
    drag,
    cancel,
    suppressClick: (fromPointer: boolean) =>
      fromPointer && suppressClick.current,
    handlers: (key: DragSource) => ({
      onPointerDown: onPointerDown(key),
      onPointerMove,
      onPointerUp,
      onPointerCancel: cancel,
      onLostPointerCapture: cancel,
    }),
  }
}
