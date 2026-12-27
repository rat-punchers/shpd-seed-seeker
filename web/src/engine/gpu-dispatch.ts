/** GPU time one dispatch should take: integrated GPUs also draw the page. */
const TARGET_DISPATCH_MS = 12
export const MIN_DISPATCH = 65_536
/** WebGPU's default limit: 65,535 workgroups of 64 seeds. One more seed costs a
 * second dispatch and readback. */
export const MAX_DISPATCH = 4_194_240

/**
 * Sizes GPU dispatches from measured time. Browsers add a fixed wait to every
 * readback, from under 1 ms to about 100 ms. The quickest of the smallest
 * dispatches stands for that wait, so it does not count as GPU time.
 */
export class DispatchSizer {
  size = MIN_DISPATCH
  private waitMs = Number.POSITIVE_INFINITY

  measured(seeds: number, elapsedMs: number): void {
    if (seeds <= MIN_DISPATCH) this.waitMs = Math.min(this.waitMs, elapsedMs)
    // The tail of a window says little about a full dispatch.
    if (seeds < this.size) return
    const wait = Number.isFinite(this.waitMs) ? this.waitMs : 0
    const busyMs = Math.max(1, elapsedMs - wait)
    const ideal = Math.round((seeds * TARGET_DISPATCH_MS) / busyMs)
    this.size = Math.max(
      MIN_DISPATCH,
      Math.min(MAX_DISPATCH, this.size * 2, ideal)
    )
  }
}
