import {
  validPeer,
  validPeerId,
  validTitle,
  validToken,
} from '../../src/features/environments/protocol'
import { validContributor, validTime } from './activity-snapshot'
import {
  allowMember,
  buildLobbyListing,
  type CommunityRecord,
  digest,
  type HubSnapshot,
  hostExpired,
  type LobbySyncMode,
  MAX_COMMUNITY_WORKERS,
  MAX_MEMBERS,
  type MemberRecord,
  type SocketRole,
  type StoredCommunity,
  secret,
  validClientHash,
} from './hub-state'
import { MemberActivity, type MemberState } from './member-activity'
import { restoreSummary } from './public-summary'

export interface Socket {
  send(text: string): number
  close(code: number, reason: string): void
}

const encodeDigest = (value: Buffer) => value.toString('base64url')
const decodeDigest = (value: string) => Buffer.from(value, 'base64url')

export const validEngine = (engine: unknown): engine is string =>
  typeof engine === 'string' && /^[a-zA-Z0-9._+/-]{1,128}$/.test(engine)

function validDigest(value: string) {
  return (
    typeof value === 'string' &&
    value.length === 43 &&
    encodeDigest(decodeDigest(value)) === value
  )
}

export function canRestoreHub(snapshot: HubSnapshot) {
  return (
    !!snapshot &&
    validEngine(snapshot.engine) &&
    (snapshot.nativeEngine === undefined ||
      validEngine(snapshot.nativeEngine)) &&
    validDigest(snapshot.hostDigest) &&
    (snapshot.generation === undefined ||
      (validDigest(snapshot.generation) &&
        snapshot.generation !== snapshot.hostDigest)) &&
    (snapshot.hostLeftAt === undefined ||
      validTime(snapshot.hostLeftAt, Date.now())) &&
    (snapshot.openJoin === undefined ||
      typeof snapshot.openJoin === 'boolean') &&
    Array.isArray(snapshot.members)
  )
}

function restoreCommunity(
  saved?: StoredCommunity
): CommunityRecord | undefined {
  if (
    !saved ||
    !validToken(saved.token) ||
    !validTitle(saved.title) ||
    typeof saved.listed !== 'boolean' ||
    typeof saved.searching !== 'boolean'
  )
    return
  return {
    token: saved.token,
    credential: digest(saved.token),
    title: saved.title.normalize('NFC').trim(),
    listed: saved.listed,
    searching: saved.searching,
    summary: saved.listed ? restoreSummary(saved.summary) : undefined,
  }
}

function decodeHubSnapshot<S>(snapshot: HubSnapshot) {
  if (!canRestoreHub(snapshot)) throw new TypeError('Invalid hub snapshot')
  const members = new Map<string, MemberRecord<S>>()
  const credentials = new Set([snapshot.hostDigest, snapshot.generation])
  // Snapshots from older rooms can predate the roster limit.
  for (const saved of snapshot.members.slice(-MAX_MEMBERS)) {
    if (
      !saved ||
      !validPeer(saved.peer) ||
      members.has(saved.peer.id) ||
      (!snapshot.openJoin && saved.peer.capacity > MAX_COMMUNITY_WORKERS) ||
      !validDigest(saved.credential) ||
      credentials.has(saved.credential) ||
      (saved.clientHash !== undefined && !validClientHash(saved.clientHash)) ||
      (saved.sameOwner !== undefined && typeof saved.sameOwner !== 'boolean')
    )
      continue
    const { id, name, enabled, capacity, workers, kind } = saved.peer
    credentials.add(saved.credential)
    members.set(id, {
      contributor: validContributor(saved.contributor)
        ? saved.contributor
        : undefined,
      ...(saved.sameOwner ? { sameOwner: true } : {}),
      clientHash: saved.clientHash,
      peer: {
        id,
        name: name.normalize('NFC').trim(),
        kind,
        capacity,
        workers,
        enabled,
        online: false,
      },
      credential: decodeDigest(saved.credential),
    })
  }
  return {
    hostDigest: decodeDigest(snapshot.hostDigest),
    generation: snapshot.generation
      ? decodeDigest(snapshot.generation)
      : undefined,
    hostLeftAt: snapshot.hostLeftAt,
    community: restoreCommunity(snapshot.community),
    members,
  }
}

export class HubStore<S extends Socket = Socket> {
  readonly hostToken: string
  readonly activity = new MemberActivity()
  protected readonly hostDigest: Buffer
  protected host?: S
  protected generation?: Buffer
  protected hostLeftAt?: number
  protected members = new Map<string, MemberRecord<S>>()
  protected community?: CommunityRecord
  protected dirty = false
  protected lobbySync: LobbySyncMode = 'none'
  protected readonly openJoin: boolean

