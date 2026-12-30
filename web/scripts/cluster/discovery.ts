import { createSocket, type Socket } from 'node:dgram'
import { VERSION } from '../../src/features/environments/protocol'
import { privateAddress } from './address'

export const DISCOVERY_PORT = 46003
const ANNOUNCE_INTERVAL_MS = 2_000

export interface BeaconInfo {
  name: string
  engine: string
  nativeEngine?: string
  port: number
  isOnline(): boolean
  onlinePeers(): number
}

/** Best-effort UDP LAN discovery responder and periodic broadcaster. */
export function startBeacon(bindHost: string, info: BeaconInfo) {
  let socket: Socket | undefined
  let timer: ReturnType<typeof setInterval> | undefined
  const announce = () =>
    JSON.stringify({
      type: 'announce',
      version: VERSION,
      name: info.name,
      engine: info.engine,
      ...(info.nativeEngine ? { nativeEngine: info.nativeEngine } : {}),
      port: info.port,
      peers: info.onlinePeers(),
    })

  try {
    const udp = createSocket({ type: 'udp4', reuseAddr: true })
    socket = udp
    udp.on('error', () => {
      // Port may already be in use or UDP restricted; HTTP /cluster/info still works.
      stop()
    })
    udp.on('message', (msg, rinfo) => {
      if (!info.isOnline() || !privateAddress(rinfo.address)) return
      try {
        const parsed = JSON.parse(msg.toString('utf8'))
        if (parsed?.type === 'discover' && parsed?.version === VERSION) {
          udp.send(announce(), rinfo.port, rinfo.address)
        }
      } catch {
        // Ignore malformed packets.
      }
    })
    udp.bind(DISCOVERY_PORT, bindHost, () => {
      try {
        udp.setBroadcast(true)
      } catch {
        // Broadcast optional; unicast probe replies still work.
      }
      const sendBroadcast = () => {
        if (!info.isOnline()) return
        try {
          udp.send(announce(), DISCOVERY_PORT, '255.255.255.255')
        } catch {
          // Ignore transient network errors.
        }
      }
      timer = setInterval(sendBroadcast, ANNOUNCE_INTERVAL_MS)
      timer.unref?.()
    })
  } catch {
    stop()
  }

  function stop() {
    if (timer) {
      clearInterval(timer)
      timer = undefined
    }
    if (socket) {
      const current = socket
      socket = undefined
      try {
        current.close()
      } catch {
        // Already closed.
      }
    }
  }

  return { stop }
}
