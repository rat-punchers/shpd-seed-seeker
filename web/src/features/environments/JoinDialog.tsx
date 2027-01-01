import { QrCodeIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useState } from 'react'
import clusterEngine from '../../generated/cluster-engine.json'
import type { Enrollment } from './entry'
import { JoinPage } from './JoinPage'
import { PrivateNetwork } from './PrivateNetwork'
import { privateTarget } from './private-host'
import {
  JOIN_PATH,
  type PublicSearchListing,
  validRoom,
  validToken,
} from './protocol'
import { QrScannerDialog } from './QrScanner'

function parseJoinLink(
  input: string,
  origin: string,
  engine: string
): Enrollment | string {
  let url: URL
  try {
    url = new URL(input.trim())
  } catch {
    return 'Paste a full pairing link starting with https:// or http://.'
  }
  if (url.origin !== origin)
    return `This browser tab can only open links for ${new URL(origin).host}. Open external links directly in your browser.`
  if (url.pathname !== JOIN_PATH) return 'That link is not a cluster join link.'
  const roomParam = url.searchParams.get('room')
  const room = roomParam ? (validRoom(roomParam) ? roomParam : null) : undefined
  if (room === null) return 'That link has an invalid room ID.'
  const params = new URLSearchParams(url.hash.slice(1))
  const token = params.get('join') ?? ''
  if (!validToken(token)) return 'That link is missing a valid join token.'
  return {
    endpoint: { origin, engine, ...(room ? { room } : {}) },
    invitation: token,
  }
}

export function JoinDialog({
  room,
  onClose,
  privateNetwork = false,
}: {
  privateNetwork?: boolean
  room?: PublicSearchListing
  onClose: () => void
}) {
  const [network, setNetwork] = useState<string | undefined>(
    privateNetwork ? '' : undefined
  )
  const [scanning, setScanning] = useState(false)
  const [paste, setPaste] = useState('')
  const [error, setError] = useState('')
  const engine = clusterEngine.wasm
  const origin = location.origin
  const [selected, setSelected] = useState<Enrollment | undefined>(
    room
      ? {
          endpoint: { origin, engine, room: room.room },
          invitation: room.joinToken,
        }
      : undefined
  )
  function closeDialog() {
    setPaste('')
    setError('')
    setScanning(false)
    onClose()
  }

  function openLink(value: string) {
    setScanning(false)
    const target = privateTarget(value)
    if (typeof target !== 'string' && target.url.origin !== origin) {
      setPaste('')
      setNetwork(value)
      return
    }
    const result = parseJoinLink(value, origin, engine)
    setPaste('')
    if (typeof result === 'string') setError(result)
    else {
      setError('')
      setSelected(result)
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) closeDialog()
      }}
    >
      <DialogContent className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto overscroll-contain sm:max-w-lg">
        {network !== undefined ? (
          <>
            <DialogHeader>
              <DialogTitle>Connect to a private host</DialogTitle>
              <DialogDescription>
                Keep controller links private. They give access to your search.
              </DialogDescription>
            </DialogHeader>
            <PrivateNetwork initial={network} />
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">
                {room?.title ??
                  (selected ? 'Join as a helper' : 'Join by link')}
              </DialogTitle>
              <DialogDescription className="wrap-anywhere">
                {selected
                  ? room && !room.searching
                    ? 'This room is idle. Your device will wait for the host to start a search.'
                    : (room?.summary?.target ??
                      'Choose how much CPU this device can share.')
                  : 'Paste an invitation or scan a Seed Seeker QR code.'}
              </DialogDescription>
            </DialogHeader>
            {selected ? (
              <JoinPage {...selected} embedded onBack={closeDialog} />
            ) : (
              <form
                className="grid min-w-0 gap-3"
                onSubmit={(event) => {
                  event.preventDefault()
                  openLink(paste)
                }}
              >
                <label htmlFor="paste-link" className="font-semibold">
                  Invitation link
                </label>
                <Input
                  id="paste-link"
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  className="min-w-0 text-base"
                  placeholder="https://…/join?room=…"
                  value={paste}
                  onChange={(event) => {
                    setPaste(event.target.value)
                    setError('')
                  }}
                />
                {error && (
                  <p role="alert" className="text-warning">
                    {error}
                  </p>
                )}
                <div className="grid grid-cols-2 gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => setScanning(true)}
                  >
                    <QrCodeIcon aria-hidden /> Scan QR
                  </Button>
                  <Button type="submit" disabled={!paste.trim()}>
                    Open link
                  </Button>
                </div>
                <QrScannerDialog
                  open={scanning}
                  onOpenChange={setScanning}
                  onScan={openLink}
                />
              </form>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
