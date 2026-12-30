import {
  buildLobbyListing,
  type CommunityRecord,
  digest,
  type HubSnapshot,
  hostExpired,
  type LobbySyncMode,
  type MemberRecord,
  type SocketRole,
  secret,
} from './hub-state'
import { type ActivitySnapshot, PublicActivity } from './public-activity'

export interface Socket {
  send(text: string): number
  close(code: number, reason: string): void
}

const encodeDigest = (value: Buffer) => value.toString('base64url')
const decodeDigest = (value: string) => Buffer.from(value, 'base64url')

function encodeHubSnapshot<S>(state: {
  engine: string
  nativeEngine?: string
  openJoin: boolean
  hostDigest: Buffer
  generation?: Buffer
  hostLeftAt?: number
  community?: CommunityRecord
  activity?: ActivitySnapshot
  members: Map<string, MemberRecord<S>>
}): HubSnapshot {
  return {
    engine: state.engine,
    nativeEngine: state.nativeEngine,
    openJoin: state.openJoin,
    hostDigest: encodeDigest(state.hostDigest),
    generation: state.generation ? encodeDigest(state.generation) : undefined,
    hostLeftAt: state.hostLeftAt,
    community: state.community
      ? {
          token: state.community.token,
          listed: state.community.listed,
          title: state.community.title,
          searching: state.community.searching,
          summary: state.community.summary,
        }
      : undefined,
    activity: state.activity,
    members: [...state.members.values()].map(
      ({ peer, credential, contributor, sameOwner }) => ({
        contributor,
        ...(sameOwner ? { sameOwner: true } : {}),
        peer: { ...peer, online: false },
        credential: encodeDigest(credential),
      })
    ),
  }
}

function decodeHubSnapshot<S>(snapshot: HubSnapshot) {
  const members = new Map<string, MemberRecord<S>>()
  for (const { peer, credential, contributor, sameOwner } of snapshot.members) {
    members.set(peer.id, {
      contributor,
      ...(sameOwner ? { sameOwner: true } : {}),
      peer: { ...peer, online: false },
      credential: decodeDigest(credential),
    })
  }
  return {
    hostDigest: decodeDigest(snapshot.hostDigest),
    generation: snapshot.generation
      ? decodeDigest(snapshot.generation)
      : undefined,
    hostLeftAt:
      typeof snapshot.hostLeftAt === 'number' ? snapshot.hostLeftAt : undefined,
    community: snapshot.community
      ? { ...snapshot.community, credential: digest(snapshot.community.token) }
      : undefined,
    members,
  }
}

export class HubStore<S extends Socket = Socket> {
  readonly hostToken: string
  readonly activity = new PublicActivity()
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
      this.activity.restore(restored.activity)
      return
    }
    this.openJoin = openJoin
    this.hostToken = secret()
    this.hostDigest = digest(this.hostToken)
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

  protected memberOf(socket: S) {
    for (const m of this.members.values()) if (m.socket === socket) return m
  }

  authenticated = (socket: S) =>
    socket === this.host || Boolean(this.memberOf(socket))

  attach(role: SocketRole, socket: S) {
    if (role.kind === 'host') {
      this.host = socket
      this.hostLeftAt = undefined
      return true
    }
    const m = this.members.get(role.id)
    if (!m) return false
    m.socket = socket
    m.peer.online = true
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

  snapshot = (): HubSnapshot =>
    encodeHubSnapshot({
      engine: this.engine,
      nativeEngine: this.nativeEngine,
      openJoin: this.openJoin,
      hostDigest: this.hostDigest,
      generation: this.generation,
      hostLeftAt: this.hostLeftAt,
      community: this.community,
      activity: this.activity.snapshot(),
      members: this.members,
    })

  takeDirty() {
    const changed = this.dirty
    this.dirty = false
    return changed
  }
}
