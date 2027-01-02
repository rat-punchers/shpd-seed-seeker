import { openSettings } from '../../app/store/mode'
import { AppStore } from '../../shared/store/persistent'
import { controller } from './controller'

/** Each guide sets up one kind of connection. The map in Settings shows the
 * result. */
export type EnvironmentGuide = 'add' | 'remote' | 'help' | 'control' | 'sharing'

export interface OpenGuide {
  guide: EnvironmentGuide
  /** A link already pasted elsewhere. Never stored beyond the open guide. */
  address?: string
}

export const $guide = new AppStore<OpenGuide | undefined>(undefined)

// Losing the room replaces the page. Its guide must not return with it.
controller.subscribe(({ status }) => {
  if (status === 'closed') closeGuide()
})

let opener: HTMLElement | undefined

export function openGuide(guide: EnvironmentGuide, address?: string) {
  if (!$guide.state)
    opener =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : undefined
  $guide.set({ guide, address })
}

export const closeGuide = () => $guide.set(undefined)

/** Finish a guide on the map, where the new connection shows up. */
export function showDevices() {
  opener = undefined
  closeGuide()
  openSettings('environments')
}

/** Guides open from several places, so Radix has no trigger to refocus. */
export function restoreOpenerFocus() {
  if (opener?.isConnected) opener.focus()
  opener = undefined
}
