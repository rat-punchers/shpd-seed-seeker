import {
  ArrowsOutSimpleIcon,
  MinusIcon,
  PencilSimpleIcon,
  PlusIcon,
  TrashIcon,
} from '@phosphor-icons/react'
import { cn } from '@seed-seeker/design/utils'
import { type KeyboardEvent, useEffect, useId } from 'react'
import { createPortal } from 'react-dom'
import type { ChipView } from '../../../engine/types'
import { singleEffectGlow } from '../../../shared/sprites/glow'
import { requirementArt } from '../../../shared/sprites/requirement-art'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import type { MenuState } from './use-board'
import { useOverlay } from './use-overlay'

const ITEM =
  'flex min-h-9 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm hover:bg-muted focus-visible:bg-accent focus-visible:ring-2 focus-visible:ring-ring outline-none pointer-coarse:min-h-11'
const STEP =
  'inline-flex size-8 cursor-pointer items-center justify-center rounded-sm border hover:bg-muted focus-visible:ring-ring focus-visible:ring-2 outline-none disabled:pointer-events-none disabled:opacity-40 pointer-coarse:size-10'
const GLYPH = 'size-4 text-center font-mono font-bold text-muted-foreground'
const RULE = 'my-1 block h-px bg-border'

/**
 * The chip's context menu: the gestures as words, for keyboard and touch. The
 * resin chip (`chip` null) is edited and removed like any chip, but stacks,
 * joins and detaches nothing.
 */
