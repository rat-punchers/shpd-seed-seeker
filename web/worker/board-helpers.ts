import { digest } from '../scripts/cluster/hub-state'
import {
  type Discovery,
  MAX_PUBLIC_RATE,
  type SearchSummary,
  type SpeedSample,
} from '../src/features/environments/community'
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
    const foundAt = raw?.seeds[i]?.foundAt
    seed.foundAt =
      typeof foundAt === 'number' && Number.isSafeInteger(foundAt)
        ? Math.min(now, foundAt)
        : now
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
