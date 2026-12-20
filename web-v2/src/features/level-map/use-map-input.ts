import {
  type Dispatch,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
  type SetStateAction,
  useEffectEvent,
  useLayoutEffect,
  useRef,
} from 'react'
import {
  applyZoom,
  clamp,
  clampPan,
  type MapFrame,
  type MapMetrics,
  type MapView,
  panBy,
  wheelZoomFactor,
  zoomAtPoint,
} from './map-view'
import { useMapGesture } from './use-map-gesture'

const TAP_SLOP = 5
export const ZOOM_STEP = 1.5
const KEY_PAN = 48

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [KEY_PAN, 0],
  ArrowRight: [-KEY_PAN, 0],
  ArrowUp: [0, KEY_PAN],
  ArrowDown: [0, -KEY_PAN],
}

interface Point {
  x: number
  y: number
}

/** Tap, drag and pinch share one pointer history, including cancelled gestures. */
export function useMapInput({
  containerRef,
  metricsRef,
  setFrame,
  clear,
  inspect,
}: {
  containerRef: RefObject<HTMLDivElement | null>
  metricsRef: RefObject<MapMetrics>
  setFrame: Dispatch<SetStateAction<MapFrame | null>>
  clear: () => void
  inspect: (point: Point, tap: boolean) => void
}) {
  const pointers = useRef(new Map<number, Point>())
  const tap = useRef<Point | null>(null)
  const pinch = useRef<{ distance: number; midX: number; midY: number } | null>(
    null
  )
  const { active, move, end } = useMapGesture()
  const onWheelMove = useEffectEvent(clear)

  useLayoutEffect(() => {
    const node = containerRef.current
    if (!node) return

    // Native and non-passive, so a wheel or trackpad pinch zooms the map
    // instead of scrolling or zooming the page.
    const onWheel = (event: WheelEvent) => {
      event.preventDefault()
      const metrics = metricsRef.current
      if (metrics.width <= 0 || metrics.height <= 0) return
      const rect = node.getBoundingClientRect()
      const factor = wheelZoomFactor({
        deltaY: event.deltaY,
        deltaMode: event.deltaMode,
        pageHeight: metrics.height,
      })
      onWheelMove()
      move()
      if (pointers.current.size === 0) end()
      setFrame((current) =>
        applyZoom(
          current,
          metrics,
          factor,
          event.clientX - rect.left,
          event.clientY - rect.top
        )
      )
    }

    node.addEventListener('wheel', onWheel, { passive: false })
    return () => node.removeEventListener('wheel', onWheel)
  }, [move, end, containerRef, metricsRef, setFrame])

  function zoomBy(factor: number) {
    clear()
    const metrics = metricsRef.current
    move()
    end()
    setFrame((current) =>
      applyZoom(current, metrics, factor, metrics.width / 2, metrics.height / 2)
    )
  }

  function pointFrom(event: ReactPointerEvent) {
    const rect = event.currentTarget.getBoundingClientRect()
    return { x: event.clientX - rect.left, y: event.clientY - rect.top }
  }

  function rememberPinch() {
    const [first, second] = [...pointers.current.values()]
    if (!first || !second) {
      pinch.current = null
      return
    }
    pinch.current = {
      distance: Math.hypot(first.x - second.x, first.y - second.y),
      midX: (first.x + second.x) / 2,
      midY: (first.y + second.y) / 2,
    }
  }

  function onPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.pointerType === 'mouse' && event.button !== 0) return
    try {
      event.currentTarget.setPointerCapture(event.pointerId)
    } catch {
      // Synthetic or already-released pointers cannot be captured.
    }
    const point = pointFrom(event)
    tap.current = pointers.current.size ? null : point
    pointers.current.set(event.pointerId, point)
    rememberPinch()
  }

  function pinchTo(last: NonNullable<typeof pinch.current>) {
    const now = pinch.current
    if (!now || last.distance < 1 || now.distance < 1) return
    const metrics = metricsRef.current
    const factor = now.distance / last.distance
    setFrame((current) => {
      if (!current) return current
      const shifted: MapView = {
        ...current.view,
        x: current.view.x + (now.midX - last.midX),
        y: current.view.y + (now.midY - last.midY),
      }
      const zoom = clamp(
        shifted.zoom * factor,
        metrics.minZoom,
        metrics.maxZoom
      )
      return {
        ...current,
        view: clampPan(
          zoomAtPoint(shifted, zoom, now.midX, now.midY),
          metrics.width,
          metrics.height,
          metrics.contentWidth,
          metrics.contentHeight
        ),
      }
    })
  }

  function onPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const previous = pointers.current.get(event.pointerId)
    if (!previous) {
      if (event.buttons === 0 && event.pointerType !== 'touch') {
        inspect(pointFrom(event), false)
      }
      return
    }
    const next = pointFrom(event)
    // Do not pan or dismiss a pin for a little finger movement during a tap.
    const from = tap.current
    if (from && Math.hypot(next.x - from.x, next.y - from.y) <= TAP_SLOP) return
    tap.current = null
    pointers.current.set(event.pointerId, next)
    if (next.x === previous.x && next.y === previous.y) return
    clear()
    move()

    const last = pinch.current
    if (pointers.current.size >= 2 && last) {
      rememberPinch()
      pinchTo(last)
      return
    }
    const dx = next.x - previous.x
    const dy = next.y - previous.y
    setFrame((current) => panBy(current, metricsRef.current, dx, dy))
  }

  function endPointer(event: ReactPointerEvent<HTMLDivElement>) {
    if (!pointers.current.delete(event.pointerId)) return
    const from = tap.current
    tap.current = null
    if (from && event.type === 'pointerup') {
      const next = pointFrom(event)
      if (Math.hypot(next.x - from.x, next.y - from.y) <= TAP_SLOP)
        inspect(next, true)
    }
    rememberPinch()
    if (pointers.current.size === 0) end()
  }

  function onKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    if (event.ctrlKey || event.metaKey || event.altKey) return
    const metrics = metricsRef.current
    const arrow = ARROWS[event.key]
    if (!arrow) return
    clear()
    setFrame((current) => panBy(current, metrics, arrow[0], arrow[1]))
    event.preventDefault()
    event.stopPropagation()
  }

  return {
    active,
    zoomBy,
    events: {
      onKeyDown,
      onPointerDown,
      onPointerMove,
      onPointerUp: endPointer,
      onPointerCancel: endPointer,
      onLostPointerCapture: endPointer,
    },
  }
}

/** Route dialog shortcuts to the same controls used by pointer and touch. */
export function mapShortcut(event: ReactKeyboardEvent<HTMLDivElement>) {
  if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey)
    return
  // Ignore keys typed in the locator, rendered in a separate portal.
  if (!event.currentTarget.contains(event.target as Node)) return
  const key = event.key === '=' ? '+' : event.key
  if (!['[', ']', '/', '-', '+', '0'].includes(key)) return
  event.preventDefault()
  event.stopPropagation()
  if (event.repeat && key !== '+' && key !== '-') return
  if (key === '[' || key === ']') {
    // The focused viewport is replaced on floor changes.
    event.currentTarget.focus({ preventScroll: true })
  }
  event.currentTarget
    .querySelector<HTMLButtonElement>(`button[aria-keyshortcuts="${key}"]`)
    ?.click()
}
