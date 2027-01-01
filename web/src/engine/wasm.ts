import { $nativeHost, isNativeHost, nativeApi } from './native-host'
import init, {
  analyze_query,
  decode_results_file,
  decode_share_text,
  encode_query_document,
  encode_results_file,
  encode_share_link,
  engine_info,
  filter_seeds,
  format_seed_code,
  parse_seed_code,
  seed_report,
} from './pkg/seedfinder.js'
import { formatSeedInput } from './seed-format'
import type {
  AnalysisResult,
  EngineInfo,
  ParsedSeed,
  SeedReport,
  SeedReportRequest,
} from './types'

let enginePromise: Promise<void> | undefined
let nativeEngineInfoPromise: Promise<EngineInfo> | undefined

$nativeHost.subscribe(({ status }) => {
  if (status !== 'ready') nativeEngineInfoPromise = undefined
})

export function initEngine(): Promise<void> {
  if (isNativeHost()) return Promise.resolve()
  enginePromise ??= init({
    module_or_path: new URL('./pkg/seedfinder_bg.wasm', import.meta.url),
  }).then(
    () => undefined,
    (error: unknown) => {
      // A transient download failure must not poison every later attempt.
      enginePromise = undefined
      throw error
    }
  )
  return enginePromise
}

export async function getEngineInfo(): Promise<EngineInfo> {
  if (isNativeHost()) {
    nativeEngineInfoPromise ??= nativeApi<EngineInfo>('engine-info').catch(
      (error: unknown) => {
        nativeEngineInfoPromise = undefined
        throw error
      }
    )
    return nativeEngineInfoPromise
  }
  await initEngine()
  return JSON.parse(engine_info()) as EngineInfo
}

/**
 * Detects seed codes or daily dates from the first letter or digit, using
 * the engine's shared formatter to group letters or digits while typing.
 *
 * Synchronous: it runs on every keystroke of a
 * controlled input. Callers must have awaited `initEngine()`.
 */
export function formatSeedCode(input: string): string {
  if (isNativeHost()) return formatSeedInput(input)
  return format_seed_code(input)
}

export async function analyzeQuery(queryJson: string): Promise<AnalysisResult> {
  if (isNativeHost())
    return nativeApi<AnalysisResult>('analyze-query', queryJson)
  await initEngine()
  return JSON.parse(analyze_query(queryJson)) as AnalysisResult
}

/** Encodes a canonical query document as a full shareable web link. */
export async function encodeShareLink(queryJson: string): Promise<string> {
  if (isNativeHost()) return nativeApi<string>('encode-share-link', queryJson)
  await initEngine()
  return encode_share_link(queryJson)
}

/**
 * Rewrites a canonical query document as the pretty-printed JSON "Copy search"
 * puts on the clipboard. The results import reads it back as a bare query.
 */
export async function encodeQueryDocument(queryJson: string): Promise<string> {
  if (isNativeHost()) return nativeApi<string>('encode-query', queryJson)
  await initEngine()
  return encode_query_document(queryJson)
}

/** Decodes share-link text (full link or bare code) into the canonical query document. */
export async function decodeShareText(text: string): Promise<string> {
  if (isNativeHost()) {
    const result = await nativeApi<string | object>('decode-share-text', text)
    return typeof result === 'string' ? result : JSON.stringify(result)
  }
  await initEngine()
  return decode_share_text(text)
}

/**
 * Parses a canonical seed code into `{code, value}` using the engine's own
 * base-26 seed semantics.
 *
 * Synchronous: the results-import path turns a whole
 * decoded file into seeds in one synchronous step. Callers must have awaited
 * `initEngine()`.
 */
export function parseSeedCodeSync(input: string): ParsedSeed {
  return JSON.parse(parse_seed_code(input)) as ParsedSeed
}

/** Async seed parser that works in both native host and WASM modes. */
export async function parseSeedCode(input: string): Promise<ParsedSeed> {
  if (isNativeHost()) return nativeApi<ParsedSeed>('parse-seed', input)
  await initEngine()
  return parseSeedCodeSync(input)
}

/**
 * The engine's results-file encoder. `requestJson` is
 * `{"query", "seeds", "app_version"}`; the answer is the file text. Throws
 * with the codec's own message for an invalid query or seed code.
 *
 * Synchronous, because export and import both sit on
 * synchronous UI paths. Callers must have awaited `initEngine()`.
 */
export function encodeResultsFileText(requestJson: string): string {
  return encode_results_file(requestJson)
}

/** Async results-file encoder for both native host and WASM modes. */
export async function encodeResultsFileTextAsync(
  requestJson: string
): Promise<string> {
  if (isNativeHost()) return nativeApi<string>('encode-results', requestJson)
  await initEngine()
  return encodeResultsFileText(requestJson)
}

/**
 * The engine's results-file decoder, answering
 * `{"query", "seeds", "dropped", "bare_query", "app_version", "shpd_version"}`
 * as JSON. The seeds are already deduplicated and capped, and the 2 MiB import
 * limit, the envelope rules and the query validation are all the engine's.
 * A bare query document decodes with `bare_query` set and no seeds. Throws
 * with the codec's own message for an unusable file.
 *
 * Synchronous. Callers must have awaited
 * `initEngine()`.
 */
export function decodeResultsFileText(contents: string): string {
  return decode_results_file(contents)
}

/** Async results-file decoder for both native host and WASM modes. */
export async function decodeResultsFileTextAsync(
  contents: string
): Promise<string> {
  if (isNativeHost()) {
    const result = await nativeApi<string | object>('decode-results', contents)
    return typeof result === 'string' ? result : JSON.stringify(result)
  }
  await initEngine()
  return decodeResultsFileText(contents)
}

/**
 * One seed's Analyze report (docs/seed-report-format.md). Throws with the
 * engine's message for an invalid seed, challenge, trinket or query.
 */
export async function seedReport(
  request: SeedReportRequest
): Promise<SeedReport> {
  if (isNativeHost()) return nativeApi<SeedReport>('seed-report', request)
  await initEngine()
  return JSON.parse(seed_report(JSON.stringify(request))) as SeedReport
}

/**
 * Re-verifies candidate matches reported by a remote helper against the
 * current query using the authoritative WASM matcher.
 *
 * Synchronous. Callers must have awaited `initEngine()`.
 */
export function verifyMatchesSync(
  queryJson: string,
  matches: ParsedSeed[]
): ParsedSeed[] {
  if (!matches.length) return matches
  const seeds = new Float64Array(matches.map((match) => match.value))
  const trinkets = JSON.stringify(
    matches.map((match) => match.selectedTrinket ?? null)
  )
  return JSON.parse(
    filter_seeds(queryJson, seeds, trinkets, undefined)
  ) as ParsedSeed[]
}

/** Re-verifies candidate matches against the current query via the native host. */
export async function filterSeedsNative(
  queryJson: string,
  matches: ParsedSeed[],
  baseQueryJson?: string
): Promise<ParsedSeed[]> {
  if (!matches.length) return []
  const hasTrinkets =
    baseQueryJson !== undefined ||
    matches.some((match) => match.selectedTrinket !== undefined)
  return nativeApi<ParsedSeed[]>('filter-seeds', {
    query: JSON.parse(queryJson),
    seeds: matches.map((match) => match.value),
    ...(hasTrinkets
      ? { trinkets: matches.map((match) => match.selectedTrinket ?? null) }
      : {}),
    ...(baseQueryJson ? { baseQuery: JSON.parse(baseQueryJson) } : {}),
  })
}
