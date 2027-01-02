import { afterEach, beforeEach, expect, it, jest } from 'bun:test'
import { Helper } from '../../../src/features/environments/helper'
import {
  ROOM_PACE,
  UNTIMED_SEEDS,
} from '../../../src/features/environments/pacing'
import {
  type Report,
  seedToCode,
} from '../../../src/features/environments/protocol'
import * as r from '../../../src/features/environments/ranges'
import type { HelperGpu } from '../../../src/features/search/gpu-loan'
import type { SearchWorkerRequest } from '../../../src/features/search/protocol'

type Progress = Extract<Report, { type: 'progress' }>
const SEEDS = r.MAX_REMOTE_CHUNK
const queryJson = '{"requirements":[{"kind":"ring"}]}'
const peer = {
  id: 'p1',
  name: 'P1',
  kind: 'browser' as const,
  capacity: 2,
  workers: 2,
  enabled: true,
  online: true,
}

class Socket {
  static OPEN = 1
  static latest: Socket
  readyState = 1
  bufferedAmount = 0
  sent: string[] = []
  onmessage?: (event: { data: string }) => void
  constructor() {
    Socket.latest = this
  }
  send(text: string) {
    this.sent.push(text)
  }
  close() {
    this.readyState = 3
  }
}

class ScanWorker {
  static all: ScanWorker[] = []
  posted: SearchWorkerRequest[] = []
  terminated = false
  onmessage?: (event: { data: unknown }) => void
  onerror?: () => void
  constructor() {
    ScanWorker.all.push(this)
  }
  postMessage(message: SearchWorkerRequest) {
    this.posted.push(message)
  }
  terminate() {
    this.terminated = true
  }
  start() {
    const message = this.posted.at(-1)
    if (message?.type !== 'search:start') throw new Error('No scan')
    return message
  }
  tested(scanned: number, ...found: number[]) {
    const matches = found.map((value) => ({
      value,
      code: seedToCode(value),
      selectedTrinket: null,
    }))
    const { sessionId } = this.start()
    this.onmessage?.({
      data: { type: 'search:progress', sessionId, scanned: [scanned], matches },
    })
  }
  done() {
    const { sessionId } = this.start()
    this.onmessage?.({ data: { type: 'search:done', sessionId } })
  }
}

const original = globalThis.WebSocket
const calls: unknown[] = []
const gpu: HelperGpu = {
  attach: () => calls.push('attach'),
  detach: () => calls.push('detach'),
  use: (query) => {
    calls.push(query)
    return -77
  },
  timedOut: (message) => calls.push(message),
  rest: () => calls.push('rest'),
  close: () => calls.push('close'),
}
let helper: Helper

beforeEach(() => {
  jest.useFakeTimers()
  Object.assign(globalThis, { WebSocket: Socket })
  ScanWorker.all = []
  calls.length = 0
  join(gpu)
})
afterEach(() => {
  helper.close()
  Object.assign(globalThis, { WebSocket: original })
  jest.useRealTimers()
})

function join(borrowed?: HelperGpu, room?: string) {
  helper = new Helper(
    { origin: 'https://host.example', engine: 'e', room },
    { role: 'resume', token: 'a'.repeat(32), capacity: 2 },
    () => new ScanWorker() as unknown as Worker,
    () => {},
    borrowed
  )
  receive({ type: 'paired', peer, token: 'a'.repeat(32) })
}
const receive = (event: unknown) =>
  Socket.latest.onmessage?.({ data: JSON.stringify(event) })
const reports = () =>
  Socket.latest.sent
    .map((text) => JSON.parse(text) as Report)
    .filter((report): report is Progress => report.type === 'progress')

/** Issues a lease as a controller does, and returns it with the worker. */
function assign(slot = 0, size = SEEDS) {
  const lease = new r.Ranges([
    { startSeed: 1_000, endSeedExclusive: 1e9 },
  ]).take('p1', slot, size, performance.now())
  if (!lease) throw new Error('No lease')
  const { job, range } = lease
  receive({ type: 'scan', job, slot, range, queryJson })
  const worker = ScanWorker.all.at(-1)
  if (!worker) throw new Error('No worker')
  return { lease, worker }
}

const refused = (lease: r.Lease, report: Progress, at = performance.now()) =>
  r.implausibleRemoteSpeed(lease, report, false, at)

