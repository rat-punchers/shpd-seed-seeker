// The GPU worker's job, apart from loading its engine: prepares one search at
// a time and answers the scan workers' screening requests.
import { DispatchSizer } from './gpu-dispatch'
import type { GpuScreen } from './gpu-pkg/seedfinder_gpu.js'
import {
  type GpuInfo,
  type GpuReason,
  type GpuState,
  type GpuWorkerRequest,
  type GpuWorkerResponse,
  isGpuReason,
  type ScreenRequest,
  type ScreenResponse,
  UNKNOWN_GPU,
} from './gpu-protocol'

export type Screener = Pick<GpuScreen, 'info' | 'prepare' | 'screen'>

/** Windows screened at once: the screener has two sets of buffers. */
const MAX_RUNNING = 2

interface Session {
  id: number
  active: boolean
}

interface Job {
  port: MessagePort
  request: ScreenRequest
}

/** What a rejected setup says about the GPU. */
function setupFailure(error: unknown): GpuInfo {
  const reason = isGpuReason(error) ? error : 'initFailed'
  const missing = reason === 'noAdapter' || reason === 'softwareOnly'
  return { ...UNKNOWN_GPU, state: missing ? 'unavailable' : 'failed', reason }
}

function joined(parts: Uint32Array[]): Uint32Array {
  const [first] = parts
  if (parts.length === 1 && first) return first
  const all = new Uint32Array(parts.reduce((sum, part) => sum + part.length, 0))
  let at = 0
  for (const part of parts) {
    all.set(part, at)
    at += part.length
  }
  return all
}

export class GpuScreenService {
  private info: GpuInfo = UNKNOWN_GPU
  private readonly screener: Promise<Screener | undefined>
  private session: Session | undefined
  /** Settles once no `prepare` runs. They must not overlap: the screener
   * keeps the query of whichever one finishes last. */
  private prepared: Promise<void> = Promise.resolve()
  private queue: Job[] = []
  private running = 0
  private readonly dispatch = new DispatchSizer()

  constructor(
    create: () => Promise<Screener>,
    private readonly post: (message: GpuWorkerResponse) => void
  ) {
    this.screener = create().then(
      (screener) => {
        this.postInfo(JSON.parse(screener.info()) as GpuInfo)
        return screener
      },
      (error: unknown) => {
        this.postInfo(setupFailure(error))
        return undefined
      }
    )
  }

  receive(message: GpuWorkerRequest): void {
    if (message.type === 'gpu:port') {
      const { port } = message
      port.onmessage = (event: MessageEvent<ScreenRequest>) => {
        this.queue.push({ port, request: event.data })
        this.pump()
      }
    }
    if (message.type === 'gpu:prepare') {
      const session = { id: message.sessionId, active: false }
      this.session = session
      this.prepared = this.prepared.then(() =>
        this.prepare(session, message.queryJson)
      )
    }
    if (message.type === 'gpu:end' && this.session?.id === message.sessionId)
      this.session = undefined
  }

  private postInfo(info: GpuInfo): void {
    this.info = info
    this.post({ type: 'gpu:info', info })
  }

  private settle(
    session: Session,
    state: GpuState,
    reason: GpuReason | null
  ): void {
    if (this.session !== session) return
    session.active = state === 'active'
    if (state === 'failed') this.postInfo({ ...this.info, state, reason })
    this.post({ type: 'gpu:status', sessionId: session.id, state, reason })
  }

  private async prepare(session: Session, queryJson: string): Promise<void> {
    const screener = await this.screener
    if (this.session !== session) return
    if (!screener) {
      const { state, reason } = this.info
      this.settle(
        session,
        state === 'unavailable' ? 'unavailable' : 'failed',
        reason
      )
      return
    }
    try {
      const answer = JSON.parse(await screener.prepare(queryJson)) as {
        state: GpuState
        reason: GpuReason | null
      }
      this.settle(session, answer.state, answer.reason)
    } catch (error) {
      // The screener rejects a query it cannot read with a message, and such
      // a query has nothing to screen for. An Error means that it crashed.
      if (error instanceof Error) this.settle(session, 'failed', 'initFailed')
      else this.settle(session, 'idle', 'noFilters')
    }
  }

  private pump(): void {
    while (this.running < MAX_RUNNING) {
      const job = this.queue.shift()
      if (!job) return
      this.running += 1
      void this.answer(job).finally(() => {
        this.running -= 1
        this.pump()
      })
    }
  }

  private async answer({ port, request }: Job): Promise<void> {
    const { id, sessionId, startSeed, count } = request
    const reply = (message: ScreenResponse, transfer: Transferable[] = []) =>
      port.postMessage(message, transfer)
    const screener = await this.screener
    const parts: Uint32Array[] = []
    let done = 0
    while (done < count) {
      const session = this.session
      // The screener applies the latest prepared query. Seeds screened with
      // another search's query would be lost, so check before every dispatch.
      if (!screener || session?.id !== sessionId || !session.active) {
        reply({ type: 'failed', id, reason: this.info.reason ?? 'noFilters' })
        return
      }
      const seeds = Math.min(this.dispatch.size, count - done)
      const began = performance.now()
      try {
        const offsets = await screener.screen(startSeed + done, seeds)
        const base = done
        parts.push(base === 0 ? offsets : offsets.map((at) => at + base))
      } catch (error) {
        const reason = isGpuReason(error) ? error : 'deviceLost'
        this.settle(session, 'failed', reason)
        reply({ type: 'failed', id, reason })
        return
      }
      this.dispatch.measured(seeds, performance.now() - began)
      done += seeds
    }
    const offsets = joined(parts)
    reply({ type: 'screened', id, offsets }, [offsets.buffer])
  }
}
