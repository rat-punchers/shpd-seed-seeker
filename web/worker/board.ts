import { restoreSummary } from '../scripts/cluster/public-summary'
import { SHPD_VERSION } from '../src/engine/constants'
import {
  type Contribution,
  type Discovery,
  HOUR,
  MAX_PUBLIC_RATE,
} from '../src/features/environments/community'
import {
  type PublicSearchListing,
  validTitle,
} from '../src/features/environments/protocol'
import {
  archiveVersion,
  type BoardData,
  CreditWindow,
  initBoardSchema,
  readArchive,
  restoreDiscovery,
  restoreHistory,
  type StoredBoard,
  type StoredCreditWindow,
  validBoard,
  validContribution,
  validCredits,
} from './board-helpers'
import type { SqlStorage } from './types'

export {
  type BoardData,
  type LegacyBoard,
  MAX_SOLO_RATE,
  type StoredBoard,
  type StoredCreditWindow,
  stampPublicSummary,
} from './board-helpers'

const MINUTE = 60_000
const PAGE_SIZE = 30
const SCORE_PRUNE_SLACK = 100
const validCount = (n: unknown): n is number =>
  typeof n === 'number' && Number.isSafeInteger(n) && n >= 0
export const MAX_FINDS = 5_000
export const MAX_SCORES = 5_000
export const CREDIT_WINDOW_MS = 5 * 60_000
export const MAX_CREDIT_PER_WINDOW = 75_000_000

/** Only transient history travels with the live listings. Archive and scores
 * live in the lobby's SQLite database, updated on existing room refreshes. */
export class PublicBoard {
  readonly data: BoardData
  private leaders?: Contribution[]
  private latest?: { finds: Discovery[]; before?: number }
  private findCount?: number
  private scoreCount?: number
  private readonly creditWindow = new CreditWindow(
    CREDIT_WINDOW_MS,
    MAX_CREDIT_PER_WINDOW
  )

  constructor(
    private readonly sql: SqlStorage,
    shpdVersion: string = SHPD_VERSION
  ) {
    this.data = { shpdVersion, history: [] }
    initBoardSchema(sql)
  }

  private addScore(id: string, tested: number) {
    const row = this.sql
      .exec<{ tested: number }>(
        `INSERT INTO community_scores (id, tested) VALUES (?, ?)
         ON CONFLICT(id) DO UPDATE SET tested = min(tested + excluded.tested, ?)
         RETURNING tested`,
        id,
        tested,
        Number.MAX_SAFE_INTEGER
      )
      .toArray()[0]
    if (this.scoreCount !== undefined && row?.tested === tested)
      this.scoreCount++
    this.leaders = undefined
  }

  private pruneScores() {
    if (this.scoreCount === undefined) {
      this.scoreCount =
        this.sql
          .exec<{ n: number }>('SELECT COUNT(*) AS n FROM community_scores')
          .toArray()[0]?.n ?? 0
    }
    if (this.scoreCount <= MAX_SCORES + SCORE_PRUNE_SLACK) return
    const excess = this.scoreCount - MAX_SCORES
    this.sql.exec(
      `DELETE FROM community_scores
       WHERE id IN (
         SELECT id FROM community_scores
         ORDER BY tested ASC, id DESC
         LIMIT ?
       )`,
      excess
    )
    this.scoreCount = MAX_SCORES
    this.leaders = undefined
  }

  /** Live listings and discoveries require the exact same game version. */
  restore(saved: StoredBoard) {
    if (!validBoard(saved)) return false
    const legacy = 'totals' in saved
    if (legacy && saved.totals && typeof saved.totals === 'object') {
      const totals = Object.entries(saved.totals).slice(0, MAX_SCORES)
      for (const [id, tested] of totals) {
        if (validContribution({ id, tested })) {
          this.sql.exec(
            `INSERT INTO community_scores (id, tested) VALUES (?, ?)
             ON CONFLICT(id) DO UPDATE SET tested = max(tested, excluded.tested)`,
            id,
            Math.min(tested, Number.MAX_SAFE_INTEGER)
          )
        }
      }
      this.leaders = undefined
      this.scoreCount = undefined
      this.pruneScores()
    }
    if (archiveVersion(saved) !== this.data.shpdVersion) {
      this.sql.exec('DELETE FROM community_finds')
      this.findCount = 0
      this.latest = undefined
      return false
    }
    this.data.history = restoreHistory(saved.history)
    if (legacy && Array.isArray(saved.finds)) {
      const now = Date.now()
      for (const raw of saved.finds.slice(0, MAX_FINDS).reverse()) {
        const row = restoreDiscovery(raw, now)
        if (row) this.remember(row, row.foundAt)
      }
    }
    return true
  }

  /** Saved so that waking never recounts a full table (5,000 rows read). */
  counts = () => ({ finds: this.findCount, scores: this.scoreCount })

