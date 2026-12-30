import { CopyIcon, PlusIcon, QrCodeIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { QRCodeSVG } from 'qrcode.react'
import { useEffect, useRef, useState } from 'react'
import { formatDuration } from '../../shared/format'
import { controller } from './controller'
import { type Invitation, JOIN_PATH, MAX_PEERS } from './protocol'

function PairingLink({ invite }: { invite: Invitation }) {
  const field = useRef<HTMLInputElement>(null)
  const [copy, setCopy] = useState('Copy')
  const [now, setNow] = useState(Date.now)
  const link = new URL(`${JOIN_PATH}#join=${invite.token}`, location.origin)
    .href
  useEffect(() => {
    if (invite.expiresAt <= Date.now()) return
    const timer = setInterval(() => {
      const current = Date.now()
      setNow(current)
      if (current >= invite.expiresAt) clearInterval(timer)
    }, 1_000)
    return () => clearInterval(timer)
  }, [invite.expiresAt])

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

  const remaining = invite.expiresAt - now
  if (remaining <= 0)
    return (
      <div className="flex flex-wrap items-center justify-between gap-2">
        This link expired.
        <Button onClick={() => controller.send({ type: 'invite' })}>
          New link
        </Button>
      </div>
    )
  const host = location.hostname.toLowerCase()
  const loopback =
    host.startsWith('127.') ||
    host === 'localhost' ||
    host === '::1' ||
    host === '[::1]'
  return (
    <section aria-label="Pair device" className="grid min-w-0 gap-3">
      <div className="flex items-center justify-between gap-2">
        <h3 className="flex items-center gap-2 font-semibold">
          <QrCodeIcon aria-hidden className="size-5" /> Pair device
        </h3>
        <span className="text-xs tabular-nums text-muted-foreground">
          Expires in {formatDuration(remaining)}
        </span>
      </div>
      {loopback ? (
        <p className="text-warning">
          Only this computer can use this link. Restart the host with a LAN or
          tailnet address to pair another device.
        </p>
      ) : (
        <QRCodeSVG
          className="mx-auto"
          title="One-time pairing link"
          value={link}
          size={176}
          marginSize={4}
        />
      )}
      <p>
        Pair one trusted device to receive queries and send back matches. Open
        the link in its browser, or paste the original link into Environments in
        the app.
      </p>
      <div className="flex min-w-0 gap-2">
        <Input
          ref={field}
          readOnly
          value={link}
          aria-label="Pairing link"
          onFocus={(event) => event.target.select()}
          className="h-10 min-w-0 flex-1 font-mono text-xs"
        />
        <Button onClick={copyLink}>
          <CopyIcon aria-hidden />
          {copy}
        </Button>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="text-xs text-muted-foreground">
          On a server, run <code>seed-seeker --cluster-worker</code> and paste
          the link.
        </p>
        <Button
          size="sm"
          variant="outline"
          onClick={() => controller.send({ type: 'revoke' })}
        >
          Revoke link
        </Button>
      </div>
    </section>
  )
}

export function PairDevice() {
  const { status, invite, peers, error } = useStore(controller)
  if (status !== 'online')
    return (
      <p role="status" className="text-warning">
        {error ?? 'Connecting to the cluster…'}
      </p>
    )
  if (invite) return <PairingLink key={invite.token} invite={invite} />
  if (peers.length >= MAX_PEERS)
    return <p>Forget an environment before pairing another device.</p>
  return (
    <Button
      type="button"
      className="w-full"
      onClick={() => controller.send({ type: 'invite' })}
    >
      <PlusIcon weight="bold" /> Pair device
    </Button>
  )
}
