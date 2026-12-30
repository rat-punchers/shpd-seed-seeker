import { afterEach, describe, expect, it } from 'bun:test'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { JoinPage } from '../../../src/features/environments/JoinPage'

describe('JoinPage wakeLock guard', () => {
  let root: Root | undefined
  let container: HTMLDivElement | undefined
  const originalWs = globalThis.WebSocket
  const originalWakeLock = Object.getOwnPropertyDescriptor(
    navigator,
    'wakeLock'
  )

  afterEach(async () => {
    if (root) {
      await act(async () => {
        root?.unmount()
      })
      root = undefined
    }
    container?.remove()
    container = undefined
    Object.assign(globalThis, { WebSocket: originalWs })
    if (originalWakeLock)
      Object.defineProperty(navigator, 'wakeLock', originalWakeLock)
    else delete (navigator as { wakeLock?: unknown }).wakeLock
  })

  it('deduplicates in-flight wakeLock requests on visibilitychange and releases if unmounted', async () => {
    class MockWS {
      static OPEN = 1
      readyState = 1
      send() {}
      close() {}
    }
    Object.assign(globalThis, { WebSocket: MockWS })
    let requests = 0
    let released = 0
    let resolveLock!: (sentinel: WakeLockSentinel) => void
    const sentinel = {
      released: false,
      type: 'screen' as const,
      release: async () => {
        released++
      },
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => true,
      onrelease: null,
    } as unknown as WakeLockSentinel
    Object.defineProperty(navigator, 'wakeLock', {
      configurable: true,
      value: {
        request: () => {
          requests++
          return new Promise<WakeLockSentinel>((resolve) => {
            resolveLock = resolve
          })
        },
      },
    })

    container = document.createElement('div')
    document.body.append(container)
    root = createRoot(container)
    await act(async () => {
      root?.render(
        <JoinPage
          endpoint={{ origin: 'http://127.0.0.1:46003', engine: 'e' }}
          invitation={'a'.repeat(32)}
        />
      )
    })
    const joinBtn = Array.from(container.querySelectorAll('button')).find((b) =>
      b.textContent?.includes('Join cluster')
    )
    expect(joinBtn).toBeDefined()
    await act(async () => {
      joinBtn?.click()
    })
    expect(requests).toBe(1)

    // Overlapping visibilitychange while request is still pending does not leak another request.
    await act(async () => {
      document.dispatchEvent(new Event('visibilitychange'))
      document.dispatchEvent(new Event('visibilitychange'))
    })
    expect(requests).toBe(1)

    // Unmounting before the wakeLock promise resolves releases the sentinel on arrival.
    await act(async () => {
      root?.unmount()
    })
    root = undefined
    await act(async () => {
      resolveLock(sentinel)
      await Promise.resolve()
    })
    expect(released).toBe(1)
  })
})
