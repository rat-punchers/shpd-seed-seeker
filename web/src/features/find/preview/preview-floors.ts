/**
 * What the Find preview shows of a seed: only the floors that hold
 * something the search asked about. A floor is kept for the items the query
 * matched, the rooms and feeling its floor requirements asked for, or a
 * quest giver within the floor limit, with the quest's rewards.
 */
import type {
  FloorFeeling,
  QueryDocument,
  ReportBranch,
  ReportItem,
  ReportQuest,
  SeedReport,
} from '../../../engine/types'
import {
  isListed,
  matchedOffers,
  type QuestItemGroups,
  questItemGroup,
  questItemGroups,
} from '../../analyze/report/floor-items'
import { hasSection } from '../../analyze/report/report-text'

export interface PreviewQuest extends QuestItemGroups {
  quest: ReportQuest
  branch?: ReportBranch
}

export interface PreviewFloor {
  depth: number
  /**
   * Matched items outside the quests listed on this floor. A matched
   * Catalyst offer stands in for the Catalyst.
   */
  items: ReportItem[]
  /** Asked-for rooms the floor has, in the order the query lists them. */
  rooms: string[]
  /** The asked-for feeling, when the floor has it. */
  feeling?: FloorFeeling
  quests: PreviewQuest[]
}

function wantedRooms(query: QueryDocument | undefined, depth: number) {
  const floor = query?.floor_requirements?.find(
    (entry) => entry.depth === depth
  )
  return {
    rooms: [...(floor?.rooms ?? []), ...(floor?.any_rooms ?? [])],
    feeling: floor?.feeling,
  }
}

/** The preview's floors, shallowest first; floors with nothing to show are left out. */
export function previewFloors(
  report: SeedReport,
  query: QueryDocument | undefined
): PreviewFloor[] {
  const limit = query?.max_depth ?? Number.POSITIVE_INFINITY
  const quests = hasSection(report, 'quests')
    ? report.quests.filter((quest) => quest.depth <= limit)
    : []
  const equipment =
    hasSection(report, 'equipment') || hasSection(report, 'allItems')
  const floors: PreviewFloor[] = []
  for (const floor of report.floors) {
    const branches = hasSection(report, 'branches') ? floor.branches : []
    const floorQuests = quests
      .filter((quest) => quest.depth === floor.depth)
      .map((quest) => ({
        quest,
        branch: branches.find((branch) => branch.access.quest === quest.quest),
        ...(equipment
          ? questItemGroups(floor, quest)
          : { rewards: [], vaultTreasure: [] }),
      }))
    const items = (equipment ? floor.items : [])
      .filter(
        (item) =>
          item.matched &&
          isListed(item) &&
          !floorQuests.some(({ quest }) => questItemGroup(item, quest))
      )
      .flatMap((item) => {
        const offers = matchedOffers(item, report)
        return offers.length ? offers : [item]
      })
    const wanted = wantedRooms(query, floor.depth)
    const rooms = hasSection(report, 'rooms')
      ? [...new Set(wanted.rooms)].filter((room) => floor.rooms.includes(room))
      : []
    const feeling =
      hasSection(report, 'feelings') && floor.feeling === wanted.feeling
        ? wanted.feeling
        : undefined
    if (
      items.length === 0 &&
      rooms.length === 0 &&
      !feeling &&
      !floorQuests.length
    )
      continue
    floors.push({
      depth: floor.depth,
      items,
      rooms,
      ...(feeling ? { feeling } : {}),
      quests: floorQuests,
    })
  }
  return floors
}
