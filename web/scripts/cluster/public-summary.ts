import {
  MAX_GUILD_HELPERS,
  MAX_PUBLIC_RATE,
  MAX_SAMPLES,
  type SearchSummary,
} from '../../src/features/environments/community'
import { validLabel } from '../../src/features/environments/protocol'
import {
  isKnownChallengeId,
  isKnownItemId,
  isKnownTrinketId,
} from '../../src/features/environments/query-catalog'
import { TOTAL_SEEDS } from '../../src/features/search/traversal'

const count = (value: number, max = TOTAL_SEEDS) =>
  Number.isSafeInteger(value) && value >= 0 && value <= max
const validProbability = (value: unknown): value is number =>
  typeof value === 'number' && Number.isFinite(value) && value > 0 && value <= 1

/** Detect obvious spoofed rates/testing claims from query match probability.
 * At expected >= 20, P(0 matches) = e^-20 < 2.1e-9 (~1 in 485 million). */
export function isRateSpoofed(
  tested: number,
  matches: number,
  probability?: number
): boolean {
  if (!validProbability(probability) || tested <= 0) return false
  const expected = tested * probability
  if (expected >= 20 && matches === 0) return true
  if (expected >= 50 && matches < expected * 0.05) return true
  return false
}

/** Whitelist all fields, including nested ones, before any public storage. */
export function readSummary(input?: SearchSummary): SearchSummary | undefined {
  if (
    !input ||
    typeof input.run !== 'string' ||
    !/^[a-f0-9]{36}$/.test(input.run) ||
    !validLabel(input.target, 110) ||
    !count(input.tested) ||
    !count(input.rate) ||
    (input.tested === 0 && input.rate > 0) ||
    !count(input.matches, input.tested) ||
    !Array.isArray(input.seeds) ||
    input.seeds.length > Math.min(MAX_SAMPLES, input.matches) ||
    !Array.isArray(input.challenges) ||
    input.challenges.length > 9 ||
    ![...input.challenges].every(isKnownChallengeId) ||
    (input.item !== undefined && !isKnownItemId(input.item)) ||
    !['searching', 'paused', 'completed'].includes(input.phase)
  )
    return
  const probability = validProbability(input.probability)
    ? input.probability
    : undefined
  if (isRateSpoofed(input.tested, input.matches, probability)) return
  const codes = new Set<string>()
  const seeds = []
  for (const seed of input.seeds) {
    if (
      typeof seed?.code !== 'string' ||
      !/^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/.test(seed.code) ||
      codes.has(seed.code) ||
      (seed.trinket !== undefined && !isKnownTrinketId(seed.trinket))
    )
      return
    codes.add(seed.code)
    seeds.push({
      code: seed.code,
      trinket: seed.trinket,
    })
  }
  return {
    run: input.run,
    target: input.target.normalize('NFC').trim(),
    item: input.item,
    depth: input.depth && count(input.depth, 26) ? input.depth : undefined,
    challenges: [...input.challenges],
    tested: input.tested,
    rate: Math.min(input.rate, MAX_PUBLIC_RATE),
    matches: input.matches,
    ...(input.guild && count(input.guild, MAX_GUILD_HELPERS)
      ? { guild: input.guild }
      : {}),
    ...(probability !== undefined ? { probability } : {}),
    seeds,
    phase: input.phase,
  }
}

export function safeFoundAt(value: unknown, now: number) {
  return typeof value === 'number' &&
    Number.isSafeInteger(value) &&
    value >= Date.UTC(2020, 0, 1) &&
    value <= now + 60_000
    ? Math.min(value, now)
    : now
}

/** Preserve relay timestamps when revalidating previously published data. */
export function restoreSummary(raw?: SearchSummary, now = Date.now()) {
  const summary = readSummary(raw)
  if (!summary) return
  for (const [i, seed] of summary.seeds.entries())
    seed.foundAt = safeFoundAt(raw?.seeds[i]?.foundAt, now)
  return summary
}
