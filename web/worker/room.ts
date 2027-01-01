import type { Hub } from '../scripts/cluster/hub'
import * as rc from './room-control'
import * as h from './room-helpers'
import { ACTIVITY_PERSIST_MS, LobbySyncer } from './room-sync'
import { RoomTraffic } from './room-traffic'
import { saveMemberActivity } from './room-wake'
import {
  type CfWebSocket,
  type DurableObjectState,
  enablePingAutoResponse,
  jsonResponse,
  safeClose,
  type WorkerEnv,
} from './types'

const STORAGE_KEY = 'room'
const MAX_PENDING = 16
const INITIAL_IDLE_MS = 60_000
const EMPTY_IDLE_MS = 10 * 60_000
const MAX_DELETE_RETRIES = 3
const DELETE_RETRY_MS = 10_000

/** One isolated cluster room backed by WebSocket Hibernation + SQLite. */
export class ClusterRoom {
  private traffic = new RoomTraffic()
  private roomId = ''
  private ownerHash?: string
  private hub?: Hub
  private idleExpiresAt = 0
  private wasListed = false
  private lastActivityPersist = 0
  private loaded = false
  private initializing = false
  private deleting = false
  private deleteRetries = 0
  private loading?: Promise<boolean>
  private readonly lobby = new LobbySyncer()
  private sockets = new Map<CfWebSocket, h.LiveSocket>()

  constructor(
    private readonly ctx: DurableObjectState,
    private readonly env: WorkerEnv
  ) {
    enablePingAutoResponse(ctx)
  }

  private onSocketClose = (ws: CfWebSocket) => h.markClosed(ws, this.sockets)

  private ensureLoaded(): Promise<boolean> {
    if (this.loaded) return Promise.resolve(Boolean(this.hub))
    this.loading ??= this.load().catch((err) => {
      this.loading = undefined
      throw err
    })
    return this.loading
  }

  private async load(): Promise<boolean> {
    const stored = await this.ctx.storage.get<rc.StoredRoom>(STORAGE_KEY)
    const state =
      stored && rc.restoreRoomFromStorage(this.ctx, stored, this.onSocketClose)
    if (state) {
      const { lastSync, lastCreditFlush, ...rest } = state
      Object.assign(this, rest)
      Object.assign(this.lobby, { lastSync, lastCreditFlush })
    }
    this.loaded = true
    return Boolean(state)
  }

  private async persist(now = Date.now()) {
    if (!this.hub) return
    const hadActivity = this.hub.activity.takeDirty()
    const unsaved = this.hub.activity.takeUnsaved()
    const hub = this.hub.snapshot()
    const flush = this.lobby.lastCreditFlush
    try {
      await this.ctx.storage.put<rc.StoredRoom>(STORAGE_KEY, {
        room: this.roomId,
        ownerHash: this.ownerHash,
        hub,
        traffic: this.traffic.snapshot(hub.members),
        idleExpiresAt: this.idleExpiresAt,
        wasListed: this.wasListed,
        savedAt: now,
        ...(this.lobby.lastSync ? { lastSync: this.lobby.lastSync } : {}),
        ...(flush ? { lastCreditFlush: flush } : {}),
      })
      this.lastActivityPersist = now
    } catch (err) {
      if (hadActivity) this.hub.activity.markDirty()
      this.hub.activity.restoreUnsaved(unsaved)
      throw err
    }
  }

  private syncLobby(forceRemove = false) {
    return this.lobby.sync(
      this.env,
      () => ({
        roomId: this.roomId,
        hub: this.hub,
        wasListed: this.wasListed,
        ownerHash: this.ownerHash,
      }),
      (v) => {
        this.wasListed = v
      },
      (now) => this.persist(now),
      forceRemove
    )
  }

  private async flushHub(now: number, forcePersist = false, forceSync = false) {
    if (!this.hub) return
    const dirty = this.hub.takeDirty()
    const sync = this.hub.takeLobbySync()
    const gone = this.wasListed && !this.hub.lobbyListing()
    const force = forceSync || this.lobby.mustUnlist(sync, gone, now)
    let persisted = false
    try {
      if (this.lobby.shouldSync(sync, this.wasListed, now, force))
        persisted = (await this.syncLobby()).persisted
      const persistAct =
        now - this.lastActivityPersist >= ACTIVITY_PERSIST_MS &&
        this.hub.activity.takeDirty()
      if (!persisted && (dirty || forcePersist || persistAct))
        await this.persist(now)
    } finally {
      if (this.hub) saveMemberActivity(this.hub, this.sockets)
    }
  }

  private markEmpty(now: number, wasAuthed = true) {
    if (this.sockets.size === 0 && wasAuthed)
      this.idleExpiresAt = now + EMPTY_IDLE_MS
  }

  private scheduleAlarm(now = Date.now()) {
    if (!this.hub) return Promise.resolve()
    if (this.sockets.size === 0) {
      if (this.idleExpiresAt <= now) this.idleExpiresAt = now + EMPTY_IDLE_MS
      return h.syncRoomAlarm(this.ctx, this.idleExpiresAt)
    }
    const delay = h.nextRoomAlarmDelay(
      this.sockets.values(),
      this.wasListed && !this.lobby.blocked(now),
      this.hub.hostAbsentSince,
      now,
      this.lobby.lastSync,
      this.lobby.pendingAt
    )
    return h.syncRoomAlarm(this.ctx, now + delay)
  }

