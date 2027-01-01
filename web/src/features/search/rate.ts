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

/** The local rate over the last 5 seconds of changes, plus the pool's own rate.
 * Between changes it stands: a screened window resolves millions of seeds at
 * once, then none for a while. Pool packets carry ~30s of work each, so they
 * never enter the 5s window. */
export function nextRate(
  state: Pick<CoordinatorState, 'rateSamples' | 'poolTested' | 'poolRate'>,
  tested: number,
  now: number
): Pick<CoordinatorState, 'rate' | 'rateSamples'> {
  const { rateSamples: samples, poolTested = 0, poolRate = 0 } = state
  const local = tested - poolTested
  const standing = calculateRate(samples)
  if (samples.at(-1)?.tested === local)
    return { rate: standing + poolRate, rateSamples: samples }
  const rateSamples = [...samples, { at: now, tested: local }].filter(
    // The previous change counts however long ago it was.
    ({ at }, index) => now - at <= 5_000 || index === samples.length - 1
  )
  return {
    rate: (calculateRate(rateSamples) || standing) + poolRate,
    rateSamples,
  }
}

/** Swaps only the pool's share, so it also works for a room, where helper
 * meters and not `rateSamples` measure the rest. */
export function withPoolRate(
  state: CoordinatorState,
  poolRate: number
): CoordinatorState {
  const previous = state.poolRate ?? 0
  if (previous === poolRate) return state
  const rate = Math.max(0, state.rate - previous) + poolRate
  return { ...state, poolRate, rate }
}

const POOL_WINDOW_MS = 90_000

/** Spreads each pool packet over the time since the one before it. */
export class PoolRate {
  private samples: RateSample[]

  constructor(now: number) {
    this.samples = [{ at: now, tested: 0 }]
  }

  add(tested: number, now: number) {
    const total = (this.samples.at(-1)?.tested ?? 0) + tested
    this.samples.push({ at: now, tested: total })
    const first = this.samples.findIndex(({ at }) => now - at <= POOL_WINDOW_MS)
    // Keep one older sample as the baseline for the first packet in the window.
    this.samples.splice(0, Math.max(0, first - 1))
  }

  read(now: number) {
    const last = this.samples.at(-1)
    return last && now - last.at <= POOL_WINDOW_MS
      ? calculateRate(this.samples)
      : 0
  }
}
