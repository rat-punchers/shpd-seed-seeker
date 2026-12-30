import { mkdir, readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { Archive, build } from 'bun'
import { webBuild, workspaceVersion } from './server'

const root = join(import.meta.dir, '../../..')
const hostFolder = 'seed-seeker-host'
const wasm = 'src/engine/pkg/seedfinder_bg.wasm'

async function bundle(path: string, define?: Record<string, string>) {
  const result = await build({
    target: 'bun',
    entrypoints: [join(root, 'web', path)],
    define,
  })
  if (!result.success) {
    const details = result.logs.map((log) => log.message).join('\n')
    throw new Error(`Failed to bundle ${path}${details ? `:\n${details}` : ''}`)
  }
  const [entry] = result.outputs
  if (!entry || result.outputs.length !== 1)
    throw new Error(`Expected a single bundle for ${path}`)
  return entry.text()
}

function readEngineWasm() {
  return readFile(join(root, 'web', wasm)).catch(() => {
    throw new Error('Build the engine first with bun run build:wasm.')
  })
}

export async function packHost(output: string, workerEngine?: Uint8Array) {
  const { dist, assets, wasm: builtEngine } = await webBuild()
  const files: Record<string, string | Uint8Array> = {
    [`${hostFolder}/host.js`]: await bundle('scripts/cluster/host.ts', {
      __CLUSTER_WORKSPACE_VERSION__: JSON.stringify(workspaceVersion()),
    }),
    [`${hostFolder}/COPYING`]: await readFile(join(root, 'COPYING')),
    [`${hostFolder}/NOTICE`]: await readFile(join(root, 'NOTICE')),
    [`${hostFolder}/README.txt`]: `Seed Seeker private web host

Install Bun (built with ${Bun.version}). Keep this directory together.
From the directory where you extracted the archive, run

  bun ${hostFolder}/host.js

By default the host binds 0.0.0.0 and broadcasts on your LAN and tailnet
(only private IPv4 peers are accepted). Pass --host 127.0.0.1 for loopback
only, or --host PRIVATE_IP for one interface. Use --help for port and HTTPS
proxy options.
HTTP is unencrypted. Use only a trusted LAN or an encrypted tailnet.

Open the private controller link in a browser or paste it into Environments
to control from a native Seed Seeker app. Keep the controller link secret.
Helpers on your LAN or tailnet discover this host automatically, or can open
the printed /join URL in a browser. Press Ctrl+C to stop.
For native-only clusters without browsers, you do not need Bun or this archive:
host directly from any native app (desktop or mobile) or with
seed-seeker --cluster-controller --items <FILE>.
`,
  }
  for (const path of assets) {
    const bytes = await readFile(join(dist, path))
    if (path === builtEngine && workerEngine && !bytes.equals(workerEngine))
      throw new Error(
        'The web build uses a different engine. Run bun run build again.'
      )
    files[`${hostFolder}/dist/${path}`] = bytes
  }
  await mkdir(dirname(output), { recursive: true })
  await Archive.write(output, files, { compress: 'gzip' })
}

if (import.meta.main) {
  if (process.argv.slice(2).some((arg) => arg === '--help' || arg === '-h')) {
    console.log('Run bun run build:wasm and bun run build first.')
    console.log('bun run cluster:pack writes the web host archive to dist/.')
    process.exit(0)
  }
  const host = `dist/${hostFolder}.tar.gz`
  try {
    const engine = await readEngineWasm()
    await packHost(join(root, host), engine)
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error))
    process.exit(1)
  }
  console.log(`Created ${host}. On the host machine, run`)
  console.log(`  tar -xzf ${hostFolder}.tar.gz\n  bun ${hostFolder}/host.js`)
}
