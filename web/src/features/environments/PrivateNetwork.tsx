import { ArrowSquareOutIcon, NetworkIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import { CONFIG } from '../../config'
import { isNativeHost } from '../../engine/native-host'
import clusterEngine from '../../generated/cluster-engine.json'
import { JoinPage } from './JoinPage'
import { NativeNetworkPanel } from './NativeNetworkPanel'
import { type PrivateTarget, privateTarget } from './private-host'

export function PrivateNetwork({ initial = '' }: { initial?: string }) {
  const field = useId()
  const [address, setAddress] = useState(initial)
  const [endpoint, setEndpoint] = useState<string>()
  if (isNativeHost()) return <NativeNetworkPanel initial={initial} />
  const target = privateTarget(address)
  if (endpoint)
    return (
      <JoinPage
        embedded
        endpoint={{
          origin: endpoint,
          engine: clusterEngine.native,
          privateHost: true,
        }}
        onBack={() => setEndpoint(undefined)}
      />
    )
  return (
    <section
      aria-label="LAN and Tailnet"
      className="stone grid min-w-0 gap-3 border bg-card p-3 text-sm"
    >
      <h3 className="flex items-center gap-2 font-semibold">
        <NetworkIcon className="size-5 text-primary" aria-hidden />
        LAN &amp; Tailnet
      </h3>
      <p>
        Open the private link from <code>seed-seeker serve</code> to run
        searches on that machine, or enter a cluster address to help from this
        browser.
      </p>
      <label htmlFor={field} className="grid min-w-0 gap-1 font-semibold">
        Host address or private link
        <Input
          id={field}
          type="password"
          autoComplete="off"
          spellCheck={false}
          placeholder="127.0.0.1:46003 or https://…"
          value={address}
          onChange={(event) => setAddress(event.target.value)}
          className="min-w-0 text-base"
        />
      </label>
      {address.trim() &&
        (typeof target === 'string' ? (
          <p role="alert" className="text-warning">
            {target}
          </p>
        ) : (
          <Target
            target={target}
            onHelp={() => setEndpoint(target.url.origin)}
            onOpen={() => setAddress('')}
          />
        ))}
      <details className="min-w-0 text-muted-foreground">
        <summary className="cursor-pointer font-semibold">
          How to connect
        </summary>
        <div className="mt-2 grid min-w-0 gap-2">
          <p>
            On the machine doing the work, run <code>seed-seeker serve</code>.
            Choose Host searches here and paste its private LAN or Tailnet link
            above. Only use direct HTTP on a trusted network.
          </p>
          <p>
            To have that machine help your phone or computer, choose Start
            hosting in the app on that device. Select it in the terminal with
            the arrow keys and press Enter. Start the search in the app.
          </p>
          <p>
            To contribute this browser’s CPU, enter the cluster’s Tailscale
            Serve HTTPS address or forward the helper port over SSH and enter{' '}
            <code>127.0.0.1:46003</code>. Allow local network access if
            prompted.
          </p>
          <code className="wrap-anywhere text-foreground">
            ssh -N -L 46003:127.0.0.1:46003 user@box
          </code>
          <p>
            For the Bun web host, use its controller link or the helper URL
            ending in <code>/join</code>.
          </p>
          <a
            className="font-semibold text-primary underline"
            target="_blank"
            rel="noreferrer"
            href={`${CONFIG.links.github}/blob/main/docs/native-host.md`}
          >
            Native setup guide
          </a>
        </div>
      </details>
    </section>
  )
}

function Target({
  target,
  onHelp,
  onOpen,
}: {
  target: PrivateTarget
  onHelp: () => void
  onOpen: () => void
}) {
  const { kind, url } = target
  return (
    <>
      <p className="wrap-anywhere">
        {kind === 'native' ? 'Share browser CPU with ' : 'Open a new tab on '}
        <strong>{url.host}</strong>. Check that you trust this host.
        {kind === 'bun' && ' This replaces the current controller.'}
      </p>
      {kind === 'native' ? (
        <Button type="button" onClick={onHelp}>
          Help this cluster
        </Button>
      ) : (
        <Button
          type="button"
          onClick={() => {
            window.open(url.href, '_blank', 'noopener,noreferrer')
            onOpen()
          }}
        >
          <ArrowSquareOutIcon aria-hidden />
          {kind === 'join'
            ? 'Open helper page'
            : kind === 'control'
              ? 'Open control center'
              : 'Open controller'}
        </Button>
      )}
    </>
  )
}
