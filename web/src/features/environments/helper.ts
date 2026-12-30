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

const MAX_REPORT_BYTES = 400 * 1024
const REPORT_OVERHEAD_BYTES = 160
const utf8 = new TextEncoder()

type HelperCredentials =
  | Extract<Credentials, { role: 'join' }>
  | { role: 'resume'; token: string; capacity: number }

export interface HelperStatus extends Activity {
  peer?: Environment
  active: number
  error?: string
}

interface Slot {
  worker: Worker
  assignment?: Assignment
  cursor: number
}

/** Both a phone and the headless client run the same real Find scan worker.
 * No Find tab, saved query or result file is shared from the helper. */
export class Helper {
  private connection: Connection<HelperEvent>
  private readonly capacity: number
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
    this.capacity =
      credentials.role === 'join'
        ? credentials.device.capacity
        : credentials.capacity
    this.connection = new Connection<HelperEvent>(
      endpoint,
      credentials.role === 'join'
        ? credentials
        : { role: 'resume', token: credentials.token },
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
    const active = [...this.slots.values()].filter(
      (slot) => slot.assignment
    ).length
    this.changed(
      {
        peer: this.peer,
        active,
        error: this.error,
        ...this.meter.read(active > 0),
      },
      token
    )
  }

  private receive(event: HelperEvent): boolean {
    if (event.type === 'paired' || event.type === 'settings') {
      if (
        !validPeer(event.peer) ||
        event.peer.capacity !== this.capacity ||
        (event.type === 'paired' && this.peer !== undefined) ||
        (event.type === 'settings' && this.peer?.id !== event.peer.id)
      )
        return false
      this.peer = event.peer
      for (const index of this.slots.keys()) {
        if (!event.peer.enabled || index >= event.peer.workers) this.stop(index)
      }
      this.publish(event.type === 'paired' ? event.token : undefined)
      return true
    }
    if (event.type === 'stop') {
      if (
        !this.peer ||
        (event.slot !== undefined && !validSlot(event.slot, this.capacity))
      )
        return false
      this.stop(event.slot)
      return true
    }
    if (
      event.type !== 'scan' ||
      !this.peer?.enabled ||
      !validAssignment(event, this.peer.workers)
    )
      return false
    try {
      const slot = this.slots.get(event.slot) ?? this.open(event.slot)
      slot.cursor = event.range.startSeed
      slot.assignment = event
      slot.worker.postMessage({
        type: 'search:start',
        sessionId: event.job,
        segments: [event.range],
        queryJson: event.queryJson,
      } satisfies SearchWorkerRequest)
      this.publish()
    } catch {
      this.failed(event)
    }
    return true
  }

  private open(index: number) {
    const worker = this.createWorker()
    const slot: Slot = { worker, cursor: 0 }
    this.slots.set(index, slot)
    worker.onerror = () => {
      if (slot.assignment) this.failed(slot.assignment)
    }
    worker.onmessage = ({ data }: MessageEvent<SearchWorkerResponse>) => {
      const task = slot.assignment
      if (!task || !('sessionId' in data) || task.job !== data.sessionId) return
      if (data.type === 'search:error' || data.type === 'search:done')
        return this.failed(task)
      if (data.type !== 'search:progress') return
      const from = slot.cursor
      const to = task.range.startSeed + (data.scanned[0] ?? 0)
      if (to <= from) return
      this.meter.add(to - from, data.matches.length)
      this.sendProgress(task.job, from, to, data.matches)
      slot.cursor = to
      if (to === task.range.endSeedExclusive) slot.assignment = undefined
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
