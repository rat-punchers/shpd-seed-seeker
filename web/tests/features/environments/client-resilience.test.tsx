import { afterEach, beforeEach, describe, expect, it, spyOn } from 'bun:test'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { Connection } from '../../../src/features/environments/connection'
import { controller } from '../../../src/features/environments/controller'
import { PoolVolunteerCard } from '../../../src/features/environments/PoolVolunteerCard'
import { useCommunity } from '../../../src/features/environments/use-community'
import { RunControls } from '../../../src/features/find/RunControls'
import { defaultQueryState } from '../../../src/features/query/limits'

class ClosingSocket {
  static readonly OPEN = 1
  static readonly CONNECTING = 0
  static instances: ClosingSocket[] = []
  readyState = ClosingSocket.CONNECTING
  onopen?: () => void
  onmessage?: (ev: { data: string }) => void
  onclose?: (ev: { code: number; reason: string }) => void

  constructor(readonly url: URL) {
    ClosingSocket.instances.push(this)
  }

  send() {}
  close() {
    this.readyState = 3
  }
}

const savedSocket = globalThis.WebSocket
const savedFetch = globalThis.fetch
const savedController = controller.state
let root: Root | undefined
let container: HTMLDivElement

beforeEach(() => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  ClosingSocket.instances = []
  container = document.createElement('div')
  document.body.append(container)
})

afterEach(() => {
  act(() => root?.unmount())
  root = undefined
  container.remove()
  controller.set(savedController)
  Object.assign(globalThis, { WebSocket: savedSocket, fetch: savedFetch })
})

describe('Connection cloud room failure cap', () => {
  it('stops reconnecting after 6 consecutive close-before-open failures on a cloud room', () => {
    const callbacks: (() => void)[] = []
    const setTo = spyOn(globalThis, 'setTimeout').mockImplementation(((
      fn: () => void
    ) => {
      callbacks.push(fn)
      return callbacks.length as unknown as ReturnType<typeof setTimeout>
    }) as typeof setTimeout)
    Object.assign(globalThis, { WebSocket: ClosingSocket })
    const disconnects: (string | undefined)[] = []
    const conn = new Connection(
      { origin: 'https://example.test', engine: 'e1', room: 'a'.repeat(24) },
      { role: 'host', token: 't'.repeat(32), resume: true },
      () => true,
      (reason) => disconnects.push(reason)
    )
    try {
      for (let i = 0; i < 6; i++) {
        const ws = ClosingSocket.instances[i]
        expect(ws).toBeDefined()
        ws?.onclose?.({ code: 1006, reason: '' })
        if (i < 5) callbacks.at(-1)?.()
      }
      expect(disconnects).toEqual([
        undefined,
        undefined,
        undefined,
        undefined,
        undefined,
        'Room unavailable',
      ])
      expect(ClosingSocket.instances).toHaveLength(6)
    } finally {
      conn.close()
      setTo.mockRestore()
    }
  })
})

function CommunityHarness() {
  useCommunity(true)
  return null
}

describe('useCommunity caching and visibility cooldown', () => {
  it('omits cache: no-store and enforces a 10s visibilitychange cooldown', async () => {
    const calls: { url: string; init?: RequestInit }[] = []
    let now = 100_000
    const dateNow = spyOn(Date, 'now').mockImplementation(() => now)
    Object.assign(globalThis, {
      fetch: async (url: string, init?: RequestInit) => {
        calls.push({ url, init })
        return new Response(
          JSON.stringify({ searches: [], finds: [], leaders: [], history: [] }),
          { status: 200, headers: { 'content-type': 'application/json' } }
        )
      },
    })
    try {
      await act(async () => {
        root = createRoot(container)
        root.render(<CommunityHarness />)
        await Bun.sleep(10)
      })
      expect(calls).toHaveLength(1)
      expect(calls[0]?.init?.cache).toBeUndefined()

      // Within 10s cooldown: visibilitychange does not refetch.
      now += 5_000
      await act(async () => {
        document.dispatchEvent(new Event('visibilitychange'))
        await Bun.sleep(10)
      })
      expect(calls).toHaveLength(1)

      // After 10s cooldown: visibilitychange refetches.
      now += 6_000
      await act(async () => {
        document.dispatchEvent(new Event('visibilitychange'))
        await Bun.sleep(10)
      })
      expect(calls).toHaveLength(2)
    } finally {
      dateNow.mockRestore()
    }
  })
})

describe('PoolVolunteerCard polling pause and cooldown', () => {
  it('pauses GuildActivity polling when paused=true and applies 10s cooldown', async () => {
    let fetchCount = 0
    let now = 200_000
    const dateNow = spyOn(Date, 'now').mockImplementation(() => now)
    Object.assign(globalThis, {
      fetch: async () => {
        fetchCount += 1
        return new Response(
          JSON.stringify({
            volunteers: 2,
            activeHelpers: 1,
            searches: 1,
            rate: 100,
            packetMs: 1000,
          }),
          { status: 200, headers: { 'content-type': 'application/json' } }
        )
      },
    })
    try {
      await act(async () => {
        root = createRoot(container)
        root.render(<PoolVolunteerCard paused />)
        await Bun.sleep(10)
      })
      expect(fetchCount).toBe(0)

      await act(async () => {
        root?.render(<PoolVolunteerCard paused={false} />)
        await Bun.sleep(10)
      })
      expect(fetchCount).toBe(1)

      now += 4_000
      await act(async () => {
        document.dispatchEvent(new Event('visibilitychange'))
        await Bun.sleep(10)
      })
      expect(fetchCount).toBe(1)

      now += 7_000
      await act(async () => {
        document.dispatchEvent(new Event('visibilitychange'))
        await Bun.sleep(10)
      })
      expect(fetchCount).toBe(2)

      // Lobby-supplied pool snapshot skips separate /cluster/pool/status polling.
      await act(async () => {
        root?.render(
          <PoolVolunteerCard
            paused={false}
            pool={{
              volunteers: 5,
              activeHelpers: 3,
              searches: 2,
              rate: 1200,
              packetMs: 2500,
            }}
          />
        )
        await Bun.sleep(10)
      })
      now += 60_000
      await act(async () => {
        document.dispatchEvent(new Event('visibilitychange'))
        await Bun.sleep(10)
      })
      expect(fetchCount).toBe(2)
      expect(container.textContent).toContain('5 volunteers online')
    } finally {
      dateNow.mockRestore()
    }
  })
})

describe('RunControls community boost while clustered', () => {
  it('disables Community boost button when a cluster session is active', () => {
    controller.set({ status: 'online', local: true, peers: [] })
    act(() => {
      root = createRoot(container)
      root.render(
        <RunControls query={defaultQueryState()} status={undefined} />
      )
    })
    const btn = container.querySelector<HTMLButtonElement>(
      'button[aria-label="Community boost"]'
    )
    expect(btn).not.toBeNull()
    expect(btn?.disabled).toBe(true)
    expect(btn?.getAttribute('aria-pressed')).toBe('false')
  })
})
