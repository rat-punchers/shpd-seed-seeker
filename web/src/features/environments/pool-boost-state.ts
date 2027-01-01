import { CONFIG } from '../../config'
import { AppStore } from '../../shared/store/persistent'
import { isValidPoolProbability } from './pool-protocol'

const BOOST_KEY = `${CONFIG.storagePrefix}community-boost`

export const CLIENT_WARMUP_MS = 20_000
export const CLIENT_MIN_WAIT_MS = 5 * 60_000

/** Skip the pool if probability is unknown, local found a seed, or avg wait < 5 min.
 * A public room can be listed long after it started, so its finds don't count. */
export function shouldUsePool(
  search: {
    matches: readonly unknown[]
    sessionBaseline: number
    rate: number
  },
  probability: number | null | undefined,
  publicRoom = false
): boolean {
  if (!isValidPoolProbability(probability)) return false
  if (!publicRoom && search.matches.length > search.sessionBaseline)
    return false
  if (search.rate > 0)
    return 1_000 / (probability * search.rate) >= CLIENT_MIN_WAIT_MS
  return true
}

export interface PoolBoostStatus {
  phase: 'idle' | 'solving' | 'connecting' | 'active' | 'error'
  helpers: number
  rate: number
  tested: number
  error?: string
}

export const IDLE_BOOST_STATUS: PoolBoostStatus = {
  phase: 'idle',
  helpers: 0,
  rate: 0,
  tested: 0,
}

function readBoostPref(): boolean {
  try {
    return localStorage.getItem(BOOST_KEY) === '1'
  } catch {
    return false
  }
}

export const $communityBoost = new AppStore<boolean>(
  typeof window !== 'undefined' ? readBoostPref() : false
)

export function setCommunityBoost(enabled: boolean) {
  $communityBoost.set(enabled)
  try {
    localStorage.setItem(BOOST_KEY, enabled ? '1' : '0')
  } catch {}
}

export const $poolBoostStatus = new AppStore<PoolBoostStatus>(IDLE_BOOST_STATUS)

export const setBoostPhase = (
  phase: PoolBoostStatus['phase'],
  error?: string
) => $poolBoostStatus.set({ ...IDLE_BOOST_STATUS, phase, error })

export function rememberLease(
  seen: Set<number>,
  leaseId: number,
  max = 2_048
): boolean {
  if (seen.has(leaseId)) return false
  if (seen.size >= max) {
    const oldest = seen.values().next().value
    if (oldest !== undefined) seen.delete(oldest)
  }
  seen.add(leaseId)
  return true
}
