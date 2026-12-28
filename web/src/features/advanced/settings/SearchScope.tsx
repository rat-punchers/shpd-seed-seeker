import { ChartBarIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Slider } from '@seed-seeker/design/ui/slider'
import { useStore } from '@tanstack/react-store'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { $query } from '../../../app/store/query'
import { beginFloorDrag, endFloorDrag } from '../../find/query-history'
import { FLOOR_LIMIT_OPTIONS, nearestOptionIndex } from '../../query/query'
import { hasRequirements } from '../../query/validation'
import { patchQuery } from './edit'
import { FloorComparison, RegionLimits } from './FloorOdds'
import { HelpNote, SettingSwitch } from './parts'

export function FloorLimit() {
  useEffect(() => endFloorDrag, [])
  const hasQuery = useStore($query, hasRequirements)
  const [compare, setCompare] = useState(false)
  const section = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    // Resetting the search should not reopen a comparison over the next preset.
    if (!hasQuery) setCompare(false)
    else if (compare) section.current?.scrollIntoView?.({ block: 'nearest' })
  }, [hasQuery, compare])
  const maxDepth = useStore($query, (query) => query.maxDepth)
  const requiredDepth = useStore($query, (query) =>
    Math.max(0, ...(query.floorRequirements ?? []).map(({ depth }) => depth))
  )
  const setDepth = (depth: number | undefined) => {
    if (depth !== undefined && depth !== maxDepth)
      patchQuery({ maxDepth: depth })
  }

  return (
    <div ref={section} className="floor-limit">
      <div className="flex items-center justify-between gap-2 text-sm">
        <div className="flex items-center">
          <span className="font-pixel text-px-1">Floor limit</span>
          <HelpNote label="About the floor limit">
            Drag to a floor or tap a region to search through its last loot
            floor. Floors 5, 10 and 15 have no items. Floor 20 has the Imp’s
            shop.
          </HelpNote>
          {hasQuery ? (
            <Button
              type="button"
              size="sm"
              variant="ghost"
              className="h-10 gap-1.5 px-2 text-muted-foreground aria-expanded:bg-accent aria-expanded:text-accent-foreground sm:ml-2"
              aria-label="Compare floor limits"
              title="Compare floor limits"
              aria-expanded={compare}
              onClick={() => setCompare(!compare)}
            >
              <ChartBarIcon aria-hidden />
              <span className="max-[355px]:sr-only">
                Compare<span className="max-[420px]:hidden"> odds</span>
              </span>
            </Button>
          ) : null}
        </div>
        <span className="text-primary font-pixel text-px-1 whitespace-nowrap">
          {maxDepth === 1 ? 'Floor 1' : `Floors 1–${maxDepth}`}
        </span>
      </div>
      <Slider
        className="mb-1 h-10 cursor-pointer pointer-coarse:h-11"
        min={0}
        max={FLOOR_LIMIT_OPTIONS.length - 1}
        value={[nearestOptionIndex(FLOOR_LIMIT_OPTIONS, maxDepth)]}
        thumbProps={{
          'aria-label': 'Floor limit',
          'aria-valuetext': String(maxDepth),
        }}
        onPointerDownCapture={beginFloorDrag}
        onLostPointerCapture={endFloorDrag}
        onPointerCancel={endFloorDrag}
        onValueCommit={endFloorDrag}
        onValueChange={([index]) => {
          if (index !== undefined) setDepth(FLOOR_LIMIT_OPTIONS[index])
        }}
      />
      {compare && hasQuery ? <FloorComparison /> : <RegionLimits />}
      {requiredDepth > maxDepth ? (
        <Button
          type="button"
          className="mt-2 w-full"
          variant="outline"
          size="sm"
          onClick={() => setDepth(requiredDepth)}
        >
          Raise limit to required floor {requiredDepth}
        </Button>
      ) : null}
    </div>
  )
}

export function TrinketSetting() {
  const autoApply = useStore($query, (query) => query.autoApplyTrinket)
  const explicit = useStore($query, (query) =>
    query.requirements.some((requirement) => requirement.selectTrinket)
  )
  return (
    <div className="py-2.5">
      <SettingSwitch
        label="AutoTrinket"
        checked={autoApply}
        disabled={explicit}
        description={
          explicit
            ? 'Uses your explicit trinket selection instead.'
            : 'Use a +3 trinket at first brew if needed.'
        }
        onChange={(value) => patchQuery({ autoApplyTrinket: value })}
      />
    </div>
  )
}
