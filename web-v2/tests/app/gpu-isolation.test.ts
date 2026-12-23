// The GPU choice belongs to this device. Nothing that leaves it, and nothing
// saved with a search, may carry it.
import { afterEach, beforeAll, beforeEach, expect, it } from 'bun:test'
import { $userPresets } from '../../src/app/store/presets'
import {
  $gpuIntroSeen,
  $query,
  setGpuEnabled,
  setQuery,
} from '../../src/app/store/query'
import { encodeQueryDocument, encodeShareLink } from '../../src/engine/wasm'
import { encodeResultsFile } from '../../src/features/find/results/results-file'
import {
  defaultQueryState,
  fromQueryJson,
  toQueryDocument,
  toQueryJson,
} from '../../src/features/query/query'
import { $gpuStatus } from '../../src/features/search/gpu'
import { resetGpu } from '../../src/features/search/gpu-control'
import { searchStore } from '../../src/features/search/store'
import {
  resetResultsTabs,
  resultsTabsStore,
  saveResultsTabs,
} from '../../src/features/search/tabs'
import { encodeTabs } from '../../src/features/search/tabs-codec'
import { loadEngine } from '../engine/engine'
import { READY } from '../features/search/gpu-harness'

beforeAll(loadEngine)
beforeEach(() => {
  setGpuEnabled(false)
  setQuery(fromQueryJson('{"requirements":[{"item":"rat_skull"}]}'))
  searchStore.setState((state) => ({
    ...state,
    sessionId: 2,
    state: 'completed',
    query: toQueryDocument($query.get()),
    queryJson: toQueryJson($query.get()),
    matches: [{ code: 'AAA-AAA-AAB', value: 1 }],
  }))
  $gpuStatus.set({ sessionId: 2, state: 'active', reason: null, info: READY })
})
afterEach(() => {
  resetResultsTabs()
  resetGpu()
  setQuery(defaultQueryState())
  $userPresets.set([])
  setGpuEnabled(true)
  $gpuIntroSeen.set(false)
  localStorage.clear()
})

const expectNoGpu = (text: string) => {
  expect(text.length).toBeGreaterThan(2)
  expect(text).not.toMatch(/gpu|webgpu|Apple/i)
}

it('keeps the GPU out of the query, its copy and its share link', async () => {
  const json = toQueryJson($query.get())
  expectNoGpu(json)
  expectNoGpu(await encodeQueryDocument(json))
  setGpuEnabled(true)
  const link = await encodeShareLink(json)
  setGpuEnabled(false)
  expect(await encodeShareLink(json)).toBe(link)
})

it('keeps the GPU out of presets', () => {
  $userPresets.set([{ name: 'Skull', query: $query.get() }])
  expectNoGpu(localStorage.getItem('seed-seeker-v2-presets') ?? '')
})

it('keeps the GPU out of exported results', () => {
  const { query, matches } = searchStore.state
  if (!query) throw new Error('no query')
  expectNoGpu(
    encodeResultsFile(
      query,
      matches.map((match) => match.code)
    )
  )
})

it('keeps the GPU out of the saved results tabs', () => {
  expectNoGpu(encodeTabs(resultsTabsStore.state))
  saveResultsTabs()
  expectNoGpu(localStorage.getItem('seed-seeker-v2-results-tabs') ?? '')
})

it('stores the GPU choice under its own two keys only', () => {
  saveResultsTabs()
  const keys = Object.keys(localStorage).filter((key) =>
    /gpu|Apple/i.test(key + localStorage.getItem(key))
  )
  expect(keys.sort()).toEqual([
    'seed-seeker-v2-gpu',
    'seed-seeker-v2-gpu-intro-seen',
  ])
})
