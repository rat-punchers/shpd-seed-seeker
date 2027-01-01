import {
  createHash,
  createHmac,
  randomBytes,
  timingSafeEqual,
} from 'node:crypto'
import { SHPD_VERSION } from '../src/engine/constants'
import { LOBBY_PATH } from '../src/features/environments/protocol'
import type { WorkerEnv } from './types'

export interface WorkerExecutionContext {
  waitUntil(promise: Promise<unknown>): void
}

const RATE_WINDOW_MS = 60_000
export const MAX_RATE_BUCKETS = 4_096
const MAX_IN_FLIGHT_GETS = 64
const ROOM_NONCE_BYTES = 12
const ROOM_TAG_BYTES = 6
const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]', 'test'])
// Pool attachments accept only 16-digit hexadecimal client hashes.
const MISSING_IP_HASH = '0000000000000000'

const rateBuckets = new Map<string, { count: number; resetAt: number }>()
const inFlightGets = new Map<
  string,
  Promise<{
    status: number
    headers: Array<[string, string]>
    body: ArrayBuffer
  }>
>()

/** Every isolate must hash an IP the same way, or per-IP limits inside the
 * Durable Objects split by isolate. Without `POW_SECRET` the salt is public. */
function ipHashSecret(env: WorkerEnv, url: URL): string {
  return hasStrongPowSecret(env)
    ? env.POW_SECRET
    : `shpd-seed-seeker-v2:fallback:${url.hostname}`
}

const roomTag = (secret: string, nonce: Uint8Array) =>
  createHmac('sha256', secret)
    .update('room-id:')
    .update(nonce)
    .digest()
    .subarray(0, ROOM_TAG_BYTES)

export function mintRoomId(env: WorkerEnv): string {
  const nonce = randomBytes(ROOM_NONCE_BYTES)
  const tag = hasStrongPowSecret(env)
    ? roomTag(env.POW_SECRET, nonce)
    : randomBytes(ROOM_TAG_BYTES)
  return Buffer.concat([nonce, tag]).toString('base64url')
}

/** Rejects made-up room IDs without waking a Durable Object. Only a real
 * secret makes a tag unforgeable, so without one every room is let through.
 * Setting or changing the secret therefore ends the rooms open at that time. */
export function hasValidRoomTag(room: string, env: WorkerEnv): boolean {
  if (!hasStrongPowSecret(env)) return true
  const raw = Buffer.from(room, 'base64url')
  if (raw.length !== ROOM_NONCE_BYTES + ROOM_TAG_BYTES) return false
  return timingSafeEqual(
    raw.subarray(ROOM_NONCE_BYTES),
    roomTag(env.POW_SECRET, raw.subarray(0, ROOM_NONCE_BYTES))
  )
}

export function resetRateLimiter() {
  rateBuckets.clear()
}

export function rateBucketCount() {
  return rateBuckets.size
}

function parseIpv4(raw: string): number[] | null {
  const parts = raw.split('.')
  if (parts.length !== 4) return null
  const out: number[] = []
  for (const p of parts) {
    if (!/^\d{1,3}$/.test(p)) return null
    const n = Number(p)
    if (n < 0 || n > 255) return null
    out.push(n)
  }
  return out
}

function expandIpv6(raw: string): number[] | null {
  const sides = raw.split('::')
  if (sides.length > 2) return null
  const parseSide = (side: string): number[] | null => {
    if (!side) return []
    const tokens = side.split(':')
    const groups: number[] = []
    for (let i = 0; i < tokens.length; i++) {
      const tok = tokens[i]
      if (!tok) return null
      if (tok.includes('.')) {
        if (i !== tokens.length - 1) return null
        const v4 = parseIpv4(tok)
        if (!v4) return null
        const [a = 0, b = 0, c = 0, d = 0] = v4
        groups.push((a << 8) | b, (c << 8) | d)
      } else {
        if (!/^[0-9a-f]{1,4}$/.test(tok)) return null
        groups.push(Number.parseInt(tok, 16))
      }
    }
    return groups
  }
  const left = parseSide(sides[0] ?? '')
  const right = sides.length === 2 ? parseSide(sides[1] ?? '') : []
  if (!left || !right) return null
  if (sides.length === 1) return left.length === 8 ? left : null
  const missing = 8 - (left.length + right.length)
  if (missing < 1) return null
  return [...left, ...new Array<number>(missing).fill(0), ...right]
}

/** Normalize IPv4, IPv4-mapped IPv6 (`::ffff:a.b.c.d`), and IPv6 `/56` prefixes. */
export function normalizeClientIp(rawIp: string): string {
  let ip = rawIp.trim().toLowerCase()
  if (ip.startsWith('[') && ip.endsWith(']')) ip = ip.slice(1, -1)
  const zoneIdx = ip.indexOf('%')
  if (zoneIdx >= 0) ip = ip.slice(0, zoneIdx)
  if (!ip.includes(':')) return ip
  const groups = expandIpv6(ip)
  if (!groups) return ip
  const isV4Mapped =
    groups[0] === 0 &&
    groups[1] === 0 &&
    groups[2] === 0 &&
    groups[3] === 0 &&
    groups[4] === 0 &&
    groups[5] === 0xffff
  if (isV4Mapped) {
    const hi = groups[6] ?? 0
    const lo = groups[7] ?? 0
    return `${hi >> 8}.${hi & 0xff}.${lo >> 8}.${lo & 0xff}`
  }
  groups[3] = (groups[3] ?? 0) & 0xff00
  const prefix = groups
    .slice(0, 4)
    .map((g) => g.toString(16).padStart(4, '0'))
    .join(':')
  return `${prefix}::/56`
}

