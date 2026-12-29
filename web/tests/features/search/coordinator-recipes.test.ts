import { beforeAll, expect, it, spyOn } from 'bun:test'
import {
  filter_seeds,
  parse_seed_code,
  SearchSession,
} from '../../../src/engine/pkg/seedfinder.js'
import type {
  ParsedSeed,
  QueryDocument,
  SearchAdvance,
} from '../../../src/engine/types'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import type { Assignment } from '../../../src/features/environments/protocol'
import {
  loadImportedResults,
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import {
  importedResultsState,
  initialCoordinatorState,
  recordProgress,
  settleRun,
} from '../../../src/features/search/coordinator-state'
import {
  answerFilter,
  fanOutFilter,
  poolBySource,
} from '../../../src/features/search/filter'
import type { SearchWorkerRequest } from '../../../src/features/search/protocol'
import { decodeTabs, encodeTabs } from '../../../src/features/search/tabs-codec'
import { TOTAL_SEEDS } from '../../../src/features/search/traversal'
import { loadEngine } from '../../engine/engine'
import {
  installStubWorkers,
  match,
  replyToFilter,
  StubWorker,
  waitForFilter,
} from './harness'

beforeAll(loadEngine)
installStubWorkers()

const ring: QueryDocument = { max_depth: 19, requirements: [{ kind: 'ring' }] }
const grim: QueryDocument = {
  auto_apply_trinket: true,
  max_depth: 19,
  requirements: [{ kind: 'weapon', effect: 'Grim' }],
}

function scanOne(query: QueryDocument, value: number) {
  const session = new SearchSession(JSON.stringify(query), value, value + 1)
  try {
    return (JSON.parse(session.advance(1)) as SearchAdvance).matches
  } finally {
    session.free()
  }
}

function filterRequests() {
  return StubWorker.posted.filter(
    (message) => message.type === 'filter'
  ) as Extract<SearchWorkerRequest, { type: 'filter' }>[]
}

async function start(coordinator: SearchCoordinator) {
  StubWorker.posted = []
  coordinator.start(grim, 1)
  const [request] = filterRequests()
  if (!request) throw new Error('Expected retained seeds to be filtered')
  const result = filter_seeds(
    request.queryJson,
    new Float64Array(request.seeds),
    JSON.stringify(request.trinkets),
    request.baseQueryJson
  )
  replyToFilter(request, JSON.parse(result))
  await waitForFilter()
  return request
}

for (const mode of ['local', 'remote']) {
  it(`resumes past a ${mode} rediscovery with its confirmed recipe`, async () => {
    const seed = JSON.parse(parse_seed_code('SRU-YSU-QHS')) as ParsedSeed
    const original = scanOne(ring, seed.value)
    const confirmed = scanOne(grim, seed.value)
    expect(original).toEqual([{ ...seed, selectedTrinket: null }])
    expect(confirmed).toEqual([{ ...seed, selectedTrinket: 'parchment_scrap' }])
    const coordinator = new SearchCoordinator(TOTAL_SEEDS)
    const standalone = controller.state
    let assignment: Assignment | undefined
    const sent = spyOn(controller, 'send').mockImplementation((message) => {
      if (message.type === 'send' && message.command.type === 'scan')
        assignment = message.command
    })
    // Begin the traversal at the known seed so its prefix is committed once.
    const random = spyOn(Math, 'random').mockReturnValue(
      (seed.value + 0.5) / TOTAL_SEEDS
    )
    try {
      if (mode === 'remote')
        controller.set({
          status: 'online',
          local: false,
          peers: [
            {
              id: 'helper',
              name: 'Helper',
              kind: 'browser',
              enabled: true,
              online: true,
              workers: 1,
              capacity: 1,
            },
          ],
        })
      loadImportedResults(original, ring)
      expect(await start(coordinator)).toMatchObject({
        baseQueryJson: JSON.stringify(ring),
        trinkets: [null],
      })
      expect(searchStore.state.matches).toEqual([])
      const { sessionId } = searchStore.state
      if (mode === 'remote') {
        if (!assignment) throw new Error('Missing remote assignment')
        expect(assignment.range.startSeed).toBe(seed.value)
        controller.report?.('helper', {
          type: 'progress',
          job: assignment.job,
          from: seed.value,
          to: seed.value + 1,
          matches: confirmed,
        })
      } else {
        StubWorker.listeners[0]?.({
          data: {
            type: 'search:progress',
            sessionId,
            scanned: [1, 0],
            matches: confirmed,
          },
        } as MessageEvent)
      }
      coordinator.cancel()
      if (mode === 'local')
        StubWorker.listeners[0]?.({
          data: { type: 'search:stopped', sessionId, scanned: [1, 0] },
        } as MessageEvent)
      const search = searchStore.state
      expect(search).toMatchObject({
        state: 'cancelled',
        matches: confirmed,
        tested: 1,
      })
      const saved = encodeTabs({
        tabs: [{ id: 1, search }],
        activeId: 1,
        nextId: 2,
      })
      const restored = decodeTabs(saved)?.tabs[0]?.search
      if (!restored) throw new Error('Missing saved search')
      searchStore.setState(() => restored)
      // A helper can be gone on reload. Local resume must recheck its work.
      controller.set(standalone)
      const resumed = await start(coordinator)
      expect(searchStore.state.matches).toEqual(confirmed)
      expect(resumed).toMatchObject({
        baseQueryJson: JSON.stringify(grim),
        trinkets: ['parchment_scrap'],
        seeds: [seed.value],
      })
      expect(searchStore.state.tested).toBe(1)
      expect(searchStore.state.segments[0]?.[0]?.startSeed).toBe(seed.value + 1)
      expect([...poolBySource(restored.target, ring)]).toEqual([
        [JSON.stringify(ring), original],
      ])
    } finally {
      coordinator.cancel()
      random.mockRestore()
      sent.mockRestore()
      controller.set(standalone)
      $contributions.set(undefined)
    }
  })
}

it('distinguishes identical null recipes by source and leaves survivors alone', () => {
  const first = { ...match(1), selectedTrinket: null }
  const second = { ...match(2), selectedTrinket: null }
  const survivor = { ...match(3), selectedTrinket: null }
  const original = [first, second, survivor]
  const imported = importedResultsState(
    initialCoordinatorState(),
    original,
    ring
  )
  const running = {
    ...imported,
    state: 'running' as const,
    query: grim,
    queryJson: JSON.stringify(grim),
    matches: [survivor],
  }
  const one = recordProgress(running, 1, [first], 1)
  const two = recordProgress(one, 3, [second, survivor], 2)
  const paused = settleRun({ ...two, state: 'cancelled' })
  expect([...poolBySource(paused.target, grim)]).toEqual([
    [JSON.stringify(grim), [first, second]],
    [JSON.stringify(ring), [survivor]],
  ])
  expect([...poolBySource(paused.target, ring)]).toEqual([
    [JSON.stringify(ring), original],
  ])
  expect([...poolBySource(one.target, grim)]).toEqual([
    [JSON.stringify(grim), [first]],
    [JSON.stringify(ring), [second, survivor]],
  ])
})

it('filters legacy seeds separately without losing explicit recipes or input order', async () => {
  const seeds = [
    { ...match(9), selectedTrinket: 'parchment_scrap' },
    match(5),
    { ...match(7), selectedTrinket: null },
    match(1),
  ]
  const result = fanOutFilter(
    [new Worker('unused')],
    JSON.stringify(grim),
    seeds,
    JSON.stringify(ring)
  )
  const requests = filterRequests()
  expect(requests).toHaveLength(2)
  expect(requests.find((request) => request.trinkets)).toMatchObject({
    seeds: [9, 7],
    trinkets: ['parchment_scrap', null],
  })
  expect(requests.find((request) => !request.trinkets)?.seeds).toEqual([5, 1])
  const kept = seeds.filter((seed) => seed.value !== 5)
  for (const request of requests.reverse())
    answerFilter({
      type: 'filter:result',
      requestId: request.requestId,
      resultJson: JSON.stringify(
        kept.filter((seed) => request.seeds.includes(seed.value))
      ),
    })
  expect(await result).toEqual(kept)
})
