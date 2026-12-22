import type { Page } from '@playwright/test'

/** What a fake GPU worker finds, and decides about every search. */
export type FakeGpuOutcome =
  | 'active'
  | 'idle'
  | 'initFailed'
  | 'checkFailed'
  | 'deviceLost'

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
 * Replaces the app's GPU worker with one that needs no GPU. It speaks web-v2's
 * protocol (`web-v2/src/engine/gpu-protocol.ts`) and answers the real scan
 * workers on the ports it is sent. It rules no seed out, so a search finds
 * what it finds without a GPU. The first GPU worker of the page gets the first
 * outcome, the next one (after Try Again) the second, and the last outcome
 * repeats. `deviceLost` is `active` until the first window is screened.
 */
export async function installFakeGpuWorker(
  page: Page,
  outcomes: FakeGpuOutcome[],
  deviceName: string | null = 'Apple M4 Pro'
): Promise<void> {
  await page.addInitScript(
    ({ outcomes, deviceName }) => {
      const RealWorker = window.Worker
      let started = 0

      class FakeGpuWorker extends EventTarget {
        private readonly outcome =
          outcomes[Math.min(started++, outcomes.length - 1)] ?? 'active'
        private sessionId = 0

        constructor() {
          super()
          const failed =
            this.outcome === 'initFailed' ? this.outcome : undefined
          this.info(failed)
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
              deviceName: reason === 'initFailed' ? null : deviceName,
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
          if (this.outcome === 'idle') this.status('idle', 'lowGain')
          else if (this.outcome === 'checkFailed')
            this.status('failed', 'checkFailed')
          else if (this.outcome !== 'initFailed') this.status('active')
        }

        private serve(port: MessagePort) {
          port.onmessage = ({ data }) => {
            const { id, count } = data as { id: number; count: number }
            if (this.outcome === 'deviceLost') {
              port.postMessage({ type: 'failed', id, reason: 'deviceLost' })
              this.status('failed', 'deviceLost')
              return
            }
            const offsets = Uint32Array.from({ length: count }, (_, at) => at)
            port.postMessage({ type: 'screened', id, offsets })
          }
        }

        terminate() {
          Object.assign(this, { dispatchEvent: () => false })
        }
      }

      function Worker(url: string | URL, options?: WorkerOptions) {
        if (/gpu[.-]worker/.test(String(url))) return new FakeGpuWorker()
        return new RealWorker(url, options)
      }
      Worker.prototype = RealWorker.prototype
      Object.assign(window, { Worker })
    },
    { outcomes, deviceName }
  )
}
