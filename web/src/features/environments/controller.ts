import { isNativeHost } from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import type { Activity } from './activity'
import { Connection, type Endpoint } from './connection'
import type {
  CommunityState,
  Environment,
  HostCredentials,
  HostEvent,
  HostRequest,
  Report,
} from './protocol'
import {
  parseReport,
  validPeer,
  validPeerId,
  validTitle,
  validToken,
} from './protocol'

export interface HostState {
  status: 'standalone' | 'connecting' | 'online' | 'reconnecting' | 'closed'
  error?: string
  peers: Environment[]
  community?: CommunityState
  room?: string
  cloud?: boolean
  nativeOrigin?: string
  nativeInviteLink?: string
  local: boolean
}

/** Listed in Community, so anyone may help. A short reconnect keeps it. */
export const isPublicRoom = ({ cloud, status, community }: HostState) =>
  Boolean(cloud && community?.listed) &&
  (status === 'online' || status === 'reconnecting')

/** A solo search opts in with Community boost, a room by being listed. */
export const canUsePool = () =>
  controller.state.status === 'standalone' || isPublicRoom(controller.state)

export const LOCAL = 'local'

export interface Contributions {
  sessionId: number
  byId: Record<string, Activity & { active: boolean; error?: string }>
  waiting: boolean
}

export const $contributions = new AppStore<Contributions | undefined>(undefined)

/** Pairing is scoped to this host process or cloud room. A single Find tab
 * owns the socket and schedules work. Search results stay in the normal tabs. */
export class Controller extends AppStore<HostState> {
  private connection?: Connection<HostEvent>
  report?: (id: string, report: Report) => void
  nativeSend?: (message: HostRequest) => void

  constructor() {
    super({ status: 'standalone', peers: [], local: true })
  }

  connect(
    endpoint: Endpoint,
    credentials: HostCredentials,
    options?: { cloud?: boolean }
  ) {
    this.connection?.close()
    this.setState((state) => ({
      ...state,
      status: 'connecting',
      error: undefined,
      community: undefined,
      room: endpoint.room,
      cloud: Boolean(options?.cloud),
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
          peers: state.peers.map((peer) => ({ ...peer, online: false })),
        }))
    )
  }

  disconnect() {
    this.connection?.close()
    this.connection = undefined
    this.set({ status: 'standalone', peers: [], local: true })
  }

  private receive(message: HostEvent): boolean {
    if (message.type === 'report') {
      if (
        this.state.status !== 'online' ||
        !validPeerId(message.id) ||
        message.id === LOCAL
      )
        return false
      const report = parseReport(message.report)
      if (!report) return false
      this.report?.(message.id, report)
      return true
    }
    if (message.type === 'community') {
      if (
        this.state.status !== 'online' ||
        (message.invite !== null &&
          (!message.invite || !validToken(message.invite.token))) ||
        typeof message.listed !== 'boolean' ||
        (message.title !== '' && !validTitle(message.title))
      )
        return false
      this.setState((state) => ({
        ...state,
        community: {
          invite: message.invite,
          listed: message.listed,
          title: message.title,
        },
      }))
      return true
    }
    if (
      message.type !== 'roster' ||
      !Array.isArray(message.peers) ||
      message.peers.length > 256 ||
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
    if (isNativeHost()) {
      this.nativeSend?.(message)
      return
    }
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
