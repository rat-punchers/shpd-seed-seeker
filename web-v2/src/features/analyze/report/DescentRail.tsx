import { SkullIcon } from '@phosphor-icons/react'
import { regionOf } from '@seed-seeker/design/lib/regions'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@seed-seeker/design/ui/tooltip'
import { cn } from '@seed-seeker/design/utils'
import { type KeyboardEvent, useEffect, useMemo, useRef } from 'react'
import type { SeedReport } from '../../../engine/types/report'
import { bossOf } from './FloorBanner'
import { floorItemGroups } from './floor-items'
import { hasSection, questTitle } from './report-text'

interface RailFloor {
  depth: number
  boss?: string
  quests: string[]
  notable: number
}

function railFloors(report: SeedReport): RailFloor[] {
  const quests = hasSection(report, 'quests') ? report.quests : []
  return report.floors.map((floor) => ({
    depth: floor.depth,
    boss: bossOf(floor.depth),
    quests: quests
      .filter((quest) => quest.depth === floor.depth)
      .map((quest) => questTitle(quest.quest)),
    notable: floorItemGroups(floor, report).notable.length,
  }))
}

function summary(floor: RailFloor): string {
  const parts = [`Floor ${floor.depth}, ${regionOf(floor.depth).name}`]
  if (floor.boss) parts.push(`boss: ${floor.boss}`)
  for (const quest of floor.quests) parts.push(`${quest} quest`)
  parts.push(
    floor.notable === 0
      ? 'no notable items'
      : `${floor.notable} notable ${floor.notable === 1 ? 'item' : 'items'}`
  )
  return parts.join(', ')
}

/**
 * Sticky strip of every floor, grouped by region. A skull marks a boss, a
 * dot a quest. Hover or focus for the number of notable items. The active
 * floor takes the color of its region.
 */
export function DescentRail({
  report,
  current,
  onSelect,
}: {
  report: SeedReport
  current: number | null
  onSelect: (depth: number) => void
}) {
  const scrollerRef = useRef<HTMLOListElement>(null)
  const rail = useMemo(() => railFloors(report), [report])

  function moveFocus(event: KeyboardEvent<HTMLButtonElement>) {
    const cells =
      scrollerRef.current?.querySelectorAll<HTMLButtonElement>(
        '[data-rail-depth]'
      )
    if (!cells || event.altKey || event.ctrlKey || event.metaKey) return
    const index = [...cells].indexOf(event.currentTarget)
    const directions: Record<string, number> = {
      ArrowLeft: index - 1,
      ArrowRight: index + 1,
      Home: 0,
      End: cells.length - 1,
    }
    const next = directions[event.key]
    if (next === undefined) return
    event.preventDefault()
    cells[next]?.focus()
  }

  // Keep the current floor in view when the strip scrolls sideways. Moves
  // the strip only: scrollIntoView would cancel a smooth page scroll.
  useEffect(() => {
    const scroller = scrollerRef.current
    if (!scroller) return
    if (current == null) {
      scroller.scrollLeft = 0
      return
    }
    const cell = scroller.querySelector<HTMLElement>(
      `[data-rail-depth="${current}"]`
    )
    if (!cell) return
    const reveal = () => {
      const box = scroller.getBoundingClientRect()
      const target = cell.getBoundingClientRect()
      if (target.left < box.left || target.right > box.right)
        scroller.scrollLeft +=
          target.left - box.left - (box.width - target.width) / 2
    }
    reveal()
    const observer = new ResizeObserver(reveal)
    observer.observe(scroller)
    return () => observer.disconnect()
  }, [current])

  return (
    <nav aria-label="Floors" className="min-w-0 flex-1">
      <span className="sr-only">
        Use left and right arrows to choose a floor, then Enter to jump to it.
      </span>
      <ol
        ref={scrollerRef}
        className="grid snap-x snap-mandatory grid-flow-col auto-cols-[20%] overflow-x-auto overscroll-x-contain min-[365px]:auto-cols-[calc(100%/6)] min-[430px]:auto-cols-[12.5%] min-[540px]:auto-cols-[10%] sm:auto-cols-[calc(100%/12)] md:auto-cols-fr"
      >
        {rail.map((floor) => {
          const region = regionOf(floor.depth)
          const label = summary(floor)
          return (
            <li
              key={floor.depth}
              className={cn(
                'min-w-0 snap-start px-px',
                floor.depth === region.floors[0] && 'border-l first:border-0'
              )}
            >
              <Tooltip>
                <TooltipTrigger asChild>
                  <button
                    type="button"
                    data-rail-depth={floor.depth}
                    aria-current={
                      floor.depth === current ? 'location' : undefined
                    }
                    aria-label={label}
                    tabIndex={
                      floor.depth === (current ?? rail[0]?.depth) ? 0 : -1
                    }
                    onKeyDown={moveFocus}
                    onClick={() => onSelect(floor.depth)}
                    className={cn(
                      'relative flex h-11 w-full items-center justify-center rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
                      floor.depth === current
                        ? [
                            region.fill,
                            'text-region-foreground hover:brightness-110',
                          ]
                        : 'text-muted-foreground hover:bg-muted hover:text-foreground'
                    )}
                  >
                    <span className="font-pixel text-px-1">{floor.depth}</span>
                    {floor.boss ? (
                      <SkullIcon
                        aria-hidden
                        weight="fill"
                        className="absolute bottom-0.5 size-2.5"
                      />
                    ) : floor.quests.length > 0 ? (
                      <span
                        aria-hidden
                        className="absolute bottom-1 size-1.5 rounded-full bg-current"
                      />
                    ) : null}
                  </button>
                </TooltipTrigger>
                <TooltipContent side="bottom">{label}</TooltipContent>
              </Tooltip>
            </li>
          )
        })}
      </ol>
    </nav>
  )
}
