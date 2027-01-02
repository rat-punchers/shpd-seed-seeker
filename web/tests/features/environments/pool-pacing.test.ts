import { afterEach, beforeEach, expect, it, jest } from 'bun:test'
import {
  GUILD_PACE,
  UNTIMED_SEEDS,
} from '../../../src/features/environments/pacing'
import {
  MAX_PACKET_MATCHES,
  type PacketResult,
  PoolPacketRunner,
} from '../../../src/features/environments/pool-packet-runner'
import { MAX_POOL_PACKET_SEEDS } from '../../../src/features/environments/pool-protocol'
import { seedToCode } from '../../../src/features/environments/protocol'
import type { HelperGpu } from '../../../src/features/search/gpu-loan'
import type { SearchWorkerRequest } from '../../../src/features/search/protocol'
import { PoolScheduler } from '../../../worker/pool-scheduler'
import {
  MAX_VOLUNTEER_RATE,
  type VolunteerAttachment,
} from '../../../worker/pool-state'

class ScanWorker extends EventTarget {
  static all: ScanWorker[] = []
  posted: SearchWorkerRequest[] = []
  terminated = false
  constructor() {
    super()
    ScanWorker.all.push(this)
  }
  postMessage(message: SearchWorkerRequest) {
    this.posted.push(message)
  }
  terminate() {
    this.terminated = true
  }
  start() {
    const start = this.posted.findLast(({ type }) => type === 'search:start')
    if (start?.type !== 'search:start') throw new Error('No scan')
    return start
  }
  emit(type: string, scanned?: number, found: number[] = []) {
    const { sessionId, segments } = this.start()
    const [range] = segments
    if (!range) throw new Error('No range')
    const matches = found.map((value) => ({
      value,
      code: seedToCode(value),
      selectedTrinket: null,
    }))
    const all = range.endSeedExclusive - range.startSeed
    this.dispatchEvent(
      new MessageEvent('message', {
        data: { type, sessionId, scanned: [scanned ?? all], matches },
      })
    )
  }
}

const original = globalThis.Worker
const calls: string[] = []
const gpu: HelperGpu = {
  attach: () => calls.push('attach'),
  detach: () => calls.push('detach'),
  use: (query) => {
    calls.push(`use ${query}`)
    return -5
  },
  timedOut: () => calls.push('timedOut'),
  rest: () => calls.push('rest'),
  close: () => calls.push('close'),
}
let done: PacketResult[]
let failed: number[]
let runner: PoolPacketRunner

beforeEach(() => {
  jest.useFakeTimers()
  Object.assign(globalThis, { Worker: ScanWorker })
  ScanWorker.all = []
  calls.length = 0
  done = []
  failed = []
  runner = new PoolPacketRunner(
    (result) => done.push(result),
    (_, lease) => failed.push(lease),
    gpu
  )
})
afterEach(() => {
  runner.teardown()
  Object.assign(globalThis, { Worker: original })
  jest.useRealTimers()
})

const run = (size: number, workers = 2, query = '{}', lease = 1) =>
  runner.run('job', lease, 0, size, query, workers)
const finish = () => {
  for (const worker of ScanWorker.all) worker.emit('search:done')
}

it('keeps an instant volunteer out of quarantine, packet after packet', () => {
  expect(GUILD_PACE.seedsPerSecond).toBeLessThanOrEqual(
    MAX_VOLUNTEER_RATE * 0.8
  )
  const guild = new PoolScheduler()
  guild.addJob('job', 'searcher', '{}', 0, 1e-9, Date.now())
  const vol: VolunteerAttachment = {
    kind: 'volunteer',
    id: 'v',
    cores: 8,
    hasGpu: false,
    rate: 0,
    canariesPassed: 1,
    nextCanaryAt: 1_000,
    packetsDone: 0,
  }
  let largest = 0
  for (let packet = 0; packet < 12; packet++) {
    const issued = Date.now()
    const work = guild.issueLease(vol, 1, issued)
    if (!work) throw new Error('No lease')
    const { jobId, leaseId, startSeed, endSeedExclusive } = work.lease
    largest = Math.max(largest, endSeedExclusive - startSeed)
    runner.run(jobId, leaseId, startSeed, endSeedExclusive, '{}', 2)
    finish()
    while (done.length === packet) jest.advanceTimersByTime(1)
    const report = done[packet] as PacketResult
    expect(report.elapsedMs).toBe(Date.now() - issued)
    // The guild's clock may be 20 ms behind.
    const outcome = guild.completeLease(vol, report, Date.now() - 20)
    expect(outcome).toMatchObject({ ok: true, tested: report.to - report.from })
  }
  expect(largest).toBe(MAX_POOL_PACKET_SEEDS)
  expect(vol.quarantined).toBeUndefined()
})

