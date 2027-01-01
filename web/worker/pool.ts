import { createChallenge } from '../src/features/environments/pool-pow'
import { PoolGuards } from './pool-canaries'
import { PoolFrameBudget } from './pool-frames'
import {
  handlePoolHandshake,
  handlePoolSearcherMessage,
  handlePoolVolunteerMessage,
  type PoolContext,
} from './pool-handlers'
import { PoolIpCreditGuard } from './pool-quarantine'
import { PoolScheduler } from './pool-scheduler'
import * as psk from './pool-sockets'
import * as ps from './pool-state'
import * as pst from './pool-storage'
import * as wake from './pool-wake'
import {
  type CfWebSocket,
  type DurableObjectState,
  enablePingAutoResponse,
  jsonResponse,
  safeClose,
  type WorkerEnv,
} from './types'

export const JOB_PERSIST_MS = 5 * 60_000
const CREDIT_RETRY_MS = 60_000

/** Hibernating WS Durable Object for the always-on volunteer pool. */
export class PoolHub implements PoolContext {
  readonly scheduler = new PoolScheduler()
  readonly guards = new PoolGuards()
  readonly ipCredits = new PoolIpCreditGuard()
  readonly volunteers = new Map<CfWebSocket, ps.VolunteerAttachment>()
  readonly searchers = new Map<CfWebSocket, ps.SearcherAttachment>()
  readonly searcherById = new Map<string, CfWebSocket>()
  readonly knownJobs = new WeakMap<CfWebSocket, Set<string>>()
  readonly credits = new Map<string, number>()
  private readonly checkpoint = new pst.PoolCheckpoint()
  engine = ''
  nativeEngine = ''
  private readonly frames = new PoolFrameBudget()
  private readonly handshaking = new WeakSet<CfWebSocket>()
  private loading?: Promise<void>
  private powSecretLoading?: Promise<string>
  private powSecret = ''
  private lastCreditFlush = 0
  private retryCreditsAt = 0
  private lastPersist = 0
  private flushingCredits = false
  private persistPromise?: Promise<void>
  private persistQueued = false
  private persistFailed = false
  private clearLegacyKey = false

  constructor(
    private readonly ctx: DurableObjectState,
    private readonly env: WorkerEnv
  ) {
    enablePingAutoResponse(ctx)
  }

