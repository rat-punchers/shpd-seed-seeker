export interface CfWebSocket {
  accept?(): void
  send(message: string | ArrayBuffer): void
  close(code?: number, reason?: string): void
  serializeAttachment(value: unknown): void
  deserializeAttachment(): unknown
  readonly readyState: number
}

export interface CfWebSocketPair {
  0: CfWebSocket
  1: CfWebSocket
}

export interface SqlStorage {
  exec<T>(query: string, ...params: (number | string)[]): { toArray(): T[] }
}

export interface DurableObjectStorage {
  readonly sql: SqlStorage
  get<T>(key: string): Promise<T | undefined>
  put<T>(key: string, value: T): Promise<void>
  delete(key: string): Promise<boolean>
  deleteAll(): Promise<void>
  getAlarm(): Promise<number | null>
  setAlarm(scheduledTime: number | Date): Promise<void>
  deleteAlarm(): Promise<void>
}

export interface DurableObjectState {
  readonly storage: DurableObjectStorage
  acceptWebSocket(ws: CfWebSocket, tags?: string[]): void
  getWebSockets(tag?: string): CfWebSocket[]
  setWebSocketAutoResponse?(pair: unknown): void
  waitUntil?(promise: Promise<unknown>): void
}

export interface DurableObjectStub {
  fetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response>
}

export interface DurableObjectNamespace {
  idFromName(name: string): unknown
  get(id: unknown): DurableObjectStub
}

export interface AssetsFetcher {
  fetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response>
}

export interface WorkerEnv {
  ASSETS: AssetsFetcher
  CLUSTER_ROOM: DurableObjectNamespace
  CLUSTER_LOBBY: DurableObjectNamespace
  CLUSTER_POOL?: DurableObjectNamespace
  POW_SECRET?: string
}

export interface ClusterEngineManifest {
  wasm: string
  native: string
}

export interface SocketAttachment {
  connId: string
  kind: 'pending' | 'host' | 'member'
  id?: string
  connectedAt: number
  lastSeen?: number
  failedAt?: number
}

declare global {
  var WebSocketPair: (new () => CfWebSocketPair) | undefined
  var WebSocketRequestResponsePair:
    | (new (
        request: string,
        response: string
      ) => unknown)
    | undefined
}

export function enablePingAutoResponse(ctx: DurableObjectState) {
  const Pair = globalThis.WebSocketRequestResponsePair
  if (Pair && ctx.setWebSocketAutoResponse)
    ctx.setWebSocketAutoResponse(new Pair('ping', 'pong'))
}

export function upgradeResponse(client: CfWebSocket): Response {
  return new Response(null, {
    status: 101,
    webSocket: client,
  } as ResponseInit)
}

export function safeClose(ws: CfWebSocket, code: number, reason: string) {
  try {
    ws.close(code, reason)
  } catch {
    // Socket is already closing or closed.
  }
}

export function safeSerializeAttachment(ws: CfWebSocket, value: unknown) {
  try {
    ws.serializeAttachment(value)
    return true
  } catch {
    return false
  }
}

export function safeSend(ws: CfWebSocket, message: string): boolean {
  try {
    ws.send(message)
    return true
  } catch {
    return false
  }
}

export function jsonResponse(
  body: unknown,
  status = 200,
  extraHeaders?: Record<string, string>
): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json;charset=utf-8',
      'Cache-Control': 'no-store',
      'Referrer-Policy': 'no-referrer',
      'X-Content-Type-Options': 'nosniff',
      ...extraHeaders,
    },
  })
}