export function hasStrongPowSecret(env: WorkerEnv): env is WorkerEnv & {
  POW_SECRET: string
} {
  return typeof env.POW_SECRET === 'string' && env.POW_SECRET.length >= 32
}

export function clientHashFor(
  request: Request,
  env: WorkerEnv
): string | undefined {
  const url = new URL(request.url)
  const ip = request.headers.get('cf-connecting-ip')?.trim()
  if (!ip) return LOCAL_HOSTS.has(url.hostname) ? undefined : MISSING_IP_HASH
  const secret = ipHashSecret(env, url)
  const normalized = normalizeClientIp(ip)
  return createHash('sha256')
    .update(`client-ip:${secret}:${normalized}`)
    .digest('hex')
    .slice(0, 16)
}

export function allowRate(
  bucket: string,
  hash: string | undefined,
  limit: number,
  url?: URL
) {
  if (!hash && url && LOCAL_HOSTS.has(url.hostname)) return true
  const now = Date.now()
  const key = `${bucket}:${hash ?? 'unknown'}`
  const entry = rateBuckets.get(key)
  if (entry && entry.resetAt > now) {
    if (entry.count >= limit) return false
    entry.count++
    return true
  }
  if (entry) rateBuckets.delete(key)
  if (rateBuckets.size >= MAX_RATE_BUCKETS) {
    for (const [k, v] of rateBuckets)
      if (v.resetAt <= now) rateBuckets.delete(k)
    if (rateBuckets.size >= MAX_RATE_BUCKETS) return false
  }
  rateBuckets.set(key, { count: 1, resetAt: now + RATE_WINDOW_MS })
  return true
}

/** Always strip any inbound `x-client-hash`, setting it only when computed. */
export function withClientHash(
  request: Request,
  hash: string | undefined
): Request {
  if (request instanceof Request) {
    const headers = new Headers(request.headers)
    if (hash) headers.set('x-client-hash', hash)
    else headers.delete('x-client-hash')
    return new Request(request, { headers })
  }
  const mock = request as unknown as {
    headers: Pick<Headers, 'get' | 'has'>
    [key: string]: unknown
  }
  const orig = mock.headers
  const headers = {
    get: (n: string) =>
      n.toLowerCase() === 'x-client-hash' ? (hash ?? null) : orig.get(n),
    has: (n: string) =>
      n.toLowerCase() === 'x-client-hash' ? Boolean(hash) : orig.has(n),
  } as Headers
  return { ...mock, headers } as unknown as Request
}

export function copyLobbyParams(src: URLSearchParams, dst: URLSearchParams) {
  if (src.get('view') !== 'community') return
  dst.set('view', 'community')
  const before = src.get('before')
  if (
    before &&
    /^[1-9][0-9]{0,15}$/.test(before) &&
    Number.isSafeInteger(Number(before))
  )
    dst.set('before', before)
}

export async function cachedGet(
  request: Request,
  ttlSeconds: number,
  compute: () => Promise<Response>,
  ctx?: WorkerExecutionContext
): Promise<Response> {
  const incoming = new URL(request.url)
  const clean = new URL(`${incoming.origin}${incoming.pathname}`)
  if (incoming.pathname === LOBBY_PATH) {
    clean.searchParams.set('shpdVersion', SHPD_VERSION)
    copyLobbyParams(incoming.searchParams, clean.searchParams)
  }
  const cache = (globalThis as { caches?: { default?: Cache } }).caches?.default
  const cacheKey = new Request(clean, { method: 'GET' })
  if (cache) {
    const hit = await cache.match(cacheKey)
    if (hit) return hit
  }
  const flightKey = clean.toString()
  let flight = inFlightGets.get(flightKey)
  if (!flight) {
    if (inFlightGets.size >= MAX_IN_FLIGHT_GETS)
      return new Response('Service busy', {
        status: 503,
        headers: { 'Retry-After': '5' },
      })
    flight = (async () => {
      const fresh = await compute()
      const headers = new Headers(fresh.headers)
      if (fresh.ok)
        headers.set('Cache-Control', `public, max-age=${ttlSeconds}`)
      const body = await fresh.arrayBuffer()
      const headerEntries: Array<[string, string]> = []
      headers.forEach((v, k) => {
        headerEntries.push([k, v])
      })
      if (cache && fresh.ok) {
        const toCache = new Response(body.slice(0), {
          status: fresh.status,
          headers: headerEntries,
        })
        const put = cache.put(cacheKey, toCache).catch(() => {})
        if (ctx?.waitUntil) ctx.waitUntil(put)
        else await put
      }
      return { status: fresh.status, headers: headerEntries, body }
    })().finally(() => {
      inFlightGets.delete(flightKey)
    })
    inFlightGets.set(flightKey, flight)
  }
  const res = await flight
  return new Response(res.body.slice(0), {
    status: res.status,
    headers: res.headers,
  })
}
