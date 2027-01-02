import { useStore } from '@tanstack/react-store'
import { isNativeHost } from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import type { HelperStatus } from './helper'
import { $nativeHelper } from './native-environments'
import { nativeHelperStatus } from './native-protocol'

export interface Helping {
  /** Unknown when the native engine joined, which only reports its own name. */
  host?: string
  status: HelperStatus
}

/** This tab's CPU lent to a private host. */
export const $privateHelper = new AppStore<Helping | undefined>(undefined)

/** The search this device is lending its CPU to, if any. */
export function useHelping(): Helping | undefined {
  const browser = useStore($privateHelper)
  const native = useStore($nativeHelper)
  if (isNativeHost()) return native && { status: nativeHelperStatus(native) }
  return browser
}
