import packageJson from '../../../../package.json'
import type {
  ParsedSeed,
  QueryDocument,
  QueryState,
} from '../../../engine/types'
import {
  decodeResultsFileText,
  decodeResultsFileTextAsync,
  encodeResultsFileText,
  encodeResultsFileTextAsync,
  parseSeedCode,
  parseSeedCodeSync,
} from '../../../engine/wasm'
import { fromQueryJson } from '../../query/query'

// The results-export document shared by every Seed Seeker frontend
// (docs/results-export-format.md). The codec lives in the Rust core and is
// reached through `encode_results_file`/`decode_results_file`; this module
// only maps between it and the browser's state. Callers must have awaited
// `initEngine()`.

export const RESULTS_FILE_NAME = 'seed-seeker-results.json'

/** Canonical `ParsedSeed` for one imported seed code, valued by the engine. */
export function parsedSeedFromCode(code: string): ParsedSeed {
  return parseSeedCodeSync(code)
}

/** Async `ParsedSeed` parser that works in both native host and WASM modes. */
export function parsedSeedFromCodeAsync(code: string): Promise<ParsedSeed> {
  return parseSeedCode(code)
}

/**
 * Encodes the query document that produced `seeds` (a search-time snapshot)
 * and, when every seed carries one, the trinket each was found with. The
 * engine writes the envelope, including the game version it targets.
 *
 * @throws Error with the codec's message for an invalid query or seed code.
 */
export function encodeResultsFile(
  query: QueryDocument,
  seeds: string[],
  trinkets?: (string | null)[]
): string {
  return encodeResultsFileText(
    JSON.stringify({
      query,
      seeds,
      trinkets,
      app_version: packageJson.version,
    })
  )
}

/** Async results-file encoder for both native host and WASM modes. */
export function encodeResultsFileAsync(
  query: QueryDocument,
  seeds: string[],
  trinkets?: (string | null)[]
): Promise<string> {
  return encodeResultsFileTextAsync(
    JSON.stringify({
      query,
      seeds,
      trinkets,
      app_version: packageJson.version,
    })
  )
}

export interface DecodedResultsFile {
  appVersion?: string
  shpdVersion?: string
  /** The canonical query document the engine decoded, for re-serialization. */
  queryDocument: QueryDocument
  /** The query decoded into editor state. */
  query: QueryState
  /** Canonical seed codes, already deduplicated and capped by the engine. */
  seeds: string[]
  trinkets: (string | null)[]
  /** Exported entries the engine's dedupe-and-cap removed. */
  dropped: number
  /** A pasted query document rather than a results file: it has no seeds. */
  bareQuery: boolean
}

interface DecodedDocument {
  query: QueryDocument
  seeds: string[]
  trinkets: (string | null)[]
  dropped: number
  bare_query: boolean
  app_version: string | null
  shpd_version: string | null
}

function toDecodedResultsFile(decoded: DecodedDocument): DecodedResultsFile {
  return {
    ...(decoded.app_version !== null
      ? { appVersion: decoded.app_version }
      : {}),
    ...(decoded.shpd_version !== null
      ? { shpdVersion: decoded.shpd_version }
      : {}),
    queryDocument: decoded.query,
    query: fromQueryJson(JSON.stringify(decoded.query)),
    seeds: decoded.seeds,
    trinkets: decoded.trinkets,
    dropped: decoded.dropped,
    bareQuery: decoded.bare_query,
  }
}

/**
 * Decodes a results-export document, or a bare query document copied with
 * Copy JSON, through the engine codec: the size limit, the envelope rules
 * (unknown fields from future releases are ignored), the query validation,
 * the seed-code form, and dedupe-and-cap are all its.
 *
 * @throws Error with the codec's user-facing message for unusable files.
 */
export function decodeResultsFile(text: string): DecodedResultsFile {
  const decoded = JSON.parse(decodeResultsFileText(text)) as DecodedDocument
  return toDecodedResultsFile(decoded)
}

/** Async results-file decoder for both native host and WASM modes. */
export async function decodeResultsFileAsync(
  text: string
): Promise<DecodedResultsFile> {
  const decoded = JSON.parse(
    await decodeResultsFileTextAsync(text)
  ) as DecodedDocument
  return toDecodedResultsFile(decoded)
}
