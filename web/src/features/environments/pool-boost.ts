import { isNativeHost } from '../../engine/native-host'
import type { ParsedSeed } from '../../engine/types'
import clusterEngine from '../../generated/cluster-engine.json'
import { recordProgress, runSaturated } from '../search/coordinator-state'
import { PoolRate, withPoolRate } from '../search/rate'
import { tabSearch, updateTabSearch } from '../search/tabs'
import { plainError } from './client-frames'
import { canUsePool, controller, isPublicRoom } from './controller'
import {
  $communityBoost,
  $poolBoostStatus,
  CLIENT_WARMUP_MS,
  IDLE_BOOST_STATUS,
  rememberLease,
  setBoostPhase,
  shouldUsePool,
} from './pool-boost-state'
import { searcherEvent, validChallenge } from './pool-events'
import { solvePow } from './pool-pow'
import {
  isValidPoolProbability,
  POOL_CHALLENGE_PATH,
  POOL_VERSION,
  type PoolSearcherEvent,
  poolWsUrl,
  validatePoolQuery,
} from './pool-protocol'
import { poolVolunteer } from './pool-volunteer'
import { MAX_BUFFERED_BYTES } from './protocol'
import { remoteMatchesValid } from './verify-remote'

export {
  $communityBoost,
  $poolBoostStatus,
  CLIENT_MIN_WAIT_MS,
  CLIENT_WARMUP_MS,
  type PoolBoostStatus,
  setCommunityBoost,
  shouldUsePool,
} from './pool-boost-state'

const PING_MS = 25_000

/** Optional searcher client for the Seed Guild volunteer pool. Skips searches
 * averaging < 5 min/match locally and re-verifies every remote match. */
export class PoolBoostClient {
  private readonly abort = new AbortController()
  private socket?: WebSocket
  private pingTimer?: ReturnType<typeof setInterval>
  private warmupTimer?: ReturnType<typeof setTimeout>
  private controllerSub?: { unsubscribe: () => void }
  private jobId?: string
  private stopped = false
  /** False only while work can still arrive. */
  ended = true
  private poolRate?: PoolRate
  private readonly seenLeases = new Set<number>()

  constructor(
    private readonly tab: number,
    private readonly sessionId: number,
    private readonly queryJson: string,
    private readonly startSeed: number,
    private readonly probability: number | null | undefined,
    private readonly onSaturated: () => void,
    private readonly origin = typeof location !== 'undefined'
      ? location.origin
      : '',
    warmupMs = 0,
    private readonly onBatch?: (tested: number, matches: ParsedSeed[]) => void
  ) {
    if (
      isNativeHost() ||
      !this.origin ||
      !canUsePool() ||
      !isValidPoolProbability(probability) ||
      validatePoolQuery(queryJson) !== null
    )
      return
    this.ended = false
    this.controllerSub = controller.subscribe(() => {
      if (!canUsePool()) this.stop()
    })
    if (warmupMs > 0)
      this.warmupTimer = setTimeout(() => this.checkWarmup(), warmupMs)
    else void this.start()
  }

  private checkWarmup() {
    this.warmupTimer = undefined
    if (this.stopped || !canUsePool()) return this.stop()
    const current = tabSearch(this.tab)
    if (
      !current ||
      current.sessionId !== this.sessionId ||
      current.state !== 'running' ||
      !shouldUsePool(current, this.probability, isPublicRoom(controller.state))
    )
      return this.stop()
    void this.start()
  }

  private cleanup() {
    this.ended = true
    clearTimeout(this.warmupTimer)
    clearInterval(this.pingTimer)
    this.warmupTimer = this.pingTimer = undefined
    this.controllerSub?.unsubscribe()
    this.controllerSub = this.poolRate = undefined
    this.refreshRate()
  }

  /** Lets the rate fall once packets stop arriving. */
  private refreshRate() {
    const now = performance.now()
    const rate = this.poolRate?.read(now) ?? 0
    updateTabSearch(this.tab, (s) =>
      s.sessionId === this.sessionId ? withPoolRate(s, rate) : s
    )
  }

