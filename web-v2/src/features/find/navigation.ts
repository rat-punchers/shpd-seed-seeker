import { AppStore } from '../../shared/store/persistent'
import { activeResultsTabId } from '../search/tabs'

/** Only an explicit edit replaces an existing results list with the shared form. */
export const $editingResults = new AppStore<number | undefined>(undefined)

export function showResults() {
  $editingResults.set(undefined)
  requestAnimationFrame(() => {
    const results = document.getElementById('find-results')
    results?.scrollIntoView?.({ block: 'start' })
    results
      ?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')
      ?.focus({ preventScroll: true })
  })
}

/** On return from Analyze, keep the same row visible even on later pages. */
export function returnToResult() {
  $editingResults.set(undefined)
  requestAnimationFrame(() => {
    const selected = document.getElementById('selected-result')
    if (!selected) return showResults()
    selected.focus({ preventScroll: true })
    selected.scrollIntoView?.({ block: 'nearest' })
  })
}

export function showSearchSetup(focusSearch = false) {
  $editingResults.set(activeResultsTabId())
  requestAnimationFrame(() => {
    const form = document.getElementById('search-setup')
    if (!form) return
    const field = focusSearch
      ? form.querySelector<HTMLInputElement>('#quick-search')
      : null
    if (field) {
      field.focus({ preventScroll: true })
      field.select()
      field.scrollIntoView({ block: 'center' })
    } else {
      form.focus({ preventScroll: true })
      window.scrollTo({ top: 0 })
    }
  })
}
