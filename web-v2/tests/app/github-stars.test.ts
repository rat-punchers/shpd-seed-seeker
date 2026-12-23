import { afterEach, describe, expect, it } from 'bun:test'
import {
  type FetchFn,
  formatStarCount,
  githubStarLabel,
  loadGitHubStars,
  readCachedStarCount,
  resetGitHubStarsCache,
  STAR_CACHE_TTL_MS,
  STAR_ERROR_TTL_MS,
} from '../../src/app/github-stars'
import { CONFIG } from '../../src/config'

const KEY = CONFIG.storageKeys.githubStars
const URL = CONFIG.links.githubApi

function jsonResponse(
  body: unknown,
  init: ResponseInit = { status: 200 }
): Response {
  return new Response(JSON.stringify(body), {
    ...init,
    headers: { 'content-type': 'application/json', ...init.headers },
  })
}

afterEach(() => {
  localStorage.clear()
  resetGitHubStarsCache()
})

describe('formatStarCount', () => {
  it('shows exact counts below 1,000 and compact lowercase counts at 1,000+', () => {
    expect(formatStarCount(1)).toBe('1')
    expect(formatStarCount(20)).toBe('20')
    expect(formatStarCount(999)).toBe('999')
    expect(formatStarCount(1_000)).toBe('1k')
    expect(formatStarCount(1_234)).toBe('1.2k')
    expect(formatStarCount(12_500)).toBe('12.5k')
    expect(formatStarCount(1_234_567)).toBe('1.2m')
  })
})

describe('githubStarLabel', () => {
  it('formats singular, plural and unavailable labels cleanly', () => {
    expect(githubStarLabel(null)).toBe('Star Seed Seeker on GitHub')
    expect(githubStarLabel(1)).toBe('Star Seed Seeker on GitHub (1 star)')
    expect(githubStarLabel(20)).toBe('Star Seed Seeker on GitHub (20 stars)')
    expect(githubStarLabel(1_234)).toBe(
      'Star Seed Seeker on GitHub (1,234 stars)'
    )
  })
})

describe('loadGitHubStars', () => {
  it('fetches stargazers_count, caches it and skips fresh re-fetches', async () => {
    let calls = 0
    let clock = 1_700_000_000_000
    const fetchStub: FetchFn = async (input, init) => {
      calls++
      expect(String(input)).toBe(URL)
      expect(new Headers(init?.headers).get('accept')).toBe(
        'application/vnd.github+json'
      )
      return jsonResponse({ stargazers_count: 42 })
    }

    expect(await loadGitHubStars({ fetch: fetchStub, now: () => clock })).toBe(
      42
    )
    expect(calls).toBe(1)
    expect(readCachedStarCount()).toBe(42)

    clock += STAR_CACHE_TTL_MS - 1
    expect(await loadGitHubStars({ fetch: fetchStub, now: () => clock })).toBe(
      42
    )
    expect(calls).toBe(1)

    clock += 2
    const updatedFetch: FetchFn = async () => {
      calls++
      return jsonResponse({ stargazers_count: 49 })
    }
    expect(
      await loadGitHubStars({ fetch: updatedFetch, now: () => clock })
    ).toBe(49)
    expect(calls).toBe(2)
  })

  it('deduplicates concurrent default fetches', async () => {
    const originalFetch = globalThis.fetch
    let calls = 0
    globalThis.fetch = Object.assign(
      async () => {
        calls++
        await Promise.resolve()
        return jsonResponse({ stargazers_count: 27 })
      },
      { preconnect: originalFetch.preconnect }
    )
    try {
      const [first, second] = await Promise.all([
        loadGitHubStars(),
        loadGitHubStars(),
      ])
      expect(first).toBe(27)
      expect(second).toBe(27)
      expect(calls).toBe(1)
    } finally {
      globalThis.fetch = originalFetch
    }
  })

  it('keeps a stale cached count and backs off when a refresh fails', async () => {
    let clock = 1_700_000_000_000
    localStorage.setItem(
      KEY,
      JSON.stringify({ count: 31, expiresAt: clock - 1_000 })
    )
    let calls = 0
    const failingFetch: FetchFn = async () => {
      calls++
      return new Response('rate limited', {
        status: 403,
        headers: {
          'x-ratelimit-reset': String(Math.floor((clock + 20 * 60_000) / 1000)),
        },
      })
    }

    expect(
      await loadGitHubStars({ fetch: failingFetch, now: () => clock })
    ).toBe(31)
    expect(calls).toBe(1)

    // Still inside the rate-limit backoff window: no second request.
    clock += 15 * 60_000
    expect(
      await loadGitHubStars({ fetch: failingFetch, now: () => clock })
    ).toBe(31)
    expect(calls).toBe(1)
  })

  it('backs off cleanly on network errors or invalid payloads with no prior cache', async () => {
    let clock = 1_700_000_000_000
    let calls = 0
    const brokenFetch: FetchFn = async () => {
      calls++
      throw new TypeError('offline')
    }

    expect(
      await loadGitHubStars({ fetch: brokenFetch, now: () => clock })
    ).toBeNull()
    expect(calls).toBe(1)

    clock += STAR_ERROR_TTL_MS - 1_000
    expect(
      await loadGitHubStars({ fetch: brokenFetch, now: () => clock })
    ).toBeNull()
    expect(calls).toBe(1)

    clock += 2_000
    const zeroFetch: FetchFn = async () => {
      calls++
      return jsonResponse({ stargazers_count: 0 })
    }
    expect(
      await loadGitHubStars({ fetch: zeroFetch, now: () => clock })
    ).toBeNull()
    expect(calls).toBe(2)
  })

  it('discards corrupt storage and far-future clock-skewed entries', async () => {
    const clock = 1_700_000_000_000
    localStorage.setItem(KEY, '{not-json')
    expect(readCachedStarCount()).toBeNull()

    localStorage.setItem(
      KEY,
      JSON.stringify({ count: 12, expiresAt: clock + STAR_CACHE_TTL_MS * 10 })
    )
    let calls = 0
    const fetchStub: FetchFn = async () => {
      calls++
      return jsonResponse({ stargazers_count: 55 })
    }

    expect(await loadGitHubStars({ fetch: fetchStub, now: () => clock })).toBe(
      55
    )
    expect(calls).toBe(1)
  })

  it('falls back to in-memory caching when storage throws', async () => {
    const originalFetch = globalThis.fetch
    const originalStorage = window.localStorage
    const blockedStorage = {
      getItem() {
        throw new DOMException('blocked', 'SecurityError')
      },
      setItem() {
        throw new DOMException('blocked', 'SecurityError')
      },
    } as unknown as Storage

    Object.defineProperty(window, 'localStorage', {
      configurable: true,
      value: blockedStorage,
    })
    let calls = 0
    globalThis.fetch = Object.assign(
      async () => {
        calls++
        return jsonResponse({ stargazers_count: 88 })
      },
      { preconnect: originalFetch.preconnect }
    )

    try {
      expect(await loadGitHubStars()).toBe(88)
      expect(readCachedStarCount()).toBe(88)
      expect(await loadGitHubStars()).toBe(88)
      expect(calls).toBe(1)
    } finally {
      globalThis.fetch = originalFetch
      Object.defineProperty(window, 'localStorage', {
        configurable: true,
        value: originalStorage,
      })
    }
  })
})