  private async start() {
    try {
      setBoostPhase('solving')
      const res = await fetch(`${this.origin}${POOL_CHALLENGE_PATH}`, {
        cache: 'no-store',
        signal: this.abort.signal,
      })
      if (!res.ok) throw new Error('Community pool unavailable on this host.')
      const ch: unknown = await res.json()
      if (!validChallenge(ch)) throw new Error('Invalid pool challenge.')
      const nonce = await solvePow(ch.challenge, ch.bits, this.abort.signal)
      if (this.stopped || !canUsePool()) return this.stop()

      setBoostPhase('connecting')
      const ws = new WebSocket(poolWsUrl(this.origin))
      this.socket = ws
      ws.addEventListener('open', () => {
        if (this.stopped || !canUsePool()) return ws.close()
        this.send({
          type: 'submit',
          version: POOL_VERSION,
          engine: clusterEngine.wasm,
          queryJson: this.queryJson,
          probability: this.probability,
          startSeed: this.startSeed,
          challenge: ch.challenge,
          nonce,
        })
        if (this.socket === ws)
          this.pingTimer = setInterval(() => {
            this.send('ping')
            this.refreshRate()
          }, PING_MS)
      })
      ws.addEventListener('message', ({ data }) => {
        if (this.socket !== ws || typeof data !== 'string' || data === 'pong')
          return
        this.handleMessage(data)
      })
      ws.addEventListener('close', () => {
        if (this.socket !== ws) return
        this.cleanup()
        this.socket = undefined
        if (!this.stopped && $poolBoostStatus.get().phase !== 'error')
          $poolBoostStatus.set(IDLE_BOOST_STATUS)
      })
      ws.addEventListener('error', () => {
        if (this.socket === ws) setBoostPhase('error', 'Pool connection lost.')
      })
    } catch (err) {
      if (this.stopped) return
      this.cleanup()
      const msg = err instanceof Error ? err.message : undefined
      setBoostPhase('error', plainError(msg, 'Pool unavailable.'))
    }
  }

  private handleMessage(raw: string) {
    const msg = searcherEvent(raw)
    if (!msg) return
    if (msg.type === 'accepted') {
      if (this.jobId) return
      this.jobId = msg.jobId
      this.poolRate = new PoolRate(performance.now())
      $poolBoostStatus.set({ phase: 'active', helpers: 0, rate: 0, tested: 0 })
      return
    }
    if (msg.type === 'error') return this.fail(msg.message)
    if (msg.jobId !== this.jobId) return
    if (msg.type === 'reject') this.send(msg)
    else if (msg.type === 'batch') this.applyBatch(msg)
  }

  private applyBatch(msg: Extract<PoolSearcherEvent, { type: 'batch' }>) {
    const current = tabSearch(this.tab)
    if (
      !current ||
      current.sessionId !== this.sessionId ||
      current.state !== 'running'
    )
      return
    const { tested, matches, helpers, rate, jobId, leaseId } = msg
    if (!rememberLease(this.seenLeases, leaseId)) return
    if (!remoteMatchesValid(this.queryJson, matches))
      return this.send({ type: 'reject', jobId, leaseId })
    const now = performance.now()
    if (tested) this.poolRate?.add(tested, now)
    const poolRate = this.poolRate?.read(now) ?? 0
    $poolBoostStatus.setState((prev) => ({
      ...prev,
      phase: 'active',
      helpers: tested ? helpers : prev.helpers,
      rate,
      tested: prev.tested + tested,
    }))
    updateTabSearch(this.tab, (state) => {
      if (state.sessionId !== this.sessionId || state.state !== 'running')
        return state
      const poolTested = (state.poolTested ?? 0) + tested
      const swapped = withPoolRate(state, poolRate)
      return recordProgress(
        { ...state, poolTested, poolRate },
        state.tested + tested,
        matches,
        now,
        { rate: swapped.rate, rateSamples: state.rateSamples }
      )
    })
    this.onBatch?.(tested, matches)
    const updated = tabSearch(this.tab)
    if (updated && runSaturated(updated)) {
      this.stop()
      this.onSaturated()
    }
  }

  private fail(error: string) {
    this.cleanup()
    setBoostPhase('error', error)
    this.socket?.close()
    this.socket = undefined
  }

  private send(payload: unknown) {
    const ws = this.socket
    if (ws?.readyState !== WebSocket.OPEN) return
    if (ws.bufferedAmount > MAX_BUFFERED_BYTES)
      return this.fail('Pool connection overloaded.')
    try {
      ws.send(payload === 'ping' ? payload : JSON.stringify(payload))
    } catch {
      this.fail('Pool connection lost.')
    }
  }

  stop() {
    if (this.stopped) return
    this.stopped = true
    this.abort.abort()
    this.cleanup()
    if (this.jobId) this.send({ type: 'withdraw', jobId: this.jobId })
    this.socket?.close()
    this.socket = undefined
    $poolBoostStatus.set(IDLE_BOOST_STATUS)
  }
}

export const stopPoolBoost = (client?: PoolBoostClient, searching = false) => {
  client?.stop()
  poolVolunteer.broadcastSearching(searching)
}

export function startPoolBoostIfEnabled(
  tab: number,
  sessionId: number,
  queryJson: string,
  startSeed: number,
  probability: number | null | undefined,
  onSaturated: () => void,
  warmupMs = CLIENT_WARMUP_MS
) {
  if (
    isNativeHost() ||
    !$communityBoost.state ||
    !isValidPoolProbability(probability)
  )
    return
  return new PoolBoostClient(
    tab,
    sessionId,
    queryJson,
    startSeed,
    probability,
    onSaturated,
    undefined,
    warmupMs
  )
}
