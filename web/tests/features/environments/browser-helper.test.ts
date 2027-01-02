import { afterEach, beforeEach, expect, it } from 'bun:test'
import {
  startBrowserHelper,
  stopBrowserHelper,
} from '../../../src/features/environments/browser-helper'
import { $browserHelper } from '../../../src/features/environments/helping'

class FakeSocket {
  static OPEN = 1
  static all: FakeSocket[] = []
  readyState = 1
  bufferedAmount = 0
  sent: { type: string; token?: string }[] = []
  onopen?: () => void
  onmessage?: (event: { data: string }) => void
  onclose?: (event: { code: number; reason: string }) => void
  constructor(readonly url: URL) {
    FakeSocket.all.push(this)
  }
  send(data: string) {
    this.sent.push(JSON.parse(data))
  }
  close() {}
}

const original = globalThis.WebSocket
const socket = () => FakeSocket.all.at(-1) as FakeSocket
const device = { name: 'Laptop', capacity: 2 }
const box = {
  endpoint: {
    origin: 'https://box.example.ts.net',
    engine: 'native',
    privateHost: true,
  },
}

beforeEach(() => {
  FakeSocket.all = []
  Object.assign(globalThis, { WebSocket: FakeSocket })
})
afterEach(() => {
  stopBrowserHelper()
  Object.assign(globalThis, { WebSocket: original })
})

it('keeps the address after a refusal and leaves the host when stopped', () => {
  startBrowserHelper(box, device)
  expect(socket().url.href).toBe('wss://box.example.ts.net/cluster/socket')
  socket().onopen?.()
  expect(socket().sent[0]?.type).toBe('hello')
  socket().onclose?.({ code: 4001, reason: 'Update Seed Seeker' })
  expect($browserHelper.state?.origin).toBe('https://box.example.ts.net')
  expect($browserHelper.state?.status.error).toBe('Update Seed Seeker')

  startBrowserHelper(box, device)
  socket().onopen?.()
  stopBrowserHelper()
  expect(socket().sent.at(-1)?.type).toBe('leave')
  expect($browserHelper.state).toBeUndefined()
})

it('joins a room with its invitation, and a new target replaces the last', () => {
  startBrowserHelper(box, device)
  const first = socket()
  first.onopen?.()
  const token = 'b'.repeat(32)
  const room = 'w'.repeat(24)
  startBrowserHelper(
    {
      endpoint: { origin: 'https://example.org', engine: 'wasm', room },
      invitation: token,
    },
    device
  )
  socket().onopen?.()
  expect(first.sent.at(-1)?.type).toBe('leave')
  expect(socket().url.search).toBe(`?room=${room}`)
  expect(socket().sent[0]?.token).toBe(token)
  expect(JSON.stringify($browserHelper.state)).not.toContain(token)
})
