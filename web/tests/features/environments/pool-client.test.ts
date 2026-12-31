import { afterEach, beforeEach, describe, expect, it, spyOn } from 'bun:test'
import {
  $poolBoostStatus,
  PoolBoostClient,
} from '../../../src/features/environments/pool-boost'
import {
  $poolVolunteer,
  cachePoolQuery,
  MAX_CACHED_QUERIES,
  MAX_PACKET_MATCH_BYTES,
  MAX_PACKET_MATCHES,
  type PacketResult,
  PoolPacketRunner,
} from '../../../src/features/environments/pool-packet-runner'
import { MAX_POOL_QUERY_BYTES } from '../../../src/features/environments/pool-protocol'
import { PoolVolunteerManager } from '../../../src/features/environments/pool-volunteer'
import { seedToCode } from '../../../src/features/environments/protocol'

class Emitter {
  private map = new Map<string, Set<(ev: unknown) => void>>()
  addEventListener(type: string, fn: (ev: unknown) => void) {
    const set = this.map.get(type) ?? new Set()
    set.add(fn)
    this.map.set(type, set)
  }
  emit(type: string, ev: unknown = {}) {
    for (const fn of this.map.get(type) ?? []) fn(ev)
  }
}

class MockWorker extends Emitter {
  static instances: MockWorker[] = []
  posted: unknown[] = []
  terminated = false
  constructor() {
    super()
    MockWorker.instances.push(this)
  }
  postMessage(msg: unknown) {
    this.posted.push(msg)
  }
  terminate() {
    this.terminated = true
  }
}

class MockSocket extends Emitter {
  static readonly OPEN = 1
  static readonly CLOSED = 3
  static instances: MockSocket[] = []
  readyState = MockSocket.OPEN
  sent: string[] = []
  constructor(readonly url: string) {
    super()
    MockSocket.instances.push(this)
  }
  send(data: string) {
    this.sent.push(data)
  }
  close() {
    this.readyState = MockSocket.CLOSED
  }
}

const saved = {
  Worker: globalThis.Worker,
  WebSocket: globalThis.WebSocket,
  fetch: globalThis.fetch,
}
const initialVol = $poolVolunteer.state
const setUrl = (url: string) =>
  (
    window as unknown as { happyDOM?: { setURL: (u: string) => void } }
  ).happyDOM?.setURL(url)

beforeEach(() => {
  setUrl('https://example.test/')
  MockWorker.instances = []
  MockSocket.instances = []
  Object.assign(globalThis, { Worker: MockWorker, WebSocket: MockSocket })
})

afterEach(() => {
  Object.assign(globalThis, saved)
  $poolBoostStatus.set({ phase: 'idle', helpers: 0, rate: 0, tested: 0 })
  $poolVolunteer.set({ ...initialVol, workers: 2 })
})

describe('PoolPacketRunner', () => {
  it('treats search:stopped and worker error as failed and replaces crashed workers', () => {
    const done: PacketResult[] = []
    const failed: [string, number][] = []
    const runner = new PoolPacketRunner(
      (r) => done.push(r),
      (j, l) => failed.push([j, l])
    )
    runner.run('job-1', 7, 0, 100, '{}', 1)
    const w1 = MockWorker.instances[0]
    if (!w1) throw new Error('Expected worker')
    const s = (w1.posted[0] as { sessionId: number }).sessionId
    w1.emit('message', {
      data: { type: 'search:stopped', sessionId: s, scanned: [50] },
    })
    expect(done).toEqual([])
    expect(failed).toEqual([['job-1', 7]])
    runner.run('job-crash', 3, 0, 100, '{}', 1)
    w1.emit('error', {})
    expect(w1.terminated).toBe(true)
    expect(failed).toEqual([
      ['job-1', 7],
      ['job-crash', 3],
    ])
    runner.run('job-next', 4, 0, 100, '{}', 1)
    expect(MockWorker.instances).toHaveLength(2)
    runner.teardown()
  })

  it('fails on unsatisfiable scanned:[0] and caps overflowing matches to contiguous partial onDone', () => {
    const done: PacketResult[] = []
    const failed: [string, number][] = []
    const runner = new PoolPacketRunner(
      (r) => done.push(r),
      (j, l) => failed.push([j, l])
    )
    runner.run('job-unsat', 9, 0, 500, '{}', 2)
    for (const w of MockWorker.instances) {
      const { sessionId } = w.posted[0] as { sessionId: number }
      w.emit('message', {
        data: { type: 'search:done', sessionId, scanned: [0] },
      })
    }
    expect(done).toEqual([])
    expect(failed).toEqual([['job-unsat', 9]])

    runner.run('job-many', 1, 0, 1000, '{}', 1)
    const w = MockWorker.instances[0]
    if (!w) throw new Error('Expected worker')
    const s1 = (w.posted.at(-1) as { sessionId: number }).sessionId
    const tooMany = Array.from({ length: MAX_PACKET_MATCHES + 1 }, (_, i) => ({
      code: seedToCode(i),
      value: i,
      selectedTrinket: null,
    }))
    w.emit('message', {
      data: {
        type: 'search:progress',
        sessionId: s1,
        scanned: [500],
        matches: tooMany,
      },
    })
    expect(done[0]).toMatchObject({ jobId: 'job-many', from: 0, to: 256 })
    expect(done[0]?.matches).toHaveLength(MAX_PACKET_MATCHES)

    runner.run('job-bytes', 2, 0, 1000, '{}', 1)
    const s2 = (w.posted.at(-1) as { sessionId: number }).sessionId
    w.emit('message', {
      data: {
        type: 'search:progress',
        sessionId: s2,
        scanned: [10],
        matches: [
          {
            code: 'A'.repeat(MAX_PACKET_MATCH_BYTES),
            value: 0,
            selectedTrinket: null,
          },
        ],
      },
    })
    expect(failed).toEqual([
      ['job-unsat', 9],
      ['job-bytes', 2],
    ])
    runner.teardown()
  })
})

