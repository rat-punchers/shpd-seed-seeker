import { useEffect, useState } from 'react'

/** Viewport y of a sticky element's bottom once it is stuck. */
export function stuckBottom(element: HTMLElement | null): number {
  if (!element) return 0
  return (
    (Number.parseFloat(getComputedStyle(element).top) || 0) +
    element.offsetHeight
  )
}

/**
 * The floor being read: the last `[data-floor-depth]` section in
 * `container` whose top has reached the stuck bottom of `anchor`. Null
 * above the first floor.
 */
export function useCurrentFloor(
  container: { current: HTMLElement | null },
  anchor: { current: HTMLElement | null }
): number | null {
  const [depth, setDepth] = useState<number | null>(null)

  useEffect(() => {
    let frame = 0
    const measure = () => {
      frame = 0
      const root = container.current
      if (!root) return
      const line = stuckBottom(anchor.current) + 1
      const floors = root.querySelectorAll<HTMLElement>('[data-floor-depth]')
      // The last floor may be too short to reach the sticky strip.
      const last = floors[floors.length - 1]
      if (
        last &&
        window.scrollY > 0 &&
        window.scrollY + window.innerHeight + 1 >=
          document.documentElement.scrollHeight
      ) {
        const focused =
          document.activeElement?.closest<HTMLElement>('[data-floor-depth]')
        const target =
          focused &&
          root.contains(focused) &&
          focused.getBoundingClientRect().top >= line - 2
            ? focused
            : last
        setDepth(Number(target.dataset.floorDepth))
        return
      }
      let current: number | null = null
      for (const section of floors) {
        if (section.getBoundingClientRect().top > line) break
        current = Number(section.dataset.floorDepth)
      }
      setDepth(current)
    }
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure)
    }
    const observer = new ResizeObserver(schedule)
    if (container.current) observer.observe(container.current)
    if (anchor.current) observer.observe(anchor.current)
    measure()
    window.addEventListener('scroll', schedule, { passive: true })
    window.addEventListener('resize', schedule)
    return () => {
      if (frame) cancelAnimationFrame(frame)
      observer.disconnect()
      window.removeEventListener('scroll', schedule)
      window.removeEventListener('resize', schedule)
    }
  }, [container, anchor])

  return depth
}

/** True when the user asked for less motion. */
export function prefersReducedMotion(): boolean {
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}
