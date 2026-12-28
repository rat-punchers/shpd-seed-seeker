import { regionOf } from '@seed-seeker/design/lib/regions'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@seed-seeker/design/ui/tooltip'
import { cn } from '@seed-seeker/design/utils'
import { itemArt, type RingGems } from '../../../shared/sprites/sprites'
import { floorFeelingIcon, STAIRS_ICON } from '../../../shared/ui/game-icons'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { QUEST_NPCS } from '../../analyze/report/art'
import { itemGlow } from '../../analyze/report/item-glow'
import {
  humanize,
  itemTitle,
  questTitle,
} from '../../analyze/report/report-text'
import type { PreviewFloor } from './preview-floors'

/** A matched reward takes priority over the quest giver on a jump button. */
function FloorJump({
  floor,
  ringGems,
  onJump,
}: {
  floor: PreviewFloor
  ringGems?: RingGems
  onJump: (depth: number) => void
}) {
  const items = [
    ...floor.items,
    ...floor.quests.flatMap(({ rewards, vaultTreasure }) =>
      [...rewards, ...vaultTreasure].filter((item) => item.matched)
    ),
  ]
  const first = items[0]
  const npc = floor.quests[0]?.quest.quest
  const sprite = npc
    ? QUEST_NPCS[npc]
    : (floorFeelingIcon(floor.feeling) ?? STAIRS_ICON)
  const summary = [
    `Floor ${floor.depth}`,
    ...items.slice(0, 2).map(itemTitle),
    items.length > 2 && `${items.length - 2} more`,
    ...floor.quests.map(({ quest }) => questTitle(quest.quest)),
    floor.feeling === 'none'
      ? 'Normal floor'
      : floor.feeling && `${humanize(floor.feeling)} floor`,
    ...floor.rooms.slice(0, 2).map(humanize),
    floor.rooms.length > 2 && `${floor.rooms.length - 2} more`,
  ]
    .filter(Boolean)
    .join(', ')
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <button
          type="button"
          aria-label={`Jump to ${summary}`}
          className="floor-jump flex h-9 items-center gap-1.5 px-1.5 font-semibold pointer-coarse:h-10"
          onClick={() => onJump(floor.depth)}
        >
          <span
            className={cn(
              'floor-stone text-region-foreground grid size-6 place-items-center font-pixel text-px-1 font-normal',
              regionOf(floor.depth).fill
            )}
          >
            {floor.depth}
          </span>
          {first ? (
            <ItemSprite
              art={itemArt(first.spriteIndex, ringGems, first.icon)}
              glow={itemGlow(first.effect)}
              size={16}
            />
          ) : (
            <Sprite sprite={sprite} scale={1} />
          )}
        </button>
      </TooltipTrigger>
      <TooltipContent side="bottom">{summary}</TooltipContent>
    </Tooltip>
  )
}

/** A compact index of just this preview's floors. */
export function PreviewFloorNav({
  floors,
  ringGems,
  onJump,
}: {
  floors: PreviewFloor[]
  ringGems?: RingGems
  onJump: (depth: number) => void
}) {
  if (!floors.length) return null
  return (
    <nav
      aria-label="Preview floors"
      className="preview-jumps flex min-w-0 items-center gap-2"
    >
      <span className="font-semibold">Floors</span>
      <ol className="flex min-w-0 gap-1.5 overflow-x-auto p-1 [scrollbar-width:thin]">
        {floors.map((floor) => (
          <li key={floor.depth}>
            <FloorJump floor={floor} ringGems={ringGems} onJump={onJump} />
          </li>
        ))}
      </ol>
    </nav>
  )
}
