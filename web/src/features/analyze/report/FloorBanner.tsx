import { isBossFloor, regionOf } from '@seed-seeker/design/lib/regions'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode } from 'react'
import type { FloorFeeling } from '../../../engine/types'
import { FloorStairs } from '../../../shared/ui/FloorStairs'
import { BOSS_FILMS, REGION_STRIPS } from './art'
import { FilmSprite } from './FilmSprite'

/** Bosses are fixed by depth in v4.0.4 (`Dungeon.bossLevel`). */
const BOSSES: Record<number, string> = {
  5: 'Goo',
  10: 'Tengu',
  15: 'DM-300',
  20: 'Dwarf King',
  25: 'Yog-Dzewa',
}

export function bossOf(depth: number): string | undefined {
  return isBossFloor(depth) ? BOSSES[depth] : undefined
}

export function FloorBossSprite({ depth }: { depth: number }) {
  const boss = bossOf(depth)
  const film = BOSS_FILMS[depth]
  return boss && film ? (
    <FilmSprite film={film} label={`Boss: ${boss}`} />
  ) : null
}

/**
 * Floor header: a region-colored depth block, then a strip of the region's
 * tiles, darkened so the outlined white title reads in either theme. Kept
 * under 64px tall so a sticky stack of banners stays compact.
 */
export function FloorBanner({
  depth,
  feeling,
  children,
  action,
}: {
  depth: number
  /** The floor feeling shown in the staircase sprite. */
  feeling?: FloorFeeling
  /** Marks after the title, such as the feeling or alchemy pots. */
  children?: ReactNode
  /** Trailing control. */
  action?: ReactNode
}) {
  const region = regionOf(depth)
  const boss = bossOf(depth)
  const bossFilm = boss ? BOSS_FILMS[depth] : undefined
  const bossLabel = boss ? `Boss: ${boss}` : undefined

  return (
    <div className="border-border @container/banner flex h-14 w-full items-stretch overflow-hidden border-y bg-black">
      <div
        aria-hidden={bossFilm || feeling ? undefined : true}
        title={bossLabel}
        data-boss={boss}
        className={cn(
          'text-region-foreground inset-shadow-raised relative grid w-14 shrink-0 place-items-center',
          region.fill
        )}
      >
        {bossFilm ? (
          <FloorBossSprite depth={depth} />
        ) : (
          <FloorStairs feeling={feeling} />
        )}
      </div>
      <div
        className="pixelated relative flex min-w-0 flex-1 items-center gap-1.5 px-2 @min-[22rem]/banner:gap-3 @min-[22rem]/banner:px-3"
        style={{
          backgroundImage: `url(${REGION_STRIPS[region.id]})`,
          backgroundSize: '256px 64px',
        }}
      >
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0 bg-linear-to-r from-black/75 via-black/50 to-black/30"
        />
        <div className="relative flex min-w-0 items-baseline gap-1.5 @min-[22rem]/banner:gap-2.5">
          <h3 className="ink-outline font-pixel text-px-1 whitespace-nowrap text-white">
            Floor {depth}
          </h3>
          <span className="truncate text-sm font-semibold text-white/85">
            {region.name}
          </span>
        </div>
        {children ? (
          <div className="relative flex shrink-0 items-center gap-1 @min-[22rem]/banner:gap-2">
            {children}
          </div>
        ) : null}
        {action ? <div className="relative ml-auto">{action}</div> : null}
      </div>
    </div>
  )
}
