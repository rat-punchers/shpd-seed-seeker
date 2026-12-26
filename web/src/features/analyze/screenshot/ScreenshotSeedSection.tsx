import { ImageIcon, LockSimpleIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { type ChangeEvent, useRef } from 'react'
import { ScreenshotScanDialog } from './ScreenshotScanDialog'
import { readScreenshotFiles } from './store'
import { useScreenshotPasteDrop } from './use-screenshot-paste-drop'

/** Pick a screenshot here, or paste or drop it anywhere in Analyze. */
export function ScreenshotSeedSection({ active }: { active: boolean }) {
  const fileInputRef = useRef<HTMLInputElement>(null)
  useScreenshotPasteDrop(active)

  function onFileChange(event: ChangeEvent<HTMLInputElement>) {
    const files = event.currentTarget.files
    if (files?.length) void readScreenshotFiles(files)
    // The same file can be chosen again after a failed or cancelled scan.
    event.currentTarget.value = ''
  }

  const pickScreenshot = () => fileInputRef.current?.click()

  return (
    <section aria-label="Read from a screenshot" className="grid gap-2">
      <Button
        type="button"
        variant="ghost"
        aria-describedby="screenshot-privacy"
        className="h-auto w-full justify-start gap-3 px-2 py-2 text-left whitespace-normal"
        onClick={pickScreenshot}
      >
        <ImageIcon
          className="size-6 text-primary"
          weight="duotone"
          aria-hidden
        />
        <span className="min-w-0">
          <span className="block">Open screenshot</span>{' '}
          <span className="block text-sm font-normal text-muted-foreground">
            Paste or drop a hero stats screenshot.
          </span>
        </span>
      </Button>
      <p
        id="screenshot-privacy"
        className="flex items-center gap-1.5 pl-2 text-xs text-muted-foreground"
      >
        <LockSimpleIcon aria-hidden className="size-3.5 shrink-0" />
        Screenshots stay on this device.
      </p>
      <input
        ref={fileInputRef}
        type="file"
        accept="image/*"
        hidden
        onChange={onFileChange}
      />
      <ScreenshotScanDialog onPickAnother={pickScreenshot} />
    </section>
  )
}
