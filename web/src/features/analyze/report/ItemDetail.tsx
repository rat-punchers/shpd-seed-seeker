import { XIcon } from '@phosphor-icons/react'
import { Badge } from '@seed-seeker/design/ui/badge'
import { Button } from '@seed-seeker/design/ui/button'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createPortal } from 'react-dom'
import type { ReportIdentity, ReportItem } from '../../../engine/types/report'
import { type ItemArt, itemArt } from '../../../shared/sprites/sprites'
import { CurseBadge } from '../../../shared/ui/CurseBadge'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { isQueryMatch } from './floor-items'
import { ItemName } from './ItemName'
import { ItemRangeDetails } from './ItemRangeDetails'
import {
  cancelHideItemDetail,
  type DetailSubject,
  getItemDetail,
  hideItemDetail,
  scheduleHideItemDetail,
  subscribeItemDetail,
} from './item-detail-store'
import { itemGlow } from './item-glow'
import { itemLocation, itemTitle } from './report-text'
import { TrinketDetail } from './TrinketDetail'

const PANEL_WIDTH = 320
const PANEL_GAP = 6
const PANEL_MAX_HEIGHT = 320

function accessText(item: ReportItem): string | null {
  return item.accessibility.type === 'scenarios'
    ? 'Reachable only in some of the run’s choice scenarios.'
    : null
}

/** Everything the report says about one item, laid out like the map's tooltip. */
export function ItemDetail({ item, art }: { item: ReportItem; art?: ItemArt }) {
  const access = accessText(item)
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-start gap-3">
        <div
          className="grid size-10 shrink-0 place-items-center"
          data-cursed={item.cursed || undefined}
        >
          <ItemSprite
            art={art ?? itemArt(item.spriteIndex, undefined, item.icon)}
            glow={itemGlow(item.effect)}
            size={32}
          />
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <p className="text-popover-foreground font-pixel text-px-1">
              <ItemName item={item} />
            </p>
            {item.cursed ? <CurseBadge /> : null}
            {item.prediction === 'variable' ? (
              <Badge variant="warning">Varies with play</Badge>
            ) : null}
            {isQueryMatch(item) ? <Badge>Matches the query</Badge> : null}
            {item.resinDonor ? (
              <Badge variant="secondary">Resin donor</Badge>
            ) : null}
            {item.excluded ? <Badge variant="outline">Excluded</Badge> : null}
          </div>
        </div>
      </div>
      <div className="flex flex-col gap-1">
        <p className="text-muted-foreground text-sm">
          <span className="mr-2 text-popover-foreground font-medium">
            Where to find
          </span>
          Floor {item.depth}, {itemLocation(item)}
        </p>
        {access ? (
          <p className="text-muted-foreground text-sm">{access}</p>
        ) : null}
      </div>
      <ItemRangeDetails item={item} />
      {item.description ? (
        <p className="text-muted-foreground border-t pt-2 text-sm whitespace-pre-wrap">
          {item.description}
        </p>
      ) : null}
    </div>
  )
}

function IdentityDetail({
  identity,
  art,
}: {
  identity: ReportIdentity
  art: ItemArt
}) {
  return (
    <div className="flex gap-3">
      <div className="shrink-0">
        <ItemSprite art={art} size={32} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <p className="text-popover-foreground font-pixel text-px-1">
          {identity.name}
        </p>
        <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span className="font-medium">Unidentified appearance:</span>{' '}
          <Badge variant="secondary" className="font-mono text-sm">
            {identity.appearance}
          </Badge>
        </p>
        {identity.description ? (
          <p className="text-muted-foreground whitespace-pre-wrap">
            {identity.description}
          </p>
        ) : null}
      </div>
    </div>
  )
}

