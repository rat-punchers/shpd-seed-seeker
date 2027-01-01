import { TOTAL_SEEDS } from '../search/traversal'
import { count, isRecord } from './client-frames'
import {
  type CommunitySnapshot,
  HOUR,
  MAX_GUILD_HELPERS,
  MAX_PUBLIC_RATE,
  MAX_SAMPLES,
  type SearchSummary,
} from './community'
import type { PoolStatusSnapshot } from './pool-protocol'
import {
  MAX_WORKERS,
  validLabel,
  validRoom,
  validTitle,
  validToken,
} from './protocol'
import {
  isKnownChallengeId,
  isKnownItemId,
  isKnownTrinketId,
} from './query-catalog'

// Include both endpoints of the one-minute series.
export const HISTORY_LIMIT = HOUR / 60_000 + 1
export const ARCHIVE_LIMIT = 5_000

export function validTimestamp(value: unknown): value is number {
  return (
    typeof value === 'number' &&
    Number.isFinite(value) &&
    Math.abs(value) <= 8.64e15
  )
}

function check(ok: unknown): asserts ok {
  if (!ok) throw new Error('Invalid community snapshot')
}

function rows(value: unknown, max: number): Record<string, unknown>[] {
  check(Array.isArray(value) && value.length <= max && value.every(isRecord))
  return value
}

function summary(raw: unknown): SearchSummary {
  check(isRecord(raw))
  const {
    run,
    target,
    item,
    depth,
    challenges,
    tested,
    rate,
    matches,
    guild,
    probability,
    phase,
  } = raw
  check(
    typeof run === 'string' &&
      /^[a-f0-9]{36}$/.test(run) &&
      validLabel(target, 110) &&
      (item === undefined || isKnownItemId(item)) &&
      (depth === undefined || (count(depth, 26) && depth > 0)) &&
      Array.isArray(challenges) &&
      challenges.length <= 9 &&
      challenges.every(isKnownChallengeId) &&
      count(tested, TOTAL_SEEDS) &&
      count(rate, MAX_PUBLIC_RATE) &&
      count(matches, tested) &&
      (guild === undefined || count(guild, MAX_GUILD_HELPERS)) &&
      (probability === undefined ||
        (typeof probability === 'number' &&
          probability > 0 &&
          probability <= 1)) &&
      (phase === 'searching' || phase === 'paused' || phase === 'completed')
  )
  const seeds = rows(raw.seeds, Math.min(MAX_SAMPLES, matches)).map(
    ({ code, trinket, foundAt }) => {
      check(
        typeof code === 'string' &&
          /^[A-Z]{3}-[A-Z]{3}-[A-Z]{3}$/.test(code) &&
          (trinket === undefined || isKnownTrinketId(trinket)) &&
          (foundAt === undefined || validTimestamp(foundAt))
      )
      return { code, trinket, foundAt }
    }
  )
  return {
    run,
    target: target.normalize('NFC').trim(),
    item,
    depth,
    challenges,
    tested,
    rate,
    matches,
    guild,
    probability,
    seeds,
    phase,
  }
}

function parsePoolStatus(raw: unknown): PoolStatusSnapshot | undefined {
  if (!isRecord(raw) || !count(raw.volunteers)) return undefined
  const activeHelpers = count(raw.activeHelpers) ? raw.activeHelpers : 0
  const searches = count(raw.searches) ? raw.searches : 0
  const rate = count(raw.rate, MAX_PUBLIC_RATE) ? raw.rate : 0
  const packetMs =
    count(raw.packetMs) && raw.packetMs > 0 ? raw.packetMs : 60_000
  return {
    volunteers: raw.volunteers,
    activeHelpers,
    searches,
    rate,
    packetMs,
  }
}

/** Keep only fields the UI uses. Older lobbies only returned searches. */
export function parseCommunitySnapshot(raw: unknown): CommunitySnapshot {
  check(isRecord(raw))
  const {
    before,
    shpdVersion,
    finds = [],
    leaders = [],
    history = [],
    pool,
    now = Date.now(),
  } = raw
  check(
    validTimestamp(now) &&
      (before === undefined || (count(before) && before > 0)) &&
      (shpdVersion === undefined || validTitle(shpdVersion)) &&
      Array.isArray(history)
  )
  const parsedPool = parsePoolStatus(pool)
  return {
    now,
    before,
    shpdVersion: shpdVersion?.trim(),
    ...(parsedPool ? { pool: parsedPool } : {}),
    searches: rows(raw.searches, 100).map((row) => {
      const {
        room,
        joinToken,
        title,
        helpers,
        searching,
        updatedAt = now,
      } = row
      check(
        validRoom(room) &&
          typeof joinToken === 'string' &&
          validToken(joinToken) &&
          validTitle(title) &&
          count(helpers, MAX_WORKERS) &&
          typeof searching === 'boolean' &&
          validTimestamp(updatedAt)
      )
      return {
        room,
        joinToken,
        title: title.normalize('NFC').trim(),
        helpers,
        searching,
        updatedAt,
        summary: row.summary === undefined ? undefined : summary(row.summary),
      }
    }),
    finds: rows(finds, 30).map((row) => {
      const { id, title, foundAt } = row
      check(
        (id === undefined || (count(id) && id > 0)) &&
          validTitle(title) &&
          validTimestamp(foundAt)
      )
      return {
        id,
        title: title.normalize('NFC').trim(),
        foundAt,
        summary: summary(row.summary),
      }
    }),
    leaders: rows(leaders, 50).map(({ id, tested }) => {
      check(
        typeof id === 'string' && /^[a-f0-9]{16}$/.test(id) && count(tested)
      )
      return { id, tested }
    }),
    history: rows(history.slice(-HISTORY_LIMIT), HISTORY_LIMIT).map(
      ({ at, rate }) => {
        check(validTimestamp(at) && count(rate, MAX_PUBLIC_RATE))
        return { at, rate }
      }
    ),
  }
}
