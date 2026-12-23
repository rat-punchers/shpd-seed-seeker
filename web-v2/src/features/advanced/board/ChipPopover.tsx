import { createPortal } from 'react-dom'
import type { ChipView } from '../../../engine/types'
import { ChipSprite } from './ChipFace'
import { movingFace } from './drop'
import { useOverlay } from './use-overlay'

const RELATION_GLYPHS = { or: 'or', sum: 'Σ', times: '×' }

function Detail({ label, text }: { label?: string; text: string }) {
  return (
    <div className="flex items-baseline gap-2 text-sm leading-5">
      {label ? (
        <span className="text-primary min-w-6 shrink-0 text-center font-mono font-semibold">
          {label}
        </span>
      ) : null}
      <span className="first-letter:uppercase">{text}</span>
    </div>
  )
}

/** A lifted copy has no stack or problems of its own. */
export function ChipPopover({
  chip,
  moving,
  left,
  top,
}: {
  chip: ChipView
  moving: boolean
  left: number
  top: number
}) {
  const ref = useOverlay(left, top)
  const face = moving ? movingFace(chip) : chip
  const { effect } = face
  const details = face.details.map((detail) =>
    effect && !effect.any_enchantment && detail === effect.label
      ? new Intl.ListFormat('en', { type: 'disjunction' }).format(
          effect.effects
        )
      : detail
  )
  const own = face === chip
  const relations = own ? chip.relations : []
  // Only the core's relation text distinguishes mixed floor limits.
  const copies = relations
    .find((relation) => relation.glyph === 'times')
    ?.text.split(' — the extra copies: ')[1]
  return createPortal(
    <div
      ref={ref}
      data-slot="chip-popover"
      role="tooltip"
      className="pointer-events-none fixed z-50 w-72 max-w-[calc(100vw-1rem)] border border-input bg-popover text-popover-foreground shadow-window [overflow-wrap:anywhere]"
    >
      <div className="flex items-center gap-2 bg-black/10 px-2 py-1.5">
        <ChipSprite face={face} />
        <span data-slot="popover-title" className="font-pixel text-px-1">
          {face.title}
        </span>
        {copies ? (
          <span className="ml-auto bg-black/15 px-1.5 font-mono text-sm font-semibold dark:bg-black/40">
            ×{chip.stack.count}
          </span>
        ) : null}
      </div>
      {details.length || relations.length || (own && chip.problem) ? (
        <div className="space-y-1.5 border-t px-3 py-2">
          {details.length || copies ? (
            <Detail
              label={copies ? '×1' : undefined}
              text={details.join(' · ') || 'Any'}
            />
          ) : null}
          {relations.map(({ glyph, text }) => (
            <div key={glyph} data-slot="popover-relation">
              {glyph === 'times' && copies ? (
                <Detail label={`×${chip.stack.count - 1}`} text={copies} />
              ) : (
                <Detail label={RELATION_GLYPHS[glyph]} text={text} />
              )}
            </div>
          ))}
          {own && chip.problem ? (
            <div
              data-slot="popover-problem"
              className="text-destructive text-sm"
            >
              {chip.problem}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>,
    document.body
  )
}
