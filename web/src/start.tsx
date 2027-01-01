import { StrictMode } from 'react'
import type { Root } from 'react-dom/client'
import { App } from './app/App'
import { readInitialRoute, syncBrowserRoute } from './app/route'
import { $mode } from './app/store/mode'
import { preloadWorkspace } from './app/workspaces'
import { initEditor } from './engine/editor'
import { $nativeHost, isNativeHost } from './engine/native-host'
import { openShareLink } from './features/advanced/share-import'
import { initAnalyze } from './features/analyze/init'
import { showSearchSetup } from './features/find/navigation'
import { initFind } from './features/find/run'

export function start(root: Root, initialUrl: URL) {
  const initialRoute = readInitialRoute(initialUrl)
  const firstWorkspace = preloadWorkspace($mode.get())

  // Query validation reads the requirements through the lean editor module, so
  // it loads before the first render; the search engine stays lazy.
  initEditor().then(
    async () => {
      await initAnalyze(initialRoute)
      if (initialRoute.queryShare) {
        await openShareLink(initialRoute.queryShare)
        // A restored results list must not hide the incoming query or its error.
        showSearchSetup()
      }
      initFind()
      if (isNativeHost() && $nativeHost.state.status === 'ready') {
        void import('./features/environments/native-environments').then(
          ({ initNativeEnvironments }) => {
            initNativeEnvironments()
          }
        )
      }
      syncBrowserRoute(initialUrl)
      await firstWorkspace
      root.render(
        <StrictMode>
          <App />
        </StrictMode>
      )
    },
    (error: unknown) =>
      root.render(
        <p role="alert" className="p-4 text-destructive">
          Seed Seeker could not load its requirement editor (
          {error instanceof Error ? error.message : String(error)}). Reload the
          page to try again.
        </p>
      )
  )
}
