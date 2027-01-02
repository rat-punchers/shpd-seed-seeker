import type { ParsedSeed } from '../../engine/types'
import type { HelperGpu } from '../search/gpu-loan'
import type {
  SearchWorkerRequest,
  SearchWorkerResponse,
} from '../search/protocol'
import { type Activity, Meter } from './activity'
import { Connection, type Endpoint } from './connection'
import { paceDelay, ROOM_PACE } from './pacing'
import { progressFrames } from './progress-frames'
import {
  type Assignment,
  type Credentials,
  type Environment,
  type HelperEvent,
  validAssignment,
  validPeer,
  validSlot,
} from './protocol'
import { canonicalizeClusterQuery } from './query-canonical'

const CLOUD_FLUSH_MS = 10_000
const MAX_TASK_MATCHES = 2_048
export const TASK_WATCHDOG_MS = 5 * 60_000

type HelperCredentials =
  | Extract<Credentials, { role: 'join' }>
  | { role: 'resume'; token: string; capacity: number; proof?: string }

export interface HelperStatus extends Activity {
  peer?: Environment
  active: number
  error?: string
}

interface Slot {
  runId: number
  worker: Worker
  assignment?: Assignment
  startedAt: number
  cursor: number
  sentCursor: number
  matches: number
  lastSent: number
  /** Progress waiting for its pace. */
  held?: ReturnType<typeof setTimeout>
  watchdog?: ReturnType<typeof setTimeout>
}

/** Both a phone and the headless client run the same real Find scan worker.
 * No Find tab, saved query or result file is shared from the helper. */
export class Helper {
  private connection: Connection<HelperEvent>
  private capacity: number
  private readonly batchCloud: boolean
  private peer?: Environment
  private slots = new Map<number, Slot>()
  private meter = new Meter()
  private timer: ReturnType<typeof setInterval>
  private error?: string

  constructor(
    endpoint: Endpoint,
    credentials: HelperCredentials,
    private readonly createWorker: () => Worker,
    private readonly changed: (status: HelperStatus, token?: string) => void,
    private readonly gpu?: HelperGpu
  ) {
    this.batchCloud = Boolean(endpoint.room)
    this.capacity =
      credentials.role === 'join'
        ? credentials.device.capacity
        : credentials.capacity
    this.connection = new Connection<HelperEvent>(
      endpoint,
      credentials.role === 'join'
        ? credentials
        : {
            role: 'resume',
            token: credentials.token,
            proof: credentials.proof,
          },
      (event) => this.receive(event),
      (error) => {
        this.peer = undefined
        this.error = error
        this.stop()
        if (!error) return
        clearInterval(this.timer)
        this.gpu?.close()
      }
    )
    this.timer = setInterval(() => this.publish(), 1_000)
  }

  private publish(token?: string) {
    const active = [...this.slots.values()].filter((s) => s.assignment).length
    const { peer, error } = this
    this.changed({ peer, active, error, ...this.meter.read(active > 0) }, token)
  }

  private receive(event: HelperEvent): boolean {
    if (event.type === 'paired' || event.type === 'settings') {
      if (
        !validPeer(event.peer) ||
        event.peer.capacity > this.capacity ||
        (event.type === 'paired' && this.peer !== undefined) ||
        (event.type === 'settings' &&
          (this.peer?.id !== event.peer.id ||
            this.capacity !== event.peer.capacity))
      )
        return false
      this.capacity = event.peer.capacity
      this.peer = event.peer
      for (const index of this.slots.keys()) {
        if (!event.peer.enabled || index >= event.peer.workers) this.stop(index)
      }
      this.publish(event.type === 'paired' ? event.token : undefined)
      return true
    }
    if (event.type === 'stop') {
      if (!this.peer) return false
      if (event.slot !== undefined && !validSlot(event.slot, this.capacity))
        return true
      this.stop(event.slot)
      return true
    }
    if (event.type !== 'scan' || !this.peer?.enabled) return false
    // Ignore malformed commands before touching any current assignment.
    if (!validAssignment(event, this.peer.workers)) return true
    const query = canonicalizeClusterQuery(event.queryJson)
    if (!query.ok) return true
    const {
      job,
      slot: index,
      range: { startSeed, endSeedExclusive },
    } = event
    const task: Assignment = {
      type: 'scan',
      job,
      slot: index,
      range: { startSeed, endSeedExclusive },
      queryJson: query.queryJson,
    }
    try {
      const slot = this.slots.get(index) ?? this.open(index)
      clearTimeout(slot.watchdog)
      clearTimeout(slot.held)
      slot.cursor = slot.sentCursor = startSeed
      slot.matches = 0
      slot.startedAt = slot.lastSent = performance.now()
      slot.assignment = task
      slot.watchdog = setTimeout(() => {
        if (slot.assignment === task) this.failed(task)
      }, TASK_WATCHDOG_MS)
      // The host may reuse job IDs. Worker messages belong to one execution.
      slot.worker.postMessage({
        type: 'search:start',
        sessionId: --slot.runId,
        segments: [task.range],
        queryJson: task.queryJson,
        gpuSessionId: this.gpu?.use(task.queryJson),
      } satisfies SearchWorkerRequest)
      this.publish()
    } catch {
      this.failed(task)
    }
    return true
  }

