// Decides when the GPU works for a search, and keeps `$gpuStatus` current.
import { $gpuEnabled, $gpuIntroSeen } from '../../app/store/query'
import { GpuClient } from '../../engine/gpu-client'
import {
  type GpuReason,
  type GpuTimeout,
  type GpuWorkerResponse,
  UNKNOWN_GPU,
} from '../../engine/gpu-protocol'
import { isSearchActive } from './coordinator-state'
import { $gpuNote, $gpuStatus, type GpuStatus, initialGpuStatus } from './gpu'
import { resultsTabsStore } from './tabs'

/** The running search, once it asked for the GPU. */
let session: { id: number; queryJson: string; scanned: boolean } | undefined
/** A lost GPU gets one more chance by itself, then waits for Try Again. */
let recovered = false

const newClient = () =>
  new GpuClient(onMessage, () =>
    fail('failed', info().state === 'ready' ? 'deviceLost' : 'initFailed')
  )
let client = newClient()

const info = () => $gpuStatus.get().info
const publish = (change: Partial<GpuStatus>) =>
  $gpuStatus.setState((status) => ({ ...status, ...change }))

/** Connects a new scan worker to the GPU worker. */
export const attachScanWorker = (worker: Worker): void => client.attach(worker)

/** Reports the GPU when nothing has yet: a search or the settings need it. */
export function loadGpu(): void {
  if ($gpuEnabled.get() && info().state === 'unknown') client.start()
}

/** A search started. Its scan runs on the CPU until the GPU is ready. */
export function beginGpuSession(id: number, queryJson: string): void {
  if (session?.id === id) return
  session = { id, queryJson, scanned: false }
  $gpuNote.set(false)
  const { state, reason } = info()
  if (
    state === 'failed' &&
    (reason === 'deviceLost' || reason === 'timedOut') &&
    !recovered
  ) {
    recovered = true
    publish({ info: UNKNOWN_GPU })
  }
  prepare()
}

/** Brings the running search's status and the GPU worker in line with the
 * switch and with what is known about the GPU. */
function prepare(): void {
  if (!session) return
  const sessionId = session.id
  const { state, reason } = info()
  if (state === 'unavailable') publish({ sessionId, state, reason })
  else if (!$gpuEnabled.get())
    publish({ sessionId, state: 'off', reason: null })
  else if (state === 'failed') publish({ sessionId, state, reason })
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
  client.stop()
  recovered = false
  $gpuStatus.set(initialGpuStatus())
  if (session) prepare()
  else loadGpu()
}

/** A scan worker waited too long for the GPU worker. */
export function gpuTimedOut({ sessionId }: GpuTimeout): void {
  if (session?.id === sessionId && $gpuStatus.get().state === 'active')
    fail('failed', 'timedOut')
}

/** The scan workers carry on alone; nothing about the search changes. */
function fail(state: 'failed' | 'unavailable', reason: GpuReason | null): void {
  client.stop()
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
  if (sessionId !== session?.id) return
  if (state === 'failed' || state === 'unavailable') fail(state, reason)
  else {
    publish({ state, reason })
    client.setScreening(state === 'active')
  }
}

$gpuEnabled.subscribe((enabled) => {
  $gpuNote.set(false)
  if (enabled) {
    prepare()
    loadGpu()
    return
  }
  // Ends the worker, so nothing touches the GPU while the switch is off.
  client.stop()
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
  session = undefined
  recovered = false
  $gpuNote.set(false)
  $gpuStatus.set(initialGpuStatus())
}
