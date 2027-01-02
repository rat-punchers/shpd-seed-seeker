import { QrCodeIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { QRCodeSVG } from 'qrcode.react'
import { useEffect, useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import { CopyField } from './CopyField'
import { controller } from './controller'
import { startCloudCluster } from './entry'
import { communityShareLink } from './native-protocol'

const INVITE_TIMEOUT_MS = 10_000

/** One step from a solo search to a code another device can scan. */
export function RoomInvite() {
  const { status, room, community, nativeInviteLink } = useStore(controller)
  const [step, setStep] = useState<'idle' | 'room' | 'code'>('idle')
  const [error, setError] = useState<string>()
  const online = status === 'online'
  const invited = Boolean(community?.invite)
  // A returning host learns how its room is shared only after connecting.
  // Inviting before that could take a public room off Community.
  const known = status === 'standalone' || (online && Boolean(community))

  useEffect(() => {
    if (step === 'idle') return
    if (invited) {
      setStep('idle')
      return
    }
    if (step === 'room') {
      if (!online) return
      controller.send({
        type: 'community',
        enabled: true,
        listed: false,
        title: community?.title || 'Community seed hunt',
      })
      setStep('code')
      return
    }
    const timer = setTimeout(() => {
      setStep('idle')
      setError('The code took too long to arrive. Try again.')
    }, INVITE_TIMEOUT_MS)
    return () => clearTimeout(timer)
  }, [step, online, invited, community?.title])

  async function create() {
    setError(undefined)
    setStep('room')
    if (controller.state.status !== 'standalone') return
    try {
      await startCloudCluster()
    } catch (err) {
      setStep('idle')
      setError(
        err instanceof Error ? err.message : 'Could not create a joining code.'
      )
    }
  }

  if (invited && room) {
    const link = communityShareLink(
      isNativeHost(),
      nativeInviteLink,
      location.origin,
      room,
      community?.invite?.token
    )
    return (
      <section
        aria-label="Joining code"
        className="grid min-w-0 items-center gap-4 sm:grid-cols-[auto_minmax(0,1fr)]"
      >
        <div className="justify-self-center border bg-white p-1">
          <QRCodeSVG
            value={link}
            size={176}
            marginSize={2}
            title="Joining QR code"
          />
        </div>
        <div className="grid min-w-0 gap-3">
          <p>
            <strong>On a phone or tablet,</strong> point the camera at the code
            and open the link.
          </p>
          <div className="grid min-w-0 gap-1.5">
            <p>
              <strong>On a computer,</strong> open this link in a browser.
            </p>
            <CopyField label="Joining link" value={link} />
          </div>
          <p className="text-xs text-muted-foreground">
            Then confirm there to start helping. Anyone with the link can join.
          </p>
        </div>
        <details className="min-w-0 sm:col-span-2">
          <summary className="text-xs font-semibold text-muted-foreground">
            Add a server from its terminal
          </summary>
          <div className="mt-2">
            <CopyField
              label="Helper command"
              value={`seed-seeker --cluster-worker --host '${link}'`}
            />
          </div>
        </details>
      </section>
    )
  }

  return (
    <section className="stone grid min-w-0 gap-3 border bg-card p-4">
      <div className="grid gap-1">
        <h3 className="flex items-center gap-2 font-semibold">
          <QrCodeIcon aria-hidden className="size-5 text-primary" />
          From anywhere, with a code
        </h3>
        <p className="text-muted-foreground">
          Opens in any browser. Nothing to install. Your search stays private to
          the devices you invite.
        </p>
      </div>
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
      <Button
        type="button"
        size="lg"
        variant={isNativeHost() ? 'outline' : 'default'}
        disabled={step !== 'idle' || !known}
        onClick={() => void create()}
      >
        <QrCodeIcon aria-hidden />
        {step === 'idle' ? 'Create a joining code' : 'Creating a code…'}
      </Button>
    </section>
  )
}
