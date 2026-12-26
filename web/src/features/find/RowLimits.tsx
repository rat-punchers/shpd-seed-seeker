import { REGIONS } from '@seed-seeker/design/lib/regions'
import { tierClass } from '@seed-seeker/design/spd/item-slot'
import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import { Fragment, type KeyboardEvent } from 'react'
import { FLOOR_LIMIT_OPTIONS } from '../query/query'

const LIMIT_ITEM =
  'h-9 min-w-0 px-0 tabular-nums pointer-coarse:h-11 data-[state=on]:bg-primary data-[state=on]:text-primary-foreground'

const regions = REGIONS.map((region) => ({
  ...region,
  choices: FLOOR_LIMIT_OPTIONS.filter(
    (floor) => floor >= region.floors[0] && floor <= region.floors[1]
  ),
}))

/** Radix handles left/right within the group. Up/down move a region at a time. */
function moveRegion(event: KeyboardEvent<HTMLDivElement>) {
  if (!(event.target instanceof HTMLButtonElement)) return
  const delta = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
  if (!delta) return
  const floor = Number(event.target.dataset.floor)
  const index = regions.findIndex(({ choices }) => choices.includes(floor))
  const current = regions[index]
  const next = regions[index + delta]
  if (!current || !next) return
  event.preventDefault()
  const target =
    next.choices[current.choices.indexOf(floor)] ?? next.choices.at(-1)
  event.currentTarget
    .querySelector<HTMLButtonElement>(`[data-floor="${target}"]`)
    ?.focus()
}

/** The minimum upgrade, when available, and the last floor to search. */
export function RowLimits({
  number,
  levels,
  minUpgrade,
  depth,
  onUpgrade,
  onDepth,
}: {
  number: number
  levels: number[]
  minUpgrade: number | undefined
  depth: number
  onUpgrade: (minUpgrade: number | undefined) => void
  onDepth: (depth: number) => void
}) {
  return (
    <div className="flex flex-col gap-5">
      {levels.length > 0 ? (
        <div className="flex flex-col gap-2">
          <span className="text-sm font-semibold">Minimum upgrade</span>
          <ToggleGroup
            type="single"
            spacing={1}
            value={minUpgrade === undefined ? 'any' : String(minUpgrade)}
            onValueChange={(value) => {
              if (value) onUpgrade(value === 'any' ? undefined : Number(value))
            }}
            aria-label={`Item ${number} upgrade level`}
            className="segmented w-full *:flex-1"
          >
            <ToggleGroupItem value="any" className={LIMIT_ITEM}>
              Any
            </ToggleGroupItem>
            {levels.map((level) => (
              <ToggleGroupItem
                key={level}
                value={String(level)}
                aria-label={`At least +${level}`}
                className={LIMIT_ITEM}
              >
                <span className={level === minUpgrade ? '' : tierClass(level)}>
                  +{level}
                </span>
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        </div>
      ) : null}
      <div className="flex flex-col gap-2">
        <span className="text-sm font-semibold">Found by floor</span>
        <ToggleGroup
          type="single"
          spacing={1}
          value={String(depth)}
          onValueChange={(value) => {
            if (value) onDepth(Number(value))
          }}
          onKeyDownCapture={moveRegion}
          aria-label={`Item ${number} floor`}
          className="grid w-full grid-cols-[auto_repeat(5,minmax(0,1fr))] rounded-lg bg-muted/60 p-1"
        >
          {regions.map((region) => (
            <Fragment key={region.id}>
              <span className="text-muted-foreground col-start-1 flex items-center gap-1.5 pr-1 text-xs sm:pr-3 sm:text-sm">
                <span className={`h-5 w-1 ${region.fill}`} />
                {region.name}
              </span>
              {region.choices.map((floor) => (
                <ToggleGroupItem
                  key={floor}
                  value={String(floor)}
                  data-floor={floor}
                  aria-label={`By floor ${floor}`}
                  className={LIMIT_ITEM}
                >
                  {floor}
                </ToggleGroupItem>
              ))}
            </Fragment>
          ))}
        </ToggleGroup>
        <p className="text-muted-foreground text-xs">
          Floors 5, 10 and 15 have no searchable items.
        </p>
      </div>
    </div>
  )
}
