import { regionOf } from '@seed-seeker/design/lib/regions'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Badge } from '@seed-seeker/design/ui/badge'
import { cn } from '@seed-seeker/design/utils'
import type {
  ReportItem,
  ReportItemRef,
  SeedReport,
} from '../../../engine/types'
import { itemArt, type RingGems } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { QUEST_NPCS } from '../../analyze/report/art'
import {
  BranchMapButton,
  FloorMapButton,
} from '../../analyze/report/FloorMapButton'
import { ImpVaultLoot } from '../../analyze/report/ImpVaultLoot'
import { ItemName } from '../../analyze/report/ItemName'
import { ItemSlot } from '../../analyze/report/ItemSlot'
import {
  branchTitle,
  hasSection,
  humanize,
  itemLocation,
  itemName,
  questTitle,
} from '../../analyze/report/report-text'
import type { PreviewFloor, PreviewQuest } from './preview-floors'

/** A match's useful details stay readable without opening the item. */
function MatchLabel({
  item,
  quest,
  offers,
}: {
  item: ReportItem
  quest?: boolean
  offers?: ReportItemRef[]
}) {
  const detail = [
    quest ? null : itemLocation(item),
    item.resinDonor ? 'Resin donor' : null,
    item.prediction === 'variable' ? 'Varies with play' : null,
  ].filter(Boolean)
  return (
    <div className="min-w-0">
      <p className="match-title text-foreground font-pixel text-px-1 [overflow-wrap:anywhere]">
        <ItemName item={item} />
        {item.cursed ? (
          <span className="text-destructive ml-1 text-xs">Cursed</span>
        ) : null}
      </p>
      {detail.length > 0 ? (
        <p className="text-muted-foreground text-sm">{detail.join(' · ')}</p>
      ) : null}
      {/* The engine marks the Catalyst itself for any of its offers. */}
      {item.id === 'trinket_catalyst' && offers?.length ? (
        <ul
          aria-label="Catalyst offers"
          className="mt-2 grid grid-cols-2 gap-x-3 gap-y-1.5 text-xs"
        >
          {offers.map((offer) => (
            <li key={offer.id} className="flex items-center gap-1.5">
              <ItemSprite art={itemArt(offer.spriteIndex)} size={16} />
              {offer.name}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}

/** Preserve reward order. Name the options that match the search. */
function QuestRewards({
  entry,
  ringGems,
}: {
  entry: PreviewQuest
  ringGems?: RingGems
}) {
  const { quest, branch, rewards, vaultTreasure } = entry
  const { optionCount, selectedCount, favorRequirement } = quest.rewards
  const target = branch
    ? branchTitle(branch.kind)
    : quest.quest === 'wandmaker'
      ? itemName(quest.variant)
      : humanize(quest.variant)
  return (
    <section
      data-quest={quest.quest}
      aria-label={`${questTitle(quest.quest)} rewards`}
      className="flex flex-wrap items-center gap-x-5 gap-y-2"
    >
      <div className="flex min-w-0 basis-[22rem] items-center gap-2.5">
        <span className="grid w-10 shrink-0 place-items-center">
          <Sprite sprite={QUEST_NPCS[quest.quest]} />
        </span>
        <div className="min-w-0 flex-1">
          <h4 className="font-pixel text-px-1">
            {questTitle(quest.quest)}{' '}
            <span className="text-muted-foreground font-sans text-base font-normal">
              · {target}
            </span>
          </h4>
          <p className="text-muted-foreground text-sm">
            {quest.quest === 'imp' ? 'Final room · ' : null}
            Choose {selectedCount} of {optionCount} rewards
            {favorRequirement
              ? ` at ${favorRequirement.toLocaleString()} favor`
              : null}
          </p>
        </div>
        {branch ? (
          <BranchMapButton depth={quest.depth} branch={branch} />
        ) : null}
      </div>
      {rewards.length > 0 ? (
        <ul className="flex min-w-0 flex-wrap gap-2">
          {rewards.map((item, index) => (
            <li
              key={`${item.id}-${index}`}
              className="flex min-w-0 items-center gap-2.5"
            >
              <ItemSlot
                item={item}
                ringGems={ringGems}
                labeled={item.matched}
              />
              {item.matched ? <MatchLabel item={item} quest /> : null}
            </li>
          ))}
        </ul>
      ) : null}
      {quest.quest === 'imp' ? (
        <ImpVaultLoot treasure={vaultTreasure} ringGems={ringGems} />
      ) : null}
    </section>
  )
}

function FloorSection({
  floor,
  ringGems,
  offers,
}: {
  floor: PreviewFloor
  ringGems?: RingGems
  offers?: ReportItemRef[]
}) {
  const region = regionOf(floor.depth)
  return (
    <section
      data-floor-depth={floor.depth}
      aria-label={`Floor ${floor.depth}`}
      tabIndex={-1}
      className="group/floor outline-none"
    >
      <div className="bg-muted group-focus/floor:outline-ring sticky top-0 z-10 flex min-h-11 items-center gap-2.5 border-y pr-1 group-focus/floor:outline-2 group-focus/floor:-outline-offset-2">
        <span
          aria-hidden
          className={cn(
            'text-region-foreground inset-shadow-raised font-pixel text-px-1 grid w-11 shrink-0 place-items-center self-stretch',
            region.fill
          )}
        >
          {floor.depth}
        </span>
        <h3 className="min-w-0 flex-1 text-sm font-semibold">
          <span className="sr-only">Floor {floor.depth}, </span>
          {region.name}
        </h3>
        {floor.feeling ? (
          <Badge variant="outline" data-preview-feeling={floor.feeling}>
            {floor.feeling === 'none' ? 'Normal' : humanize(floor.feeling)}{' '}
            floor
          </Badge>
        ) : null}
        <FloorMapButton depth={floor.depth} />
      </div>
      {floor.rooms.length > 0 ||
      floor.items.length > 0 ||
      floor.quests.length > 0 ? (
        <div className="@container flex flex-col gap-3 px-4 py-3.5">
          {floor.rooms.length > 0 ? (
            <div className="flex flex-wrap gap-1.5">
              {floor.rooms.map((room) => (
                <Badge key={room} variant="secondary" data-preview-room={room}>
                  {humanize(room)}
                </Badge>
              ))}
            </div>
          ) : null}
          {floor.items.length > 0 ? (
            <ul
              aria-label="Matched items"
              className="grid gap-3 @lg:grid-cols-2"
            >
              {floor.items.map((item, index) => (
                <li
                  key={`${item.id}-${index}`}
                  className={cn(
                    'flex min-w-0 items-center gap-3',
                    item.id === 'trinket_catalyst' &&
                      'items-start @lg:col-span-2'
                  )}
                >
                  <ItemSlot item={item} ringGems={ringGems} labeled />
                  <MatchLabel item={item} offers={offers} />
                </li>
              ))}
            </ul>
          ) : null}
          {floor.quests.map((entry) => (
            <QuestRewards
              key={entry.quest.quest}
              entry={entry}
              ringGems={ringGems}
            />
          ))}
        </div>
      ) : null}
    </section>
  )
}

export function PreviewFloors({
  report,
  floors,
}: {
  report: SeedReport
  floors: PreviewFloor[]
}) {
  const ringGems = hasSection(report, 'ringGems') ? report.ringGems : undefined
  const offers = hasSection(report, 'trinketOffers')
    ? report.trinkets.offers
    : undefined
  return floors.map((floor) => (
    <FloorSection
      key={floor.depth}
      floor={floor}
      ringGems={ringGems}
      offers={offers}
    />
  ))
}
