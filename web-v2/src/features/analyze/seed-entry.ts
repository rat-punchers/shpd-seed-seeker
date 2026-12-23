import { AppStore } from '../../shared/store/persistent'

/** A report keeps the seed field available to New seed and error recovery. */
export const $enteringSeed = new AppStore(false)

export function focusSeedField(select = false) {
  $enteringSeed.set(true)
  requestAnimationFrame(() => {
    const input = document.querySelector<HTMLInputElement>('#seed')
    input?.focus({ preventScroll: true })
    if (select) input?.select()
    input?.closest('#seed-entry')?.scrollIntoView?.({ block: 'start' })
  })
}
