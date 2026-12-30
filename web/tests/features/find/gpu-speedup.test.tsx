import { afterEach, beforeEach, expect, it, jest } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { $gpuIntroSeen, setGpuEnabled } from '../../../src/app/store/query'
import type { GpuState } from '../../../src/engine/gpu-protocol'
import { SearchStatusCard } from '../../../src/features/find/SearchStatusCard'
import {
  type CoordinatorState,
  initialCoordinatorState,
} from '../../../src/features/search/coordinator-state'
import { $gpuNote, $gpuStatus } from '../../../src/features/search/gpu'
import { clearResults, searchStore } from '../../../src/features/search/store'
import {
  addResultsTab,
  selectResultsTab,
} from '../../../src/features/search/tabs'
import { installFakeGpu, READY } from '../search/gpu-harness'

/** Reports every element in view, until a test scrolls it away. */
let inView = true
const observers = new Set<() => void>()
class FakeObserver {
  private report = () => {}
  constructor(
    private readonly callback: (entries: { isIntersecting: boolean }[]) => void
  ) {}
  observe() {
    this.report = () => this.callback([{ isIntersecting: inView }])
    observers.add(this.report)
    this.report()
  }
  disconnect() {
    observers.delete(this.report)
  }
}
const scroll = (visible: boolean) =>
  act(() => {
    inView = visible
    for (const report of observers) report()
  })
const RealObserver = globalThis.IntersectionObserver

let root: Root | undefined
let container: HTMLDivElement

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  Object.assign(globalThis, { IntersectionObserver: FakeObserver })
  inView = true
  jest.useFakeTimers()
})
afterEach(() => {
  act(() => {
    root?.unmount()
    // Flush Happy-DOM's batched 0ms timeout queue before leaving fake timers;
    // otherwise its pending bucket stays non-null and wedges setTimeout(fn, 0)
    // for the rest of the test process.
    jest.advanceTimersByTime(0)
  })
  jest.useRealTimers()
  Object.assign(globalThis, { IntersectionObserver: RealObserver })
  document.body.innerHTML = ''
})
// Resets the stores, so only after the card is gone.
installFakeGpu()

const show = (state: Partial<CoordinatorState>) =>
  act(() => searchStore.setState((current) => ({ ...current, ...state })))
const gpu = (state: GpuState, sessionId = 5) =>
  act(() => $gpuStatus.set({ sessionId, state, reason: null, info: READY }))
const wait = (ms: number) => act(() => jest.advanceTimersByTime(ms))

/** Search 5 is scanning, and the GPU does `state` for it. */
function render(state: GpuState = 'active') {
  searchStore.setState(() => ({
    ...initialCoordinatorState(),
    sessionId: 5,
    state: 'running',
    tested: 5_000_000,
    rate: 1_234_000_000,
  }))
  container = document.createElement('div')
  document.body.append(container)
  gpu(state)
  act(() => {
    root = createRoot(container)
    root.render(
      <TooltipProvider>
        <SearchStatusCard />
      </TooltipProvider>
    )
  })
}

const LABEL = "Apple GPU is ruling out seeds that can't match."
const tag = () =>
  container.querySelector<HTMLElement>(`button[aria-label="${LABEL}"]`)
const note = () => container.querySelector('[role="alert"]')
const setVisibility = (state: 'visible' | 'hidden') =>
  act(() => {
    Object.defineProperty(document, 'visibilityState', {
      configurable: true,
      value: state,
    })
    document.dispatchEvent(new Event('visibilitychange'))
  })

it('tags the rate while the GPU screens', () => {
  render()
  expect(tag()?.textContent).toBe('GPU')
  expect(tag()?.getAttribute('aria-label')).toBe(LABEL)
  // It sits in the label row; the value keeps its line.
  expect(tag()?.parentElement?.textContent).toBe('RateGPU')
  expect(container.textContent).toContain('1.23B/s')
  // Keyboard users reach the tooltip.
  act(() => tag()?.focus())
  expect(document.querySelector('[role="tooltip"]')?.textContent).toBe(LABEL)
})

it('has no tag in any other state', () => {
  render('starting')
  for (const state of [
    'starting',
    'off',
    'idle',
    'failed',
    'unavailable',
  ] as const) {
    gpu(state)
    expect(tag()).toBeNull()
  }
})

it('has no tag while saved seeds are re-checked, or once the search ended', () => {
  render()
  show({ filtering: true, refined: { kept: 0, of: 3 } })
  expect(tag()).toBeNull()
  show({ filtering: false })
  expect(tag()).not.toBeNull()
  show({ state: 'stopping' })
  expect(tag()).not.toBeNull()
  show({ state: 'completed' })
  expect(tag()).toBeNull()
})

it('has no tag and no note in a results tab of another search', () => {
  render()
  wait(2_000)
  expect(note()).not.toBeNull()
  act(() => void addResultsTab())
  show({ sessionId: 6, state: 'completed' })
  expect(tag()).toBeNull()
  expect(note()).toBeNull()
  // Clearing that tab changes nothing for the search in the first one.
  act(() => clearResults())
  act(() => selectResultsTab(1))
  expect(tag()).not.toBeNull()
  expect(note()).not.toBeNull()
})

it('notes the first speed-up after 2 seconds, once per device', () => {
  render()
  wait(1_999)
  expect(note()).toBeNull()
  expect($gpuIntroSeen.get()).toBe(false)
  wait(1)
  expect(note()?.textContent).toBe(
    'Sped up by your GPU' +
      'Results stay the same. You can turn this off in Advanced, under Performance.' +
      'Got it'
  )
  expect($gpuIntroSeen.get()).toBe(true)
  expect(localStorage.getItem('seed-seeker-v2-gpu-intro-seen')).toBe('true')
  // A fast search ends before anyone reads it.
  show({ state: 'completed' })
  expect(note()).not.toBeNull()
  act(() => note()?.querySelector('button')?.click())
  expect(note()).toBeNull()
  show({ state: 'running' })
  wait(5_000)
  expect(note()).toBeNull()
})

it('starts the 2 seconds over when the speed-up or the page went away', () => {
  render()
  wait(1_500)
  gpu('starting')
  gpu('active')
  wait(1_500)
  expect(note()).toBeNull()
  setVisibility('hidden')
  wait(5_000)
  setVisibility('visible')
  wait(1_500)
  expect(note()).toBeNull()
  wait(500)
  expect(note()).not.toBeNull()
})

it('waits until the results are scrolled into view', () => {
  inView = false
  render()
  wait(10_000)
  expect(note()).toBeNull()
  scroll(true)
  wait(1_500)
  scroll(false)
  scroll(true)
  wait(1_500)
  expect(note()).toBeNull()
  wait(500)
  expect(note()).not.toBeNull()
})

it('never shows the note for an idle, failed or missing GPU', () => {
  render('idle')
  for (const state of ['idle', 'failed', 'unavailable', 'off'] as const) {
    gpu(state)
    wait(5_000)
    expect(note()).toBeNull()
  }
  expect($gpuIntroSeen.get()).toBe(false)
})

it('closes the note when the switch is touched or the results are cleared', () => {
  render()
  wait(2_000)
  act(() => setGpuEnabled(false))
  expect($gpuNote.get()).toBe(false)
  act(() => {
    $gpuNote.set(true)
    searchStore.setState((state) => ({ ...state, state: 'completed' }))
  })
  gpu('active')
  expect(note()).not.toBeNull()
  act(() => clearResults())
  expect(note()).toBeNull()
  expect($gpuNote.get()).toBe(false)
})
