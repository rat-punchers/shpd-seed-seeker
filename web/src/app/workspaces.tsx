import { Button } from '@seed-seeker/design/ui/button'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import type { ComponentType } from 'react'
import { AppStore } from '../shared/store/persistent'
import type { AppMode } from './store/mode'

interface Workspace {
  Content: ComponentType
}

const loading: Workspace = {
  Content: () => (
    <div
      role="status"
      className="text-muted-foreground flex min-h-48 items-center justify-center gap-2 p-6"
    >
      <Spinner className="size-5" />
      Loading workspace…
    </div>
  ),
}

const unavailable: Workspace = {
  Content: () => (
    <div
      role="alert"
      className="mx-auto flex max-w-md flex-col items-start gap-3 p-6"
    >
      <h2 className="font-semibold">Couldn’t load this workspace</h2>
      <p>Check your connection and reload to get the latest version.</p>
      <Button type="button" onClick={() => location.reload()}>
        Reload Seed Seeker
      </Button>
    </div>
  ),
}

const loaders = {
  find: () => import('./find-chunk'),
  analyze: () => import('./analyze-chunk'),
  community: () => import('./community-chunk'),
  settings: () => import('./settings-chunk'),
}

export const workspaces = {
  find: new AppStore<Workspace>(loading),
  analyze: new AppStore<Workspace>(loading),
  community: new AppStore<Workspace>(loading),
  settings: new AppStore<Workspace>(loading),
}

const pending: Partial<Record<AppMode, Promise<void>>> = {}

/** The route starts its own download alongside the editor. Visiting or
 * hovering over the other mode requests its code. */
export function preloadWorkspace(mode: AppMode): Promise<void> {
  pending[mode] ??= loaders[mode]().then(
    (workspace) => workspaces[mode].set(workspace),
    () => workspaces[mode].set(unavailable)
  )
  return pending[mode]
}
