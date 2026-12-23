// Zoom and pan of the map stage. The view places the unscaled canvas
// (map pixels times the raster scale) at `zoom` with its top-left at x, y.

/** Map pixels per tile at raster scale 1 (`levelMaps.tileSize`). */
export const TILE_PX = 16
/** Largest on-screen tile. Enough to read pixel art, still bounded. */
export const MAX_TILE_CSS = 128

const FIT_PADDING = 16
const PAN_MARGIN = 48

export interface MapView {
  zoom: number
  x: number
  y: number
}

export interface MapFrame {
  view: MapView
  minZoom: number
  maxZoom: number
  width: number
  height: number
}

/** Stage size and the zoom bounds a frame was laid out with. */
export interface MapMetrics {
  width: number
  height: number
  contentWidth: number
  contentHeight: number
  minZoom: number
  maxZoom: number
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

/** View zoom that fits the unscaled canvas inside the stage with padding. */
export function fitZoom(
  width: number,
  height: number,
  contentWidth: number,
  contentHeight: number
): number {
  const availableWidth = Math.max(1, width - FIT_PADDING * 2)
  const availableHeight = Math.max(1, height - FIT_PADDING * 2)
  return Math.min(
    availableWidth / contentWidth,
    availableHeight / contentHeight
  )
}

export function zoomBounds(rasterScale: number, fittedZoom: number) {
  const maxZoom = MAX_TILE_CSS / (TILE_PX * rasterScale)
  const minZoom = Math.min(Math.max(fittedZoom, 0.0001), maxZoom)
  return { minZoom, maxZoom: Math.max(minZoom, maxZoom) }
}

export function centeredView(
  zoom: number,
  width: number,
  height: number,
  contentWidth: number,
  contentHeight: number
): MapView {
  return {
    zoom,
    x: (width - contentWidth * zoom) / 2,
    y: (height - contentHeight * zoom) / 2,
  }
}

/** Keep the point under the cursor fixed while the zoom changes. */
export function zoomAtPoint(
  view: MapView,
  nextZoom: number,
  anchorX: number,
  anchorY: number
): MapView {
  const ratio = nextZoom / view.zoom
  return {
    zoom: nextZoom,
    x: anchorX - (anchorX - view.x) * ratio,
    y: anchorY - (anchorY - view.y) * ratio,
  }
}

function clampAxis(
  offset: number,
  container: number,
  display: number,
  margin: number
) {
  if (display <= container) return (container - display) / 2
  return clamp(offset, container - display - margin, margin)
}

/** A smaller map is centred; a larger one may move until a margin shows. */
export function clampPan(
  view: MapView,
  width: number,
  height: number,
  contentWidth: number,
  contentHeight: number
): MapView {
  return {
    zoom: view.zoom,
    x: clampAxis(view.x, width, contentWidth * view.zoom, PAN_MARGIN),
    y: clampAxis(view.y, height, contentHeight * view.zoom, PAN_MARGIN),
  }
}

/** Fits a new stage, or keeps the previous view inside a resized one. */
export function layoutMapView(input: {
  width: number
  height: number
  contentWidth: number
  contentHeight: number
  rasterScale: number
  previous: MapView | null
}): MapFrame {
  const { width, height, contentWidth, contentHeight, rasterScale, previous } =
    input
  if (width <= 0 || height <= 0 || contentWidth <= 0 || contentHeight <= 0) {
    return {
      view: { zoom: 1, x: 0, y: 0 },
      minZoom: 1,
      maxZoom: 1,
      width,
      height,
    }
  }

  const fitted = fitZoom(width, height, contentWidth, contentHeight)
  const { minZoom, maxZoom } = zoomBounds(rasterScale, fitted)
  const zoom = clamp(previous?.zoom ?? fitted, minZoom, maxZoom)
  const base = previous
    ? { ...previous, zoom }
    : centeredView(zoom, width, height, contentWidth, contentHeight)
  return {
    minZoom,
    maxZoom,
    width,
    height,
    view: clampPan(base, width, height, contentWidth, contentHeight),
  }
}

export function wheelZoomFactor(event: {
  deltaY: number
  deltaMode: number
  pageHeight: number
}): number {
  let delta = event.deltaY
  if (event.deltaMode === 1) delta *= 16
  else if (event.deltaMode === 2) delta *= event.pageHeight
  return Math.exp(-delta * 0.0015)
}

/** Moves the view by a stage-pixel offset, inside the pan bounds. */
export function panBy(
  current: MapFrame | null,
  metrics: MapMetrics,
  dx: number,
  dy: number
): MapFrame | null {
  if (!current) return current
  const view = {
    ...current.view,
    x: current.view.x + dx,
    y: current.view.y + dy,
  }
  return {
    ...current,
    view: clampPan(
      view,
      metrics.width,
      metrics.height,
      metrics.contentWidth,
      metrics.contentHeight
    ),
  }
}

/** Multiplies the zoom about a stage point, inside the zoom and pan bounds. */
export function applyZoom(
  current: MapFrame | null,
  metrics: MapMetrics,
  factor: number,
  anchorX: number,
  anchorY: number
): MapFrame | null {
  if (!current || metrics.width <= 0 || metrics.height <= 0) return current
  const nextZoom = clamp(
    current.view.zoom * factor,
    metrics.minZoom,
    metrics.maxZoom
  )
  return {
    ...current,
    view: clampPan(
      zoomAtPoint(current.view, nextZoom, anchorX, anchorY),
      metrics.width,
      metrics.height,
      metrics.contentWidth,
      metrics.contentHeight
    ),
  }
}

/** Reveal a selected map point at a legible scale, without zooming out. */
export function revealPoint(
  frame: MapFrame,
  metrics: MapMetrics,
  mapX: number,
  mapY: number
): MapFrame {
  const zoom = Math.min(frame.maxZoom, Math.max(frame.view.zoom, 3))
  const view = {
    x: frame.width / 2 - mapX * zoom,
    y: frame.height / 2 - mapY * zoom,
    zoom,
  }
  return {
    ...frame,
    view: clampPan(
      view,
      frame.width,
      frame.height,
      metrics.contentWidth,
      metrics.contentHeight
    ),
  }
}

interface DetailsPosition {
  top?: number
  bottom?: number
  left?: number
  right?: number
  width: 'auto' | number
  maxHeight: number
}

/** Keep details on the far side of the tile, including after a resize. */
export function detailsPosition(
  frame: MapFrame,
  [left, top, w, h]: [number, number, number, number]
): DetailsPosition {
  const { view, width, height } = frame
  const x = view.x + (left + w / 2) * view.zoom
  const y = view.y + (top + h / 2) * view.zoom
  const edge = 8
  const gap = 14
  if (width < 600 && (width < 480 || height >= 320)) {
    return {
      left: edge,
      right: edge,
      width: 'auto',
      maxHeight: clamp(height / 2 - edge - gap - (h * view.zoom) / 2, 96, 320),
      ...(y > height / 2 ? { top: edge } : { bottom: edge }),
    }
  }
  const distance = (w * view.zoom) / 2 + gap
  const panelWidth = clamp(width / 2 - distance - edge, 192, 320)
  const panelHeight = Math.min(320, height - edge * 2)
  return {
    width: panelWidth,
    maxHeight: panelHeight,
    top: clamp(y - 32, edge, height - panelHeight - edge),
    ...(x > width / 2
      ? { right: Math.min(width - x + distance, width - panelWidth - edge) }
      : { left: Math.min(x + distance, width - panelWidth - edge) }),
  }
}
