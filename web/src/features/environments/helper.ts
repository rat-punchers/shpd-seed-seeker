import type { ParsedSeed } from '../../engine/types'
import { RESULT_CAP } from '../search/coordinator-state'
import type {
  SearchWorkerRequest,
  SearchWorkerResponse,
} from '../search/protocol'
import { type Activity, Meter } from './activity'
import { Connection, type Endpoint } from './connection'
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

const MAX_REPORT_BYTES = 400 * 1024
const REPORT_OVERHEAD_BYTES = 160
const CLOUD_FLUSH_MS = 10_000
const MAX_TASK_MATCHES = 2_048
export const TASK_WATCHDOG_MS = 5 * 60_000
const utf8 = new TextEncoder()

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
  cursor: number
  sentCursor: number
  matches: number
  lastSent: number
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
    private readonly changed: (status: HelperStatus, token?: string) => void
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
        if (error) clearInterval(this.timer)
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
      slot.cursor = slot.sentCursor = startSeed
      slot.matches = 0
      slot.lastSent = performance.now()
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
      cursor: 0,
      sentCursor: 0,
      matches: 0,
      lastSent: 0,
    }
    this.slots.set(index, slot)
    worker.onerror = () => {
      if (slot.assignment) this.failed(slot.assignment)
    }
    worker.onmessage = ({ data }: MessageEvent<SearchWorkerResponse>) => {
      const task = slot.assignment
      if (!task || !('sessionId' in data) || slot.runId !== data.sessionId)
        return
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
      const now = performance.now()
      const finished = to === task.range.endSeedExclusive
      if (
        !this.batchCloud ||
        finished ||
        data.matches.length > 0 ||
        now - slot.lastSent >= CLOUD_FLUSH_MS
      ) {
        this.sendProgress(task.job, slot.sentCursor, to, data.matches)
        slot.sentCursor = to
        slot.lastSent = now
      }
      if (finished) {
        clearTimeout(slot.watchdog)
        slot.watchdog = undefined
        slot.assignment = undefined
      }
    }
    return slot
  }

  private sendProgress(
    job: number,
    from: number,
    to: number,
    matches: ParsedSeed[]
  ) {
    if (!matches.length) {
      this.connection.send({ type: 'progress', job, from, to, matches })
      return
    }
    let cursor = from
    let index = 0
    while (index < matches.length) {
      const chunk: ParsedSeed[] = []
      let bytes = REPORT_OVERHEAD_BYTES
      while (index < matches.length && chunk.length < RESULT_CAP) {
        const entry = matches[index]
        if (!entry) break
        const size = utf8.encode(JSON.stringify(entry)).byteLength + 1
        if (chunk.length > 0 && bytes + size > MAX_REPORT_BYTES) break
        chunk.push(entry)
        bytes += size
        index++
      }
      const last = chunk[chunk.length - 1]
      const next = matches[index]
      const canSplit =
        index < matches.length &&
        last !== undefined &&
        next !== undefined &&
        last.value + 1 > cursor &&
        last.value + 1 <= next.value &&
        last.value + 1 < to
      const chunkEnd = canSplit ? last.value + 1 : to
      this.connection.send({
        type: 'progress',
        job,
        from: cursor,
        to: chunkEnd,
        matches: chunk,
      })
      cursor = chunkEnd
    }
  }

  private failed(task: Assignment) {
    this.connection.send({ type: 'failed', job: task.job })
    this.stop(task.slot)
  }

  private stop(index?: number) {
    for (const [id, slot] of this.slots) {
      if (index !== undefined && index !== id) continue
      clearTimeout(slot.watchdog)
      slot.watchdog = undefined
      slot.assignment = undefined
      slot.worker.terminate()
      this.slots.delete(id)
    }
    this.publish()
  }

  close(forget = false) {
    clearInterval(this.timer)
    this.peer = undefined
    this.stop()
    if (forget) this.connection.leave()
    else this.connection.close()
  }
}
