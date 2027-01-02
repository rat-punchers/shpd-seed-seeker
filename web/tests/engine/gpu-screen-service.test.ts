import { afterEach, describe, expect, it } from 'bun:test'
import {
  DispatchSizer,
  MAX_DISPATCH,
  MIN_DISPATCH,
} from '../../src/engine/gpu-dispatch'
import type {
  GpuWorkerResponse,
  ScreenRequest,
  ScreenResponse,
} from '../../src/engine/gpu-protocol'
import {
  GpuScreenService,
  type Screener,
} from '../../src/engine/gpu-screen-service'
import { waitFor } from '../features/search/harness'

const READY = {
  state: 'ready',
  reason: null,
  deviceName: 'Apple GPU',
  backend: 'webgpu',
} as const
const ACTIVE = '{"state":"active","reason":null}'

const ports: MessagePort[] = []
afterEach(() => {
  for (const port of ports.splice(0)) port.close()
})

/** A service over a screener that keeps every 1,000th seed. */
function serve(overrides: Partial<Screener> = {}) {
  const posted: GpuWorkerResponse[] = []
  const replies: ScreenResponse[] = []
  const screener: Screener = {
    info: () => JSON.stringify(READY),
    prepare: async () => ACTIVE,
    screen: async (start, count) =>
      Uint32Array.from({ length: count }, (_, at) => at).filter(
        (at) => (start + at) % 1_000 === 0
      ),
    ...overrides,
  }
  const service = new GpuScreenService(
    async () => screener,
    (message) => posted.push(message)
  )
  const { port1, port2 } = new MessageChannel()
  ports.push(port1, port2)
  service.receive({ type: 'gpu:port', port: port1 })
  port2.onmessage = (event: MessageEvent<ScreenResponse>) =>
    replies.push(event.data)
  const ask = (request: Partial<ScreenRequest>) =>
    port2.postMessage({
      type: 'screen',
      id: 1,
      sessionId: 7,
      startSeed: 0,
      count: 10,
      ...request,
    } satisfies ScreenRequest)
  const prepare = (sessionId = 7, queryJson = '{}') =>
    service.receive({ type: 'gpu:prepare', sessionId, queryJson })
  const statuses = () =>
    posted.flatMap((message) =>
      message.type === 'gpu:status'
        ? [[message.sessionId, message.state, message.reason]]
        : []
    )
  const active = () =>
    waitFor(() => expect(statuses()).toContainEqual([7, 'active', null]))
  return { service, posted, replies, ask, prepare, statuses, active }
}

describe('setup', () => {
  it('reports the GPU once it is ready', async () => {
    const { posted } = serve()
    await waitFor(() =>
      expect(posted).toEqual([{ type: 'gpu:info', info: READY }])
    )
  })

  const failures = [
    ['noAdapter', 'unavailable', 'noAdapter'],
    ['softwareOnly', 'unavailable', 'softwareOnly'],
    ['timedOut', 'failed', 'timedOut'],
    // The package did not download, or it crashed.
    [new TypeError('Failed to fetch'), 'failed', 'initFailed'],
  ] as const
  for (const [thrown, state, reason] of failures)
    it(`reports ${thrown} as ${state}`, async () => {
      const posted: GpuWorkerResponse[] = []
      const service = new GpuScreenService(
        () => Promise.reject(thrown),
        (message) => posted.push(message)
      )
      // A waiting search gets no answer of its own: the page ends this worker.
      service.receive({ type: 'gpu:prepare', sessionId: 3, queryJson: '{}' })
      await waitFor(() =>
        expect(posted).toMatchObject([
          { type: 'gpu:info', info: { state, reason } },
        ])
      )
    })
})

describe('preparing a search', () => {
  it("passes on the screener's decision", async () => {
    const { prepare, statuses } = serve({
      prepare: async () => '{"state":"idle","reason":"lowGain"}',
    })
    prepare()
    await waitFor(() => expect(statuses()).toEqual([[7, 'idle', 'lowGain']]))
  })

  it('finishes a setup that another job interrupts, so turns pay off', async () => {
    // Like the real screener: slow once per query, which it then remembers.
    const known = new Set<string>()
    let setups = 0
    const { prepare, statuses } = serve({
      prepare: async (queryJson) => {
        if (!known.has(queryJson)) await Bun.sleep(20)
        if (!known.has(queryJson)) setups += 1
        known.add(queryJson)
        return ACTIVE
      },
    })
    // Two jobs take turns, each packet far shorter than a setup.
    for (let turn = 0; turn < 30; turn++) {
      prepare(turn, turn % 2 ? 'odd' : 'even')
      await Bun.sleep(4)
    }
    expect(setups).toBe(2)
    expect(statuses().length).toBeGreaterThan(10)
  })

  it('has nothing to screen for in a query it cannot read', async () => {
    const { prepare, statuses } = serve({
      prepare: () => Promise.reject('missing field `requirements`'),
    })
    prepare()
    await waitFor(() => expect(statuses()).toEqual([[7, 'idle', 'noFilters']]))
  })

  it('fails when the screener crashes', async () => {
    const { prepare, posted, statuses } = serve({
      prepare: () =>
        Promise.reject(new WebAssembly.RuntimeError('unreachable')),
    })
    prepare()
    await waitFor(() =>
      expect(statuses()).toEqual([[7, 'failed', 'initFailed']])
    )
    expect(posted).toContainEqual({
      type: 'gpu:info',
      info: { ...READY, state: 'failed', reason: 'initFailed' },
    })
  })

  it('never overlaps two, and says nothing about the ended one', async () => {
    const running: string[] = []
    let release = () => {}
    const { service, prepare, statuses } = serve({
      prepare: async (query) => {
        running.push(query)
        if (query === 'first')
          await new Promise<void>((resolve) => {
            release = resolve
          })
        return ACTIVE
      },
    })
    prepare(1, 'first')
    await waitFor(() => expect(running).toEqual(['first']))
    service.receive({ type: 'gpu:end', sessionId: 1 })
    prepare(2, 'second')
    await Bun.sleep(10)
    expect(running).toEqual(['first'])
    release()
    await waitFor(() => expect(statuses()).toEqual([[2, 'active', null]]))
    expect(running).toEqual(['first', 'second'])
  })
})

