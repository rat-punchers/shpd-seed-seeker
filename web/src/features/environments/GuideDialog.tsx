import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import { AddDevice } from './AddDevice'
import { CommunityShare } from './CommunityShare'
import {
  $guide,
  closeGuide,
  type EnvironmentGuide,
  type OpenGuide,
  restoreOpenerFocus,
} from './guides'
import { HelpSetup } from './HelpSetup'
import { NativeControlSetup, NativeHelpSetup } from './NativeSetup'
import { RemoteSetup } from './RemoteSetup'

const titles: Record<EnvironmentGuide, { title: string; description: string }> =
  {
    add: {
      title: 'Add a device',
      description: 'It tests its own share of seeds. Matches appear here.',
    },
    remote: {
      title: 'Search on another machine',
      description: 'It does the work. You control it from this browser.',
    },
    help: {
      title: 'Help another device',
      description: 'Lend this device’s CPU to a search running somewhere else.',
    },
    control: {
      title: 'Control another host',
      description: 'Run this machine’s searches through an existing cluster.',
    },
    sharing: {
      title: 'Who can join',
      description: 'Manage your private link, or open the search to everyone.',
    },
  }

export default function GuideDialog() {
  const open = useStore($guide)
  // Keep the guide in place while the dialog fades out.
  const [shown, setShown] = useState(open)
  if (open && open !== shown) setShown(open)
  if (!shown) return null
  const { title, description } = titles[shown.guide]
  return (
    <Dialog
      open={Boolean(open)}
      onOpenChange={(next) => {
        if (!next) closeGuide()
      }}
    >
      <DialogContent
        className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto overscroll-contain p-4 sm:max-w-xl sm:p-6"
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          restoreOpenerFocus()
          // Forget any pasted link along with the guide.
          setShown(undefined)
        }}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <Guide {...shown} />
      </DialogContent>
    </Dialog>
  )
}

function Guide({ guide, address }: OpenGuide) {
  if (guide === 'add') return <AddDevice />
  if (guide === 'remote') return <RemoteSetup initial={address} />
  if (guide === 'sharing') return <CommunityShare />
  if (guide === 'control') return <NativeControlSetup initial={address} />
  return isNativeHost() ? (
    <NativeHelpSetup initial={address} />
  ) : (
    <HelpSetup initial={address} />
  )
}
