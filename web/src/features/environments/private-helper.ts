import clusterEngine from '../../generated/cluster-engine.json'
import { Helper } from './helper'
import { $privateHelper } from './helping'
import { keepAwake } from './wake-lock'

// The helper lives outside the panel, so closing the panel keeps helping.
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

export function startPrivateHelper(
  origin: string,
  name: string,
  workers: number,
  createWorker: () => Worker = scanWorker
) {
  stopPrivateHelper()
  const { host } = new URL(origin)
  $privateHelper.set({
    host,
    status: { tested: 0, matches: 0, rate: 0, active: 0 },
  })
  const helper = new Helper(
    { origin, engine: clusterEngine.native, privateHost: true },
    { role: 'join', device: { name, capacity: workers, kind: 'browser' } },
    createWorker,
    (status) => {
      // A stopped helper still publishes its final counters.
      if (current !== helper) return
      $privateHelper.set({ host, status })
      if (status.error) release()
    }
  )
  current = helper
  allowSleep = keepAwake()
  window.addEventListener('pagehide', stopPrivateHelper)
}

export function stopPrivateHelper() {
  window.removeEventListener('pagehide', stopPrivateHelper)
  const helper = current
  release()
  helper?.close(true)
  $privateHelper.set(undefined)
}
