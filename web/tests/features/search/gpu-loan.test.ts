import { afterEach, beforeEach, expect, it } from 'bun:test'
import { setGpuEnabled } from '../../../src/app/store/query'
import { $gpuStatus } from '../../../src/features/search/gpu'
import { retryGpu } from '../../../src/features/search/gpu-control'
import { BorrowedGpu } from '../../../src/features/search/gpu-loan'
import {
  decide,
  FakeWorker,
  fromGpu,
  gpuState,
  gpuWorkers,
  installFakeGpu,
  installSearch,
  READY,
  stubWebGpu,
} from './gpu-harness'

installFakeGpu()
const { search, finish } = installSearch()

const A = '{"query":"a"}'
const B = '{"query":"b"}'
const UNTOUCHED = { sessionId: undefined, state: 'off', reason: null } as const
let gpu: BorrowedGpu
let helper: FakeWorker

beforeEach(() => {
  gpu = new BorrowedGpu()
  helper = new FakeWorker('helper')
  gpu.attach(helper as unknown as Worker)
})
afterEach(() => gpu.close())

const prepared = () =>
  gpuWorkers().flatMap((worker) =>
    worker.posted
      .filter(({ type }) => type === 'gpu:prepare')
      .map(({ sessionId }) => sessionId)
  )
const lastMode = () =>
  helper.posted.filter(({ type }) => type === 'gpu:mode').at(-1)
const fail = (sessionId: number) =>
  fromGpu({
    type: 'gpu:status',
    sessionId,
    state: 'failed',
    reason: 'deviceLost',
  })

it('screens for a helper, and Find hears only about the hardware', () => {
  const id = gpu.use(A)
  expect(id).toBeLessThan(0)
  decide(id)
  expect(lastMode()).toMatchObject({ on: true, sessionId: id })
  expect(gpuState()).toEqual(UNTOUCHED)
  expect($gpuStatus.get().info).toEqual(READY)
})

it('keeps one setup across leases, until the query changes', () => {
  const id = gpu.use(A)
  expect([gpu.use(A), gpu.use(A)]).toEqual([id, id])
  decide(id)
  expect(gpu.use(A)).toBe(id)
  expect(prepared()).toEqual([id])
  const next = gpu.use(B)
  expect(next).not.toBe(id)
  expect(prepared()).toEqual([id, next])
  // News about the query before is too late.
  decide(id)
  expect(lastMode()).toMatchObject({ on: false })
  expect(gpuWorkers()).toHaveLength(1)
})

it('stays on the CPU for a query the GPU would not speed up', () => {
  decide(gpu.use(A), 'idle')
  expect(lastMode()).toBeUndefined()
})

it('gives way to Find at once, and gets the GPU back after it', async () => {
  const id = gpu.use(A)
  decide(id)
  const find = await search()
  expect(lastMode()).toMatchObject({ on: false })
  expect(prepared()).toEqual([id, find])
  expect(gpuState()).toMatchObject({ sessionId: find, state: 'starting' })
  decide(find)
  // Another lease, and another query, while Find holds the GPU.
  expect(gpu.use(A)).toBe(id)
  const next = gpu.use(B)
  expect(prepared()).toEqual([id, find])
  expect(lastMode()).toMatchObject({ on: true, sessionId: find })
  expect(gpuState()).toMatchObject({ sessionId: find, state: 'active' })
  // An answer the helper still waited for cannot end Find's session.
  gpu.timedOut({ type: 'gpu:timeout', sessionId: id })
  expect(gpuState().state).toBe('active')
  finish()
  expect(prepared()).toEqual([id, find, next])
  decide(next)
  expect(lastMode()).toMatchObject({ on: true, sessionId: next })
  expect(gpuState()).toMatchObject({ sessionId: find, state: 'active' })
})

it('leaves the GPU worker to Find when helping ends', async () => {
  gpu.use(A)
  const find = await search()
  decide(find)
  gpu.close()
  expect(gpuWorkers()[0]?.terminated).toBe(false)
  expect(gpuState().state).toBe('active')
})

it('ends the GPU worker when helping ends, but not while it rests', () => {
  const id = gpu.use(A)
  gpu.rest()
  expect(gpuWorkers()[0]?.types().at(-1)).toBe('gpu:end')
  expect(gpuWorkers()[0]?.terminated).toBe(false)
  expect(gpu.use(A)).not.toBe(id)
  expect(gpuWorkers()).toHaveLength(1)
  gpu.detach(helper as unknown as Worker)
  const posted = helper.posted.length
  gpu.close()
  expect(gpuWorkers()[0]?.terminated).toBe(true)
  expect(helper.posted).toHaveLength(posted)
})

it('follows the switch while helping', () => {
  const id = gpu.use(A)
  decide(id)
  setGpuEnabled(false)
  expect(gpuWorkers()[0]?.terminated).toBe(true)
  expect(lastMode()).toMatchObject({ on: false })
  expect(gpu.use(B)).toBeLessThan(0)
  expect(gpuWorkers()).toHaveLength(1)
  setGpuEnabled(true)
  expect(gpuWorkers()).toHaveLength(2)
  decide(gpu.use(B))
  expect(lastMode()).toMatchObject({ on: true, sessionId: gpu.use(B) })
  expect(gpuState()).toEqual(UNTOUCHED)
})

it('carries on alone after a lost GPU, with one new chance', () => {
  const first = gpu.use(A)
  decide(first)
  fail(first)
  expect(lastMode()).toMatchObject({ on: false })
  expect($gpuStatus.get().info).toMatchObject({ reason: 'deviceLost' })
  expect(gpuState()).toEqual(UNTOUCHED)
  expect(gpu.use(A)).toBe(first)
  expect(gpuWorkers()).toHaveLength(1)
  const second = gpu.use(B)
  expect(gpuWorkers()).toHaveLength(2)
  decide(second)
  gpu.timedOut({ type: 'gpu:timeout', sessionId: second })
  expect($gpuStatus.get().info).toMatchObject({ reason: 'timedOut' })
  gpu.use(A)
  expect(gpuWorkers()).toHaveLength(2)
  retryGpu()
  expect(gpuWorkers()).toHaveLength(3)
  expect(prepared().at(-1)).toBe(gpu.use(A))
})

it("leaves Find its own chance after a helper's GPU was lost", async () => {
  fail(gpu.use(A))
  fail(gpu.use(B))
  expect(gpuWorkers()).toHaveLength(2)
  const find = await search()
  expect(gpuWorkers()).toHaveLength(3)
  expect(gpuState()).toMatchObject({ sessionId: find, state: 'starting' })
})

it('takes turns when this page helps twice', () => {
  const other = new BorrowedGpu()
  const first = gpu.use(A)
  const second = other.use(B)
  expect(prepared()).toEqual([first])
  gpu.close()
  expect(prepared()).toEqual([first, second])
  expect(gpuWorkers()[0]?.terminated).toBe(false)
  other.close()
  expect(gpuWorkers()[0]?.terminated).toBe(true)
})

it('downloads nothing without WebGPU', () => {
  stubWebGpu(false)
  gpu.use(A)
  expect(gpuWorkers()).toEqual([])
  expect(helper.posted).toEqual([])
})
