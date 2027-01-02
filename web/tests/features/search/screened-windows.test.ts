import { afterEach, describe, expect, it, spyOn } from 'bun:test'
import {
  SCREEN_TIMEOUT_MS,
  type ScreenRequest,
  type ScreenResponse,
} from '../../../src/engine/gpu-protocol'
import {
  FIRST_WINDOW,
  MAX_WINDOW,
  nextWindowSize,
  ScreenedWindows,
} from '../../../src/features/search/screened-windows'
import { waitFor } from './harness'

const ports: MessagePort[] = []
const timeouts: number[] = []
afterEach(() => {
  for (const port of ports.splice(0)) port.close()
  timeouts.length = 0
})

function connect(sessionId = 1) {
  const windows = new ScreenedWindows((session) => timeouts.push(session))
  const asked: ScreenRequest[] = []
  const { port1, port2 } = new MessageChannel()
  ports.push(port1, port2)
  port2.onmessage = (event: MessageEvent<ScreenRequest>) =>
    asked.push(event.data)
  windows.receive({ type: 'gpu:port', port: port1 })
  windows.receive({ type: 'gpu:mode', on: true, sessionId })
  const answer = (message: ScreenResponse) => port2.postMessage(message)
  return { windows, asked, answer, port: port2 }
}

/** Asks for a window at seed 100 and answers it with `offsets`. */
async function screened(...offsets: number[]) {
  const connection = connect()
  const { windows, asked, answer } = connection
  windows.request(1, 100, 1_000_000)
  await waitFor(() => expect(asked).toHaveLength(1))
  answer({ type: 'screened', id: 1, offsets: Uint32Array.from(offsets) })
  await waitFor(() => expect(windows.take(100, 1)).toBeDefined())
  return connection
}

it('asks for one window at a time, and never past the segment', async () => {
  const { windows, asked } = connect(9)
  windows.request(9, 100, 300)
  windows.request(9, 200, 300)
  await Bun.sleep(5)
  expect(asked).toEqual([
    { type: 'screen', id: 1, sessionId: 9, startSeed: 100, count: 200 },
  ])
})

it('hands out a window in chunks between survivors', async () => {
  const { windows } = await screened(5, 40, 41, 900)
  expect(windows.take(100, 2)).toEqual({
    offsets: Uint32Array.of(5, 40),
    count: 41,
  })
  // The next chunk starts at the cursor, and the last one ends the window.
  expect(windows.take(141, 2)).toEqual({
    offsets: Uint32Array.of(0, 859),
    count: FIRST_WINDOW - 41,
  })
  expect(windows.take(100 + FIRST_WINDOW, 2)).toBeUndefined()
})

it('drops the survivors a late answer has for seeds already tested', async () => {
  const { windows } = await screened(5, 40, 900)
  expect(windows.take(141, 10)).toEqual({
    offsets: Uint32Array.of(859),
    count: FIRST_WINDOW - 41,
  })
})

it('hands out the rest of a chunk the session stopped in', async () => {
  const { windows } = await screened(5, 40, 900)
  expect(windows.take(100, 10)?.offsets).toEqual(Uint32Array.of(5, 40, 900))
  // Its result cap ended the session after offset 5.
  expect(windows.take(106, 10)?.offsets).toEqual(Uint32Array.of(34, 894))
})

it('screens the window after the current one ahead of time', async () => {
  const { windows, asked } = await screened(5)
  windows.request(1, 110, 1_000_000)
  await waitFor(() => expect(asked).toHaveLength(2))
  expect(asked[1]?.startSeed).toBe(100 + FIRST_WINDOW)
})

describe('stops asking', () => {
  it('once the GPU worker fails a window', async () => {
    const { windows, asked, answer } = connect()
    windows.request(1, 0, 10)
    await waitFor(() => expect(asked).toHaveLength(1))
    answer({ type: 'failed', id: 1 })
    await Bun.sleep(5)
    windows.request(1, 0, 10)
    await Bun.sleep(5)
    expect(asked).toHaveLength(1)
    expect(timeouts).toEqual([])
  })

  it('when switched off, and forgets what was screened', async () => {
    const { windows, asked } = await screened(5)
    windows.receive({ type: 'gpu:mode', on: false })
    expect(windows.take(100, 1)).toBeUndefined()
    windows.request(1, 100, 1_000_000)
    await Bun.sleep(5)
    expect(asked).toHaveLength(1)
  })

  it('for a session the GPU does not screen for, until it does', async () => {
    const { windows, asked } = connect(1)
    windows.request(2, 0, 10)
    await Bun.sleep(5)
    expect(asked).toEqual([])
    windows.receive({ type: 'gpu:mode', on: true, sessionId: 2 })
    windows.request(2, 0, 10)
    await waitFor(() => expect(asked).toHaveLength(1))
  })

  it('after 5 seconds without an answer, and reports it once', async () => {
    const { windows, asked } = connect(3)
    windows.request(3, 0, 10)
    const now = performance.now()
    const clock = spyOn(performance, 'now')
    try {
      clock.mockReturnValue(now + SCREEN_TIMEOUT_MS - 100)
      windows.request(3, 0, 10)
      expect(timeouts).toEqual([])
      clock.mockReturnValue(now + SCREEN_TIMEOUT_MS + 100)
      windows.request(3, 0, 10)
      windows.request(3, 0, 10)
    } finally {
      clock.mockRestore()
    }
    expect(timeouts).toEqual([3])
    await Bun.sleep(5)
    expect(asked).toHaveLength(1)
  })
})

it('ignores the answer to a request it dropped', async () => {
  const { windows, asked, answer } = connect()
  windows.request(1, 0, 1_000)
  await waitFor(() => expect(asked).toHaveLength(1))
  // A stop, then a new search over other seeds.
  windows.clear()
  answer({ type: 'screened', id: 1, offsets: Uint32Array.of() })
  await Bun.sleep(5)
  expect(windows.take(0, 1)).toBeUndefined()
})

it('sizes windows so that the scan stays supplied', () => {
  const size = FIRST_WINDOW * 4
  const next = (ranDry: boolean, answerMs: number, checkMs: number) =>
    nextWindowSize(size, { ranDry, answerMs, checkMs })
  // Nothing measured yet.
  expect(next(true, 0, 0)).toBe(size)
  expect(next(true, 20, 5)).toBe(size * 2)
  expect(next(false, 20, 300)).toBe(size)
  // Too long on the GPU, then too long to check.
  expect(next(true, 2_000, 5)).toBe(size / 2)
  expect(next(false, 20, 4_000)).toBe(FIRST_WINDOW)
  expect(
    nextWindowSize(MAX_WINDOW, { ranDry: true, answerMs: 1, checkMs: 0 })
  ).toBe(MAX_WINDOW)
})
