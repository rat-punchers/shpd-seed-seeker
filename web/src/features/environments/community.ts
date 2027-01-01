import type { ChallengeName } from '../../engine/types'
import type { PoolStatusSnapshot } from './pool-protocol'
import type { PublicSearchListing } from './protocol'

export const UPDATE_MS = 60_000
/** How often an active room renews its public listing and speed. */
export const LOBBY_REFRESH_MS = 3 * 60_000
export const HOUR = 3_600_000
export const DAY = 24 * HOUR
export const MAX_SAMPLES = 3
/** The pool accepts at most this many volunteers. */
export const MAX_GUILD_HELPERS = 2_000
/** Ceiling per public room (50M seeds/s) so a spoofed rate cannot flatten the graph. */
export const MAX_PUBLIC_RATE = 50_000_000

export interface PublicSeed {
  /** Stamped by the relay when this code first appeared in the run. */
  foundAt?: number
  code: string
  trinket?: string
}

/** Intentionally a small projection of a run. No saved results or query JSON. */
export interface SearchSummary {
  run: string
  target: string
  item?: string
  depth?: number
  challenges: ChallengeName[]
  tested: number
  rate: number
  matches: number
  /** Seed Guild volunteers working on this search, as its host sees them. */
  guild?: number
  probability?: number
  seeds: PublicSeed[]
  phase: 'searching' | 'paused' | 'completed'
}

export interface Discovery {
  id?: number
  title: string
  summary: SearchSummary
  foundAt: number
}

export interface Contribution {
  id: string
  tested: number
}

export interface SpeedSample {
  at: number
  rate: number
}

export interface CommunitySnapshot {
  searches: PublicSearchListing[]
  shpdVersion?: string
  before?: number
  finds: Discovery[]
  leaders: Contribution[]
  history: SpeedSample[]
  pool?: PoolStatusSnapshot
  now: number
}

/** Everyone helping a room: its own helpers and any Seed Guild volunteers. */
export const roomHelpers = ({ helpers, summary }: PublicSearchListing) =>
  helpers + (summary?.guild ?? 0)

/** Keep codes from one published preview together in the archive. */
export function groupFinds(finds: Discovery[]) {
  const groups: Discovery[] = []
  for (const find of finds) {
    const last = groups.at(-1)
    if (
      last &&
      last.summary.run === find.summary.run &&
      last.summary.matches === find.summary.matches &&
      last.foundAt === find.foundAt
    ) {
      last.summary.seeds.push(...find.summary.seeds)
    } else {
      groups.push({
        ...find,
        summary: { ...find.summary, seeds: [...find.summary.seeds] },
      })
    }
  }
  return groups
}
