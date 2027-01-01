import type { Hub } from '../scripts/cluster/hub'
import type { LiveSocket } from './room-helpers'
import { type CfWebSocket, safeSerializeAttachment } from './types'

/** Attachments survive hibernation and cost no row writes. */
export function saveMemberActivity(
  hub: Hub,
  sockets: Map<CfWebSocket, LiveSocket>
) {
  const changed = hub.activity.takeChanged()
  if (!changed.size) return
  for (const live of sockets.values()) {
    const { id, kind } = live.attachment
    if (kind !== 'member' || !id || !changed.has(id)) continue
    const activity = hub.activity.exportMember(id, hub.contributorOf(id))
    live.attachment = { ...live.attachment, activity }
    safeSerializeAttachment(live.ws, live.attachment)
  }
}