  restoreCounts(raw?: { finds?: number; scores?: number }) {
    const valid = (n?: number) => (validCount(n) ? n : undefined)
    this.findCount ??= valid(raw?.finds)
    this.scoreCount ??= valid(raw?.scores)
  }

  restoreCreditWindow(raw: StoredCreditWindow | undefined, now = Date.now()) {
    this.creditWindow.restore(raw, now)
  }

  exportCreditWindow(now = Date.now()): StoredCreditWindow | undefined {
    return this.creditWindow.export(now)
  }

  pruneCreditWindow(now: number) {
    this.creditWindow.prune(now)
  }

  prune(now: number) {
    const { history } = this.data
    if (!history.length || now - (history[0]?.at ?? now) < HOUR) return false
    this.data.history = history.filter((row) => now - row.at < HOUR)
    return true
  }

  expiresAt() {
    return (this.data.history[0]?.at ?? Infinity) + HOUR
  }

  credit(batch?: Contribution[], now = Date.now()): boolean {
    if (!validCredits(batch) || !batch.length) return false
    this.pruneCreditWindow(now)
    let grantedAny = false
    for (const entry of batch) {
      const grant = this.creditWindow.grant(entry.id, entry.tested, now)
      if (grant <= 0) continue
      this.addScore(entry.id, grant)
      grantedAny = true
    }
    if (grantedAny) this.pruneScores()
    return grantedAny
  }

  remember(
    listing: Pick<PublicSearchListing, 'title' | 'summary'>,
    now: number
  ): boolean {
    if (!validTitle(listing.title)) return false
    const title = listing.title.normalize('NFC').trim()
    const summary = restoreSummary(listing.summary, now)
    if (!summary?.seeds.length) return false
    if (this.findCount === undefined) {
      this.findCount =
        this.sql
          .exec<{ n: number }>('SELECT COUNT(*) AS n FROM community_finds')
          .toArray()[0]?.n ?? 0
    }
    // The live preview rolls over. Archive each code once, oldest first, so
    // retries and overlapping previews never move or repeat a discovery.
    let insertedAny = false
    for (const seed of summary.seeds.toReversed()) {
      const discovery: Discovery = {
        title,
        foundAt: seed.foundAt ?? now,
        summary: { ...summary, seeds: [seed] },
      }
      const inserted = this.sql
        .exec<{ id: number }>(
          `INSERT INTO community_finds (run, code, discovery) VALUES (?, ?, ?)
           ON CONFLICT(run, code) DO NOTHING
           RETURNING id`,
          summary.run,
          seed.code,
          JSON.stringify(discovery)
        )
        .toArray()
      if (inserted.length > 0) {
        this.findCount++
        insertedAny = true
      }
    }
    if (this.findCount > MAX_FINDS) {
      const excess = this.findCount - MAX_FINDS
      this.sql.exec(
        `DELETE FROM community_finds
         WHERE id IN (SELECT id FROM community_finds ORDER BY id ASC LIMIT ?)`,
        excess
      )
      this.findCount = MAX_FINDS
    }
    if (insertedAny) this.latest = undefined
    return insertedAny
  }

  private page(before = Number.MAX_SAFE_INTEGER) {
    const rows = this.sql
      .exec<{ id: number; discovery: string }>(
        `SELECT id, discovery FROM community_finds
       WHERE id < ? ORDER BY id DESC LIMIT ?`,
        before,
        PAGE_SIZE + 1
      )
      .toArray()
    return {
      finds: readArchive(rows.slice(0, PAGE_SIZE)),
      before: rows.length > PAGE_SIZE ? rows[PAGE_SIZE - 1]?.id : undefined,
    }
  }

  /** Returns whether a new minute began, which needs saving: the lobby loses
   * its memory between updates when few rooms are listed. */
  sample(entries: Iterable<PublicSearchListing>, now: number, finalRate = 0) {
    const { history } = this.data
    const at = Math.floor(now / MINUTE) * MINUTE
    const boundedFinal =
      Number.isFinite(finalRate) && finalRate > 0
        ? Math.min(MAX_PUBLIC_RATE, Math.round(finalRate))
        : 0
    let rate = boundedFinal
    let reported = boundedFinal > 0
    for (const entry of entries) {
      if (!entry.searching || !entry.summary) continue
      reported = true
      rate += entry.summary.rate
    }
    rate = Math.min(MAX_PUBLIC_RATE, rate)
    const last = history.at(-1)
    if (last?.at === at) last.rate = Math.max(last.rate, rate)
    else if (reported) return history.push({ at, rate }) > 0
    return false
  }

  snapshot(now: number, before?: number) {
    const { shpdVersion, history } = this.data
    this.leaders ??= this.sql
      .exec<Contribution>(
        'SELECT id, tested FROM community_scores ORDER BY tested DESC, id LIMIT 50'
      )
      .toArray()
      .filter(validContribution)
    const page = before ? this.page(before) : (this.latest ?? this.page())
    if (!before && !this.latest) this.latest = page
    return { ...page, shpdVersion, history, leaders: this.leaders, now }
  }
}
