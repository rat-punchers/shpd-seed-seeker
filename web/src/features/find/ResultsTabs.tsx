import {
  CheckCircleIcon,
  DownloadSimpleIcon,
  ListNumbersIcon,
  PauseCircleIcon,
  PencilSimpleIcon,
  PlusIcon,
  SpinnerGapIcon,
  StopIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Tabs, TabsContent } from '@seed-seeker/design/ui/tabs'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useRef } from 'react'
import { useActiveTabStrip } from '../../shared/ui/use-active-tab-strip'
import { usePublishedHeight } from '../../shared/ui/use-published-height'
import { type WorkspaceTab, WorkspaceTabs } from '../../shared/ui/WorkspaceTabs'
import { isSearchActive, type SearchStatus } from '../search/coordinator-state'
import {
  addResultsTab,
  MAX_RESULTS_TABS,
  resultsTabLabel,
  resultsTabsStore,
  searchingTabId,
  selectResultsTab,
} from '../search/tabs'
import { $editingResults, showResults, showSearchSetup } from './navigation'
import { closeTab, UndoResults } from './results/UndoResults'
import { toggleSearch } from './run'

const icons = {
  idle: ListNumbersIcon,
  running: SpinnerGapIcon,
  stopping: SpinnerGapIcon,
  completed: CheckCircleIcon,
  cancelled: PauseCircleIcon,
  failed: WarningCircleIcon,
  imported: DownloadSimpleIcon,
}

interface TabEntry {
  id: number
  state: SearchStatus
  count: number
}

const sameTabs = (a: TabEntry[], b: TabEntry[]) =>
  a.length === b.length &&
  a.every(
    (tab, index) =>
      tab.id === b[index]?.id &&
      tab.state === b[index]?.state &&
      tab.count === b[index]?.count
  )

export function ResultsTabs({
  children,
  idle = false,
  setup = false,
}: {
  children: ReactNode
  idle?: boolean
  setup?: boolean
}) {
  const activeId = useStore(resultsTabsStore, (state) => state.activeId)
  const tabs = useStore(
    resultsTabsStore,
    (state) =>
      state.tabs.map((tab) => ({
        id: tab.id,
        state: tab.search.state,
        count: tab.search.matches.length,
      })),
    sameTabs
  )
  const live = useStore(resultsTabsStore, searchingTabId)
  const running = live === activeId
  const full = tabs.length >= MAX_RESULTS_TABS
  const bar = useRef<HTMLDivElement>(null)
  const { list, focusNext } = useActiveTabStrip(activeId, tabs.length)
  const visible = !idle || tabs.length > 1
  usePublishedHeight(bar, '--results-tabs-size', visible)
  if (!visible)
    return (
      <>
        <UndoResults />
        {children}
      </>
    )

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
      className="min-h-full min-w-0 scroll-mt-(--app-bar) gap-0"
    >
      <div
        ref={bar}
        className="bg-background sticky top-(--app-bar) z-20 min-w-0"
      >
        <div className="flex min-w-0 items-center gap-1 border-b px-2 pt-1 md:px-4">
          <WorkspaceTabs
            list={list}
            name="Results"
            tabs={tabs.map((tab): WorkspaceTab => {
              const label = resultsTabLabel(tab.id)
              const Icon = icons[tab.state] ?? ListNumbersIcon
              const searching = isSearchActive(tab)
              const detail = searching
                ? 'Searching'
                : tab.state === 'idle'
                  ? 'Empty'
                  : `${tab.count.toLocaleString()} seed${tab.count === 1 ? '' : 's'} · ${tab.state}`
              return {
                value: String(tab.id),
                label,
                title: `${label} · ${detail}`,
                description: detail,
                icon: (
                  <Icon
                    aria-hidden
                    className={cn(
                      searching && 'text-primary animate-spin',
                      tab.state === 'failed' && 'text-destructive'
                    )}
                  />
                ),
                close:
                  tabs.length > 1 && !searching
                    ? () => close(tab.id)
                    : undefined,
              }
            })}
          />
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="text-muted-foreground h-9 px-2"
            aria-label="New results tab"
            title={
              full
                ? `All ${MAX_RESULTS_TABS} tabs are open. Close one to start another.`
                : 'Start a new set of results with the same search.'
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
                <PlusIcon weight="bold" />
                <span className="hidden sm:inline">New results tab</span>
              </>
            )}
          </Button>
          {!setup && live !== undefined && !running ? (
            <Button
              type="button"
              size="sm"
              variant="outline"
              className="h-10 shrink-0 gap-1 px-3"
              title={`Go to ${resultsTabLabel(live)}`}
              onClick={() => {
                selectResultsTab(live)
                showResults()
              }}
            >
              <SpinnerGapIcon className="animate-spin" />
              View search
            </Button>
          ) : !setup ? (
            <Button
              type="button"
              size="sm"
              variant={running ? 'destructive' : 'outline'}
              className="h-10 shrink-0 gap-1 px-3"
              onClick={() =>
                running ? void toggleSearch() : showSearchSetup()
              }
            >
              {running ? <StopIcon weight="fill" /> : <PencilSimpleIcon />}
              {running ? 'Stop search' : 'Edit search'}
            </Button>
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
