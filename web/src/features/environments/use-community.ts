import { useCallback, useEffect, useRef, useState } from 'react'
import { isNativeHost, nativeApi } from '../../engine/native-host'
import { type CommunitySnapshot, UPDATE_MS } from './community'
import { ARCHIVE_LIMIT, parseCommunitySnapshot } from './community-snapshot'
import { LOBBY_PATH } from './protocol'

const VISIBILITY_COOLDOWN_MS = 10_000
const MIN_BACKOFF_MS = 15_000
const MAX_BACKOFF_MS = 5 * 60_000

function retryDelayMs(res: Response | undefined, failures: number): number {
  const raw = res?.headers.get('Retry-After')
  const secs = raw && /^\d+$/.test(raw.trim()) ? Number(raw.trim()) : 0
  const exp = Math.min(MAX_BACKOFF_MS, MIN_BACKOFF_MS * 2 ** (failures - 1))
  return Math.min(MAX_BACKOFF_MS, Math.max(exp, secs * 1_000))
}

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
  const failures = useRef(0)
  const backoffUntil = useRef(0)
  const [olderFailed, setOlderFailed] = useState(false)
  const request = useCallback(async (before?: number, automatic = false) => {
    if (pending.current || document.hidden) return
    if (automatic && Date.now() < backoffUntil.current) return
    const controller = new AbortController()
    pending.current = controller
    lastFetch.current = Date.now()
    const timeout = setTimeout(() => controller.abort(), 12_000)
    setLoading(true)
    let res: Response | undefined
    try {
      let raw: unknown
      if (isNativeHost()) {
        raw = await nativeApi(
          'lobby',
          before ? { before } : undefined,
          controller.signal
        )
      } else {
        const url = `${LOBBY_PATH}?view=community`
        res = await fetch(before ? `${url}&before=${before}` : url, {
          signal: controller.signal,
        })
        if (!res.ok) throw new Error()
        raw = await res.json()
      }
      const snapshot = parseCommunitySnapshot(raw)
      if (pending.current !== controller) return
      failures.current = 0
      backoffUntil.current = 0
      setData((previous) => mergeFinds(previous, snapshot, before))
      setOlderFailed(false)
      setFailed(false)
    } catch {
      if (pending.current === controller) {
        failures.current = Math.min(8, failures.current + 1)
        backoffUntil.current = Date.now() + retryDelayMs(res, failures.current)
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
    void request(undefined, false)
    const onVisibility = () => {
      if (
        document.hidden ||
        Date.now() - lastFetch.current < VISIBILITY_COOLDOWN_MS
      )
        return
      void request(undefined, true)
    }
    const interval = setInterval(() => void request(undefined, true), UPDATE_MS)
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      pending.current?.abort()
      pending.current = null
      document.removeEventListener('visibilitychange', onVisibility)
      clearInterval(interval)
    }
  }, [request, enabled])
  const loadOlder = data?.before ? () => request(data.before) : undefined
  return { data, loading, failed, refresh, loadOlder, olderFailed }
}