it('stays below the speed a room refuses, with a margin', () => {
  expect(UNTIMED_SEEDS).toBeLessThanOrEqual(r.VELOCITY_MIN_SEEDS)
  expect(ROOM_PACE.seedsPerSecond).toBeLessThanOrEqual(
    r.MAX_REMOTE_VELOCITY * 0.9
  )
  for (const size of [UNTIMED_SEEDS, 65_536, SEEDS]) {
    const { lease, worker } = assign(0, size)
    const issued = performance.now()
    worker.tested(size)
    worker.done()
    const before = reports().length
    while (reports().length === before) jest.advanceTimersByTime(1)
    const report = reports().at(-1) as Progress
    expect(report).toMatchObject({ job: lease.job, to: 1_000 + size })
    expect(refused(lease, report)).toBe(false)
    // Even to a clock that runs 5% slow.
    const elapsed = performance.now() - issued
    expect(refused(lease, report, issued + elapsed * 0.95)).toBe(false)
  }
})

it('reports slow and tiny work at once', () => {
  const tiny = assign(0, UNTIMED_SEEDS - 1)
  tiny.worker.tested(UNTIMED_SEEDS - 1)
  expect(reports()).toHaveLength(1)
  const { worker } = assign()
  jest.advanceTimersByTime(1_000)
  worker.tested(SEEDS)
  expect(reports()).toHaveLength(2)
})

it('sends a match at once, with the seeds held before it', () => {
  const { lease, worker } = assign()
  worker.tested(500_000)
  expect(reports()).toEqual([])
  worker.tested(600_000, 501_234)
  expect(reports()).toMatchObject([
    { from: 1_000, to: 601_000, matches: [{ value: 501_234 }] },
  ])
  expect(refused(lease, reports()[0] as Progress)).toBe(false)
  worker.tested(SEEDS)
  worker.done()
  expect(reports()).toHaveLength(1)
  jest.advanceTimersByTime(300)
  expect(reports()[1]).toMatchObject({ from: 601_000, to: 1_000 + SEEDS })
  expect(reports()).toHaveLength(2)
})

it('paces each slot by its own lease', () => {
  const first = assign(0)
  jest.advanceTimersByTime(200)
  const second = assign(1)
  first.worker.tested(SEEDS)
  second.worker.tested(SEEDS)
  jest.advanceTimersByTime(60)
  expect(reports().map(({ job }) => job)).toEqual([first.lease.job])
  jest.advanceTimersByTime(200)
  expect(reports()).toHaveLength(2)
})

it.each([
  ['a stop', () => receive({ type: 'stop', slot: 0 })],
  [
    'a pause',
    () => receive({ type: 'settings', peer: { ...peer, enabled: false } }),
  ],
  ['leaving', () => helper.close(true)],
])('drops a held report on %s', (_, end) => {
  const { worker } = assign()
  worker.tested(SEEDS)
  end()
  expect(worker.terminated).toBe(true)
  jest.advanceTimersByTime(5_000)
  expect(reports()).toEqual([])
})

it('keeps a finished lease when its worker crashes while it is held', () => {
  const { worker } = assign()
  worker.tested(SEEDS)
  worker.onerror?.()
  jest.advanceTimersByTime(300)
  expect(reports()).toHaveLength(1)
  expect(Socket.latest.sent.join()).not.toContain('failed')
})

it('batches cloud progress as before, and paces the end of a lease', () => {
  helper.close()
  join(undefined, 'w'.repeat(24))
  const { worker } = assign()
  worker.tested(100_000)
  jest.advanceTimersByTime(100)
  worker.tested(SEEDS)
  jest.advanceTimersByTime(140)
  expect(reports()).toEqual([])
  jest.advanceTimersByTime(20)
  expect(reports()).toMatchObject([{ from: 1_000, to: 1_000 + SEEDS }])
})

it('lends the GPU to every scan and lets go of it with the workers', () => {
  const { worker } = assign(0)
  const second = assign(1)
  expect(calls).toEqual(['attach', queryJson, 'attach', queryJson])
  expect(worker.start().gpuSessionId).toBe(-77)
  const timeout = { type: 'gpu:timeout', sessionId: -77 }
  second.worker.onmessage?.({ data: timeout })
  expect(calls.at(-1)).toEqual(timeout)
  calls.length = 0
  receive({ type: 'stop', slot: 0 })
  expect(calls).toEqual(['detach'])
  receive({ type: 'stop' })
  expect(calls).toEqual(['detach', 'detach', 'rest'])
  helper.close()
  expect(calls.at(-1)).toBe('close')
})

it('works without a GPU to borrow', () => {
  helper.close()
  join()
  expect(assign().worker.start().gpuSessionId).toBeUndefined()
})
