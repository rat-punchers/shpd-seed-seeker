import {
  type Hello,
  type HelperEvent,
  type HostEvent,
  type HostRequest,
  MAX_FRAME_BYTES,
  validPeerId,
  validToken,
} from '../../src/features/environments/protocol'
import { HubCommands } from './hub-command'
import { HubStore, type Socket } from './hub-snapshot'
import * as state from './hub-state'
import { encodePeerReport } from './public-activity'

export type { HubSnapshot, LobbySyncMode, SocketRole } from './hub-state'
export type { Socket }

const deny = (socket: Socket) =>
  socket.close(4003, 'Cluster unavailable or disconnected')

/** One controller and its helpers. Public summaries are opt-in. */
export class Hub extends HubStore<Socket> {
  private readonly commands = new HubCommands()

  static restore = (snapshot: state.HubSnapshot) =>
    new Hub(snapshot.engine, snapshot.nativeEngine, snapshot)

  get hostOnline() {
    return Boolean(this.host)
  }

  private drop(socket: Socket, code: number, reason: string) {
    this.leave(socket)
    socket.close(code, reason)
    return false
  }

  private send(
    socket: Socket | undefined,
    msg: HelperEvent | HostEvent | string
  ) {
    if (!socket) return false
    const text = typeof msg === 'string' ? msg : JSON.stringify(msg)
    return (
      (Buffer.byteLength(text, 'utf8') <= MAX_FRAME_BYTES &&
        socket.send(text) !== 0) ||
      this.drop(socket, 4000, 'Connection overloaded')
    )
  }

  private roster() {
    const peers = [...this.members.values()].map(({ peer }) => peer)
    return this.send(this.host, { type: 'roster', peers })
  }

  private sendCommunity = () =>
    this.send(this.host, {
      type: 'community',
      invite: this.community ? { token: this.community.token } : null,
      listed: Boolean(this.community?.listed),
      title: this.community?.title ?? '',
    })

  private helloHost(socket: Socket, message: Extract<Hello, { role: 'host' }>) {
    const check = state.validateHostHello(
      message,
      this.hostDigest,
      this.generation
    )
    if (!check.ok) return socket.close(check.code, check.reason)
    if (check.nextGeneration) {
      this.generation = check.nextGeneration
      this.dirty = true
    }
    if (this.host)
      this.drop(this.host, 4002, 'Controller opened in another tab or app')
    if (this.hostLeftAt !== undefined) {
      this.hostLeftAt = undefined
      this.dirty = true
    }
    this.host = socket
    if (this.community?.listed) this.markLobby('immediate')
    this.roster()
    if (this.community) this.sendCommunity()
  }

  private join(
    message: Extract<Hello, { role: 'join' }>,
    sameOwner: boolean,
    clientHash?: string
  ) {
    const kind = state.verifyJoinToken(
      message.token,
      this.community,
      this.openJoin
    )
    const peer = kind ? state.buildJoinedPeer(message.device, kind) : null
    if (!this.host || !peer || !validPeerId(peer.id) || !this.reserveMember())
      return
    const token = state.secret()
    const member: state.MemberRecord<Socket> = {
      peer,
      clientHash,
      credential: state.digest(token),
      ...(sameOwner ? { sameOwner: true } : {}),
    }
    this.members.set(peer.id, member)
    this.dirty = true
    if (this.community?.listed && !sameOwner) this.markLobby('immediate')
    return { member, token }
  }

  private hello(
    socket: Socket,
    message: Hello,
    sameOwner: boolean,
    clientHash?: string
  ) {
    if (
      (message.role !== 'join' || message.token !== undefined) &&
      !validToken(message.token ?? '')
    )
      return deny(socket)
    const resumed =
      message.role === 'resume'
        ? state.findMemberByToken(this.members, message.token)
        : undefined
    if (message.role === 'resume') {
      if (state.hostExpired(Boolean(this.host), this.hostLeftAt))
        return socket.close(4003, 'Host disconnected')
      if (!resumed) return deny(socket)
    }
    if (
      !state.engineMatches(
        message,
        resumed?.peer.kind,
        this.engine,
        this.nativeEngine
      )
    )
      return socket.close(4004, 'Engine or protocol mismatch')
    if (message.role === 'host') return this.helloHost(socket, message)
    clientHash ??= resumed?.clientHash
    if (!state.allowMember(this.members, clientHash, resumed))
      return deny(socket)
    const joined =
      message.role === 'join'
        ? this.join(message, sameOwner, clientHash)
        : resumed && { member: resumed, token: message.token }
    if (!joined) return deny(socket)
    const { member, token } = joined
    if ((sameOwner && !member.sameOwner) || member.clientHash !== clientHash) {
      if (sameOwner) member.sameOwner = true
      member.clientHash = clientHash
      this.dirty = true
    }
    if (member.socket)
      this.drop(member.socket, 4002, 'Environment opened in another tab')
    const contributor =
      typeof message.proof === 'string' && /^[0-9a-f]{64}$/.test(message.proof)
        ? state.digest(message.proof).toString('hex').slice(0, 16)
        : undefined
    if (member.contributor !== contributor) {
      member.contributor = contributor
      this.dirty = true
    }
    member.socket = socket
    member.peer.online = true
    if (message.role === 'resume' && this.community?.listed)
      this.markLobby('throttled')
    if (this.send(socket, { type: 'paired', peer: member.peer, token }))
      this.roster()
  }

