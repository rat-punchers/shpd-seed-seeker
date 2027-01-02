/** How fast a helper may claim tested seeds. Hosts take a faster claim for a
 * fake one: they remove the helper from the room, or ban it from the Seed
 * Guild for an hour. */
export interface Pace {
  seedsPerSecond: number
  /** Covers coarse timers and clocks that disagree. Network delays only make
   * a claim look slower to the host, which starts its clock first. */
  marginMs: number
}

/** Hosts do not time claims about fewer seeds than this. */
export const UNTIMED_SEEDS = 4_096
/** Per lease. `implausibleRemoteSpeed` (ranges.ts) and its Rust counterpart
 * refuse more than 5M seeds/s. */
export const ROOM_PACE: Pace = { seedsPerSecond: 4_500_000, marginMs: 10 }
/** Per packet, and a volunteer runs one at a time. The guild bans at the same
 * 5M seeds/s (`MAX_VOLUNTEER_RATE`), so stay further away. */
export const GUILD_PACE: Pace = { seedsPerSecond: 4_000_000, marginMs: 50 }

/** How much longer to hold a claim of `seeds`, `elapsedMs` after the work
 * arrived. */
export function paceDelay(pace: Pace, seeds: number, elapsedMs: number) {
  if (seeds < UNTIMED_SEEDS) return 0
  const due = (seeds * 1_000) / pace.seedsPerSecond + pace.marginMs
  return Math.max(0, Math.ceil(due - elapsedMs))
}
