import { CONFIG } from '../../config'
import { CopyField } from './CopyField'
import { HostLink } from './HostLink'

/** Lend this browser to a search that is controlled somewhere else. */
export function HelpSetup({ initial }: { initial?: string }) {
  return (
    <div className="grid min-w-0 gap-4">
      <HostLink
        label="Link or address from the other device"
        placeholder="https://… or 127.0.0.1:46003"
        initial={initial}
      />
      <section className="grid min-w-0 gap-3 border-t pt-4">
        <h3 className="font-semibold">Where do I find it?</h3>
        <dl className="grid min-w-0 gap-3 text-muted-foreground [&_dt]:font-semibold [&_dt]:text-foreground">
          <div>
            <dt>It’s searching on this website</dt>
            <dd>
              There, open Settings and add a device under Environments. Create a
              joining code and copy its link.
            </dd>
          </div>
          <div>
            <dt>It’s running seed-seeker serve --cluster, on Tailscale</dt>
            <dd>
              Share its helper port with Tailscale Serve, then enter its{' '}
              <code>https://….ts.net</code> address.
            </dd>
          </div>
          <div className="grid min-w-0 gap-1.5">
            <dt>It’s running seed-seeker serve --cluster, over SSH</dt>
            <dd className="grid min-w-0 gap-1.5">
              <span>
                Run this here with your own user@server, then enter{' '}
                <code>127.0.0.1:46003</code>.
              </span>
              <CopyField
                label="Tunnel command"
                value="ssh -N -L 46003:127.0.0.1:46003 user@server"
              />
            </dd>
          </div>
        </dl>
        <a
          className="justify-self-start font-semibold text-primary underline underline-offset-2"
          target="_blank"
          rel="noreferrer"
          href={`${CONFIG.links.github}/blob/main/docs/native-host.md#connect-from-the-public-website`}
        >
          Full setup guide
        </a>
      </section>
    </div>
  )
}