export function ChipMenu({
  state,
  chip,
  onClose,
  onEdit,
  onPick,
  onCount,
  onTotal,
  onDetach,
  onRemove,
}: {
  state: MenuState
  chip: ChipView | null
  onClose: (restoreFocus?: boolean) => void
  onEdit: () => void
  onPick: (key: number) => void
  onCount: (key: number, count: number) => void
  onTotal: (key: number) => void
  onDetach: (key: number) => void
  onRemove: () => void
}) {
  const ref = useOverlay(state.x, state.y)
  const countId = useId()
  useEffect(() => {
    ref.current?.querySelector<HTMLButtonElement>('button')?.focus()
  }, [ref])

  useEffect(() => {
    const outside = (event: Event) => {
      const target = event.target
      if (target instanceof Node && ref.current?.contains(target)) return
      if (
        target instanceof Element &&
        target.closest(`[data-chip-actions="${state.key}"]`)
      )
        return
      onClose()
    }
    window.addEventListener('pointerdown', outside, true)
    window.addEventListener('focusin', outside)
    window.addEventListener('scroll', outside, true)
    return () => {
      window.removeEventListener('pointerdown', outside, true)
      window.removeEventListener('focusin', outside)
      window.removeEventListener('scroll', outside, true)
    }
  }, [onClose, ref, state.key])

  const navigate = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape' || event.key === 'Tab') {
      if (event.key === 'Escape') event.preventDefault()
      onClose(true)
      return
    }
    const buttons = Array.from(
      event.currentTarget.querySelectorAll<HTMLButtonElement>(
        'button:not([disabled])'
      )
    )
    if (!(event.target instanceof HTMLButtonElement)) return
    const index = buttons.indexOf(event.target)
    const next = {
      ArrowDown: index + 1,
      ArrowUp: index - 1,
      Home: 0,
      End: buttons.length - 1,
    }[event.key]
    if (next === undefined) return
    event.preventDefault()
    buttons[(next + buttons.length) % buttons.length]?.focus()
  }

  const stack = chip?.stack
  const title = chip?.title ?? 'Arcane Resin'
  return createPortal(
    <>
      {stack?.can_change_count ? (
        <span role="status" id={countId} className="sr-only">
          {stack.count} × {title}
        </span>
      ) : null}
      <div
        ref={ref}
        data-slot="chip-menu"
        role="menu"
        aria-label={title}
        className="fixed z-50 max-h-[calc(100svh-1rem)] w-64 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg border bg-popover p-1.5 text-popover-foreground shadow-window"
        onKeyDown={navigate}
      >
        <div className="mb-1 flex items-center gap-2 border-b px-2 py-2 text-sm">
          <ItemSprite
            art={requirementArt(chip ?? { item: 'arcane_resin' })}
            glow={singleEffectGlow(chip?.effect?.effects)}
          />
          <div className="min-w-0">
            <div className="font-semibold">{title}</div>
            {chip?.details.length ? (
              <div className="text-muted-foreground text-xs">
                {chip.details.join(' · ')}
              </div>
            ) : null}
            {chip?.problem ? (
              <div className="text-destructive text-xs">{chip.problem}</div>
            ) : null}
          </div>
        </div>
        {/* A chip without a kind is a row the core cannot read: only Remove applies. */}
        {chip?.kind !== null ? (
          <button
            type="button"
            role="menuitem"
            className={ITEM}
            onClick={onEdit}
          >
            <PencilSimpleIcon className={GLYPH} />
            Edit…
          </button>
        ) : null}
        {chip && chip.join.length > 0 ? (
          <button
            type="button"
            role="menuitem"
            className={ITEM}
            onClick={() => onPick(chip.key)}
          >
            <b aria-hidden className={GLYPH}>
              or
            </b>
            Either/or with…
          </button>
        ) : null}
        {chip && stack?.can_change_count ? (
          <>
            <span className={RULE} />
            <fieldset
              className="flex min-w-0 items-center justify-between gap-2 px-2 py-1 text-sm"
              aria-label="How many"
            >
              <span className="flex items-center gap-2">
                <b aria-hidden className={GLYPH}>
                  ×
                </b>
                How many
              </span>
              <span className="flex items-center gap-1">
                <button
                  type="button"
                  role="menuitem"
                  className={STEP}
                  aria-label="One fewer"
                  aria-describedby={countId}
                  disabled={stack.count <= 1}
                  onClick={() => onCount(chip.key, stack.count - 1)}
                >
                  <MinusIcon className="size-3" />
                </button>
                <span
                  data-slot="menu-count"
                  aria-hidden
                  className="w-5 text-center font-mono"
                >
                  {stack.count}
                </span>
                <button
                  type="button"
                  role="menuitem"
                  className={STEP}
                  aria-label="One more"
                  aria-describedby={countId}
                  disabled={stack.count >= stack.count_max}
                  onClick={() => onCount(chip.key, stack.count + 1)}
                >
                  <PlusIcon className="size-3" />
                </button>
              </span>
            </fieldset>
          </>
        ) : null}
        {chip && stack?.can_count_levels ? (
          <button
            type="button"
            role="menuitem"
            className={ITEM}
            onClick={() => onTotal(chip.key)}
          >
            <b aria-hidden className={GLYPH}>
              Σ
            </b>
            {stack.total === null
              ? 'Count levels together'
              : 'Stop counting levels'}
          </button>
        ) : null}
        {chip?.can_detach ? (
          <>
            <span className={RULE} />
            <button
              type="button"
              role="menuitem"
              className={ITEM}
              onClick={() => onDetach(chip.key)}
            >
              <ArrowsOutSimpleIcon className={GLYPH} />
              On its own
            </button>
          </>
        ) : null}
        <span className={RULE} />
        <button
          type="button"
          role="menuitem"
          className={cn(ITEM, 'text-destructive')}
          aria-label={
            stack && stack.count > 1 ? `Remove all ${stack.count}` : 'Remove'
          }
          aria-description={
            stack && stack.count > 1 ? 'Remove the whole stack' : undefined
          }
          onClick={onRemove}
        >
          <TrashIcon className="size-4" />
          Remove{' '}
          {stack && stack.count > 1 ? (
            <span className="ml-auto text-xs">All {stack.count}</span>
          ) : null}
        </button>
      </div>
    </>,
    document.body
  )
}
