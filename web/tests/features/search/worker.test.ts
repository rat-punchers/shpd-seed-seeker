import { afterEach, beforeAll, beforeEach, expect, it } from 'bun:test'
import { join } from 'node:path'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  loadImportedResults,
  SearchCoordinator,
  searchStore,
} from '../../../src/features/search/coordinator'
import { resetGpu } from '../../../src/features/search/gpu-control'
import { resetResultsTabs } from '../../../src/features/search/tabs'
import { loadEngine } from '../../engine/engine'
import { baseQuery, waitFor } from './harness'

const original = { Worker: globalThis.Worker, state: controller.state }
const workers: Worker[] = []
const query = { ...baseQuery, max_depth: 3 }
let coordinator: SearchCoordinator

class TestWorker extends Worker {
  constructor(url: URL, options: WorkerOptions) {
    super(url, {
      ...options,
      preload: join(import.meta.dir, 'fail-first-fetch.ts'),
    })
    workers.push(this)
  }
}

beforeAll(loadEngine)
beforeEach(() => {
  Object.assign(globalThis, { Worker: TestWorker })
  controller.set({ status: 'online', local: true, peers: [] })
  coordinator = new SearchCoordinator(3)
})
afterEach(() => {
  coordinator.cancel()
  resetResultsTabs()
  resetGpu()
  controller.set(original.state)
  $contributions.set(undefined)
  Object.assign(globalThis, { Worker: original.Worker })
  for (const worker of workers.splice(0)) worker.terminate()
})

it('retries a failed engine download when the local device is re-enabled', async () => {
  coordinator.start(query, 1)
  await waitFor(() => expect($contributions.get()?.waiting).toBe(true))
  expect($contributions.get()?.byId.local?.error).toBe('Scan failed')
  expect(searchStore.state.tested).toBe(0)
  controller.setState((state) => ({ ...state, local: false }))
  controller.setState((state) => ({ ...state, local: true }))
  await waitFor(() => expect(searchStore.state.state).toBe('completed'))
  expect(workers).toHaveLength(1)
  expect(searchStore.state.tested).toBe(3)
  expect(searchStore.state.matches.map((seed) => seed.value)).toEqual([0, 2])
})

it('retries a failed engine download on the next filter request', async () => {
  loadImportedResults([{ code: 'AAA-AAA-AAA', value: 0 }], query)
  coordinator.start(query, 1)
  await waitFor(() =>
    expect(searchStore.state.error).toBe('Engine download failed')
  )
  coordinator.start(query, 1)
  await waitFor(() => expect(searchStore.state.state).toBe('completed'))
  expect(workers).toHaveLength(1)
  expect(searchStore.state.refined).toEqual({ kept: 1, of: 1 })
})
