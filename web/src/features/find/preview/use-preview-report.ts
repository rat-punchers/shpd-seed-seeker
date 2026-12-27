/**
 * The previewed seed's report, from the report worker Analyze uses. Recent
 * reports are cached, so stepping back is instant; a quick run of steps
 * (a held J/K) asks only for the seed it stops on.
 */
import { useEffect, useMemo, useState } from 'react'
import type {
  QueryDocument,
  SeedReport,
  SeedReportRequest,
} from '../../../engine/types'
import {
  type ReportClient,
  type ReportTask,
  requestReport,
} from '../../analyze/report-client'

const CACHE_SIZE = 32
const DEBOUNCE_MS = 120

const cache = new Map<string, SeedReport>()
let client: ReportClient = requestReport

/** Replaces the report worker and clears the cache, for tests. */
export function setPreviewReportClient(next: ReportClient): void {
  client = next
  cache.clear()
}

function remember(key: string, report: SeedReport) {
  cache.delete(key)
  cache.set(key, report)
  for (const oldest of cache.keys()) {
    if (cache.size <= CACHE_SIZE) break
    cache.delete(oldest)
  }
}

/** The report request for a result, as Analyze would ask for it. */
export function previewRequest(
  seed: string,
  query: QueryDocument | undefined,
  trinket: string | undefined
): SeedReportRequest {
  return {
    seed,
    ...(query ? { query } : {}),
    ...(query?.challenges?.length ? { challenges: query.challenges } : {}),
    ...(trinket ? { trinket } : {}),
  }
}

export interface PreviewReport {
  /** Only this request's report. Maps must never open on an earlier seed. */
  report: SeedReport | null
  error: string | null
  retry: () => void
}

interface Settled extends Omit<PreviewReport, 'retry'> {
  key: string
  attempt: number
}

/** Asks for `request`'s report; undefined asks for nothing. */
export function usePreviewReport(
  request: SeedReportRequest | undefined
): PreviewReport {
  const key = useMemo(() => (request ? JSON.stringify(request) : ''), [request])
  const [attempt, setAttempt] = useState(0)
  const [settled, setSettled] = useState<Settled>()

  useEffect(() => {
    if (!key) return
    const hit = cache.get(key)
    if (hit) {
      setSettled({ key, attempt, report: hit, error: null })
      return
    }
    let active = true
    let task: ReportTask | undefined
    const timer = window.setTimeout(async () => {
      try {
        task = client(JSON.parse(key) as SeedReportRequest)
        const report = await task.promise
        if (!active) return
        remember(key, report)
        setSettled({ key, attempt, report, error: null })
      } catch (error) {
        if (!active) return
        const message = error instanceof Error ? error.message : String(error)
        setSettled({ key, attempt, report: null, error: message })
      }
    }, DEBOUNCE_MS)
    return () => {
      active = false
      window.clearTimeout(timer)
      task?.cancel()
    }
  }, [key, attempt])

  const current =
    settled?.key === key && settled.attempt === attempt ? settled : undefined
  return {
    report: current?.report ?? cache.get(key) ?? null,
    error: current?.error ?? null,
    retry: () => setAttempt((value) => value + 1),
  }
}
