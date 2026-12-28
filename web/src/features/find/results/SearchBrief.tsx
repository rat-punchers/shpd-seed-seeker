import { CaretDownIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import { memo, useMemo } from 'react'
import { $userPresets } from '../../../app/store/presets'
import type { QueryState } from '../../../engine/types'
import { RemainingBadges } from '../../advanced/board/ChipBadges'
import { ItemFace, ResinChipBody } from '../../advanced/board/ChipFace'
import { selectedPreset } from '../../advanced/presets'
import { humanize } from '../../analyze/report/report-text'
import { requirementBoardOf } from '../../query/requirements/board'

/** Reuse Find's read-only item faces so upgrades, groups and counts agree
 * with the form, even if a different search is being edited. */
export const SearchBrief = memo(function SearchBrief({
  query,
  expanded,
}: {
  query: QueryState
  expanded: boolean
}) {
  const presets = useStore($userPresets)
  const name = selectedPreset(query, presets)?.name ?? 'Search criteria'
  const answer = useMemo(() => requirementBoardOf(query), [query])
  if (!answer.ok) return null
  const { items, resin } = answer.value
  return (
    <details className="group/brief search-brief" open={expanded}>
      <summary className="flex min-h-11 items-center gap-2 text-sm font-semibold">
        <span className="min-w-0 flex-1 truncate">{name}</span>
        <span className="font-normal text-muted-foreground">
          By floor {query.maxDepth}
        </span>
        <CaretDownIcon className="size-4 group-open/brief:rotate-180" />
      </summary>
      <div className="flex flex-wrap gap-1.5 pb-3">
        {items.map((item) => (
          <div
            key={item.id}
            className="flex max-w-full flex-wrap items-center gap-1.5"
          >
            {item.blanket ? <span>Apply to all</span> : null}
            {item.chips.map((chip, index) => (
              <div key={chip.key} className="flex min-w-0 items-center gap-1.5">
                {index ? <span>or</span> : null}
                <span
                  className="requirement-chip dark bg-card text-foreground inline-flex min-w-0 flex-wrap items-center gap-1.5 py-1 pl-1 pr-3"
                  title={chip.description}
                >
                  <ItemFace face={chip} />
                  <RemainingBadges {...chip.badges} />
                </span>
              </div>
            ))}
          </div>
        ))}
        {resin ? (
          <span className="requirement-chip dark bg-card inline-flex items-center gap-1.5 px-2 py-1">
            <ResinChipBody chip={resin} />
          </span>
        ) : null}
        {query.floorRequirements?.map((floor) => (
          <p key={floor.depth} className="basis-full text-sm">
            Floor {floor.depth} ·{' '}
            {[
              floor.feeling &&
                (floor.feeling === 'none' ? 'Normal' : humanize(floor.feeling)),
              floor.rooms?.map(humanize).join(', '),
              floor.any_rooms?.map(humanize).join(' or '),
            ]
              .filter(Boolean)
              .join(' · ')}
          </p>
        ))}
        {query.wandmakerQuest ? (
          <p className="basis-full text-sm">
            Old Wandmaker · {humanize(query.wandmakerQuest)}
          </p>
        ) : null}
        {query.requireBlacksmith ? (
          <p className="basis-full text-sm">Troll Blacksmith required</p>
        ) : null}
        {query.excludeBlacksmithRewards ? (
          <p className="basis-full text-sm">Excludes blacksmith rewards</p>
        ) : null}
        {query.challenges.length ? (
          <p className="basis-full text-sm">
            {query.challenges.map(humanize).join(' · ')}
          </p>
        ) : null}
      </div>
    </details>
  )
})
