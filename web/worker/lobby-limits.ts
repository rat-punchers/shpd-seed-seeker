import { validTime } from '../scripts/cluster/activity-snapshot'
import { validClientHash } from '../scripts/cluster/hub-state'

export const BOARD_POSTS_PER_MIN = 2
export const BOARD_POST_WINDOW_MS = 60_000
export const MAX_POST_BUCKETS = 512

const TOKEN_SCALE = 1_000
const MAX_TOKENS = BOARD_POSTS_PER_MIN * TOKEN_SCALE

/** Persisted per-IP token bucket state: `[updatedAtMs, scaledTokens]`. */
export type StoredPostBuckets = Record<string, [number, number]>

/**
 * Persisted token bucket limiting public board posts (new listings or title
 * renames) to 2 per minute per IP. Surviving hibernation prevents an attacker
 * from cycling list/unlist/relist to flood the board or burn DO writes.
 */
export class PostRateLimiter {
  private readonly buckets = new Map<
    string,
    { updatedAt: number; tokens: number }
  >()

  private currentTokens(
    entry: { updatedAt: number; tokens: number } | undefined,
    now: number
  ): number {
    if (!entry) return MAX_TOKENS
    const elapsed = Math.max(0, now - entry.updatedAt)
    const refilled = (elapsed / BOARD_POST_WINDOW_MS) * MAX_TOKENS
    return Math.min(MAX_TOKENS, entry.tokens + refilled)
  }

  consume(
    ownerHash: string,
    now: number
  ): { ok: true } | { ok: false; retryAfterSec: number } {
    const prev = this.buckets.get(ownerHash)
    const available = this.currentTokens(prev, now)
    if (available < TOKEN_SCALE) {
      const missing = TOKEN_SCALE - available
      const retryMs = (missing / MAX_TOKENS) * BOARD_POST_WINDOW_MS
      return {
        ok: false,
        retryAfterSec: Math.max(1, Math.ceil(retryMs / 1000)),
      }
    }
    if (!prev && this.buckets.size >= MAX_POST_BUCKETS) {
      this.prune(now)
      if (this.buckets.size >= MAX_POST_BUCKETS) {
        const oldest = this.buckets.keys().next().value
        if (oldest !== undefined) this.buckets.delete(oldest)
      }
    }
    // Refresh insertion order so eviction targets the stalest buckets first.
    this.buckets.delete(ownerHash)
    this.buckets.set(ownerHash, {
      updatedAt: now,
      tokens: Math.floor(available - TOKEN_SCALE),
    })
    return { ok: true }
  }

  prune(now: number): boolean {
    let changed = false
    for (const [key, entry] of this.buckets) {
      if (this.currentTokens(entry, now) >= MAX_TOKENS) {
        this.buckets.delete(key)
        changed = true
      }
    }
    return changed
  }

  restore(raw: StoredPostBuckets | undefined, now: number) {
    this.buckets.clear()
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return
    for (const [key, pair] of Object.entries(raw)) {
      if (this.buckets.size >= MAX_POST_BUCKETS) break
      if (!validClientHash(key) || !Array.isArray(pair) || pair.length !== 2)
        continue
      const [updatedAt, tokens] = pair
      if (
        !validTime(updatedAt, now) ||
        !Number.isSafeInteger(tokens) ||
        tokens < 0 ||
        tokens >= MAX_TOKENS
      )
        continue
      const entry = { updatedAt, tokens }
      if (this.currentTokens(entry, now) >= MAX_TOKENS) continue
      this.buckets.set(key, entry)
    }
  }

  export(now: number): StoredPostBuckets | undefined {
    this.prune(now)
    if (this.buckets.size === 0) return undefined
    const out: StoredPostBuckets = {}
    for (const [key, { updatedAt, tokens }] of this.buckets)
      out[key] = [updatedAt, tokens]
    return out
  }
}
