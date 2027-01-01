import { PixelCheck } from '@seed-seeker/design/spd/pixel-icons'
import { useStore } from '@tanstack/react-store'
import { useEffect, useState } from 'react'
import { $query } from '../../../app/store/query'
import { isNativeHost, nativeApi } from '../../../engine/native-host'
import type { AnalysisResult } from '../../../engine/types'
import { $analysis, $engineUnavailable } from '../../find/run'
import { MAX_DEPTH, toQueryJson } from '../../query/query'
import { useSearchRunning } from '../../search/use-search-running'
import { patchQuery } from './edit'
import { type FloorOdds, floorOdds } from './floor-odds'
import { endpoints } from './regions'

type Estimates = { key: string; values: FloorOdds[] | null }

/** Wait for the current query's debounced analysis. Moving just the global
 * slider reuses the comparison, and leaving the screen releases the worker. */
function useFloorOdds() {
  const key = useStore($query, (query) =>
    toQueryJson({ ...query, maxDepth: MAX_DEPTH })
  )
  const ready = useStore($analysis, (analysis) => !!analysis)
  const unavailable = useStore($engineUnavailable)
  const [answer, setAnswer] = useState<Estimates>()
  const current = answer?.key === key ? answer : undefined
  const native = isNativeHost()
  useEffect(() => {
    if (!ready || current || unavailable) return
    const failed = () => setAnswer({ key, values: null })
    if (native) {
      const abort = new AbortController()
      nativeApi<AnalysisResult[]>('floor-odds', key, abort.signal).then(
        (results) => {
          if (!abort.signal.aborted)
            setAnswer({ key, values: results.map(floorOdds) })
        },
        () => {
          if (!abort.signal.aborted) failed()
        }
      )
      return () => abort.abort()
    }
    if (typeof Worker === 'undefined') return
    let worker: Worker | undefined
    try {
      worker = new Worker(new URL('./floor-odds.worker.ts', import.meta.url), {
        type: 'module',
      })
      worker.onmessage = ({ data }: MessageEvent<FloorOdds[] | null>) => {
        setAnswer({ key, values: data })
      }
      worker.onerror = failed
      worker.postMessage(key)
    } catch {
      failed()
    }
    return () => worker?.terminate()
  }, [key, ready, current, unavailable, native])
  const supported = (native || typeof Worker !== 'undefined') && !unavailable
  return {
    odds: supported ? current?.values : null,
    retry: supported ? () => setAnswer(undefined) : undefined,
  }
}

export function FloorComparison() {
  const { odds, retry } = useFloorOdds()
  if (odds === null)
    return (
      <>
        <RegionLimits />
        <p className="text-muted-foreground mt-2 text-sm">
          Floor estimates are unavailable.{' '}
          {retry ? (
            <button
              type="button"
              className="text-primary font-medium underline"
              onClick={retry}
            >
              Retry estimates
            </button>
          ) : (
            'You can still choose a floor limit.'
          )}
        </p>
      </>
    )
  return (
    <section aria-label="Estimated odds by floor limit">
      <RegionLimits comparing odds={odds} />
    </section>
  )
}

/** A region shortcut always sets the same endpoint, even while comparing. */
export function RegionLimits({
  comparing = false,
  odds,
}: {
  comparing?: boolean
  odds?: FloorOdds[] | undefined
}) {
  const locked = useSearchRunning()
  const limit = useStore($query, (query) => query.maxDepth)
  return (
    <fieldset
      aria-busy={comparing && !odds}
      className="region-limits"
      data-comparing={comparing || undefined}
    >
      <legend className="sr-only">Set floor limit by region</legend>
      {endpoints.map(({ id, depth, name, label }, index) => {
        const estimate = odds?.[index]
        const active = limit === depth
        return (
          <button
            key={id}
            type="button"
            aria-pressed={active}
            disabled={locked || !!estimate?.reason}
            title={
              estimate?.reason ?? `Search through floor ${depth} in ${name}`
            }
            aria-label={
              comparing
                ? `${name} Floor ${depth} ${estimate?.label ?? ''}`
                : `Limit to floor ${depth} ${label}`
            }
            onClick={() => {
              if (!active) patchQuery({ maxDepth: depth })
            }}
          >
            <span className="region-scene" data-region={id}>
              <span className="font-pixel text-px-1 text-region-foreground">
                <span className="max-sm:hidden">Floor </span>
                {depth}
              </span>
              <span className="region-name">
                <span className="sm:hidden">{label}</span>
                <span className="max-sm:hidden">{name}</span>
              </span>
            </span>
            {active ? <PixelCheck className="region-check" /> : null}
            {comparing ? (
              <span className="region-odds">{estimate?.label ?? '…'}</span>
            ) : null}
          </button>
        )
      })}
    </fieldset>
  )
}
