import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import { cn } from '@seed-seeker/design/utils'
import type { ChipFace, ChipTag, ResinChipView } from '../../../engine/types'
import {
  CURSE_GLOW,
  enchantGlow,
  glowTextColor,
  singleEffectGlow,
} from '../../../shared/sprites/glow'
import { requirementArt } from '../../../shared/sprites/requirement-art'
import { ARCANE_RESIN_SPRITE, itemArt } from '../../../shared/sprites/sprites'
import { ItemSprite } from '../../../shared/ui/ItemSprite'

/** Two physical CSS pixels per pixel of the game's sprite. */
const SPRITE = 32

/**
 * A tag's look by its style. The resin a chip counts (`credit`) keeps the
 * plain tag's color and its own slot style, so it can be tinted apart.
 */
const TAG_CLASS: Record<ChipTag['style'], string> = {
  plain: 'font-mono text-xs font-semibold text-muted-foreground',
  upgrade: 'order-first font-pixel text-px-1',
  credit: 'font-mono text-xs font-semibold text-warning',
}

function Tags({ tags }: { tags: ChipTag[] }) {
  return tags.map((tag) => (
    <span
      key={tag.text}
      data-slot="chip-tag"
      data-style={tag.style}
      className={cn(
        'whitespace-nowrap',
        /^T≤?\d/.test(tag.text)
          ? 'chip-tier font-pixel text-px-1'
          : TAG_CLASS[tag.style]
      )}
      title={tag.tooltip ?? undefined}
    >
      {tag.style === 'upgrade' && tag.text.endsWith('↑')
        ? `≥${tag.text.slice(0, -1)}`
        : tag.text}
    </span>
  ))
}

function UncursedCheck({ title }: { title: string }) {
  return (
    <span
      data-slot="chip-check"
      className="text-tier-1 inline-flex"
      title={title}
    >
      <PixelCheck className="size-4" />
    </span>
  )
}

/** Keep each alternative together when the row wraps. */
function ChipEffects({ effect }: { effect: NonNullable<ChipFace['effect']> }) {
  if (effect.any_enchantment) {
    return (
      <span className="chip-enchantment font-pixel text-px-1 first-letter:uppercase">
        {effect.label}
      </span>
    )
  }
  const visible = effect.effects.slice(0, 3)
  const more = effect.effects.length - visible.length
  return (
    <>
      {visible.map((name, index) => (
        <span key={name} className="inline-flex min-w-0 items-center gap-1.5">
          {index > 0 ? (
            <span className="text-muted-foreground text-xs">or</span>
          ) : null}
          <span
            className="chip-enchantment font-pixel text-px-1 [overflow-wrap:anywhere]"
            style={{ color: glowTextColor(enchantGlow(name) ?? CURSE_GLOW) }}
          >
            {name}
          </span>
        </span>
      ))}
      {more > 0 ? (
        <span className="text-muted-foreground whitespace-nowrap text-sm">
          +{more} more
        </span>
      ) : null}
    </>
  )
}

/** Keep the wildcard mark within the same sprite box as a named item. */
export function ChipSprite({ face }: { face: ChipFace }) {
  const glow = singleEffectGlow(face.effect?.effects)
  const art = requirementArt(face)
  if (face.item) return <ItemSprite art={art} size={SPRITE} glow={glow} />
  return (
    <span className="relative inline-flex shrink-0" aria-hidden>
      <span className={cn('inline-flex', !glow && 'opacity-85 grayscale')}>
        <ItemSprite art={art} size={SPRITE} glow={glow} />
      </span>
      <span className="chip-wildcard absolute right-0 -bottom-0.5 font-pixel text-px-1 text-white">
        ?
      </span>
    </span>
  )
}

/**
 * What a chip shows of an item (sprite, name, tags, effect cue, trailing tags,
 * the uncursed check) without its badges, so the board's chip and the drag
 * ghost draw a face the same way.
 */
export function ItemFace({ face }: { face: ChipFace }) {
  return (
    <>
      <ChipSprite face={face} />
      <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 max-[360px]:gap-x-1">
        <span
          data-slot="chip-name"
          className="order-first min-w-0 font-pixel text-px-1 [overflow-wrap:anywhere]"
        >
          {face.name}
        </span>
        <Tags tags={face.tags} />
        {face.effect ? <ChipEffects effect={face.effect} /> : null}
        <Tags tags={face.trailing_tags} />
        {face.uncursed ? <UncursedCheck title="Uncursed" /> : null}
      </span>
    </>
  )
}

/**
 * The resin chip's face; the drag ghost shows only its amount, which the core
 * always puts first.
 */
export function ResinChipBody({
  chip,
  amountOnly,
}: {
  chip: ResinChipView
  amountOnly?: boolean
}) {
  return (
    <>
      <ItemSprite art={itemArt(ARCANE_RESIN_SPRITE)} size={SPRITE} />
      <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 max-[360px]:gap-x-1">
        <span data-slot="chip-name" className="font-pixel text-px-1">
          {chip.name}
        </span>
        <Tags tags={amountOnly ? chip.tags.slice(0, 1) : chip.tags} />
        {!amountOnly && chip.uncursed ? (
          <UncursedCheck title="Uncursed wands" />
        ) : null}
      </span>
    </>
  )
}

/** Keep a chip's face, stack controls and menu on one visual surface. */
export const CHIP_CLASS =
  'requirement-chip dark text-foreground flex min-w-0 max-w-full items-center rounded-lg bg-card px-1 py-1 text-sm select-none outline-none focus-visible:ring-2 focus-visible:ring-ring'
