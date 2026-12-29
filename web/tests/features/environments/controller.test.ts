import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import { Hub, type Socket } from '../../../scripts/cluster/hub'
import { CONFIG } from '../../../src/config'
import { controller } from '../../../src/features/environments/controller'
import { openCluster } from '../../../src/features/environments/entry'
import {
  type Hello,
  validToken,
} from '../../../src/features/environments/protocol'

const original = { WebSocket: globalThis.WebSocket, state: controller.state }
const marker = document.createElement('meta')
marker.name = 'seed-cluster'
marker.content = 'web'
const hostKey = `${CONFIG.storagePrefix}cluster-host`
const controllerKey = `${CONFIG.storagePrefix}cluster-controller`
let hub: Hub

// Connect the real browser client to the Hub, controlling when a socket drops.
class BrowserSocket {
  static readonly OPEN = 1
  readonly readyState = BrowserSocket.OPEN
  static current: BrowserSocket
  static opened?: (socket: BrowserSocket) => void
  onopen?: () => void
  onmessage?: (message: { data: string }) => void
  onclose?: (event: { code: number; reason: string }) => void
  hello?: Hello
  server: Socket = {
    send: (data) => {
      this.onmessage?.({ data })
      return data.length
    },
    close: (code, reason) => this.onclose?.({ code, reason }),
  }

  constructor(readonly url: URL) {
    BrowserSocket.current = this
    BrowserSocket.opened?.(this)
    BrowserSocket.opened = undefined
  }

  send(text: string) {
    this.hello = JSON.parse(text)
    hub.receive(this.server, text)
  }

  close() {
    hub.leave(this.server)
  }

  drop(code = 1006) {
    this.close()
    this.onclose?.({ code, reason: '' })
  }

  retry() {
    this.drop()
    return new Promise<BrowserSocket>((resolve) => {
      BrowserSocket.opened = resolve
    })
  }
}

function open(link = true) {
  const url = new URL('http://localhost/')
  if (link) url.hash = `host=${hub.hostToken}`
  openCluster(url)
  expect(url.hash).toBe('')
  return BrowserSocket.current
}

function replace() {
  const closed: number[] = []
  const native = { send: () => 1, close: (code: number) => closed.push(code) }
  hub.receive(
    native,
    JSON.stringify({
      type: 'hello',
      version: 1,
      engine: 'native',
      role: 'host',
      token: hub.hostToken,
      generation: 'b'.repeat(32),
    })
  )
  return { native, closed }
}

beforeEach(() => {
  hub = new Hub('web', 'native')
  spyOn(history, 'replaceState').mockImplementation(() => {})
  Object.assign(globalThis, { WebSocket: BrowserSocket })
  document.head.append(marker)
})

afterEach(() => {
  BrowserSocket.current?.drop(4003)
  controller.set(original.state)
  sessionStorage.removeItem(hostKey)
  sessionStorage.removeItem(controllerKey)
  marker.remove()
  spyOn(history, 'replaceState').mockRestore()
  Object.assign(globalThis, { WebSocket: original.WebSocket })
})

it('preserves consecutive edits made against the same old roster', () => {
  open().onopen?.()
  controller.send({ type: 'invite' })
  const helper = { send: () => 1, close: () => {} }
  hub.receive(
    helper,
    JSON.stringify({
      type: 'hello',
      role: 'join',
      version: 1,
      engine: 'web',
      token: controller.state.invite?.token,
      device: { kind: 'browser', name: 'Desk', capacity: 2 },
    })
  )
  const stale = controller.state.peers[0]
  if (!stale) throw new Error('Expected the helper to join')
  controller.configure(stale, { enabled: false })
  controller.configure(stale, { workers: 1 })
  controller.configure(stale, { name: 'Laptop' })
  expect(controller.state.peers).toEqual([
    { ...stale, enabled: false, workers: 1, name: 'Laptop' },
  ])
})

it('cannot evict a replacement when an offline controller retries', async () => {
  const first = open()
  first.onopen?.()
  expect(controller.state.status).toBe('online')
  const reconnect = first.retry()
  const { closed } = replace()
  const retry = await reconnect
  expect(retry).not.toBe(first)
  retry.onopen?.()
  expect(closed).toEqual([])
  expect(controller.state.status).toBe('closed')
  expect(controller.state.error).toContain('another tab')
  expect(sessionStorage.getItem(controllerKey)).toBeNull()
  open().onopen?.()
  expect(closed).toEqual([4002])
  expect(controller.state.status).toBe('online')
})

it('resumes before the first roster and on refresh without storing the private link', async () => {
  const first = open()
  first.onmessage = undefined
  first.onopen?.()
  expect(controller.state.status).toBe('connecting')
  const token = sessionStorage.getItem(controllerKey) ?? ''
  expect(validToken(token)).toBe(true)
  expect(token).not.toBe(hub.hostToken)
  expect(first.hello).toMatchObject({ token: hub.hostToken, generation: token })
  expect(sessionStorage.getItem(hostKey)).toBeNull()
  expect(localStorage.getItem(controllerKey)).toBeNull()
  const retry = await first.retry()
  retry.onopen?.()
  expect(retry.hello).toEqual({
    type: 'hello',
    role: 'host',
    engine: 'web',
    version: 1,
    token,
    resume: true,
  })
  expect(controller.state.status).toBe('online')
  const refresh = open(false)
  refresh.onopen?.()
  expect(refresh.hello).toEqual(retry.hello)
  expect(refresh.url.href).toBe('ws://localhost/cluster/socket')
  expect(controller.state.status).toBe('online')
  expect(JSON.stringify(controller.state)).not.toContain(token)
})

it('rejects a stale refresh even after the replacement disconnects', () => {
  const first = open()
  first.onopen?.()
  first.drop()
  const { native } = replace()
  hub.leave(native)
  open(false).onopen?.()
  expect(controller.state.status).toBe('closed')
  expect(sessionStorage.getItem(controllerKey)).toBeNull()
  const closed: number[] = []
  hub.receive(
    { send: () => 1, close: (code) => closed.push(code) },
    JSON.stringify({
      type: 'hello',
      version: 1,
      engine: 'native',
      role: 'host',
      token: 'b'.repeat(32),
      resume: true,
    })
  )
  expect(closed).toEqual([])
})

it('discards credentials from older tabs instead of replaying a takeover', () => {
  sessionStorage.setItem(hostKey, hub.hostToken)
  const previous = BrowserSocket.current
  expect(open(false)).toBe(previous)
  expect(sessionStorage.getItem(hostKey)).toBeNull()
  expect(controller.state.status).toBe('closed')
})
