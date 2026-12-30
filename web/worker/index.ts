import { randomBytes } from 'node:crypto'
import { createChallenge } from '../src/features/environments/pool-pow'
import {
  POOL_CHALLENGE_PATH,
  POOL_PATH,
  POOL_STATUS_PATH,
} from '../src/features/environments/pool-protocol'
import {
  LOBBY_PATH,
  ROOMS_PATH,
  SOCKET_PATH,
  validRoom,
} from '../src/features/environments/protocol'
import {
  allowRate,
  cachedGet,
  clientHashFor,
  copyLobbyParams,
  hasStrongPowSecret,
  resetRateLimiter,
  type WorkerExecutionContext,
  withClientHash,
} from './pool-net'
import {
  type ClusterEngineManifest,
  jsonResponse,
  type WorkerEnv,
} from './types'

export { ClusterLobby } from './lobby'
export { PoolHub } from './pool'
export { ClusterRoom } from './room'
export { resetRateLimiter, type WorkerExecutionContext }

const ROOMS_PER_MINUTE = 12
const UPGRADES_PER_MINUTE = 60
const CHALLENGES_PER_MINUTE = 30
const LOBBY_PER_MINUTE = 120

let cachedManifest: ClusterEngineManifest | undefined

async function loadManifest(env: WorkerEnv) {
  if (cachedManifest) return cachedManifest
  let res: Response
  try {
    res = await env.ASSETS.fetch(
      new Request('https://assets.invalid/cluster-engine.json')
    )
  } catch {
    return undefined
  }
  if (!res.ok) return undefined
  const data = (await res
    .json()
    .catch(() => null)) as Partial<ClusterEngineManifest> | null
  if (
    !data ||
    typeof data.wasm !== 'string' ||
    !/^[0-9a-f]{64}$/.test(data.wasm) ||
    typeof data.native !== 'string' ||
    !data.native
  )
    return undefined
  cachedManifest = { wasm: data.wasm, native: data.native }
  return cachedManifest
}

export function resetManifestCache() {
  cachedManifest = undefined
}

async function safeFetch(
  fn: () => Promise<Response>,
  unavailableMsg = 'Service temporarily unavailable'
): Promise<Response> {
  try {
    return await fn()
  } catch {
    return new Response(unavailableMsg, { status: 503 })
  }
}

async function createRoom(request: Request, url: URL, env: WorkerEnv) {
  const origin = request.headers.get('origin')
  const fetchSite = request.headers.get('sec-fetch-site')
  if (
    origin !== url.origin ||
    (fetchSite !== null && fetchSite !== 'same-origin')
  )
    return jsonResponse({ error: 'Forbidden' }, 403)
  const clientHash = clientHashFor(request, env)
  if (!allowRate('rooms', clientHash, ROOMS_PER_MINUTE))
    return jsonResponse({ error: 'Too many requests' }, 429, {
      'Retry-After': '60',
    })
  const manifest = await loadManifest(env)
  if (!manifest)
    return jsonResponse({ error: 'Cluster relay unavailable' }, 503)
  const room = randomBytes(18).toString('base64url')
  const stub = env.CLUSTER_ROOM.get(env.CLUSTER_ROOM.idFromName(room))
  let init: Response
  try {
    init = await stub.fetch('https://room.internal/init', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        ...(clientHash ? { 'X-Client-Hash': clientHash } : {}),
      },
      body: JSON.stringify({
        room,
        engine: manifest.wasm,
        nativeEngine: manifest.native,
      }),
    })
  } catch {
    return jsonResponse({ error: 'Cluster relay unavailable' }, 503)
  }
  if (!init.ok) return jsonResponse({ error: 'Could not create room' }, 500)
  const { token } = (await init.json()) as { token: string }
  return jsonResponse({ room, token, engine: manifest.wasm })
}

function checkWsUpgrade(request: Request, url: URL, env: WorkerEnv) {
  if (request.method !== 'GET')
    return { error: new Response('Method Not Allowed', { status: 405 }) }
  if (request.headers.get('upgrade')?.toLowerCase() !== 'websocket')
    return { error: new Response('WebSocket required', { status: 426 }) }
  const origin = request.headers.get('origin')
  if (origin !== null && origin !== url.origin)
    return { error: new Response('Forbidden', { status: 403 }) }
  const clientHash = clientHashFor(request, env)
  if (!allowRate('upgrade', clientHash, UPGRADES_PER_MINUTE))
    return {
      error: new Response('Too Many Requests', {
        status: 429,
        headers: { 'Retry-After': '60' },
      }),
    }
  return { clientHash }
}

