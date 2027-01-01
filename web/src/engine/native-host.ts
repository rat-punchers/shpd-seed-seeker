import { CONFIG } from '../config'
import { AppStore } from '../shared/store/persistent'

export interface NativeGpuInfo {
  state: 'unknown' | 'ready' | 'unavailable' | 'failed'
  reason: string | null
  deviceName: string | null
  backend: string | null
  lockedOff?: boolean
}

export interface NativeHostInfo {
  name: string
  workers: number
  arch: string
  os: string
  game: string
  gpuMode: 'auto' | 'off'
  gpuBuilt: boolean
  gpuLockedOff: boolean
  gpu: NativeGpuInfo
}

export interface NativeHostState {
  enabled: boolean
  status: 'idle' | 'connecting' | 'ready' | 'unauthorized' | 'unreachable'
  info?: NativeHostInfo
  error?: string
}

const TOKEN_KEY = `${CONFIG.storagePrefix}native-host-token`
const TOKEN_HASH = /^#([0-9a-f]{32})$/i
const UNAUTHORIZED_ERROR = 'Open the private link printed by seed-seeker serve.'
const UNREACHABLE_ERROR = 'Could not reach the native Seed Seeker host.'

export const $nativeHost = new AppStore<NativeHostState>({
  enabled: false,
  status: 'idle',
})

let memoryToken: string | undefined
let nativeHostOverride: boolean | undefined

function readToken(): string | undefined {
  try {
    const stored = sessionStorage.getItem(TOKEN_KEY)
    return stored || undefined
  } catch {
    return memoryToken
  }
}

function saveToken(token?: string): void {
  memoryToken = token
  try {
    if (token) sessionStorage.setItem(TOKEN_KEY, token)
    else sessionStorage.removeItem(TOKEN_KEY)
  } catch {
    // Keep the in-memory fallback when sessionStorage is unavailable.
  }
}

function markUnauthorized(): void {
  saveToken(undefined)
  $nativeHost.set({
    enabled: true,
    status: 'unauthorized',
    error: UNAUTHORIZED_ERROR,
  })
}

export function isNativeHost(): boolean {
  if (nativeHostOverride !== undefined) return nativeHostOverride
  if ($nativeHost.state.enabled) return true
  return (
    typeof document !== 'undefined' &&
    Boolean(document.querySelector('meta[name="seed-native-host"]'))
  )
}

export function nativeHostWorkers(): number {
  return $nativeHost.state.info?.workers ?? 4
}

export function consumeNativeHostTokenHash(url: URL): string | undefined {
  const token = TOKEN_HASH.exec(url.hash)?.[1]
  if (!token) return undefined
  url.hash = ''
  if (typeof history !== 'undefined') {
    try {
      history.replaceState(history.state, '', url)
    } catch {
      // Ignore cross-origin replaceState in synthetic URL tests.
    }
  }
  saveToken(token)
  return token
}

export async function initNativeHost(url: URL): Promise<boolean> {
  if (!isNativeHost()) return false
  const token = consumeNativeHostTokenHash(url) ?? readToken()
  if (!token) {
    markUnauthorized()
    return false
  }
  $nativeHost.set({ enabled: true, status: 'connecting' })
  try {
    const info = await nativeApi<NativeHostInfo>('info')
    $nativeHost.set({ enabled: true, status: 'ready', info })
    return true
  } catch {
    if ($nativeHost.state.status === 'unauthorized') return false
    $nativeHost.set({
      enabled: true,
      status: 'unreachable',
      error: UNREACHABLE_ERROR,
    })
    return false
  }
}

export async function nativeApi<T = unknown>(
  action: string,
  body?: string | object,
  signal?: AbortSignal
): Promise<T> {
  const token = readToken()
  if (!token) {
    markUnauthorized()
    throw new Error(UNAUTHORIZED_ERROR)
  }
  const payload =
    body === undefined
      ? ''
      : typeof body === 'string'
        ? body
        : JSON.stringify(body)
  const response = await fetch(`/api/${action}`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
    body: payload,
    cache: 'no-store',
    signal,
  })
  if (response.status === 401) {
    markUnauthorized()
    throw new Error(UNAUTHORIZED_ERROR)
  }
  if (!response.ok) {
    const text = (await response.text().catch(() => '')).trim()
    throw new Error(text || `Request failed (${response.status})`)
  }
  return (await response.json()) as T
}

export async function nativeApiBytes(
  path: string,
  signal?: AbortSignal
): Promise<ArrayBuffer> {
  const token = readToken()
  if (!token) {
    markUnauthorized()
    throw new Error(UNAUTHORIZED_ERROR)
  }
  const response = await fetch(path, {
    method: 'GET',
    headers: { Authorization: `Bearer ${token}` },
    cache: 'no-store',
    signal,
  })
  if (response.status === 401) {
    markUnauthorized()
    throw new Error(UNAUTHORIZED_ERROR)
  }
  if (!response.ok) {
    const text = (await response.text().catch(() => '')).trim()
    throw new Error(text || `Request failed (${response.status})`)
  }
  return response.arrayBuffer()
}

/** Test helper to override native host detection and reset stored state. */
export function setNativeHostForTest(
  enabled: boolean | undefined,
  token?: string
): void {
  nativeHostOverride = enabled
  saveToken(token)
  $nativeHost.set({
    enabled: enabled === true,
    status: enabled === true && token ? 'ready' : 'idle',
  })
}
