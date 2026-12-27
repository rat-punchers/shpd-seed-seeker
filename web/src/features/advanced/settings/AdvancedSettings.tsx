import { CaretDownIcon, SlidersHorizontalIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import type { ReactNode } from 'react'
import { $query } from '../../../app/store/query'
import { Challenges } from './Challenges'
import { FarmingFloors } from './FarmingFloors'
import { Performance } from './Performance'
import { BlacksmithSettings, WandmakerSettings } from './QuestSettings'
import { FloorLimit, TrinketSetting } from './SearchScope'

/** Keep the active non-default rules legible when the panel is closed. */
export function AdvancedSettings({
  blankets = 0,
  children,
}: {
  blankets?: number
  children?: ReactNode
}) {
  const query = useStore($query)
  const active = [
    blankets && 'Blankets',
    !query.autoApplyTrinket && 'AutoTrinket off',
    query.wandmakerQuest && 'Wandmaker',
    (query.requireBlacksmith || query.excludeBlacksmithRewards) && 'Blacksmith',
    query.floorRequirements?.length && 'Rooms and feelings',
    query.challenges.length && 'Challenges',
  ].filter(Boolean)

  return (
    <section
      aria-labelledby="search-scope-heading"
      className="groove flex min-w-0 flex-col gap-3 border-t pt-4 short-phone:pt-2 laptop:pt-3"
      data-testid="advanced-settings"
    >
      <h3 className="sr-only" id="search-scope-heading">
        Search scope
      </h3>
      <FloorLimit />
      <details
        className="group/options"
        onToggle={({ currentTarget }) => {
          if (currentTarget.open)
            currentTarget.scrollIntoView?.({ block: 'nearest' })
        }}
      >
        <summary className="text-muted-foreground hover:text-foreground group-open/options:text-primary flex min-h-11 list-none items-center gap-2 rounded-md text-sm font-medium">
          <SlidersHorizontalIcon aria-hidden className="size-5 shrink-0" />
          <span className="shrink-0">More options</span>
          {active.length ? (
            <span className="text-primary ml-auto text-right text-xs">
              {active.join(' · ')}
            </span>
          ) : null}
          <CaretDownIcon
            aria-hidden
            className="size-3.5 shrink-0 transition-transform group-open/options:rotate-180"
          />
        </summary>
        <div className="flex min-w-0 flex-col divide-y">
          {children}
          <TrinketSetting />
          <WandmakerSettings />
          <BlacksmithSettings />
          <FarmingFloors />
          <Performance />
          <Challenges />
        </div>
      </details>
    </section>
  )
}
