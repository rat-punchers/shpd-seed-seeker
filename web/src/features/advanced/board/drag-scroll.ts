/** Use the closest scrollable container, falling back to the page. */
function scrollParent(board: HTMLElement) {
  let parent = board.parentElement
  while (parent) {
    if (
      parent.scrollHeight > parent.clientHeight &&
      ['auto', 'scroll'].includes(getComputedStyle(parent).overflowY)
    )
      return parent
    parent = parent.parentElement
  }
  return document.scrollingElement
}

/**
 * Scroll a long board near either edge, only far enough to see the rest of
 * its rows and drop zones. Returning true asks for fresh pointer hit-testing.
 */
export function scrollDrag(board: HTMLElement, x: number, y: number): boolean {
  const rows = board.getBoundingClientRect()
  if (x < rows.left || x > rows.right) return false
  const parent = scrollParent(board)
  if (!parent) return false
  const bounds =
    parent === document.scrollingElement
      ? { top: 0, bottom: window.innerHeight }
      : parent.getBoundingClientRect()
  const top = Math.max(bounds.top, 0)
  const bottom = Math.min(bounds.bottom, window.innerHeight)
  const edge = Math.min(48, (bottom - top) / 4)
  const before = parent.scrollTop
  if (y < top + edge && rows.top < top) {
    parent.scrollTop -= Math.min(12, top - rows.top, (top + edge - y) / 3)
  } else if (y > bottom - edge && rows.bottom > bottom) {
    parent.scrollTop += Math.min(
      12,
      rows.bottom - bottom,
      (y - bottom + edge) / 3
    )
  }
  return before !== parent.scrollTop
}
