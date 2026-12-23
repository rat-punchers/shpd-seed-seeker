import {
  PlusIcon,
  SpinnerGapIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Tabs, TabsContent } from '@seed-seeker/design/ui/tabs'
import { useStore } from '@tanstack/react-store'
import { type TouchEvent, useLayoutEffect, useRef } from 'react'
import { useActiveTabStrip } from '../../shared/ui/use-active-tab-strip'
import { usePublishedHeight } from '../../shared/ui/use-published-height'
import { type WorkspaceTab, WorkspaceTabs } from '../../shared/ui/WorkspaceTabs'
import { resultsTabLabel } from '../search/tabs'
import { AnalyzeWelcome, SeedEntry } from './AnalyzeWelcome'
import { stepActiveResult, swipeDelta } from './navigation'
import { SessionPane } from './SessionPane'
import { $enteringSeed, focusSeedField } from './seed-entry'
import {
  $activeSeedId,
  $sessions,
  closeSession,
  type SeedSession,
  setActiveSeed,
} from './sessions'

/** Leave controls, scrollable floor strips and portalled dialogs to their own gestures. */
function canSwipe(event: TouchEvent<HTMLDivElement>) {
  const target = event.target
  if (!(target instanceof Element) || !event.currentTarget.contains(target))
    return false
  if (target.closest('button, input, select, textarea, a, [role="slider"]'))
    return false
  for (
    let node: Element | null = target;
    node && node !== event.currentTarget;
    node = node.parentElement
  ) {
    if (
      node.scrollWidth > node.clientWidth &&
      ['auto', 'scroll'].includes(getComputedStyle(node).overflowX)
    )
      return false
  }
  return true
}

/** Horizontal swipes over a report step through Find's results on touch. */
function useResultSwipe() {
  const start = useRef<{ x: number; y: number } | undefined>(undefined)
  return {
    onTouchStart: (event: TouchEvent<HTMLDivElement>) => {
      const touch = event.touches[0]
      start.current =
        touch && event.touches.length === 1 && canSwipe(event)
          ? { x: touch.clientX, y: touch.clientY }
          : undefined
    },
    onTouchCancel: () => {
      start.current = undefined
    },
    onTouchEnd: (event: TouchEvent) => {
      const from = start.current
      start.current = undefined
      const touch = event.changedTouches[0]
      if (!from || !touch) return
      const delta = swipeDelta(from, { x: touch.clientX, y: touch.clientY })
      if (delta !== 0) stepActiveResult(delta)
    },
  }
}

function seedTab(session: SeedSession, close: () => void): WorkspaceTab {
  const id = session.results
  const loading = session.status === 'loading' || session.status === 'pending'
  return {
    value: session.id,
    label: id === undefined ? session.seed : resultsTabLabel(id),
    title: session.seed,
    mono: id === undefined,
    icon: loading ? (
      <SpinnerGapIcon aria-hidden className="animate-spin" />
    ) : session.status === 'error' ? (
      <WarningCircleIcon
        className="text-destructive"
        aria-label="Analysis failed"
      />
    ) : null,
    close,
  }
}

/** The Analyze workspace: one tab per open seed. */
export function AnalyzeWorkspace() {
  const sessions = useStore($sessions)
  const entering = useStore($enteringSeed)
  const activeId = useStore($activeSeedId)
  const tabsRef = useRef<HTMLDivElement>(null)
  const workspaceRef = useRef<HTMLDivElement>(null)
  usePublishedHeight(tabsRef, '--seed-tabs-size', sessions.length > 0)
  const swipe = useResultSwipe()
  const active =
    sessions.find((session) => session.id === activeId) ?? sessions[0]
  const value = active?.id
  const { list, focusNext } = useActiveTabStrip(value, sessions.length)
  const waiting =
    !active?.report &&
    (active?.status === 'pending' || active?.status === 'loading')

  useLayoutEffect(() => {
    if (!value || waiting) return
    const workspace = workspaceRef.current
    // Wait until the report can scroll. A replay that keeps its old report
    // on screen never enters the waiting state and keeps the current floor.
    if (!workspace) return
    const top = workspace.getBoundingClientRect().top
    const bar = Number.parseFloat(getComputedStyle(workspace).scrollMarginTop)
    if (top < bar || top > window.innerHeight / 3)
      workspace.scrollIntoView?.({ block: 'start' })
  }, [value, waiting])

  function close(id: string) {
    focusNext.current = sessions.length > 1
    closeSession(id)
    if (sessions.length === 1) focusSeedField()
  }

  if (!value) return <AnalyzeWelcome />
  return (
    <Tabs
      ref={workspaceRef}
      value={value}
      onValueChange={setActiveSeed}
      className="min-w-0 scroll-mt-(--app-bar) gap-0"
    >
      <div
        ref={tabsRef}
        className="bg-background sticky top-(--app-bar) z-20 flex min-w-0 items-center gap-1 border-b px-2 pt-1 md:px-4"
      >
        <WorkspaceTabs
          list={list}
          name="Open seeds"
          tabs={sessions.map((session) =>
            seedTab(session, () => close(session.id))
          )}
        />
        <Button
          type="button"
          variant="ghost"
          size="sm"
          className="text-muted-foreground h-9 px-2"
          aria-controls="seed-entry"
          aria-expanded={entering}
          onClick={() => {
            if (entering) $enteringSeed.set(false)
            else focusSeedField()
          }}
          aria-label={entering ? 'Close input' : 'New seed'}
          title={entering ? 'Close input' : 'Enter another seed'}
        >
          <PlusIcon weight="bold" className={entering ? 'rotate-45' : ''} />
          <span className="hidden sm:inline">
            {entering ? 'Close input' : 'New seed'}
          </span>
        </Button>
      </div>

      <div hidden={!entering}>
        <SeedEntry />
      </div>
      <div
        className="flex min-w-0 flex-col gap-3 px-4 py-3 md:px-6 md:py-4"
        {...(active?.results !== undefined ? swipe : {})}
      >
        {sessions.map((session) => (
          <TabsContent key={session.id} value={session.id} className="mt-0">
            <SessionPane session={session} />
          </TabsContent>
        ))}
      </div>
    </Tabs>
  )
}
