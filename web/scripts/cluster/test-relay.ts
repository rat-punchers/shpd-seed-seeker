// Loopback relay for native-host browser tests. Use the actual production hub
// for controller authentication, room updates, and forwarding helper work.
import { serve } from 'bun'
import { SHPD_VERSION } from '../../src/engine/constants'
import { workspaceVersion } from './assets'
import { Hub } from './hub'

const room = 'a'.repeat(24)
const hub = new Hub(
  'test',
  `native/${workspaceVersion()}/${SHPD_VERSION}`,
  undefined,
  false
)
const relay = serve<{ pool: boolean }>({
  hostname: '127.0.0.1',
  port: 0,
  fetch(request, server) {
    const url = new URL(request.url)
    if (
      url.pathname === '/cluster/rooms' &&
      request.method === 'POST' &&
      request.headers.get('origin') === url.origin
    )
      return Response.json({ room, token: hub.hostToken, engine: 'test' })
    if (url.pathname === '/cluster/lobby') {
      const listing = hub.lobbyListing()
      return Response.json({ searches: listing ? [{ ...listing, room }] : [] })
    }
    if (url.pathname === '/cluster/pool/status')
      return Response.json({ volunteers: 2, searches: 1 })
    const pool = url.pathname === '/cluster/pool'
    if (
      (pool || url.searchParams.get('room') === room) &&
      server.upgrade(request, { data: { pool } })
    )
      return
    return new Response(null, { status: 404 })
  },
  websocket: {
    message(socket, message) {
      const text = String(message)
      if (text === 'ping') {
        socket.send('pong')
        return
      }
      if (!socket.data.pool) {
        hub.receive(socket, text)
        return
      }
      if (JSON.parse(text).type === 'volunteer') {
        socket.send(
          JSON.stringify({ type: 'welcome', volunteers: 2, searches: 1 })
        )
        socket.send(
          JSON.stringify({
            type: 'work',
            jobId: 'test',
            leaseId: 1,
            startSeed: 0,
            endSeedExclusive: 16,
            queryJson: JSON.stringify({
              max_depth: 1,
              requirements: [{ kind: 'ring' }],
            }),
          })
        )
      }
    },
    close(socket) {
      hub.leave(socket)
    },
  },
})
console.log(relay.url.origin)
