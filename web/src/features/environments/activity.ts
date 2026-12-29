import { calculateRate, type RateSample } from '../search/rate'

export interface Activity {
  tested: number
  matches: number
  rate: number
}

export class Meter {
  private samples: RateSample[] = []
  private tested = 0
  private matches = 0

  add(count: number, matches: number, now = performance.now()) {
    this.tested += count
    this.matches += matches
    this.samples.push({ at: now, tested: this.tested })
  }

  read(active: boolean, now = performance.now()): Activity {
    const first = this.samples.findIndex(({ at }) => now - at <= 5_000)
    if (!active || first === -1) this.samples = []
    else if (first > 0) this.samples.splice(0, first)
    return {
      tested: this.tested,
      matches: this.matches,
      rate: calculateRate(this.samples),
    }
  }
}
