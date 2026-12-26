import { cn } from '@seed-seeker/design/utils'
import { type ReactNode, useId, useLayoutEffect, useRef, useState } from 'react'
import {
  hasInspection,
  inspectionBounds,
  inspectionKey,
  inspectPoint,
  type MapInspection,
} from './item-inspection'
import { MapInspectPanel } from './MapInspectPanel'
import { MapLocator } from './MapLocator'
import { FitMap, MapSettingsPanel } from './MapSettingsPanel'
import {
  layoutMapView,
  type MapFrame,
  type MapMetrics,
  revealPoint,
} from './map-view'
import type { MapBundle } from './types'
import { useMapInput, ZOOM_STEP } from './use-map-input'

/** The map moves in its own viewport. Controls and details never intercept a tile tap. */
export function MapStage({
  bundle,
  pinned,
  onPin,
  children,
}: {
  bundle: MapBundle
  pinned: MapInspection | null
  onPin: (inspection: MapInspection | null) => void
  children: (
    frame: MapFrame | null,
    moving: boolean,
    inspection: MapInspection | null
  ) => ReactNode
}) {
  const { map } = bundle
  const tile = map.scene.tileSize
  const contentWidth = map.width * tile
  const contentHeight = map.height * tile
  const containerRef = useRef<HTMLDivElement>(null)
  const instructions = useId()
  const metricsRef = useRef<MapMetrics>({
    width: 0,
    height: 0,
    contentWidth,
    contentHeight,
    minZoom: 1,
    maxZoom: 1,
  })
  const [frame, setFrame] = useState<MapFrame | null>(null)
  const [hover, setHover] = useState<MapInspection | null>(null)

  useLayoutEffect(() => {
    const node = containerRef.current
    if (!node) return
    const measure = () => {
      const width = node.clientWidth
      const height = node.clientHeight
      setFrame((current) => {
        const next = layoutMapView({
          width,
          height,
          contentWidth,
          contentHeight,
          rasterScale: 1,
          // Keep a fitted floor fitted when a phone rotates.
          previous:
            current && current.view.zoom > current.minZoom * 1.001
              ? current.view
              : null,
        })
        metricsRef.current = {
          width,
          height,
          contentWidth,
          contentHeight,
          minZoom: next.minZoom,
          maxZoom: next.maxZoom,
        }
        return next
      })
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(node)
    return () => observer.disconnect()
  }, [contentWidth, contentHeight])

  function clear() {
    if (hover) setHover(null)
    if (pinned) onPin(null)
  }

  const { active, zoomBy, events } = useMapInput({
    containerRef,
    metricsRef,
    setFrame,
    clear,
    inspect: ({ x, y }, tap) => {
      if (!frame || (pinned && !tap)) return
      const { view } = frame
      const target = inspectPoint(
        map,
        (x - view.x) / view.zoom,
        (y - view.y) / view.zoom
      )
      const next = hasInspection(target) ? target : null
      if (tap) {
        setHover(null)
        onPin(inspectionKey(pinned) === inspectionKey(next) ? null : next)
      } else if (inspectionKey(hover) !== inspectionKey(next)) {
        setHover(next)
      }
    },
  })

  function locate(inspection: MapInspection) {
    const [left, top, width, height] = inspectionBounds(
      inspection,
      map.width,
      tile
    )
    setHover(null)
    onPin(inspection)
    setFrame(
      (current) =>
        current &&
        revealPoint(
          current,
          metricsRef.current,
          left + width / 2,
          top + height / 2
        )
    )
  }

  const focusMap = () => containerRef.current?.focus({ preventScroll: true })
  const zoom = frame?.view.zoom ?? 1
  const pannable =
    frame &&
    (contentWidth * zoom > frame.width + 1 ||
      contentHeight * zoom > frame.height + 1)
  const canZoomOut = !!frame && zoom > frame.minZoom * 1.001
  const inspection = pinned ?? hover

  return (
    <div className="bg-card text-card-foreground grid size-full grid-cols-[auto_minmax(0,1fr)] grid-rows-[minmax(0,1fr)_auto]">
      <MapSettingsPanel
        zoom={zoom / (frame?.minZoom ?? 1)}
        canZoomIn={!!frame && zoom < frame.maxZoom * 0.999}
        canZoomOut={canZoomOut}
        onZoomIn={() => zoomBy(ZOOM_STEP)}
        onZoomOut={() => zoomBy(1 / ZOOM_STEP)}
      />
      <div className="relative col-span-full row-start-1 min-w-0 overflow-hidden bg-black/95">
        <div
          ref={containerRef}
          role="application"
          aria-label="Floor map"
          aria-roledescription="pannable map"
          aria-describedby={instructions}
          // biome-ignore lint/a11y/noNoninteractiveTabindex: the application takes pan, zoom and search keys.
          tabIndex={0}
          className={cn(
            'focus-visible:ring-ring relative size-full touch-none overflow-hidden outline-none select-none focus-visible:ring-2 focus-visible:ring-inset',
            pannable && 'cursor-grab active:cursor-grabbing',
            hover && 'cursor-pointer'
          )}
          data-testid="map-scroll-container"
          data-zoom={frame ? zoom.toFixed(4) : undefined}
          data-min-zoom={frame?.minZoom.toFixed(4)}
          data-max-zoom={frame?.maxZoom.toFixed(4)}
          data-pan-x={frame ? frame.view.x.toFixed(2) : undefined}
          data-pan-y={frame ? frame.view.y.toFixed(2) : undefined}
          {...events}
          onPointerLeave={() => setHover(null)}
          onDragStart={(event) => event.preventDefault()}
        >
          <div
            className="absolute top-0 left-0"
            style={{
              visibility: frame ? 'visible' : 'hidden',
              transform: `translate(${frame?.view.x ?? 0}px, ${frame?.view.y ?? 0}px)`,
            }}
          >
            {children(frame, active, inspection)}
          </div>
        </div>
        {inspection && frame ? (
          <MapInspectPanel
            key={inspectionKey(inspection)}
            inspection={inspection}
            bundle={bundle}
            frame={frame}
            onUnpin={
              pinned
                ? () => {
                    clear()
                    focusMap()
                  }
                : undefined
            }
          />
        ) : null}
      </div>
      <div className="row-start-2 flex items-center justify-between gap-1 py-1 pr-1.5 sm:pr-3">
        <FitMap enabled={canZoomOut} onClick={() => zoomBy(0)} />
        <span id={instructions} className="sr-only">
          Use the arrow keys to pan, plus or minus to zoom, 0 to fit and slash
          to locate an object. Escape unpins details or closes the map.
        </span>
        <span className="text-muted-foreground hidden text-sm md:block pointer-coarse:hidden">
          Drag to pan · Scroll to zoom · Click a tile to pin
        </span>
        <span className="text-muted-foreground hidden text-sm md:pointer-coarse:block">
          Pinch to zoom · Tap a tile to pin
        </span>
        <MapLocator bundle={bundle} onLocate={locate} focusMap={focusMap} />
      </div>
    </div>
  )
}
