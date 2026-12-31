import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  spyOn,
} from 'bun:test'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  Helper,
  TASK_WATCHDOG_MS,
} from '../../../src/features/environments/helper'
import { $poolVolunteer } from '../../../src/features/environments/pool-packet-runner'
import { MAX_POOL_QUERY_BYTES } from '../../../src/features/environments/pool-protocol'
import {
  HEALTHY_SESSION_MS,
  MAX_UNOPENED_FAILURES,
  PoolVolunteerManager,
} from '../../../src/features/environments/pool-volunteer'
import type {
  Assignment,
  Environment,
  HostRequest,
} from '../../../src/features/environments/protocol'
import {
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import { loadEngine } from '../../engine/engine'
import { baseQuery, installStubWorkers, waitForFilter } from '../search/harness'

class MockSocket {
  static readonly OPEN = 1
  static instances: MockSocket[] = []
  readyState = 1
  sent: string[] = []
  onopen?: () => void
  onmessage?: (ev: { data: string }) => void
  private map = new Map<string, Set<(ev: unknown) => void>>()
  constructor(readonly url: string | URL) {
    MockSocket.instances.push(this)
  }
  addEventListener(t: string, fn: (ev: unknown) => void) {
    const s = this.map.get(t) ?? new Set()
    s.add(fn)
    this.map.set(t, s)
  }
  emit(t: string, ev: unknown = {}) {
    for (const fn of this.map.get(t) ?? []) fn(ev)
  }
  send = (data: string) => this.sent.push(data)
  close = () => {
    this.readyState = 3
  }
}

const savedWs = globalThis.WebSocket
const savedController = controller.state
const initialVol = $poolVolunteer.state
const emitMsg = (ws: MockSocket | undefined, payload: unknown) =>
  ws?.emit('message', { data: JSON.stringify(payload) })
const peer = (id: string): Environment => ({
  id,
  name: id,
  kind: 'browser',
  capacity: 1,
  workers: 1,
  online: true,
  enabled: true,
})
const mockTimers = (timers: { fn: () => void; ms: number }[]) =>
  spyOn(globalThis, 'setTimeout').mockImplementation(((
    fn: () => void,
    ms?: number
  ) => {
    timers.push({ fn, ms: ms ?? 0 })
    return timers.length
  }) as unknown as typeof setTimeout)

beforeAll(loadEngine)
beforeEach(() => {
  ;(
    window as unknown as { happyDOM?: { setURL: (url: string) => void } }
  ).happyDOM?.setURL('https://example.test/')
  MockSocket.instances = []
  Object.assign(globalThis, { WebSocket: MockSocket })
})
afterEach(() => {
  Object.assign(globalThis, { WebSocket: savedWs })
  controller.set(savedController)
  $contributions.set(undefined)
  $poolVolunteer.set({ ...initialVol, workers: 2 })
})

describe('PoolVolunteerManager reconnect hardening', () => {
  it('stops on 4001, caps unopened 1006s at 6, requires 15s healthy session, rejects >64 KiB work', () => {
    const timers: { fn: () => void; ms: number }[] = []
    let now = 100_000
    const setTo = mockTimers(timers)
    const setInt = spyOn(globalThis, 'setInterval').mockImplementation(
      (() => 1) as unknown as typeof setInterval
    )
    const rand = spyOn(Math, 'random').mockReturnValue(0.5)
    const dateNow = spyOn(Date, 'now').mockImplementation(() => now)
    const mgr = new PoolVolunteerManager()
    const welcome = {
      type: 'welcome',
      id: 'v1',
      volunteers: 1,
      searches: 0,
      packetMs: 1000,
    }
    const closeLast = (code: number, reason = '') =>
      MockSocket.instances.at(-1)?.emit('close', { code, reason })
    const openWelcome = () => {
      const ws = MockSocket.instances.at(-1)
      ws?.emit('open')
      emitMsg(ws, welcome)
      return ws
    }
    try {
      mgr.start()
      closeLast(4001, 'Bad frame')
      expect($poolVolunteer.state).toMatchObject({
        active: false,
        status: 'error',
      })
      expect(timers).toHaveLength(0)

      mgr.start()
      for (let i = 0; i < MAX_UNOPENED_FAILURES; i++) {
        closeLast(1006)
        if (i < MAX_UNOPENED_FAILURES - 1) timers.at(-1)?.fn()
      }
      expect($poolVolunteer.state).toMatchObject({
        active: false,
        status: 'error',
      })
      expect(timers).toHaveLength(MAX_UNOPENED_FAILURES - 1)

      timers.length = 0
      mgr.stop()
      mgr.start()
      closeLast(1006)
      expect(timers.at(-1)?.ms).toBe(1_000)
      timers.at(-1)?.fn()
      openWelcome()
      now += 5_000
      closeLast(1006)
      expect(timers.at(-1)?.ms).toBe(2_000)

      timers.at(-1)?.fn()
      openWelcome()
      now += HEALTHY_SESSION_MS
      closeLast(1006)
      expect(timers.at(-1)?.ms).toBe(1_000)

      timers.at(-1)?.fn()
      const ws4 = openWelcome()
      emitMsg(ws4, {
        type: 'work',
        jobId: 'huge',
        leaseId: 42,
        startSeed: 0,
        endSeedExclusive: 64,
        queryJson: 'x'.repeat(MAX_POOL_QUERY_BYTES + 1),
      })
      expect(ws4?.sent.at(-1)).toBe(
        JSON.stringify({ type: 'failed', jobId: 'huge', leaseId: 42 })
      )
    } finally {
      mgr.stop()
      for (const s of [setTo, setInt, rand, dateNow]) s.mockRestore()
    }
  })
})

describe('Helper task watchdog', () => {
  it('cancels a runaway scan after TASK_WATCHDOG_MS and reports failed', () => {
    const timeouts: { fn: () => void; ms: number }[] = []
    const setTo = mockTimers(timeouts)
    let terminated = 0
    const helper = new Helper(
      { origin: 'https://host.example', engine: 'e1' },
      { role: 'resume', token: 'a'.repeat(32), capacity: 1 },
      () =>
        ({
          postMessage() {},
          terminate: () => terminated++,
        }) as unknown as Worker,
      () => {}
    )
    try {
      const ws = MockSocket.instances.at(-1)
      ws?.onopen?.()
      const sendEv = (ev: unknown) =>
        ws?.onmessage?.({ data: JSON.stringify(ev) })
      sendEv({ type: 'paired', peer: peer('p1'), token: 'a'.repeat(32) })
      sendEv({
        type: 'scan',
        slot: 0,
        job: -5,
        range: { startSeed: 0, endSeedExclusive: 128 },
        queryJson: '{"requirements":[{"kind":"ring"}]}',
      })
      const watchdog = timeouts.find((t) => t.ms === TASK_WATCHDOG_MS)
      expect(watchdog).toBeDefined()
      watchdog?.fn()
      expect(terminated).toBe(1)
      expect(ws?.sent.at(-1)).toBe(JSON.stringify({ type: 'failed', job: -5 }))
    } finally {
      helper.close()
      setTo.mockRestore()
    }
  })
})

describe('ClusterScan quarantine & velocity checks', () => {
  installStubWorkers()

  it('retains quarantine across reconnect and rejects impossible-speed empty claims', async () => {
    const sent: Assignment[] = []
    const sendSpy = spyOn(controller, 'send').mockImplementation(
      (msg: HostRequest) => {
        if (msg.type === 'send' && msg.command.type === 'scan')
          sent.push(msg.command)
      }
    )
    const bad = peer('bad')
    const coord = new SearchCoordinator(100_000)
    searchStore.setState((s) => ({
      ...s,
      query: baseQuery,
      queryJson: JSON.stringify(baseQuery),
      state: 'cancelled',
      segments: [[{ startSeed: 0, endSeedExclusive: 100_000 }]],
    }))
    controller.set({ status: 'online', local: false, peers: [bad] })
    let now = 1_000
    const clock = spyOn(performance, 'now').mockImplementation(() => now)
    try {
      coord.start(baseQuery, 1)
      await waitForFilter()
      const rep = (t: Assignment) =>
        controller.report?.(bad.id, {
          type: 'progress',
          job: t.job,
          from: t.range.startSeed,
          to: t.range.endSeedExclusive,
          matches: [],
        })
      for (const size of [256, 1_024]) {
        const t = sent.at(-1)
        if (!t) throw new Error('Expected assignment')
        expect(t.range.endSeedExclusive - t.range.startSeed).toBe(size)
        now += 500
        rep(t)
      }
      const fast = sent.at(-1)
      if (!fast) throw new Error('Expected 4096 assignment')
      expect(fast.range.endSeedExclusive - fast.range.startSeed).toBe(4_096)
      const before = sent.length
      rep(fast)
      expect($contributions.get()?.byId.bad?.error).toBe('Implausible speed')
      controller.setState((s) => ({ ...s, peers: [{ ...bad, online: false }] }))
      controller.setState((s) => ({ ...s, peers: [{ ...bad, online: true }] }))
      expect($contributions.get()?.byId.bad?.error).toBe('Implausible speed')
      expect(sent).toHaveLength(before)
    } finally {
      coord.cancel()
      clock.mockRestore()
      sendSpy.mockRestore()
    }
  })
})
