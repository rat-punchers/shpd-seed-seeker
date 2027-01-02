import { BroadcastIcon } from '@phosphor-icons/react'
import { useStore } from '@tanstack/react-store'
import { isNativeHost } from '../../engine/native-host'
import { CopyField } from './CopyField'
import { controller } from './controller'
import { shareHostTarget } from './native-protocol'

export { shareHostTarget }

export function ShareHost() {
  const { status, error, nativeOrigin } = useStore(controller)
  if (status !== 'online')
    return (
      <p role="status" className="text-warning">
        {error ?? 'Connecting to the cluster…'}
      </p>
    )
  const native = isNativeHost()
  const { link, loopback } = shareHostTarget(
    native,
    nativeOrigin,
    location.origin
  )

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
          on your LAN or tailnet discover this host automatically.{' '}
          {native
            ? link
              ? 'Or enter this address:'
              : ''
            : 'Browser helpers can open:'}
        </p>
      )}
      {link ? <CopyField label="Helper join URL" value={link} /> : null}
    </section>
  )
}
