import { itemArt } from '../../shared/sprites/sprites'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import type { MapTooltipItem } from './types'

/** The floor's actual appearance and the type icon over unidentified items. */
export function MapItemPicture({ item }: { item: MapTooltipItem }) {
  const art = item.icon
    ? { cell: item.image, icon: item.icon }
    : itemArt(item.image)
  const glow = item.glow
    ? {
        color: `rgb(${item.glow.color.join(' ')})`,
        period: item.glow.periodMs / 1000,
      }
    : undefined
  return <ItemSprite art={art} size={32} glow={glow} />
}
