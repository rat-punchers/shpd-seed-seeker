import { afterEach, beforeEach, describe, expect, it } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import {
  $gpuEnabled,
  $gpuIntroSeen,
  setGpuEnabled,
} from '../../../src/app/store/query'
import type { GpuInfo } from '../../../src/engine/gpu-protocol'
import { gpuLine } from '../../../src/features/advanced/settings/gpu-line'
import { Performance } from '../../../src/features/advanced/settings/Performance'
import { initialCoordinatorState } from '../../../src/features/search/coordinator-state'
import { $gpuStatus, type GpuStatus } from '../../../src/features/search/gpu'
import { searchStore } from '../../../src/features/search/store'
import {
  fromGpu,
  gpuWorkers,
  installFakeGpu,
  READY,
  stubWebGpu,
} from '../search/gpu-harness'

const HELP =
  'Speeds up searches your graphics chip can help with. Results stay the same.'
const STOPPED = 'Stopped after a graphics driver problem. Searches use the CPU.'

describe('the status line', () => {
  const status = (
    state: GpuStatus['state'],
    info: Partial<GpuInfo> = {}
  ): GpuStatus => ({
    sessionId: 1,
    state,
    reason: null,
    info: { ...READY, ...info },
  })
  const failed = (reason: GpuInfo['reason']) =>
    status('failed', { state: 'failed', reason })
  const nameless = { deviceName: null }
  const wrong =
    'gave different results in a check, so searches use the CPU.' as const
  const because = "search, because it wouldn't be faster" as const

  const rows: [string, GpuStatus, boolean, string | undefined][] = [
    ['unknown', status('starting', { state: 'unknown' }), true, undefined],
    ['ready, no search yet', status('off'), false, 'Apple GPU'],
    ['ready, no name', status('off', nameless), false, 'Your GPU'],
    ['starting', status('starting'), true, 'Apple GPU'],
    ['active', status('active'), true, 'Apple GPU · speeding up this search'],
    [
      'active, no name',
      status('active', nameless),
      true,
      'Your GPU · speeding up this search',
    ],
    [
      'active, ended',
      status('active'),
      false,
      'Apple GPU · sped up the last search',
    ],
    ['idle', status('idle'), true, `Apple GPU · not used for this ${because}`],
    [
      'idle, ended',
      status('idle'),
      false,
      `Apple GPU · not used for the last ${because}`,
    ],
    ['check failed', failed('checkFailed'), true, `Apple GPU ${wrong}`],
    ['setup failed', failed('initFailed'), true, STOPPED],
    ['device lost', failed('deviceLost'), false, STOPPED],
    ['timed out', failed('timedOut'), true, STOPPED],
    [
      'no adapter',
      status('off', { state: 'unavailable', reason: 'noAdapter' }),
      false,
      "This browser doesn't offer WebGPU.",
    ],
  ]
  for (const [name, value, running, text] of rows)
    it(`says ${text ?? 'nothing'} when ${name}`, () => {
      const line = gpuLine(value, true, running)
      expect(line?.text).toBe(text as string)
      // Try Again goes with a driver problem only.
      expect(line?.retry ?? false).toBe(text === STOPPED)
    })

  it('is empty while the switch is off, unless there is no GPU', () => {
    expect(gpuLine(status('off'), false, false)).toBeUndefined()
    expect(gpuLine(failed('deviceLost'), false, false)).toBeUndefined()
    expect(
      gpuLine(status('off', { state: 'unavailable' }), false, false)?.text
    ).toBe("This browser doesn't offer WebGPU.")
  })
})

