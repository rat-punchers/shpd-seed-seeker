import { regionOf } from '@seed-seeker/design/lib/regions'
import type { FloorFeeling, QuestName } from '../../../engine/types'
import type {
  ReportItem,
  ReportQuest,
  SeedReport,
} from '../../../engine/types/report'
import { matchesSearch } from '../../../shared/matches-search'
import { BLACKSMITH_TARGETS } from './art'
import { bossOf } from './FloorBanner'
import { isListed, isQueryMatch, matchedOffers } from './floor-items'
import {
  branchTitle,
  hasSection,
  humanize,
  itemLocation,
  itemName,
  itemTitle,
  questTitle,
} from './report-text'

type Destination =
  | { kind: 'item'; item: ReportItem }
  | { kind: 'quest'; quest: QuestName }
  | { kind: 'pot' }
  | { kind: 'boss' }
  | { kind: 'floor'; feeling?: FloorFeeling }

export interface ReportHit {
  depth: number
  title: string
  detail: string
  destination: Destination
  terms: string
}

function targetLabel({ quest, variant }: ReportQuest) {
  if (quest === 'imp') return 'Obsidian statuette'
  if (quest === 'blacksmith') return BLACKSMITH_TARGETS[variant]?.label
  if (quest === 'wandmaker') return itemName(variant)
  return humanize(variant)
}

/** The names on the identity strips are the game's names for the items. */
function appearances(report: SeedReport) {
  const labels = new Map<string, string>()
  if (hasSection(report, 'identities')) {
    const { scrolls, potions, rings } = report.identities
    for (const entry of [...scrolls, ...potions, ...rings])
      labels.set(entry.name.toLowerCase(), entry.appearance)
  }
  return labels
}

/** One entry per visible slot or landmark, in floor order. */
export function reportIndex(report: SeedReport): ReportHit[] {
  const hits: ReportHit[] = []
  const labels = appearances(report)
  const quests = hasSection(report, 'quests') ? report.quests : []
  for (const floor of report.floors) {
    const { depth } = floor
    const feeling =
      hasSection(report, 'feelings') && floor.feeling !== 'none'
        ? floor.feeling
        : undefined
    const region = regionOf(depth).name
    function add(
      destination: Destination,
      title: string,
      detail: string,
      keywords = ''
    ) {
      const terms = `${title} ${detail} ${keywords} ${region}`
      hits.push({ depth, title, detail, destination, terms })
    }

    const boss = bossOf(depth)
    if (boss)
      add({ kind: 'boss' }, boss, `Boss · ${region}`, boss.replaceAll('-', ''))
    add(
      { kind: 'floor', feeling },
      feeling ? `${humanize(feeling)} floor` : `Floor ${depth}`,
      region
    )

    if (hasSection(report, 'alchemyPots')) {
      for (const pot of floor.appearances ?? []) {
        if (pot.kind !== 'alchemy_pot') continue
        const room = pot.room ? humanize(pot.room) : region
        const secret = pot.secret && !room.startsWith('Secret')
        add({ kind: 'pot' }, 'Alchemy pot', secret ? `${room} · Secret` : room)
      }
    }
    for (const quest of quests) {
      if (quest.depth !== depth) continue
      const branch = hasSection(report, 'branches')
        ? floor.branches.find((entry) => entry.access.quest === quest.quest)
        : undefined
      const detail = [targetLabel(quest), branch && branchTitle(branch.kind)]
        .filter(Boolean)
        .join(' · ')
      add(
        { kind: 'quest', quest: quest.quest },
        questTitle(quest.quest),
        detail,
        'quest'
      )
    }

    for (const item of floor.items) {
      if (!isListed(item)) continue
      const offers = matchedOffers(item, report).map(({ name }) => name)
      const detail = [
        labels.get(item.name.toLowerCase()),
        itemLocation(item),
        item.cursed && 'Cursed',
        isQueryMatch(item) && 'Query match',
        offers.length > 0 && `Offers ${offers.join(', ')}`,
        item.prediction === 'variable' && 'Varies with play',
      ]
        .filter(Boolean)
        .join(' · ')
      add({ kind: 'item', item }, itemTitle(item), detail, item.category)
    }
  }
  return hits
}

/** An empty search gives quick access to query matches and landmarks. */
export function reportHits(index: readonly ReportHit[], query: string) {
  const text = query.trim()
  const number = /^(?:floor\s*)?(\d+)$/i.exec(text)
  if (number)
    return index.filter(
      (hit) =>
        hit.destination.kind === 'floor' && hit.depth === Number(number[1])
    )
  if (!text) {
    const highlights = index.filter(({ destination }) =>
      destination.kind === 'item'
        ? destination.item.matched
        : destination.kind !== 'floor'
    )
    return highlights.length
      ? highlights
      : index.filter((hit) => hit.destination.kind === 'floor')
  }
  if (/^[+-]\d+$/.test(text))
    return index.filter(
      ({ destination }) =>
        destination.kind === 'item' && destination.item.upgrade === Number(text)
    )
  return index.filter((entry) => matchesSearch(entry.terms, text))
}
