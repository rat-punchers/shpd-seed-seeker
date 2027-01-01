import { isNativeHost } from '../../engine/native-host'
import clusterEngine from '../../generated/cluster-engine.json'
import { plainError } from './client-frames'
import {
  $poolVolunteer,
  PoolPacketRunner,
  type PoolVolunteerState,
} from './pool-packet-runner'
import { CANARY_JOB_ID, POOL_PATH, POOL_VERSION } from './pool-protocol'
import {
  applyVolunteerStatus,
  PoolVolunteerGuards,
} from './pool-volunteer-guards'
import * as nativeGuild from './pool-volunteer-native'
import {
  classifySocketClose,
  dispatchVolunteerEvent,
  VolunteerSocket,
} from './pool-volunteer-socket'
import { $profile } from './profile'
import {
  $volunteerSchedule,
  normalizeSchedule,
  type VolunteerSchedule,
} from './volunteer-schedule'

export { fetchPoolStatus } from './pool-events'
export {
  $poolVolunteer,
  $volunteerSchedule,
  type PoolVolunteerState,
  type VolunteerSchedule,
}

const IDLE_PING_MS = 45_000
const ACTIVE_PING_MS = 25_000
const RECONNECT_MAX_MS = 30_000
export const MAX_UNOPENED_FAILURES = 6
export const HEALTHY_SESSION_MS = 15_000

const IDLE_PATCH: Partial<PoolVolunteerState> = {
  active: false,
  pausedBySearch: false,
  pausedBySchedule: false,
  nextWindow: undefined,
  status: 'idle',
  rate: 0,
  error: undefined,
}
const RECONNECT_OPTS = {
  maxUnopenedFailures: MAX_UNOPENED_FAILURES,
  healthySessionMs: HEALTHY_SESSION_MS,
  maxDelayMs: RECONNECT_MAX_MS,
}

export class PoolVolunteerManager {
  private readonly runner: PoolPacketRunner
  private readonly guards: PoolVolunteerGuards
  private readonly conn = new VolunteerSocket()
  private reconnectDelay = 1_000
  private unopenedFailures = 0
  private welcomedAt?: number
  private pendingReconnect = false
  private creditId?: string

  constructor(now: () => Date = () => new Date()) {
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
    this.guards = new PoolVolunteerGuards(
      now,
      () => this.syncPause(),
      () => this.syncSchedule()
    )
  }

  private patch = (fields: Partial<PoolVolunteerState>) =>
    $poolVolunteer.setState((s) => ({ ...s, ...fields }))

  broadcastSearching(searching: boolean) {
    this.guards.broadcastSearching(searching)
  }

  setWorkers(count: number) {
    if (isNativeHost()) return nativeGuild.setNativeGuildWorkers(count)
    this.patch({ workers: Math.max(1, Math.min(32, Math.floor(count) || 1)) })
    if (!$poolVolunteer.state.active) return
    if (this.runner.activeJobId) this.pendingReconnect = true
    else this.reconnectForWorkers()
  }

  setSchedule(schedule: VolunteerSchedule) {
    if (isNativeHost()) return nativeGuild.setNativeGuildSchedule(schedule)
    $volunteerSchedule.set(normalizeSchedule(schedule))
  }

  private reconnectForWorkers() {
    this.pendingReconnect = false
    this.runner.teardown()
    const { active, pausedBySearch, pausedBySchedule } = $poolVolunteer.state
    if (active && !pausedBySearch && !pausedBySchedule && this.conn.isOpen)
      this.connect()
  }

  start(creditId?: string) {
    if (isNativeHost()) return nativeGuild.beginNativeGuildVolunteer()
    if ($poolVolunteer.state.active) return
    this.creditId = creditId
    this.resetBackoff()
    const pausedBySearch = this.guards.isBusy()
    const { enabled, pausedBySchedule, nextWindow } =
      this.guards.scheduleSnapshot()
    this.patch({
      active: true,
      error: undefined,
      pausedBySearch,
      pausedBySchedule,
      nextWindow,
      status: applyVolunteerStatus(pausedBySearch, pausedBySchedule),
    })
    this.guards.armScheduleTimer(enabled, true, () => this.syncSchedule())
    if (!pausedBySearch && !pausedBySchedule) this.connect()
  }

  stop() {
    if (isNativeHost()) return nativeGuild.stopNativeGuildVolunteer()
    this.pendingReconnect = false
    this.resetBackoff()
    this.guards.clearScheduleTimer()
    this.patch(IDLE_PATCH)
    this.runner.teardown()
    this.disconnectSocket()
  }

  dispose() {
    this.stop()
    this.guards.dispose()
  }

  private resetBackoff() {
    this.reconnectDelay = 1_000
    this.unopenedFailures = 0
    this.welcomedAt = undefined
  }

