import { CheckIcon, CopyIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useEffect, useRef, useState } from 'react'

/** A command or link to take to another device. */
export function CopyField({ label, value }: { label: string; value: string }) {
  const field = useRef<HTMLInputElement>(null)
  const [result, setResult] = useState<'Copied' | 'Selected'>()

  useEffect(() => {
    if (!result) return
    const timer = setTimeout(() => setResult(undefined), 2_000)
    return () => clearTimeout(timer)
  }, [result])

  async function copy() {
    try {
      await navigator.clipboard.writeText(value)
      setResult('Copied')
    } catch {
      // Plain HTTP hosts have no clipboard API. At worst, leave the text
      // selected for Ctrl/Cmd+C.
      field.current?.focus()
      field.current?.select()
      let copied = false
      try {
        copied = document.execCommand('copy')
      } catch {
        copied = false
      }
      setResult(copied ? 'Copied' : 'Selected')
    }
  }

  return (
    <div className="flex min-w-0 gap-2">
      <Input
        ref={field}
        readOnly
        value={value}
        aria-label={label}
        onFocus={(event) => event.target.select()}
        className="h-10 min-w-0 flex-1 font-mono text-xs"
      />
      <Button
        type="button"
        variant="outline"
        aria-label={`Copy ${label.toLowerCase()}`}
        onClick={copy}
      >
        {result === 'Copied' ? (
          <CheckIcon aria-hidden />
        ) : (
          <CopyIcon aria-hidden />
        )}
        <span aria-live="polite">{result ?? 'Copy'}</span>
      </Button>
    </div>
  )
}
