import { CopyIcon } from '@phosphor-icons/react'
import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useEffect, useRef, useState } from 'react'

/** A result can still be copied when the browser denies clipboard access. */
export function CopySeedButton({
  code,
  className,
}: {
  code: string
  className?: string
}) {
  const trigger = useRef<HTMLButtonElement>(null)
  const [feedback, setFeedback] = useState<{
    code: string
    status: 'copied' | 'manual'
  }>()
  const status = feedback?.code === code ? feedback.status : undefined
  const copied = status === 'copied'

  useEffect(() => {
    if (feedback?.status !== 'copied') return
    const timer = window.setTimeout(() => setFeedback(undefined), 1_500)
    return () => window.clearTimeout(timer)
  }, [feedback])

  async function copy() {
    try {
      await navigator.clipboard.writeText(code)
      setFeedback({ code, status: 'copied' })
    } catch {
      setFeedback({ code, status: 'manual' })
    }
  }

  return (
    <>
      <Button
        ref={trigger}
        type="button"
        variant="ghost"
        size="icon-sm"
        className={className}
        aria-label={`Copy seed ${code}`}
        title={copied ? 'Copied' : 'Copy seed'}
        onClick={() => void copy()}
      >
        {copied ? <PixelCheck className="size-4 text-primary" /> : <CopyIcon />}
      </Button>
      {copied ? (
        <span role="status" className="sr-only">
          Copied {code} to the clipboard
        </span>
      ) : null}
      {status === 'manual' ? (
        <Dialog open onOpenChange={() => setFeedback(undefined)}>
          <DialogContent
            className="sm:max-w-sm"
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              trigger.current?.focus()
            }}
          >
            <DialogHeader>
              <DialogTitle>Copy seed</DialogTitle>
              <DialogDescription>
                Clipboard access is unavailable. Copy the selected code with
                your keyboard or text menu.
              </DialogDescription>
            </DialogHeader>
            <Input
              className="font-mono text-base"
              aria-label="Seed code to copy"
              readOnly
              value={code}
              onFocus={(event) => event.currentTarget.select()}
            />
          </DialogContent>
        </Dialog>
      ) : null}
    </>
  )
}
