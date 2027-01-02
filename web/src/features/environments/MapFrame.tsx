import { BinocularsIcon } from '@phosphor-icons/react'
import type { CSSProperties, ReactNode } from 'react'

export type WireTone = 'active' | 'ready' | 'off' | 'add'

export interface MapRow {
  id: string
  tone: WireTone
  /** How the work travels, when it leaves this device. */
  route?: string
  node: ReactNode
}

const ROW = 84

/** A search on one side, the devices that run it on the other. Rows share one
 * height, so the wires need no measuring. A narrow map becomes a tree. */
export function MapFrame({
  title,
  detail,
  active,
  rows,
}: {
  title: string
  detail: string
  active: boolean
  rows: MapRow[]
}) {
  const height = rows.length * ROW
  // Stay beside the first devices when the list outgrows the panel.
  const hub = Math.min(height / 2, ROW * 2.5)
  return (
    <div
      className="env-map"
      style={{ '--row': `${ROW}px`, '--hub': `${hub}px` } as CSSProperties}
    >
      <div className="env-map-grid">
        <div className="env-hub" data-active={active}>
          <BinocularsIcon aria-hidden weight="duotone" />
          <div className="min-w-0">
            <p className="truncate font-pixel text-px-1" title={title}>
              {title}
            </p>
            <p className="truncate text-xs text-muted-foreground tabular-nums">
              {detail}
            </p>
          </div>
        </div>
        <svg
          aria-hidden="true"
          className="env-wires"
          viewBox={`0 0 100 ${height}`}
          height={height}
          preserveAspectRatio="none"
        >
          {rows.map(({ id, tone }, index) => {
            const y = (index + 0.5) * ROW
            const path = `M0 ${hub}C34 ${hub} 10 ${y} 46 ${y}H100`
            return (
              <g key={id} data-tone={tone}>
                <path d={path} />
                {tone === 'active' && <path d={path} className="env-flow" />}
              </g>
            )
          })}
        </svg>
        <ul aria-label="Devices" className="env-nodes">
          {rows.map(({ id, tone, route, node }) => (
            <li key={id} data-tone={tone}>
              {route && <span className="env-route">{route}</span>}
              {node}
            </li>
          ))}
        </ul>
      </div>
    </div>
  )
}
