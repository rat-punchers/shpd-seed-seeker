import {
  type GpuInfo,
  type GpuReason,
  type GpuState,
  hasWebGpu,
  isGpuReason,
  UNKNOWN_GPU,
} from '../../engine/gpu-protocol'
import {
  $nativeHost,
  isNativeHost,
  type NativeGpuInfo,
} from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import type { CoordinatorState } from './coordinator-state'

/**
 * What the GPU does for the running search, or did for the last one until its
 * results are cleared. Kept apart from the search state, which is saved with
 * the results tabs.
 */
export interface GpuStatus {
  /** The search `state` is about; undefined while no results need it. */
  sessionId: number | undefined
  state: GpuState
  reason: GpuReason | null
  info: GpuInfo
}

/** One query of someone else's search (./gpu-loan.ts). Its negative `id` is
 * the scan workers' `gpuSessionId`; `$gpuStatus` never reports it. */
export interface GpuLoan {
  id: number
  queryJson: string
}

export interface NativeGpuDetail {
  state: string
  reason?: string | null
  deviceName?: string | null
  backend?: string | null
  screened?: number
  passed?: number
}

const GPU_STATES: readonly GpuState[] = [
  'off',
  'starting',
  'active',
  'idle',
  'failed',
  'unavailable',
]

export const normalizeGpuState = (state: string): GpuState => {
  const lower = state.toLowerCase() as GpuState
  return GPU_STATES.includes(lower) ? lower : 'off'
}

export const normalizeGpuReason = (
  reason: string | null | undefined
): GpuReason | null => {
  if (!reason) return null
  if (isGpuReason(reason)) return reason
  if (reason === 'notBuilt') return 'noAdapter'
  if (reason === 'crashedLastRun') return 'initFailed'
  return null
}

export const toNativeGpuInfo = (
  native: NativeGpuInfo,
  forceUnavailable = false
): GpuInfo => ({
  state: forceUnavailable || native.lockedOff ? 'unavailable' : native.state,
  reason:
    forceUnavailable || native.lockedOff
      ? (normalizeGpuReason(native.reason) ?? 'noAdapter')
      : normalizeGpuReason(native.reason),
  deviceName: native.deviceName,
  backend: native.backend,
})

export const initialGpuStatus = (): GpuStatus => ({
  sessionId: undefined,
  state: 'off',
  reason: null,
  info:
    isNativeHost() || hasWebGpu()
      ? UNKNOWN_GPU
      : { ...UNKNOWN_GPU, state: 'unavailable', reason: 'noAdapter' },
})

export const $gpuStatus = new AppStore<GpuStatus>(initialGpuStatus())

/** Whether the "Sped up by your GPU" note is open. `$gpuIntroSeen` cannot
 * tell: it is set the moment the note opens. */
export const $gpuNote = new AppStore<boolean>(false)

/** The GPU's name in a sentence. */
export const gpuName = (info: GpuInfo): string => info.deviceName ?? 'Your GPU'

/** Whether the GPU speeds up, or sped up, the search these results are from. */
export const spedUpByGpu = (
  search: Pick<CoordinatorState, 'sessionId'>,
  status: GpuStatus
): boolean => status.state === 'active' && status.sessionId === search.sessionId

/** Takes over what a native host's GPU request answered. */
export function applyNativeGpuInfo(
  gpu: NativeGpuInfo,
  clearFailure = false
): void {
  const publish = (change: Partial<GpuStatus>) =>
    $gpuStatus.setState((status) => ({ ...status, ...change }))
  const host = $nativeHost.state.info
  const locked = Boolean(
    gpu.lockedOff || (host && (host.gpuLockedOff || !host.gpuBuilt))
  )
  const next = toNativeGpuInfo(gpu, locked)
  if (next.state === 'failed' || next.state === 'unavailable')
    publish({ info: next, state: next.state, reason: next.reason })
  else if (clearFailure && $gpuStatus.get().state === 'failed')
    publish({ info: next, state: 'off', reason: null })
  else publish({ info: next })
}

/** Updates live GPU status from native host `/api/status` polls. */
export function syncNativeGpuStatus(
  sessionId: number,
  detail: NativeGpuDetail
): void {
  const state = normalizeGpuState(detail.state)
  const reason = normalizeGpuReason(detail.reason)
  $gpuStatus.setState((status) => {
    const cur = status.info
    const nextInfoState =
      state === 'active' || state === 'idle'
        ? 'ready'
        : state === 'failed' || state === 'unavailable'
          ? state
          : state === 'starting' && detail.deviceName
            ? 'ready'
            : cur.state
    return {
      sessionId,
      state,
      reason,
      info: {
        state: nextInfoState,
        reason:
          state === 'failed' || state === 'unavailable' ? reason : cur.reason,
        deviceName:
          detail.deviceName !== undefined ? detail.deviceName : cur.deviceName,
        backend: detail.backend !== undefined ? detail.backend : cur.backend,
      },
    }
  })
}
