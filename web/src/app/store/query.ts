import { CONFIG } from '../../config'
import { isNativeHost, nativeHostWorkers } from '../../engine/native-host'
import type { QueryState } from '../../engine/types'
import {
  defaultQueryState,
  fromQueryJson,
  toQueryJson,
} from '../../features/query/query'
import { persistentStore } from '../../shared/store/persistent'

/**
 * The one saved query. Find's Simple view and Advanced are two views of it;
 * it is stored as a query document, so an unreadable copy falls back to the
 * default query.
 */
export const $query = persistentStore<QueryState>(
  CONFIG.storageKeys.query,
  defaultQueryState(),
  { encode: toQueryJson, decode: fromQueryJson }
)

export function setQuery(query: QueryState) {
  $query.set(query)
}

/** Logical processors available for search workers, always at least 1. */
export const maxWorkers = (): number =>
  Math.max(
    1,
    isNativeHost()
      ? nativeHostWorkers()
      : (typeof navigator !== 'undefined' && navigator.hardwareConcurrency) || 4
  )

const clampWorkers = (count: number): number =>
  Math.min(Math.max(1, Math.floor(count)), maxWorkers())

/** How many search workers to run; a saved count above the ceiling is clamped. */
export const $workerCount = persistentStore<number>(
  CONFIG.storageKeys.workers,
  maxWorkers(),
  {
    encode: String,
    decode: (text) => {
      const saved = Number(text)
      return Number.isFinite(saved) && saved >= 1
        ? clampWorkers(saved)
        : maxWorkers()
    },
  }
)

export function setWorkerCount(count: number) {
  $workerCount.set(clampWorkers(count))
}

/** Initializes or clamps worker count to the native host's real core ceiling. */
export function syncNativeWorkerCount(ceiling: number): void {
  const max = Math.max(1, Math.floor(ceiling))
  let saved: number | undefined
  try {
    const text = localStorage.getItem(CONFIG.storageKeys.workers)
    if (text !== null) {
      const parsed = Number(text)
      if (Number.isFinite(parsed) && parsed >= 1) saved = Math.floor(parsed)
    }
  } catch {
    // Keep the host default when storage cannot be read.
  }
  $workerCount.set(saved !== undefined ? Math.min(saved, max) : max)
  if (saved === undefined) {
    try {
      localStorage.removeItem(CONFIG.storageKeys.workers)
    } catch {
      // Ignore storage write failures.
    }
  }
}

/**
 * Whether searches may use the GPU: a setting of this device, like the worker
 * count. On unless it was switched off.
 */
export const $gpuEnabled = persistentStore<boolean>(
  CONFIG.storageKeys.gpu,
  true,
  { encode: (on) => (on ? 'on' : 'off'), decode: (text) => text !== 'off' }
)

/** Whether the "Sped up by your GPU" note has been shown, or is not needed. */
export const $gpuIntroSeen = persistentStore<boolean>(
  CONFIG.storageKeys.gpuIntroSeen,
  false,
  { encode: String, decode: (text) => text === 'true' }
)

/** The user's choice. Whoever finds the switch needs no note about it. */
export function setGpuEnabled(on: boolean) {
  $gpuIntroSeen.set(true)
  $gpuEnabled.set(on)
}