function describe(subject: DetailSubject) {
  switch (subject.kind) {
    case 'item':
      return {
        title: itemTitle(subject.item),
        content: <ItemDetail item={subject.item} art={subject.art} />,
      }
    case 'identity':
      return {
        title: subject.identity.name,
        content: (
          <IdentityDetail identity={subject.identity} art={subject.art} />
        ),
      }
    case 'trinket':
      return {
        title: subject.trinket.name,
        content: (
          <TrinketDetail trinket={subject.trinket} note={subject.note} />
        ),
      }
  }
}

function panelPosition(anchor: DOMRect) {
  const margin = 8
  const left = Math.min(
    Math.max(margin, anchor.left),
    Math.max(margin, window.innerWidth - PANEL_WIDTH - margin)
  )
  const below = anchor.bottom + PANEL_GAP
  const roomBelow = window.innerHeight - margin - below
  const roomAbove = anchor.top - PANEL_GAP - margin
  const above = roomBelow < PANEL_MAX_HEIGHT && roomAbove > roomBelow
  return {
    left,
    width: Math.min(PANEL_WIDTH, window.innerWidth - margin * 2),
    maxHeight: Math.min(PANEL_MAX_HEIGHT, above ? roomAbove : roomBelow),
    top: above ? undefined : below,
    bottom: above ? window.innerHeight - anchor.top + PANEL_GAP : undefined,
  }
}

/** The floating description panel every item slot shares. */
export function ItemDetailLayer() {
  const current = useSyncExternalStore(
    subscribeItemDetail,
    getItemDetail,
    () => null
  )
  const layerRef = useRef<HTMLDivElement>(null)
  // Bumped on scroll and resize so the panel follows its slot.
  const [, setFrame] = useState(0)

  useEffect(() => {
    if (!current) return
    const follow = () => {
      const bounds = current.anchor.getBoundingClientRect()
      if (
        !current.anchor.isConnected ||
        bounds.top > window.innerHeight ||
        bounds.bottom < 0
      )
        hideItemDetail()
      else setFrame((frame) => frame + 1)
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      if (layerRef.current?.contains(document.activeElement))
        current.anchor.focus({ preventScroll: true })
      hideItemDetail()
    }
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target
      if (!(target instanceof Element)) return
      if (current.anchor.contains(target)) return
      if (layerRef.current?.contains(target)) return
      if (
        target.closest(
          '[data-slot="item-box"], [data-slot="trinket-box"], [data-slot="identity-box"]'
        )
      )
        return
      hideItemDetail()
    }
    window.addEventListener('scroll', follow, true)
    window.addEventListener('resize', follow)
    document.addEventListener('keydown', onKey)
    document.addEventListener('pointerdown', onPointerDown)
    return () => {
      window.removeEventListener('scroll', follow, true)
      window.removeEventListener('resize', follow)
      document.removeEventListener('keydown', onKey)
      document.removeEventListener('pointerdown', onPointerDown)
    }
  }, [current])

  if (!current) return null
  const place = panelPosition(current.anchor.getBoundingClientRect())
  const { title, content } = describe(current.subject)
  // Portaled: inside the report it would add a spaced child to the page and
  // shift the scroll position the moment it opens.
  return createPortal(
    <div
      ref={layerRef}
      data-slot="item-detail"
      role="dialog"
      aria-label={title}
      className="bg-popover text-popover-foreground shadow-window inset-shadow-raised fixed z-50 overflow-y-auto overscroll-contain rounded-lg border p-3.5 text-sm"
      style={place}
      onPointerEnter={cancelHideItemDetail}
      onPointerLeave={() => scheduleHideItemDetail(current.anchor)}
    >
      {current.pinned ? (
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Close details"
          className="absolute top-1 right-1"
          onClick={() => {
            current.anchor.focus({ preventScroll: true })
            hideItemDetail()
          }}
        >
          <XIcon />
        </Button>
      ) : null}
      <div className={current.pinned ? 'pr-5' : undefined}>{content}</div>
    </div>,
    document.body
  )
}
