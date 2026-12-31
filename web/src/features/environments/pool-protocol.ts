import type { ParsedSeed } from '../../engine/types'
import { TOTAL_SEEDS } from '../search/traversal'
import { parseMatch } from './protocol'

export const POOL_PATH = '/cluster/pool'
export const POOL_STATUS_PATH = '/cluster/pool/status'
export const POOL_CHALLENGE_PATH = '/cluster/pool/challenge'
export const POOL_VERSION = 1
export const CANARY_JOB_ID = '__canary__'
export const MAX_POOL_QUERY_BYTES = 64 * 1024
export const MAX_POOL_REQUIREMENTS = 64
export const MAX_POOL_SEARCH_DEPTH = 24
export const MIN_POOL_PACKET_SEEDS = 64
export const MAX_POOL_PACKET_SEEDS = 2_097_152
export const MAX_PACKET_MATCHES = 256

export interface PoolStatusSnapshot {
  volunteers: number
  activeHelpers: number
  searches: number
  rate: number
  packetMs: number
}

type LeaseRef = { jobId: string; leaseId: number }
type MatchList = { matches: ParsedSeed[] }
export type PoolVolunteerRequest =
  | {
      type: 'volunteer'
      version: number
      engine: string
      nativeEngine?: string
      cores: number
      hasGpu?: boolean
      proof?: string
    }
  | ({ type: 'done'; from: number; to: number; elapsedMs: number } & LeaseRef &
      MatchList)
  | ({ type: 'failed' } & LeaseRef)
export type PoolVolunteerEvent =
  | {
      type: 'welcome'
      id: string
      volunteers: number
      searches: number
      packetMs: number
    }
  | ({
      type: 'work'
      startSeed: number
      endSeedExclusive: number
      queryJson?: string
    } & LeaseRef)
  | { type: 'cancel'; jobId: string }
  | { type: 'idle'; volunteers: number }
  | { type: 'error'; message: string }
export type PoolSearcherRequest =
  | {
      type: 'submit'
      version: number
      engine: string
      queryJson: string
      probability: number
      startSeed: number
      challenge: string
      nonce: string
    }
  | { type: 'withdraw'; jobId: string }
  | ({ type: 'reject' } & LeaseRef)
export type PoolSearcherEvent =
  | { type: 'accepted'; jobId: string; volunteers: number }
  | ({
      type: 'batch'
      tested: number
      helpers: number
      rate: number
    } & LeaseRef &
      MatchList)
  | {
      type: 'status'
      jobId: string
      helpers: number
      rate: number
      volunteers: number
    }
  | { type: 'error'; message: string }

const utf8 = new TextEncoder()
const IDENT = /^[a-z][a-z0-9_]{0,63}$/
const EFFECT = /^[a-zA-Z][a-zA-Z0-9_ -]{0,63}$/
const words = (s: string) => s.split(' ')
const set = (s: string) => new Set(words(s))
const SETS = {
  top: set(
    'max_depth requirements challenges floor_requirements arcane_resin arcane_resin_filter wandmaker_quest auto_apply_trinket require_blacksmith exclude_blacksmith_rewards fast_mode'
  ),
  req: set(
    'kind item tier upgrade effect uncursed select_trinket trinket_transmutations artifact_transmutations blanket allow_extra_copies exclude_resin source identity_group max_depth level_sum'
  ),
  kind: set(
    'weapon melee_weapon thrown_weapon armor wand ring trinket artifact'
  ),
  ch: set(
    'on_diet faith_is_my_armor pharmacophobia barren_land swarm_intelligence into_darkness forbidden_runes hostile_champions badder_bosses'
  ),
  src: set(
    'heap chest locked_chest crystal_chest tomb skeleton sacrificial_fire mimic golden_mimic crystal_mimic statue armored_statue shop ghost_reward wandmaker_reward blacksmith_reward imp_reward vault_treasure'
  ),
  feel: set('none chasm water grass dark large traps secrets'),
  quest: set('corpse_dust elemental_embers rotberry'),
  resin: set('include_mage_wand uncursed max_depth source'),
  floor: set('depth feeling rooms any_rooms'),
}
const REQ_BOOLS = words(
  'uncursed select_trinket blanket allow_extra_copies exclude_resin'
)
const TOP_BOOLS = words(
  'auto_apply_trinket require_blacksmith exclude_blacksmith_rewards fast_mode'
)
const TIER_OPS = words('exact at_least at_most')
const UPG_OPS = words('exact at_least')
const RESIN_BOOLS = words('include_mage_wand uncursed')
const isObj = (v: unknown): v is Record<string, unknown> =>
  Boolean(v) && typeof v === 'object' && !Array.isArray(v)
