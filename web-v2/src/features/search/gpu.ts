import {
  type GpuInfo,
  type GpuReason,
  type GpuState,
  hasWebGpu,
  UNKNOWN_GPU,
} from '../../engine/gpu-protocol'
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

export const initialGpuStatus = (): GpuStatus => ({
  sessionId: undefined,
  state: 'off',
  reason: null,
  info: hasWebGpu()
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
