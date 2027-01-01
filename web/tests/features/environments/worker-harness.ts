import { Database } from 'bun:sqlite'
import { SHPD_VERSION } from '../../../src/engine/constants'
import { ClusterLobby, ClusterRoom, PoolHub } from '../../../worker/index'
import type {
  CfWebSocket,
  DurableObjectState,
  DurableObjectStorage,
  WorkerEnv,
} from '../../../worker/types'

export const WASM_HASH = 'a'.repeat(64)
export const NATIVE_ENGINE = `native/0.25.3/${SHPD_VERSION}`
export const ORIGIN = 'https://seedseeker.nerdcoder.xyz'

/** Happy-DOM's Request strips forbidden browser headers (`origin`, `upgrade`,
 * `sec-fetch-site`). Build a server-side Request view that preserves them. */
export function makeRequest(
  url: string,
  init: {
    method?: string
    headers?: Record<string, string>
    body?: string
  } = {}
): Request {
  const entries = new Map<string, string>()
  for (const [k, v] of Object.entries(init.headers ?? {}))
    entries.set(k.toLowerCase(), v)
  const headers = {
    get: (name: string) => entries.get(name.toLowerCase()) ?? null,
    has: (name: string) => entries.has(name.toLowerCase()),
  } as Headers
  return {
    url,
    method: (init.method ?? 'GET').toUpperCase(),
    headers,
    json: async () => JSON.parse(init.body ?? 'null'),
    text: async () => init.body ?? '',
  } as unknown as Request
}

export class FakeStorage implements DurableObjectStorage {
  private db = new Database(':memory:')
  readonly sql = {
    exec: <T>(query: string, ...params: (number | string)[]) => {
      const rows = this.db.query<T, (number | string)[]>(query).all(...params)
      return { toArray: () => rows }
    },
  }
  readonly data = new Map<string, unknown>()
  alarmAt: number | null = null
  gets = 0
  puts = 0
  deletes = 0
  alarmSets = 0

  async get<T>(key: string): Promise<T | undefined> {
    this.gets++
    const value = this.data.get(key)
    return value === undefined ? undefined : (structuredClone(value) as T)
  }

  async put<T>(key: string, value: T): Promise<void> {
    this.puts++
    this.data.set(key, structuredClone(value))
  }

  async delete(key: string): Promise<boolean> {
    this.deletes++
    return this.data.delete(key)
  }

  async deleteAll(): Promise<void> {
    this.data.clear()
    this.db.close()
    this.db = new Database(':memory:')
    this.alarmAt = null
  }

  async getAlarm(): Promise<number | null> {
    return this.alarmAt
  }

  async setAlarm(time: number | Date): Promise<void> {
    this.alarmSets++
    this.alarmAt = typeof time === 'number' ? time : time.getTime()
  }

  async deleteAlarm(): Promise<void> {
    this.alarmAt = null
  }
}

export class FakeCfSocket implements CfWebSocket {
  readyState = 1
  sent: string[] = []
  closed?: { code?: number; reason?: string }
  private attachment: unknown

  send(message: string | ArrayBuffer) {
    if (this.readyState !== 1) throw new Error('closed')
    this.sent.push(
      typeof message === 'string'
        ? message
        : Buffer.from(message).toString('utf8')
    )
  }

  close(code?: number, reason?: string) {
    this.readyState = 3
    this.closed = { code, reason }
  }

  serializeAttachment(value: unknown) {
    this.attachment = structuredClone(value)
  }

  deserializeAttachment() {
    return this.attachment === undefined
      ? undefined
      : structuredClone(this.attachment)
  }

  events() {
    return this.sent.map((text) =>
      text === 'ping' || text === 'pong' ? text : JSON.parse(text)
    )
  }
}

export class FakeState implements DurableObjectState {
  readonly storage = new FakeStorage()
  readonly sockets: FakeCfSocket[] = []

  acceptWebSocket(ws: CfWebSocket) {
    this.sockets.push(ws as FakeCfSocket)
  }

  getWebSockets(): CfWebSocket[] {
    return this.sockets.filter((s) => s.readyState === 1)
  }
}

export function makeWorkerHarness() {
  const lobbyState = new FakeState()
  const lobby = new ClusterLobby(lobbyState)
  const poolState = new FakeState()
  const rooms = new Map<string, { state: FakeState; room: ClusterRoom }>()

  const toReq = (input: RequestInfo | URL, init?: RequestInit): Request =>
    typeof input === 'string' || input instanceof URL
      ? new Request(input, init)
      : input

  const env: WorkerEnv = {
    ASSETS: {
      async fetch(input) {
        const url =
          input instanceof URL
            ? input
            : new URL(typeof input === 'string' ? input : input.url)
        if (url.pathname === '/cluster-engine.json')
          return new Response(
            JSON.stringify({ wasm: WASM_HASH, native: NATIVE_ENGINE })
          )
        return new Response('asset', { status: 200 })
      },
    },
    CLUSTER_LOBBY: {
      idFromName: (name) => name,
      get: () => ({
        fetch: (input, init) => lobby.fetch(toReq(input, init)),
      }),
    },
    CLUSTER_POOL: {
      idFromName: (name) => name,
      get: () => ({
        fetch: (input, init) => pool.fetch(toReq(input, init)),
      }),
    },
    CLUSTER_ROOM: {
      idFromName: (name) => name,
      get: (id) => {
        const key = String(id)
        let entry = rooms.get(key)
        if (!entry) {
          const state = new FakeState()
          entry = { state, room: new ClusterRoom(state, env) }
          rooms.set(key, entry)
        }
        const current = entry
        return {
          fetch: (input, init) => current.room.fetch(toReq(input, init)),
        }
      },
    },
  }
  const pool = new PoolHub(poolState, env)
  return { env, lobby, lobbyState, pool, poolState, rooms }
}

export function createPoolSocketHelper(
  fetchWorker: (req: Request, env: WorkerEnv) => Promise<Response>
) {
  const original = globalThis.WebSocketPair
  let opened: FakeCfSocket[] = []
  return {
    async open(env: WorkerEnv, ip?: string) {
      globalThis.WebSocketPair = class {
        0 = new FakeCfSocket()
        1 = new FakeCfSocket()
        constructor() {
          opened.push(this[1])
        }
      } as unknown as typeof WebSocketPair
      const headers: Record<string, string> = {
        origin: ORIGIN,
        upgrade: 'websocket',
        ...(ip ? { 'cf-connecting-ip': ip } : {}),
      }
      await fetchWorker(makeRequest(`${ORIGIN}/cluster/pool`, { headers }), env)
      const ws = opened.at(-1)
      if (!ws) throw new Error('Expected socket')
      return ws
    },
    restore() {
      globalThis.WebSocketPair = original
      opened = []
    },
  }
}
