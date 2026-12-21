import type { ReportItem } from '../../../engine/types/report'
import {
  CURSE_GLOW,
  enchantGlow,
  glowTextColor,
} from '../../../shared/sprites/glow'

/** Cursed gear only glows black when the item has an actual curse effect. */
export function itemGlow(effect: ReportItem['effect']) {
  if (!effect) return null
  return effect.kind === 'curse' ? CURSE_GLOW : enchantGlow(effect.name)
}

/**
 * Title text for an effect: red for curses, else the glow's hue at a
 * lightness each theme can read (`--effect-text-l`). Black, white and grey
 * glows carry no hue, so they read in the info color.
 */
export function effectTextColor(
  effect: ReportItem['effect'] | undefined
): string | null {
  if (!effect) return null
  const glow = itemGlow(effect)
  return glow ? glowTextColor(glow) : null
}
