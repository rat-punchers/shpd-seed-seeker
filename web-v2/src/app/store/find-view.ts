import { CONFIG } from '../../config'
import { enumCodec, persistentStore } from '../../shared/store/persistent'

/** The two views of Find's one saved query. */
export type FindView = 'simple' | 'advanced'

export const FIND_VIEWS: readonly FindView[] = ['simple', 'advanced']

export const $findView = persistentStore<FindView>(
  CONFIG.storageKeys.findView,
  'advanced',
  enumCodec(FIND_VIEWS, 'advanced')
)

export function setFindView(view: FindView) {
  $findView.set(view)
}

export function isFindView(value: string): value is FindView {
  return (FIND_VIEWS as readonly string[]).includes(value)
}
