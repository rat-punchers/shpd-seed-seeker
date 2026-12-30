import { CONFIG } from '../../config'
import type { Endpoint } from './connection'
import { controller } from './controller'
import { claimHost, JOIN_PATH, validCount, validToken } from './protocol'

export interface Enrollment {
  endpoint: Endpoint
  invitation?: string
  resume?: { token: string; capacity: number }
}

type SessionKey = 'controller' | 'helper' | 'host'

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

function readGrant() {
  const stored = readToken('helper')
  if (!stored) return
  try {
    const { token, capacity } = JSON.parse(stored)
    if (validToken(token) && validCount(capacity))
      return { token: token as string, capacity: capacity as number }
  } catch {
    // Read only complete grants, including the original local limit.
  }
}

/** Only the private server marks its HTML. Consume bearer fragments before
 * Find's routing can preserve them or the page can be shared. */
export function openCluster(url: URL): Enrollment | undefined {
  const engine = document.querySelector<HTMLMetaElement>(
    'meta[name="seed-cluster"]'
  )?.content
  if (!engine) return
  // Older tabs saved the private link token. Never replay it on refresh.
  saveToken('host')
  const endpoint = { engine, origin: url.origin }
  const params = new URLSearchParams(url.hash.slice(1))
  if (params.has('join') || params.has('host')) {
    url.hash = ''
    history.replaceState(history.state, '', url)
  }
  if (url.pathname === JOIN_PATH) {
    const hasJoin = params.has('join')
    const invitation = params.get('join') || undefined
    if (hasJoin) saveToken('helper')
    return {
      endpoint,
      invitation,
      resume: hasJoin ? undefined : readGrant(),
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
