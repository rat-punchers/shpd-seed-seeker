import { afterEach, beforeEach, describe, expect, it, jest } from 'bun:test'
import { CONFIG } from '../../../src/config'
import { Meter } from '../../../src/features/environments/activity'
import { ClusterScan } from '../../../src/features/environments/cluster-scan'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import { Helper } from '../../../src/features/environments/helper'
import {
  type Environment,
  seedToCode,
} from '../../../src/features/environments/protocol'
import {
  initialCoordinatorState,
  RESULT_CAP,
} from '../../../src/features/search/coordinator-state'
import { WorkerPool } from '../../../src/features/search/pool'
import { searchStore } from '../../../src/features/search/store'
import {
  resetResultsTabs,
  saveResultsTabs,
} from '../../../src/features/search/tabs'
import { decodeTabs, encodeTabs } from '../../../src/features/search/tabs-codec'

describe('slow-query meter, helper splitting, query guard, and multi-tab flush/reload', () => {
  const originalState = controller.state
  const key = CONFIG.storageKeys.resultsTabs

  beforeEach(() => {
    resetResultsTabs()
    localStorage.removeItem(key)
  })
  afterEach(() => {
    controller.set(originalState)
    $contributions.set(undefined)
    resetResultsTabs()
    localStorage.removeItem(key)
    jest.useRealTimers()
  })

  it('retains the baseline sample for slow queries >5s and zeros when inactive', () => {
    const meter = new Meter()
    meter.add(8, 0, 1_000)
    expect(meter.read(true, 7_000).rate).toBe(0)
    meter.add(8, 0, 8_000)
    expect(meter.read(true, 8_000).rate).toBeCloseTo(8 / 7, 5)
    expect(meter.read(false, 9_000).rate).toBe(0)
  })

  it('splits large helper progress flushes and sends leave when closing while reconnecting', () => {
    const savedWs = globalThis.WebSocket
    const sent: string[] = []
    let socket!: {
      readyState: number
      onopen?: () => void
      onmessage?: (e: { data: string }) => void
      close(): void
    }
    class MockWS {
      static CONNECTING = 0
      static OPEN = 1
      readyState = 1
      onopen?: () => void
      onmessage?: (e: { data: string }) => void
      constructor() {
        socket = this
      }
      send(text: string) {
        sent.push(text)
      }
      close() {
        this.readyState = 3
      }
    }
    let sessionId: number | undefined
    let workerListener: ((e: MessageEvent) => void) | undefined
    Object.assign(globalThis, { WebSocket: MockWS })
    try {
      const peer: Environment = {
        id: 'h1',
        name: 'H1',
        kind: 'browser',
        capacity: 1,
        workers: 1,
        enabled: true,
        online: true,
      }
      const helper = new Helper(
        { origin: 'http://127.0.0.1:46003', engine: 'e' },
        { role: 'resume', token: 'a'.repeat(32), capacity: 1 },
        () =>
          ({
            set onmessage(fn: (e: MessageEvent) => void) {
              workerListener = fn
            },
            postMessage(message: { sessionId: number }) {
              sessionId = message.sessionId
            },
            terminate() {},
          }) as unknown as Worker,
        () => {}
      )
      socket.onopen?.()
      socket.onmessage?.({
        data: JSON.stringify({ type: 'paired', peer, token: 'a'.repeat(32) }),
      })
      socket.onmessage?.({
        data: JSON.stringify({
          type: 'scan',
          slot: 0,
          job: -5,
          range: { startSeed: 0, endSeedExclusive: 2_000 },
          queryJson: '{"requirements":[{"kind":"ring"}]}',
        }),
      })
      sent.length = 0
      const matches = Array.from({ length: RESULT_CAP + 200 }, (_, i) => ({
        value: i,
        code: seedToCode(i),
        selectedTrinket: null,
      }))
      workerListener?.({
        data: {
          type: 'search:progress',
          sessionId,
          scanned: [2_000],
          matches,
        },
      } as MessageEvent)
      const reports = sent.map((text) => JSON.parse(text))
      expect(reports).toHaveLength(2)
      expect(reports[0]).toMatchObject({ from: 0, to: RESULT_CAP })
      expect(reports[0].matches).toHaveLength(RESULT_CAP)
      expect(reports[1]).toMatchObject({ from: RESULT_CAP, to: 2_000 })
      expect(reports[1].matches).toHaveLength(200)

      // Closing with forget=true while CONNECTING sends leave once paired.
      sent.length = 0
      socket.readyState = 0
      helper.close(true)
      socket.readyState = 1
      socket.onopen?.()
      socket.onmessage?.({
        data: JSON.stringify({ type: 'paired', peer, token: 'a'.repeat(32) }),
      })
      expect(sent.map((t) => JSON.parse(t).type)).toContain('leave')
    } finally {
      Object.assign(globalThis, { WebSocket: savedWs })
    }
  })

  it('guards oversized queryJson before dispatching remote scan assignments', () => {
    const sent: unknown[] = []
    const peer: Environment = {
      id: 'p1',
      name: 'P1',
      kind: 'headless',
      capacity: 1,
      workers: 1,
      enabled: true,
      online: true,
    }
    const origSend = controller.send.bind(controller)
    controller.send = (msg) => sent.push(msg)
    controller.set({ status: 'online', local: false, peers: [peer] })
    const scan = new ClusterScan(
      1,
      1,
      'x'.repeat(510 * 1024 + 1),
      [{ startSeed: 0, endSeedExclusive: 64 }],
      new WorkerPool(() => {}),
      1
    )
    try {
      expect(sent).toEqual([])
      expect($contributions.get()?.byId.p1?.error).toBe('Query too large')
    } finally {
      scan.finish()
      controller.send = origSend
    }
  })

  it('flushes pending progress on online->closed displacement and reloads on connecting->online', () => {
    jest.useFakeTimers()
    try {
      const readSaved = () =>
        decodeTabs(localStorage.getItem(key) ?? '')?.tabs[0]?.search
      controller.set({ ...originalState, status: 'online' })
      searchStore.setState(() => ({
        ...initialCoordinatorState(100),
        state: 'running',
        tested: 75,
      }))
      expect(readSaved()).toBeUndefined()
      controller.set({ ...originalState, status: 'closed' })
      expect(readSaved()?.tested).toBe(75)
      searchStore.setState((s) => ({ ...s, tested: 99 }))
      saveResultsTabs()
      expect(readSaved()?.tested).toBe(75)

      // Newly opened Tab B starts idle/cancelled while Tab A flushes 200.
      resetResultsTabs()
      controller.set({ ...originalState, status: 'connecting' })
      localStorage.setItem(
        key,
        encodeTabs({
          tabs: [
            {
              id: 1,
              search: {
                ...initialCoordinatorState(100),
                state: 'cancelled',
                tested: 200,
              },
            },
          ],
          activeId: 1,
          nextId: 2,
        })
      )
      controller.set({ ...originalState, status: 'online' })
      expect(searchStore.state.tested).toBe(200)

      // Late flush from displaced Tab A arrives after Tab B is already online.
      localStorage.setItem(
        key,
        encodeTabs({
          tabs: [
            {
              id: 1,
              search: {
                ...initialCoordinatorState(100),
                state: 'cancelled',
                tested: 350,
              },
            },
          ],
          activeId: 1,
          nextId: 2,
        })
      )
      window.dispatchEvent(new StorageEvent('storage', { key }))
      expect(searchStore.state.tested).toBe(350)

      // Once Tab B edits its own tabs, later storage events do not overwrite it.
      searchStore.setState((s) => ({ ...s, tested: 400 }))
      localStorage.setItem(
        key,
        encodeTabs({
          tabs: [
            {
              id: 1,
              search: {
                ...initialCoordinatorState(100),
                state: 'cancelled',
                tested: 123,
              },
            },
          ],
          activeId: 1,
          nextId: 2,
        })
      )
      window.dispatchEvent(new StorageEvent('storage', { key }))
      expect(searchStore.state.tested).toBe(400)
    } finally {
      jest.advanceTimersByTime(0)
      jest.useRealTimers()
    }
  })
})
