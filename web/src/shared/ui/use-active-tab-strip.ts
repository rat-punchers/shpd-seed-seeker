import { useLayoutEffect, useRef } from 'react'

/**
 * Reveal the active tab and its adjacent close action without scrolling the
 * page. Set focusNext before adding or closing a tab from the keyboard or
 * the tab bar to transfer focus to the new selection.
 */
export function useActiveTabStrip(
  activeId: string | number | undefined,
  count: number
) {
  const list = useRef<HTMLDivElement>(null)
  const focusNext = useRef(false)

  useLayoutEffect(() => {
    const strip = list.current
    if (!strip || activeId === undefined || count === 0) return
    const active = strip.querySelector<HTMLElement>('[aria-selected="true"]')
    if (!active) return
    const reveal = () => {
      const bounds = strip.getBoundingClientRect()
      const tab = active.getBoundingClientRect()
      if (tab.left < bounds.left) strip.scrollLeft += tab.left - bounds.left
      else if (tab.right > bounds.right)
        strip.scrollLeft += tab.right - bounds.right
    }
    reveal()
    if (focusNext.current) active.focus({ preventScroll: true })
    focusNext.current = false
    const observer = new ResizeObserver(reveal)
    observer.observe(strip)
    observer.observe(active)
    return () => observer.disconnect()
  }, [activeId, count])

  return { list, focusNext }
}
