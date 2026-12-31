import type { ParsedSeed } from '../../engine/types'
import clusterEngine from '../../generated/cluster-engine.json'
import { recordProgress, runSaturated } from '../search/coordinator-state'
import { tabSearch, updateTabSearch } from '../search/tabs'
import { controller } from './controller'
import {
  $communityBoost,
  $poolBoostStatus,
  CLIENT_WARMUP_MS,
  IDLE_BOOST_STATUS,
  shouldUsePool,
} from './pool-boost-state'
import { type PowChallenge, solvePow } from './pool-pow'
import {
  isValidPoolProbability,
  POOL_CHALLENGE_PATH,
  POOL_PATH,
  POOL_VERSION,
  type PoolSearcherEvent,
  validatePoolQuery,
} from './pool-protocol'
import { poolVolunteer } from './pool-volunteer'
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

function poolWsUrl(origin: string): string {
  const url = new URL(POOL_PATH, origin)
  url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:'
  return url.href
}

/**
 * Optional searcher client for the Seed Guild volunteer pool.
 * Waits through a local warm-up, skips searches averaging < 5 min/match locally,
 * then solves a short PoW and locally re-verifies every remote match.
 */
export class PoolBoostClient {
  private readonly abort = new AbortController()
  private socket?: WebSocket
  private pingTimer?: ReturnType<typeof setInterval>
  private warmupTimer?: ReturnType<typeof setTimeout>
  private controllerSub?: { unsubscribe: () => void }
  private jobId?: string
  private stopped = false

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
    warmupMs = 0
  ) {
    if (
      !this.origin ||
      controller.state.status !== 'standalone' ||
      !isValidPoolProbability(probability) ||
      validatePoolQuery(queryJson) !== null
    )
      return
    this.controllerSub = controller.subscribe(({ status }) => {
      if (status !== 'standalone') this.stop()
    })
    if (warmupMs > 0)
      this.warmupTimer = setTimeout(() => this.checkWarmup(), warmupMs)
    else void this.start()
  }

  private checkWarmup() {
    this.warmupTimer = undefined
    if (this.stopped || controller.state.status !== 'standalone')
      return this.stop()
    const current = tabSearch(this.tab)
    if (
      !current ||
      current.sessionId !== this.sessionId ||
      current.state !== 'running' ||
      !shouldUsePool(current, this.probability)
    )
      return this.stop()
    void this.start()
  }

  private cleanup() {
    clearTimeout(this.warmupTimer)
    clearInterval(this.pingTimer)
    this.warmupTimer = this.pingTimer = undefined
    this.controllerSub?.unsubscribe()
    this.controllerSub = undefined
  }

  private async start() {
    try {
      $poolBoostStatus.set({ ...IDLE_BOOST_STATUS, phase: 'solving' })
      const res = await fetch(`${this.origin}${POOL_CHALLENGE_PATH}`, {
        cache: 'no-store',
        signal: this.abort.signal,
      })
      if (!res.ok) throw new Error('Community pool unavailable on this host.')
      const ch = (await res.json()) as Partial<PowChallenge>
      if (typeof ch.challenge !== 'string' || typeof ch.bits !== 'number')
        throw new Error('Invalid pool challenge.')
      const nonce = await solvePow(ch.challenge, ch.bits, this.abort.signal)
      if (this.stopped || controller.state.status !== 'standalone')
        return this.stop()

      $poolBoostStatus.set({ ...IDLE_BOOST_STATUS, phase: 'connecting' })
      const ws = new WebSocket(poolWsUrl(this.origin))
      this.socket = ws
      ws.addEventListener('open', () => {
        if (this.stopped || controller.state.status !== 'standalone')
          return ws.close()
        ws.send(
          JSON.stringify({
            type: 'submit',
            version: POOL_VERSION,
            engine: clusterEngine.wasm,
            queryJson: this.queryJson,
            ...(this.probability != null
              ? { probability: this.probability }
              : {}),
            startSeed: this.startSeed,
            challenge: ch.challenge,
            nonce,
          })
        )
        this.pingTimer = setInterval(() => {
          if (ws.readyState === WebSocket.OPEN) ws.send('ping')
        }, PING_MS)
      })
      ws.addEventListener('message', ({ data }) => {
        if (this.stopped || typeof data !== 'string' || data === 'pong') return
        this.handleMessage(data)
      })
      ws.addEventListener('close', () => {
        this.cleanup()
        this.socket = undefined
        if (!this.stopped && $poolBoostStatus.get().phase !== 'error')
          $poolBoostStatus.set(IDLE_BOOST_STATUS)
      })
      ws.addEventListener('error', () => {
        if (!this.stopped)
          $poolBoostStatus.set({
            ...IDLE_BOOST_STATUS,
            phase: 'error',
            error: 'Pool connection lost.',
          })
      })
    } catch (err) {
      if (this.stopped) return
      this.cleanup()
      $poolBoostStatus.set({
        ...IDLE_BOOST_STATUS,
        phase: 'error',
        error: err instanceof Error ? err.message : 'Pool unavailable.',
      })
    }
  }

  private handleMessage(raw: string) {
    let msg: PoolSearcherEvent
    try {
      msg = JSON.parse(raw) as PoolSearcherEvent
    } catch {
      return
    }
    if (msg.type === 'accepted') {
      this.jobId = msg.jobId
      $poolBoostStatus.set({
        phase: 'active',
        helpers: msg.volunteers,
        rate: 0,
        tested: 0,
      })
      return
    }
    if (msg.type === 'error') {
      this.cleanup()
      $poolBoostStatus.set({
        ...IDLE_BOOST_STATUS,
        phase: 'error',
        error: msg.message,
      })
      this.socket?.close()
      this.socket = undefined
      return
    }
    if (msg.type === 'batch' && msg.jobId === this.jobId) {
      if (!remoteMatchesValid(this.queryJson, msg.matches)) {
        this.send({ type: 'reject', jobId: msg.jobId, leaseId: msg.leaseId })
        return
      }
      this.applyBatch(msg.tested, msg.matches, msg.helpers, msg.rate)
    }
  }

  private applyBatch(
    tested: number,
    matches: ParsedSeed[],
    helpers: number,
    rate: number
  ) {
    const current = tabSearch(this.tab)
    if (
      !current ||
      current.sessionId !== this.sessionId ||
      current.state !== 'running'
    )
      return
    const now = performance.now()
    $poolBoostStatus.setState((prev) => ({
      ...prev,
      phase: 'active',
      helpers,
      rate,
      tested: prev.tested + tested,
    }))
    updateTabSearch(this.tab, (state) => {
      if (state.sessionId !== this.sessionId || state.state !== 'running')
        return state
      const poolTested = (state.poolTested ?? 0) + tested
      return recordProgress(
        { ...state, poolTested },
        state.tested + tested,
        matches,
        now
      )
    })
    const updated = tabSearch(this.tab)
    if (updated && runSaturated(updated)) {
      this.stop()
      this.onSaturated()
    }
  }

  private send(payload: unknown) {
    if (this.socket?.readyState === WebSocket.OPEN) {
      try {
        this.socket.send(JSON.stringify(payload))
      } catch {}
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

export function stopPoolBoost(client?: PoolBoostClient, searching = false) {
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
): PoolBoostClient | undefined {
  if (!$communityBoost.state || !isValidPoolProbability(probability))
    return undefined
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
