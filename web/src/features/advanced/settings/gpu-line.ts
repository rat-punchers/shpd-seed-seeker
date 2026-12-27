import { hasWebGpu } from '../../../engine/gpu-protocol'
import { type GpuStatus, gpuName } from '../../search/gpu'

/** The line under the GPU switch, and whether Try Again goes with it. */
export interface GpuLine {
  text: string
  retry: boolean
}

/**
 * What the GPU does, or why it does nothing. `running` says whether the
 * search the status is about still runs. No line while there is nothing to
 * tell: the switch is off, or no search has asked for the GPU yet.
 */
export function gpuLine(
  { state, info }: GpuStatus,
  enabled: boolean,
  running: boolean
): GpuLine | undefined {
  const line = (text: string, retry = false) => ({ text, retry })
  if (info.state === 'unavailable')
    return line(
      hasWebGpu()
        ? 'No supported graphics chip found.'
        : "This browser doesn't offer WebGPU."
    )
  if (!enabled || info.state === 'unknown') return undefined
  const device = gpuName(info)
  if (info.state === 'failed')
    return info.reason === 'checkFailed'
      ? line(
          `${device} gave different results in a check, so searches use the CPU.`
        )
      : line(
          'Stopped after a graphics driver problem. Searches use the CPU.',
          true
        )
  if (state === 'active')
    return line(
      running
        ? `${device} · speeding up this search`
        : `${device} · sped up the last search`
    )
  if (state === 'idle')
    return line(
      `${device} · not used for ${running ? 'this' : 'the last'} search, because it wouldn't be faster`
    )
  return line(device)
}
