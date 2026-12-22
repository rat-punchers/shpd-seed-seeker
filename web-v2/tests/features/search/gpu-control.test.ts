import { describe, expect, it } from 'bun:test'
import { $gpuIntroSeen, setGpuEnabled } from '../../../src/app/store/query'
import {
  clearResults,
  loadImportedResults,
  searchStore,
} from '../../../src/features/search/coordinator'
import { $gpuNote, $gpuStatus } from '../../../src/features/search/gpu'
import { loadGpu } from '../../../src/features/search/gpu-control'
import {
  addResultsTab,
  closeResultsTab,
  selectResultsTab,
} from '../../../src/features/search/tabs'
import {
  decide,
  FakeWorker,
  gpuState,
  gpuWorkers,
  installFakeGpu,
  installSearch,
  READY,
  scanWorkers,
  stubWebGpu,
} from './gpu-harness'
import { baseQuery, match, seedFinishedRun } from './harness'

installFakeGpu()

const { search, finish, coordinator } = installSearch()

describe('loading', () => {
  it('starts no GPU worker without WebGPU, whatever the switch says', async () => {
    stubWebGpu(false)
    loadGpu()
    const id = await search()
    expect(gpuWorkers()).toEqual([])
    expect($gpuStatus.get().info).toMatchObject({ state: 'unavailable' })
    expect(gpuState()).toEqual({
      sessionId: id,
      state: 'unavailable',
      reason: 'noAdapter',
    })
    setGpuEnabled(false)
    expect($gpuStatus.get().info.state).toBe('unavailable')
  })

  it('starts none while the switch is off', async () => {
    setGpuEnabled(false)
    loadGpu()
    const id = await search()
    expect(gpuWorkers()).toEqual([])
    expect(gpuState()).toEqual({ sessionId: id, state: 'off', reason: null })
  })

  it('waits for the first search, or for the settings to open', () => {
    expect(gpuWorkers()).toEqual([])
    loadGpu()
    loadGpu()
    expect(gpuWorkers()).toHaveLength(1)
  })
})

describe('a search', () => {
  it('screens once the GPU accepted it, and stops asking at its end', async () => {
    const id = await search()
    expect(gpuState()).toEqual({
      sessionId: id,
      state: 'starting',
      reason: null,
    })
    expect(gpuWorkers()[0]?.types()).toContain('gpu:prepare')
    // The scan does not wait for it.
    expect(scanWorkers().map((worker) => worker.types())).toEqual([
      ['gpu:port', 'search:start'],
      ['gpu:port', 'search:start'],
    ])
    decide(id)
    expect(gpuState().state).toBe('active')
    expect($gpuStatus.get().info).toEqual(READY)
    for (const worker of scanWorkers())
      expect(worker.types().at(-1)).toBe('gpu:mode on')
    finish()
    expect(searchStore.state.state).toBe('completed')
    for (const worker of scanWorkers())
      expect(worker.types().at(-1)).toBe('gpu:mode off')
    expect(gpuWorkers()[0]?.types().at(-1)).toBe('gpu:end')
    // The settings still tell what the last search did.
    expect(gpuState().state).toBe('active')
  })

  it('gives every worker its own port, also one spawned later', async () => {
    decide(await search())
    finish()
    const id = await search(3)
    const late = scanWorkers()[2]
    expect(late?.types()).toEqual(['gpu:port', 'search:start'])
    decide(id)
    expect(late?.types().at(-1)).toBe('gpu:mode on')
    const ports = [...scanWorkers(), ...gpuWorkers()].flatMap((worker) =>
      worker.posted.flatMap((message) => (message.port ? [message.port] : []))
    )
    expect(new Set(ports).size).toBe(6)
  })

  it('stays on the CPU when the GPU would not help', async () => {
    const id = await search()
    decide(id, 'idle')
    expect(gpuState()).toEqual({
      sessionId: id,
      state: 'idle',
      reason: 'lowGain',
    })
    expect(scanWorkers()[0]?.types()).not.toContain('gpu:mode on')
  })

  it('ignores news about another search', async () => {
    const first = await search()
    finish()
    const second = await search()
    decide(first)
    expect(gpuState()).toMatchObject({ sessionId: second, state: 'starting' })
  })

  it('that only re-checked its saved seeds leaves no GPU status', () => {
    seedFinishedRun(baseQuery)
    coordinator().start(baseQuery, 2)
    decide(searchStore.state.sessionId)
    coordinator().cancel()
    expect(searchStore.state.state).toBe('completed')
    expect(gpuState()).toMatchObject({ sessionId: undefined, state: 'off' })
  })
})

describe('the switch', () => {
  it('ends the GPU worker at once, and the search goes on', async () => {
    const id = await search()
    decide(id)
    setGpuEnabled(false)
    expect(gpuWorkers()[0]?.terminated).toBe(true)
    expect(scanWorkers()[0]?.types().at(-1)).toBe('gpu:mode off')
    expect(gpuState()).toEqual({ sessionId: id, state: 'off', reason: null })
    expect(searchStore.state.state).toBe('running')
    // A message it sent before it ended.
    decide(id)
    expect(gpuState().state).toBe('off')

    setGpuEnabled(true)
    expect(gpuWorkers()).toHaveLength(2)
    expect(gpuState().state).toBe('starting')
    decide(id)
    expect(gpuState().state).toBe('active')
  })

  it('needs no note once it was touched', () => {
    $gpuNote.set(true)
    setGpuEnabled(false)
    expect($gpuNote.get()).toBe(false)
    expect($gpuIntroSeen.get()).toBe(true)
  })
})

describe('results tabs', () => {
  async function finishedInTabOne() {
    const id = await search()
    decide(id)
    finish()
    $gpuNote.set(true)
    return id
  }

  it('keep the status until the results it is about are cleared', async () => {
    const id = await finishedInTabOne()
    addResultsTab()
    loadImportedResults([match(1)], baseQuery)
    clearResults()
    expect(gpuState()).toMatchObject({ sessionId: id, state: 'active' })
    expect($gpuNote.get()).toBe(true)
    selectResultsTab(1)
    clearResults()
    expect(gpuState()).toMatchObject({ sessionId: undefined, state: 'off' })
    expect($gpuNote.get()).toBe(false)
    expect($gpuStatus.get().info).toEqual(READY)
  })

  it('reset it when results are imported over them', async () => {
    await finishedInTabOne()
    loadImportedResults([match(1)], baseQuery)
    expect(gpuState().sessionId).toBeUndefined()
  })

  it('reset it when their tab is closed', async () => {
    await finishedInTabOne()
    addResultsTab()
    closeResultsTab(1)
    expect(gpuState().sessionId).toBeUndefined()
  })
})

it('sends the scan workers nothing about a GPU that never starts', async () => {
  stubWebGpu(false)
  await search()
  finish()
  expect(FakeWorker.all.flatMap((worker) => worker.types())).toEqual([
    'search:start',
    'search:start',
  ])
})
