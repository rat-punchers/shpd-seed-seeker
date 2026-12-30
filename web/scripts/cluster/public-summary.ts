import {
  MAX_PUBLIC_RATE,
  MAX_SAMPLES,
  type SearchSummary,
} from '../../src/features/environments/community'
import { validLabel } from '../../src/features/environments/protocol'
import { TOTAL_SEEDS } from '../../src/features/search/traversal'

const count = (value: number, max = TOTAL_SEEDS) =>
  Number.isSafeInteger(value) && value >= 0 && value <= max
const wireName = (value: unknown) =>
  typeof value === 'string' && /^[a-z0-9_]{1,64}$/.test(value)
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
    !input.challenges.every(wireName) ||
    !['searching', 'paused', 'completed'].includes(input.phase)
  )
    return
  const probability = validProbability(input.probability)
    ? input.probability
    : undefined
  if (isRateSpoofed(input.tested, input.matches, probability)) return
  const seeds = []
  for (const seed of input.seeds) {
    if (
      typeof seed?.code !== 'string' ||
      !/^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/.test(seed.code)
    )
      return
    seeds.push({
      code: seed.code,
      trinket: wireName(seed.trinket) ? seed.trinket : undefined,
    })
  }
  return {
    run: input.run,
    target: input.target.trim(),
    item: wireName(input.item) ? input.item : undefined,
    depth: input.depth && count(input.depth, 26) ? input.depth : undefined,
    challenges: input.challenges,
    tested: input.tested,
    rate: Math.min(input.rate, MAX_PUBLIC_RATE),
    matches: input.matches,
    ...(probability !== undefined ? { probability } : {}),
    seeds,
    phase: input.phase,
  }
}
