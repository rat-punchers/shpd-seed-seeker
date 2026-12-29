import { createRoot } from 'react-dom/client'
import { initTheme } from './app/store/theme'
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
const enrollment = openCluster(initialUrl)
const rootElement = document.getElementById('root')
if (!rootElement) throw new Error('Root element #root not found')
const root = createRoot(rootElement)

if (enrollment) {
  const { JoinPage } = await import('./features/environments/JoinPage')
  root.render(<JoinPage {...enrollment} />)
} else {
  const { start } = await import('./start')
  start(root, initialUrl)
}
