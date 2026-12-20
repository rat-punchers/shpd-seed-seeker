import type { ScreenshotSeed } from './seed-ocr/read-image'

/** Preserve the original reading beside the player's editable copy. */
export interface SeedChoice extends ScreenshotSeed {
  text: string
  selected: boolean
}

export function initialChoice(seed: ScreenshotSeed): SeedChoice {
  return { ...seed, text: seed.code, selected: true }
}

/** Reject extra characters instead of silently truncating pasted corrections. */
export function correctedCode(text: string): string | undefined {
  const match = /^([a-z]{3})[- ]?([a-z]{3})[- ]?([a-z]{3})$/i.exec(text.trim())
  return match?.slice(1).join('-').toUpperCase()
}

/** Selected codes retain the screenshot's reading order. */
export function reviewChoices(choices: SeedChoice[]) {
  const chosen: string[] = []
  const errors = new Map<string, string>()
  for (const choice of choices) {
    if (!choice.selected) continue
    const code = correctedCode(choice.text)
    if (!code) errors.set(choice.code, 'Enter nine letters, like ABC-DEF-GHI.')
    else if (chosen.includes(code))
      errors.set(choice.code, 'This seed is already selected above.')
    else chosen.push(code)
  }
  return { chosen, errors }
}
