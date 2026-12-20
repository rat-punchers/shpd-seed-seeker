/// <reference lib="webworker" />
import { compareFloors } from './floor-odds'

const context = self as unknown as DedicatedWorkerGlobalScope
// A complex query can take several frames to estimate across all five regions.
context.onmessage = async ({ data }: MessageEvent<string>) => {
  const odds = await compareFloors(data).catch(() => null)
  context.postMessage(odds)
}
