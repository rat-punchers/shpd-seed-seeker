import { Tabs, TabsContent } from '@seed-seeker/design/ui/tabs'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { useStore } from '@tanstack/react-store'
import { useEffect } from 'react'
import { AppHeader } from './AppHeader'
import { SiteFooter } from './SiteFooter'
import { $mode, isAppMode, setMode } from './store/mode'
import { preloadWorkspace, workspaces } from './workspaces'

/** Each workspace controls the transition between input and results. */
export function App() {
  const mode = useStore($mode)
  const { Content } = useStore(workspaces[mode])
  useEffect(() => {
    void preloadWorkspace(mode)
  }, [mode])

  return (
    <TooltipProvider delayDuration={200}>
      <Tabs
        value={mode}
        onValueChange={(value) => {
          if (isAppMode(value)) setMode(value)
        }}
        className="dungeon min-h-svh w-full gap-0"
      >
        <button
          type="button"
          onClick={() => {
            const workspace = document.getElementById('workspace')
            workspace?.focus({ preventScroll: true })
            workspace?.scrollIntoView({ block: 'start' })
          }}
          className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:bg-popover focus:p-3"
        >
          Skip to {mode === 'find' ? 'search' : 'analysis'}
        </button>
        <AppHeader />
        <main
          id="workspace"
          tabIndex={-1}
          className="mx-auto w-full min-w-0 max-w-[76rem] flex-1 scroll-mt-(--app-bar) focus:outline-none"
        >
          <TabsContent value={mode} key={mode} className="min-h-full">
            <Content />
          </TabsContent>
        </main>
        <SiteFooter />
      </Tabs>
    </TooltipProvider>
  )
}
