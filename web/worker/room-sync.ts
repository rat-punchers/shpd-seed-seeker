import type { Hub } from '../scripts/cluster/hub'
import type { LobbySyncMode } from '../scripts/cluster/hub-state'
import type { WorkerEnv } from './types'

export const MIN_LOBBY_SYNC_MS = 5_000
export const SUMMARY_THROTTLE_MS = 55_000
export const ACTIVITY_PERSIST_MS = 3 * 60_000
export const CREDIT_FLUSH_MS = 5 * 60_000
export const JOIN_SYNC_BURST = 2

export async function pushLobbyUpdate(
  env: WorkerEnv,
  roomId: string,
  hub: Hub,
  wasListed: boolean,
  _forceRemove = false,
  ownerHash?: string,
  includeCredits = true
): Promise<{
  wasListed: boolean
  synced: boolean
  ok: boolean
  flushedCredits: boolean
}> {
  const listing = hub.lobbyListing()
  const stub = env.CLUSTER_LOBBY.get(env.CLUSTER_LOBBY.idFromName('global'))
  if (listing) {
    const credits = includeCredits ? hub.activity.drain() : []
    try {
      const res = await stub.fetch('https://lobby.internal/upsert', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          ...(ownerHash ? { 'X-Client-Hash': ownerHash } : {}),
        },
        body: JSON.stringify({
          room: roomId,
          ...listing,
          ...(ownerHash ? { ownerHash } : {}),
          // A hibernating room retains the game version from its creation.
          shpdVersion: hub.nativeEngine?.split('/').at(-1),
          ...(credits.length ? { credits } : {}),
        }),
      })
      if (!res.ok) {
        if (credits.length) hub.activity.restoreCredits(credits)
        return {
          wasListed,
          synced: false,
          ok: false,
          flushedCredits: false,
        }
      }
      return {
        wasListed: true,
        synced: true,
        ok: true,
        flushedCredits: credits.length > 0,
      }
    } catch {
      if (credits.length) hub.activity.restoreCredits(credits)
      return { wasListed, synced: false, ok: false, flushedCredits: false }
    }
  }
  const credits = hub.activity.drain()
  if (wasListed || credits.length > 0) {
    try {
      const res = await stub.fetch('https://lobby.internal/remove', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ room: roomId, credits }),
      })
      if (!res.ok) {
        hub.activity.restoreCredits(credits)
        return {
          wasListed,
          synced: false,
          ok: false,
          flushedCredits: false,
        }
      }
      return {
        wasListed: false,
        synced: true,
        ok: true,
        flushedCredits: credits.length > 0,
      }
    } catch {
      hub.activity.restoreCredits(credits)
      return { wasListed, synced: false, ok: false, flushedCredits: false }
    }
  }
  return { wasListed: false, synced: false, ok: true, flushedCredits: false }
}

/** Coalesced lobby sync controller with bounded follow-up and cooldowns. */
export class LobbySyncer {
  lastSync = 0
  lastCreditFlush = 0
  pendingAt?: number
  private joinTimes: number[] = []
  private inFlight?: Promise<{ ok: boolean; persisted: boolean }>
  private queued = false
  private queuedForce = false

  private queueAt(at: number) {
    this.pendingAt =
      this.pendingAt === undefined ? at : Math.min(this.pendingAt, at)
  }

  shouldSync(
    sync: LobbySyncMode,
    wasListed: boolean,
    now: number,
    forceSync: boolean
  ) {
    if (forceSync) return true
    if (sync === 'immediate') {
      this.joinTimes = this.joinTimes.filter((t) => now - t < MIN_LOBBY_SYNC_MS)
      if (this.joinTimes.length < JOIN_SYNC_BURST) {
        this.joinTimes.push(now)
        return true
      }
      this.queueAt((this.joinTimes[0] ?? now) + MIN_LOBBY_SYNC_MS)
      return false
    }
    if (sync === 'toggle') {
      if (this.lastSync === 0 || now - this.lastSync >= MIN_LOBBY_SYNC_MS)
        return true
      this.queueAt(this.lastSync + MIN_LOBBY_SYNC_MS)
      return false
    }
    if (sync === 'throttled') {
      if (now - this.lastSync >= SUMMARY_THROTTLE_MS) return true
      if (wasListed) this.queueAt(this.lastSync + SUMMARY_THROTTLE_MS)
    }
    return false
  }

  sync(
    env: WorkerEnv,
    readState: () => {
      roomId: string
      hub?: Hub
      wasListed: boolean
      ownerHash?: string
    },
    onListed: (wasListed: boolean) => void,
    persist: (now: number) => Promise<void>,
    forceRemove = false
  ): Promise<{ ok: boolean; persisted: boolean }> {
    if (this.inFlight) {
      this.queued = true
      if (forceRemove) this.queuedForce = true
      return this.inFlight
    }
    const run = async () => {
      let nextForce = forceRemove
      let ok = true
      let persisted = false
      try {
        while (true) {
          this.queued = false
          this.queuedForce = false
          const state = readState()
          if (!state.hub || !state.roomId) return { ok, persisted }
          const flushNow = Date.now()
          const includeCredits =
            nextForce || flushNow - this.lastCreditFlush >= CREDIT_FLUSH_MS
          const res = await pushLobbyUpdate(
            env,
            state.roomId,
            state.hub,
            state.wasListed,
            nextForce,
            state.ownerHash,
            includeCredits
          )
          onListed(res.wasListed)
          ok = res.ok
          if (res.synced) {
            const syncedAt = Date.now()
            this.lastSync = syncedAt
            this.pendingAt = undefined
            if (res.flushedCredits) this.lastCreditFlush = syncedAt
            if (res.flushedCredits || state.wasListed !== res.wasListed) {
              await persist(syncedAt)
              persisted = true
            }
          }
          if (!this.queued) return { ok, persisted }
          nextForce = this.queuedForce
        }
      } finally {
        this.inFlight = undefined
      }
    }
    this.inFlight = run()
    return this.inFlight
  }
}
