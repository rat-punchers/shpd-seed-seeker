import { CornersOutIcon, MinusIcon, PlusIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@seed-seeker/design/ui/tooltip'
import type { ReactNode } from 'react'

/** The zoom scale is relative to the full floor, independent of screen size. */
export function MapSettingsPanel({
  zoom,
  canZoomIn,
  canZoomOut,
  onZoomIn,
  onZoomOut,
}: {
  zoom: number
  canZoomIn: boolean
  canZoomOut: boolean
  onZoomIn: () => void
  onZoomOut: () => void
}) {
  return (
    <div
      className="col-start-1 row-start-2 flex items-center py-1 pl-1 sm:pl-2"
      data-testid="map-settings-panel"
    >
      <ZoomButton
        label="Zoom map out"
        shortcut="-"
        enabled={canZoomOut}
        onClick={onZoomOut}
      >
        <MinusIcon />
      </ZoomButton>
      <span
        className="w-12 text-center font-mono text-sm tabular-nums"
        title="Zoom relative to the full floor"
        data-map-scale
      >
        {zoom.toFixed(1)}×
      </span>
      <ZoomButton
        label="Zoom map in"
        shortcut="+"
        enabled={canZoomIn}
        onClick={onZoomIn}
      >
        <PlusIcon />
      </ZoomButton>
    </div>
  )
}

export function FitMap({
  enabled,
  onClick,
}: {
  enabled: boolean
  onClick: () => void
}) {
  return (
    <div className="ml-1 border-l pl-1">
      <ZoomButton
        label="Fit whole map"
        shortcut="0"
        enabled={enabled}
        onClick={onClick}
      >
        <CornersOutIcon />
        <span className="hidden min-[360px]:inline">Fit</span>
      </ZoomButton>
    </div>
  )
}

function ZoomButton({
  label,
  shortcut,
  enabled,
  onClick,
  children,
}: {
  label: string
  shortcut: string
  enabled: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          aria-label={label}
          aria-keyshortcuts={shortcut}
          aria-disabled={!enabled}
          className="min-w-9 touch-manipulation gap-1.5 px-2 max-sm:h-11 max-sm:min-w-11 aria-disabled:opacity-40"
          onClick={() => {
            if (enabled) onClick()
          }}
        >
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent>
        {label} <Kbd>{shortcut}</Kbd>
      </TooltipContent>
    </Tooltip>
  )
}
