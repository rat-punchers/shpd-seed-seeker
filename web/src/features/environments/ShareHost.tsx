import { BroadcastIcon, CopyIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useRef, useState } from 'react'
import { controller } from './controller'
import { JOIN_PATH } from './protocol'

export function ShareHost() {
  const { status, error } = useStore(controller)
  const field = useRef<HTMLInputElement>(null)
  const [copy, setCopy] = useState('Copy')
  if (status !== 'online')
    return (
      <p role="status" className="text-warning">
        {error ?? 'Connecting to the cluster…'}
      </p>
    )
  const link = new URL(JOIN_PATH, location.origin).href
  const host = location.hostname.toLowerCase()
  const loopback =
    host.startsWith('127.') ||
    host === 'localhost' ||
    host === '::1' ||
    host === '[::1]'

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link)
      setCopy('Copied')
    } catch {
      field.current?.focus()
      field.current?.select()
      let copied = false
      try {
        copied = document.execCommand('copy')
      } catch {
        copied = false
      }
      setCopy(copied ? 'Copied' : 'Selected')
    }
  }

  return (
    <section aria-label="Add helpers" className="grid min-w-0 gap-3">
      <div className="flex items-center gap-2">
        <BroadcastIcon aria-hidden className="size-5 text-primary" />
        <h3 className="font-semibold">
          {loopback ? 'Local only' : 'Broadcasting on LAN & tailnet'}
        </h3>
      </div>
      {loopback ? (
        <p className="text-warning">
          Only this computer can reach this address. Restart the host without{' '}
          <code>--host 127.0.0.1</code> to broadcast to other devices.
        </p>
      ) : (
        <p>
          Other Seed Seeker apps and <code>seed-seeker --cluster-worker</code>{' '}
          on your LAN or tailnet discover this host automatically. Browser
          helpers can open:
        </p>
      )}
      <div className="flex min-w-0 gap-2">
        <Input
          ref={field}
          readOnly
          value={link}
          aria-label="Helper join URL"
          onFocus={(event) => event.target.select()}
          className="h-10 min-w-0 flex-1 font-mono text-xs"
        />
        <Button onClick={copyLink}>
          <CopyIcon aria-hidden />
          {copy}
        </Button>
      </div>
    </section>
  )
}
