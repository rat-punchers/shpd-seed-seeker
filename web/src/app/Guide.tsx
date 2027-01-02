import {
  BookOpenTextIcon,
  CompassIcon,
  GearSixIcon,
} from '@phosphor-icons/react'
import { PixelMap } from '@seed-seeker/design/spd/pixel-icons'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import { useEffect, useState } from 'react'
import { typingOrModal } from '../features/analyze/navigation'
import { modifierKey } from '../shared/keyboard'

const shortcuts = [
  ['Search items, a report or a map', '/'],
  ['Start, pause or resume a search', modifierKey, 'Enter'],
  ['Undo a search edit', modifierKey, 'Z'],
  ['Redo a search edit', modifierKey, 'Shift', 'Z'],
  ['Next or previous result', 'J', 'K'],
  ['Previous or next map', '[', ']'],
  ['Fit map to window', '0'],
  ['Open this guide', '?'],
]

export function Guide() {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const show = (event: KeyboardEvent) => {
      if (
        event.key !== '?' ||
        event.ctrlKey ||
        event.metaKey ||
        event.altKey ||
        event.defaultPrevented ||
        typingOrModal(event)
      )
        return
      event.preventDefault()
      setOpen(true)
    }
    window.addEventListener('keydown', show)
    return () => window.removeEventListener('keydown', show)
  }, [])

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          className="h-10 gap-2 px-2 hover:bg-white/10 hover:text-white data-[state=open]:bg-white/10 data-[state=open]:text-white sm:px-3"
          aria-label="Guide and keyboard shortcuts"
          aria-keyshortcuts="Shift+/"
          title="Guide and keyboard shortcuts (?)"
        >
          <BookOpenTextIcon aria-hidden className="size-5" />
          <span className="hidden min-[390px]:inline">Guide</span>
        </Button>
      </DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto overscroll-contain sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Seed Seeker guide</DialogTitle>
          <DialogDescription>
            Searches run on this device unless you add others in Settings.
            Screenshots, presets and seed tabs stay on this device.
          </DialogDescription>
        </DialogHeader>
        <section className="space-y-2">
          <h3 className="flex items-center gap-2 font-semibold">
            <CompassIcon aria-hidden className="text-primary size-5" />
            Find a seed
          </h3>
          <p>
            Search for an item or choose a category. Select an item to set
            upgrades and effects. Drag one item onto another to match either.
            Open <strong>More options</strong> for quests, rooms and challenges.
          </p>
          <p>
            Choose the last floor and press <strong>Find seeds</strong>.{' '}
            <strong>Pause</strong> saves your place. <strong>Resume</strong>{' '}
            continues the same search, even after a reload. Use{' '}
            <strong>Edit search</strong> to change a filter and check your
            matches first.
          </p>
          <p>
            Choose <strong>New tab</strong> to keep another set of results.{' '}
            <strong>Clear results</strong> resets just that tab. Choose{' '}
            <strong>Undo</strong> within 15 seconds to restore it.
          </p>
        </section>
        <section className="space-y-2">
          <h3 className="flex items-center gap-2 font-semibold">
            <PixelMap className="size-6" />
            Analyze a seed
          </h3>
          <p>
            Open a match, enter a seed or date, paste a seed link, or drop a
            hero stats screenshot into Analyze. Select an item for details or
            open a map to see where it is. <strong>Identities</strong> shows
            potion colors, scroll runes and ring gems. Choose{' '}
            <strong>New seed</strong> to compare runs.
          </p>
        </section>
        <section className="space-y-2">
          <h3 className="font-semibold">Community</h3>
          <p>
            Browse public searches or open a found seed in Analyze. Choose{' '}
            <strong>Help</strong> to set a CPU limit before joining. You can
            stop at any time.
          </p>
          <p>
            Choose <strong>Host a search</strong> to create a room, then run
            your search in Find. Rooms are private until you list them. Under{' '}
            <strong>Profile</strong> you can link devices for the all-time
            leaderboard.
          </p>
        </section>
        <section className="space-y-2">
          <h3 className="flex items-center gap-2 font-semibold">
            <GearSixIcon aria-hidden className="text-primary size-5" />
            Settings
          </h3>
          <p>
            Open <strong>Settings</strong> at the top of the page to choose how
            many cores to use and whether the GPU helps. Under{' '}
            <strong>Environments</strong>, add a phone, computer or server to
            your search and manage the ones already connected.
          </p>
        </section>
        <div className="border-t pt-4">
          <h3 className="mb-2 font-semibold">Keyboard shortcuts</h3>
          <dl className="grid grid-cols-[1fr_auto] items-center gap-x-3 gap-y-2">
            {shortcuts.map(([label, ...keys]) => (
              <div key={label} className="contents">
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="flex justify-end gap-1">
                  {keys.map((key) => (
                    <Kbd key={key}>{key}</Kbd>
                  ))}
                </dd>
              </div>
            ))}
          </dl>
        </div>
      </DialogContent>
    </Dialog>
  )
}