const isInt = (v: unknown, lo: number, hi: number): v is number =>
  typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi
const optInt = (v: unknown, lo: number, hi: number) =>
  v === undefined || isInt(v, lo, hi)
const inSet = (v: unknown, s: Set<string>) => typeof v === 'string' && s.has(v)
const optSet = (v: unknown, s: Set<string>) => v === undefined || inSet(v, s)
const okBools = (o: Record<string, unknown>, ks: string[]) =>
  ks.every((k) => o[k] === undefined || typeof o[k] === 'boolean')
const isIdent = (v: unknown) => typeof v === 'string' && IDENT.test(v)
const isEff = (v: unknown) => typeof v === 'string' && EFFECT.test(v)
const keysIn = (o: Record<string, unknown>, s: Set<string>) =>
  Object.keys(o).every((k) => s.has(k))
const okList = (v: unknown, max: number, fn: (x: unknown) => boolean) =>
  Array.isArray(v) && v.length <= max && v.every(fn)
const okBound = (v: unknown, ks: string[], lo: number, hi: number): boolean => {
  if (typeof v === 'string') return v.toLowerCase() === 'any'
  if (!isObj(v)) return false
  const [k, extra] = Object.keys(v)
  return Boolean(k && !extra && ks.includes(k) && isInt(v[k], lo, hi))
}
function okReq(e: unknown): boolean {
  if (!isObj(e) || !Object.keys(e).length || !keysIn(e, SETS.req)) return false
  const [hasK, hasI] = [e.kind !== undefined, e.item !== undefined]
  if ((!hasK && !hasI) || !optSet(e.kind, SETS.kind)) return false
  if ((hasI && !isIdent(e.item)) || !okBools(e, REQ_BOOLS)) return false
  if ((e.kind === 'trinket' || e.kind === 'artifact') && !hasI) return false
  const okInts =
    optInt(e.max_depth, 1, MAX_POOL_SEARCH_DEPTH) &&
    optInt(e.trinket_transmutations, 0, 20) &&
    optInt(e.artifact_transmutations, 0, 20) &&
    optInt(e.identity_group, 1, 255)
  const [t, u, ef, s, ls] = [e.tier, e.upgrade, e.effect, e.source, e.level_sum]
  const okT = t === undefined || okBound(t, TIER_OPS, 1, 5)
  const okU = u === undefined || isInt(u, 0, 20) || okBound(u, UPG_OPS, 0, 20)
  const okEf =
    ef === undefined ||
    isEff(ef) ||
    (Array.isArray(ef) && ef.length > 0 && okList(ef, 32, isEff))
  const okLs =
    ls === undefined ||
    (isObj(ls) &&
      Object.keys(ls).length === 2 &&
      isInt(ls.group, 1, 255) &&
      isInt(ls.at_least, 1, 255))
  return okInts && okT && okU && okEf && optSet(s, SETS.src) && okLs
}

function okFloors(floors: unknown, maxD: number): boolean {
  if (!Array.isArray(floors) || floors.length > MAX_POOL_SEARCH_DEPTH)
    return false
  const seen = new Set<number>()
  const okR = (r: unknown) => r === undefined || okList(r, 64, isIdent)
  for (const f of floors) {
    if (!isObj(f) || !keysIn(f, SETS.floor)) return false
    if (!isInt(f.depth, 1, maxD) || f.depth % 5 === 0 || seen.has(f.depth))
      return false
    seen.add(f.depth)
    if (!optSet(f.feeling, SETS.feel) || !okR(f.rooms) || !okR(f.any_rooms))
      return false
    const hasRooms = Boolean(
      (f.rooms as unknown[] | undefined)?.length ||
        (f.any_rooms as unknown[] | undefined)?.length
    )
    if (f.feeling === undefined && !hasRooms) return false
  }
  return true
}
const okResin = (f: unknown) =>
  isObj(f) &&
  keysIn(f, SETS.resin) &&
  okBools(f, RESIN_BOOLS) &&
  optInt(f.max_depth, 1, MAX_POOL_SEARCH_DEPTH) &&
  optSet(f.source, SETS.src)
export const isValidPoolProbability = (v: unknown): v is number =>
  typeof v === 'number' && Number.isFinite(v) && v > 0 && v <= 1

