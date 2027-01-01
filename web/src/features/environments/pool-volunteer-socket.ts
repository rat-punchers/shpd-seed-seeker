import { volunteerEvent } from './pool-events'
import {
  cachePoolQuery,
  type PoolPacketRunner,
  type PoolVolunteerState,
} from './pool-packet-runner'
import type { PoolVolunteerGuards } from './pool-volunteer-guards'

export interface ReconnectPolicy {
  maxUnopenedFailures: number
  healthySessionMs: number
  maxDelayMs: number
}

export type CloseOutcome =
  | { action: 'fail'; message: string }
  | {
      action: 'retry'
      delayMs: number
      nextBackoffMs: number
      failures: number
    }

export function classifySocketClose(
  ev: CloseEvent,
  welcomedAt: number | undefined,
  unopenedFailures: number,
  reconnectDelay: number,
  policy: ReconnectPolicy
): CloseOutcome {
  if (ev.code === 4001 || ev.code === 4003 || ev.code === 4004) {
    return { action: 'fail', message: ev.reason || 'Disconnected by pool.' }
  }
  let failures = unopenedFailures
  let delay = reconnectDelay
  if (welcomedAt === undefined) {
    if (++failures >= policy.maxUnopenedFailures) {
      return { action: 'fail', message: ev.reason || 'Pool unavailable.' }
    }
  } else if (Date.now() - welcomedAt >= policy.healthySessionMs) {
    delay = 1_000
  }
  const delayMs = Math.round(delay * (0.5 + Math.random()))
  return {
    action: 'retry',
    delayMs,
    nextBackoffMs: Math.min(policy.maxDelayMs, delay * 2),
    failures,
  }
}

export class VolunteerSocket {
  private socket?: WebSocket
  private pingTimer?: ReturnType<typeof setInterval>
  private reconnectTimer?: ReturnType<typeof setTimeout>

  get isOpen(): boolean {
    return this.socket?.readyState === WebSocket.OPEN
  }

  get hasSocket(): boolean {
    return this.socket !== undefined
  }

  open(
    path: string,
    guards: PoolVolunteerGuards,
    handlers: {
      onOpen: (ws: WebSocket) => void
      onEvent: (raw: string) => void
      onClose: (ws: WebSocket, ev: CloseEvent) => void
    }
  ) {
    this.close(guards)
    const ws = new WebSocket(
      new URL(path, location.origin).href.replace(/^http/, 'ws')
    )
    this.socket = ws
    ws.addEventListener('open', () => {
      if (this.socket !== ws) return ws.close()
      guards.acquireWakeLock(ws)
      handlers.onOpen(ws)
    })
    ws.addEventListener('message', ({ data }) => {
      if (this.socket === ws && typeof data === 'string' && data !== 'pong') {
        handlers.onEvent(data)
      }
    })
    ws.addEventListener('close', (ev) => {
      if (this.socket === ws) handlers.onClose(ws, ev)
    })
  }

  send(
    guards: PoolVolunteerGuards,
    payload: unknown,
    onFail: (msg: string) => void
  ): boolean {
    return guards.send(this.socket, payload, onFail)
  }

  resetPing(intervalMs: number, onPing: () => void) {
    clearInterval(this.pingTimer)
    this.pingTimer = setInterval(onPing, intervalMs)
  }

  scheduleReconnect(delayMs: number, onReconnect: () => void) {
    clearTimeout(this.reconnectTimer)
    this.reconnectTimer = setTimeout(onReconnect, delayMs)
  }

  close(guards: PoolVolunteerGuards) {
    clearTimeout(this.reconnectTimer)
    clearInterval(this.pingTimer)
    this.reconnectTimer = this.pingTimer = undefined
    const ws = this.socket
    this.socket = undefined
    ws?.close()
    guards.releaseWakeLock()
  }
}

export interface VolunteerEventContext {
  runner: PoolPacketRunner
  workers: () => number
  pendingReconnect: () => boolean
  onWelcome: () => void
  onReconnectForWorkers: () => void
  onResetPing: (working: boolean) => void
  onPatch: (fields: Partial<PoolVolunteerState>) => void
  onSend: (payload: unknown) => boolean
  onFail: (message: string) => void
}

export function dispatchVolunteerEvent(
  raw: string,
  ctx: VolunteerEventContext
) {
  const ev = volunteerEvent(raw)
  if (!ev) return
  if (ev.type === 'failed') return ctx.onSend(ev)
  if (ev.type === 'error') return ctx.onFail(ev.message)
  if (ev.type === 'welcome') {
    ctx.onWelcome()
    return ctx.onPatch({
      status: ev.searches > 0 ? 'working' : 'standby',
      poolVolunteers: ev.volunteers,
      poolSearches: ev.searches,
    })
  }
  if (ev.type === 'idle') {
    ctx.runner.abort()
    if (ctx.pendingReconnect()) return ctx.onReconnectForWorkers()
    ctx.onResetPing(false)
    return ctx.onPatch({
      status: 'standby',
      rate: 0,
      poolVolunteers: ev.volunteers,
      poolSearches: 0,
    })
  }
  if (ev.type === 'cancel') {
    ctx.runner.queries.delete(ev.jobId)
    if (ctx.runner.activeJobId !== ev.jobId) return
    ctx.runner.abort()
    if (ctx.pendingReconnect()) ctx.onReconnectForWorkers()
    return
  }
  const { jobId, leaseId, startSeed, endSeedExclusive, queryJson } = ev
  const q = cachePoolQuery(
    ctx.runner.queries,
    jobId,
    queryJson,
    ctx.runner.activeJobId
  )
  if (!q) return ctx.onSend({ type: 'failed', jobId, leaseId })
  ctx.onResetPing(true)
  ctx.onPatch({ status: 'working' })
  ctx.runner.run(jobId, leaseId, startSeed, endSeedExclusive, q, ctx.workers())
}
