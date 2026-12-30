import { afterEach, expect, it } from 'bun:test'
import {
  $contributions,
  controller,
} from '../../../src/features/environments/controller'
import {
  decide,
  gpuState,
  gpuWorkers,
  installFakeGpu,
  installSearch,
  scanWorkers,
} from '../search/gpu-harness'

const original = controller.state
const { coordinator, search } = installSearch()
installFakeGpu()
afterEach(() => {
  coordinator().cancel()
  controller.set(original)
  $contributions.set(undefined)
})

it('prepares the GPU only while this device is scanning', async () => {
  controller.set({ status: 'online', peers: [], local: false })
  const id = await search(1)
  expect(gpuWorkers()).toHaveLength(0)
  expect(scanWorkers()).toHaveLength(0)
  controller.setState((state) => ({ ...state, local: true }))
  expect(gpuWorkers()[0]?.types()).toContain('gpu:prepare')
  decide(id)
  expect(gpuState().state).toBe('active')
  controller.setState((state) => ({ ...state, local: false }))
  expect(gpuWorkers()[0]?.types().at(-1)).toBe('gpu:end')
  expect(gpuState().state).toBe('off')
  coordinator().cancel()
})
