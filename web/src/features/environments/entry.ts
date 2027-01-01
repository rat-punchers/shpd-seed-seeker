import { CONFIG } from '../../config'
import { isNativeHost } from '../../engine/native-host'
import clusterEngine from '../../generated/cluster-engine.json'
import type { Endpoint } from './connection'
import { controller } from './controller'
import { leaveNativeRole, startNativeCloudRoom } from './native-environments'
import { setCommunityBoost } from './pool-boost'
import {
  claimHost,
  HELP_PATH,
  JOIN_PATH,
  ROOMS_PATH,
  validCount,
  validRoom,
  validToken,
} from './protocol'

export interface Enrollment {
  endpoint: Endpoint
  invitation?: string
  resume?: { token: string; capacity: number }
}

export interface LobbyEntry {
  origin: string
  engine: string
}

type SessionKey = 'controller' | 'helper' | 'host' | 'cloud'

function sessionKey(key: SessionKey) {
  return `${CONFIG.storagePrefix}cluster-${key}`
}

function readToken(role: SessionKey) {
  try {
    return sessionStorage.getItem(sessionKey(role)) ?? undefined
  } catch {
    return undefined
  }
}

export function saveToken(role: SessionKey, token?: string) {
  try {
    const key = sessionKey(role)
    if (token) sessionStorage.setItem(key, token)
    else sessionStorage.removeItem(key)
  } catch {
    // A blocked store just means the tab must pair again after a reload.
  }
}

function readGrant(room?: string) {
  const stored = readToken('helper')
  if (!stored) return
  try {
    const {
      token,
      capacity,
      room: savedRoom,
    } = JSON.parse(stored) as {
      token?: unknown
      capacity?: unknown
      room?: unknown
    }
    if (room !== savedRoom) return
    if (validToken(token as string) && validCount(capacity as number))
      return { token: token as string, capacity: capacity as number }
  } catch {
    // Read only complete grants, including the original local limit.
  }
}

function readCloudGrant() {
  const stored = readToken('cloud')
  if (!stored) return
  try {
    const { room, generation } = JSON.parse(stored) as {
      room?: unknown
      generation?: unknown
    }
    if (validRoom(room) && validToken(generation as string))
      return { room, generation: generation as string }
  } catch {}
}

function connectCloud(
  origin: string,
  engine: string,
  room: string,
  credentials:
    | ReturnType<typeof claimHost>
    | { role: 'host'; token: string; resume: true },
  generation: string
) {
  const encoded = JSON.stringify({ room, generation })
  saveToken('cloud', encoded)
  const subscription = controller.subscribe(({ status }) => {
    if (status !== 'closed') return
    subscription.unsubscribe()
    if (readToken('cloud') === encoded) saveToken('cloud')
  })
  controller.connect({ origin, engine, room }, credentials, { cloud: true })
}

export function openLobby(url: URL): LobbyEntry | undefined {
  if (url.pathname !== HELP_PATH) return
  const metaEngine = document.querySelector<HTMLMetaElement>(
    'meta[name="seed-cluster"]'
  )?.content
  return { origin: url.origin, engine: metaEngine || clusterEngine.wasm }
}

/** Creates a fresh Cloudflare Durable Object room and connects this tab as controller. */
export async function startCloudCluster(origin?: string) {
  if (isNativeHost()) {
    await startNativeCloudRoom()
    return
  }
  const base = origin ?? location.origin
  const response = await fetch(`${base}${ROOMS_PATH}`, {
    method: 'POST',
    credentials: 'same-origin',
  })
  if (!response.ok)
    throw new Error(
      'Cloud relay is unavailable on this host. Run a private cluster host locally instead.'
    )
  const data = (await response.json()) as {
    room?: unknown
    token?: unknown
    engine?: unknown
  }
  if (
    !validRoom(data.room) ||
    !validToken(data.token as string) ||
    typeof data.engine !== 'string' ||
    !data.engine
  )
    throw new Error('Invalid cloud relay response.')
  const claim = claimHost(data.token as string)
  connectCloud(base, data.engine, data.room, claim, claim.generation)
}

export function disconnectCloud() {
  if (isNativeHost()) {
    void leaveNativeRole().catch(() => {})
    return
  }
  saveToken('cloud')
  setCommunityBoost(false)
  controller.disconnect()
}

/** Only the private server marks its HTML. Consume bearer fragments before
 * Find's routing can preserve them or the page can be shared. */
export function openCluster(url: URL): Enrollment | undefined {
  if (isNativeHost()) return undefined
  const metaEngine = document.querySelector<HTMLMetaElement>(
    'meta[name="seed-cluster"]'
  )?.content
  // Older tabs saved the private link token. Never replay it on refresh.
  saveToken('host')
  const params = new URLSearchParams(url.hash.slice(1))
  const roomParam = url.searchParams.get('room')
  const room = validRoom(roomParam) ? roomParam : undefined
  const isJoinPath = url.pathname.replace(/\/+$/, '') === JOIN_PATH
  if (isJoinPath) {
    if (url.search || url.hash || url.pathname !== JOIN_PATH) {
      url.pathname = JOIN_PATH
      url.search = ''
      url.hash = ''
      history.replaceState(history.state, '', JOIN_PATH)
    }
  } else if (params.has('join') || params.has('host')) {
    url.hash = ''
    history.replaceState(history.state, '', url)
  }
  if (!metaEngine) {
    if (isJoinPath) {
      if (!room) return
      const rawJoin = params.get('join')
      const invitation = rawJoin && validToken(rawJoin) ? rawJoin : undefined
      if (invitation) saveToken('helper')
      return {
        endpoint: { engine: clusterEngine.wasm, origin: url.origin, room },
        invitation,
        resume: invitation ? undefined : readGrant(room),
      }
    }
    const savedCloud = readCloudGrant()
    if (savedCloud) {
      connectCloud(
        url.origin,
        clusterEngine.wasm,
        savedCloud.room,
        { role: 'host', token: savedCloud.generation, resume: true },
        savedCloud.generation
      )
    }
    return
  }

  const endpoint = { engine: metaEngine, origin: url.origin }
  if (isJoinPath) {
    return {
      endpoint,
      resume: readGrant(undefined),
    }
  }
  const token = params.get('host')
  const claim = token ? claimHost(token) : undefined
  const generation = claim?.generation ?? readToken('controller')
  if (generation && validToken(generation)) {
    saveToken('controller', generation)
    const subscription = controller.subscribe(({ status }) => {
      if (status !== 'closed') return
      subscription.unsubscribe()
      if (readToken('controller') === generation) saveToken('controller')
    })
    controller.connect(
      endpoint,
      claim ?? { role: 'host', token: generation, resume: true }
    )
  } else {
    controller.setState((state) => ({
      ...state,
      status: 'closed',
      error: 'Open the private controller link printed by the cluster host.',
    }))
  }
}
