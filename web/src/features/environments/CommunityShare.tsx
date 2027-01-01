import {
  ArrowsClockwiseIcon,
  CopyIcon,
  GlobeHemisphereWestIcon,
  LinkIcon,
  QrCodeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { QRCodeSVG } from 'qrcode.react'
import { useEffect, useRef, useState } from 'react'
import { SHPD_VERSION } from '../../engine/constants'
import { isNativeHost } from '../../engine/native-host'
import { useSearchRunning } from '../search/use-search-running'
import { controller } from './controller'
import { communityShareLink } from './native-protocol'
import { MAX_TITLE, validTitle } from './protocol'

export { communityShareLink }

export function CommunityShare() {
  const { status, cloud, room, community, nativeInviteLink } =
    useStore(controller)
  const searching = useSearchRunning()
  const field = useRef<HTMLInputElement>(null)
  const [title, setTitle] = useState(community?.title ?? '')
  const [copy, setCopy] = useState('Copy')
  const [showQr, setShowQr] = useState(false)

  useEffect(() => {
    if (community?.title) setTitle(community.title)
  }, [community?.title])

  if (!cloud || !room || status !== 'online') return null

  const active = Boolean(community?.invite)
  const listed = Boolean(community?.listed)
  const link = communityShareLink(
    isNativeHost(),
    nativeInviteLink,
    location.origin,
    room,
    community?.invite?.token
  )

  function share(mode: 'private' | 'link' | 'public', rotate = false) {
    controller.send({
      type: 'community',
      enabled: mode !== 'private',
      rotate,
      listed: mode === 'public',
      title: validTitle(title) ? title.trim() : 'Community seed hunt',
      searching,
    })
    setCopy('Copy')
    if (mode === 'private') setShowQr(false)
  }

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link)
      setCopy('Copied')
    } catch {
      field.current?.focus()
      field.current?.select()
      setCopy('Selected')
    }
  }

  return (
    <section
      aria-label="Community helping"
      className="stone grid min-w-0 gap-3 border bg-card p-3"
    >
      <div className="grid min-w-0 gap-2">
        <h3 className="flex items-center gap-2 font-semibold">
          <GlobeHemisphereWestIcon
            aria-hidden
            className="size-5 text-primary"
          />
          {listed ? 'Listed in Community' : 'Invite the community'}
        </h3>
        <p className="text-xs text-muted-foreground">
          Listing lets anyone join, and Seed Guild volunteers help
          automatically. Everyone can see your targets, progress and three
          latest codes. Shared codes stay public after you unlist. They expire
          when Seed Seeker switches from Shattered Pixel Dungeon {SHPD_VERSION}{' '}
          to another version.
        </p>
        <Input
          aria-label="Public search title"
          value={title}
          maxLength={MAX_TITLE}
          placeholder="Optional title for your search"
          onChange={(event) => setTitle(event.target.value)}
          className="h-10 min-w-0 text-base sm:text-sm"
        />
        <div className="flex flex-wrap gap-2">
          {listed && (
            <Button
              type="button"
              variant="outline"
              className="grow"
              onClick={() => share('private')}
            >
              Unlist and disable link
            </Button>
          )}
          <Button
            type="button"
            className="grow"
            disabled={
              listed &&
              (!validTitle(title) || title.trim() === community?.title)
            }
            onClick={() => share('public')}
          >
            {listed ? 'Save title' : 'List in Community'}
          </Button>
        </div>
      </div>

      {!listed && (
        <div className="grid gap-2 border-t pt-3">
          <h3 className="flex items-center gap-2 font-semibold">
            <LinkIcon aria-hidden className="size-5 text-primary" />
            {active ? 'Link only' : 'Share privately'}
          </h3>
          <p className="text-xs text-muted-foreground">
            Anyone with this reusable link can join. Your search stays out of
            Community.
          </p>
          <Button
            type="button"
            variant="outline"
            onClick={() => share(active ? 'private' : 'link')}
          >
            {active ? 'Disable link' : 'Create reusable link'}
          </Button>
        </div>
      )}
      {active ? (
        <>
          <div className="grid min-w-0 gap-2">
            <p className="text-xs text-muted-foreground">
              Disabling a link leaves existing helpers connected. Use Forget to
              remove a device.
            </p>
            <Input
              ref={field}
              readOnly
              value={link}
              aria-label="Community join link"
              onFocus={(event) => event.target.select()}
              className="h-10 min-w-0 font-mono text-xs"
            />
            <div className="flex flex-wrap items-center gap-2">
              <Button type="button" className="flex-1" onClick={copyLink}>
                <CopyIcon aria-hidden />
                {copy}
              </Button>
              <Button
                type="button"
                variant="outline"
                aria-label={showQr ? 'Hide QR code' : 'Show QR code'}
                title={showQr ? 'Hide QR code' : 'Show QR code'}
                onClick={() => setShowQr((open) => !open)}
              >
                <QrCodeIcon aria-hidden className="size-4" />
                {showQr ? 'Hide QR' : 'QR'}
              </Button>
              <Button
                type="button"
                variant="outline"
                size="icon"
                aria-label="Rotate community link"
                title="Rotate link (invalidates previous link)"
                onClick={() => share(listed ? 'public' : 'link', true)}
              >
                <ArrowsClockwiseIcon aria-hidden className="size-4" />
              </Button>
            </div>
          </div>

          {showQr ? (
            <div className="flex flex-col items-center gap-2 border bg-white p-3 text-black">
              <QRCodeSVG
                value={link}
                size={176}
                marginSize={2}
                title="Community join QR code"
              />
              <span className="text-[11px] font-medium text-neutral-700">
                Scan to help with this search
              </span>
            </div>
          ) : null}
        </>
      ) : null}
    </section>
  )
}
