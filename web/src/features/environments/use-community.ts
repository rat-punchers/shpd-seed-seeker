import { useCallback, useEffect, useRef, useState } from 'react'
import { type CommunitySnapshot, UPDATE_MS } from './community'
import { ARCHIVE_LIMIT, parseCommunitySnapshot } from './community-snapshot'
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
  let finds: CommunitySnapshot['finds']
  let cursor = next.before
  if (before) finds = [...previous.finds, ...next.finds]
  else {
    if (!next.before || previous.finds.length <= next.finds.length) return next
    const boundary = previous.finds.findIndex((row) => row.id === next.before)
    if (boundary < 0) return next
    finds = [...next.finds, ...previous.finds.slice(boundary + 1)]
    cursor = previous.before
  }
  if (finds.length >= ARCHIVE_LIMIT) {
    finds.length = ARCHIVE_LIMIT
    cursor = undefined
  }
  return { ...next, finds, before: cursor }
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
      const snapshot = parseCommunitySnapshot(await res.json())
      if (pending.current !== controller) return
      setData((previous) => mergeFinds(previous, snapshot, before))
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
