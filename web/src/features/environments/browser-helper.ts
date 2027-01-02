import { BorrowedGpu } from '../search/gpu-loan'
import type { Endpoint } from './connection'
import { Helper } from './helper'
import { $browserHelper } from './helping'
import { $profile } from './profile'
import type { Device } from './protocol'
import { keepAwake } from './wake-lock'

// The helper lives outside the guide and Settings, so leaving them keeps
// helping.
let current: Helper | undefined
let allowSleep: (() => void) | undefined

function release() {
  allowSleep?.()
  allowSleep = undefined
  current = undefined
}

const scanWorker = () =>
  new Worker(new URL('../search/worker.ts', import.meta.url), {
    type: 'module',
  })

export interface HelpTarget {
  endpoint: Endpoint
  /** Cloud rooms need one. Private hosts trust their network. */
  invitation?: string
}

export function startBrowserHelper(
  { endpoint, invitation }: HelpTarget,
  device: Omit<Device, 'kind'>,
  ranked = false,
  createWorker: () => Worker = scanWorker
) {
  stopBrowserHelper()
  const origin = endpoint.room ? undefined : endpoint.origin
  $browserHelper.set({
    origin,
    status: { tested: 0, matches: 0, rate: 0, active: 0 },
  })
  const helper = new Helper(
    endpoint,
    {
      role: 'join',
      proof: endpoint.room && ranked ? $profile.state?.proof : undefined,
      ...(invitation ? { token: invitation } : {}),
      device: { ...device, kind: 'browser' },
    },
    createWorker,
    (status) => {
      // A stopped helper still publishes its final counters.
      if (current !== helper) return
      $browserHelper.set({ origin, status })
      if (status.error) release()
    },
    new BorrowedGpu()
  )
  current = helper
  allowSleep = keepAwake()
  window.addEventListener('pagehide', stopBrowserHelper)
}

export function stopBrowserHelper() {
  window.removeEventListener('pagehide', stopBrowserHelper)
  const helper = current
  release()
  helper?.close(true)
  $browserHelper.set(undefined)
}
