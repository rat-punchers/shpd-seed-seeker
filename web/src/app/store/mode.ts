import { CONFIG } from '../../config'
import { AppStore, persistentStore } from '../../shared/store/persistent'

/** The workspaces with a tab in the site header. */
export type Workspace = 'analyze' | 'find' | 'community'

/** What the page shows. Settings sit beside the tabs. */
export type AppMode = Workspace | 'settings'

export type SettingsSection = 'performance' | 'environments'

const WORKSPACES: readonly Workspace[] = ['analyze', 'find', 'community']

export const isWorkspace = (value: string): value is Workspace =>
  (WORKSPACES as readonly string[]).includes(value)

/** Where closing Settings returns to. */
let workspace: Workspace = 'find'

// Save the workspace behind Settings, so a later visit to the home page
// does not start there.
export const $mode = persistentStore<AppMode>(CONFIG.storageKeys.mode, 'find', {
  encode: (mode) => (mode === 'settings' ? workspace : mode),
  decode: (text) => (isWorkspace(text) ? text : 'find'),
})

/** The section to bring into view, until Settings has done so. */
export const $settingsTarget = new AppStore<SettingsSection | undefined>(
  undefined
)

export function setMode(mode: AppMode) {
  const current = $mode.get()
  if (mode === 'settings' && current !== 'settings') workspace = current
  $mode.set(mode)
}

export function openSettings(section?: SettingsSection) {
  $settingsTarget.set(section)
  setMode('settings')
}

export const closeSettings = () => setMode(workspace)
