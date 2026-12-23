import { useEffect, useState } from 'react'
import { CONFIG } from '../config'

/** Matches Tailwind's `lg` breakpoint, where the header shows the star label. */
export const DESKTOP_HEADER_MEDIA = '(min-width: 64rem)'

/** Re-check GitHub at most once an hour to stay within unauthenticated limits. */
export const STAR_CACHE_TTL_MS = 60 * 60 * 1000

/** Back off after an error or offline load before trying again. */
export const STAR_ERROR_TTL_MS = 10 * 60 * 1000

interface StarCache {
  count: number | null
  expiresAt: number
}

export type FetchFn = (
  input: string | URL | Request,
  init?: RequestInit
) => Promise<Response>

export interface LoadStarsOptions {
  fetch?: FetchFn
  storage?: Storage | null
  key?: string
  url?: string
  now?: () => number
}

const COMPACT_STARS = new Intl.NumberFormat('en-US', {
  notation: 'compact',
  maximumFractionDigits: 1,
})

const EXACT_STARS = new Intl.NumberFormat('en-US')

let memoryCache: StarCache | null = null
let inflight: Promise<number | null> | null = null

function parseStarCount(value: unknown): number | null {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value <= 0)
    return null
  return value
}

function parseCache(raw: string): StarCache | null {
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null) return null
    const { count, expiresAt } = parsed as Record<string, unknown>
    if (typeof expiresAt !== 'number' || !Number.isFinite(expiresAt))
      return null
    const validCount = count === null ? null : parseStarCount(count)
    if (count !== null && validCount === null) return null
    return { count: validCount, expiresAt }
  } catch {
    return null
  }
}

function defaultStorage(): Storage | null {
  try {
    return window.localStorage
  } catch {
    return null
  }
}

function readCache(
  storage: Storage | null,
  key: string,
  useMemoryFallback: boolean
): StarCache | null {
  if (storage) {
    try {
      const raw = storage.getItem(key)
      if (raw) return parseCache(raw)
      return useMemoryFallback ? memoryCache : null
    } catch {
      // Storage blocked; fall through to in-memory cache when using defaults.
    }
  }
  return useMemoryFallback ? memoryCache : null
}

function writeCache(
  storage: Storage | null,
  key: string,
  entry: StarCache,
  useMemoryFallback: boolean
): void {
  if (storage) {
    try {
      storage.setItem(key, JSON.stringify(entry))
      if (useMemoryFallback) memoryCache = null
      return
    } catch {
      // Storage disabled or full; fall through to the in-memory fallback.
    }
  }
  if (useMemoryFallback) memoryCache = entry
}

function isFresh(entry: StarCache, now: number): boolean {
  return now < entry.expiresAt && entry.expiresAt - now <= STAR_CACHE_TTL_MS
}

function retryAfterMs(response: Response, now: number): number {
  if (response.status === 403 || response.status === 429) {
    const reset = Number(response.headers.get('x-ratelimit-reset'))
    if (Number.isFinite(reset) && reset > 0) {
      const wait = reset * 1000 - now
      if (wait > 0) return Math.min(wait, STAR_CACHE_TTL_MS)
    }
  }
  return STAR_ERROR_TTL_MS
}

/** Short label for the desktop header badge: `20`, `999`, `1k`, `1.2k`. */
export function formatStarCount(count: number): string {
  if (count < 1_000) return String(count)
  return COMPACT_STARS.format(count).toLowerCase()
}

/** Accessible label and tooltip for the header's GitHub star link. */
export function githubStarLabel(count: number | null): string {
  if (count === null) return 'Star Seed Seeker on GitHub'
  const unit = count === 1 ? 'star' : 'stars'
  return `Star Seed Seeker on GitHub (${EXACT_STARS.format(count)} ${unit})`
}

/** Reads the last known star count without starting a network request. */
export function readCachedStarCount(
  storage: Storage | null = defaultStorage(),
  key = CONFIG.storageKeys.githubStars
): number | null {
  return (
    readCache(storage, key, key === CONFIG.storageKeys.githubStars)?.count ??
    null
  )
}

/**
 * Loads the repository star count from cache or the GitHub REST API.
 * Keeps a stale cached count if a refresh fails and backs off on errors.
 */
export async function loadGitHubStars(
  options: LoadStarsOptions = {}
): Promise<number | null> {
  const custom =
    options.fetch !== undefined ||
    options.storage !== undefined ||
    options.key !== undefined ||
    options.url !== undefined ||
    options.now !== undefined
  const fetchFn = options.fetch ?? globalThis.fetch
  const storage =
    options.storage === undefined ? defaultStorage() : options.storage
  const key = options.key ?? CONFIG.storageKeys.githubStars
  const url = options.url ?? CONFIG.links.githubApi
  const now = options.now ?? Date.now

  const cached = readCache(storage, key, !custom)
  const startedAt = now()
  if (cached && isFresh(cached, startedAt)) return cached.count
  if (typeof fetchFn !== 'function') return cached?.count ?? null
  if (!custom && inflight) return inflight

  const request = (async () => {
    const fallback = cached?.count ?? null
    try {
      const response = await fetchFn(url, {
        headers: { Accept: 'application/vnd.github+json' },
      })
      const finishedAt = now()
      if (!response.ok) {
        writeCache(
          storage,
          key,
          {
            count: fallback,
            expiresAt: finishedAt + retryAfterMs(response, finishedAt),
          },
          !custom
        )
        return fallback
      }
      const data: unknown = await response.json()
      const count =
        typeof data === 'object' && data !== null
          ? parseStarCount((data as Record<string, unknown>).stargazers_count)
          : null
      if (count === null) {
        writeCache(
          storage,
          key,
          { count: fallback, expiresAt: finishedAt + STAR_ERROR_TTL_MS },
          !custom
        )
        return fallback
      }
      writeCache(
        storage,
        key,
        { count, expiresAt: finishedAt + STAR_CACHE_TTL_MS },
        !custom
      )
      return count
    } catch {
      writeCache(
        storage,
        key,
        { count: fallback, expiresAt: now() + STAR_ERROR_TTL_MS },
        !custom
      )
      return fallback
    } finally {
      if (!custom) inflight = null
    }
  })()

  if (!custom) inflight = request
  return request
}

/** Clears in-memory state between unit tests. */
export function resetGitHubStarsCache(): void {
  memoryCache = null
  inflight = null
}

/** Fetches and returns the star count only while `enabled` is true. */
export function useGitHubStars(enabled: boolean): number | null {
  const [stars, setStars] = useState<number | null>(() =>
    enabled ? readCachedStarCount() : null
  )

  useEffect(() => {
    if (!enabled) return
    const cached = readCachedStarCount()
    if (cached !== null) setStars(cached)
    let active = true
    void loadGitHubStars().then((count) => {
      if (active && count !== null) setStars(count)
    })
    return () => {
      active = false
    }
  }, [enabled])

  return enabled ? stars : null
}
