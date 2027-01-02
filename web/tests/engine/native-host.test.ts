import { afterEach, describe, expect, it } from 'bun:test'
import { CONFIG } from '../../src/config'
import {
  $nativeHost,
  consumeNativeHostTokenHash,
  initNativeHost,
  isNativeHost,
  nativeApi,
  nativeApiBytes,
  nativeHostWorkers,
  setNativeHostForTest,
} from '../../src/engine/native-host'
import { formatSeedInput, isValidDailyDate } from '../../src/engine/seed-format'
import type { ParsedSeed, QueryDocument } from '../../src/engine/types'
import {
  initialCoordinatorState,
  settleRun,
} from '../../src/features/search/coordinator-state'
import { $gpuStatus } from '../../src/features/search/gpu'
import { resetGpu } from '../../src/features/search/gpu-control'
import {
  buildNativeStartPayload,
  cancelNativeSearch,
  getNativeResumeHint,
  hydrateNativeSearch,
  mapNativeSearchState,
  resetNativeCoordinatorForTest,
  startNativeSearch,
} from '../../src/features/search/native-coordinator'
import { canResume } from '../../src/features/search/refine'
import { clearResults, searchStore } from '../../src/features/search/store'
import { resetResultsTabs } from '../../src/features/search/tabs'

const TOKEN = '0123456789abcdef0123456789abcdef'
const TOKEN_KEY = `${CONFIG.storagePrefix}native-host-token`
const ORIGIN = 'http://127.0.0.1:46003/'
const realFetch = globalThis.fetch
const q = (max_depth: number): QueryDocument => ({
  max_depth,
  requirements: [],
})
const [QUERY, REFINED] = [q(4), q(9)]
const GPU = {
  state: 'ready' as const,
  reason: null,
  deviceName: 'RTX',
  backend: 'vk',
}
const INFO = {
  name: 'box',
  workers: 12,
  arch: 'x86_64',
  os: 'linux',
  game: '3.0.0',
  gpuMode: 'auto' as const,
  gpuBuilt: true,
  gpuLockedOff: false,
  gpu: GPU,
}
const seed = (n: number): ParsedSeed => ({ code: `AAA-AAA-AA${n}`, value: n })
const res = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status })
const flush = () => new Promise((r) => setTimeout(r, 0))
const bodyJson = (c?: { init?: RequestInit }) =>
  JSON.parse(String(c?.init?.body))

function mockFetch(fn: (url: string) => Response | Promise<Response>) {
  const calls: { url: string; init?: RequestInit }[] = []
  globalThis.fetch = (async (
    input: string | URL | Request,
    init?: RequestInit
  ) => {
    const url = typeof input === 'string' ? input : `${input}`
    calls.push({ url, init })
    return fn(url)
  }) as typeof fetch
  return calls
}

function setMeta(on: boolean) {
  document.querySelector('meta[name="seed-native-host"]')?.remove()
  if (!on) return
  const meta = document.createElement('meta')
  meta.name = 'seed-native-host'
  document.head.appendChild(meta)
}

afterEach(() => {
  globalThis.fetch = realFetch
  resetNativeCoordinatorForTest()
  resetResultsTabs()
  setNativeHostForTest(undefined)
  resetGpu()
  setMeta(false)
  sessionStorage.removeItem(TOKEN_KEY)
})

describe('seed-format', () => {
  it('formats seed codes and daily dates like seed.rs', () => {
    const cases =
      '= ab=AB abcd=ABC-D abc-def-ghi=ABC-DEF-GHI a1b2c3d4e5f6g7h8i9j=ABC-DEF-GHI ---xyz123=XYZ äbc\u0131def=BCD-EF 2026=2026 20260=2026-0 20260401=2026-04-01 2026/04/01extra99=2026-04-01'
    for (const entry of cases.split(' ')) {
      const [raw, want] = entry.split('=')
      expect(formatSeedInput(raw ?? '')).toBe(want ?? '')
    }
  })

  it('validates daily dates, leap years, and year bounds', () => {
    const ok = '1970-01-01 2000-02-29 2024-02-29 2026-04-30 9999-12-31'
    const bad =
      '1969-12-31 10000-01-01 2100-02-29 2025-02-29 2026-02-30 2026-04-31 2026-00-10 2026-13-01 2026-01-00 ABC-DEF-GHI'
    for (const v of ok.split(' ')) expect(isValidDailyDate(v)).toBe(true)
    for (const v of bad.split(' ')) expect(isValidDailyDate(v)).toBe(false)
  })
})

