import { useStore } from '@tanstack/react-store'
import { isNativeHost } from '../../engine/native-host'
import { AppStore } from '../../shared/store/persistent'
import type { HelperStatus } from './helper'
import { $nativeHelper } from './native-environments'
import { nativeHelperStatus } from './native-protocol'

export interface Helping {
  /** The private host. Cloud rooms and the native engine do not name one. */
  origin?: string
  status: HelperStatus
}

/** This tab's CPU lent to another device. */
export const $browserHelper = new AppStore<Helping | undefined>(undefined)

/** The search this device is lending its CPU to, if any. */
export function useHelping(): Helping | undefined {
  const browser = useStore($browserHelper)
  const native = useStore($nativeHelper)
  if (isNativeHost()) return native && { status: nativeHelperStatus(native) }
  return browser
}
