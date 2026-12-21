import { CheckIcon } from '@phosphor-icons/react'
import { cn } from '@seed-seeker/design/utils'
import type { CSSProperties } from 'react'
import type { ChipFace, ChipTag, ResinChipView } from '../../../engine/types'
import {
  effectGlows,
  type Glow,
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
  upgrade: 'font-pixel text-px-1 text-[#44ff44]',
  credit: 'font-mono text-xs font-semibold text-warning',
}

function Tags({ tags }: { tags: ChipTag[] }) {
  return tags.map((tag) => (
    <span
      key={tag.text}
      data-slot="chip-tag"
      data-style={tag.style}
      className={cn('whitespace-nowrap', TAG_CLASS[tag.style])}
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
      <CheckIcon className="size-3" weight="bold" />
    </span>
  )
}

/** Evenly spaced effect colors around a ring, for a chip of several effects. */
function effectRingStyle(glows: Glow[]): CSSProperties {
  const band = 360 / glows.length
  const stops = glows.map((glow, index) => `${glow.color} ${index * band}deg`)
  stops.push(`${glows[0]?.color ?? 'transparent'} 360deg`)
  return { backgroundImage: `conic-gradient(${stops.join(', ')})` }
}

const DOT = 'inline-block size-2.5 shrink-0 rounded-full border border-border'

/** Single effects glow on the sprite. Multiple choices share a color wheel. */
function EffectCue({ face, glows }: { face: ChipFace; glows: Glow[] }) {
  const effect = face.effect
  if (!effect) return null
  if (glows.length > 1)
    return (
      <span
        data-slot="chip-effect"
        className="inline-flex size-4 shrink-0 items-center justify-center rounded-full text-[9px] font-bold text-white [text-shadow:0_0_2px_#000]"
        style={effectRingStyle(glows)}
        title={effect.label}
      >
        {glows.length}
      </span>
    )
  if (glows.length === 1) return null
  return (
    <span
      data-slot="chip-effect"
      className={cn(
        DOT,
        effect.any_enchantment
          ? 'bg-[conic-gradient(#ff4400,#ffff00,#00ff00,#00ffff,#0000ff,#ff00ff,#ff4400)]'
          : 'bg-degraded'
      )}
      title={effect.label}
    />
  )
}

/** A chip's sprite; a wildcard draws its kind's silhouette with a mark. */
export function ChipSprite({
  face,
  glow = singleEffectGlow(face.effect?.effects) ?? null,
}: {
  face: ChipFace
  glow?: Glow | null
}) {
  const art = requirementArt(face)
  if (face.item) return <ItemSprite art={art} size={SPRITE} glow={glow} />
  return (
    <span className="relative mr-1 inline-flex shrink-0" aria-hidden>
      <span className={glow ? undefined : 'opacity-60 grayscale'}>
        <ItemSprite art={art} size={SPRITE} glow={glow} />
      </span>
      <span className="item-amount absolute -right-1 -bottom-1 font-pixel text-px-1 text-white">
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
  const effect = face.effect
  const glows =
    effect && !effect.any_enchantment ? effectGlows(effect.effects) : []
  return (
    <>
      <ChipSprite
        face={face}
        glow={glows.length === 1 ? (glows[0] ?? null) : null}
      />
      <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5">
        <span
          data-slot="chip-name"
          className="min-w-0 font-pixel text-px-1 [overflow-wrap:anywhere]"
        >
          {face.name}
        </span>
        <Tags tags={face.tags} />
        {effect ? (
          <span className="text-muted-foreground inline-flex min-w-0 items-center gap-1 text-xs">
            <EffectCue face={face} glows={glows} />
            <span className="line-clamp-2" title={effect.label}>
              {effect.label}
            </span>
          </span>
        ) : null}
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
      <span className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5">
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
  'flex min-w-0 max-w-full items-center rounded-lg bg-card px-1 py-1 text-sm select-none outline-none focus-visible:ring-2 focus-visible:ring-ring'
