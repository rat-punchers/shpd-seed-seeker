import { afterEach, beforeEach, expect, it, spyOn } from 'bun:test'
import {
  $poolBoostStatus,
  PoolBoostClient,
} from '../../../src/features/environments/pool-boost'
import * as pow from '../../../src/features/environments/pool-pow'
import {
  $poolVolunteer,
  poolVolunteer,
} from '../../../src/features/environments/pool-volunteer'

class Socket extends EventTarget {
  static OPEN = 1
  static latest: Socket
  readyState = 1
  bufferedAmount = 0
  sent: string[] = []
  constructor() {
    super()
    Socket.latest = this
  }
  send(text: string) {
    this.sent.push(text)
  }
  close() {
    this.readyState = 3
  }
}

const limit = 2 * 1024 * 1024
const original = { WebSocket: globalThis.WebSocket, fetch: globalThis.fetch }
const savedVolunteer = $poolVolunteer.state
const savedBoost = $poolBoostStatus.state
const origin = 'https://example.test'
const dom = (window as unknown as { happyDOM: { setURL(url: string): void } })
  .happyDOM
const query = '{"requirements":[{"kind":"ring"}]}'
let client: PoolBoostClient | undefined
let restore: () => void
let ping: (() => void) | undefined

beforeEach(() => {
  const oldUrl = location.href
  dom.setURL(origin)
  Object.assign(globalThis, {
    WebSocket: Socket,
    fetch: async () => Response.json({ challenge: 'abc', bits: 1 }),
  })
  const solve = spyOn(pow, 'solvePow').mockResolvedValue('nonce')
  const interval = spyOn(globalThis, 'setInterval').mockImplementation(((
    fn: () => void
  ) => {
    ping = fn
    return 1
  }) as unknown as typeof setInterval)
  restore = () => {
    dom.setURL(oldUrl)
    interval.mockRestore()
    solve.mockRestore()
  }
})
afterEach(() => {
  client?.stop()
  client = undefined
  poolVolunteer.stop()
  $poolVolunteer.set(savedVolunteer)
  $poolBoostStatus.set(savedBoost)
  restore()
  ping = undefined
  Object.assign(globalThis, original)
})

for (const role of ['volunteer', 'boost']) {
  const connect = async () => {
    if (role === 'volunteer') poolVolunteer.start()
    else {
      client = new PoolBoostClient(1, 1, query, 0, 1e-9, () => {}, origin)
      await Bun.sleep(0)
    }
    return Socket.latest
  }
  const checkFailure = (socket: Socket) => {
    expect(socket.readyState).toBe(3)
    if (role === 'volunteer')
      expect($poolVolunteer.state).toMatchObject({
        active: false,
        status: 'error',
      })
    else expect($poolBoostStatus.state.phase).toBe('error')
  }
  it(`stops an overloaded ${role} before sending the handshake`, async () => {
    const socket = await connect()
    socket.bufferedAmount = limit + 1
    socket.dispatchEvent(new Event('open'))
    expect(socket.sent).toEqual([])
    expect(ping).toBeUndefined()
    checkFailure(socket)
  })

  it(`guards raw ${role} pings above 2 MiB`, async () => {
    const socket = await connect()
    socket.bufferedAmount = limit
    socket.dispatchEvent(new Event('open'))
    ping?.()
    expect(socket.sent).toHaveLength(2)
    expect(socket.sent[1]).toBe('ping')
    socket.bufferedAmount++
    ping?.()
    expect(socket.sent).toHaveLength(2)
    checkFailure(socket)
  })
}
