import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import { Field, FieldLabel } from '@seed-seeker/design/ui/field'
import { Switch } from '@seed-seeker/design/ui/switch'
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from '@seed-seeker/design/ui/tabs'
import { useStore } from '@tanstack/react-store'
import { type FormEvent, useMemo, useRef } from 'react'
import { $findView, isFindView, setFindView } from '../../app/store/find-view'
import type { Preset } from '../../app/store/presets'
import { $query } from '../../app/store/query'
import { WorkspaceHeading } from '../../shared/ui/WorkspaceHeading'
import { AdvancedQuery } from '../advanced'
import { IncludedPresets } from '../advanced/IncludedPresets'
import { applyPreset } from '../advanced/presets'
import { Environments } from '../environments/Environments'
import { hasRequirements } from '../query/validation'
import { isSearchActive } from '../search/coordinator-state'
import { resultsTabsStore } from '../search/tabs'
import { ConstraintEditor } from './ConstraintEditor'
import { Categories, SearchTools } from './FindWelcome'
import { QuickSearch } from './QuickSearch'
import { RunControls } from './RunControls'
import { ResultsNotice } from './results/ResultsActions'
import { UndoResults } from './results/UndoResults'
import { toggleSearch } from './run'
import { toSimple } from './simple'
import { clearQuery, setMatchMode } from './simple-edit'

/** Shown when the saved query holds something the Simple view cannot. */
function AdvancedQueryNotice({ running }: { running: boolean }) {
  return (
    <Alert variant="info">
      <AlertTitle>Advanced query active</AlertTitle>
      <AlertDescription>
        <p>
          Your settings are safe. Use Advanced to edit all of them, or clear
          this search to start a new item list.
        </p>
        <div className="mt-2 flex flex-wrap gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => setFindView('advanced')}
          >
            Edit in Advanced
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={running}
            onClick={clearQuery}
          >
            Clear
          </Button>
        </div>
      </AlertDescription>
    </Alert>
  )
}

function MatchRule({ all, running }: { all: boolean; running: boolean }) {
  const label = all ? 'Match all' : 'Match any'
  return (
    <Field
      orientation="horizontal"
      className="mt-3 w-auto justify-between gap-2"
    >
      <FieldLabel htmlFor="finder-match-rule">{label}</FieldLabel>
      <Switch
        id="finder-match-rule"
        checked={all}
        disabled={running}
        onCheckedChange={(checked) => setMatchMode(checked ? 'all' : 'any')}
        aria-label={label}
      />
    </Field>
  )
}

/** The form is shared across results tabs. Keep its run action in view. */
export function FinderForm({ docked = false }: { docked?: boolean }) {
  const query = useStore($query)
  const view = useStore($findView)
  // The search may run in another results tab; the query is shared.
  const status = useStore(
    resultsTabsStore,
    (state) =>
      state.tabs.find((tab) => isSearchActive(tab.search))?.search.state
  )
  const running = status !== undefined
  const simple = useMemo(() => toSimple(query), [query])
  const tools = useRef<HTMLDetailsElement>(null)
  function choosePreset(preset: Preset) {
    if (running) return
    applyPreset(preset)
    if (view === 'simple') setFindView('advanced')
    if (tools.current) {
      tools.current.open = false
      tools.current.querySelector('summary')?.focus()
    }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    void toggleSearch()
  }

  return (
    <section
      id="search-setup"
      data-configured={hasRequirements(query) || undefined}
      tabIndex={-1}
      aria-label="Search setup"
      className={
        docked
          ? 'min-w-0 focus:outline-none'
          : 'workbench min-w-0 focus:outline-none'
      }
    >
      <WorkspaceHeading
        title="Find a seed"
        description="Choose your loot and how early you want to find it."
      />
      {!docked ? <UndoResults /> : null}
      <form
        onSubmit={submit}
        aria-label="Find seeds"
        noValidate
        className="flex min-w-0 flex-col gap-1.5 px-4 pt-1.5 sm:gap-3 sm:px-7 sm:pt-4 laptop:gap-2 laptop:pt-2"
      >
        <Tabs
          value={view}
          onValueChange={(value) => {
            if (isFindView(value)) setFindView(value)
          }}
          className="relative min-w-0 gap-1.5 sm:gap-3 laptop:gap-2"
        >
          <div className="absolute top-0 right-0 flex h-11 items-center">
            <TabsList className="h-9! p-0.5" aria-label="Query view">
              <TabsTrigger
                value="advanced"
                className="px-2 sm:px-3"
                title="Items, conditions and settings"
              >
                Advanced
              </TabsTrigger>
              <TabsTrigger
                value="simple"
                className="px-2 sm:px-3"
                title="Quick item list"
              >
                Simple
              </TabsTrigger>
            </TabsList>
          </div>
          <SearchTools panel={tools} onChoose={choosePreset} />
          <ResultsNotice />
          <div className="min-w-0">
            <TabsContent value="advanced">
              <div inert={running} className="inert:opacity-70">
                <AdvancedQuery
                  search={<QuickSearch />}
                  categories={<Categories />}
                />
              </div>
            </TabsContent>
            <TabsContent value="simple" className="space-y-4">
              {simple ? (
                <>
                  <ConstraintEditor simple={simple} running={running} />
                  {simple.constraints.length === 0 ? (
                    <section
                      aria-label="Presets"
                      className="groove border-t pt-3"
                    >
                      <div className="mb-2 flex items-baseline justify-between gap-2">
                        <h3 className="font-pixel text-px-1">Search presets</h3>
                        <span className="text-muted-foreground text-xs">
                          Open in Advanced
                        </span>
                      </div>
                      <IncludedPresets
                        onChoose={choosePreset}
                        disabled={running}
                      />
                    </section>
                  ) : null}
                  {simple.constraints.length > 1 ? (
                    <MatchRule
                      all={simple.matchMode === 'all'}
                      running={running}
                    />
                  ) : null}
                </>
              ) : (
                <AdvancedQueryNotice running={running} />
              )}
            </TabsContent>
          </div>
        </Tabs>
        <Environments />
        <RunControls status={status} query={query} />
      </form>
    </section>
  )
}
