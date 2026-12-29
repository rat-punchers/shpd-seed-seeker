import { createHash } from 'node:crypto'
import { availableParallelism, hostname } from 'node:os'
import { createInterface } from 'node:readline'
import { parseArgs, stripVTControlCharacters } from 'node:util'
import { file } from 'bun'
import {
  Helper,
  type HelperStatus,
} from '../../src/features/environments/helper'
import {
  JOIN_PATH,
  MAX_NAME,
  MAX_WORKERS,
  validCount,
  validName,
  validToken,
} from '../../src/features/environments/protocol'
import { formatRate } from '../../src/shared/format'
import { privateAddress } from './address'

const source = import.meta.path.endsWith('.ts')
const max = Math.min(MAX_WORKERS, availableParallelism())
const command = source ? 'bun run cluster:worker' : 'bun worker.js'
const usage = `${command} [--name LABEL] [--workers 1-${max}]
Defaults to the machine name and one worker.
Paste the pairing link from Environments on stdin. Ctrl+C stops and unpairs.`

function fail(message: string): never {
  console.error(message)
  process.exit(1)
}

function options() {
  try {
    return parseArgs({
      options: {
        name: {
          type: 'string',
          default: hostname().split('.')[0]?.slice(0, MAX_NAME),
        },
        workers: { type: 'string', default: '1' },
        help: { type: 'boolean', short: 'h' },
      },
    }).values
  } catch {
    // parseArgs includes unexpected arguments (possibly a link) in its error.
    fail(`Invalid arguments.\n${usage}`)
  }
}

// Keep the link out of argv, shell history and terminal scrollback.
async function pairingLink() {
  const terminal = Boolean(process.stdin.isTTY)
  if (terminal)
    process.stderr.write('Pairing link from Environments (hidden): ')
  const input = createInterface({ input: process.stdin, terminal })
  input.on('SIGINT', () => {
    input.close()
    process.stderr.write('\n')
    process.exit(130)
  })
  try {
    for await (const line of input) return line.trim()
  } finally {
    input.close()
    if (terminal) process.stderr.write('\n')
  }
  return ''
}

const values = options()
if (values.help) {
  console.log(usage)
  process.exit(0)
}
const capacity = Number(values.workers)
if (!/^\d+$/.test(values.workers) || !validCount(capacity, max))
  fail(`--workers must be a whole number from 1 to ${max} on this machine.`)
const name = values.name?.trim()
if (!name || !validName(name))
  fail(`--name must be 1 to ${MAX_NAME} characters.`)

const root = new URL(source ? '../../src/' : './src/', import.meta.url)
const wasm = file(new URL('engine/pkg/seedfinder_bg.wasm', root))
const scan = new URL(`features/search/worker.${source ? 'ts' : 'js'}`, root)
if (!(await wasm.exists()) || !(await file(scan).exists()))
  fail(
    source
      ? 'Build the engine first with bun run build:wasm.'
      : 'Missing helper files. Extract the entire archive.'
  )
const engine = createHash('sha256')
  .update(await wasm.bytes())
  .digest('hex')
const link = await pairingLink()
const url = URL.canParse(link) ? new URL(link) : null
const token = url && new URLSearchParams(url.hash.slice(1)).get('join')
if (
  !url ||
  !token ||
  !validToken(token) ||
  url.hash !== `#join=${token}` ||
  url.search ||
  (url.protocol === 'http:' && !privateAddress(url.hostname)) ||
  url.pathname !== JOIN_PATH ||
  url.username ||
  url.password ||
  !['https:', 'http:'].includes(url.protocol)
)
  fail('Expected a one-time helper pairing link from Environments on stdin.')

let stopping = false
let lastState = ''
let sample = { at: 0, tested: 0 }

function stop() {
  if (stopping) return
  stopping = true
  helper.close(true)
}

function status({ peer, error, active, tested, matches, rate }: HelperStatus) {
  if (error) {
    console.error(
      error === 'Engine or protocol mismatch'
        ? 'Engine or protocol mismatch. Use a helper from the same build as the controller.'
        : 'Pairing ended. Get a new helper link from Environments.'
    )
    process.exitCode = 1
    return
  }
  if (!stopping && peer && !validCount(peer.workers, capacity)) {
    console.error('The controller requested an invalid worker count.')
    process.exitCode = 1
    return stop()
  }
  let state = stopping ? 'Stopped' : 'Reconnecting…'
  if (!stopping && peer) {
    const label = stripVTControlCharacters(peer.name).replace(/[\r\n]/g, ' ')
    const mode = !peer.enabled ? 'disabled' : active ? 'scanning' : 'idle'
    state = `${label} · ${mode} · ${peer.workers} worker${peer.workers === 1 ? '' : 's'}`
  }
  const now = performance.now()
  const elapsed = now - sample.at
  const count = tested - sample.tested
  // Assignments can change rapidly. Show transitions, a periodic rate, and
  // a final rate even for short jobs that finished before the first tick.
  if (state === lastState && (!count || elapsed < 5_000)) return
  const progress =
    count > 0
      ? ` · ${formatRate(rate || (count * 1_000) / Math.max(1, elapsed))} · ${tested} tested · ${matches} matches`
      : ''
  console.log(state + progress)
  lastState = state
  sample = { at: now, tested }
}

console.log('Connecting… Press Ctrl+C to stop and unpair.')
const helper = new Helper(
  { origin: url.origin, engine },
  { role: 'join', token, device: { name, capacity, kind: 'headless' } },
  () => new Worker(scan, { type: 'module' }),
  status
)
process.once('SIGINT', stop)
process.once('SIGTERM', stop)
