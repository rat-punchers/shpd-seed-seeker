import {
  type Command,
  type Environment,
  validAssignment,
  validPeerId,
  validSlot,
} from '../../src/features/environments/protocol'
import { canonicalizeClusterQuery } from '../../src/features/environments/query-canonical'

const CACHE_SIZE = 32
const scanKeys = ['type', 'slot', 'job', 'range', 'queryJson']
const rangeKeys = ['startSeed', 'endSeedExclusive']

function exactKeys(value: unknown, keys: string[]): boolean {
  return (
    !!value &&
    typeof value === 'object' &&
    !Array.isArray(value) &&
    Object.keys(value).length === keys.length &&
    keys.every((key) => Object.hasOwn(value, key))
  )
}

/** Keep only successful parses, scoped to one controller's room. */
export class HubCommands {
  private readonly queries = new Map<string, string>()

  private canonical(raw: string) {
    let canonical = this.queries.get(raw)
    if (canonical !== undefined) this.queries.delete(raw)
    else {
      const result = canonicalizeClusterQuery(raw)
      if (!result.ok) return
      canonical = result.queryJson
      const oldest = this.queries.keys().next()
      if (this.queries.size >= CACHE_SIZE && !oldest.done)
        this.queries.delete(oldest.value)
    }
    this.queries.set(raw, canonical)
    return canonical
  }

  parseCanonicalCommand(peer: Environment, raw: unknown): Command | undefined {
    if (!validPeerId(peer.id) || !raw || typeof raw !== 'object') return
    const command = raw as Command
    if (command.type === 'stop') {
      if (exactKeys(command, ['type'])) return { type: 'stop' }
      const { slot } = command
      if (
        exactKeys(command, ['type', 'slot']) &&
        slot !== undefined &&
        validSlot(slot, peer.capacity)
      )
        return { type: 'stop', slot }
      return
    }
    if (
      command.type !== 'scan' ||
      !peer.enabled ||
      !exactKeys(command, scanKeys) ||
      !exactKeys(command.range, rangeKeys) ||
      !validAssignment(command, peer.workers)
    )
      return
    const queryJson = this.canonical(command.queryJson)
    if (queryJson === undefined) return
    const {
      slot,
      job,
      range: { startSeed, endSeedExclusive },
    } = command
    return {
      type: 'scan',
      slot,
      job,
      range: { startSeed, endSeedExclusive },
      queryJson,
    }
  }
}