  private open(index: number) {
    const worker = this.createWorker()
    const slot: Slot = {
      worker,
      runId: 0,
      startedAt: 0,
      cursor: 0,
      sentCursor: 0,
      matches: 0,
      lastSent: 0,
    }
    this.slots.set(index, slot)
    this.gpu?.attach(worker)
    const scanned = (task: Assignment) =>
      slot.cursor === task.range.endSeedExclusive
    worker.onerror = () => {
      const task = slot.assignment
      if (task && !scanned(task)) this.failed(task)
    }
    worker.onmessage = ({ data }: MessageEvent<SearchWorkerResponse>) => {
      if (data.type === 'gpu:timeout') return this.gpu?.timedOut(data)
      const task = slot.assignment
      if (!task || !('sessionId' in data) || slot.runId !== data.sessionId)
        return
      // All tested. Only its last report may still be held.
      if (scanned(task)) return
      if (
        data.type === 'search:error' ||
        data.type === 'search:done' ||
        data.type === 'search:stopped'
      )
        return this.failed(task)
      if (data.type !== 'search:progress') return
      const from = slot.cursor
      const to = task.range.startSeed + (data.scanned[0] ?? 0)
      if (!Number.isSafeInteger(to) || to > task.range.endSeedExclusive)
        return this.failed(task)
      if (to <= from) return
      if (slot.matches + data.matches.length > MAX_TASK_MATCHES)
        return this.failed(task)
      slot.matches += data.matches.length
      this.meter.add(to - from, data.matches.length)
      slot.cursor = to
      this.report(slot, task, data.matches)
    }
    return slot
  }

  /** Sends the progress so far. Matches go out at once: hosts do not time the
   * seeds tested before one. */
  private report(slot: Slot, task: Assignment, matches: ParsedSeed[] = []) {
    clearTimeout(slot.held)
    const now = performance.now()
    const { startSeed, endSeedExclusive } = task.range
    const finished = slot.cursor === endSeedExclusive
    if (!matches.length) {
      const batched = this.batchCloud && now - slot.lastSent < CLOUD_FLUSH_MS
      if (batched && !finished) return
      const wait = paceDelay(
        ROOM_PACE,
        slot.cursor - startSeed,
        now - slot.startedAt
      )
      if (wait > 0) {
        slot.held = setTimeout(() => this.report(slot, task), wait)
        return
      }
    }
    const { sentCursor, cursor } = slot
    for (const frame of progressFrames(task.job, sentCursor, cursor, matches))
      this.connection.send(frame)
    slot.sentCursor = cursor
    slot.lastSent = now
    if (!finished) return
    clearTimeout(slot.watchdog)
    slot.watchdog = undefined
    slot.assignment = undefined
  }

  private failed(task: Assignment) {
    this.connection.send({ type: 'failed', job: task.job })
    this.stop(task.slot)
  }

  private stop(index?: number) {
    for (const [id, slot] of this.slots) {
      if (index !== undefined && index !== id) continue
      clearTimeout(slot.watchdog)
      clearTimeout(slot.held)
      slot.watchdog = undefined
      slot.assignment = undefined
      this.gpu?.detach(slot.worker)
      slot.worker.terminate()
      this.slots.delete(id)
    }
    if (!this.slots.size) this.gpu?.rest()
    this.publish()
  }

  close(forget = false) {
    clearInterval(this.timer)
    this.peer = undefined
    this.stop()
    this.gpu?.close()
    if (forget) this.connection.leave()
    else this.connection.close()
  }
}
