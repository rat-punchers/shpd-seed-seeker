import { afterEach, beforeEach, expect, it } from 'bun:test'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import {
  $mode,
  closeSettings,
  openSettings,
  setMode,
} from '../../../src/app/store/mode'
import { $workerCount, setWorkerCount } from '../../../src/app/store/query'
import { controller } from '../../../src/features/environments/controller'
import { $browserHelper } from '../../../src/features/environments/helping'
import { SettingsWorkspace } from '../../../src/features/settings/SettingsWorkspace'
import { installFakeGpu } from '../search/gpu-harness'

let root: Root | undefined
let container: HTMLDivElement

function stubCores(count: number) {
  Object.defineProperty(navigator, 'hardwareConcurrency', {
    configurable: true,
    get: () => count,
  })
}

async function render() {
  act(() => root?.unmount())
  container = document.createElement('div')
  document.body.append(container)
  await act(async () => {
    root = createRoot(container)
    root.render(
      <TooltipProvider>
        <SettingsWorkspace />
      </TooltipProvider>
    )
  })
}

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  stubCores(8)
})
afterEach(() => {
  act(() => root?.unmount())
  root = undefined
  document.body.innerHTML = ''
  $browserHelper.set(undefined)
  controller.disconnect()
  Reflect.deleteProperty(navigator, 'hardwareConcurrency')
  setMode('find')
  localStorage.clear()
})
installFakeGpu()

const names = (selector: string) =>
  [...container.querySelectorAll(selector)].map((node) =>
    node.getAttribute('aria-label')
  )

it('sets the worker count, and has no Workers slider on one core', async () => {
  setWorkerCount(8)
  await render()
  const slider = container.querySelector<HTMLElement>('[role="slider"]')
  expect(container.textContent).toContain('8 of 8 cores')
  await act(async () =>
    slider?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Home', bubbles: true })
    )
  )
  expect($workerCount.get()).toBe(1)
  expect(container.textContent).toContain('1 of 8 cores')
  stubCores(1)
  await render()
  expect(container.textContent).toContain('GPU acceleration')
  expect(container.querySelector('[role="slider"]')).toBeNull()
  expect(container.textContent).not.toContain('Workers')
})

it('returns to the workspace it opened from, which is what a later visit restores', () => {
  setMode('analyze')
  openSettings()
  expect($mode.get()).toBe('settings')
  expect(localStorage.getItem('seed-seeker-v2-mode')).toBe('analyze')
  openSettings('environments')
  closeSettings()
  expect($mode.get()).toBe('analyze')
})

it('offers setup guides alone, and switches once devices connect', async () => {
  await render()
  expect(names('section.env-node')).toEqual(['This device'])
  expect(container.querySelectorAll('button.env-node')).toHaveLength(2)
  // With no other device, turning this one off would only stop searches.
  expect(names('.env-node [role="switch"]')).toEqual([])
  await act(async () =>
    controller.setState((state) => ({
      ...state,
      status: 'online',
      peers: [
        {
          id: 'a',
          name: 'Pocket',
          kind: 'browser',
          capacity: 4,
          workers: 1,
          enabled: true,
          online: false,
        },
      ],
    }))
  )
  expect(names('.env-node [role="switch"]')).toEqual([
    'Use This device',
    'Use Pocket',
  ])
  expect(container.textContent).toContain('1 ready')
  expect(
    container.querySelector('section[aria-label="Pocket"]')?.textContent
  ).toContain('Offline')
})

it('shows whom this browser helps, and why it cannot', async () => {
  const status = { tested: 0, matches: 0, rate: 0, active: 0 }
  $browserHelper.set({ origin: 'https://box.example.ts.net', status })
  await render()
  expect(container.textContent).toContain('box.example.ts.net')
  expect(container.textContent).toContain('Connecting…')
  await act(async () =>
    $browserHelper.set({
      origin: 'https://box.example.ts.net',
      status: { ...status, error: 'Could not reach the cluster.' },
    })
  )
  expect(container.querySelector('[role="alert"]')?.textContent).toBe(
    'Could not reach the cluster.'
  )
  expect(container.textContent).toContain('Try another address')
  expect(container.textContent).not.toContain('is working for another search')
})
