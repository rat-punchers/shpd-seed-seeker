import { useId, useState } from 'react'
import { formatRate } from '../../shared/format'
import { HOUR, LOBBY_REFRESH_MS, type SpeedSample } from './community'
import { HISTORY_LIMIT, validTimestamp } from './community-snapshot'

const MINUTE = 60_000
const label = (value: number) => formatRate(value).replace('/s', '')

// Reports one lobby refresh apart belong to the same activity. The extra minute
// allows for a refresh that arrives late.
const MAX_REPORT_GAP = LOBBY_REFRESH_MS / MINUTE + 1

/** One line across the whole hour, resting at zero while nothing reports. */
function series(
  samples: SpeedSample[],
  start: number,
  max: number,
  active: boolean
) {
  const points: { x: number; y: number }[] = []
  const add = (minute: number, rate: number) =>
    points.push({ x: minute * 5, y: 84 - (80 * rate) / max })
  let previous: { minute: number; rate: number } | undefined
  for (const { at, rate } of samples) {
    const minute = (at - start) / MINUTE
    if (minute - (previous?.minute ?? 0) > MAX_REPORT_GAP) {
      add(previous ? previous.minute + 1 : 0, 0)
      add(minute - 1, 0)
    } else if (!previous && minute > 0) add(0, rate)
    add(minute, rate)
    previous = { minute, rate }
  }
  if (previous && previous.minute < 60) {
    if (active && 60 - previous.minute <= MAX_REPORT_GAP) add(60, previous.rate)
    else {
      add(previous.minute + 1, 0)
      add(60, 0)
    }
  }
  return points
}

export function SpeedGraph({
  history,
  now,
  active,
}: {
  history: SpeedSample[]
  now: number
  /** Whether a public search is running now. */
  active: boolean
}) {
  const id = useId()
  const [selected, setSelected] = useState<number>()
  const start = Math.floor(now / MINUTE) * MINUTE - HOUR
  const samples = history
    .slice(-HISTORY_LIMIT)
    .filter(
      (sample) =>
        validTimestamp(sample?.at) &&
        sample.at >= start &&
        sample.at <= now &&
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
  const line = `M${series(samples, start, max, active)
    .map((p) => `${p.x} ${p.y}`)
    .join('L')}`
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
            <path d={`${line}V84H0Z`} fill={`url(#${id})`} />
            <path
              d={line}
              fill="none"
              stroke="currentColor"
              strokeWidth="2.25"
              strokeLinejoin="round"
              vectorEffect="non-scaling-stroke"
            />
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
