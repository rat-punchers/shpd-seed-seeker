import { beforeAll, describe, expect, it } from 'bun:test'
import { level_map } from '../../../src/engine/pkg/seedfinder.js'
import { mapRequestJson } from '../../../src/features/level-map/client'
import { inspectionBounds } from '../../../src/features/level-map/item-inspection'
import {
  mapPlaces,
  matchesPlace,
  tileAddress,
} from '../../../src/features/level-map/map-places'
import {
  detailsPosition,
  layoutMapView,
  revealPoint,
} from '../../../src/features/level-map/map-view'
import type { LevelMapDocument } from '../../../src/features/level-map/types'
import { loadEngine } from '../../engine/engine'

beforeAll(loadEngine)

describe('map locator', () => {
  it('shares the sprite bounds and secret status of a generated item', () => {
    const level = JSON.parse(
      level_map(
        mapRequestJson({ seed: 'AAA-AAA-AAA', depth: 2, challenges: [] })
      )
    ) as LevelMapDocument
    const places = mapPlaces(level).flatMap(({ items }) => items)
    const key = places.find(
      (place) =>
        place.inspection.cell === 115 &&
        matchesPlace(place, 'key SECRET golden')
    )
    if (!key) throw new Error('missing golden key')
    expect(key.item?.name).toBe('Golden key')
    expect(key.inspection.tip?.hidden).toBe(true)
    expect(tileAddress(key.inspection.cell, level.width)).toEqual({
      column: 11,
      row: 4,
      label: 'Column 11, row 4',
    })
    const tile = level.scene.tileSize
    const [x, y, w, h] = inspectionBounds(key.inspection, level.width, tile)
    expect(x + w / 2).toBeGreaterThan(10 * tile)
    expect(y + h / 2).toBeLessThan(4 * tile)
    expect(new Set(places.map(({ value }) => value)).size).toBe(places.length)
    expect(places.some((place) => matchesPlace(place, 'nonexistent'))).toBe(
      false
    )
    expect(
      mapPlaces({
        ...level,
        itemTooltips: undefined,
        contents: undefined,
        traps: [],
      })
    ).toEqual([])
  })

  it('links a mimic to its loot and lists the creature only once', () => {
    const level = JSON.parse(
      level_map(
        mapRequestJson({
          seed: 'AAA-AAA-AAA',
          depth: 6,
          challenges: [],
          selectedTrinket: 'mimic_tooth',
        })
      )
    ) as LevelMapDocument
    const places = mapPlaces(level)
    const creatures = places.find(({ value }) => value === 'Creatures')
    const mimics = creatures?.items.filter(
      (place) => place.inspection.carrier?.kind === 'EbonyMimic'
    )
    if (!mimics?.length) throw new Error('missing ebony mimic')
    expect(new Set(mimics.map((place) => place.inspection.cell)).size).toBe(
      mimics.length
    )
    for (const { inspection } of mimics) {
      expect(inspection.mobs).toEqual([])
      expect(
        places
          .find(({ value }) => value === 'Items')
          ?.items.some(
            (place) =>
              place.inspection === inspection &&
              matchesPlace(place, 'ebony mimic')
          )
      ).toBe(true)
    }
  })

  it('keeps details inside the viewport and off the selected tile', () => {
    const content = { contentWidth: 752, contentHeight: 592 }
    for (const [width, height] of [
      [320, 560],
      [602, 215],
      [1280, 800],
    ] as const) {
      const fitted = layoutMapView({
        ...content,
        width,
        height,
        rasterScale: 1,
        previous: null,
      })
      for (const [x, y] of [
        [8, 8],
        [376, 296],
        [744, 584],
      ] as const) {
        const frame = revealPoint(fitted, { ...content, ...fitted }, x, y)
        const { view } = frame
        expect(view.zoom).toBeGreaterThanOrEqual(fitted.view.zoom)
        const tileX = view.x + x * view.zoom
        const tileY = view.y + y * view.zoom
        expect(tileX).toBeGreaterThan(0)
        expect(tileX).toBeLessThan(width)
        expect(tileY).toBeGreaterThan(0)
        expect(tileY).toBeLessThan(height)
        const panel = detailsPosition(frame, [x - 8, y - 8, 16, 16])
        const panelWidth =
          typeof panel.width === 'number' ? panel.width : width - 16
        const left = panel.left ?? width - (panel.right ?? 0) - panelWidth
        const top = panel.top ?? height - (panel.bottom ?? 0) - panel.maxHeight
        expect(left).toBeGreaterThanOrEqual(8)
        expect(top).toBeGreaterThanOrEqual(8)
        expect(left + panelWidth).toBeLessThanOrEqual(width - 8)
        expect(top + panel.maxHeight).toBeLessThanOrEqual(height - 8)
        expect(
          tileX < left ||
            tileX > left + panelWidth ||
            tileY < top ||
            tileY > top + panel.maxHeight
        ).toBe(true)
      }
    }
  })
})
