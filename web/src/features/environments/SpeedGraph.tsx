import { useId, useState } from 'react'
import { formatRate } from '../../shared/format'
import { HOUR, type SpeedSample } from './community'
import { HISTORY_LIMIT, validTimestamp } from './community-snapshot'

const MINUTE = 60_000
const label = (value: number) => formatRate(value).replace('/s', '')

// Keep gaps in the line where no host reported activity.
function series(history: SpeedSample[], start: number, max: number) {
  const lines: { x: number; y: number }[][] = []
  for (const point of history) {
    const x = ((point.at - start) / MINUTE) * 5
    const y = 84 - (80 * point.rate) / max
    const last = lines.at(-1)
    if (last && last.at(-1)?.x === x - 5) last.push({ x, y })
    else lines.push([{ x, y }])
  }
  return lines
}

export function SpeedGraph({
  history,
  now,
}: {
  history: SpeedSample[]
  now: number
}) {
  const id = useId()
  const [selected, setSelected] = useState<number>()
  const start = Math.floor(now / MINUTE) * MINUTE - HOUR
  const samples = history
    .slice(-HISTORY_LIMIT)
    .filter(
      (sample) =>
        validTimestamp(sample?.at) &&
        Number.isFinite(sample.rate) &&
        sample.rate >= 0
    )
  let max = 0
  for (const sample of samples) max = Math.max(max, sample.rate)
  if (!max)
    return (
      <p className="my-3 grid min-h-20 place-items-center border-y border-dashed px-4 text-center text-muted-foreground">
        The graph starts when a search reports its speed.
      </p>
    )
  const index = selected ?? 60
  const at = start + index * MINUTE
  const sample = samples.find((p) => p.at === at)
  const time = new Date(at).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
  })
  const value = sample
    ? `${sample.rate.toLocaleString()} seeds/sec`
    : 'No report'
  const description = `${time} · ${value}`
  return (
    <figure
      className="mt-2"
      aria-label={`Public search speed over the past hour. Peak ${formatRate(max)}.`}
    >
      <div className="mb-2 text-xs text-muted-foreground">
        {selected === undefined ? 'One-minute peaks · Last hour' : description}
      </div>
      <div className="flex gap-2">
        <div className="flex flex-col justify-between pb-0.5 font-mono text-[11px] leading-none text-muted-foreground">
          <span>{label(max)}</span>
          <span>{label(max / 2)}</span>
          <span>0</span>
        </div>
        <div className="relative min-w-0 flex-1 focus-within:outline focus-within:outline-ring">
          <svg
            viewBox="0 0 300 88"
            preserveAspectRatio="none"
            aria-hidden
            className="h-[88px] w-full overflow-visible text-primary"
          >
            <defs>
              <linearGradient id={id} x1="0" x2="0" y1="0" y2="1">
                <stop stopColor="currentColor" stopOpacity=".36" />
                <stop offset="1" stopColor="currentColor" stopOpacity=".025" />
              </linearGradient>
            </defs>
            <path
              d="M0 4H300M0 44H300M0 84H300M75 4V84M150 4V84M225 4V84"
              fill="none"
              stroke="currentColor"
              opacity=".22"
              strokeDasharray="3 4"
            />
            {series(samples, start, max).map((points) => {
              const first = points[0]
              if (!first) return null
              const line = `M${points.map((p) => `${p.x} ${p.y}`).join('L')}`
              return (
                <g key={first.x}>
                  <path d={`${line} V84 H${first.x} Z`} fill={`url(#${id})`} />
                  <path
                    d={line}
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2.25"
                    strokeLinejoin="round"
                    vectorEffect="non-scaling-stroke"
                  />
                  {points.length === 1 && (
                    <circle
                      cx={first.x}
                      cy={first.y}
                      r={2.5}
                      fill="currentColor"
                    />
                  )}
                </g>
              )
            })}
            {selected !== undefined && (
              <path
                d={`M${5 * index} 0V88`}
                stroke="currentColor"
                opacity=".65"
              />
            )}
            {sample && (
              <circle
                cx={5 * index}
                cy={84 - (80 * sample.rate) / max}
                r="3.5"
                fill="currentColor"
              />
            )}
          </svg>
          <input
            type="range"
            aria-label="Inspect search speed by minute"
            aria-valuetext={description}
            min={0}
            max={60}
            value={index}
            className="absolute inset-0 h-full w-full cursor-crosshair opacity-0"
            onPointerMove={(event) => {
              if (event.pointerType !== 'mouse') return
              const bounds = event.currentTarget.getBoundingClientRect()
              setSelected(
                Math.max(
                  0,
                  Math.min(
                    60,
                    Math.round(
                      (60 * (event.clientX - bounds.left)) / bounds.width
                    )
                  )
                )
              )
            }}
            onPointerLeave={(event) => {
              if (event.pointerType === 'mouse') setSelected(undefined)
            }}
            onFocus={() => setSelected(index)}
            onBlur={() => setSelected(undefined)}
            onChange={(event) => setSelected(Number(event.target.value))}
          />
        </div>
      </div>
      <figcaption className="ml-7 flex justify-between text-xs text-muted-foreground">
        <span>1h ago</span>
        <span>30m</span>
        <span>Now</span>
      </figcaption>
    </figure>
  )
}