describe('the setting', () => {
  let root: Root | undefined
  let container: HTMLDivElement

  beforeEach(() => {
    Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  })
  afterEach(() => {
    act(() => root?.unmount())
    document.body.innerHTML = ''
  })
  // Resets the stores, so only after the setting is gone.
  installFakeGpu()

  async function render() {
    container = document.createElement('div')
    document.body.append(container)
    await act(async () => {
      root = createRoot(container)
      root.render(
        <TooltipProvider>
          <Performance />
        </TooltipProvider>
      )
    })
  }
  const setting = () =>
    container.querySelector<HTMLElement>('[data-testid="gpu-setting"]')
  const gpuSwitch = () =>
    setting()?.querySelector<HTMLButtonElement>('[role="switch"]')
  const button = (name: string) =>
    [...container.querySelectorAll('button')].find(
      (element) => element.textContent?.trim() === name
    )
  const click = (element: HTMLElement | null | undefined) =>
    act(async () => element?.click())

  it('names itself, explains itself and is on by default', async () => {
    await render()
    const label = setting()?.querySelector('label')
    expect(label?.textContent).toBe('GPU acceleration')
    expect(label?.htmlFor).toBe(gpuSwitch()?.id as string)
    expect(setting()?.textContent).toBe(`GPU acceleration${HELP}`)
    expect(gpuSwitch()?.getAttribute('aria-checked')).toBe('true')
  })

  it('loads the GPU only once Performance opens with the switch on', async () => {
    await render()
    expect(gpuWorkers()).toEqual([])
    await act(async () => setGpuEnabled(false))
    await click(button('Performance'))
    expect(gpuWorkers()).toEqual([])
    await click(button('Performance'))
    await act(async () => $gpuEnabled.set(true))
    expect(gpuWorkers()).toHaveLength(1)
    await act(async () => fromGpu({ type: 'gpu:info', info: READY }))
    expect(setting()?.textContent).toBe(`GPU acceleration${HELP}Apple GPU`)
  })

  it('opens with the switch on and shows the device', async () => {
    await render()
    await click(button('Performance'))
    expect(gpuWorkers()).toHaveLength(1)
  })

  it('saves the switch and stays usable during a search', async () => {
    searchStore.setState(() => ({
      ...initialCoordinatorState(),
      state: 'running',
    }))
    await render()
    await click(gpuSwitch())
    expect($gpuEnabled.get()).toBe(false)
    expect(localStorage.getItem('seed-seeker-v2-gpu')).toBe('off')
    expect($gpuIntroSeen.get()).toBe(true)
    expect(gpuSwitch()?.disabled).toBe(false)
    await click(gpuSwitch())
    expect(localStorage.getItem('seed-seeker-v2-gpu')).toBe('on')
  })

  it('is off and disabled without WebGPU, and keeps the saved choice', async () => {
    stubWebGpu(false)
    await render()
    expect(setting()?.textContent).toBe(
      `GPU acceleration${HELP}This browser doesn't offer WebGPU.`
    )
    expect(gpuSwitch()?.getAttribute('aria-checked')).toBe('false')
    expect(gpuSwitch()?.disabled).toBe(true)
    await click(gpuSwitch())
    expect($gpuEnabled.get()).toBe(true)
    expect(localStorage.getItem('seed-seeker-v2-gpu')).toBeNull()
  })

  it('blames the graphics chip when the browser has WebGPU', async () => {
    await render()
    await click(button('Performance'))
    await act(async () =>
      fromGpu({
        type: 'gpu:info',
        info: { ...READY, state: 'unavailable', reason: 'softwareOnly' },
      })
    )
    expect(setting()?.textContent).toBe(
      `GPU acceleration${HELP}No supported graphics chip found.`
    )
    expect(gpuSwitch()?.disabled).toBe(true)
  })

  it('follows the search from this one to the last one', async () => {
    const search = { ...initialCoordinatorState(), sessionId: 4 }
    searchStore.setState(() => ({ ...search, state: 'running' }))
    $gpuStatus.set({ sessionId: 4, state: 'active', reason: null, info: READY })
    await render()
    expect(setting()?.textContent).toContain('· speeding up this search')
    await act(async () =>
      searchStore.setState(() => ({ ...search, state: 'completed' }))
    )
    expect(setting()?.textContent).toContain('· sped up the last search')
  })

  it('starts over with Try Again after a driver problem', async () => {
    await render()
    await click(button('Performance'))
    await act(async () =>
      fromGpu({
        type: 'gpu:info',
        info: { ...READY, state: 'failed', reason: 'initFailed' },
      })
    )
    expect(setting()?.textContent).toContain(STOPPED)
    await click(button('Try Again'))
    expect(gpuWorkers()).toHaveLength(2)
    expect(gpuWorkers()[0]?.terminated).toBe(true)
    expect(button('Try Again')).toBeUndefined()
    await act(async () => fromGpu({ type: 'gpu:info', info: READY }))
    expect(setting()?.textContent).toContain('Apple GPU')
  })
})
