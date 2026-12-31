import clusterEngine from '../../generated/cluster-engine.json'
import { resultsTabsStore, searchingTabId } from '../search/tabs'
import { plainError } from './client-frames'
import { volunteerEvent } from './pool-events'
import {
  $poolVolunteer,
  cachePoolQuery,
  PoolPacketRunner,
  type PoolVolunteerState,
} from './pool-packet-runner'
import { CANARY_JOB_ID, POOL_PATH, POOL_VERSION } from './pool-protocol'
import { $profile } from './profile'
import { MAX_BUFFERED_BYTES } from './protocol'

export { fetchPoolStatus } from './pool-events'
export { $poolVolunteer, type PoolVolunteerState }

const IDLE_PING_MS = 45_000
const ACTIVE_PING_MS = 25_000
const RECONNECT_MAX_MS = 30_000
export const MAX_UNOPENED_FAILURES = 6
export const HEALTHY_SESSION_MS = 15_000
const PAUSE_CHANNEL = 'seed-seeker-pool-pause'

export class PoolVolunteerManager {
  private readonly runner: PoolPacketRunner
  private socket?: WebSocket
  private pingTimer?: ReturnType<typeof setInterval>
  private reconnectTimer?: ReturnType<typeof setTimeout>
  private reconnectDelay = 1_000
  private unopenedFailures = 0
  private welcomedAt?: number
  private pendingReconnect = false
  private wakeLock?: WakeLockSentinel
  private channel?: BroadcastChannel
  private remoteSearching = false
  private creditId?: string

  constructor() {
    this.runner = new PoolPacketRunner(
      (res) => {
        const tested = res.to - res.from
        if (!this.send({ type: 'done', ...res })) return
        if (res.jobId !== CANARY_JOB_ID)
          $poolVolunteer.setState((s) => ({
            ...s,
            rate: Math.round((tested * 1000) / res.elapsedMs),
            tested: s.tested + tested,
            packets: s.packets + 1,
            matches: s.matches + res.matches.length,
          }))
        if (this.pendingReconnect) this.reconnectForWorkers()
      },
      (jobId, leaseId) => {
        this.send({ type: 'failed', jobId, leaseId })
        if (this.pendingReconnect) this.reconnectForWorkers()
      }
    )
    if (typeof window === 'undefined') return
    resultsTabsStore.subscribe(() => this.syncPause())
    if (typeof BroadcastChannel === 'undefined') return
    this.channel = new BroadcastChannel(PAUSE_CHANNEL)
    this.channel.onmessage = ({ data }) => {
      if (typeof data?.searching !== 'boolean') return
      this.remoteSearching = data.searching
      this.syncPause()
    }
  }

  private patch = (fields: Partial<PoolVolunteerState>) =>
    $poolVolunteer.setState((s) => ({ ...s, ...fields }))

  private isBusy = () =>
    searchingTabId(resultsTabsStore.state) !== undefined || this.remoteSearching

  broadcastSearching(searching: boolean) {
    try {
      this.channel?.postMessage({ searching })
    } catch {}
  }

  setWorkers(count: number) {
    this.patch({ workers: Math.max(1, Math.min(32, Math.floor(count) || 1)) })
    if (!$poolVolunteer.state.active) return
    if (this.runner.activeJobId) this.pendingReconnect = true
    else this.reconnectForWorkers()
  }

  private reconnectForWorkers() {
    this.pendingReconnect = false
    this.runner.teardown()
    const { active, pausedBySearch } = $poolVolunteer.state
    if (active && !pausedBySearch && this.socket?.readyState === 1)
      this.connect()
  }

  start(creditId?: string) {
    if ($poolVolunteer.state.active) return
    this.creditId = creditId
    this.unopenedFailures = 0
    this.welcomedAt = undefined
    const pausedBySearch = this.isBusy()
    this.patch({
      active: true,
      error: undefined,
      status: pausedBySearch ? 'paused' : 'connecting',
      pausedBySearch,
    })
    if (!pausedBySearch) this.connect()
  }

  stop() {
    this.pendingReconnect = false
    this.reconnectDelay = 1_000
    this.unopenedFailures = 0
    this.welcomedAt = undefined
    this.patch({
      active: false,
      pausedBySearch: false,
      status: 'idle',
      rate: 0,
      error: undefined,
    })
    this.runner.teardown()
    this.disconnectSocket()
  }

  private fail(error: string) {
    this.runner.teardown()
    this.disconnectSocket()
    this.patch({
      active: false,
      rate: 0,
      status: 'error',
      error: plainError(error),
    })
  }

  private syncPause() {
    const { active, pausedBySearch } = $poolVolunteer.state
    if (!active) return
    const busy = this.isBusy()
    if (busy === pausedBySearch) return
    if (busy) {
      this.runner.abort()
      this.disconnectSocket()
      this.patch({ pausedBySearch: true, status: 'paused', rate: 0 })
    } else {
      this.patch({ pausedBySearch: false, status: 'connecting' })
      this.connect()
    }
  }

