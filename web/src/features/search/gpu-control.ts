// Decides when the GPU works for a search, and keeps `$gpuStatus` current.
import { $gpuEnabled, $gpuIntroSeen } from '../../app/store/query'
import { GpuClient } from '../../engine/gpu-client'
import {
  type GpuReason,
  type GpuTimeout,
  type GpuWorkerResponse,
  UNKNOWN_GPU,
} from '../../engine/gpu-protocol'
import {
  $nativeHost,
  isNativeHost,
  type NativeGpuInfo,
  type NativeHostInfo,
  nativeApi,
} from '../../engine/native-host'
import { isSearchActive } from './coordinator-state'
import {
  $gpuNote,
  $gpuStatus,
  applyNativeGpuInfo,
  type GpuLoan,
  type GpuStatus,
  initialGpuStatus,
  type NativeGpuDetail,
  syncNativeGpuStatus,
  toNativeGpuInfo,
} from './gpu'
import { resultsTabsStore } from './tabs'

export { type NativeGpuDetail, syncNativeGpuStatus }

/** The running search, once it asked for the GPU. */
let session: { id: number; queryJson: string; scanned: boolean } | undefined
/** A lost GPU gets one more chance by itself, then waits for Try Again. */
let recovered = false
/** Work for other people's searches, oldest first. The first one gets the GPU
 * whenever no search of this page holds it. */
const loans: GpuLoan[] = []
let lent: GpuLoan | undefined
let lentRecovered = false
let syncingNativeGpu = false
let nativeProbing = false

const newClient = () =>
  new GpuClient(onMessage, () =>
    fail('failed', info().state === 'ready' ? 'deviceLost' : 'initFailed')
  )
let client = newClient()

const info = () => $gpuStatus.get().info
const publish = (change: Partial<GpuStatus>) =>
  $gpuStatus.setState((status) => ({ ...status, ...change }))

/** Initializes GPU preference and hardware info from native host `/api/info`. */
export function syncNativeGpuFromInfo(hostInfo: NativeHostInfo): void {
  const locked = hostInfo.gpuLockedOff || !hostInfo.gpuBuilt
  syncingNativeGpu = true
  try {
    $gpuEnabled.set(hostInfo.gpuMode === 'auto' && !locked)
  } finally {
    syncingNativeGpu = false
  }
  publish({ info: toNativeGpuInfo(hostInfo.gpu, locked) })
}

/** Connects a new scan worker to the GPU worker. */
export const attachScanWorker = (worker: Worker): void => client.attach(worker)
export const detachScanWorker = (worker: Worker): void => client.detach(worker)

/** Reports the GPU when nothing has yet: a search or the settings need it. */
export function loadGpu(): void {
  if (isNativeHost()) {
    const host = $nativeHost.state.info
    if (host && (host.gpuLockedOff || !host.gpuBuilt)) return
    if (nativeProbing || !$gpuEnabled.get() || info().state !== 'unknown')
      return
    nativeProbing = true
    void nativeApi<NativeGpuInfo>('gpu-probe')
      .then((gpu) => applyNativeGpuInfo(gpu))
      .catch(() => {})
      .finally(() => {
        nativeProbing = false
      })
    return
  }
  if ($gpuEnabled.get() && info().state === 'unknown') client.start()
}

/** A search started. Its scan runs on the CPU until the GPU is ready. */
export function beginGpuSession(id: number, queryJson: string): void {
  if (isNativeHost() || session?.id === id) return
  session = { id, queryJson, scanned: false }
  $gpuNote.set(false)
  if (!recovered) recovered = forgetLostGpu()
  lend()
  prepare()
}

function forgetLostGpu(): boolean {
  const { state, reason } = info()
  const lost =
    state === 'failed' && (reason === 'deviceLost' || reason === 'timedOut')
  if (lost) publish({ info: UNKNOWN_GPU })
  return lost
}

/** Gives the GPU to the first loan, or takes it back for a search here. */
function lend(): void {
  const { state } = info()
  const usable =
    $gpuEnabled.get() && state !== 'failed' && state !== 'unavailable'
  const next = session || !usable ? undefined : loans[0]
  if (lent === next) return
  if (lent) client.end(lent.id)
  lent = next
  if (!next) return
  try {
    client.prepare(next.id, next.queryJson)
  } catch {
    fail('failed', 'initFailed')
  }
}

/** Replaces `previous`, which keeps its turn, with `next`, or ends it. */
export function changeGpuLoan(previous?: GpuLoan, next?: GpuLoan): void {
  if (isNativeHost()) return
  const at = previous ? loans.indexOf(previous) : -1
  const added = next ? [next] : []
  if (at < 0) loans.push(...added)
  else loans.splice(at, 1, ...added)
  if (next && !session && !lentRecovered) lentRecovered = forgetLostGpu()
  lend()
}

/** Ends the GPU worker unless a search or another loan still needs it. */
export function releaseGpu(): void {
  if (!session && !loans.length) client.stop()
}

