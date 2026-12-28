import { regionOf } from '@seed-seeker/design/lib/regions'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import { cn } from '@seed-seeker/design/utils'
import { itemArt, type RingGems } from '../../../shared/sprites/sprites'
import { FloorStairs } from '../../../shared/ui/FloorStairs'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { alchemyPotSprite, BOSS_FILMS } from './art'
import { QuestSprite } from './FilmSprite'
import { ItemName } from './ItemName'
import { itemGlow } from './item-glow'
import type { ReportHit } from './report-search'

function ResultArt({ hit, gems }: { hit: ReportHit; gems?: RingGems }) {
  const { depth, destination } = hit
  switch (destination.kind) {
    case 'item': {
      const { spriteIndex, icon } = destination.item
      return (
        <ItemSprite
          art={itemArt(spriteIndex, gems, icon)}
          glow={itemGlow(destination.item.effect)}
        />
      )
    }
    case 'quest':
      return <QuestSprite quest={destination.quest} />
    case 'boss': {
      const frame = BOSS_FILMS[depth]?.frames[0]
      return frame ? (
        <Sprite sprite={frame} scale={frame.w > 20 ? 1 : 2} />
      ) : null
    }
    case 'pot':
      return <Sprite sprite={alchemyPotSprite(regionOf(depth).id)} />
    case 'floor':
      return <FloorStairs feeling={destination.feeling} />
  }
}

export function ReportSearchResult({
  hit,
  gems,
}: {
  hit: ReportHit
  gems?: RingGems
}) {
  const { destination, depth } = hit
  return (
    <>
      <span
        className={cn(
          'floor-stone text-region-foreground font-pixel text-px-1 grid size-8 shrink-0 place-items-center',
          regionOf(depth).fill
        )}
      >
        <span className="sr-only">Floor </span>
        {depth}
      </span>
      <span
        aria-hidden
        className="grid size-10 shrink-0 place-items-center"
        data-cursed={
          (destination.kind === 'item' && destination.item.cursed) || undefined
        }
      >
        <ResultArt hit={hit} gems={gems} />
      </span>
      <span className="min-w-0">
        <span className="block font-pixel text-px-1">
          {destination.kind === 'item' ? (
            <ItemName item={destination.item} />
          ) : (
            hit.title
          )}
        </span>
        <span className="text-muted-foreground block text-sm">
          {hit.detail}
        </span>
      </span>
    </>
  )
}
