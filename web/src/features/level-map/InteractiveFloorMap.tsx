import { cn } from '@seed-seeker/design/utils'
import { FloorMapCanvas } from './FloorMapCanvas'
import { inspectionBounds, type MapInspection } from './item-inspection'
import { MapStage } from './MapStage'
import type { MapBundle } from './types'

/** Paint the game on the canvas, with the selected sprite outlined above it. */
export function InteractiveFloorMap({
  bundle,
  label,
  pinned,
  onPin,
}: {
  bundle: MapBundle
  label: string
  pinned: MapInspection | null
  onPin: (inspection: MapInspection | null) => void
}) {
  const { map } = bundle
  const tile = map.scene.tileSize
  const contentWidth = map.width * tile
  const contentHeight = map.height * tile

  return (
    <section
      aria-label="Floor map with tile details"
      className="relative size-full"
      data-testid="interactive-floor-map"
    >
      <MapStage bundle={bundle} pinned={pinned} onPin={onPin}>
        {(frame, moving, inspection) => (
          <div
            className="relative leading-none"
            style={{
              width: contentWidth * (frame?.view.zoom ?? 1),
              height: contentHeight * (frame?.view.zoom ?? 1),
            }}
          >
            <FloorMapCanvas
              bundle={bundle}
              focusCell={inspection?.cell ?? null}
              frame={frame}
              moving={moving}
              label={label}
            />
            {inspection ? (
              <CellHighlight
                inspection={inspection}
                columns={map.width}
                tile={tile}
                contentWidth={contentWidth}
                contentHeight={contentHeight}
              />
            ) : null}
          </div>
        )}
      </MapStage>
    </section>
  )
}

/** Outlines the inspected sprite or cell, dashed when it is a secret. */
function CellHighlight({
  inspection,
  columns,
  tile,
  contentWidth,
  contentHeight,
}: {
  inspection: MapInspection
  columns: number
  tile: number
  contentWidth: number
  contentHeight: number
}) {
  const [left, top, width, height] = inspectionBounds(inspection, columns, tile)
  return (
    <div
      aria-hidden
      className={cn(
        'dark pointer-events-none absolute outline-2 outline-primary ring-4 ring-black/70',
        (inspection.tip?.hidden ||
          inspection.traps.some((trap) => trap.hidden)) &&
          'outline-dashed'
      )}
      style={{
        left: `${(left / contentWidth) * 100}%`,
        top: `${(top / contentHeight) * 100}%`,
        width: `${(width / contentWidth) * 100}%`,
        height: `${(height / contentHeight) * 100}%`,
      }}
    />
  )
}
