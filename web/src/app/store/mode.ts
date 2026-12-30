import { CONFIG } from '../../config'
import { enumCodec, persistentStore } from '../../shared/store/persistent'

/** The workspace selected in the site header. */
export type AppMode = 'analyze' | 'find' | 'community'

export const APP_MODES: readonly AppMode[] = ['analyze', 'find', 'community']

export const $mode = persistentStore<AppMode>(
  CONFIG.storageKeys.mode,
  'find',
  enumCodec(APP_MODES, 'find')
)

export function setMode(mode: AppMode) {
  $mode.set(mode)
}

export function isAppMode(value: string): value is AppMode {
  return (APP_MODES as readonly string[]).includes(value)
}
