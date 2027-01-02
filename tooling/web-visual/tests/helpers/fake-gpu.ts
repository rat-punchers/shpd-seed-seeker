import type { Page } from '@playwright/test'

/** What a fake GPU worker finds, and decides about every search. */
export type FakeGpuOutcome = 'active' | 'idle' | 'checkFailed' | 'deviceLost'

/** What the page asked of its fake GPU workers so far. */
export const fakeGpuUse = (page: Page) =>
  page.evaluate(
    () =>
      (window as unknown as { fakeGpuUse: FakeGpuUse }).fakeGpuUse ?? undefined
  )

export interface FakeGpuUse {
  setups: number
  windows: number
  running: number
}

/** Makes `navigator.gpu` present or absent, whatever this browser has. */
export async function stubWebGpu(page: Page, present: boolean): Promise<void> {
  await page.addInitScript((value) => {
    Object.defineProperty(Navigator.prototype, 'gpu', {
      configurable: true,
      get: () => (value ? {} : undefined),
    })
  }, present)
}

/**
 * Replaces the app's GPU worker with one that needs no GPU. It speaks the web app's
 * protocol (`web/src/engine/gpu-protocol.ts`) and answers the real scan
 * workers on the ports it is sent. It rules no seed out, so a search finds
 * what it finds without a GPU. The first GPU worker of the page gets the first
 * outcome, the next one (after Try Again) the second, and the last outcome
 * repeats. `deviceLost` is `active` until the first window is screened.
 */
export async function installFakeGpuWorker(
  page: Page,
  outcomes: FakeGpuOutcome[]
): Promise<void> {
  await page.addInitScript((outcomes) => {
    const RealWorker = window.Worker
    let started = 0
    const use = { setups: 0, windows: 0, running: 0 }
    Object.assign(window, { fakeGpuUse: use })

    class FakeGpuWorker extends EventTarget {
      private readonly outcome =
        outcomes[Math.min(started++, outcomes.length - 1)] ?? 'active'
      private sessionId = 0

      constructor() {
        super()
        use.running += 1
        this.info()
      }

      private emit(data: unknown) {
        setTimeout(() => {
          this.dispatchEvent(new MessageEvent('message', { data }))
        }, 0)
      }

      private info(reason?: string) {
        this.emit({
          type: 'gpu:info',
          info: {
            state: reason ? 'failed' : 'ready',
            reason: reason ?? null,
            deviceName: 'Apple M4 Pro',
            backend: 'webgpu',
          },
        })
      }

      private status(state: string, reason: string | null = null) {
        if (state === 'failed') this.info(reason ?? undefined)
        this.emit({
          type: 'gpu:status',
          sessionId: this.sessionId,
          state,
          reason,
        })
      }

      postMessage(message: {
        type: string
        sessionId?: number
        port?: MessagePort
      }) {
        if (message.type === 'gpu:port' && message.port)
          this.serve(message.port)
        if (message.type !== 'gpu:prepare') return
        this.sessionId = message.sessionId ?? 0
        use.setups += 1
        if (this.outcome === 'idle') this.status('idle', 'lowGain')
        else if (this.outcome === 'checkFailed')
          this.status('failed', 'checkFailed')
        else this.status('active')
      }

      private serve(port: MessagePort) {
        port.onmessage = ({ data }) => {
          const { id, count } = data as { id: number; count: number }
          use.windows += 1
          if (this.outcome === 'deviceLost') {
            port.postMessage({ type: 'failed', id })
            this.status('failed', 'deviceLost')
            return
          }
          const offsets = Uint32Array.from({ length: count }, (_, at) => at)
          port.postMessage({ type: 'screened', id, offsets })
        }
      }

      terminate() {
        use.running -= 1
        Object.assign(this, { dispatchEvent: () => false })
      }
    }

    function Worker(url: string | URL, options?: WorkerOptions) {
      if (/gpu[.-]worker/.test(String(url))) return new FakeGpuWorker()
      return new RealWorker(url, options)
    }
    Worker.prototype = RealWorker.prototype
    Object.assign(window, { Worker })
  }, outcomes)
}
