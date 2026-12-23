import { ArrowLineUpIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { type RefObject, useContext, useRef } from 'react'
import type { SeedReport } from '../../../engine/types/report'
import { itemArt } from '../../../shared/sprites/sprites'
import { usePublishedHeight } from '../../../shared/ui/use-published-height'
import { DescentRail } from './DescentRail'
import { prefersReducedMotion, stuckBottom, useCurrentFloor } from './hooks'
import { ItemAnchors } from './ItemSlot'
import { hideItemDetail, togglePinItemDetail } from './item-detail-store'
import { ReportSearch } from './ReportSearch'
import type { ReportHit } from './report-search'
import { hasSection } from './report-text'

/** Floor tracking lives here so scrolling does not render every item again. */
export function ReportNavigator({
  report,
  container,
}: {
  report: SeedReport
  container: RefObject<HTMLDivElement | null>
}) {
  const strip = useRef<HTMLDivElement>(null)
  const anchors = useContext(ItemAnchors)
  const current = useCurrentFloor(container, strip)
  usePublishedHeight(strip, '--descent-rail-height', true)

  function floor(depth: number) {
    return container.current?.querySelector<HTMLElement>(
      `[data-floor-depth="${depth}"]`
    )
  }

  function scroll(target: HTMLElement | null | undefined, offset: number) {
    if (!target) return
    hideItemDetail()
    target.focus({ preventScroll: true })
    const top = window.scrollY + target.getBoundingClientRect().top - offset
    window.scrollTo({
      top,
      behavior: prefersReducedMotion() ? 'auto' : 'smooth',
    })
  }

  function goToFloor(depth: number) {
    scroll(floor(depth), stuckBottom(strip.current))
  }

  function jump({ destination, depth }: ReportHit) {
    const belowBanner = stuckBottom(strip.current) + 68
    if (destination.kind === 'item') {
      const { item } = destination
      const slot = anchors?.get(item)
      if (slot) {
        // Land on the exact slot before opening its pinned details.
        const offset = Math.max(belowBanner, window.innerHeight / 3)
        const section = floor(depth)
        const floorTop =
          (section?.getBoundingClientRect().top ?? 0) -
          stuckBottom(strip.current)
        const itemTop = slot.getBoundingClientRect().top - offset
        window.scrollTo({
          top: window.scrollY + Math.max(floorTop, itemTop),
          behavior: 'instant',
        })
        slot.focus({ preventScroll: true })
        const gems = hasSection(report, 'ringGems')
          ? report.ringGems
          : undefined
        togglePinItemDetail(slot, {
          kind: 'item',
          item,
          art: itemArt(item.spriteIndex, gems, item.icon),
        })
        return
      }
    }
    if (destination.kind === 'quest') {
      const quest = floor(depth)?.querySelector<HTMLElement>(
        `[data-quest="${destination.quest}"]`
      )
      if (quest) return scroll(quest, belowBanner)
    }
    goToFloor(depth)
  }

  function backToSeed() {
    const title =
      container.current?.querySelector<HTMLElement>('[data-seed-title]')
    const offset =
      stuckBottom(strip.current) - (strip.current?.offsetHeight ?? 0)
    scroll(title, offset + 28)
  }

  return (
    <div
      ref={strip}
      className="bg-background sticky z-15 -mx-4 flex items-center gap-2 border-t px-4 py-1.5 md:-mx-6 md:px-6"
      style={{ top: 'var(--seed-tabs-height, 3rem)' }}
    >
      <ReportSearch key={report.seed.code} report={report} onJump={jump} />
      <DescentRail report={report} current={current} onSelect={goToFloor} />
      <Button
        variant="ghost"
        size="icon-lg"
        title="Back to seed"
        aria-label="Back to seed"
        onClick={backToSeed}
      >
        <ArrowLineUpIcon className="size-5" />
      </Button>
    </div>
  )
}
