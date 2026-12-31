import { afterEach, beforeEach, expect, it } from 'bun:test'
import { Controller } from '../../../src/features/environments/controller'
import {
  Helper,
  type HelperStatus,
} from '../../../src/features/environments/helper'
import {
  type Environment,
  type Hello,
  MAX_FRAME_BYTES,
} from '../../../src/features/environments/protocol'

const token = 'a'.repeat(32)
const peer: Environment = {
  id: 'phone',
  name: 'Phone',
  kind: 'browser',
  capacity: 1,
  workers: 1,
  online: true,
  enabled: true,
}
const scan = {
  type: 'scan',
  slot: 0,
  job: -1,
  range: { startSeed: 0, endSeedExclusive: 32 },
  queryJson: '{"requirements":[{"kind":"ring"}]}',
}

class Socket {
  static OPEN = 1
  static current: Socket
  readyState = Socket.OPEN
  onopen?: () => void
  onmessage?: (message: { data: string }) => void
  sent: string[] = []

  constructor(readonly url: URL) {
    Socket.current = this
  }

  send(text: string) {
    this.sent.push(text)
  }

  receive(event: unknown) {
    this.onmessage?.({ data: JSON.stringify(event) })
  }

  close() {
    this.readyState = 3
  }
}

const original = globalThis.WebSocket
let status: HelperStatus
let helper: Helper
let started: number
let terminated: number

beforeEach(() => {
  Object.assign(globalThis, { WebSocket: Socket })
  started = 0
  terminated = 0
  helper = new Helper(
    { origin: 'https://host.example', engine: 'engine' },
    { role: 'resume', token, capacity: 1 },
    () => {
      started++
      return {
        postMessage() {},
        terminate() {
          terminated++
        },
      } as unknown as Worker
    },
    (value) => {
      status = value
    }
  )
  Socket.current.onopen?.()
})

afterEach(() => {
  helper.close()
  Object.assign(globalThis, { WebSocket: original })
})

it('reconnects with the grant, then stops on a larger advertised capacity', () => {
  const socket = Socket.current
  expect(socket.url.href).toBe('wss://host.example/cluster/socket')
  const hello = JSON.parse(socket.sent[0] ?? '{}') as Hello
  expect(hello).toEqual({
    type: 'hello',
    version: 1,
    role: 'resume',
    token,
    engine: 'engine',
  })
  socket.receive({ type: 'paired', peer, token })
  socket.receive(scan)
  expect(started).toBe(1)
  expect(status.active).toBe(1)
  socket.receive({
    type: 'settings',
    peer: { ...peer, workers: 2, capacity: 2 },
  })
  expect(terminated).toBe(1)
  expect(status.error).toBe('Invalid cluster response')
  expect(socket.readyState).toBe(3)
})

it.each([
  { type: 'paired', peer: { ...peer, capacity: 2 }, token },
  { type: 'settings', peer },
  scan,
  null,
])(
  'rejects invalid enrollment frames without starting workers (%#)',
  (frame) => {
    Socket.current.receive(frame)
    expect(started).toBe(0)
    expect(status.error).toBe('Invalid cluster response')
  }
)

it('drops late commands after leaving and rejects work while disabled', () => {
  const socket = Socket.current
  socket.receive({ type: 'paired', token, peer })
  socket.receive(scan)
  socket.receive({ type: 'settings', peer: { ...peer, enabled: false } })
  expect(terminated).toBe(1)
  expect(status.active).toBe(0)
  socket.receive(scan)
  expect(status.error).toBe('Invalid cluster response')
  socket.receive({ type: 'paired', token, peer })
  socket.receive(scan)
  expect(started).toBe(1)
})

it('closes malformed cluster frames and rosters before accepting reports', () => {
  const host = new Controller()
  for (const event of [
    null,
    { type: 'roster', peers: [peer], padding: 'é'.repeat(MAX_FRAME_BYTES / 2) },
    {
      type: 'roster',
      peers: Array.from({ length: 257 }, (_, i) => ({
        ...peer,
        id: String(i),
      })),
    },
    { type: 'report', id: 'bad/id', report: { type: 'failed', job: -1 } },
  ]) {
    host.connect(
      { origin: 'https://example.test', engine: 'e' },
      { role: 'host', token, resume: true }
    )
    Socket.current.receive({ type: 'roster', peers: [peer] })
    Socket.current.receive(event)
    expect(host.state.status).toBe('closed')
  }
  host.disconnect()
})
