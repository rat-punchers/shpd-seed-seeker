import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { file, Glob } from 'bun'
import { privateAddress } from './address'

declare const __CLUSTER_WORKSPACE_VERSION__: string | undefined

/** Reads the workspace version injected by pack.ts, or Cargo.toml in dev. */
export function workspaceVersion() {
  if (typeof __CLUSTER_WORKSPACE_VERSION__ === 'string')
    return __CLUSTER_WORKSPACE_VERSION__
  const manifest = readFileSync(
    join(import.meta.dir, '../../../Cargo.toml'),
    'utf8'
  )
  const section = manifest.match(
    /\[workspace\.package\]([\s\S]*?)(?:\r?\n\[|$)/
  )?.[1]
  const version = section?.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1]
  if (!version) throw new Error('Missing workspace version in Cargo.toml.')
  return version
}

export function matchesFixedHost(header: string | null, address: URL) {
  if (!header) return false
  const normalized = header.toLowerCase()
  const defaultPort = address.protocol === 'https:' ? ':443' : ':80'
  const stripped =
    !address.port && normalized.endsWith(defaultPort)
      ? normalized.slice(0, -defaultPort.length)
      : normalized
  return stripped === address.host.toLowerCase()
}

export function matchesWildcardHost(header: string | null, boundPort: number) {
  if (!header) return false
  const normalized = header.toLowerCase()
  const stripped =
    boundPort === 80 && normalized.endsWith(':80')
      ? normalized.slice(0, -3)
      : normalized
  const idx = stripped.lastIndexOf(':')
  const hostPart = idx >= 0 ? stripped.slice(0, idx) : stripped
  const port = idx >= 0 ? Number(stripped.slice(idx + 1)) : 80
  if (!Number.isInteger(port) || port !== boundPort) return false
  return hostPart === 'localhost' || privateAddress(hostPart)
}

/** Archive entries and HTTP paths use relative names with forward slashes. */
export function assetPaths(paths: Iterable<string>) {
  const assets = new Set<string>()
  for (const path of paths) {
    const name = path.replaceAll('\\', '/')
    if (
      name
        .split('/')
        .some((part) => !part || part.startsWith('.') || part.includes(':'))
    )
      continue
    assets.add(name)
  }
  return assets
}

/** Only the static build belongs in the archive or the HTTP asset list. */
export async function webBuild() {
  const source = import.meta.path.endsWith('.ts')
  const dist = join(import.meta.dir, source ? '../../dist' : 'dist')
  const missing = source
    ? 'Build the web app first with bun run build:wasm and bun run build.'
    : 'Missing web assets. Extract the entire host archive and keep dist beside host.js.'
  if (!existsSync(dist)) throw new Error(missing)
  const assets = assetPaths(
    new Glob('**/*').scanSync({ cwd: dist, onlyFiles: true })
  )
  const wasm = [...assets].find((name) =>
    /^assets\/seedfinder_bg-[\w-]+\.wasm$/.test(name)
  )
  if (!wasm || !assets.has('index.html') || !assets.has('_headers'))
    throw new Error(missing)
  const headers = await file(join(dist, '_headers')).text()
  const csp = headers.match(/Content-Security-Policy: (.+)/)?.[1]?.trim()
  if (!csp) throw new Error(`Missing web build CSP. ${missing}`)
  return { dist, assets, wasm, csp }
}
