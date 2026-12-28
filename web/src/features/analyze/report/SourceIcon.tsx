import { PixelAsterisk } from '@seed-seeker/design/spd/pixel-icons'
import type { ItemSource, QuestName } from '../../../engine/types'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { QuestSprite } from './FilmSprite'

/**
 * `items.png` cells (`ItemSpriteSheet`): what each source looks like in the
 * game, or what it holds where it has no item art of its own.
 */
const SOURCE_ART: Record<string, number | QuestName> = {
  heap: 0, // SOMETHING, the unknown heap
  skeleton: 32, // BONES
  tomb: 34,
  sacrificial_fire: 51, // TORCH
  chest: 36,
  locked_chest: 37,
  crystal_chest: 38,
  mimic: 36,
  golden_mimic: 37,
  crystal_mimic: 38,
  statue: 112, // the weapon an animated statue wields
  armored_statue: 180, // and the armor an armored one wears
  shop: 18, // GOLD
  vault_treasure: 56, // GOLDEN_KEY
  ghost_reward: 'ghost',
  wandmaker_reward: 'wandmaker',
  blacksmith_reward: 'blacksmith',
  imp_reward: 'imp',
} satisfies Record<ItemSource, number | QuestName>

/** A source's picture, in a 16px box. */
export function SourceIcon({ source }: { source: string | null }) {
  const art =
    source && Object.hasOwn(SOURCE_ART, source) ? SOURCE_ART[source] : undefined
  return (
    <span className="flex size-4 shrink-0 items-center justify-center">
      {typeof art === 'string' ? (
        <QuestSprite quest={art} scale={1} />
      ) : art !== undefined ? (
        <ItemSprite art={itemArt(art)} size={16} />
      ) : (
        <PixelAsterisk />
      )}
    </span>
  )
}
