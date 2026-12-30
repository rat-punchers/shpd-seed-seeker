import {
  createHash,
  randomBytes,
  randomUUID,
  timingSafeEqual,
} from 'node:crypto'
import {
  type Command,
  type Environment,
  type Hello,
  type HelperEvent,
  type HostEvent,
  type HostRequest,
  MAX_FRAME_BYTES,
  parseReport,
  VERSION,
  validAssignment,
  validCount,
  validName,
  validSlot,
  validToken,
} from '../../src/features/environments/protocol'

export interface Socket {
  send(text: string): number
  close(code: number, reason: string): void
}

interface Member {
  peer: Environment
  credential: Buffer
  socket?: Socket
}

const secret = () => randomBytes(24).toString('base64url')
const digest = (token: string) => createHash('sha256').update(token).digest()
const sameSecret = (a: Buffer | undefined, b: Buffer | undefined) =>
  !!a && !!b && a.length === b.length && timingSafeEqual(a, b)

const deny = (socket: Socket) =>
  socket.close(4003, 'Pairing expired or revoked')

/** One controller and its helpers. No query, results or credentials on disk. */
export class Hub {
  readonly hostToken = secret()
  private readonly hostDigest = digest(this.hostToken)
  private host?: Socket
  private generation?: Buffer
  private members = new Map<string, Member>()
  private invite?: { credential: Buffer; expiresAt: number }

  constructor(
    private readonly engine: string,
    private readonly nativeEngine?: string
  ) {}

  private drop(socket: Socket, code: number, reason: string) {
    this.leave(socket)
    socket.close(code, reason)
    return false
  }

  private send(
    socket: Socket | undefined,
    message: HelperEvent | HostEvent | string
  ) {
    // Never continue across a dropped prefix. Reconnecting starts a fresh job.
    if (!socket) return false
    const payload =
      typeof message === 'string' ? message : JSON.stringify(message)
    if (socket.send(payload) !== 0) return true
    return this.drop(socket, 4000, 'Connection overloaded')
  }

  private memberOf(socket: Socket) {
    for (const m of this.members.values()) if (m.socket === socket) return m
  }

  authenticated(socket: Socket): boolean {
    return socket === this.host || Boolean(this.memberOf(socket))
  }

  private rosterPayload(extra?: Environment) {
    const peers = [...this.members.values()].map(({ peer }) => peer)
    if (extra) peers.push(extra)
    return JSON.stringify({ type: 'roster', peers } satisfies HostEvent)
  }

  private roster() {
    this.send(this.host, this.rosterPayload())
  }

  private revoke() {
    this.invite = undefined
    this.send(this.host, { type: 'invitation', invite: null })
  }

  private findMember(token: string) {
    const key = digest(token)
    let found: Member | undefined
    for (const m of this.members.values())
      if (sameSecret(m.credential, key)) found = m
    return found
  }

  private hello(socket: Socket, message: Hello) {
    if (typeof message.token !== 'string') return deny(socket)
    const resumed =
      message.role === 'resume' ? this.findMember(message.token) : undefined
    if (message.role === 'resume' && !resumed) return deny(socket)
    const kind =
      message.role === 'join' ? message.device?.kind : resumed?.peer.kind
    const native =
      kind === 'native' ||
      (message.role === 'host' && message.engine === this.nativeEngine)
    const expected = native ? this.nativeEngine : this.engine
    if (message.version !== VERSION || !expected || message.engine !== expected)
      return socket.close(4004, 'Engine or protocol mismatch')
    if (message.role === 'host') {
      // Keep the generation across disconnects, even if the replacement is
      // itself offline. A stale retry must not stop its work or revoke links.
      if ('resume' in message) {
        if (
          message.resume !== true ||
          !sameSecret(digest(message.token), this.generation)
        )
          return socket.close(4002, 'Controller opened in another tab or app')
      } else {
        const generation = validToken(message.generation)
          ? digest(message.generation)
          : undefined
        if (
          !sameSecret(digest(message.token), this.hostDigest) ||
          !generation ||
          sameSecret(generation, this.hostDigest)
        )
          return deny(socket)
        this.generation = generation
      }
      if (this.host)
        this.drop(this.host, 4002, 'Controller opened in another tab or app')
      this.host = socket
      this.roster()
      return
    }
    let token = message.token
    let member = resumed
    if (message.role === 'join') {
      const device = message.device
      if (
        !this.invite ||
        this.invite.expiresAt <= Date.now() ||
        !sameSecret(this.invite.credential, digest(token)) ||
        !this.host ||
        !device ||
        !validCount(device.capacity) ||
        !validName(device.name) ||
        !['browser', 'headless', 'native'].includes(device.kind)
      )
        return deny(socket)
      token = secret()
      const peer = {
        id: randomUUID(),
        name: device.name.trim(),
        kind: device.kind,
        capacity: device.capacity,
        workers: device.capacity,
        enabled: true,
        online: true,
      }
      if (Buffer.byteLength(this.rosterPayload(peer), 'utf8') > MAX_FRAME_BYTES)
        return deny(socket)
      this.revoke()
      member = { peer, credential: digest(token) }
      this.members.set(peer.id, member)
    }
    if (!member) return deny(socket)
    if (member.socket)
      this.drop(member.socket, 4002, 'Environment opened in another tab')
    member.socket = socket
    member.peer.online = true
    if (this.send(socket, { type: 'paired', peer: member.peer, token }))
      this.roster()
  }

