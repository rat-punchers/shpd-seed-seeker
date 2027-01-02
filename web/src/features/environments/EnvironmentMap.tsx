import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { isNativeHost } from '../../engine/native-host'
import { formatRate } from '../../shared/format'
import { useSearchRunning } from '../search/use-search-running'
import { controller, LOCAL } from './controller'
import { EnvironmentDetails } from './EnvironmentDetails'
import { AddNode, EnvironmentNode } from './EnvironmentNode'
import {
  deviceTone,
  useContributions,
  useEnvironment,
} from './environment-status'
import { openGuide } from './guides'
import { MapFrame, type MapRow } from './MapFrame'

/** Every device working on this tab's search. Before any is connected, the
 * empty places explain what can be added. */
export function EnvironmentMap() {
  const { status, peers, cloud, local } = useStore(controller)
  const live = useContributions()
  const running = useSearchRunning()
  const { tone } = useEnvironment()
  const [selected, setSelected] = useState<string>()
  const standalone = status === 'standalone'
  const rows: MapRow[] = [
    { id: LOCAL, tone, node: <EnvironmentNode /> },
    ...peers.map((peer) => ({
      id: peer.id,
      tone: deviceTone(
        peer.online && peer.enabled,
        running,
        live?.byId[peer.id]
      ),
      route: cloud ? 'Cloud relay' : 'LAN / Tailnet',
      node: (
        <EnvironmentNode
          peer={peer}
          selected={selected === peer.id}
          onSelect={() =>
            setSelected(selected === peer.id ? undefined : peer.id)
          }
        />
      ),
    })),
    {
      id: 'add',
      tone: 'add',
      node: (
        <AddNode
          title={peers.length ? 'Add a device' : 'Phone or computer'}
          detail="Scan a code and it joins your search."
          onClick={() => openGuide('add')}
        />
      ),
    },
  ]
  if (standalone && !isNativeHost())
    rows.push({
      id: 'remote',
      tone: 'add',
      node: (
        <AddNode
          title="Server or faster PC"
          detail="Search on its CPU and GPU from here."
          onClick={() => openGuide('remote')}
        />
      ),
    })
  const rate = Object.values(live?.byId ?? {}).reduce(
    (sum, item) => sum + item.rate,
    0
  )
  const peer = peers.find(({ id }) => id === selected)
  return (
    <div className="grid min-w-0 gap-3">
      <MapFrame
        title="Your search"
        detail={
          !running
            ? 'Not running'
            : live
              ? formatRate(rate).replace('/s', ' seeds/s')
              : 'Searching'
        }
        active={running}
        rows={rows}
      />
      {peer ? (
        <EnvironmentDetails key={peer.id} peer={peer} />
      ) : peers.length ? (
        <p className="text-xs text-muted-foreground">
          Select a device to rename it, limit its CPU or remove it.
        </p>
      ) : null}
      {!local && !standalone ? (
        <p className="text-xs text-muted-foreground">
          Only helpers scan new ranges. Changing the query still checks saved
          matches on this device.
        </p>
      ) : null}
    </div>
  )
}
