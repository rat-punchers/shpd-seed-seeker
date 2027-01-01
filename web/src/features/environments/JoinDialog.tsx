import {
  LinkBreakIcon,
  PlugsConnectedIcon,
  QrCodeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import clusterEngine from '../../generated/cluster-engine.json'
import { controller } from './controller'
import type { Enrollment } from './entry'
import { HelperStats } from './HelperStats'
import { HostPanel } from './HostPanel'
import { JoinPage } from './JoinPage'
import {
  $nativeHelper,
  joinNativePublicRoom,
  leaveNativeRole,
} from './native-environments'
import { nativeHelperStatus, parseNativeJoinLink } from './native-protocol'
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

function NativeRoomJoin({
  room,
  joinToken,
}: {
  room: string
  joinToken: string
}) {
  const helper = useStore($nativeHelper)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()

  async function run(task: () => Promise<unknown>) {
    setBusy(true)
    setError(undefined)
    try {
      await task()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Request failed.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="grid min-w-0 gap-4 text-sm">
      {helper ? (
        <HelperStats status={nativeHelperStatus(helper)} />
      ) : (
        <p>
          This host machine will join the room and test seeds for this search.
        </p>
      )}
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
      <p className="text-muted-foreground">
        Runs on the host machine. Closing this dialog keeps helping.
      </p>
      {helper ? (
        <Button
          variant="outline"
          size="lg"
          disabled={busy}
          onClick={() => void run(leaveNativeRole)}
        >
          <LinkBreakIcon aria-hidden /> Stop helping
        </Button>
      ) : (
        <Button
          size="lg"
          disabled={busy}
          onClick={() => void run(() => joinNativePublicRoom(room, joinToken))}
        >
          <PlugsConnectedIcon aria-hidden /> Start helping
        </Button>
      )}
    </div>
  )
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
  const native = isNativeHost()
  const controllerStatus = useStore(controller, (state) => state.status)
  const [network, setNetwork] = useState<string | undefined>(
    privateNetwork ? '' : undefined
  )
  const [scanning, setScanning] = useState(false)
  const [paste, setPaste] = useState('')
  const [error, setError] = useState('')
  const engine = clusterEngine.wasm
  const origin = location.origin
  const [nativeRoom, setNativeRoom] = useState<
    { room: string; joinToken: string } | undefined
  >(native && room ? { room: room.room, joinToken: room.joinToken } : undefined)
  const [selected, setSelected] = useState<Enrollment | undefined>(
    !native && room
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
    if (native) {
      const parsed = parseNativeJoinLink(value)
      setPaste('')
      if (parsed) {
        setError('')
        setNativeRoom(parsed)
      } else {
        setNetwork(value)
      }
      return
    }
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
          native && controllerStatus !== 'standalone' ? (
            <HostPanel />
          ) : (
            <>
              <DialogHeader>
                <DialogTitle>Connect to a private host</DialogTitle>
                <DialogDescription>
                  Keep controller links private. They give access to your
                  search.
                </DialogDescription>
              </DialogHeader>
              <PrivateNetwork initial={network} />
            </>
          )
        ) : (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">
                {room?.title ??
                  (selected || nativeRoom
                    ? 'Join as a helper'
                    : 'Join by link')}
              </DialogTitle>
              <DialogDescription className="wrap-anywhere">
                {selected || nativeRoom
                  ? room && !room.searching
                    ? 'This room is idle. Your device will wait for the host to start a search.'
                    : (room?.summary?.target ??
                      'Choose how much CPU this device can share.')
                  : 'Paste an invitation or scan a Seed Seeker QR code.'}
              </DialogDescription>
            </DialogHeader>
            {native && nativeRoom ? (
              <NativeRoomJoin {...nativeRoom} />
            ) : selected ? (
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
