import { AppStore } from '../../shared/store/persistent'
import type { Activity } from './activity'
import { Connection, type Endpoint } from './connection'
import type {
  Environment,
  HostCredentials,
  HostEvent,
  HostRequest,
  Invitation,
  Report,
} from './protocol'
import { MAX_PEERS, parseReport, validPeer, validToken } from './protocol'

interface HostState {
  status: 'standalone' | 'connecting' | 'online' | 'reconnecting' | 'closed'
  error?: string
  peers: Environment[]
  invite?: Invitation
  local: boolean
}

export const LOCAL = 'local'

export interface Contributions {
  sessionId: number
  byId: Record<string, Activity & { active: boolean; error?: string }>
  waiting: boolean
}

export const $contributions = new AppStore<Contributions | undefined>(undefined)

/** Pairing is scoped to this host process. A single Find tab owns the socket
 * and schedules work. Search results stay in the normal results tabs. */
export class Controller extends AppStore<HostState> {
  private connection?: Connection<HostEvent>
  report?: (id: string, report: Report) => void

  constructor() {
    super({ status: 'standalone', peers: [], local: true })
  }

  connect(endpoint: Endpoint, credentials: HostCredentials) {
    this.connection?.close()
    this.setState((state) => ({
      ...state,
      status: 'connecting',
      error: undefined,
    }))
    this.connection = new Connection<HostEvent>(
      endpoint,
      credentials,
      (message) => this.receive(message),
      (error) =>
        this.setState((state) => ({
          ...state,
          status: error ? 'closed' : 'reconnecting',
          error,
          invite: undefined,
          peers: state.peers.map((peer) => ({ ...peer, online: false })),
        }))
    )
  }

  private receive(message: HostEvent): boolean {
    if (message.type === 'report') {
      const report = parseReport(message.report)
      if (
        this.state.status !== 'online' ||
        typeof message.id !== 'string' ||
        message.id.length === 0 ||
        !report
      )
        return false
      this.report?.(message.id, report)
      return true
    }
    if (message.type === 'invitation') {
      if (
        this.state.status !== 'online' ||
        (message.invite !== null &&
          (!message.invite ||
            !validToken(message.invite.token) ||
            !Number.isSafeInteger(message.invite.expiresAt) ||
            message.invite.expiresAt < 0))
      )
        return false
      this.setState((state) => ({
        ...state,
        invite: message.invite ?? undefined,
      }))
      return true
    }
    if (
      message.type !== 'roster' ||
      !Array.isArray(message.peers) ||
      message.peers.length > MAX_PEERS ||
      !message.peers.every(validPeer) ||
      new Set(message.peers.map((peer) => peer.id)).size !==
        message.peers.length
    )
      return false
    this.setState((state) => ({
      ...state,
      status: 'online',
      peers: message.peers,
    }))
    return true
  }

  send(message: HostRequest) {
    if (this.state.status === 'online') this.connection?.send(message)
  }

  configure(
    peer: Environment,
    change: Partial<Pick<Environment, 'workers' | 'enabled' | 'name'>>
  ) {
    // The roster may still be in flight from the previous edit.
    this.send({ type: 'configure', id: peer.id, ...change })
  }
}

export const controller = new Controller()