  private fail(error: string) {
    this.guards.clearScheduleTimer()
    this.runner.teardown()
    this.disconnectSocket()
    this.patch({ ...IDLE_PATCH, status: 'error', error: plainError(error) })
  }

  private pauseLocal(patch: Partial<PoolVolunteerState>) {
    this.runner.abort()
    this.disconnectSocket()
    this.patch({ ...patch, rate: 0 })
  }

  private syncSchedule() {
    if (isNativeHost()) return
    const state = $poolVolunteer.state
    if (!state.active) return this.guards.clearScheduleTimer()
    const { enabled, pausedBySchedule, nextWindow } =
      this.guards.scheduleSnapshot()
    this.guards.armScheduleTimer(enabled, true, () => this.syncSchedule())
    if (pausedBySchedule) {
      if (
        state.pausedBySchedule &&
        state.nextWindow === nextWindow &&
        !this.conn.hasSocket
      )
        return
      this.resetBackoff()
      return this.pauseLocal({
        pausedBySchedule: true,
        nextWindow,
        status: applyVolunteerStatus(state.pausedBySearch, true),
      })
    }
    if (!state.pausedBySchedule && state.nextWindow === undefined) return
    this.resetBackoff()
    this.patch({
      pausedBySchedule: false,
      nextWindow: undefined,
      status: applyVolunteerStatus(state.pausedBySearch, false),
    })
    if (!state.pausedBySearch) this.connect()
  }

  private syncPause() {
    if (isNativeHost()) return
    const { active, pausedBySearch } = $poolVolunteer.state
    if (!active) return
    const busy = this.guards.isBusy()
    if (busy === pausedBySearch) return
    if (busy) return this.pauseLocal({ pausedBySearch: true, status: 'paused' })
    const { enabled, pausedBySchedule, nextWindow } =
      this.guards.scheduleSnapshot()
    this.guards.armScheduleTimer(enabled, true, () => this.syncSchedule())
    this.patch({
      pausedBySearch: false,
      pausedBySchedule,
      nextWindow,
      status: applyVolunteerStatus(false, pausedBySchedule),
    })
    if (!pausedBySchedule) this.connect()
  }

  private onClose(ev: CloseEvent) {
    const welcomedAt = this.welcomedAt
    this.welcomedAt = undefined
    this.runner.abort()
    this.disconnectSocket()
    const s = $poolVolunteer.state
    if (!s.active || s.pausedBySearch || s.pausedBySchedule) return
    const outcome = classifySocketClose(
      ev,
      welcomedAt,
      this.unopenedFailures,
      this.reconnectDelay,
      RECONNECT_OPTS
    )
    if (outcome.action === 'fail') return this.fail(outcome.message)
    this.unopenedFailures = outcome.failures
    this.reconnectDelay = outcome.nextBackoffMs
    this.patch({ status: 'connecting', rate: 0 })
    this.conn.scheduleReconnect(outcome.delayMs, () => this.connect())
  }

  private connect() {
    const s = $poolVolunteer.state
    if (!s.active || s.pausedBySearch || s.pausedBySchedule) return
    this.pendingReconnect = false
    this.welcomedAt = undefined
    this.runner.queries.clear()
    this.conn.open(POOL_PATH, this.guards, {
      onOpen: () => {
        const profile = $profile.state
        const proof = profile?.id === this.creditId ? profile?.proof : undefined
        const msg = {
          type: 'volunteer',
          version: POOL_VERSION,
          engine: clusterEngine.wasm,
          cores: $poolVolunteer.state.workers,
          proof,
        }
        if (this.send(msg)) this.resetPing(false)
      },
      onEvent: (raw) =>
        dispatchVolunteerEvent(raw, {
          runner: this.runner,
          workers: () => $poolVolunteer.state.workers,
          pendingReconnect: () => this.pendingReconnect,
          onWelcome: () => {
            this.welcomedAt = Date.now()
            this.unopenedFailures = 0
          },
          onReconnectForWorkers: () => this.reconnectForWorkers(),
          onResetPing: (working) => this.resetPing(working),
          onPatch: (fields) => this.patch(fields),
          onSend: (payload) => this.send(payload),
          onFail: (message) => this.fail(message),
        }),
      onClose: (_ws, ev) => this.onClose(ev),
    })
  }

  private resetPing(working: boolean) {
    this.conn.resetPing(working ? ACTIVE_PING_MS : IDLE_PING_MS, () =>
      this.send('ping')
    )
  }

  private send(payload: unknown): boolean {
    return this.conn.send(this.guards, payload, (msg) => this.fail(msg))
  }

  private disconnectSocket() {
    this.conn.close(this.guards)
    this.runner.queries.clear()
  }
}

export const poolVolunteer = new PoolVolunteerManager()
