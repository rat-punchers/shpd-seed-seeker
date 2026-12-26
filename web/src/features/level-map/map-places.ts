import { matchesSearch } from '../../shared/matches-search'
import {
  hasInspection,
  inspectCell,
  kindName,
  type MapInspection,
} from './item-inspection'
import type { LevelMapDocument, MapMobDetail, MapTooltipItem } from './types'

export interface MapPlace {
  value: string
  label: string
  note: string
  inspection: MapInspection
  item?: MapTooltipItem
  portrait?: MapMobDetail
}

export interface PlaceGroup {
  value: string
  items: MapPlace[]
}

export function itemTitle(item: MapTooltipItem): string {
  const upgrade = item.upgrade ? ` +${item.upgrade}` : ''
  const quantity = item.quantity > 1 ? ` ×${item.quantity}` : ''
  return `${item.name}${upgrade}${quantity}`
}

export function tileAddress(cell: number, columns: number) {
  const column = (cell % columns) + 1
  const row = Math.floor(cell / columns) + 1
  return { column, row, label: `Column ${column}, row ${row}` }
}

/** The locator and pointer inspection share the game's exact tile contents. */
export function mapPlaces(map: LevelMapDocument): PlaceGroup[] {
  const items: MapPlace[] = []
  const creatures: MapPlace[] = []
  const plants: MapPlace[] = []
  const traps: MapPlace[] = []
  const tips = new Map(map.itemTooltips?.map((tip) => [tip.cell, tip]))
  const cells = new Set([
    ...tips.keys(),
    ...(map.contents?.mobs ?? []).map(({ cell }) => cell),
    ...(map.contents?.plants ?? []).map(({ cell }) => cell),
    ...(map.contents?.traps ?? map.traps).map(({ cell }) => cell),
  ])

  for (const cell of cells) {
    const inspection = inspectCell(map, cell, tips.get(cell))
    if (!hasInspection(inspection)) continue
    const { tip, carrier, mobs } = inspection
    for (const item of tip?.items ?? []) {
      items.push({
        value: `item-${items.length}`,
        label: itemTitle(item),
        note: [
          tip?.label,
          tip?.hidden && 'Secret',
          item.cursed && 'Cursed',
          !item.deterministic && 'Varies with play',
        ]
          .filter(Boolean)
          .join(' · '),
        inspection,
        item,
      })
    }
    for (const mob of carrier ? [carrier, ...mobs] : mobs) {
      const portrait = map.mobDetails?.[mob.kind]
      creatures.push({
        value: `mob-${creatures.length}`,
        label: portrait?.name ?? kindName(mob.kind),
        note: [mob.stealthy && 'Hidden', mob.approximate && 'May differ']
          .filter(Boolean)
          .join(' · '),
        inspection,
        portrait,
      })
    }
    for (const plant of inspection.plants) {
      const portrait = map.plantDetails?.[plant.kind]
      plants.push({
        value: `plant-${plants.length}`,
        label: portrait?.name ?? kindName(plant.kind),
        note: '',
        inspection,
        portrait,
      })
    }
    for (const trap of inspection.traps) {
      traps.push({
        value: `trap-${traps.length}`,
        label: kindName(trap.kind),
        note: [trap.hidden && 'Hidden', !trap.active && 'Inactive']
          .filter(Boolean)
          .join(' · '),
        inspection,
      })
    }
  }

  const groups = [
    { value: 'Items', items },
    { value: 'Creatures', items: creatures },
    { value: 'Plants', items: plants },
    { value: 'Traps', items: traps },
  ]
  for (const { items } of groups) {
    items.sort(
      (a, b) =>
        a.label.localeCompare(b.label) || a.inspection.cell - b.inspection.cell
    )
  }
  return groups.filter(({ items }) => items.length)
}

/** Match words in any order, including the container, owner or visibility. */
export function matchesPlace(place: MapPlace, query: string) {
  return matchesSearch(`${place.label} ${place.note}`, query)
}
