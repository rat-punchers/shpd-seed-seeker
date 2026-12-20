import { CheckIcon } from '@phosphor-icons/react'
import { cn } from '@seed-seeker/design/utils'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useState } from 'react'
import { $query } from '../../../app/store/query'
import { $analysis, $engineUnavailable } from '../../find/run'
import { MAX_DEPTH, toQueryJson } from '../../query/query'
import { useSearchRunning } from '../../search/use-search-running'
import { patchQuery } from './edit'
import type { FloorOdds } from './floor-odds'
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
  useEffect(() => {
    if (!ready || current || unavailable || typeof Worker === 'undefined')
      return
    const failed = () => setAnswer({ key, values: null })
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
  }, [key, ready, current, unavailable])
  const supported = typeof Worker !== 'undefined' && !unavailable
  return {
    odds: supported ? current?.values : null,
    retry: supported ? () => setAnswer(undefined) : undefined,
  }
}

export function FloorComparison({ fallback }: { fallback: ReactNode }) {
  const locked = useSearchRunning()
  const limit = useStore($query, (query) => query.maxDepth)
  const { odds, retry } = useFloorOdds()
  if (odds === null)
    return (
      <>
        {fallback}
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
      <div
        aria-busy={!odds}
        className={cn(
          'bg-card grid overflow-hidden rounded-lg border',
          'divide-y sm:grid-cols-5 sm:divide-x sm:divide-y-0'
        )}
      >
        {endpoints.map(({ depth, name, fill }, index) => {
          const oddsHere = odds?.[index]
          const active = limit === depth
          return (
            <button
              key={depth}
              type="button"
              aria-pressed={active}
              disabled={locked || !!oddsHere?.reason}
              title={oddsHere?.reason ?? `Set floor limit to ${depth}`}
              onClick={() => {
                if (!active) patchQuery({ maxDepth: depth })
              }}
              className={cn(
                'relative flex min-w-0 items-center gap-1.5 text-sm hover:enabled:bg-accent/40 aria-pressed:bg-accent/65 focus-visible:-outline-offset-2 disabled:text-muted-foreground',
                'min-h-11 px-3 sm:flex-col sm:px-1 sm:py-3'
              )}
            >
              <span
                className={cn(
                  fill,
                  'size-2 rounded-full sm:absolute sm:top-0 sm:h-1 sm:w-full sm:rounded-none'
                )}
              />
              <span className="text-muted-foreground text-xs">{name}</span>
              <span className="flex items-center gap-1 font-semibold tabular-nums">
                Floor {depth}
                {active ? (
                  <CheckIcon
                    aria-hidden
                    className="size-3.5 text-primary"
                    weight="bold"
                  />
                ) : null}
              </span>
              <span
                className={cn(
                  'tabular-nums',
                  'ml-auto sm:ml-0',
                  oddsHere?.reason ? 'text-xs' : 'text-primary font-medium'
                )}
              >
                {oddsHere?.label ?? '…'}
              </span>
            </button>
          )
        })}
      </div>
    </section>
  )
}
