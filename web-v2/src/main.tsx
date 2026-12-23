import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './app/App'
import { readInitialRoute, syncBrowserRoute } from './app/route'
import { $mode } from './app/store/mode'
import { initTheme } from './app/store/theme'
import { preloadWorkspace } from './app/workspaces'
import { initEditor } from './engine/editor'
import { openShareLink } from './features/advanced/share-import'
import { initAnalyze } from './features/analyze/init'
import { showSearchSetup } from './features/find/navigation'
import { initFind } from './features/find/run'
import './index.css'

// A tap can leave :focus-visible on a tab after the workspace changes.
// Track actual input so a keyboard on the same phone still gets focus rings.
document.addEventListener(
  'pointerdown',
  (event) => {
    document.documentElement.toggleAttribute(
      'data-touch',
      event.pointerType === 'touch'
    )
  },
  true
)
document.addEventListener(
  'keydown',
  () => document.documentElement.removeAttribute('data-touch'),
  true
)

initTheme()
const initialUrl = new URL(window.location.href)
const initialRoute = readInitialRoute(initialUrl)
const firstWorkspace = preloadWorkspace($mode.get())

const rootElement = document.getElementById('root')
if (!rootElement) throw new Error('Root element #root not found')
const root = createRoot(rootElement)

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
