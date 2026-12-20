import type { ReportItem } from '../../../engine/types/report'
import { CURSE_GLOW, enchantGlow } from '../../../shared/sprites/glow'

/** Cursed gear only glows black when the item has an actual curse effect. */
export function itemGlow(effect: ReportItem['effect']) {
  if (!effect) return null
  return effect.kind === 'curse' ? CURSE_GLOW : enchantGlow(effect.name)
}

function channel(hex: string, index: number): number {
  return Number.parseInt(hex.slice(index, index + 2), 16)
}

/**
 * Title text for an effect: red for curses, else the glow's hue at a
 * lightness each theme can read (`--effect-text-l`). Black, white and grey
 * glows carry no hue, so they read in the info color.
 */
export function effectTextColor(
  effect: { name: string; kind: 'enchantment' | 'curse' } | null | undefined
): string | null {
  if (!effect) return null
  if (effect.kind === 'curse') return 'var(--color-destructive)'
  const glow = enchantGlow(effect.name)?.color
  if (!glow) return null
  const channels = [1, 3, 5].map((index) => channel(glow, index))
  if (Math.max(...channels) - Math.min(...channels) < 48) {
    return 'var(--color-info)'
  }
  return `oklch(from ${glow} var(--effect-text-l) clamp(0.1, c, 0.17) h)`
}
