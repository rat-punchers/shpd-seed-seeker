import {
  validContributor,
  validTime,
} from '../scripts/cluster/activity-snapshot'
import { digest } from '../scripts/cluster/hub-state'
import { MAX_PENDING_CREDITS } from '../scripts/cluster/public-activity'
import { restoreSummary, safeFoundAt } from '../scripts/cluster/public-summary'
import {
  type Contribution,
  type Discovery,
  MAX_PUBLIC_RATE,
  type SearchSummary,
  type SpeedSample,
} from '../src/features/environments/community'
import { validTitle } from '../src/features/environments/protocol'
import type { SqlStorage } from './types'

export const MAX_SOLO_RATE = 2_000_000

export interface BoardData {
  shpdVersion: string
  history: SpeedSample[]
}

export interface LegacyBoard {
  totals: Record<string, number>
  finds: Discovery[]
  history: SpeedSample[]
}

export type StoredBoard =
  | BoardData
  | LegacyBoard
  | { series: string; history: SpeedSample[] }

export function validBoard(saved: StoredBoard) {
  if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return false
  if ('shpdVersion' in saved)
    return !('totals' in saved) && validTitle(saved.shpdVersion)
  if ('series' in saved) return !('totals' in saved) && validTitle(saved.series)
  return (
    !!saved.totals &&
    typeof saved.totals === 'object' &&
    !Array.isArray(saved.totals)
  )
}

// Both older formats were written by the 4.0.4 engine. Pin that migration
// to its original patch even when the next deployment skips straight to 4.0.5.
export function archiveVersion(saved: StoredBoard) {
  if ('shpdVersion' in saved) return saved.shpdVersion
  if ('series' in saved && saved.series !== '4.0') return undefined
  return '4.0.4'
}

export function stampPublicSummary(
  room: string,
  summary: SearchSummary,
  raw: SearchSummary | undefined,
  helpers: number,
  now: number
) {
  const helperCap = Math.min(
    MAX_PUBLIC_RATE,
    MAX_SOLO_RATE * (1 + Math.max(0, helpers))
  )
  const testedCap =
    summary.tested < 10_000 ? summary.tested * 10 : MAX_PUBLIC_RATE
  summary.rate = Math.min(summary.rate, helperCap, testedCap)
  for (const [i, seed] of summary.seeds.entries()) {
    seed.foundAt = safeFoundAt(raw?.seeds?.[i]?.foundAt, now)
  }
  summary.run = digest(room + summary.run)
    .toString('hex')
    .slice(0, 36)
}

export function initBoardSchema(sql: SqlStorage) {
  sql.exec(`CREATE TABLE IF NOT EXISTS community_scores (
    id TEXT PRIMARY KEY, tested INTEGER NOT NULL
  )`)
  sql.exec(`CREATE INDEX IF NOT EXISTS community_ranking
    ON community_scores(tested DESC, id)`)
  sql.exec(`CREATE TABLE IF NOT EXISTS community_finds (
    id INTEGER PRIMARY KEY, run TEXT NOT NULL, code TEXT NOT NULL,
    discovery TEXT NOT NULL, UNIQUE (run, code)
  )`)
  sql.exec(`CREATE TABLE IF NOT EXISTS community_credit_window (
    id TEXT PRIMARY KEY, updated_at INTEGER NOT NULL, used INTEGER NOT NULL
  )`)
  sql.exec(`CREATE INDEX IF NOT EXISTS community_credit_window_updated_at
    ON community_credit_window (updated_at)`)
}

export function validContribution(entry: Contribution) {
  return (
    !!entry &&
    !Array.isArray(entry) &&
    validContributor(entry.id) &&
    Number.isSafeInteger(entry.tested) &&
    entry.tested > 0
  )
}

export function validCredits(batch: unknown): batch is Contribution[] {
  if (!Array.isArray(batch) || batch.length > MAX_PENDING_CREDITS) return false
  for (const entry of batch) if (!validContribution(entry)) return false
  return true
}

export function restoreHistory(saved: SpeedSample[], now = Date.now()) {
  const history: SpeedSample[] = []
  if (!Array.isArray(saved)) return history
  for (const row of saved.slice(-60)) {
    if (
      !row ||
      !validTime(row.at, now) ||
      row.at <= (history.at(-1)?.at ?? -1) ||
      !Number.isSafeInteger(row.rate) ||
      row.rate < 0 ||
      row.rate > MAX_PUBLIC_RATE
    )
      continue
    history.push({ at: row.at, rate: row.rate })
  }
  return history
}

export function restoreDiscovery(
  raw: Discovery,
  now: number
): Discovery | undefined {
  if (!validTitle(raw?.title)) return
  const foundAt = safeFoundAt(raw.foundAt, now)
  const summary = restoreSummary(raw.summary, now)
  if (!summary?.seeds.length) return
  for (const [i, seed] of summary.seeds.entries())
    if (raw.summary.seeds[i]?.foundAt === undefined) seed.foundAt = foundAt
  return { title: raw.title.normalize('NFC').trim(), summary, foundAt }
}

export function readArchive(rows: { id: number; discovery: string }[]) {
  const finds: Discovery[] = []
  const now = Date.now()
  for (const { id, discovery } of rows) {
    if (!Number.isSafeInteger(id) || id <= 0) continue
    try {
      const clean = restoreDiscovery(JSON.parse(discovery), now)
      if (clean) finds.push({ ...clean, id })
    } catch {
      // An unreadable old entry must not block the rest of the page.
    }
  }
  return finds
}
