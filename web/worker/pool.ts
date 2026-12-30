import { createChallenge } from '../src/features/environments/pool-pow'
import { MAX_FRAME_BYTES } from '../src/features/environments/protocol'
import { PoolGuards, sweepExpiredPending } from './pool-canaries'
import {
  handlePoolHandshake,
  handlePoolSearcherMessage,
  handlePoolVolunteerMessage,
  type PoolContext,
} from './pool-handlers'
import { sweepTimedOutVolunteers } from './pool-io'
import { PoolScheduler } from './pool-scheduler'
import { expireStaleJobs } from './pool-searcher'
import {
  acceptPoolUpgrade,
  cancelPoolJob,
  dispatchPoolLease,
  evictPoolSocket,
  handlePoolClose,
} from './pool-sockets'
import * as ps from './pool-state'
import {
  buildStoredMeta,
  hydratePoolSockets,
  loadPoolStorage,
  savePoolStorage,
} from './pool-storage'
import {
  type CfWebSocket,
  type DurableObjectState,
  enablePingAutoResponse,
  jsonResponse,
  safeClose,
  safeSend,
  type WorkerEnv,
} from './types'

const CREDIT_FLUSH_MS = 5 * 60_000
const JOB_PERSIST_MS = 60_000

/** Hibernating WS Durable Object for the always-on volunteer pool. */
export class PoolHub implements PoolContext {
  readonly scheduler = new PoolScheduler()
  readonly guards = new PoolGuards()
  readonly volunteers = new Map<CfWebSocket, ps.VolunteerAttachment>()
  readonly searchers = new Map<CfWebSocket, ps.SearcherAttachment>()
  readonly searcherById = new Map<string, CfWebSocket>()
  readonly knownJobs = new WeakMap<CfWebSocket, Set<string>>()
  readonly credits = new Map<string, number>()
  private readonly inFlightCredits = new Map<string, number>()
  private readonly persistedJobIds = new Set<string>()
  engine = ''
  nativeEngine = ''
  private readonly handshaking = new WeakSet<CfWebSocket>()
  private loading?: Promise<void>
  private powSecretLoading?: Promise<string>
  private powSecret = ''
  private lastCreditFlush = 0
  private lastPersist = 0
  private flushingCredits = false
  private persistPromise?: Promise<void>
  private persistQueued = false
  private clearLegacyKey = false

  constructor(
    private readonly ctx: DurableObjectState,
    private readonly env: WorkerEnv
  ) {
    enablePingAutoResponse(ctx)
  }

  private ensureLoaded(): Promise<void> {
    this.loading ??= (async () => {
      const now = Date.now()
      this.resetMaps()
      const loaded = await loadPoolStorage(this.ctx.storage)
      this.clearLegacyKey = loaded.migrated
      const res = hydratePoolSockets(
        { ...this, ctx: this.ctx, persistedJobIds: this.persistedJobIds },
        loaded,
        now
      )
      this.lastPersist = now
      this.lastCreditFlush =
        res.lastCreditFlush > 0
          ? res.lastCreditFlush
          : this.credits.size > 0
            ? 0
            : now
      for (const [ws, vol] of res.orphanedVols)
        this.dispatchOne(ws, vol, now, false)
      if (res.pruned) await this.persistJobs()
    })().catch((err) => {
      this.loading = undefined
      throw err
    })
    return this.loading
  }

  private resetMaps() {
    this.scheduler.jobs.clear()
    this.volunteers.clear()
    this.searchers.clear()
    this.searcherById.clear()
    this.credits.clear()
    this.inFlightCredits.clear()
    this.persistedJobIds.clear()
    this.guards.clear()
  }

  async getPowSecret(): Promise<string> {
    if (this.powSecret) return this.powSecret
    this.powSecretLoading ??= ps
      .loadOrCreatePowSecret(this.ctx.storage, this.env)
      .catch((err) => {
        this.powSecretLoading = undefined
        throw err
      })
    this.powSecret = await this.powSecretLoading
    return this.powSecret
  }

  refreshAlarm = (now: number) =>
    ps.syncPoolAlarm(
      this.ctx,
      this.volunteers.values(),
      this.scheduler.jobs.size > 0 ||
        this.credits.size > 0 ||
        this.inFlightCredits.size > 0,
      now
    )

  needsAsyncMaintenance = (now: number): boolean =>
    (this.credits.size > 0 &&
      !this.flushingCredits &&
      now - this.lastCreditFlush >= CREDIT_FLUSH_MS) ||
    (this.lastPersist > 0 && now - this.lastPersist >= JOB_PERSIST_MS)

  private async persistStateOnce() {
    const now = Date.now()
    if (!this.scheduler.jobs.size) await this.flushCredits(now, true, false)
    const afterNow = Date.now()
    this.guards.prune(afterNow)
    const jobs = this.scheduler.exportJobs()
    const meta = buildStoredMeta(
      this.scheduler.getNextLease(),
      jobs,
      ps.mergeCredits(this.credits, this.inFlightCredits),
      this.guards,
      this.lastCreditFlush,
      afterNow
    )
    await savePoolStorage(
      this.ctx.storage,
      this.persistedJobIds,
      jobs,
      meta,
      this.clearLegacyKey
    )
    this.clearLegacyKey = false
    this.lastPersist = afterNow
    await this.refreshAlarm(afterNow)
  }

