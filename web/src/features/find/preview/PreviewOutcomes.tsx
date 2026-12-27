import type { ReportItemRef, SeedReport } from '../../../engine/types'
import { itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { hasSection } from '../../analyze/report/report-text'

interface Outcome {
  item: ReportItemRef
  route: string
}

/** A transmutation can satisfy a query without the target ever lying on a floor. */
export function matchedOutcomes(report: SeedReport): Outcome[] {
  const outcomes: Outcome[] = []
  if (hasSection(report, 'trinketOffers')) {
    for (const [index, item] of report.trinkets.transmutationOrder.entries()) {
      if (item.matched)
        outcomes.push({ item, route: `Trinket transmutation ${index + 1}` })
    }
  }
  if (hasSection(report, 'artifactDecks')) {
    for (const deck of report.trinkets.artifactDecks) {
      // The starting deck repeats every marked target without its floor.
      if (deck.depth === 0) continue
      for (const [index, item] of deck.order.entries()) {
        if (item.matched)
          outcomes.push({
            item,
            route: `Artifact draw ${index + 1} after floor ${deck.depth}`,
          })
      }
    }
  }
  return outcomes
}

export function PreviewOutcomes({ outcomes }: { outcomes: Outcome[] }) {
  if (!outcomes.length) return null
  return (
    <ul aria-label="Matched transmutations" className="grid gap-3 px-4 py-3">
      {outcomes.map(({ item, route }) => (
        <li key={route} className="flex items-center gap-3">
          <span className="grid size-11 place-items-center">
            <ItemSprite art={itemArt(item.spriteIndex)} />
          </span>
          <div className="min-w-0">
            <p className="text-sm font-semibold">{item.name}</p>
            <p className="text-muted-foreground text-xs">{route}</p>
          </div>
        </li>
      ))}
    </ul>
  )
}