async function poolChallenge(request: Request, env: WorkerEnv) {
  if (request.method !== 'GET')
    return new Response('Method Not Allowed', { status: 405 })
  const clientHash = clientHashFor(request, env)
  if (!allowRate('challenge', clientHash, CHALLENGES_PER_MINUTE))
    return jsonResponse({ error: 'Too many requests' }, 429, {
      'Retry-After': '60',
    })
  if (hasStrongPowSecret(env))
    return jsonResponse(await createChallenge(env.POW_SECRET))
  const poolNs = env.CLUSTER_POOL
  if (!poolNs) return jsonResponse({ error: 'Volunteer pool unavailable' }, 503)
  return safeFetch(() =>
    poolNs
      .get(poolNs.idFromName('global'))
      .fetch('https://pool.internal/challenge')
  )
}

export async function handleWorkerRequest(
  request: Request,
  env: WorkerEnv,
  ctx?: WorkerExecutionContext
): Promise<Response> {
  const url = new URL(request.url)
  if (url.pathname === ROOMS_PATH) {
    if (request.method !== 'POST')
      return new Response('Method Not Allowed', { status: 405 })
    return createRoom(request, url, env)
  }
  if (url.pathname === SOCKET_PATH) {
    const { error, clientHash } = checkWsUpgrade(request, url, env)
    if (error) return error
    const room = url.searchParams.get('room')
    if (!validRoom(room)) return new Response('Invalid room', { status: 400 })
    const stub = env.CLUSTER_ROOM.get(env.CLUSTER_ROOM.idFromName(room))
    return safeFetch(() => stub.fetch(withClientHash(request, clientHash)))
  }
  if (url.pathname === LOBBY_PATH) {
    if (request.method !== 'GET')
      return new Response('Method Not Allowed', { status: 405 })
    const clientHash = clientHashFor(request, env)
    if (!allowRate('lobby', clientHash, LOBBY_PER_MINUTE))
      return jsonResponse({ error: 'Too many requests' }, 429, {
        'Retry-After': '60',
      })
    return safeFetch(() =>
      cachedGet(
        request,
        10,
        () => {
          const stub = env.CLUSTER_LOBBY.get(
            env.CLUSTER_LOBBY.idFromName('global')
          )
          const dst = new URL('https://lobby.internal/lobby')
          copyLobbyParams(url.searchParams, dst.searchParams)
          return stub.fetch(dst.toString())
        },
        ctx
      )
    )
  }
  if (url.pathname === POOL_CHALLENGE_PATH) return poolChallenge(request, env)
  if (url.pathname === POOL_STATUS_PATH) {
    if (request.method !== 'GET')
      return new Response('Method Not Allowed', { status: 405 })
    const poolNs = env.CLUSTER_POOL
    if (!poolNs)
      return jsonResponse({
        volunteers: 0,
        activeHelpers: 0,
        searches: 0,
        rate: 0,
        packetMs: 30_000,
      })
    return safeFetch(() =>
      cachedGet(
        request,
        10,
        () =>
          poolNs
            .get(poolNs.idFromName('global'))
            .fetch('https://pool.internal/status'),
        ctx
      )
    )
  }
  if (url.pathname === POOL_PATH) {
    const { error, clientHash } = checkWsUpgrade(request, url, env)
    if (error) return error
    if (!env.CLUSTER_POOL)
      return new Response('Volunteer pool unavailable', { status: 503 })
    const stub = env.CLUSTER_POOL.get(env.CLUSTER_POOL.idFromName('global'))
    return safeFetch(() => stub.fetch(withClientHash(request, clientHash)))
  }
  if (url.pathname.startsWith('/cluster/'))
    return new Response('Not found', { status: 404 })
  return safeFetch(() => env.ASSETS.fetch(request))
}

export default {
  fetch: handleWorkerRequest,
}