  constructor(
    protected readonly engine: string,
    readonly nativeEngine?: string,
    restored?: HubSnapshot,
    openJoin = true
  ) {
    if (restored) {
      const s = decodeHubSnapshot<S>(restored)
      this.hostToken = ''
      this.hostDigest = s.hostDigest
      this.openJoin = restored.openJoin ?? false
      Object.assign(this, s)
      this.activity.restore(restored.activity, this.earnsCredit)
      return
    }
    this.openJoin = openJoin
    this.hostToken = secret()
    this.hostDigest = digest(this.hostToken)
  }

  private earnsCredit = (id: string, slot: number) => {
    const m = this.members.get(id)
    return (
      !!this.community?.listed &&
      this.community.searching &&
      !!m?.contributor &&
      !m.sameOwner &&
      m.peer.enabled &&
      slot < m.peer.workers
    )
  }

  protected markLobby(mode: Exclude<LobbySyncMode, 'none'>) {
    const rank: Record<LobbySyncMode, number> = {
      none: 0,
      throttled: 1,
      toggle: 2,
      immediate: 3,
    }
    if (rank[mode] > rank[this.lobbySync]) this.lobbySync = mode
  }

  takeLobbySync(): LobbySyncMode {
    const mode = this.lobbySync
    this.lobbySync = 'none'
    return mode
  }

  get hostAbsentSince() {
    return this.host ? undefined : this.hostLeftAt
  }

  get onlinePeerCount() {
    let count = 0
    for (const member of this.members.values()) if (member.peer.online) count++
    return count
  }

  protected reserveMember() {
    if (this.members.size < MAX_MEMBERS) return true
    // Map iteration is in join order, including across hibernation.
    for (const [id, member] of this.members) {
      if (member.peer.online) continue
      this.members.delete(id)
      this.activity.forget(id)
      return true
    }
    return false
  }

  protected memberOf(socket: S) {
    for (const m of this.members.values()) if (m.socket === socket) return m
  }

  authenticated = (socket: S) =>
    socket === this.host || Boolean(this.memberOf(socket))

  contributorOf = (id: string) => this.members.get(id)?.contributor

  attach(role: SocketRole, socket: S, saved?: MemberState) {
    if (role.kind === 'host') {
      if (this.host || !this.generation || this.hostLeftAt !== undefined)
        return false
      this.host = socket
      this.hostLeftAt = undefined
      return true
    }
    if (role.kind !== 'member' || !validPeerId(role.id)) return false
    const m = this.members.get(role.id)
    if (!m || m.socket || !allowMember(this.members, m.clientHash)) return false
    m.socket = socket
    m.peer.online = true
    const { contributor } = m
    this.activity.importMember(role.id, contributor, saved, this.earnsCredit)
    return true
  }

  roleOf(socket: S): SocketRole | undefined {
    if (socket === this.host) return { kind: 'host' }
    const m = this.memberOf(socket)
    return m ? { kind: 'member', id: m.peer.id } : undefined
  }

  lobbyListing = () =>
    buildLobbyListing(Boolean(this.host), this.community, this.members)

  expireAbandoned(now = Date.now()): boolean {
    if (!hostExpired(Boolean(this.host), this.hostLeftAt, now)) return false
    let closed = false
    for (const m of this.members.values()) {
      if (!m.socket) continue
      const socket = m.socket
      m.socket = undefined
      m.peer.online = false
      this.activity.forget(m.peer.id)
      socket.close(4003, 'Host disconnected')
      closed = true
    }
    if (closed) this.dirty = true
    return closed
  }

  snapshot = (): HubSnapshot => {
    return {
      engine: this.engine,
      nativeEngine: this.nativeEngine,
      openJoin: this.openJoin,
      hostDigest: encodeDigest(this.hostDigest),
      generation: this.generation ? encodeDigest(this.generation) : undefined,
      hostLeftAt: this.hostLeftAt,
      community: this.community
        ? (({ credential: _, ...stored }) => stored)(this.community)
        : undefined,
      activity: this.activity.snapshot(),
      members: [...this.members.values()].map(
        ({ peer, credential, contributor, sameOwner, clientHash }) => ({
          contributor,
          clientHash,
          ...(sameOwner ? { sameOwner: true } : {}),
          peer: { ...peer, online: false },
          credential: encodeDigest(credential),
        })
      ),
    }
  }

  takeDirty() {
    const changed = this.dirty
    this.dirty = false
    return changed
  }
}