  private control(message: HostRequest) {
    if (message.type === 'invite') {
      const token = secret()
      const expiresAt = Date.now() + 5 * 60_000
      this.invite = { credential: digest(token), expiresAt }
      this.send(this.host, {
        type: 'invitation',
        invite: { token, expiresAt },
      })
      return
    }
    if (message.type === 'revoke') return this.revoke()
    if (!('id' in message)) return
    const member = this.members.get(message.id)
    if (!member) return
    const { socket, peer } = member
    if (message.type === 'forget') {
      this.members.delete(peer.id)
      socket?.close(4003, 'Removed by controller')
    } else if (message.type === 'configure') {
      // Merge edits in receive order, even before the controller has seen
      // the roster from a previous change. Validate the whole edit first.
      const {
        workers = peer.workers,
        enabled = peer.enabled,
        name = peer.name,
      } = message
      if (
        !validCount(workers, peer.capacity) ||
        !validName(name) ||
        typeof enabled !== 'boolean'
      )
        return
      peer.enabled = enabled
      peer.workers = workers
      peer.name = name.trim()
      this.send(socket, { type: 'settings', peer })
    } else if (message.type === 'send') {
      if (socket && this.allowed(peer, message.command))
        this.send(socket, message.command)
      return
    } else return
    this.roster()
  }

  private allowed(peer: Environment, command: Command) {
    if (command?.type === 'stop')
      return (
        command.slot === undefined || validSlot(command.slot, peer.capacity)
      )
    return (
      command?.type === 'scan' &&
      peer.enabled &&
      validAssignment(command, peer.workers)
    )
  }

  receive(socket: Socket, text: string): boolean {
    try {
      const message = JSON.parse(text)
      if (socket === this.host) {
        this.control(message)
        return this.authenticated(socket)
      }
      const member = this.memberOf(socket)
      if (!member) {
        if (message?.type === 'hello') this.hello(socket, message)
        else deny(socket)
        return this.authenticated(socket)
      }
      if (message?.type === 'leave') {
        this.members.delete(member.peer.id)
        socket.close(4003, 'Disconnected')
        this.roster()
        return false
      }
      if (message?.type !== 'progress' && message?.type !== 'failed')
        return true
      const report = parseReport(message)
      if (!report) return this.drop(socket, 4001, 'Invalid message')
      if (!member.peer.enabled) return true
      // Only the server supplies the sender's identity. Helpers cannot
      // configure peers, request invitations or send each other commands.
      const payload = JSON.stringify({
        type: 'report',
        id: member.peer.id,
        report,
      } satisfies HostEvent)
      if (Buffer.byteLength(payload, 'utf8') > MAX_FRAME_BYTES)
        return this.drop(socket, 4001, 'Invalid message')
      this.send(this.host, payload)
      return true
    } catch {
      return this.drop(socket, 4001, 'Invalid message')
    }
  }

  leave(socket: Socket) {
    if (socket === this.host) {
      this.host = undefined
      this.revoke()
      for (const member of this.members.values())
        this.send(member.socket, { type: 'stop' })
      return
    }
    const member = this.memberOf(socket)
    if (!member) return
    member.socket = undefined
    member.peer.online = false
    this.roster()
  }
}
