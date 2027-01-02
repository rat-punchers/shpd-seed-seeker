/** Keep the screen on while this tab works for another device. Browsers drop
 * the lock whenever the tab is hidden, so ask again once it returns. */
export function keepAwake(): () => void {
  if (!navigator.wakeLock) return () => {}
  let cancelled = false
  let requesting = false
  let lock: WakeLockSentinel | undefined
  async function acquire() {
    if (cancelled || requesting || document.visibilityState !== 'visible')
      return
    requesting = true
    try {
      const next = await navigator.wakeLock.request('screen')
      if (cancelled) {
        void next.release().catch(() => {})
        return
      }
      const previous = lock
      lock = next
      void previous?.release().catch(() => {})
      next.addEventListener('release', () => {
        if (lock === next) lock = undefined
      })
    } catch {
      // Plain HTTP origins or battery policies may decline screen wake locks.
    } finally {
      requesting = false
    }
  }
  const onVisibility = () => {
    if (document.visibilityState === 'visible' && !lock) void acquire()
  }
  void acquire()
  document.addEventListener('visibilitychange', onVisibility)
  return () => {
    cancelled = true
    document.removeEventListener('visibilitychange', onVisibility)
    void lock?.release().catch(() => {})
    lock = undefined
  }
}
