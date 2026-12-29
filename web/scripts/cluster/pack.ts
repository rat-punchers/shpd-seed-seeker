import { mkdir, readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { Archive, build } from 'bun'
import { webBuild } from './server'

const root = join(import.meta.dir, '../../..')
const workerFolder = 'seed-seeker-worker'
const hostFolder = 'seed-seeker-host'
const wasm = 'src/engine/pkg/seedfinder_bg.wasm'

async function bundle(path: string) {
  const { outputs } = await build({
    target: 'bun',
    entrypoints: [join(root, 'web', path)],
  })
  const [entry] = outputs
  if (!entry || outputs.length !== 1)
    throw new Error(`Expected a single bundle for ${path}`)
  return entry.text()
}

function readWorkerEngine() {
  // Keep the scan worker's relative URL to the engine intact. Pass bytes to
  // Archive explicitly, as a lazy Bun.file can become an empty archive entry.
  return readFile(join(root, 'web', wasm)).catch(() => {
    throw new Error('Build the engine first with bun run build:wasm.')
  })
}

export async function packWorker(output: string, engine?: Uint8Array) {
  const folder = workerFolder
  const files = {
    [`${folder}/worker.js`]: await bundle('scripts/cluster/worker.ts'),
    [`${folder}/src/features/search/worker.js`]: await bundle(
      'src/features/search/worker.ts'
    ),
    [`${folder}/${wasm}`]: engine ?? (await readWorkerEngine()),
    [`${folder}/COPYING`]: await readFile(join(root, 'COPYING')),
    [`${folder}/NOTICE`]: await readFile(join(root, 'NOTICE')),
    [`${folder}/README.txt`]: `Seed Seeker headless helper

Run with Bun (built with ${Bun.version}) on Linux or macOS.

  bun worker.js --name my-machine --workers 1

Paste a one-time pairing link from Environments on your trusted controller.
Keep this directory together. No checkout, build tools or packages are needed.
Use Ctrl+C to stop and unpair. Use bun worker.js --help for the local limit.
`,
  }
  await mkdir(dirname(output), { recursive: true })
  await Archive.write(output, files, { compress: 'gzip' })
}

export async function packHost(output: string, workerEngine?: Uint8Array) {
  const { dist, assets, wasm: builtEngine } = await webBuild()
  const files: Record<string, string | Uint8Array> = {
    [`${hostFolder}/host.js`]: await bundle('scripts/cluster/host.ts'),
    [`${hostFolder}/COPYING`]: await readFile(join(root, 'COPYING')),
    [`${hostFolder}/NOTICE`]: await readFile(join(root, 'NOTICE')),
    [`${hostFolder}/README.txt`]: `Seed Seeker private host

Install Bun (built with ${Bun.version}). Keep this directory together.
From the directory where you extracted the archive, run

  bun ${hostFolder}/host.js --host PRIVATE_IP

Replace PRIVATE_IP with this machine's LAN or tailnet IPv4 address.
HTTP is unencrypted. Use only a trusted LAN or an encrypted tailnet.
Omit --host for loopback only. Use --help for port and HTTPS proxy options.

Open the private controller link in a browser or paste it into Environments
to control from a native Seed Seeker app. Keep the controller link secret.
Share only one-time pairing links from Environments. Press Ctrl+C to stop.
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
    console.log(
      'bun run cluster:pack writes the host and worker archives to dist/.'
    )
    process.exit(0)
  }
  const host = `dist/${hostFolder}.tar.gz`
  const worker = `dist/${workerFolder}.tar.gz`
  try {
    const engine = await readWorkerEngine()
    await packHost(join(root, host), engine)
    await packWorker(join(root, worker), engine)
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error))
    process.exit(1)
  }
  console.log(`Created ${host}. On the host machine, run`)
  console.log(
    `  tar -xzf ${hostFolder}.tar.gz\n  bun ${hostFolder}/host.js --host PRIVATE_IP`
  )
  console.log(`Created ${worker}. On the helper machine, run`)
  console.log(
    `  tar -xzf ${workerFolder}.tar.gz\n  bun ${workerFolder}/worker.js --help`
  )
}