  private ensureLoaded(): Promise<void> {
    this.loading ??= wake
      .loadAndHydratePool(this, this.ctx, this.checkpoint)
      .then(async (res) => {
        this.clearLegacyKey = res.migrated
        this.lastPersist = res.savedAt
        this.lastCreditFlush = res.lastCreditFlush
        if (res.pruned) await this.persistJobs()
      })
      .catch((err) => {
        this.loading = undefined
        throw err
      })
    return this.loading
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

  private saveProgress = () => wake.saveProgress(this, Date.now())

  refreshAlarm = (now: number) =>
    ps.syncPoolAlarm(
      this.ctx,
      this.volunteers.values(),
      this.scheduler.jobs.size > 0 || this.credits.size > 0,
      now
    )

  private flushDue = (now: number) =>
    ps.creditFlushDue(this.credits, now - this.lastCreditFlush)

  needsAsyncMaintenance = (now: number): boolean =>
    (this.credits.size > 0 &&
      !this.flushingCredits &&
      now >= this.retryCreditsAt &&
      this.flushDue(now)) ||
    (this.lastPersist > 0 && now - this.lastPersist >= JOB_PERSIST_MS)

  private async persistStateOnce(full = true) {
    const now = Date.now()
    if (!this.scheduler.jobs.size) await this.flushCredits(now, true, false)
    const afterNow = Date.now()
    this.guards.prune(afterNow)
    const jobs = this.scheduler.exportJobs()
    const held = wake.unsavedCredits(this)
    const meta = pst.buildStoredMeta(
      this.scheduler.getNextLease(),
      jobs,
      [...this.credits],
      this.guards,
      this.lastCreditFlush,
      afterNow,
      full ? afterNow : this.lastPersist || afterNow
    )
    await pst.savePoolStorage(
      this.ctx.storage,
      this.checkpoint,
      full ? jobs : [],
      meta,
      this.clearLegacyKey
    )
    wake.clearSavedCredits(held)
    this.clearLegacyKey = false
    // Credits alone need just the meta row.
    if (full) [this.persistFailed, this.lastPersist] = [false, afterNow]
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
      } catch (err) {
        this.persistFailed = true
        void this.ctx.storage
          .setAlarm(Date.now() + ps.MIN_LEASE_ALARM_MS)
          .catch(() => {})
        throw err
      } finally {
        this.persistPromise = undefined
      }
    })()
    return this.persistPromise
  }

  persistCredits = () =>
    this.persistPromise ? this.persistJobs() : this.persistStateOnce(false)

  maybePersistJobs = (now: number) =>
    this.lastPersist > 0 && now - this.lastPersist >= JOB_PERSIST_MS
      ? this.persistJobs()
      : Promise.resolve()

  evictSocket = (ws: CfWebSocket) => psk.evictPoolSocket(this, ws)
  cancelJob = (jobId: string, now: number) =>
    psk.cancelPoolJob(this, jobId, now)

  dispatchOne = (
    ws: CfWebSocket,
    vol: ps.VolunteerAttachment,
    now: number,
    dirty = false
  ) => psk.dispatchPoolLease(this, ws, vol, now, dirty)

  dispatchIdle = (now: number) => psk.dispatchPoolIdle(this, now)

  async flushCredits(now: number, force = false, persistAfter = true) {
    if (!this.credits.size || this.flushingCredits || now < this.retryCreditsAt)
      return
    if (!force && !this.flushDue(now)) return
    this.flushingCredits = true
    try {
      const { rate } = this.scheduler.status([...this.volunteers.values()], now)
      if (await ps.pushPoolCredits(this.env, this.credits, rate))
        this.lastCreditFlush = now
      else this.retryCreditsAt = now + CREDIT_RETRY_MS
    } finally {
      this.flushingCredits = false
    }
    // A later batch can fail after earlier batches were acknowledged.
    if (persistAfter) await this.persistJobs()
  }

  async fetch(request: Request): Promise<Response> {
    const { pathname } = new URL(request.url)
    // Serve PoW challenges without hydrating jobs/meta from SQLite.
    if (request.method === 'GET' && pathname === '/challenge')
      return jsonResponse(await createChallenge(await this.getPowSecret()))
    await this.ensureLoaded()
    if (request.method === 'GET' && pathname === '/status')
      return jsonResponse(
        this.scheduler.status([...this.volunteers.values()], Date.now()),
        200,
        { 'Cache-Control': 'public, max-age=30' }
      )
    return psk.acceptPoolUpgrade(this.ctx, request, this.refreshAlarm)
  }

  async webSocketMessage(ws: CfWebSocket, message: string | ArrayBuffer) {
    const now = Date.now()
    const fast = this.frames.fastCheck(ws, message, now)
    if (fast === 'handled') return
    if (fast === 'close') {
      if (this.loading) {
        await this.ensureLoaded()
        this.evictSocket(ws)
      }
      return
    }
    await this.ensureLoaded()
    return this.receive(ws, message, now).finally(this.saveProgress)
  }

  private async receive(
    ws: CfWebSocket,
    message: string | ArrayBuffer,
    now: number
  ) {
    if (ws.readyState !== 1) return
    if (this.handshaking.has(ws))
      return safeClose(ws, 4001, 'Handshake already in progress')
    const msg = this.frames.read(this, ws, message, now)
    if (!msg) return
    const vol = this.volunteers.get(ws)
    const searcher = this.searchers.get(ws)
    if (vol) return handlePoolVolunteerMessage(this, ws, vol, msg, now)
    if (searcher) return handlePoolSearcherMessage(this, ws, searcher, msg, now)
    this.handshaking.add(ws)
    try {
      if (
        (await psk.ensurePoolEngine(this, this.env, ws)) &&
        ws.readyState === 1
      )
        await handlePoolHandshake(this, ws, msg, now)
    } finally {
      this.handshaking.delete(ws)
    }
  }

  webSocketClose = async (ws: CfWebSocket) => {
    await this.ensureLoaded()
    return psk.handlePoolClose(this, ws).finally(this.saveProgress)
  }
  webSocketError = (ws: CfWebSocket) => this.webSocketClose(ws)

  async alarm() {
    try {
      await this.runAlarm()
    } catch {
      // Retain dirty state and retry even if this was the last job. If
      // scheduling also fails, let the runtime retry the alarm.
      await this.ctx.storage.setAlarm(Date.now() + ps.MIN_LEASE_ALARM_MS)
    }
  }

  private async runAlarm() {
    await this.ensureLoaded()
    const now = Date.now()
    const { expired, dropped } = psk.sweepPoolState(this, this.ctx, now)
    this.saveProgress()
    const prevFlush = this.lastCreditFlush
    if (this.scheduler.jobs.size) await this.flushCredits(now, false, false)
    const shouldPersist =
      expired ||
      dropped ||
      this.lastCreditFlush !== prevFlush ||
      this.persistFailed ||
      !this.scheduler.jobs.size ||
      now - this.lastPersist >= JOB_PERSIST_MS
    await (shouldPersist ? this.persistJobs() : this.refreshAlarm(now))
  }
}
