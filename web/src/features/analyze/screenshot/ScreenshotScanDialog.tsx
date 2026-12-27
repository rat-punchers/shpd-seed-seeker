import {
  ImageIcon,
  SpinnerGapIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useRef } from 'react'
import { focusSeedField } from '../seed-entry'
import { ScreenshotSeedPicker } from './ScreenshotSeedPicker'
import {
  $screenshotScan,
  dismissScreenshotScan,
  type ScreenshotScan,
} from './store'

/** Reading progress, errors, and the choice of seeds for one screenshot. */
export function ScreenshotScanDialog({
  onPickAnother,
}: {
  onPickAnother: () => void
}) {
  const scan = useStore($screenshotScan)
  const returnFocus = useRef<HTMLElement | null>(null)
  const manual = useRef(false)

  return (
    <Dialog
      open={scan !== null}
      onOpenChange={(open) => {
        if (!open) dismissScreenshotScan()
      }}
    >
      <DialogContent
        aria-busy={scan?.status === 'reading'}
        showCloseButton={scan?.status !== 'dropping'}
        className="flex max-h-[calc(100dvh-2rem)] flex-col gap-4 overflow-y-auto p-4 sm:max-w-lg sm:p-5"
        onOpenAutoFocus={(event) => {
          const previous = document.activeElement
          returnFocus.current =
            previous instanceof HTMLElement ? previous : null
          // Keep focus stable through the read, without opening a phone keyboard.
          event.preventDefault()
          if (event.currentTarget instanceof HTMLElement)
            event.currentTarget.focus()
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          // An analysis may have scrolled the new report into view already.
          if (manual.current) focusSeedField()
          else returnFocus.current?.focus({ preventScroll: true })
          manual.current = false
        }}
      >
        <ScanBody
          scan={scan}
          onPickAnother={onPickAnother}
          onEnterManually={() => {
            manual.current = true
            dismissScreenshotScan()
          }}
        />
      </DialogContent>
    </Dialog>
  )
}

/** Retain the preview for the exit animation only, until the body unmounts. */
function ScanBody({
  scan,
  onPickAnother,
  onEnterManually,
}: {
  scan: ScreenshotScan | null
  onPickAnother: () => void
  onEnterManually: () => void
}) {
  const lastScan = useRef(scan)
  if (scan) lastScan.current = scan
  const shown = scan ?? lastScan.current
  if (!shown) return null

  switch (shown.status) {
    case 'dropping':
      return (
        <>
          <DialogHeader className="pr-0">
            <DialogTitle>Drop screenshot</DialogTitle>
            <DialogDescription>
              Release anywhere to read the seed codes on this device.
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col items-center gap-2 rounded-sm border-2 border-dashed border-ring bg-accent/40 px-3 py-8 text-center">
            <ImageIcon
              className="size-10 text-primary"
              weight="duotone"
              aria-hidden
            />
            Hero stats screenshot
          </div>
        </>
      )
    case 'reading':
      return (
        <>
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <SpinnerGapIcon
                className="size-5 animate-spin text-primary"
                aria-hidden
              />
              Reading screenshot
            </DialogTitle>
            <DialogDescription>Looking for seed codes…</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <DialogClose asChild>
              <Button type="button" variant="outline">
                Cancel
              </Button>
            </DialogClose>
          </DialogFooter>
        </>
      )
    case 'error':
      return (
        <>
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2" aria-live="polite">
              <WarningCircleIcon
                className="size-5 shrink-0 text-warning"
                aria-hidden
              />
              {shown.title}
            </DialogTitle>
            <DialogDescription>{shown.message}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={onEnterManually}>
              Enter seed manually
            </Button>
            <Button type="button" onClick={onPickAnother}>
              <ImageIcon data-icon="inline-start" />
              Try another screenshot
            </Button>
          </DialogFooter>
        </>
      )
    case 'found':
      return <ScreenshotSeedPicker seeds={shown.seeds} />
  }
}
