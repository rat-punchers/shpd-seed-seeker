import { CaretRightIcon, NetworkIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { lazy, Suspense, useState } from 'react'
import { openSettings } from '../../app/store/mode'
import { useSummary } from './environment-status'
import { $guide, closeGuide } from './guides'

/** Beside Find's controls while other devices share the search. */
export function Environments() {
  const { standalone, summary } = useSummary()
  if (standalone) return null
  return (
    <Button
      type="button"
      variant="outline"
      onClick={() => openSettings('environments')}
      className="h-auto min-h-11 w-full flex-wrap items-center justify-start gap-x-2 gap-y-0.5 px-3 py-2"
    >
      <NetworkIcon className="size-5 text-primary" weight="duotone" />
      Environments
      <span className="ml-auto text-xs font-normal text-muted-foreground">
        {summary}
      </span>
      <CaretRightIcon className="size-3.5 text-muted-foreground" />
    </Button>
  )
}

const GuideDialog = lazy(() =>
  import('./GuideDialog').catch(() => ({ default: Unavailable }))
)

/** A deploy removes the chunks of older tabs. */
function Unavailable() {
  const open = useStore($guide, Boolean)
  return (
    <Dialog open={open} onOpenChange={closeGuide}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Couldn’t load this guide</DialogTitle>
          <DialogDescription>
            Check your connection and reload to get the latest version.
          </DialogDescription>
        </DialogHeader>
        <Button type="button" onClick={() => location.reload()}>
          Reload Seed Seeker
        </Button>
      </DialogContent>
    </Dialog>
  )
}

/** Mounted once, because guides open from Settings and Community. It stays
 * after the first use, for the closing animation. */
export function EnvironmentSetup() {
  const open = useStore($guide, Boolean)
  const [used, setUsed] = useState(open)
  if (open && !used) setUsed(true)
  return <Suspense>{used && <GuideDialog />}</Suspense>
}
