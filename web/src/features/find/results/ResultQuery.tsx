import {
  ArrowCounterClockwiseIcon,
  ArrowUUpLeftIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { useMemo, useState } from 'react'
import { $query, setQuery } from '../../../app/store/query'
import type { QueryState } from '../../../engine/types'
import { fromQueryJson, toQueryJson } from '../../query/query'
import { searchStore } from '../../search/store'
import { useSearchRunning } from '../../search/use-search-running'

/** The form is shared between tabs. Reload the query behind a set of
 * results without discarding the user's edits or running it automatically. */
export function ResultQuery() {
  const current = useStore($query)
  const stored = useStore(searchStore, (search) => search.query)
  const running = useSearchRunning()
  const snapshot = useMemo(() => {
    if (!stored) return
    try {
      // Imported files can omit defaults or use a different key order.
      return fromQueryJson(JSON.stringify(stored))
    } catch {
      return
    }
  }, [stored])
  const [previous, setPrevious] = useState<QueryState>()
  if (!snapshot || running) return null
  const undo = current === snapshot ? previous : undefined
  if (!undo && toQueryJson(current) === toQueryJson(snapshot)) return null

  return (
    <div className="text-muted-foreground flex flex-wrap items-center justify-between gap-1.5 text-sm">
      <span role="status">
        {undo
          ? 'Original search loaded.'
          : 'These results use a different search.'}
      </span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="text-foreground"
        onClick={() => {
          setPrevious(undo ? undefined : current)
          setQuery(undo ?? snapshot)
        }}
      >
        {undo ? <ArrowCounterClockwiseIcon /> : <ArrowUUpLeftIcon />}
        {undo ? 'Undo' : 'Load original search'}
      </Button>
    </div>
  )
}