it('reports slow and tiny packets at once', () => {
  run(UNTIMED_SEEDS - 1)
  finish()
  expect(done).toHaveLength(1)
  run(MAX_POOL_PACKET_SEEDS)
  jest.advanceTimersByTime(600)
  finish()
  expect(done).toHaveLength(2)
})

it('drops a held packet when it is aborted or replaced', () => {
  run(MAX_POOL_PACKET_SEEDS)
  finish()
  expect(runner.activeJobId).toBe('job')
  runner.rest()
  jest.advanceTimersByTime(5_000)
  expect(done).toEqual([])
  run(MAX_POOL_PACKET_SEEDS)
  finish()
  run(MAX_POOL_PACKET_SEEDS, 2, '{}', 2)
  finish()
  jest.advanceTimersByTime(5_000)
  expect(done.map(({ leaseId }) => leaseId)).toEqual([2])
  expect(failed).toEqual([])
})

it('holds a packet cut short at its match limit, and ignores late news', () => {
  const size = MAX_POOL_PACKET_SEEDS
  run(size, 1)
  const [worker] = ScanWorker.all
  const found = Array.from(
    { length: MAX_PACKET_MATCHES + 9 },
    (_, i) => i * 4_000
  )
  worker?.emit('search:progress', size - 1, found)
  expect(worker?.posted.at(-1)?.type).toBe('search:stop')
  worker?.emit('search:stopped')
  worker?.dispatchEvent(new Event('error'))
  expect(done).toEqual([])
  const to = MAX_PACKET_MATCHES * 4_000
  jest.advanceTimersByTime((to * 1_000) / MAX_VOLUNTEER_RATE)
  expect(done).toEqual([])
  jest.advanceTimersByTime(200)
  expect(done).toMatchObject([{ from: 0, to }])
  expect(done[0]?.matches).toHaveLength(MAX_PACKET_MATCHES)
  expect(failed).toEqual([])
})

it('gives an early partial packet the time the guild asks for', () => {
  run(10_000, 2)
  const [first, second] = ScanWorker.all
  first?.emit('search:progress', 1_000, [7])
  second?.emit(
    'search:progress',
    5_000,
    Array.from({ length: MAX_PACKET_MATCHES }, (_, i) => 5_000 + i)
  )
  jest.advanceTimersByTime(500)
  expect(done).toEqual([])
  jest.advanceTimersByTime(60)
  expect(done).toMatchObject([{ from: 0, to: 1_000, matches: [{ value: 7 }] }])
})

it('borrows the GPU across packets and lets go of it at the end', () => {
  run(100)
  expect(ScanWorker.all[1]?.start().gpuSessionId).toBe(-5)
  finish()
  run(100, 2, '{"b":1}')
  expect(calls).toEqual(['attach', 'attach', 'use {}', 'use {"b":1}'])
  ScanWorker.all[0]?.emit('gpu:timeout')
  expect(calls.at(-1)).toBe('timedOut')
  runner.rest()
  expect(calls.at(-1)).toBe('rest')
  runner.teardown()
  expect(calls.slice(-3)).toEqual(['detach', 'detach', 'close'])
  expect(ScanWorker.all.every(({ terminated }) => terminated)).toBe(true)
})