describe('screening', () => {
  it('answers with the surviving offsets', async () => {
    const { ask, prepare, replies, active } = serve()
    prepare()
    await active()
    ask({ id: 4, startSeed: 1_990, count: 2_000 })
    await waitFor(() =>
      expect(replies).toEqual([
        { type: 'screened', id: 4, offsets: Uint32Array.of(10, 1_010) },
      ])
    )
  })

  it('splits a large window without moving its offsets', async () => {
    const counts: number[] = []
    const { ask, prepare, replies, active } = serve({
      screen: async (start, count) => {
        counts.push(count)
        // The first and the last seed of every dispatch.
        return Uint32Array.of(start - 500, start - 500 + count - 1).map(
          (at) => at + 500 - start
        )
      },
    })
    prepare()
    await active()
    const count = MIN_DISPATCH * 5
    ask({ startSeed: 500, count })
    await waitFor(() => expect(replies).toHaveLength(1))
    expect(counts.length).toBeGreaterThan(1)
    expect(counts.reduce((sum, size) => sum + size)).toBe(count)
    let at = 0
    expect(replies[0]).toEqual({
      type: 'screened',
      id: 1,
      offsets: Uint32Array.from(
        counts.flatMap((size) => {
          at += size
          return [at - size, at - 1]
        })
      ),
    })
  })

  it('refuses a search it did not prepare', async () => {
    const { ask, prepare, replies, active } = serve()
    prepare()
    await active()
    ask({ sessionId: 6 })
    await waitFor(() => expect(replies).toEqual([{ type: 'failed', id: 1 }]))
  })

  it('runs two at once, and stops a window whose search ended', async () => {
    const waiting: (() => void)[] = []
    const { service, ask, prepare, replies, active } = serve({
      screen: () =>
        new Promise((resolve) => {
          waiting.push(() => resolve(new Uint32Array()))
        }),
    })
    prepare()
    await active()
    for (const id of [1, 2, 3]) ask({ id, count: MIN_DISPATCH * 2 })
    await waitFor(() => expect(waiting).toHaveLength(2))
    await Bun.sleep(10)
    expect(waiting).toHaveLength(2)
    service.receive({ type: 'gpu:end', sessionId: 7 })
    for (const resolve of waiting) resolve()
    await waitFor(() => expect(replies).toHaveLength(3))
    expect(replies.every((reply) => reply.type === 'failed')).toBe(true)
    // The second halves were never sent to the GPU.
    expect(waiting).toHaveLength(2)
  })

  it('reports a lost device once, to the page and to every request', async () => {
    const { ask, prepare, posted, replies, statuses, active } = serve({
      screen: () => Promise.reject('deviceLost'),
    })
    prepare()
    await active()
    for (const id of [1, 2, 3]) ask({ id })
    await waitFor(() => expect(replies).toHaveLength(3))
    expect(replies).toContainEqual({ type: 'failed', id: 3 })
    expect(statuses()).toEqual([
      [7, 'active', null],
      [7, 'failed', 'deviceLost'],
    ])
    expect(posted).toContainEqual({
      type: 'gpu:info',
      info: { ...READY, state: 'failed', reason: 'deviceLost' },
    })
  })
})

describe('dispatch size', () => {
  it('grows to about 12 ms of GPU time, at most twofold', () => {
    const sizer = new DispatchSizer()
    sizer.measured(sizer.size, 1)
    expect(sizer.size).toBe(MIN_DISPATCH * 2)
    for (let step = 0; step < 10; step++) sizer.measured(sizer.size, 2)
    expect(sizer.size).toBe(MAX_DISPATCH)
    sizer.measured(sizer.size, 49)
    expect(sizer.size).toBe(MAX_DISPATCH / 4)
  })

  it('does not take a slow readback for a slow GPU', () => {
    const sizer = new DispatchSizer()
    for (let step = 0; step < 10; step++) sizer.measured(sizer.size, 100)
    expect(sizer.size).toBe(MAX_DISPATCH)
  })

  it('never goes below its smallest size, and ignores a short tail', () => {
    const sizer = new DispatchSizer()
    sizer.measured(sizer.size, 1)
    sizer.measured(sizer.size, 5_000)
    expect(sizer.size).toBe(MIN_DISPATCH)
    sizer.measured(10, 0.1)
    expect(sizer.size).toBe(MIN_DISPATCH)
  })
})