  private onClose(ws: WebSocket, ev: CloseEvent) {
    if (this.socket !== ws) return
    const welcomedAt = this.welcomedAt
    this.welcomedAt = undefined
    this.runner.abort()
    this.disconnectSocket()
    if (!$poolVolunteer.state.active || $poolVolunteer.state.pausedBySearch)
      return
    if (ev.code === 4001 || ev.code === 4003 || ev.code === 4004)
      return this.fail(ev.reason || 'Disconnected by pool.')
    if (welcomedAt === undefined) {
      if (++this.unopenedFailures >= MAX_UNOPENED_FAILURES)
        return this.fail(ev.reason || 'Pool unavailable.')
    } else if (Date.now() - welcomedAt >= HEALTHY_SESSION_MS) {
      this.reconnectDelay = 1_000
    }
    this.patch({ status: 'connecting', rate: 0 })
    const jitter = Math.round(this.reconnectDelay * (0.5 + Math.random()))
    this.reconnectTimer = setTimeout(() => this.connect(), jitter)
    this.reconnectDelay = Math.min(RECONNECT_MAX_MS, this.reconnectDelay * 2)
  }

  private connect() {
    if (!$poolVolunteer.state.active || $poolVolunteer.state.pausedBySearch)
      return
    this.pendingReconnect = false
    this.welcomedAt = undefined
    this.disconnectSocket()
    const href = new URL(POOL_PATH, location.origin).href.replace(/^http/, 'ws')
    const ws = new WebSocket(href)
    this.socket = ws
    ws.addEventListener('open', () => {
      if (this.socket !== ws) return ws.close()
      this.acquireWakeLock()
      const profile = $profile.state
      this.send({
        type: 'volunteer',
        version: POOL_VERSION,
        engine: clusterEngine.wasm,
        cores: $poolVolunteer.state.workers,
        proof: profile?.id === this.creditId ? profile?.proof : undefined,
      })
      if (this.socket === ws) this.resetPing(false)
    })
    ws.addEventListener('message', ({ data }) => {
      if (this.socket === ws && typeof data === 'string' && data !== 'pong')
        this.handleEvent(data)
    })
    ws.addEventListener('close', (ev) => this.onClose(ws, ev))
  }

  private handleEvent(raw: string) {
    const ev = volunteerEvent(raw)
    if (!ev) return
    if (ev.type === 'failed') return this.send(ev)
    if (ev.type === 'welcome') {
      this.welcomedAt = Date.now()
      this.unopenedFailures = 0
      this.patch({
        status: ev.searches > 0 ? 'working' : 'standby',
        poolVolunteers: ev.volunteers,
        poolSearches: ev.searches,
      })
    } else if (ev.type === 'idle') {
      this.runner.abort()
      if (this.pendingReconnect) return this.reconnectForWorkers()
      this.resetPing(false)
      this.patch({
        status: 'standby',
        rate: 0,
        poolVolunteers: ev.volunteers,
        poolSearches: 0,
      })
    } else if (ev.type === 'cancel') {
      this.runner.queries.delete(ev.jobId)
      if (this.runner.activeJobId !== ev.jobId) return
      this.runner.abort()
      if (this.pendingReconnect) this.reconnectForWorkers()
    } else if (ev.type === 'work') {
      const { jobId, leaseId, startSeed, endSeedExclusive, queryJson } = ev
      const q = cachePoolQuery(
        this.runner.queries,
        jobId,
        queryJson,
        this.runner.activeJobId
      )
      if (!q) return this.send({ type: 'failed', jobId, leaseId })
      this.resetPing(true)
      this.patch({ status: 'working' })
      const { workers } = $poolVolunteer.state
      this.runner.run(jobId, leaseId, startSeed, endSeedExclusive, q, workers)
    } else if (ev.type === 'error') {
      this.fail(ev.message)
    }
  }

  private resetPing(working: boolean) {
    clearInterval(this.pingTimer)
    this.pingTimer = setInterval(
      () => this.send('ping'),
      working ? ACTIVE_PING_MS : IDLE_PING_MS
    )
  }

  private send(payload: unknown): boolean {
    const ws = this.socket
    if (ws?.readyState !== WebSocket.OPEN) return false
    if (ws.bufferedAmount > MAX_BUFFERED_BYTES) {
      this.fail('Pool connection overloaded.')
      return false
    }
    try {
      ws.send(payload === 'ping' ? payload : JSON.stringify(payload))
      return true
    } catch {
      this.fail('Pool connection lost.')
      return false
    }
  }

  private disconnectSocket() {
    clearTimeout(this.reconnectTimer)
    clearInterval(this.pingTimer)
    this.reconnectTimer = this.pingTimer = undefined
    const ws = this.socket
    this.socket = undefined
    ws?.close()
    this.runner.queries.clear()
    void this.wakeLock?.release().catch(() => {})
    this.wakeLock = undefined
  }

  private acquireWakeLock() {
    const socket = this.socket
    if (this.wakeLock || !navigator.wakeLock) return
    void navigator.wakeLock.request('screen').then(
      (lock) => {
        if (socket === this.socket) this.wakeLock = lock
        else void lock.release().catch(() => {})
      },
      () => {}
    )
  }
}

export const poolVolunteer = new PoolVolunteerManager()
