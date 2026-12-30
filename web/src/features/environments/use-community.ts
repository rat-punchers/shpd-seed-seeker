import { useCallback, useEffect, useRef, useState } from 'react'
import { type CommunitySnapshot, UPDATE_MS } from './community'
import { LOBBY_PATH } from './protocol'

const VISIBILITY_COOLDOWN_MS = 10_000

// Pages are ordered by stable discovery ID. Keep the older rows a reader
// loaded when the next poll overlaps them, without duplicating the boundary.
export function mergeFinds(
  previous: CommunitySnapshot | undefined,
  next: CommunitySnapshot,
  before?: number
): CommunitySnapshot {
  if (!previous || previous.shpdVersion !== next.shpdVersion) return next
  if (before) return { ...next, finds: [...previous.finds, ...next.finds] }
  if (!next.before || previous.finds.length <= next.finds.length) return next
  const boundary = previous.finds.findIndex((row) => row.id === next.before)
  if (boundary < 0) return next
  return {
    ...next,
    finds: [...next.finds, ...previous.finds.slice(boundary + 1)],
    before: previous.before,
  }
}

/** One snapshot serves all three views. Background tabs don't poll. */
export function useCommunity(enabled: boolean) {
  const [data, setData] = useState<CommunitySnapshot>()
  const [failed, setFailed] = useState(false)
  const [loading, setLoading] = useState(true)
  const pending = useRef<AbortController | null>(null)
  const lastFetch = useRef(0)
  const [olderFailed, setOlderFailed] = useState(false)
  const request = useCallback(async (before?: number) => {
    if (pending.current || document.hidden) return
    const controller = new AbortController()
    pending.current = controller
    lastFetch.current = Date.now()
    const timeout = setTimeout(() => controller.abort(), 12_000)
    setLoading(true)
    try {
      const url = `${LOBBY_PATH}?view=community`
      const res = await fetch(before ? `${url}&before=${before}` : url, {
        signal: controller.signal,
      })
      if (!res.ok) throw new Error()
      const snapshot = (await res.json()) as CommunitySnapshot
      if (!Array.isArray(snapshot.searches)) throw new Error()
      if (pending.current !== controller) return
      setData((previous) =>
        mergeFinds(
          previous,
          {
            searches: snapshot.searches,
            shpdVersion: snapshot.shpdVersion,
            before: snapshot.before,
            finds: snapshot.finds ?? [],
            leaders: snapshot.leaders ?? [],
            history: snapshot.history ?? [],
            now: snapshot.now ?? Date.now(),
          },
          before
        )
      )
      setOlderFailed(false)
      setFailed(false)
    } catch {
      if (pending.current === controller) {
        if (before) setOlderFailed(true)
        else setFailed(true)
      }
    } finally {
      clearTimeout(timeout)
      if (pending.current === controller) {
        pending.current = null
        setLoading(false)
      }
    }
  }, [])
  const refresh = useCallback(() => request(), [request])
  useEffect(() => {
    if (!enabled) return
    void refresh()
    const onVisibility = () => {
      if (
        document.hidden ||
        Date.now() - lastFetch.current < VISIBILITY_COOLDOWN_MS
      )
        return
      void refresh()
    }
    const interval = setInterval(refresh, UPDATE_MS)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      pending.current?.abort()
      pending.current = null
      document.removeEventListener('visibilitychange', onVisibility)
      clearInterval(interval)
    }
  }, [refresh, enabled])
  const loadOlder = data?.before ? () => request(data.before) : undefined
  return { data, loading, failed, refresh, loadOlder, olderFailed }
}
