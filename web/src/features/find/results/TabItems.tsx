import { Sprite } from '@seed-seeker/design/spd/sprite'
import type { QueryDocument } from '../../../engine/types'
import { getItem } from '../../../shared/game/catalog'
import { singleEffectGlow } from '../../../shared/sprites/glow'
import { requirementArt } from '../../../shared/sprites/requirement-art'
import { floorFeelingIcon, STAIRS_ICON } from '../../../shared/ui/game-icons'
import { ItemSprite } from '../../../shared/ui/ItemSprite'

/** Show alternatives and repeated copies, in the order they appear in Find. */
export function tabItems(query?: QueryDocument) {
  const items =
    query?.requirements.flatMap((entry) =>
      'any_of' in entry ? entry.any_of : [entry]
    ) ?? []
  if (query?.arcane_resin) items.push({ item: 'arcane_resin' })
  return items
}

export function itemDescription(query?: QueryDocument) {
  return tabItems(query)
    .map(({ item, kind }) =>
      item === 'arcane_resin'
        ? 'Arcane Resin'
        : (item && getItem(item)?.name) ||
          `Any ${kind?.replaceAll('_', ' ') ?? 'item'}`
    )
    .join(', ')
}

export function TabItems({ query }: { query?: QueryDocument }) {
  const items = tabItems(query)
  const floor = query?.floor_requirements?.[0]
  if (!items.length && !floor) return null
  return (
    <span aria-hidden className="tab-items preset-gear">
      {items.slice(0, 3).map((item, index) => (
        <span
          className="relative inline-flex"
          key={`${item.item ?? item.kind}-${index}`}
        >
          <ItemSprite
            art={requirementArt(item)}
            glow={singleEffectGlow(item.effect)}
          />
          {!item.item ? (
            <span className="item-amount absolute right-0 bottom-0 text-xs text-white">
              ?
            </span>
          ) : null}
        </span>
      ))}
      {!items.length ? (
        <Sprite sprite={floorFeelingIcon(floor?.feeling) ?? STAIRS_ICON} />
      ) : null}
      {items.length > 3 ? (
        <span className="text-xs font-bold">+{items.length - 3}</span>
      ) : null}
    </span>
  )
}
