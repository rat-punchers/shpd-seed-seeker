import { useStore } from '@tanstack/react-store'
import { resultsTabsStore, searchingTabId } from './tabs'

/** Whether a search is running or stopping in any results tab. */
export function useSearchRunning(): boolean {
  return useStore(
    resultsTabsStore,
    (state) => searchingTabId(state) !== undefined
  )
}