  private control(message: HostRequest) {
    if (message.type === 'community') {
      if (message.summary && !this.community?.listed) return
      const prev = this.community
      const updated = state.nextCommunity(prev, message)
      const change = state.communityChange(
        prev,
        updated,
        message.summary !== undefined
      )
      if (change.dirty) this.dirty = true
      if (change.lobby !== 'none') this.markLobby(change.lobby)
      if (!updated?.listed || !updated.searching) this.activity.forget()
      this.community = updated
      if (change.notifyHost) return void this.sendCommunity()
      return
    }
    if (!validPeerId(message.id)) return
    const member = this.members.get(message.id)
    if (!member || member.peer.id !== message.id) return
    const { socket, peer } = member
    if (message.type === 'forget') {
      this.activity.forget(peer.id)
      this.members.delete(peer.id)
      this.dirty = true
      if (this.community?.listed) this.markLobby('throttled')
      socket?.close(4003, 'Removed by controller')
    } else if (message.type === 'configure') {
      const enabled = peer.enabled
      if (!state.applyConfigure(peer, message)) return
      if (enabled !== peer.enabled && this.community?.listed)
        this.markLobby('throttled')
      if (!peer.enabled) this.activity.forget(peer.id)
      this.dirty = true
      this.send(socket, { type: 'settings', peer })
    } else if (message.type === 'send') {
      if (!socket) return
      const command = this.commands.parseCanonicalCommand(peer, message.command)
      if (
        command &&
        this.send(socket, command) &&
        member.contributor &&
        !member.sameOwner &&
        this.community?.listed &&
        this.community.searching
      )
        this.activity.command(peer.id, command)
      return
    } else return
    this.roster()
  }

  receive(
    socket: Socket,
    text: string,
    sameOwner = false,
    clientHash?: string
  ): boolean {
    try {
      if (Buffer.byteLength(text, 'utf8') > MAX_FRAME_BYTES)
        return this.drop(socket, 4001, 'Invalid message')
      const message = JSON.parse(text)
      if (socket === this.host) {
        this.control(message)
        return this.authenticated(socket)
      }
      const member = this.memberOf(socket)
      if (!member) {
        if (message?.type === 'hello')
          this.hello(socket, message, sameOwner, clientHash)
        else deny(socket)
        return this.authenticated(socket)
      }
      if (message?.type === 'leave') {
        this.activity.forget(member.peer.id)
        this.members.delete(member.peer.id)
        this.dirty = true
        if (this.community?.listed) this.markLobby('throttled')
        socket.close(4003, 'Disconnected')
        this.roster()
        return false
      }
      if (message?.type !== 'progress' && message?.type !== 'failed')
        return true
      const payload = encodePeerReport(member.peer.id, message)
      if (!payload) return this.drop(socket, 4001, 'Invalid message')
      if (
        member.peer.enabled &&
        this.send(this.host, payload) &&
        member.contributor &&
        !member.sameOwner
      )
        this.activity.report(member.peer.id, member.contributor, message)
      return true
    } catch {
      return this.drop(socket, 4001, 'Invalid message')
    }
  }

  leave(socket: Socket) {
    if (socket === this.host) {
      this.host = undefined
      this.hostLeftAt = Date.now()
      this.dirty = true
      if (this.community?.listed) this.markLobby('immediate')
      this.activity.forget()
      if (this.community?.searching) {
        this.community.searching = false
        this.community.summary = undefined
      }
      for (const m of this.members.values())
        this.send(m.socket, { type: 'stop' })
      return
    }
    const member = this.memberOf(socket)
    if (!member) return
    this.activity.forget(member.peer.id)
    if (this.community?.listed) {
      this.dirty = true
      this.markLobby('throttled')
    }
    member.socket = undefined
    member.peer.online = false
    this.roster()
  }
}