export function validatePoolQuery(queryJson: unknown): string | null {
  if (typeof queryJson !== 'string' || !queryJson.length)
    return 'Query is required'
  if (utf8.encode(queryJson).byteLength > MAX_POOL_QUERY_BYTES)
    return 'Query exceeds 64 KiB pool limit'
  let p: unknown
  try {
    p = JSON.parse(queryJson)
  } catch {
    return 'Query is not valid JSON'
  }
  if (!isObj(p)) return 'Query must be a JSON object'
  const badKey = Object.keys(p).find((k) => !SETS.top.has(k))
  if (badKey) return `Unknown query field: ${badKey}`
  const maxD = p.max_depth ?? MAX_POOL_SEARCH_DEPTH
  if (!isInt(maxD, 1, MAX_POOL_SEARCH_DEPTH)) return 'Invalid max_depth'
  if (!okBools(p, TOP_BOOLS)) return 'Invalid boolean query option'
  const { challenges: ch, floor_requirements: fr, arcane_resin: ar } = p
  const { arcane_resin_filter: rf, wandmaker_quest: wq, requirements } = p
  if (ch !== undefined && !okList(ch, SETS.ch.size, (c) => inSet(c, SETS.ch)))
    return 'Invalid challenges'
  if (fr !== undefined && !okFloors(fr, maxD))
    return 'Invalid floor_requirements'
  if (ar !== undefined && ar !== 'auto' && !isInt(ar, 0, 65_535))
    return 'Invalid arcane_resin'
  if (rf !== undefined && !okResin(rf)) return 'Invalid arcane_resin_filter'
  if (wq !== null && !optSet(wq, SETS.quest)) return 'Invalid wandmaker_quest'
  if (!Array.isArray(requirements) || !requirements.length)
    return 'Query requires at least one requirement'
  let [flat, nonBlanket] = [0, false]
  for (const row of requirements) {
    if (!isObj(row)) return 'Invalid requirement entry'
    const isAny = 'any_of' in row
    const list = isAny ? row.any_of : [row]
    if (
      isAny &&
      (Object.keys(row).length !== 1 || !Array.isArray(list) || !list.length)
    )
      return 'Invalid any_of requirement'
    for (const m of list as unknown[]) {
      if (!okReq(m))
        return isAny ? 'Invalid any_of entry' : 'Invalid requirement'
      if ((m as { blanket?: unknown }).blanket !== true) nonBlanket = true
    }
    flat += (list as unknown[]).length
    if (flat > MAX_POOL_REQUIREMENTS)
      return `Query exceeds ${MAX_POOL_REQUIREMENTS} requirement limit`
  }
  return nonBlanket
    ? null
    : 'Query requires at least one non-blanket requirement'
}

export function validPoolDone(
  input: unknown
): Extract<PoolVolunteerRequest, { type: 'done' }> | null {
  if (!isObj(input) || input.type !== 'done') return null
  const { jobId, leaseId, from, to, elapsedMs, matches: raw } = input
  const ok =
    typeof jobId === 'string' &&
    jobId.length > 0 &&
    isInt(leaseId, 1, Number.MAX_SAFE_INTEGER) &&
    isInt(from, 0, TOTAL_SEEDS - 1) &&
    isInt(to, from + 1, TOTAL_SEEDS) &&
    typeof elapsedMs === 'number' &&
    Number.isFinite(elapsedMs) &&
    elapsedMs >= 0 &&
    Array.isArray(raw) &&
    raw.length <= Math.min(to - from, MAX_PACKET_MATCHES)
  if (!ok) return null
  const matches: ParsedSeed[] = []
  const seen = new Set<number>()
  for (const entry of raw) {
    const p = parseMatch(entry, from, to)
    if (!p || seen.has(p.value)) return null
    seen.add(p.value)
    matches.push(p)
  }
  const ms = Math.max(1, Math.round(elapsedMs))
  return { type: 'done', jobId, leaseId, from, to, elapsedMs: ms, matches }
}

export async function fetchPoolStatus(
  origin = typeof location !== 'undefined' ? location.origin : '',
  signal?: AbortSignal
): Promise<PoolStatusSnapshot | null> {
  if (!origin) return null
  try {
    const res = await fetch(`${origin}${POOL_STATUS_PATH}`, { signal })
    const d = res.ok
      ? ((await res.json()) as Partial<PoolStatusSnapshot>)
      : null
    if (!d || typeof d.volunteers !== 'number') return null
    const { activeHelpers = 0, searches = 0, rate = 0, packetMs = 60_000 } = d
    return { volunteers: d.volunteers, activeHelpers, searches, rate, packetMs }
  } catch {
    return null
  }
}