/** Brings the running search's status and the GPU worker in line with the
 * switch and with what is known about the GPU. */
function prepare(): void {
  if (!session) return
  const sessionId = session.id
  const { state, reason } = info()
  if (state === 'unavailable' || state === 'failed')
    publish({ sessionId, state, reason })
  else if (!$gpuEnabled.get())
    publish({ sessionId, state: 'off', reason: null })
  else {
    publish({ sessionId, state: 'starting', reason: null })
    try {
      client.prepare(sessionId, session.queryJson)
    } catch {
      fail('failed', 'initFailed')
    }
  }
}

/** Try Again: a new GPU worker with new ports. A GPU that returned wrong
 * seeds stays off until the page is reloaded. */
export function retryGpu(): void {
  if (info().reason === 'checkFailed') return
  if (isNativeHost()) {
    void nativeApi<NativeGpuInfo>('gpu-retry')
      .then((gpu) => applyNativeGpuInfo(gpu, true))
      .catch(() => {})
    return
  }
  client.stop()
  lent = undefined
  recovered = lentRecovered = false
  $gpuStatus.set(initialGpuStatus())
  if (session) prepare()
  else loadGpu()
  lend()
}

/** A scan worker waited too long for the GPU worker. */
export function gpuTimedOut({ sessionId }: GpuTimeout): void {
  const searching =
    session?.id === sessionId && $gpuStatus.get().state === 'active'
  if (searching || lent?.id === sessionId) fail('failed', 'timedOut')
}

/** The scan workers carry on alone; nothing about the search changes. */
function fail(state: 'failed' | 'unavailable', reason: GpuReason | null): void {
  client.stop()
  lent = undefined
  publish({
    info: { ...info(), state, reason },
    ...(session ? { state, reason } : {}),
  })
}

function onMessage(message: GpuWorkerResponse): void {
  if (message.type === 'gpu:info') {
    publish({ info: message.info })
    const { state, reason } = message.info
    if (state === 'failed' || state === 'unavailable') fail(state, reason)
    return
  }
  const { sessionId, state, reason } = message
  const searching = sessionId === session?.id
  if (!searching && sessionId !== lent?.id) return
  if (state === 'failed' || state === 'unavailable') fail(state, reason)
  else {
    if (searching) publish({ state, reason })
    client.setScreening(state === 'active' ? sessionId : undefined)
  }
}

$gpuEnabled.subscribe((enabled) => {
  $gpuNote.set(false)
  if (isNativeHost()) {
    if (syncingNativeGpu) return
    void nativeApi<NativeGpuInfo | { gpu?: NativeGpuInfo }>('gpu-mode', {
      mode: enabled ? 'auto' : 'off',
    })
      .then((res) => {
        const gpu =
          res && typeof res === 'object' && 'state' in res ? res : res?.gpu
        if (gpu) applyNativeGpuInfo(gpu)
      })
      .catch(() => {})
    if (!enabled && info().state !== 'unavailable')
      publish({ state: 'off', reason: null })
    return
  }
  if (enabled) {
    prepare()
    loadGpu()
    lend()
    return
  }
  // Ends the worker, so nothing touches the GPU while the switch is off.
  client.stop()
  lent = undefined
  if (session && info().state !== 'unavailable')
    publish({ state: 'off', reason: null })
})

function forgetSearch(): void {
  $gpuNote.set(false)
  publish({ sessionId: undefined, state: 'off', reason: null })
}

/** A live cluster search can switch to helpers alone, then back again. */
export function stopLocalGpu(id: number): void {
  if (session?.id !== id) return
  session = undefined
  client.end(id)
  forgetSearch()
  lend()
}

resultsTabsStore.subscribe(({ tabs }) => {
  const tabOf = (id: number | undefined) =>
    tabs.find((tab) => tab.search.sessionId === id)?.search
  if (session) {
    const search = tabOf(session.id)
    if (search && isSearchActive(search)) session.scanned ||= !search.filtering
    else {
      const { id, scanned } = session
      session = undefined
      client.end(id)
      // It only re-checked saved seeds, which is no work for the GPU.
      if (!scanned) forgetSearch()
      lend()
    }
  }
  const { sessionId } = $gpuStatus.get()
  if (sessionId === undefined) return
  const results = tabOf(sessionId)
  // Cleared or imported over, or its tab was closed.
  if (!results || results.state === 'idle' || results.state === 'imported')
    forgetSearch()
})

/** Opens the first-use note, once per device. */
export function openGpuNote(): void {
  $gpuIntroSeen.set(true)
  $gpuNote.set(true)
}

/** Back to a page that has not used the GPU, for tests. */
export function resetGpu(): void {
  client.stop()
  client = newClient()
  session = lent = undefined
  loans.length = 0
  recovered = lentRecovered = false
  syncingNativeGpu = nativeProbing = false
  $gpuNote.set(false)
  $gpuStatus.set(initialGpuStatus())
}
