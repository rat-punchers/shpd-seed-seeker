import {
  PencilSimpleIcon,
  PlusIcon,
  SpinnerGapIcon,
  TrashIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Tabs, TabsContent } from '@seed-seeker/design/ui/tabs'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useRef } from 'react'
import { $query } from '../../app/store/query'
import type { QueryDocument } from '../../engine/types'
import { useActiveTabStrip } from '../../shared/ui/use-active-tab-strip'
import { usePublishedHeight } from '../../shared/ui/use-published-height'
import { type WorkspaceTab, WorkspaceTabs } from '../../shared/ui/WorkspaceTabs'
import { toQueryDocument } from '../query/query'
import {
  canClearResults,
  isSearchActive,
  type SearchStatus,
} from '../search/coordinator-state'
import { searchStore } from '../search/store'
import {
  addResultsTab,
  MAX_RESULTS_TABS,
  resultsTabLabel,
  resultsTabsStore,
  searchingTabId,
  selectResultsTab,
} from '../search/tabs'
import { $editingResults, showResults, showSearchSetup } from './navigation'
import { discardResults } from './results/results-io'
import { itemDescription, TabItems } from './results/TabItems'
import { closeTab, UndoResults } from './results/UndoResults'

interface TabEntry {
  id: number
  state: SearchStatus
  count: number
  query?: QueryDocument
}

const sameTabs = (a: TabEntry[], b: TabEntry[]) =>
  a.length === b.length &&
  a.every(
    (tab, index) =>
      tab.id === b[index]?.id &&
      tab.state === b[index]?.state &&
      tab.query === b[index]?.query &&
      tab.count === b[index]?.count
  )

function resultTab(
  tab: TabEntry,
  draft?: QueryDocument,
  close?: () => void
): WorkspaceTab {
  const label = resultsTabLabel(tab.id)
  const searching = isSearchActive(tab)
  const query = draft ?? tab.query
  const count = `${tab.count.toLocaleString()} seed${tab.count === 1 ? '' : 's'}`
  const detail = [itemDescription(query), tab.state !== 'idle' && count]
    .filter(Boolean)
    .join(' · ')
  return {
    value: String(tab.id),
    label,
    title: detail ? `${label} · ${detail}` : label,
    description: detail,
    icon: <TabItems query={query} />,
    shortLabel: `#${tab.id}`,
    close: searching ? undefined : close,
  }
}

export function ResultsTabs({
  children,
  visible = true,
  setup = false,
}: {
  children: ReactNode
  visible?: boolean
  setup?: boolean
}) {
  const activeId = useStore(resultsTabsStore, (state) => state.activeId)
  const tabs = useStore(
    resultsTabsStore,
    (state) =>
      state.tabs.map(({ id, search }) => ({
        id,
        state: search.state,
        count: search.matches.length,
        query: search.query,
      })),
    sameTabs
  )
  const query = useStore($query)
  const live = useStore(resultsTabsStore, searchingTabId)
  const clearable = useStore(searchStore, canClearResults)
  const full = tabs.length >= MAX_RESULTS_TABS
  const bar = useRef<HTMLDivElement>(null)
  const { list, focusNext } = useActiveTabStrip(activeId, tabs.length)
  const compact = setup || !tabs.find((tab) => tab.id === activeId)?.count
  usePublishedHeight(bar, '--results-tabs-size', visible)
  if (!visible) return children

  function close(id: number) {
    focusNext.current = true
    closeTab(id)
  }

  return (
    <Tabs
      id="find-results"
      value={String(activeId)}
      onValueChange={(value) => {
        $editingResults.set(undefined)
        selectResultsTab(Number(value))
      }}
      className={cn(
        'min-w-0 scroll-mt-(--app-bar) gap-0',
        compact ? 'workbench' : 'results-desk'
      )}
    >
      <div
        ref={bar}
        className="result-dock sticky top-(--app-bar) z-20 min-w-0"
      >
        <div className="flex min-w-0 flex-wrap items-center gap-2 px-2 py-2 sm:flex-nowrap sm:px-4">
          <div className="flex min-w-0 flex-1 items-center gap-2 max-sm:basis-full">
            <WorkspaceTabs
              list={list}
              name="Results"
              className="result-tabs h-auto flex-initial gap-x-1.5"
              tabs={tabs.map((tab) =>
                resultTab(
                  tab,
                  (setup && tab.id === activeId) ||
                    (isSearchActive(tab) && !tab.query)
                    ? toQueryDocument(query)
                    : undefined,
                  tabs.length > 1 ? () => close(tab.id) : undefined
                )
              )}
            />
            <Button
              type="button"
              className="new-result-tab h-11 gap-1.5 px-2 sm:px-4"
              aria-label="New results tab"
              title={
                full
                  ? `All ${MAX_RESULTS_TABS} tabs are open. Close one to start another.`
                  : 'Open a new results tab with the current editor settings.'
              }
              disabled={full}
              onClick={() => {
                focusNext.current = true
                $editingResults.set(undefined)
                addResultsTab()
              }}
            >
              {full ? (
                'Tab limit'
              ) : (
                <>
                  <PlusIcon weight="bold" className="size-5" />
                  New tab
                </>
              )}
            </Button>
          </div>
          {live !== activeId && (!setup || clearable) ? (
            <div className="flex items-center gap-2 max-sm:w-full">
              {!setup ? (
                <Button
                  type="button"
                  variant="outline"
                  className="h-10 gap-2 px-3 max-sm:flex-1"
                  title={
                    live ? `Go to ${resultsTabLabel(live)}` : 'Edit search'
                  }
                  onClick={() => {
                    if (!live) return showSearchSetup()
                    selectResultsTab(live)
                    showResults()
                  }}
                >
                  {live ? (
                    <SpinnerGapIcon className="animate-spin" />
                  ) : (
                    <PencilSimpleIcon className="size-5" />
                  )}
                  <span>{live ? 'View search' : 'Edit search'}</span>
                </Button>
              ) : null}
              {clearable ? (
                <Button
                  type="button"
                  className="h-10 gap-2 border-destructive/40 px-3 max-sm:flex-1"
                  variant="destructive"
                  aria-label="Clear results"
                  title="Clear results and scan progress in this tab. Keep the search settings."
                  onClick={discardResults}
                >
                  <TrashIcon className="size-4" /> Clear results
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>
        <UndoResults />
      </div>
      <TabsContent key={activeId} value={String(activeId)} className="min-w-0">
        {children}
      </TabsContent>
    </Tabs>
  )
}
