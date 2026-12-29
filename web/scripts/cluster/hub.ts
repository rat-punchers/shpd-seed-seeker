import { createHash, randomBytes, randomUUID } from 'node:crypto'
import {
  type Command,
  type Environment,
  type Hello,
  type HelperEvent,
  type HostEvent,
  type HostRequest,
  type Report,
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
  credential: string
  socket?: Socket
}

const secret = () => randomBytes(24).toString('base64url')
const digest = (token: string) =>
  createHash('sha256').update(token).digest('hex')

function send(socket: Socket | undefined, message: HelperEvent | HostEvent) {
  // Never continue across a dropped prefix. Reconnecting starts a fresh job.
  if (socket && socket.send(JSON.stringify(message)) === 0)
    socket.close(4000, 'Connection overloaded')
}

const deny = (socket: Socket) =>
  socket.close(4003, 'Pairing expired or revoked')
const displaced = (socket: Socket) =>
  socket.close(4002, 'Controller opened in another tab or app')

/** One controller and its helpers. No query, results or credentials on disk. */
export class Hub {
  readonly hostToken = secret()
  private host?: Socket
  private generation?: string
  private members = new Map<string, Member>()
  private invite?: { credential: string; expiresAt: number }

  constructor(
    private readonly engine: string,
    private readonly nativeEngine?: string
  ) {}

  private roster() {
    send(this.host, {
      type: 'roster',
      peers: [...this.members.values()].map(({ peer }) => peer),
    })
  }

  private revoke() {
    this.invite = undefined
    send(this.host, { type: 'invitation', invite: null })
  }

  private findMember(token: string) {
    const key = digest(token)
    return [...this.members.values()].find((m) => m.credential === key)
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
          digest(message.token) !== this.generation
        )
          return displaced(socket)
      } else {
        if (
          message.token !== this.hostToken ||
          !validToken(message.generation) ||
          message.generation === this.hostToken
        )
          return deny(socket)
        this.generation = digest(message.generation)
      }
      if (this.host) {
        const previous = this.host
        this.leave(previous)
        displaced(previous)
      }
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
        this.invite.credential !== digest(token) ||
        !this.host ||
        !device ||
        !validCount(device.capacity) ||
        !validName(device.name) ||
        !['browser', 'headless', 'native'].includes(device.kind) ||
        this.members.size >= 16
      )
        return deny(socket)
      this.revoke()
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
      member = { peer, credential: digest(token) }
      this.members.set(peer.id, member)
    }
    if (!member) return deny(socket)
    if (member.socket) {
      const previous = member.socket
      this.leave(previous)
      previous.close(4002, 'Environment opened in another tab')
    }
    member.socket = socket
    member.peer.online = true
    send(socket, { type: 'paired', peer: member.peer, token })
    this.roster()
  }

  private control(message: HostRequest) {
    if (message.type === 'invite') {
      const token = secret()
      const expiresAt = Date.now() + 5 * 60_000
      this.invite = { credential: digest(token), expiresAt }
      send(this.host, { type: 'invitation', invite: { token, expiresAt } })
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
      send(socket, { type: 'settings', peer })
    } else if (message.type === 'send') {
      if (socket && this.allowed(peer, message.command))
        send(socket, message.command)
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

  receive(socket: Socket, text: string) {
    try {
      const message = JSON.parse(text)
      if (socket === this.host) return this.control(message)
      const member = [...this.members.values()].find((m) => m.socket === socket)
      if (!member) {
        if (message?.type === 'hello') return this.hello(socket, message)
        return deny(socket)
      }
      if (message?.type === 'leave') {
        this.members.delete(member.peer.id)
        socket.close(4003, 'Disconnected')
        this.roster()
        return
      }
      // Only the server supplies the sender's identity. Helpers cannot
      // configure peers, request invitations or send each other commands.
      const report = message as Report
      if (
        member.peer.enabled &&
        (report?.type === 'progress' || report?.type === 'failed')
      )
        send(this.host, { type: 'report', id: member.peer.id, report })
    } catch {
      socket.close(4001, 'Invalid message')
    }
  }

  leave(socket: Socket) {
    if (socket === this.host) {
      this.host = undefined
      this.revoke()
      for (const member of this.members.values())
        send(member.socket, { type: 'stop' })
      return
    }
    for (const member of this.members.values()) {
      if (member.socket !== socket) continue
      member.socket = undefined
      member.peer.online = false
      this.roster()
      return
    }
  }
}
