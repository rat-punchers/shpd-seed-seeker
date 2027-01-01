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

  constructor(private readonly windowMs = 5_000) {}

  add(count: number, matches: number, now = performance.now()) {
    this.tested += count
    this.matches += matches
    this.samples.push({ at: now, tested: this.tested })
  }

  read(active: boolean, now = performance.now()): Activity {
    if (!active) {
      this.samples = []
      return { tested: this.tested, matches: this.matches, rate: 0 }
    }
    const first = this.samples.findIndex(({ at }) => now - at <= this.windowMs)
    if (first === -1) {
      this.samples = this.samples.slice(-1)
    } else if (first > 0) {
      const keep = this.samples.length - first < 2 ? first - 1 : first
      this.samples.splice(0, keep)
    }
    return {
      tested: this.tested,
      matches: this.matches,
      rate: calculateRate(this.samples),
    }
  }
}
