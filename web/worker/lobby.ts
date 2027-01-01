import { readSummary } from '../scripts/cluster/public-activity'
import type { PublicSearchListing } from '../src/features/environments/protocol'
import {
  type LegacyBoard,
  PublicBoard,
  type StoredBoard,
  type StoredCreditWindow,
  stampPublicSummary,
} from './board'
import * as lh from './lobby-helpers'
import { PostRateLimiter, type StoredPostBuckets } from './lobby-limits'
import { type DurableObjectState, jsonResponse } from './types'

const STORAGE_KEY = 'state'
export const LISTING_TTL_MS = 5 * 60_000
export const LOBBY_PERSIST_MS = 2 * 60_000

interface StoredLobby {
  entries: Record<string, PublicSearchListing>
  owners?: Record<string, string>
  findTimes?: Record<string, number[]>
  ownerFindTimes?: Record<string, number[]>
  ownerHourFindTimes?: Record<string, number[]>
  postBuckets?: StoredPostBuckets
  creditWindow?: StoredCreditWindow
  counts?: ReturnType<PublicBoard['counts']>
  savedAt?: number
  board: StoredBoard
}

/**
 * Global directory of opt-in public community searches.
 * Entries are ephemeral: rooms refresh while listed and expire automatically
 * if a controller disconnects or stops refreshing.
 */
export class ClusterLobby {
  private entries = new Map<string, PublicSearchListing>()
  private roomOwners = new Map<string, string>()
  private roomFindTimes = new Map<string, number[]>()
  private ownerFindTimes = new Map<string, number[]>()
  private ownerHourFindTimes = new Map<string, number[]>()
  private readonly postLimiter = new PostRateLimiter()
  private readonly board: PublicBoard
  private loading?: Promise<void>
  private lastPersist = 0
  private dirty = false

  constructor(private readonly ctx: DurableObjectState) {
    this.board = new PublicBoard(ctx.storage.sql)
  }

  private ensureLoaded() {
    this.loading ??= this.load().catch((err) => {
      this.loading = undefined
      throw err
    })
    return this.loading
  }

  private async load() {
    const { storage } = this.ctx
    const saved = await storage.get<StoredLobby>(STORAGE_KEY)
    if (saved) {
      const current = this.board.restore(saved.board)
      if (current)
        Object.assign(this, lh.restoreListings(saved.entries, saved.owners))
      this.roomFindTimes = lh.restoreFindMap(saved.findTimes)
      this.ownerFindTimes = lh.restoreFindMap(saved.ownerFindTimes, true)
      this.ownerHourFindTimes = lh.restoreFindMap(
        saved.ownerHourFindTimes,
        true,
        true
      )
      this.postLimiter.restore(saved.postBuckets, Date.now())
      this.board.restoreCreditWindow(saved.creditWindow)
      this.board.restoreCounts(saved.counts)
      const { savedAt = 0 } = saved
      this.lastPersist = savedAt <= Date.now() ? savedAt : 0
      if (!current || !('shpdVersion' in saved.board))
        await this.persistAndSchedule()
      return
    }
    // Before the archive, the two bounded collections were stored separately.
    const [entries, board] = await Promise.all([
      storage.get<StoredLobby['entries']>('entries'),
      storage.get<LegacyBoard>('board'),
    ])
    if (!entries && !board) return
    const current = this.board.restore(
      board ?? { totals: {}, finds: [], history: [] }
    )
    if (current) Object.assign(this, lh.restoreListings(entries))
    await Promise.all([
      this.persistAndSchedule(),
      storage.delete('board'),
      storage.delete('entries'),
    ])
  }

  private prune(now: number): boolean {
    let changed = this.board.prune(now)
    for (const [room, listing] of this.entries) {
      if (now - listing.updatedAt >= LISTING_TTL_MS) {
        this.entries.delete(room)
        this.roomOwners.delete(room)
        changed = true
      }
    }
    if (lh.pruneFindMap(this.roomFindTimes, now)) changed = true
    if (lh.pruneFindMap(this.ownerFindTimes, now)) changed = true
    if (lh.pruneFindMap(this.ownerHourFindTimes, now, lh.OWNER_FIND_WINDOW_MS))
      changed = true
    if (this.postLimiter.prune(now)) changed = true
    return changed
  }

  private async syncAlarm() {
    let earliest = this.board.expiresAt()
    for (const listing of this.entries.values())
      earliest = Math.min(earliest, listing.updatedAt + LISTING_TTL_MS)
    const { storage } = this.ctx
    const existing = await storage.getAlarm()
    if (earliest === Infinity) {
      if (existing !== null) await storage.deleteAlarm()
      return
    }
    if (
      existing === null ||
      earliest < existing - 1_000 ||
      earliest - existing > 60_000
    )
      await storage.setAlarm(earliest)
  }

  private async persistAndSchedule(now = Date.now()) {
    const creditWindow = this.board.exportCreditWindow(now)
    const postBuckets = this.postLimiter.export(now)
    // Never deleteAll here. Scores and discoveries outlive the last room.
    await Promise.all([
      this.ctx.storage.put<StoredLobby>(STORAGE_KEY, {
        entries: Object.fromEntries(this.entries),
        owners: Object.fromEntries(this.roomOwners),
        findTimes: Object.fromEntries(this.roomFindTimes),
        ownerFindTimes: Object.fromEntries(this.ownerFindTimes),
        ownerHourFindTimes: Object.fromEntries(this.ownerHourFindTimes),
        ...(postBuckets ? { postBuckets } : {}),
        ...(creditWindow ? { creditWindow } : {}),
        counts: this.board.counts(),
        savedAt: now,
        board: this.board.data,
      }),
      this.syncAlarm(),
    ])
    this.lastPersist = now
    this.dirty = false
  }

