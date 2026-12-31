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
  initBoardSchema,
  readArchive,
  restoreDiscovery,
  restoreHistory,
  type StoredBoard,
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
  stampPublicSummary,
} from './board-helpers'

const MINUTE = 60_000
const PAGE_SIZE = 30
const SCORE_PRUNE_SLACK = 100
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
  private lastWindowPrune = -Infinity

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

  pruneCreditWindow(now: number) {
    if (now - this.lastWindowPrune < MINUTE) return
    this.lastWindowPrune = now
    this.sql.exec(
      'DELETE FROM community_credit_window WHERE updated_at <= ?',
      now - CREDIT_WINDOW_MS
    )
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

  credit(batch?: Contribution[], now = Date.now()) {
    if (!validCredits(batch) || !batch.length) return
    this.pruneCreditWindow(now)
    let grantedAny = false
    for (const entry of batch) {
      const prev = this.sql
        .exec<{ updated_at: number; used: number }>(
          'SELECT updated_at, used FROM community_credit_window WHERE id = ?',
          entry.id
        )
        .toArray()[0]
      const elapsed = prev
        ? Math.max(0, now - prev.updated_at)
        : CREDIT_WINDOW_MS
      const decayed = prev
        ? Math.max(
            0,
            prev.used - (elapsed / CREDIT_WINDOW_MS) * MAX_CREDIT_PER_WINDOW
          )
        : 0
      const allowed = Math.max(0, Math.floor(MAX_CREDIT_PER_WINDOW - decayed))
      const grant = Math.min(entry.tested, allowed)
      if (grant <= 0) continue
      const nextUsed = Math.min(
        MAX_CREDIT_PER_WINDOW,
        Math.ceil(decayed + grant)
      )
      this.sql.exec(
        `INSERT INTO community_credit_window (id, updated_at, used)
         VALUES (?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, used = excluded.used`,
        entry.id,
        now,
        nextUsed
      )
      this.addScore(entry.id, grant)
      grantedAny = true
    }
    if (grantedAny) this.pruneScores()
  }

  remember(
    listing: Pick<PublicSearchListing, 'title' | 'summary'>,
    now: number
  ) {
    if (!validTitle(listing.title)) return
    const title = listing.title.normalize('NFC').trim()
    const summary = restoreSummary(listing.summary, now)
    if (!summary?.seeds.length) return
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
    else if (reported) history.push({ at, rate })
  }

  snapshot(now: number, before?: number) {
    const { shpdVersion, history } = this.data
    this.leaders ??= this.sql
      .exec<Contribution>(
        'SELECT id, tested FROM community_scores ORDER BY tested DESC, id LIMIT 50'
      )
      .toArray()
      .filter(validContribution)
    this.latest ??= this.page()
    const page = before ? this.page(before) : this.latest
    return { ...page, shpdVersion, history, leaders: this.leaders, now }
  }
}
