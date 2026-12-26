import { Button } from '@seed-seeker/design/ui/button'
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import type { ReportBranch, ReportQuest } from '../../../engine/types/report'
import type { RingGems } from '../../../shared/sprites/sprites'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { BLACKSMITH_TARGETS, GHOST_TARGET_FILMS, QUEST_NPC_FILMS } from './art'
import { FilmSprite } from './FilmSprite'
import { ItemList } from './FloorItemSections'
import { BranchMapButton } from './FloorMapButton'
import type { QuestItemGroups } from './floor-items'
import { ImpRewardDistribution } from './ImpRewardDistribution'
import { ImpVaultLoot } from './ImpVaultLoot'
import { humanize, itemName, questTitle } from './report-text'
import { WandmakerRewardDistribution } from './WandmakerRewardDistribution'

/** `ItemSpriteSheet` cells of the Wandmaker's quest items. */
const WANDMAKER_ITEMS: Record<string, number> = {
  corpse_dust: 465,
  elemental_embers: 467,
  rotberry: 384,
}

/** ImpStatue in the game's item sheet and English examine text. */
function ImpStatue() {
  const name = 'Obsidian statuette'
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="icon" aria-label={name}>
          <ItemSprite art={itemArt(474)} />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-80 max-w-[calc(100vw-1rem)]">
        <PopoverHeader>
          <PopoverTitle>{name}</PopoverTitle>
          <PopoverDescription>
            A small jet-black statue carved out of obsidian. It resembles the
            Imp who sent you down here, it even has their glowing green eyes.
            There is an inscription on the base of the statue in a language
            you've never seen before.
          </PopoverDescription>
        </PopoverHeader>
      </PopoverContent>
    </Popover>
  )
}

/** The quest's target, beside its title. */
function QuestTarget({ quest }: { quest: ReportQuest }) {
  if (quest.quest === 'imp') return <ImpStatue />
  const miningTarget =
    quest.quest === 'blacksmith' ? BLACKSMITH_TARGETS[quest.variant] : undefined
  const label =
    quest.quest === 'wandmaker'
      ? itemName(quest.variant)
      : (miningTarget?.label ?? humanize(quest.variant))
  const mob =
    quest.quest === 'ghost'
      ? GHOST_TARGET_FILMS[quest.variant]
      : miningTarget?.film
  if (mob) {
    return (
      <span data-quest-target={quest.variant} title={label} className="flex">
        <FilmSprite film={mob} label={label} scale={miningTarget?.scale} />
      </span>
    )
  }
  const sprite =
    quest.quest === 'wandmaker' ? WANDMAKER_ITEMS[quest.variant] : undefined
  return (
    <span className="flex items-center gap-1.5 text-sm font-medium text-muted-foreground">
      {sprite === undefined ? null : (
        <ItemSprite art={itemArt(sprite)} size={32} />
      )}
      {label}
    </span>
  )
}

/**
 * One quest row with the giver, target, branch map and reward choices.
 */
export function QuestCard({
  quest,
  items,
  branch,
  ringGems,
}: {
  quest: ReportQuest
  items: QuestItemGroups
  branch?: ReportBranch
  ringGems?: RingGems
}) {
  const slots = quest.slots ?? []
  const { rewards, vaultTreasure } = items
  const imp = quest.quest === 'imp'
  const { optionCount, selectedCount, favorRequirement } = quest.rewards
  const favor = favorRequirement ? ` at ${favorRequirement} favor` : ''
  return (
    <section
      data-quest={quest.quest}
      tabIndex={-1}
      aria-label={`${questTitle(quest.quest)} quest`}
      className="focus-visible:outline-ring flex min-w-0 flex-wrap items-center gap-x-5 gap-y-2 border-b pb-3"
    >
      <div className="min-w-0 basis-[22rem]">
        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <FilmSprite film={QUEST_NPC_FILMS[quest.quest]} />
          <h4 className="font-pixel text-px-1">{questTitle(quest.quest)}</h4>
          <QuestTarget quest={quest} />
          {branch ? (
            <BranchMapButton depth={quest.depth} branch={branch} />
          ) : null}
        </div>
        <div className="flex items-center gap-1">
          <p className="text-sm font-semibold">
            {imp ? 'Final room rewards' : 'Rewards'}{' '}
            <span className="text-muted-foreground font-normal">
              {imp
                ? `${optionCount} options`
                : `choose ${selectedCount} of ${optionCount}`}
              {favor}
            </span>
          </p>
          {imp ? (
            <ImpRewardDistribution
              slots={slots}
              upgradesPinned={quest.upgradesPinned ?? true}
              totalUpgradeValue={quest.totalUpgradeValue}
            />
          ) : null}
          {quest.quest === 'wandmaker' ? (
            <WandmakerRewardDistribution slots={slots} />
          ) : null}
        </div>
      </div>
      {rewards.length > 0 ? (
        <ItemList items={rewards} ringGems={ringGems} />
      ) : null}
      {imp && vaultTreasure.length > 0 ? (
        <div className="w-full">
          <ImpVaultLoot treasure={vaultTreasure} ringGems={ringGems} />
        </div>
      ) : null}
    </section>
  )
}
