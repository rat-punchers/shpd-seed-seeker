import { Button } from '@seed-seeker/design/ui/button'
import { Tabs, TabsContent } from '@seed-seeker/design/ui/tabs'
import { TooltipProvider } from '@seed-seeker/design/ui/tooltip'
import { useStore } from '@tanstack/react-store'
import { useEffect } from 'react'
import { $nativeHost } from '../engine/native-host'
import { controller } from '../features/environments/controller'
import { EnvironmentSetup } from '../features/environments/Environments'
import { disconnectCloud } from '../features/environments/entry'
import { AppHeader } from './AppHeader'
import { SiteFooter } from './SiteFooter'
import { $mode, isWorkspace, setMode } from './store/mode'
import { preloadWorkspace, workspaces } from './workspaces'

/** Each workspace controls the transition between input and results. */
export function App() {
  const mode = useStore($mode)
  const { Content } = useStore(workspaces[mode])
  const nativeHost = useStore($nativeHost)
  const nativeBlocked =
    nativeHost.enabled &&
    (nativeHost.status === 'unauthorized' ||
      nativeHost.status === 'unreachable')
  useEffect(() => {
    if (!nativeBlocked) void preloadWorkspace(mode)
  }, [mode, nativeBlocked])
  const closed = useStore(controller, (state) =>
    state.status === 'closed'
      ? { error: state.error, cloud: Boolean(state.cloud) }
      : undefined
  )
  if (nativeBlocked)
    return (
      <main className="dungeon grid min-h-svh place-items-center">
        <div className="workbench max-w-lg space-y-3 p-6">
          <h1 className="text-lg font-semibold">
            {nativeHost.status === 'unauthorized'
              ? 'Native host locked'
              : 'Native host unreachable'}
          </h1>
          <p role="alert">{nativeHost.error}</p>
          <p>
            Open the private link printed by <code>seed-seeker serve</code> to
            connect to this host.
          </p>
        </div>
      </main>
    )
  if (closed?.error)
    return (
      <main className="dungeon grid min-h-svh place-items-center">
        <div className="workbench max-w-lg space-y-3 p-6">
          <h1 className="text-lg font-semibold">Controller disconnected</h1>
          <p role="alert">{closed.error}</p>
          {closed.cloud ? (
            <Button type="button" onClick={disconnectCloud}>
              Return to local search
            </Button>
          ) : (
            <p>
              To take control, open the private link from the running cluster
              host.
            </p>
          )}
        </div>
      </main>
    )

  return (
    <TooltipProvider delayDuration={200}>
      <Tabs
        value={mode}
        // Settings has no tab. Focusing one on the way past must not leave it.
        activationMode={mode === 'settings' ? 'manual' : 'automatic'}
        onValueChange={(value) => {
          if (isWorkspace(value)) setMode(value)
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
          Skip to{' '}
          {mode === 'find'
            ? 'search'
            : mode === 'community'
              ? 'community'
              : mode === 'settings'
                ? 'settings'
                : 'analysis'}
        </button>
        <AppHeader />
        <main
          id="workspace"
          tabIndex={-1}
          className="mx-auto w-full min-w-0 max-w-[76rem] flex-1 scroll-mt-(--app-bar) focus:outline-none"
        >
          <TabsContent
            value={mode}
            key={mode}
            className="min-h-full"
            {...(mode === 'settings' && {
              'aria-label': 'Settings',
              'aria-labelledby': undefined,
            })}
          >
            <Content />
          </TabsContent>
        </main>
        <SiteFooter />
        <EnvironmentSetup />
      </Tabs>
    </TooltipProvider>
  )
}