  persistJobs(): Promise<void> {
    if (this.persistPromise) {
      this.persistQueued = true
      return this.persistPromise
    }
    this.persistPromise = (async () => {
      try {
        do {
          this.persistQueued = false
          await this.persistStateOnce()
        } while (this.persistQueued)
      } finally {
        this.persistPromise = undefined
      }
    })()
    return this.persistPromise
  }

  maybePersistJobs = (now: number) =>
    this.lastPersist > 0 && now - this.lastPersist >= JOB_PERSIST_MS
      ? this.persistJobs()
      : Promise.resolve()

  evictSocket = (ws: CfWebSocket) => evictPoolSocket(this, ws)
  cancelJob = (jobId: string, now: number) => cancelPoolJob(this, jobId, now)

  dispatchOne = (
    ws: CfWebSocket,
    vol: ps.VolunteerAttachment,
    now: number,
    dirty = false
  ) => dispatchPoolLease(this, ws, vol, now, dirty)

  dispatchIdle(now: number) {
    for (const [ws, vol] of [...this.volunteers])
      if (!vol.lease && !vol.quarantined) this.dispatchOne(ws, vol, now)
  }

  async flushCredits(now: number, force = false, persistAfter = true) {
    if (!this.credits.size || this.flushingCredits) return
    if (!force && now - this.lastCreditFlush < CREDIT_FLUSH_MS) return
    this.flushingCredits = true
    let flushed = false
    try {
      const { rate } = this.scheduler.status([...this.volunteers.values()], now)
      flushed = await ps.pushPoolCredits(
        this.env,
        this.credits,
        rate,
        this.inFlightCredits
      )
      if (flushed) this.lastCreditFlush = now
    } finally {
      this.flushingCredits = false
    }
    if (flushed && persistAfter) await this.persistJobs()
  }

  async fetch(request: Request): Promise<Response> {
    await this.ensureLoaded()
    const { pathname } = new URL(request.url)
    if (request.method === 'GET' && pathname === '/status')
      return jsonResponse(
        this.scheduler.status([...this.volunteers.values()], Date.now()),
        200,
        { 'Cache-Control': 'public, max-age=10' }
      )
    if (request.method === 'GET' && pathname === '/challenge')
      return jsonResponse(await createChallenge(await this.getPowSecret()))
    return acceptPoolUpgrade(
      this.ctx,
      this.volunteers.size + this.searchers.size,
      request,
      this.refreshAlarm
    )
  }

  async webSocketMessage(ws: CfWebSocket, message: string | ArrayBuffer) {
    await this.ensureLoaded()
    const now = Date.now()
    if (typeof message !== 'string')
      return safeClose(ws, 4001, 'Invalid message')
    if (this.handshaking.has(ws))
      return safeClose(ws, 4001, 'Handshake already in progress')
    const vol = this.volunteers.get(ws)
    const searcher = this.searchers.get(ws)
    if (message === 'ping') {
      if (!vol && !searcher) return safeClose(ws, 4001, 'Handshake required')
      if (!safeSend(ws, 'pong')) this.evictSocket(ws)
      return
    }
    if (message === 'pong') return
    const msg = ps.parsePoolJson(message, MAX_FRAME_BYTES)
    if (msg === 'too_large') return safeClose(ws, 4001, 'Frame too large')
    if (!msg) return safeClose(ws, 4001, 'Invalid JSON')
    if (vol) return handlePoolVolunteerMessage(this, ws, vol, msg, now)
    if (searcher) return handlePoolSearcherMessage(this, ws, searcher, msg, now)
    this.handshaking.add(ws)
    try {
      if (!this.engine) {
        const m = await ps.fetchEngineManifest(this.env)
        if (!m) return safeClose(ws, 4003, 'Pool relay unavailable')
        this.engine = m.wasm
        this.nativeEngine = m.native
      }
      if (ws.readyState === 1) await handlePoolHandshake(this, ws, msg, now)
    } finally {
      this.handshaking.delete(ws)
    }
  }

  webSocketClose = async (ws: CfWebSocket) => {
    await this.ensureLoaded()
    return handlePoolClose(this, ws)
  }
  webSocketError = (ws: CfWebSocket) => this.webSocketClose(ws)

  async alarm() {
    await this.ensureLoaded()
    const now = Date.now()
    sweepExpiredPending(this.ctx, now, ps.PENDING_TIMEOUT_MS)
    const expiredJob = expireStaleJobs(this, now)
    const dropped = sweepTimedOutVolunteers(
      this.volunteers,
      (v) => this.scheduler.releaseLease(v),
      (ws, v, t, d) => this.dispatchOne(ws, v, t, d),
      now
    )
    if (dropped) this.dispatchIdle(now)
    this.guards.prune(now)
    await this.flushCredits(now, this.scheduler.jobs.size === 0)
    if (this.scheduler.jobs.size > 0 || expiredJob) await this.persistJobs()
    else await this.refreshAlarm(now)
  }
}
