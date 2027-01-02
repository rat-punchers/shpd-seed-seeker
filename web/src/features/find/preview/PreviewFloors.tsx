import { regionOf } from '@seed-seeker/design/lib/regions'
import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Badge } from '@seed-seeker/design/ui/badge'
import type { ReactNode } from 'react'
import type {
  ReportItem,
  ReportItemRef,
  SeedReport,
} from '../../../engine/types'
import { itemArt, type RingGems } from '../../../shared/sprites/sprites'
import { CurseBadge } from '../../../shared/ui/CurseBadge'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { QUEST_NPCS } from '../../analyze/report/art'
import { QuestSprite } from '../../analyze/report/FilmSprite'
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
import { SourceIcon } from '../../analyze/report/SourceIcon'
import type { PreviewFloor, PreviewQuest } from './preview-floors'

/** The requested item always leads. Show where to get it directly below. */
function Match({
  item,
  ringGems,
  source,
  offers,
}: {
  item: ReportItem
  ringGems?: RingGems
  source?: ReactNode
  offers?: ReportItemRef[]
}) {
  const catalystOffers = item.category === 'trinket' ? offers : undefined
  return (
    <div className="preview-match">
      <ItemSlot item={item} ringGems={ringGems} previewMatch />
      <div className="min-w-0">
        <h4 className="match-title font-pixel text-px-1 [overflow-wrap:anywhere]">
          <ItemName item={item} />
        </h4>
        <div className="match-source">
          {source ?? (
            <>
              <SourceIcon source={item.source} />
              {itemLocation(item)}
            </>
          )}
          {catalystOffers && item.id !== 'trinket_catalyst'
            ? ' · Magical catalyst'
            : null}
          {item.cursed ? <CurseBadge compact /> : null}
          {item.resinDonor ? ' · Resin donor' : null}
          {item.prediction === 'variable' ? ' · Varies with play' : null}
        </div>
        {catalystOffers?.length ? (
          <ul
            aria-label="Catalyst offers"
            className="mt-2 grid grid-cols-2 gap-x-2 gap-y-0.5 text-xs"
          >
            {catalystOffers.map((offer) => (
              <li
                key={offer.id}
                data-matched={offer.matched || undefined}
                className="catalyst-offer"
              >
                <ItemSprite art={itemArt(offer.spriteIndex)} size={16} />
                {offer.name}
                {offer.matched ? (
                  <>
                    <PixelCheck className="size-3.5" />
                    <span className="sr-only">, matches the query</span>
                  </>
                ) : null}
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </div>
  )
}

/** Separate matching rewards from alternatives. Keep the choice rule with
 * the giver, including quests where none of the rewards is a match. */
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
  const npc = QUEST_NPCS[quest.quest]
  const name = questTitle(quest.quest)
  const matches = rewards.filter((item) => item.matched)
  const options = rewards.filter((item) => !item.matched)
  const alternatives = matches.length > 0 && options.length > 0
  const map = branch && <BranchMapButton depth={quest.depth} branch={branch} />
  const choice = `${quest.quest === 'imp' ? 'Final room · ' : ''}Choose ${selectedCount} of ${optionCount}${favorRequirement ? ` at ${favorRequirement.toLocaleString()} favor` : ''}`
  return (
    <section data-quest={quest.quest} aria-label={`${name} rewards`}>
      <div className="quest-options">
        {matches.length ? (
          <div className="grid min-w-0 flex-1 gap-2">
            {matches.map((item, index) => (
              <Match
                key={`${item.id}-${index}`}
                item={item}
                ringGems={ringGems}
                source={
                  <>
                    <QuestSprite quest={quest.quest} scale={1} />
                    {name} · {target}
                    {index === 0 ? map : null}
                  </>
                }
              />
            ))}
          </div>
        ) : (
          <div className="preview-match">
            <span className="quest-portrait grid size-12 shrink-0 place-items-center">
              <Sprite sprite={npc} />
            </span>
            <div>
              <h4 className="font-pixel text-px-1">{name}</h4>
              <div className="match-source">
                {target}
                {map}
              </div>
            </div>
          </div>
        )}
        <div className="reward-choices">
          <p>{alternatives ? 'Other rewards' : choice}</p>
          <ul aria-label={matches.length ? 'Other rewards' : 'Rewards'}>
            {options.map((item, index) => (
              <li key={`${item.id}-${index}`}>
                <ItemSlot item={item} ringGems={ringGems} />
              </li>
            ))}
          </ul>
          {alternatives ? <p className="text-xs">{choice}</p> : null}
        </div>
      </div>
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
      className="preview-floor"
    >
      <h3 className="region-scene" data-region={region.id}>
        <span className="font-pixel text-px-1 text-region-foreground">
          Floor {floor.depth}
        </span>
        <span className="text-sm font-medium text-[#d0d6d2]">
          {region.name}
        </span>
      </h3>
      <div className="floor-contents">
        {floor.feeling || floor.rooms.length > 0 ? (
          <div className="flex flex-wrap gap-1.5">
            {floor.feeling ? (
              <Badge variant="outline" data-preview-feeling={floor.feeling}>
                {floor.feeling === 'none' ? 'Normal' : humanize(floor.feeling)}{' '}
                floor
              </Badge>
            ) : null}
            {floor.rooms.map((room) => (
              <Badge key={room} variant="secondary" data-preview-room={room}>
                {humanize(room)}
              </Badge>
            ))}
          </div>
        ) : null}
        {floor.items.length > 0 ? (
          <ul aria-label="Matched items" className="grid gap-3">
            {floor.items.map((item, index) => (
              <li key={`${item.id}-${index}`}>
                <Match item={item} ringGems={ringGems} offers={offers} />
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
      <div className="floor-map">
        <FloorMapButton depth={floor.depth} />
      </div>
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
