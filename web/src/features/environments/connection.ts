import { parseFrame, plainError } from './client-frames'
import {
  type Credentials,
  type Hello,
  type HelperEvent,
  type HostEvent,
  type HostRequest,
  type Report,
  socketPath,
  TIMEOUT_MS,
  VERSION,
  validToken,
} from './protocol'

export interface Endpoint {
  origin: string
  engine: string
  room?: string
  privateHost?: boolean
}

const MAX_CLOUD_FAILURES = 6
const HEALTHY_SESSION_MS = 15_000

/** An ordered stream bound to one socket. Never replay a report or command
 * across connections. A disconnect invalidates every outstanding assignment. */
export class Connection<Event extends HostEvent | HelperEvent> {
  private socket?: WebSocket
  private timer?: ReturnType<typeof setTimeout>
  private pingTimer?: ReturnType<typeof setInterval>
  private delay = 500
  private leaving = false
  private socketOpened = false
  private openedAt = 0
  private unopenedFailures = 0

  constructor(
    private readonly endpoint: Endpoint,
    private credentials: Credentials,
    private readonly receive: (message: Event) => boolean,
    private readonly disconnected: (reason?: string) => void
  ) {
    this.connect()
  }

  send(message: HostRequest | Report | { type: 'leave' }) {
    const socket = this.socket
    if (socket?.readyState !== WebSocket.OPEN) return
    if (socket.bufferedAmount > 2 * 1024 * 1024) {
      this.lost(socket)
      return
    }
    try {
      socket.send(JSON.stringify(message))
    } catch {
      this.lost(socket)
    }
  }

  leave(timeoutMs = 2_000) {
    if (this.leaving) return
    this.leaving = true
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.send({ type: 'leave' })
      this.close()
      return
    }
    if (this.credentials.role !== 'resume') {
      this.close()
      return
    }
    clearTimeout(this.timer)
    if (!this.socket || this.socket.readyState !== WebSocket.CONNECTING)
      this.connect()
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.close(), timeoutMs)
  }

  close() {
    clearTimeout(this.timer)
    clearInterval(this.pingTimer)
    this.pingTimer = undefined
    const previous = this.socket
    this.socket = undefined
    previous?.close()
  }

  private lost(socket: WebSocket, reason?: string) {
    if (socket !== this.socket) return
    const unopened = !this.socketOpened
    this.close()
    if (this.leaving) return
    if (!reason && this.endpoint.privateHost && unopened) {
      reason =
        'Could not reach the cluster. Check the SSH tunnel or Tailscale Serve address and allow local network access.'
    }
    if (!reason && this.endpoint.room && unopened) {
      this.unopenedFailures += 1
      if (this.unopenedFailures >= MAX_CLOUD_FAILURES)
        reason = 'Room unavailable'
    }
    if (!reason) {
      if (this.socketOpened && Date.now() - this.openedAt >= HEALTHY_SESSION_MS)
        this.delay = 500
      const jitter = Math.round(this.delay * (0.5 + Math.random()))
      this.timer = setTimeout(() => this.connect(), jitter)
      this.delay = Math.min(10_000, this.delay * 2)
    }
    this.disconnected(reason)
  }

  private connect() {
    const { engine, origin, room } = this.endpoint
    const url = new URL(socketPath(room), origin)
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
    let socket: WebSocket
    try {
      socket = new WebSocket(url)
    } catch {
      queueMicrotask(() =>
        this.disconnected(
          'This browser blocked the cluster connection. Check the address and local network permissions.'
        )
      )
      return
    }
    this.socket = socket
    this.socketOpened = false
    const arm = () => {
      clearTimeout(this.timer)
      this.timer = setTimeout(() => this.lost(socket), TIMEOUT_MS)
    }
    arm()
    socket.onopen = () => {
      if (socket !== this.socket) return
      this.socketOpened = true
      this.openedAt = Date.now()
      this.unopenedFailures = 0
      // Switch before sending. The host may accept a claim even if the
      // socket drops before we see the first roster.
      const credentials = this.credentials
      if ('generation' in credentials)
        this.credentials = {
          role: 'host',
          token: credentials.generation,
          resume: true,
        }
      try {
        socket.send(
          JSON.stringify({
            type: 'hello',
            version: VERSION,
            engine,
            ...credentials,
          } satisfies Hello)
        )
        // Cloud rooms use Cloudflare WebSocket auto-response for client pings
        // so idle sockets cost 0 DO wakeups and 0 alarms.
        if (room) {
          clearInterval(this.pingTimer)
          this.pingTimer = setInterval(() => {
            if (
              socket === this.socket &&
              socket.readyState === WebSocket.OPEN
            ) {
              try {
                socket.send('ping')
              } catch {
                this.lost(socket)
              }
            }
          }, 12_000)
        }
      } catch {
        this.lost(socket)
      }
    }
    socket.onmessage = ({ data }) => {
      if (socket !== this.socket) return
      if (!this.leaving) arm()
      if (data === 'pong') return
      if (data === 'ping') {
        try {
          socket.send('pong')
        } catch {
          this.lost(socket)
        }
        return
      }
      const event = parseFrame(data) as Event | undefined
      if (!event) return this.lost(socket, 'Invalid cluster response')
      if (event.type === 'paired') {
        if (this.credentials.role === 'host' || !validToken(event.token))
          return this.lost(socket, 'Invalid cluster response')
        this.credentials = {
          role: 'resume',
          token: event.token,
          proof: this.credentials.proof,
        }
      }
      if (this.leaving) {
        if (event.type === 'paired') this.send({ type: 'leave' })
        this.close()
        return
      }
      if (Date.now() - this.openedAt >= HEALTHY_SESSION_MS) this.delay = 500
      if (this.receive(event) === false)
        this.lost(socket, 'Invalid cluster response')
    }
    socket.onclose = ({ code, reason }) => {
      const permanent = code >= 4001 && code <= 4004
      this.lost(
        socket,
        permanent ? plainError(reason, 'Connection refused') : undefined
      )
    }
  }
}
