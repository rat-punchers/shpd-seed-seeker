import { useLayoutEffect, useRef } from 'react'

/** Fit an overlay to the viewport, including when a new stack action appears. */
export function useOverlay(left: number, top: number) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const node = ref.current
    if (!node) return
    const fit = () => {
      const rightmost = window.innerWidth - node.offsetWidth - 8
      const lowest = window.innerHeight - node.offsetHeight - 8
      node.style.left = `${Math.max(8, Math.min(left, rightmost))}px`
      node.style.top = `${Math.max(8, Math.min(top, lowest))}px`
    }
    fit()
    const observer = new ResizeObserver(fit)
    observer.observe(node)
    window.addEventListener('resize', fit)
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', fit)
    }
  }, [left, top])
  return ref
}
