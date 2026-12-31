import { afterEach, beforeAll, beforeEach, expect, it, spyOn } from 'bun:test'
import * as wasm from '../../../src/engine/wasm'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  type Assignment,
  type Environment,
  type HostRequest,
  seedToCode,
} from '../../../src/features/environments/protocol'
import {
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import { RESULT_CAP } from '../../../src/features/search/coordinator-state'
import { canResume, segmentsLength } from '../../../src/features/search/refine'
import { loadEngine } from '../../engine/engine'
import {
  baseQuery,
  installStubWorkers,
  StubWorker,
  waitFor,
  waitForFilter,
} from '../search/harness'

const seed = (value: number) => ({
  value,
  code: seedToCode(value),
  selectedTrinket: null,
})
const ringOnOne = { ...baseQuery, max_depth: 1 }
const peer: Environment = {
  id: 'a',
  name: 'A',
  kind: 'browser',
  capacity: 2,
  enabled: true,
  workers: 1,
  online: true,
}
const original = controller.state
const sent: Assignment[] = []
let coordinator: SearchCoordinator
beforeAll(loadEngine)
beforeEach(() => {
  sent.length = 0
  spyOn(controller, 'send').mockImplementation((message: HostRequest) => {
    if (message.type === 'send' && message.command.type === 'scan')
      sent.push(message.command)
  })
  controller.set({ status: 'online', local: false, peers: [peer] })
  coordinator = new SearchCoordinator(768)
  searchStore.setState((state) => ({
    ...state,
    query: ringOnOne,
    queryJson: JSON.stringify(ringOnOne),
    state: 'cancelled',
    segments: [[{ startSeed: 0, endSeedExclusive: 768 }]],
  }))
})
afterEach(() => {
  coordinator.cancel()
  spyOn(controller, 'send').mockRestore()
  controller.set(original)
  $contributions.set(undefined)
})

installStubWorkers()

function assignment(index: number) {
  const task = sent[index]
  if (!task) throw new Error('Expected assignment')
  return task
}

function report(
  { job, range }: Assignment,
  from = range.startSeed,
  to = range.endSeedExclusive,
  matches: ReturnType<typeof seed>[] = []
) {
  controller.report?.(peer.id, { type: 'progress', job, from, to, matches })
}

async function start() {
  coordinator.start(ringOnOne, 1)
  await waitForFilter()
}

it('waits without losing a checkpoint, resumes with new IDs and ignores late replies', async () => {
  await start()
  const first = assignment(0)
  report(first, 0, 47)
  controller.setState((state) => ({ ...state, peers: [] }))
  expect($contributions.get()?.waiting).toBe(true)
  expect(searchStore.state.workerCount).toBe(0)
  expect(searchStore.state.tested).toBe(47)
  coordinator.cancel()
  expect(canResume(searchStore.state)).toBe(true)
  expect(segmentsLength(searchStore.state.segments.flat())).toBe(721)
  await start()
  controller.setState((state) => ({ ...state, peers: [peer] }))
  expect(sent[1]?.range).toEqual({ startSeed: 47, endSeedExclusive: 256 })
  report(first, 47)
  expect(searchStore.state.tested).toBe(47)
  for (let i = 1; i < sent.length; i++) report(assignment(i))
  expect(searchStore.state).toMatchObject({
    state: 'completed',
    tested: 768,
    segments: [[]],
  })
  expect(controller.report).toBeUndefined()
})

it('recovers a failed remote slot locally, without re-counting prefixes', async () => {
  controller.setState((state) => ({ ...state, local: true }))
  await start()
  const remote = assignment(0)
  expect(remote.range.startSeed).toBe(256)
  report(remote, 256, 287)
  report(remote, 289)
  expect($contributions.get()?.byId.a).toMatchObject({
    tested: 31,
    error: 'Invalid progress',
  })
  expect(searchStore.state.workerCount).toBe(1)
  const local = () =>
    StubWorker.posted.filter((message) => message.type === 'search:start')
  for (const start of [0, 287, 512]) {
    const task = local().at(-1)
    const range = task?.segments?.[0]
    if (!range) throw new Error('Expected local range')
    expect(range.startSeed).toBe(start)
    StubWorker.listeners[0]?.({
      data: {
        type: 'search:progress',
        sessionId: task?.sessionId,
        scanned: [range.endSeedExclusive - start],
        matches: [],
      },
    } as MessageEvent)
  }
  expect(searchStore.state).toMatchObject({ state: 'completed', tested: 768 })
  expect($contributions.get()?.byId.local?.tested).toBe(737)
})

it('increases capacity live and takes back an unfinished second slot', async () => {
  await start()
  controller.setState((state) => ({
    ...state,
    peers: [{ ...peer, workers: 2 }],
  }))
  expect(sent.map((task) => task.slot)).toEqual([0, 1])
  report(assignment(1), 256, 300)
  controller.setState((state) => ({ ...state, peers: [peer] }))
  report(assignment(1), 300)
  report(assignment(0))
  expect(sent[2]?.range).toEqual({ startSeed: 300, endSeedExclusive: 512 })
  expect(searchStore.state.tested).toBe(300)
})

it('settles at the result cap while retaining the rest for a later search', async () => {
  await start()
  searchStore.setState((state) => ({
    ...state,
    matches: Array.from({ length: RESULT_CAP - 1 }, (_, i) => seed(2000 + i)),
  }))
  report(assignment(0), 0, 8, [seed(7)])
  expect(searchStore.state.state).toBe('completed')
  expect(searchStore.state.target?.matches).toHaveLength(RESULT_CAP)
  expect(segmentsLength(searchStore.state.segments.flat())).toBe(760)
})

it('keeps remote assignments cancellable if a local worker cannot start', async () => {
  const saved = globalThis.Worker
  try {
    Object.assign(globalThis, {
      Worker: class {
        constructor() {
          throw new Error('Workers unavailable')
        }
      },
    })
    controller.setState((state) => ({ ...state, local: true }))
    await start()
    expect($contributions.get()?.byId.local?.error).toBe(
      'Could not start workers'
    )
    expect(searchStore.state.workerCount).toBe(1)
    const remote = assignment(0)
    expect(remote.range.startSeed).toBe(0)
    report(remote, 0, 8)
    coordinator.cancel()
    expect(controller.report).toBeUndefined()
    report(remote, 8)
    controller.setState((state) => ({ ...state, local: false }))
    expect(sent).toHaveLength(1)
    expect(searchStore.state).toMatchObject({ state: 'cancelled', tested: 8 })
  } finally {
    Object.assign(globalThis, { Worker: saved })
  }
})

it('reuses confirmed recipes on a remote-only resume without local workers', async () => {
  await start()
  const match = seed(7)
  report(assignment(0), 0, 8, [match])
  coordinator.cancel()
  await start()
  expect(assignment(1).range.startSeed).toBe(8)
  expect(searchStore.state.matches).toEqual([match])
  expect(StubWorker.listeners).toEqual([])
})

it('rejects unverified remote matches without advancing the checkpoint', async () => {
  controller.setState((state) => ({ ...state, local: true }))
  await start()
  const remote = assignment(0)
  // Seed 260 has no ring on floor one, despite its well-formed code.
  controller.report?.(peer.id, {
    type: 'progress',
    job: remote.job,
    from: remote.range.startSeed,
    to: remote.range.startSeed + 8,
    matches: [seed(260)],
  })
  expect($contributions.get()?.byId[peer.id]?.error).toBe('Unverified match')
  expect(searchStore.state.tested).toBe(0)
  expect(searchStore.state.matches).toEqual([])
  expect(segmentsLength(searchStore.state.segments.flat())).toBe(768)
})

it('zeros the total rate together with a stalled helper before timing it out', async () => {
  await start()
  const realNow = performance.now.bind(performance)
  const clock = spyOn(performance, 'now')
  try {
    const task = assignment(0)
    clock.mockReturnValue(1_000)
    report(task, 0, 8)
    clock.mockReturnValue(2_000)
    report(task, 8, 16)
    controller.setState((state) => ({ ...state }))
    expect(searchStore.state.rate).toBe(8)
    expect($contributions.get()?.byId.a?.rate).toBe(8)
    clock.mockReturnValue(8_000)
    await waitFor(() => expect(searchStore.state.rate).toBe(0), 1_000, realNow)
    expect($contributions.get()?.byId.a).toMatchObject({
      active: true,
      rate: 0,
    })
    clock.mockReturnValue(23_000)
    await waitFor(
      () => expect($contributions.get()?.waiting).toBe(true),
      1_000,
      realNow
    )
    expect(searchStore.state.tested).toBe(16)
    controller.setState((state) => ({ ...state, local: true }))
    expect(StubWorker.posted.at(-1)?.segments?.[0]?.startSeed).toBe(16)
  } finally {
    clock.mockRestore()
  }
})

it.each([
  { to: 257, matches: [seed(7)] },
  { to: 7, matches: [seed(7)] },
  { to: 256, matches: Array(RESULT_CAP + 1).fill(seed(7)) },
])(
  'rejects invalid progress before WASM verification (%#)',
  async ({ to, matches }) => {
    await start()
    const verify = spyOn(wasm, 'verifyMatchesSync')
    try {
      report(assignment(0), 0, to, [...matches])
      expect(verify).not.toHaveBeenCalled()
      expect(searchStore.state.tested).toBe(0)
      expect($contributions.get()?.byId.a?.error).toBe('Invalid progress')
    } finally {
      verify.mockRestore()
    }
  }
)
