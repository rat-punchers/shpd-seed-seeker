import { CheckIcon, SkullIcon } from '@phosphor-icons/react'
import { formatLevel } from '@seed-seeker/design/spd/item-slot'
import { cn } from '@seed-seeker/design/utils'
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useRef,
} from 'react'
import type { ReportIdentity, ReportItem } from '../../../engine/types/report'
import {
  type ItemArt,
  itemArt,
  type RingGems,
} from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import {
  scheduleHideItemDetail,
  showItemDetail,
  togglePinItemDetail,
} from './item-detail-store'
import { itemGlow } from './item-glow'
import { itemTitle } from './report-text'

/** Exact anchors, including duplicates with the same name on one floor. */
export const ItemAnchors = createContext<WeakMap<
  ReportItem,
  HTMLButtonElement
> | null>(null)

/** The art stays pixel aligned inside a touch target at least 44px across. */
function slotSize(scale: number) {
  return Math.max(44, 16 * scale + 12)
}

/** Leave the sprite free of frames, including when it has a caption. */
export function SpriteSlot({
  art,
  label,
  scale = 2,
  caption,
  children,
  identity,
}: {
  art: ItemArt
  label: string
  scale?: number
  caption?: string
  children?: ReactNode
  identity?: ReportIdentity
}) {
  const ref = useRef<HTMLButtonElement>(null)
  const size = slotSize(scale)
  const className = 'relative inline-grid shrink-0 place-items-center'
  const style = identity
    ? { width: '100%', height: size + 18, paddingBottom: 18 }
    : { width: size, height: size }
  const contents = (
    <>
      <ItemSprite art={art} size={16 * scale} />
      {children}
      {caption ? (
        <span className="pointer-events-none absolute inset-x-0 bottom-1 truncate text-center text-xs leading-4 text-muted-foreground">
          {caption}
        </span>
      ) : null}
    </>
  )
  if (!identity) {
    return (
      <span
        role="img"
        aria-label={label}
        title={label}
        className={className}
        style={style}
      >
        {contents}
      </span>
    )
  }
  const subject = { kind: 'identity', identity, art } as const
  return (
    <button
      ref={ref}
      type="button"
      data-slot="identity-box"
      aria-label={label}
      aria-haspopup="dialog"
      className={cn(
        className,
        'cursor-pointer rounded-lg p-0 hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring'
      )}
      style={style}
      onPointerMove={(event) => {
        if (event.pointerType !== 'touch')
          showItemDetail(event.currentTarget, subject)
      }}
      onPointerLeave={() => ref.current && scheduleHideItemDetail(ref.current)}
      onClick={() => ref.current && togglePinItemDetail(ref.current, subject)}
    >
      {contents}
    </button>
  )
}

/** Hover for details, click to pin. The glow follows only the opaque sprite pixels. */
export function ItemSlot({
  item,
  ringGems,
  scale = 2,
  labeled = false,
}: {
  item: ReportItem
  /** When a visible name carries the upgrade and status, show them just once. */
  labeled?: boolean
  ringGems?: RingGems
  scale?: number
}) {
  const anchors = useContext(ItemAnchors)
  const register = useCallback(
    (button: HTMLButtonElement | null) => {
      if (button) anchors?.set(item, button)
      else anchors?.delete(item)
    },
    [anchors, item]
  )
  const art = itemArt(item.spriteIndex, ringGems, item.icon)
  const subject = { kind: 'item', item, art } as const
  const size = slotSize(scale)
  const quantity = item.ranges?.quantity
  const quantityText = quantity
    ? quantity.min === quantity.max
      ? quantity.min > 1
        ? String(quantity.min)
        : null
      : `${quantity.min}–${quantity.max}`
    : null
  const title = itemTitle(item)
  const label = [
    quantityText ? `${quantityText} × ${title}` : title,
    item.cursed ? 'cursed' : null,
    item.matched ? 'matches the query' : null,
  ]
    .filter(Boolean)
    .join(', ')

  return (
    <button
      ref={register}
      type="button"
      data-slot="item-box"
      data-matched={item.matched || undefined}
      data-prediction={item.prediction}
      aria-label={label}
      aria-haspopup="dialog"
      aria-description={
        item.prediction === 'variable' ? 'Varies with play' : undefined
      }
      className="relative grid shrink-0 cursor-pointer place-items-center rounded-lg p-0 select-none hover:bg-muted/80 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring"
      style={{ width: size, height: size }}
      onPointerMove={(event) => {
        if (event.pointerType !== 'touch')
          showItemDetail(event.currentTarget, subject)
      }}
      onPointerLeave={(event) => scheduleHideItemDetail(event.currentTarget)}
      onClick={(event) => togglePinItemDetail(event.currentTarget, subject)}
    >
      <ItemSprite art={art} size={16 * scale} glow={itemGlow(item.effect)} />
      {!labeled && item.matched ? (
        <CheckIcon
          aria-hidden
          weight="bold"
          className="text-primary absolute bottom-0 left-0 size-3.5"
        />
      ) : null}
      {!labeled && item.cursed ? (
        <SkullIcon
          aria-hidden
          weight="fill"
          className={cn(
            'text-destructive absolute top-0 size-3.5',
            item.prediction === 'variable' ? 'right-2.5' : 'right-0'
          )}
        />
      ) : null}
      {!labeled && item.prediction === 'variable' ? (
        <span
          aria-hidden
          className="item-amount pointer-events-none absolute top-0 right-0 text-xs font-semibold text-white"
        >
          ?
        </span>
      ) : null}
      {!labeled && item.upgrade !== 0 ? (
        <span
          aria-hidden
          data-upgrade={formatLevel(item.upgrade)}
          className={cn(
            'item-amount font-pixel before:content-[attr(data-upgrade)] text-px-1 pointer-events-none absolute -bottom-0.5 right-0.5 leading-[20px]',
            item.upgrade > 0 ? 'text-[#44ff44]' : 'text-[#ff4444]'
          )}
        />
      ) : null}
      {quantityText ? (
        <span
          aria-hidden
          data-quantity={quantityText}
          className="item-amount font-pixel text-px-1 pointer-events-none absolute -top-0.5 left-0.5 leading-[20px] text-white before:content-[attr(data-quantity)]"
        />
      ) : null}
    </button>
  )
}
