import { tabSearch } from '../search/tabs'
import { randomTraversalStart, TOTAL_SEEDS } from '../search/traversal'
import { controller, isPublicRoom } from './controller'
import {
  $poolBoostStatus,
  CLIENT_WARMUP_MS,
  PoolBoostClient,
} from './pool-boost'
import type { Report } from './protocol'
import { PublicRun } from './public-run'

/** The pool ends a search after two hours, or sooner when it gets too easy. */
export const GUILD_RETRY_MS = 5 * 60_000

/** The public side of a room's search: its Community card, and the Seed Guild
 * volunteers who work on it while it is listed. Listing is the host's consent.
 * Private and link-only rooms never reach the pool. */
export class CommunityRun {
  private readonly run: PublicRun
  private guild?: PoolBoostClient
  private retryAt = 0

  constructor(
    private readonly search: {
      tab: number
      sessionId: number
      queryJson: string
      probability?: number | null
    },
    private readonly onSaturated: () => void
  ) {
    this.run = new PublicRun(search.queryJson, search.probability)
  }

  record(report: Extract<Report, { type: 'progress' }>) {
    this.run.record(report)
  }

  /** Returns the live rate of the Seed Guild's share. */
  publish(phase: 'searching' | 'paused' | 'completed') {
    if (phase === 'searching') this.syncGuild(performance.now())
    const rate = tabSearch(this.search.tab)?.poolRate ?? 0
    const helpers = rate > 0 ? $poolBoostStatus.state.helpers : 0
    this.run.guild = { rate, helpers }
    this.run.publish(phase)
    if (phase !== 'searching') this.stopGuild()
    return rate
  }

  private syncGuild(now: number) {
    if (!isPublicRoom(controller.state)) {
      this.stopGuild()
      this.retryAt = 0
    } else if (this.guild?.ended) {
      this.guild = undefined
      this.retryAt = now + GUILD_RETRY_MS
    } else if (!this.guild && now >= this.retryAt)
      this.guild = new PoolBoostClient(
        this.search.tab,
        this.search.sessionId,
        this.search.queryJson,
        // A retry must not rescan what the previous submission covered.
        randomTraversalStart(TOTAL_SEEDS),
        this.search.probability,
        this.onSaturated,
        undefined,
        CLIENT_WARMUP_MS,
        this.run.recordGuild
      )
  }

  private stopGuild() {
    this.guild?.stop()
    this.guild = undefined
  }
}
