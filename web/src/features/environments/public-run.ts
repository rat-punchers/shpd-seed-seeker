import type {
  ParsedSeed,
  QueryDocument,
  RequirementDocument,
} from '../../engine/types'
import { getItem, sourceLabel } from '../../shared/game/catalog'
import { MAX_DEPTH } from '../query/limits'
import { MAX_SAMPLES, type SearchSummary, UPDATE_MS } from './community'
import { controller } from './controller'
import type { Report } from './protocol'

function describe(row: RequirementDocument, depth: number) {
  const name =
    (row.item && getItem(row.item)?.name) ??
    (row.kind ? `Any ${row.kind.replaceAll('_', ' ')}` : 'Any item')
  const level = row.upgrade
  let label = name
  if (typeof level === 'number') label += ` +${level}`
  else if (level && level !== 'any')
    label +=
      'exact' in level ? ` +${level.exact}` : ` +${level.at_least} or higher`
  if (row.effect) {
    const effect = Array.isArray(row.effect)
      ? row.effect.slice(0, 2).join(' or ')
      : row.effect
    label += ` (${effect.replaceAll('_', ' ')})`
  }
  if (row.uncursed) label += ' (uncursed)'
  if (row.source) label += ` from ${sourceLabel(row.source)}`
  if (row.max_depth && row.max_depth < depth)
    label += ` by floor ${row.max_depth}`
  return label
}

export function publicTarget(query: QueryDocument) {
  const rows = query.requirements ?? []
  const first = rows[0]
  const item = first && ('any_of' in first ? first.any_of[0]?.item : first.item)
  const limit = query.max_depth ?? MAX_DEPTH
  const bounds = rows.flatMap((row) => ('any_of' in row ? row.any_of : [row]))
  const depth =
    bounds.length &&
    !query.floor_requirements?.length &&
    !query.require_blacksmith &&
    !query.wandmaker_quest &&
    !query.arcane_resin
      ? bounds.reduce(
          (max, row) => Math.max(max, Math.min(limit, row.max_depth ?? limit)),
          1
        )
      : limit
  const goals = rows.slice(0, 3).map((row) =>
    'any_of' in row
      ? row.any_of
          .slice(0, 3)
          .map((option) => describe(option, depth))
          .join(' or ')
      : describe(row, depth)
  )
  if (rows.length > 3) goals.push(`${rows.length - 3} more`)
  if (query.require_blacksmith) goals.push('Blacksmith')
  if (query.wandmaker_quest) goals.push('Wandmaker')
  if (query.arcane_resin) goals.push('Arcane resin')
  if (query.floor_requirements?.length) goals.push('Floor filters')
  const label = goals.join(' · ') || 'Dungeon search'
  return {
    target: label.length > 110 ? `${label.slice(0, 109)}…` : label,
    item,
    depth,
    challenges: query.challenges ?? [],
  }
}

const MAX_SEEN_CODES = 2_048

/** Only count newly committed prefixes while publicly listed. Never publish
 * restored, imported, retained or privately discovered matches. */
export class PublicRun {
  private summary?: SearchSummary
  private seenCodes = new Set<string>()
  private lastSent = 0
  private lastOwn = 0
  private guildTested = 0
  /** Seed Guild's live share. It reports ~30s of work at once, so averaging
   * that between updates would make the public rate jump. */
  guild = { rate: 0, helpers: 0 }

  constructor(
    private readonly queryJson: string,
    private readonly probability?: number | null
  ) {}

  record(report: Extract<Report, { type: 'progress' }>) {
    this.add(report.to - report.from, report.matches)
  }

  recordGuild = (tested: number, matches: ParsedSeed[]) => {
    if (this.add(tested, matches)) this.guildTested += tested
  }

  private add(tested: number, matches: ParsedSeed[]) {
    const summary = this.summary
    if (!summary || !controller.state.community?.listed) return false
    summary.tested += tested
    const unique: ParsedSeed[] = []
    for (const match of matches) {
      if (this.seenCodes.has(match.code)) continue
      if (this.seenCodes.size >= MAX_SEEN_CODES) {
        const oldest = this.seenCodes.values().next().value
        if (oldest !== undefined) this.seenCodes.delete(oldest)
      }
      this.seenCodes.add(match.code)
      unique.push(match)
    }
    summary.matches = Math.min(summary.tested, summary.matches + unique.length)
    for (const match of unique.slice(-MAX_SAMPLES))
      summary.seeds.unshift({
        code: match.code,
        trinket: match.selectedTrinket ?? undefined,
      })
    if (summary.seeds.length > MAX_SAMPLES) summary.seeds.length = MAX_SAMPLES
    return true
  }

  publish(phase: SearchSummary['phase'], now = performance.now()) {
    const { cloud, status, community } = controller.state
    if (!cloud || status !== 'online' || !community?.listed) {
      this.summary = undefined
      this.seenCodes.clear()
      return
    }
    if (
      this.summary &&
      phase === 'searching' &&
      now - this.lastSent < UPDATE_MS
    )
      return
    if (!this.summary) {
      this.seenCodes.clear()
      this.lastOwn = this.guildTested = 0
      this.summary = {
        ...publicTarget(JSON.parse(this.queryJson)),
        run: Array.from(crypto.getRandomValues(new Uint8Array(18)), (byte) =>
          byte.toString(16).padStart(2, '0')
        ).join(''),
        tested: 0,
        rate: 0,
        matches: 0,
        ...(typeof this.probability === 'number' && this.probability > 0
          ? { probability: this.probability }
          : {}),
        seeds: [],
        phase,
      }
    }
    const summary = this.summary
    summary.phase = phase
    const own = summary.tested - this.guildTested
    const ownRate =
      now > this.lastSent
        ? (1000 * (own - this.lastOwn)) / (now - this.lastSent)
        : 0
    summary.rate = summary.tested ? Math.round(ownRate + this.guild.rate) : 0
    summary.guild = (phase === 'searching' && this.guild.helpers) || undefined
    this.lastSent = now
    this.lastOwn = own
    controller.send({
      type: 'community',
      enabled: true,
      searching: phase === 'searching',
      summary,
    })
  }
}
