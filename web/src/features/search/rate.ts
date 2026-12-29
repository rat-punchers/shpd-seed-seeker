import type { CoordinatorState } from './coordinator-state'

export interface RateSample {
  at: number
  tested: number
}

export function calculateRate(samples: RateSample[]): number {
  const first = samples[0]
  const last = samples[samples.length - 1]
  if (samples.length < 2 || !first || !last) return 0
  const seconds = (last.at - first.at) / 1_000
  return seconds > 0 ? (last.tested - first.tested) / seconds : 0
}

/** The rate over the last 5 seconds of changes to `tested`. Between changes it
 * stands: a screened window resolves millions of seeds at once, then none for
 * a while. */
export function nextRate(
  state: CoordinatorState,
  tested: number,
  now: number
): Pick<CoordinatorState, 'rate' | 'rateSamples'> {
  const { rate, rateSamples: samples } = state
  if (samples.at(-1)?.tested === tested) return { rate, rateSamples: samples }
  const rateSamples = [...samples, { at: now, tested }].filter(
    // The previous change counts however long ago it was.
    ({ at }, index) => now - at <= 5_000 || index === samples.length - 1
  )
  return { rate: calculateRate(rateSamples) || rate, rateSamples }
}