  async fetch(request: Request): Promise<Response> {
    if (request.method === 'POST' && new URL(request.url).pathname === '/init')
      return this.initRoom(request)
    if (this.deleting || !(await this.ensureLoaded()) || !this.hub)
      return new Response('Room not found', { status: 404 })
    const accepted = rc.acceptPendingSocket(
      this.ctx,
      request,
      this.sockets,
      MAX_PENDING,
      this.onSocketClose
    )
    if (accepted.now !== undefined) await this.scheduleAlarm(accepted.now)
    return accepted.response
  }

  private async initRoom(request: Request): Promise<Response> {
    if (this.initializing || this.deleting)
      return jsonResponse({ error: 'Room already exists' }, 409)
    this.initializing = true
    try {
      if (await this.ensureLoaded())
        return jsonResponse({ error: 'Room already exists' }, 409)
      const init = rc.parseRoomInit(
        request,
        await request.json().catch(() => null)
      )
      if (!init)
        return jsonResponse({ error: 'Invalid room configuration' }, 400)
      const now = Date.now()
      const state = rc.createInitialRoom(init, now + INITIAL_IDLE_MS)
      Object.assign(this, state, { traffic: new RoomTraffic() })
      await this.persist(now)
      await this.ctx.storage.setAlarm(state.idleExpiresAt)
      return jsonResponse({ token: state.hub.hostToken })
    } finally {
      this.initializing = false
    }
  }

  async webSocketMessage(ws: CfWebSocket, message: string | ArrayBuffer) {
    if (this.deleting || !(await this.ensureLoaded()) || !this.hub)
      return safeClose(ws, 4003, 'Room expired')
    const live = this.sockets.get(ws)
    if (!live) return safeClose(ws, 4003, 'Session expired')
    const now = Date.now()
    if (live.attachment.failedAt !== undefined) {
      h.markClosed(ws, this.sockets, now)
      return safeClose(ws, 4001, 'Invalid message')
    }
    if (rc.isInvalidFrame(message)) {
      const wasAuthed = live.attachment.kind !== 'pending'
      const wasHost = rc.rejectInvalidFrame(live, this.hub)
      this.markEmpty(now, wasAuthed)
      await this.flushHub(now, false, wasHost)
      return this.scheduleAlarm(now)
    }
    const text = message as string
    if (live.attachment.kind !== 'pending') {
      const res = rc.processLiveMessage(
        ws,
        live,
        this.hub,
        this.sockets,
        text,
        now,
        this.traffic
      )
      if (res === 'ignored') return
      if (res.heartbeat)
        return res.wasProbed ? this.scheduleAlarm(now) : undefined
      if (!res.ok) this.markEmpty(now)
      await this.flushHub(now, !res.ok && this.sockets.size === 0)
      if (!res.ok || res.wasProbed || this.lobby.pendingAt !== undefined)
        await this.scheduleAlarm(now)
      return
    }
    const ok = rc.processPendingMessage(
      ws,
      live,
      this.hub,
      this.sockets,
      text,
      this.ownerHash,
      now
    )
    if (ok) await this.flushHub(now)
    await this.scheduleAlarm(now)
  }

  private async handleClose(ws: CfWebSocket) {
    if (this.deleting || !(await this.ensureLoaded()) || !this.hub) return
    const now = Date.now()
    const kind = rc.detachClosedSocket(ws, this.hub, this.sockets)
    this.markEmpty(now, kind !== 'pending')
    if (kind !== 'pending')
      await this.flushHub(now, this.sockets.size === 0, kind === 'host')
    await this.scheduleAlarm(now)
  }

  webSocketClose = (ws: CfWebSocket) => this.handleClose(ws)
  webSocketError = (ws: CfWebSocket) => this.handleClose(ws)

  private async expireEmpty(now: number) {
    if (now < this.idleExpiresAt)
      return this.ctx.storage.setAlarm(this.idleExpiresAt)
    const { ok } = await this.syncLobby(true)
    if (this.sockets.size > 0) {
      this.deleteRetries = 0
      return this.scheduleAlarm(Date.now())
    }
    if (
      !ok &&
      this.hub?.activity.hasCredits() &&
      this.deleteRetries < MAX_DELETE_RETRIES
    ) {
      this.deleteRetries++
      await this.persist(now)
      return this.ctx.storage.setAlarm(Date.now() + DELETE_RETRY_MS)
    }
    this.deleting = true
    Object.assign(this, { hub: undefined, loaded: false, loading: undefined })
    try {
      await rc.purgeRoomStorage(this.ctx)
    } finally {
      this.deleting = false
      this.deleteRetries = 0
    }
  }

  async alarm(): Promise<void> {
    if (this.deleting || !(await this.ensureLoaded()) || !this.hub) return
    const now = Date.now()
    if (this.sockets.size === 0) return this.expireEmpty(now)
    const hadAuth = [...this.sockets.values()].some(
      (s) => s.attachment.kind !== 'pending'
    )
    const changed = h.sweepRoomSockets(this.hub, this.sockets, now)
    this.markEmpty(now, hadAuth)
    const retry = this.lobby.due(this.wasListed, now, h.LOBBY_REFRESH_MS)
    await this.flushHub(now, changed, changed || retry)
    await this.scheduleAlarm(now)
  }
}