describe('cachePoolQuery', () => {
  it('enforces 256 LRU default, keeps active job, and rejects >64 KiB queries', () => {
    expect(MAX_CACHED_QUERIES).toBe(256)
    const queries = new Map<string, string>()
    cachePoolQuery(queries, 'j1', '{"q":1}', 'j1', 3)
    cachePoolQuery(queries, 'j2', '{"q":2}', 'j1', 3)
    cachePoolQuery(queries, 'j3', '{"q":3}', 'j1', 3)
    cachePoolQuery(queries, 'j4', '{"q":4}', 'j1', 3)
    expect(queries.size).toBe(3)
    expect(queries.has('j1')).toBe(true)
    expect(queries.has('j2')).toBe(false)
    expect(queries.has('j4')).toBe(true)
    const huge = 'x'.repeat(MAX_POOL_QUERY_BYTES + 1)
    expect(cachePoolQuery(queries, 'big', huge)).toBeUndefined()
    expect(queries.has('big')).toBe(false)
  })
})

const emitJson = (ws: MockSocket | undefined, payload: unknown) =>
  ws?.emit('message', { data: JSON.stringify(payload) })

describe('PoolVolunteerManager', () => {
  it('uses 45s idle ping, keeps backoff until welcome, and reconnects after active packet on setWorkers', () => {
    const intervals: number[] = []
    const timeouts: { fn: () => void; ms: number }[] = []
    const setInt = spyOn(globalThis, 'setInterval').mockImplementation(((
      _f: unknown,
      ms?: number
    ) => {
      intervals.push(ms ?? 0)
      return 1
    }) as unknown as typeof setInterval)
    const setTo = spyOn(globalThis, 'setTimeout').mockImplementation(((
      fn: () => void,
      ms?: number
    ) => {
      timeouts.push({ fn, ms: ms ?? 0 })
      return 1
    }) as unknown as typeof setTimeout)
    const rand = spyOn(Math, 'random').mockReturnValue(0.5)
    const manager = new PoolVolunteerManager()
    try {
      manager.start()
      const ws1 = MockSocket.instances[0]
      ws1?.emit('open')
      expect(intervals).toContain(45_000)
      ws1?.emit('close', { code: 1006, reason: '' })
      expect(timeouts.at(-1)?.ms).toBe(1_000)
      timeouts.at(-1)?.fn()
      const ws2 = MockSocket.instances[1]
      ws2?.emit('open')
      ws2?.emit('close', { code: 1006, reason: '' })
      expect(timeouts.at(-1)?.ms).toBe(2_000)
      timeouts.at(-1)?.fn()
      const ws3 = MockSocket.instances[2]
      ws3?.emit('open')
      emitJson(ws3, {
        type: 'welcome',
        id: 'v1',
        volunteers: 1,
        searches: 1,
        packetMs: 1000,
      })
      emitJson(ws3, {
        type: 'work',
        jobId: 'job-a',
        leaseId: 1,
        startSeed: 0,
        endSeedExclusive: 64,
        queryJson: '{"requirements":[{"kind":"ring"}]}',
      })
      manager.setWorkers(4)
      expect(MockSocket.instances).toHaveLength(3)
      for (const w of MockWorker.instances) {
        const { sessionId } = w.posted[0] as { sessionId: number }
        w.emit('message', {
          data: { type: 'search:done', sessionId, scanned: [32] },
        })
      }
      expect(MockSocket.instances).toHaveLength(4)
      const ws4 = MockSocket.instances[3]
      ws4?.emit('open')
      const hello = JSON.parse(ws4?.sent[0] ?? '{}') as { cores: number }
      expect(hello.cores).toBe(4)
    } finally {
      manager.stop()
      setInt.mockRestore()
      setTo.mockRestore()
      rand.mockRestore()
    }
  })
})

describe('PoolBoostClient', () => {
  it('preserves server error status and closes socket on server error', async () => {
    Object.assign(globalThis, {
      fetch: async () =>
        new Response(JSON.stringify({ challenge: 'abc', bits: 1 })),
    })
    const client = new PoolBoostClient(
      1,
      1,
      '{"requirements":[{"kind":"ring"}]}',
      0,
      1e-9,
      () => {},
      'https://example.test'
    )
    await Bun.sleep(20)
    const ws = MockSocket.instances.at(-1)
    ws?.emit('open')
    emitJson(ws, { type: 'error', message: 'Pool is busy, try again soon' })
    expect(ws?.readyState).toBe(MockSocket.CLOSED)
    ws?.emit('close', { code: 1000, reason: '' })
    expect($poolBoostStatus.get()).toMatchObject({
      phase: 'error',
      error: 'Pool is busy, try again soon',
    })
    client.stop()
  })
})
