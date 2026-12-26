import { afterAll, afterEach, beforeAll, beforeEach } from 'bun:test'
import { $gpuEnabled, $gpuIntroSeen } from '../../../src/app/store/query'
import type {
  GpuInfo,
  GpuWorkerResponse,
} from '../../../src/engine/gpu-protocol'
import {
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import { $gpuStatus } from '../../../src/features/search/gpu'
import { resetGpu } from '../../../src/features/search/gpu-control'
import { resetResultsTabs } from '../../../src/features/search/tabs'
import { baseQuery, TOTAL, waitForFilter } from './harness'

export const READY: GpuInfo = {
  state: 'ready',
  reason: null,
  deviceName: 'Apple GPU',
  backend: 'webgpu',
}

interface Posted {
  type: string
  sessionId?: number
  on?: boolean
  port?: MessagePort
}

/** A worker of either kind; a test answers for it. */
export class FakeWorker extends EventTarget {
  static all: FakeWorker[] = []
  readonly posted: Posted[] = []
  terminated = false

  constructor(readonly url: string | URL) {
    super()
    FakeWorker.all.push(this)
  }

  postMessage(message: Posted): void {
    this.posted.push(message)
  }

  terminate(): void {
    this.terminated = true
  }

  emit(data: unknown): void {
    this.dispatchEvent(new MessageEvent('message', { data }))
  }

  /** What was posted, without the ports. */
  types(): string[] {
    return this.posted.map((message) =>
      message.type === 'gpu:mode'
        ? `gpu:mode ${message.on ? 'on' : 'off'}`
        : message.type
    )
  }
}

const isGpu = (worker: FakeWorker) => String(worker.url).includes('gpu.worker')
export const gpuWorkers = () => FakeWorker.all.filter(isGpu)
export const scanWorkers = () =>
  FakeWorker.all.filter((worker) => !isGpu(worker))

/** Answers as the latest GPU worker. */
export const fromGpu = (message: GpuWorkerResponse) =>
  gpuWorkers().at(-1)?.emit(message)

/** The GPU is ready and decided on the search. */
export function decide(
  sessionId: number,
  state: 'active' | 'idle' = 'active'
): void {
  fromGpu({ type: 'gpu:info', info: READY })
  fromGpu({
    type: 'gpu:status',
    sessionId,
    state,
    reason: state === 'idle' ? 'lowGain' : null,
  })
}

/** Gives the browser WebGPU, or takes it away. */
export function stubWebGpu(present: boolean): void {
  if (present)
    Object.defineProperty(navigator, 'gpu', { configurable: true, value: {} })
  else Reflect.deleteProperty(navigator, 'gpu')
  resetGpu()
}

export const gpuState = () => {
  const { sessionId, state, reason } = $gpuStatus.get()
  return { sessionId, state, reason }
}

/** Fake workers and a WebGPU browser for the calling test file. */
export function installFakeGpu(): void {
  const original = globalThis.Worker
  beforeAll(() => {
    Object.assign(globalThis, { Worker: FakeWorker })
  })
  afterAll(() => {
    Object.assign(globalThis, { Worker: original })
  })
  beforeEach(() => {
    FakeWorker.all = []
    $gpuEnabled.set(true)
    $gpuIntroSeen.set(false)
    stubWebGpu(true)
  })
  afterEach(() => {
    resetResultsTabs()
    stubWebGpu(false)
    $gpuEnabled.set(true)
    $gpuIntroSeen.set(false)
    localStorage.clear()
  })
}

/** A coordinator per test, whose scan workers the test answers for. */
export function installSearch() {
  let coordinator: SearchCoordinator
  beforeEach(() => {
    coordinator = new SearchCoordinator(TOTAL)
  })
  return {
    coordinator: () => coordinator,
    /** Starts a search and waits for its scan. */
    search: async (workers = 2): Promise<number> => {
      coordinator.start(baseQuery, workers)
      await waitForFilter()
      return searchStore.state.sessionId
    },
    /** Every scan worker reports its end. */
    finish: (sessionId = searchStore.state.sessionId): void => {
      for (const worker of scanWorkers())
        worker.emit({ type: 'search:done', sessionId, scanned: [100] })
    },
  }
}
