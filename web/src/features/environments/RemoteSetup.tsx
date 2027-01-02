import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import { type ReactNode, useState } from 'react'
import { CONFIG } from '../../config'
import { CopyField } from './CopyField'
import { HostLink } from './HostLink'

const INSTALL =
  'curl -fsSL https://raw.githubusercontent.com/rat-punchers/shpd-seed-seeker/main/install.sh | sh'
const TUNNEL =
  'ssh -t -o ExitOnForwardFailure=yes -L 46004:127.0.0.1:46004 user@server seed-seeker serve --local --non-interactive'

const routes = {
  lan: {
    name: 'Same network',
    where: 'Run this there and leave it open while you search.',
    command: 'seed-seeker serve',
    link: 'LAN',
  },
  tailnet: {
    name: 'Tailscale',
    where: 'Run this there and leave it open while you search.',
    command: 'seed-seeker serve',
    link: 'Tailnet',
  },
  ssh: {
    name: 'SSH',
    where:
      'Run this on this computer with your own user@server. Keep it open while you search.',
    command: TUNNEL,
    link: 'Local',
  },
}
type Route = keyof typeof routes

/** Guide to the native engine on another machine, controlled from here. */
export function RemoteSetup({ initial }: { initial?: string }) {
  const [route, setRoute] = useState<Route>('lan')
  const { where, command, link } = routes[route]
  return (
    <div className="grid min-w-0 gap-5">
      <div className="grid gap-2">
        <p id="remote-route" className="font-semibold">
          How do you reach it?
        </p>
        <ToggleGroup
          type="single"
          spacing={0}
          value={route}
          aria-labelledby="remote-route"
          className="segmented grid w-full grid-cols-3"
          onValueChange={(next) => {
            if (next) setRoute(next as Route)
          }}
        >
          {Object.entries(routes).map(([id, { name }]) => (
            <ToggleGroupItem
              key={id}
              value={id}
              className="min-w-0 max-sm:px-1 max-sm:text-xs"
            >
              {name}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </div>
      <ol className="env-steps">
        <Step title="Install Seed Seeker on that machine">
          <CopyField label="Install command" value={INSTALL} />
          <p className="text-xs text-muted-foreground">
            For Linux and macOS.{' '}
            <a
              href={`${CONFIG.links.github}/releases`}
              target="_blank"
              rel="noreferrer"
              className="underline underline-offset-2 hover:text-foreground"
            >
              Download it for Windows
            </a>
          </p>
        </Step>
        <Step title="Start it">
          <p>{where}</p>
          <CopyField label="Start command" value={command} />
        </Step>
        <Step title={`Paste the ${link} link it prints`}>
          <HostLink
            secret
            label="Private link"
            placeholder="http://192.168.1.20:46004/#…"
            initial={initial}
          />
          <p className="text-xs text-muted-foreground">
            Include everything after the #. Anyone with this link can control
            that machine’s searches, so keep it to yourself.
          </p>
        </Step>
      </ol>
    </div>
  )
}

function Step({ title, children }: { title: string; children: ReactNode }) {
  return (
    <li>
      <div className="grid min-w-0 gap-2">
        <h3 className="font-semibold">{title}</h3>
        {children}
      </div>
    </li>
  )
}