describe('native-host', () => {
  it('detects meta tag, strips hash token, persists it, and loads info', async () => {
    expect(isNativeHost()).toBe(false)
    setMeta(true)
    expect(isNativeHost()).toBe(true)
    const calls = mockFetch(() => res(INFO))
    const url = new URL(`${ORIGIN}#${TOKEN}`)
    expect(await initNativeHost(url)).toBe(true)
    expect([
      url.hash,
      sessionStorage.getItem(TOKEN_KEY),
      nativeHostWorkers(),
    ]).toEqual(['', TOKEN, 12])
    expect($nativeHost.state).toEqual({
      enabled: true,
      status: 'ready',
      info: INFO,
    })
    expect(calls[0]?.url).toBe('/api/info')
    expect(calls[0]?.init).toMatchObject({
      cache: 'no-store',
      headers: { Authorization: `Bearer ${TOKEN}` },
    })
  })

  it('handles missing token, bodies, bytes, 401, and network errors', async () => {
    setMeta(true)
    expect(await initNativeHost(new URL(ORIGIN))).toBe(false)
    expect($nativeHost.state.status).toBe('unauthorized')
    const hashUrl = new URL(`${ORIGIN}#${TOKEN}`)
    expect([
      consumeNativeHostTokenHash(new URL(`${ORIGIN}#not-a-token`)),
      consumeNativeHostTokenHash(hashUrl),
      hashUrl.hash,
    ]).toEqual([undefined, TOKEN, ''])

    setNativeHostForTest(true, TOKEN)
    const calls = mockFetch((u) => {
      const map: Record<string, Response> = {
        '/api/raw': res('ok'),
        '/api/obj': res({ ok: true }),
        '/api/bin': new Response(new Uint8Array([1, 2, 3])),
      }
      return map[u] ?? new Response('denied', { status: 401 })
    })
    expect(await nativeApi<string>('raw', 'plain-text')).toBe('ok')
    expect(await nativeApi<{ ok: boolean }>('obj', { a: 1 })).toEqual({
      ok: true,
    })
    expect([...new Uint8Array(await nativeApiBytes('/api/bin'))]).toEqual([
      1, 2, 3,
    ])
    expect(calls.map((c) => c.init?.body ?? c.init?.method)).toEqual([
      'plain-text',
      '{"a":1}',
      'GET',
    ])
    await expect(nativeApi('secret')).rejects.toThrow('seed-seeker serve')
    expect([
      sessionStorage.getItem(TOKEN_KEY),
      $nativeHost.state.status,
    ]).toEqual([null, 'unauthorized'])
    sessionStorage.setItem(TOKEN_KEY, TOKEN)
    mockFetch(() => Promise.reject(new Error('offline')))
    expect([
      await initNativeHost(new URL(ORIGIN)),
      $nativeHost.state.status,
    ]).toEqual([false, 'unreachable'])
  })
})

describe('native-coordinator', () => {
  it('maps states and builds fresh, resume, and refine payloads', () => {
    const map =
      'Searching:running Stopping:stopping Complete:completed Stopped:cancelled Failed:failed Unknown:failed'
    for (const pair of map.split(' ')) {
      const [srv, web] = pair.split(':')
      expect(String(mapNativeSearchState(srv ?? ''))).toBe(web ?? '')
    }
    expect(
      buildNativeStartPayload(QUERY, 8, 0.25, initialCoordinatorState())
    ).toEqual({
      query: QUERY,
      workers: 8,
      probability: 0.25,
    })
    const matches = [seed(1), seed(2)]
    const prev = settleRun({
      ...initialCoordinatorState(1000),
      sessionId: 7,
      state: 'cancelled',
      query: QUERY,
      queryJson: JSON.stringify(QUERY),
      tested: 500.4,
      elapsed: 1234.6,
      matches,
    })
    expect(buildNativeStartPayload(QUERY, 6, 0.1, prev, [500, 900])).toEqual({
      query: QUERY,
      workers: 6,
      probability: 0.1,
      resumeFrom: 500,
      scanLen: 900,
      retained: matches,
      baseQuery: QUERY,
      initialTested: 500,
      initialElapsedMs: 1235,
    })
    expect(buildNativeStartPayload(REFINED, 6, null, prev, [500, 900])).toEqual(
      {
        query: REFINED,
        workers: 6,
        probability: null,
        retained: matches,
        baseQuery: QUERY,
      }
    )
  })

  it('hydrates, appends incremental results, tracks resume hints, stops, and clears', async () => {
    setNativeHostForTest(true, TOKEN)
    let polls = 0
    const snap = (
      state: string,
      tested: number,
      results: ParsedSeed[],
      incremental: boolean
    ) => ({
      sessionId: 3,
      state,
      query: QUERY,
      tested,
      rate: state === 'Searching' ? 250 : 0,
      elapsedMs: 400,
      results,
      incremental,
      resultCount: incremental ? 2 : results.length,
      resumeHint: [tested, 1000 - tested] as [number, number],
      gpuDetail: { ...GPU, state: 'active' },
    })
    const s1 = snap('Searching', 100, [seed(1)], false)
    const s2 = snap('Searching', 250, [seed(2)], true)
    const calls = mockFetch((u) => {
      if (u === '/api/status') return res(++polls === 1 ? s1 : s2)
      if (u === '/api/stop')
        return res(snap('Stopped', 250, [seed(1), seed(2)], false))
      if (u === '/api/start')
        return new Response('Stop helping before searching.', { status: 409 })
      return res(null)
    })

    const stop = hydrateNativeSearch()
    await flush()
    expect(searchStore.state).toMatchObject({
      sessionId: 3,
      matches: [seed(1)],
    })
    expect($gpuStatus.get()).toMatchObject({ sessionId: 3, state: 'active' })
    expect(getNativeResumeHint(3)).toEqual([100, 900])
    document.dispatchEvent(new Event('visibilitychange'))
    await flush()
    const status2 = calls.find((c, i) => c.url === '/api/status' && i > 0)
    expect(bodyJson(status2)).toEqual({ sessionId: 3, after: 1 })
    expect(searchStore.state.matches).toEqual([seed(1), seed(2)])
    await cancelNativeSearch()
    expect(searchStore.state.state).toBe('cancelled')
    expect(canResume(searchStore.state)).toBe(true)
    await startNativeSearch(1, QUERY, 4, null, searchStore.state)
    expect(bodyJson(calls.find((c) => c.url === '/api/start'))).toMatchObject({
      resumeFrom: 250,
      scanLen: 750,
      initialTested: 250,
    })
    expect(searchStore.state).toMatchObject({
      state: 'cancelled',
      error: 'Stop helping before searching.',
    })
    clearResults()
    await flush()
    expect(calls.some((c) => c.url === '/api/clear')).toBe(true)
    stop()
  })
})
