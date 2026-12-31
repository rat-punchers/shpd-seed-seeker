/// <reference lib="webworker" />
// Scans seed ranges and re-verifies seed sets off the main thread. Load with
// `new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' })`.

import init, {
  filter_seeds,
  SearchSession,
} from '../../engine/pkg/seedfinder.js'
import type { SearchWorkerRequest, SearchWorkerResponse } from './protocol'
import { runScan } from './scan'
import { ScreenedWindows } from './screened-windows'

const context = self as unknown as DedicatedWorkerGlobalScope
let active: { sessionId: number; stopped: boolean } | undefined
const engine = new URL('../../engine/pkg/seedfinder_bg.wasm', import.meta.url)
// wasm-bindgen shares in-flight and successful initialization. Ask again
// for each job so a failed download can recover on the same worker.
const ready = () => init({ module_or_path: engine })
const post = (message: SearchWorkerResponse) => context.postMessage(message)
// A MessageChannel round trip lets a queued stop in without the 4ms clamp
// nested timeouts get.
const channel = new MessageChannel()
const yielded: (() => void)[] = []
channel.port1.onmessage = () => yielded.shift()?.()
const yieldToMessages = () =>
  new Promise<void>((resolve) => {
    yielded.push(resolve)
    channel.port2.postMessage(null)
  })

const windows = new ScreenedWindows((sessionId) =>
  post({ type: 'gpu:timeout', sessionId })
)

async function runSearch(
  message: Extract<SearchWorkerRequest, { type: 'search:start' }>
) {
  // Install a distinct execution before awaiting WASM. IDs may be reused and
  // runScan can flush pending progress as a superseded execution unwinds.
  const run = { sessionId: message.sessionId, stopped: false }
  active = run
  const current = () => active === run
  try {
    await ready()
    if (!current()) return
    await runScan(message, {
      openSession: (...range) => new SearchSession(...range),
      windows,
      post: (response) => {
        if (current()) post(response)
      },
      yieldToMessages,
      current,
      stopped: () => run.stopped,
    })
  } catch (error) {
    if (current())
      post({
        type: 'search:error',
        sessionId: message.sessionId,
        error: error instanceof Error ? error.message : String(error),
      })
  } finally {
    if (current()) active = undefined
  }
}

async function runFilter(
  message: Extract<SearchWorkerRequest, { type: 'filter' }>
) {
  try {
    await ready()
    post({
      type: 'filter:result',
      requestId: message.requestId,
      resultJson: filter_seeds(
        message.queryJson,
        new Float64Array(message.seeds),
        message.trinkets ? JSON.stringify(message.trinkets) : undefined,
        message.baseQueryJson
      ),
    })
  } catch (error) {
    post({
      type: 'filter:error',
      requestId: message.requestId,
      error: error instanceof Error ? error.message : String(error),
    })
  }
}

context.addEventListener(
  'message',
  (event: MessageEvent<SearchWorkerRequest>) => {
    const message = event.data
    if (message.type === 'search:start') void runSearch(message)
    if (
      message.type === 'search:stop' &&
      active &&
      message.sessionId === active.sessionId
    ) {
      active.stopped = true
      windows.clear()
    }
    if (message.type === 'filter') void runFilter(message)
    if (message.type === 'gpu:port' || message.type === 'gpu:mode')
      windows.receive(message)
  }
)
