import { describe, expect, it } from 'bun:test'
import { $gpuEnabled, setGpuEnabled } from '../../../src/app/store/query'
import { searchStore } from '../../../src/features/search/coordinator'
import { $gpuStatus } from '../../../src/features/search/gpu'
import { retryGpu } from '../../../src/features/search/gpu-control'
import {
  decide,
  fromGpu,
  gpuState,
  gpuWorkers,
  installFakeGpu,
  installSearch,
  READY,
  scanWorkers,
} from './gpu-harness'

installFakeGpu()
const { search, finish } = installSearch()

describe('a failure', () => {
  const fail = (sessionId: number, reason: 'deviceLost' | 'checkFailed') =>
    fromGpu({ type: 'gpu:status', sessionId, state: 'failed', reason })

  it('leaves the search as it was', async () => {
    const id = await search()
    decide(id)
    const before = searchStore.state
    fail(id, 'deviceLost')
    expect(gpuState()).toEqual({
      sessionId: id,
      state: 'failed',
      reason: 'deviceLost',
    })
    expect(gpuWorkers()[0]?.terminated).toBe(true)
    expect(searchStore.state).toBe(before)
  })

  it('is retried with a new worker and new ports', async () => {
    const id = await search()
    decide(id)
    fail(id, 'deviceLost')
    retryGpu()
    expect(gpuWorkers()).toHaveLength(2)
    expect(gpuState()).toMatchObject({ sessionId: id, state: 'starting' })
    expect(
      scanWorkers()[0]
        ?.types()
        .filter((type) => type === 'gpu:port')
    ).toHaveLength(2)
    decide(id)
    expect(scanWorkers()[0]?.types().at(-1)).toBe('gpu:mode on')
  })

  it('gets one new chance with the next search, then waits for Try Again', async () => {
    for (const workers of [1, 2]) {
      const id = await search()
      expect(gpuWorkers()).toHaveLength(workers)
      decide(id)
      fail(id, 'deviceLost')
      finish()
    }
    const id = await search()
    expect(gpuWorkers()).toHaveLength(2)
    expect(gpuState()).toMatchObject({ sessionId: id, state: 'failed' })
    finish()
    retryGpu()
    expect(gpuWorkers()).toHaveLength(3)
  })

  it('of the self-check lasts, whatever is pressed', async () => {
    const id = await search()
    decide(id)
    fail(id, 'checkFailed')
    finish()
    retryGpu()
    setGpuEnabled(false)
    setGpuEnabled(true)
    await search()
    expect(gpuWorkers()).toHaveLength(1)
    expect(gpuState()).toMatchObject({ state: 'failed', reason: 'checkFailed' })
    expect($gpuStatus.get().info.deviceName).toBe('Apple GPU')
  })

  it('covers a GPU worker that crashes or stops answering', async () => {
    const id = await search()
    gpuWorkers()[0]?.dispatchEvent(new Event('error', { cancelable: true }))
    expect(gpuState().reason).toBe('initFailed')
    retryGpu()
    decide(id)
    scanWorkers()[0]?.emit({ type: 'gpu:timeout', sessionId: id - 1 })
    expect(gpuState().state).toBe('active')
    scanWorkers()[0]?.emit({ type: 'gpu:timeout', sessionId: id })
    expect(gpuState()).toMatchObject({ state: 'failed', reason: 'timedOut' })
  })

  it('to find an adapter makes the GPU unavailable', async () => {
    const id = await search()
    fromGpu({
      type: 'gpu:info',
      info: { ...READY, state: 'unavailable', reason: 'softwareOnly' },
    })
    expect(gpuState()).toMatchObject({ sessionId: id, state: 'unavailable' })
    finish()
    await search()
    expect(gpuWorkers()).toHaveLength(1)
    expect($gpuEnabled.get()).toBe(true)
  })
})