  private async handleUpsert(request: Request, now: number) {
    const body = lh.parseUpsertBody(await request.json().catch(() => null))
    if (!body) return jsonResponse({ error: 'Invalid listing' }, 400)
    const hasSummary = body.summary !== undefined
    const summary = hasSummary ? readSummary(body.summary) : undefined
    const credits = hasSummary && !summary ? undefined : body.credits
    if (body.shpdVersion !== this.board.data.shpdVersion)
      return jsonResponse({ ok: true })
    const pruned = this.prune(now)
    const ownerHash = lh.readOwnerHash(request, body.ownerHash)
    const title = body.title.normalize('NFC').trim()
    const prevEntry = this.entries.get(body.room)
    if (ownerHash && !prevEntry) {
      const owned = [...this.entries.keys()].filter(
        (r) => this.roomOwners.get(r) === ownerHash
      ).length
      if (owned >= lh.MAX_ROOMS_PER_OWNER)
        return jsonResponse({ error: 'Too many listed rooms' }, 429, {
          'Retry-After': '60',
        })
    }
    if (ownerHash && (!prevEntry || prevEntry.title !== title)) {
      const rate = this.postLimiter.consume(ownerHash, now)
      if (!rate.ok)
        return jsonResponse({ error: 'Too many board posts' }, 429, {
          'Retry-After': String(rate.retryAfterSec),
        })
    }
    if (summary)
      stampPublicSummary(body.room, summary, body.summary, body.helpers, now)
    const listing: PublicSearchListing = {
      room: body.room,
      joinToken: body.joinToken,
      title,
      helpers: body.helpers,
      searching: body.searching,
      updatedAt: now,
      summary,
    }
    const previous = prevEntry?.summary
    const structural =
      !prevEntry ||
      prevEntry.joinToken !== listing.joinToken ||
      prevEntry.title !== listing.title ||
      prevEntry.helpers !== listing.helpers ||
      prevEntry.searching !== listing.searching
    this.entries.set(body.room, listing)
    if (ownerHash) this.roomOwners.set(body.room, ownerHash)
    const evicted = lh.evictExcessListing(
      this.entries,
      this.roomOwners,
      listing.room
    )
    const credited = this.board.credit(credits, now)
    const recordedFinds = lh.recordLobbyFinds(
      this.board,
      this.roomFindTimes,
      this.ownerFindTimes,
      this.roomOwners,
      listing,
      previous,
      ownerHash,
      now,
      this.ownerHourFindTimes
    )
    const finished =
      !listing.searching && summary && previous?.phase === 'searching'
    const newMinute = this.board.sample(
      this.entries.values(),
      now,
      finished ? summary.rate : 0
    )
    if (
      structural ||
      evicted ||
      credited ||
      recordedFinds ||
      pruned ||
      newMinute ||
      now - this.lastPersist >= LOBBY_PERSIST_MS
    )
      await this.persistAndSchedule(now)
    else this.dirty = true
    return jsonResponse({ ok: true })
  }

  async fetch(request: Request): Promise<Response> {
    await this.ensureLoaded()
    const now = Date.now()
    const url = new URL(request.url)

    if (request.method === 'GET' && url.pathname === '/lobby') {
      if (this.prune(now)) await this.persistAndSchedule()
      const searches = lh.sortedListings(this.entries.values())
      if (url.searchParams.get('view') === 'community') {
        const before = Number(url.searchParams.get('before'))
        const cursor =
          Number.isSafeInteger(before) && before > 0 ? before : undefined
        return jsonResponse({ searches, ...this.board.snapshot(now, cursor) })
      }
      return jsonResponse({
        searches: searches.map(({ summary: _, ...row }) => row),
      })
    }
    if (request.method === 'POST' && url.pathname === '/upsert')
      return this.handleUpsert(request, now)
    if (request.method === 'POST' && url.pathname === '/remove') {
      const body = lh.parseRemoveBody(await request.json().catch(() => null))
      if (!body) return jsonResponse({ error: 'Invalid room' }, 400)
      const changed = this.prune(now)
      const existed = this.entries.delete(body.room)
      this.roomOwners.delete(body.room)
      if (existed) {
        this.board.credit(body.credits, now)
        this.board.sample(this.entries.values(), now)
        await this.persistAndSchedule()
      } else if (changed) await this.persistAndSchedule()
      return jsonResponse({ ok: true })
    }
    if (request.method === 'POST' && url.pathname === '/credit') {
      const body = lh.parseCreditBody(await request.json().catch(() => null))
      if (!body) return jsonResponse({ error: 'Invalid credit batch' }, 400)
      this.prune(now)
      this.board.credit(body.credits, now)
      if (body.rate !== undefined)
        this.board.sample(this.entries.values(), now, body.rate)
      await this.persistAndSchedule()
      return jsonResponse({ ok: true })
    }
    return new Response('Not found', { status: 404 })
  }

  async alarm(): Promise<void> {
    await this.ensureLoaded()
    const now = Date.now()
    this.board.pruneCreditWindow(now)
    const changed = this.prune(now)
    if (changed || this.dirty) await this.persistAndSchedule(now)
    else await this.syncAlarm()
  }
}
