import { expect, it } from 'bun:test'
import { createHash } from 'node:crypto'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { Archive, fetch, Glob, spawn, spawnSync } from 'bun'
import { packHost } from '../../../scripts/cluster/pack'
import { assetPaths } from '../../../scripts/cluster/server'

const dist = join(import.meta.dir, '../../../dist')
const folder = 'seed-seeker-host'
const command = [process.execPath, '--no-install', `${folder}/host.js`]

it('uses relative web and archive paths with either platform separator', () => {
  const paths = assetPaths([
    'assets\\seedfinder_bg-example.wasm',
    'find/advanced.html',
    '..\\Cargo.toml',
    '/tmp/index.html',
    'C:\\temp\\index.html',
    'assets/.hidden',
  ])
  expect([...paths]).toEqual([
    'assets/seedfinder_bg-example.wasm',
    'find/advanced.html',
  ])
})

// Only return the origin. Keep the private controller link out of test logs,
// even if an assertion or an HTTP request fails.
async function loopbackOrigin(stdout: ReadableStream<Uint8Array>) {
  let output = ''
  for await (const chunk of stdout) {
    output += Buffer.from(chunk).toString()
    const origin = output.match(/(http:\/\/127\.0\.0\.1:\d+)\/#host=/)?.[1]
    if (origin) return origin
  }
  throw new Error('Portable host exited before startup')
}

async function checkServer(cwd: string, wasm: string) {
  const child = spawn([...command, '--host', '127.0.0.1', '--port', '0'], {
    cwd,
    stdin: 'ignore',
    stdout: 'pipe',
    stderr: 'pipe',
    timeout: 5_000,
    killSignal: 'SIGKILL',
  })
  try {
    const origin = await loopbackOrigin(child.stdout)
    const page = await fetch(origin)
    expect(page.status).toBe(200)
    const engine = await fetch(`${origin}/${wasm}`)
    expect(engine.status).toBe(200)
    const hash = createHash('sha256')
      .update(await readFile(join(dist, wasm)))
      .digest('hex')
    expect(
      createHash('sha256')
        .update(await engine.bytes())
        .digest('hex')
    ).toBe(hash)
    expect(await page.text()).toContain(
      `<meta name="seed-cluster" content="${hash}">`
    )
    for (const name of ['host.js', 'NOTICE', '_headers'])
      expect((await fetch(`${origin}/${name}`)).status).toBe(404)
    child.kill('SIGTERM')
    expect(await child.exited).toBe(0)
  } finally {
    if (child.exitCode === null) child.kill('SIGKILL')
    await child.exited
  }
}

it.if(existsSync(join(dist, 'index.html')))(
  'packs only the host and static web build and serves it outside the checkout',
  async () => {
    const cwd = await mkdtemp(join(tmpdir(), 'seed host-'))
    try {
      const path = join(cwd, 'host.tar.gz')
      await expect(packHost(path, new Uint8Array(0))).rejects.toThrow(
        /bun run build/
      )
      expect(existsSync(path)).toBe(false)
      await packHost(path)
      const archive = new Archive(await readFile(path))
      const assets = [...new Glob('**/*').scanSync({ cwd: dist })].map((name) =>
        name.replaceAll('\\', '/')
      )
      const expected = [
        'host.js',
        'COPYING',
        'NOTICE',
        'README.txt',
        ...assets.map((name) => `dist/${name}`),
      ]
      expect([...(await archive.files()).keys()].sort()).toEqual(
        expected.map((name) => `${folder}/${name}`).sort()
      )
      await archive.extract(cwd)
      const run = (...args: string[]) =>
        spawnSync([...command, ...args], {
          cwd,
          timeout: 2_000,
          killSignal: 'SIGKILL',
        })
      const help = run('--help')
      expect(help.exitCode).toBe(0)
      expect(help.stdout.toString()).toContain(
        'bun seed-seeker-host/host.js [--host'
      )
      expect(help.stdout.toString()).toContain('HTTP is unencrypted')
      const wasm = assets.find((name) =>
        name.startsWith('assets/seedfinder_bg-')
      )
      if (!wasm) throw new Error('Missing built engine')
      await checkServer(cwd, wasm)
      await rm(join(cwd, folder, 'dist', '_headers'))
      const missing = run('--port', '0')
      expect(missing.exitCode).toBe(1)
      expect(missing.stderr.toString()).toContain(
        'Extract the entire host archive'
      )
    } finally {
      await rm(cwd, { recursive: true, force: true })
    }
  },
  15_000
)
