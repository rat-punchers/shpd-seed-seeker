import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { syncNativeWorkerCount } from './app/store/query'
import { initTheme } from './app/store/theme'
import {
  $nativeHost,
  consumeNativeHostTokenHash,
  initNativeHost,
  isNativeHost,
} from './engine/native-host'
import { openCluster } from './features/environments/entry'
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
const native = isNativeHost()
if (native) {
  window.addEventListener('hashchange', () => {
    if (consumeNativeHostTokenHash(new URL(window.location.href)))
      window.location.reload()
  })
  const ready = await initNativeHost(initialUrl)
  const info = $nativeHost.state.info
  if (ready && info) syncNativeWorkerCount(info.workers)
}
const enrollment = native ? undefined : openCluster(initialUrl)
const rootElement = document.getElementById('root')
if (!rootElement) throw new Error('Root element #root not found')
const root = createRoot(rootElement)

if (enrollment) {
  const { JoinPage } = await import('./features/environments/JoinPage')
  root.render(<JoinPage {...enrollment} />)
} else if (native && $nativeHost.state.status !== 'ready') {
  const { App } = await import('./app/App')
  root.render(
    <StrictMode>
      <App />
    </StrictMode>
  )
} else {
  const { start } = await import('./start')
  start(root, initialUrl)
}
