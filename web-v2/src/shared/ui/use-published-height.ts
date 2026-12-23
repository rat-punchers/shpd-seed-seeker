import { useLayoutEffect } from 'react'

/**
 * Publishes an element's height as a CSS custom property on `<html>`, so
 * sticky layers below it can offset themselves. Removed while `active` is
 * false or on unmount.
 */
export function usePublishedHeight(
  ref: { current: HTMLElement | null },
  property: `--${string}`,
  active: boolean
) {
  useLayoutEffect(() => {
    const root = document.documentElement
    const element = ref.current
    if (!active || !element) {
      root.style.removeProperty(property)
      return
    }
    const publish = () => {
      root.style.setProperty(property, `${element.offsetHeight}px`)
    }
    publish()
    const observer = new ResizeObserver(publish)
    observer.observe(element)
    return () => {
      observer.disconnect()
      root.style.removeProperty(property)
    }
  }, [ref, property, active])
}
