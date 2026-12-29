import { expect, it } from 'bun:test'
import { createHash } from 'node:crypto'
import { on } from 'node:events'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { Archive, readableStreamToText, spawn, spawnSync } from 'bun'
import { packWorker } from '../../../scripts/cluster/pack'
import { startServer } from '../../../scripts/cluster/server'
import {
  type Assignment,
  claimHost,
  type Hello,
  type HostEvent,
  type HostRequest,
  JOIN_PATH,
  MAX_WORKERS,
  SOCKET_PATH,
  VERSION,
} from '../../../src/features/environments/protocol'

const web = join(import.meta.dir, '../../..')
const source = join(web, 'scripts/cluster/worker.ts')
const bun = [process.execPath, '--no-install']
const built = existsSync(join(web, 'dist/index.html'))

it('explains local limits and rejects invalid input without echoing it', () => {
  const run = (...args: string[]) =>
    spawnSync([...bun, source, ...args], { stdin: 'ignore', timeout: 2_000 })
  // Happy DOM's hardwareConcurrency can differ from the subprocess's.
  const help = run('--help')
  expect(help.exitCode).toBe(0)
  const max = Number(help.stdout.toString().match(/--workers 1-(\d+)/)?.[1])
  expect(max).toBeGreaterThan(0)
  expect(max).toBeLessThanOrEqual(MAX_WORKERS)
  for (const value of ['0', '1.5', String(max + 1)]) {
    const result = run('--workers', value)
    expect(result.exitCode).toBe(1)
    expect(result.stderr.toString()).toContain('--workers')
  }
  expect(run('--name', ' ').exitCode).toBe(1)
  expect(run().stderr.toString()).toContain('pairing link')
  for (const url of [
    'http://example.org',
    'http://8.8.8.8',
    'http://127.0.0.1/join?extra=1',
  ]) {
    const token = 'a'.repeat(32)
    const link = url.includes('?') ? url : `${url}/join`
    const bad = spawnSync([...bun, source], {
      stdin: Buffer.from(`${link}#join=${token}\n`),
      timeout: 2_000,
    })
    expect(bad.exitCode).toBe(1)
    expect(bad.stderr.toString()).toContain('pairing link')
    expect(bad.stderr.toString()).not.toContain(token)
  }
  const unexpected = run('http://example.invalid/join#join=do-not-echo')
  expect(unexpected.exitCode).toBe(1)
  expect(unexpected.stderr.toString()).not.toContain('do-not-echo')
})

it.if(built)('exits on a rejected invitation without printing it', async () => {
  const server = await startServer({ host: '127.0.0.1', port: 0 })
  try {
    const link = `${new URL(server.url).origin}${JOIN_PATH}#join=invalid-invite${'0'.repeat(18)}`
    const child = spawn([...bun, source], {
      stdin: Buffer.from(`${link}\n`),
      stdout: 'pipe',
      stderr: 'pipe',
      timeout: 3_000,
      killSignal: 'SIGKILL',
    })
    expect(await child.exited).toBe(1)
    const errors = await readableStreamToText(child.stderr)
    expect(errors).toContain('new helper link')
    expect(errors + (await readableStreamToText(child.stdout))).not.toContain(
      'invalid-invite'
    )
  } finally {
    await server.stop()
  }
})

const command: Assignment = {
  type: 'scan',
  slot: 0,
  job: -7,
  range: { startSeed: 0, endSeedExclusive: 3 },
  queryJson: JSON.stringify({ max_depth: 3, requirements: [{ kind: 'ring' }] }),
}

async function scan(entry: string, cwd: string, signal: 'SIGINT' | 'SIGTERM') {
  const engine = createHash('sha256')
    .update(await readFile(join(web, 'src/engine/pkg/seedfinder_bg.wasm')))
    .digest('hex')
  const server = await startServer({ host: '127.0.0.1', port: 0 })
  const { origin, host, hash } = new URL(server.url)
  // Happy DOM supplies a synthetic Origin. Use Bun's native WebSocket.
  const { WebSocket } = process.getBuiltinModule('undici') as Pick<
    typeof globalThis,
    'WebSocket'
  >
  const socket = new WebSocket(`ws://${host}${SOCKET_PATH}`)
  const send = (message: Hello | HostRequest) =>
    socket.send(JSON.stringify(message))
  const child = spawn([...bun, entry, '--name', 'Test', '--workers', '1'], {
    cwd,
    stdin: 'pipe',
    stdout: 'pipe',
    stderr: 'pipe',
    timeout: 5_000,
    killSignal: 'SIGKILL',
  })
  let invitation = ''
  let finished = false
  try {
    socket.onopen = () => {
      send({
        type: 'hello',
        version: VERSION,
        engine,
        ...claimHost(new URLSearchParams(hash.slice(1)).get('host') ?? ''),
      })
      send({ type: 'invite' })
    }
    for await (const [event] of on(socket, 'message', {
      signal: AbortSignal.timeout(5_000),
    })) {
      if (event.data === 'ping') {
        socket.send('pong')
        continue
      }
      const message: HostEvent = JSON.parse(event.data)
      if (message.type === 'invitation' && message.invite) {
        invitation = message.invite.token
        child.stdin.write(`${origin}${JOIN_PATH}#join=${invitation}\n`)
        child.stdin.end()
      }
      if (message.type === 'roster') {
        const [peer] = message.peers
        if (finished) {
          expect(message.peers).toEqual([])
          break
        }
        if (!peer) continue
        expect(peer).toMatchObject({
          name: 'Test',
          kind: 'headless',
          workers: 1,
          capacity: 1,
        })
        send({ type: 'send', id: peer.id, command })
      }
      if (message.type === 'report') {
        expect(message.report).toMatchObject({
          type: 'progress',
          job: command.job,
          from: 0,
          to: 3,
          matches: [{ code: 'AAA-AAA-AAA' }, { code: 'AAA-AAA-AAC' }],
        })
        finished = true
        child.kill(signal)
      }
    }
    expect(finished).toBe(true)
    expect(await child.exited).toBe(0)
    const output = await readableStreamToText(child.stdout)
    const errors = await readableStreamToText(child.stderr)
    expect((output + errors).includes(invitation)).toBe(false)
    expect(errors).toBe('')
    expect(output).toMatch(/[1-9][\d.KMBT]*\/s · 3 tested · 2 matches/)
  } finally {
    if (child.exitCode === null) child.kill('SIGKILL')
    await child.exited
    socket.close()
    await server.stop()
  }
}

it.if(built)(
  'pairs, scans and cleanly unpairs from source and an isolated archive',
  async () => {
    const cwd = await mkdtemp(join(tmpdir(), 'seed-worker-'))
    try {
      await scan(source, cwd, 'SIGINT')
      const path = join(cwd, 'worker.tar.gz')
      await packWorker(path)
      await new Archive(await readFile(path)).extract(cwd)
      const folder = join(cwd, 'seed-seeker-worker')
      for (const name of ['COPYING', 'NOTICE']) {
        expect(await readFile(join(folder, name), 'utf8')).toEqual(
          await readFile(join(web, '..', name), 'utf8')
        )
      }
      await scan(join(folder, 'worker.js'), cwd, 'SIGTERM')
    } finally {
      await rm(cwd, { recursive: true, force: true })
    }
  },
  15_000
)
