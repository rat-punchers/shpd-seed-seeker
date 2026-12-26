export const modifierKey =
  typeof navigator !== 'undefined' &&
  /Mac|iPhone|iPad/.test(navigator.userAgent)
    ? '⌘'
    : 'Ctrl'

/** A foreground editor or picker owns its own commands. */
export function hasOpenOverlay(): boolean {
  return !!document.querySelector(
    'dialog[open], [role="dialog"], [role="menu"], [role="listbox"]:not([hidden])'
  )
}
