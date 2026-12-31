import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Plugin } from 'vite'
import { SHPD_VERSION } from '../src/engine/constants.ts'

async function workspaceVersion(root: string): Promise<string> {
  const manifest = await readFile(join(root, '../Cargo.toml'), 'utf8')
  const section = manifest.match(
    /\[workspace\.package\]([\s\S]*?)(?:\r?\n\[|$)/
  )?.[1]
  const version = section?.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1]
  if (!version) throw new Error('Missing workspace version in Cargo.toml')
  return version
}

/**
 * Writes the built WASM hash and native engine identifier into `dist/` so the
 * Cloudflare Worker can validate browser and native peers from deployed assets.
 */
export function clusterEngineManifest(): Plugin {
  let root = process.cwd()
  return {
    name: 'seed-seeker-cluster-engine',
    apply: 'build',
    enforce: 'post',
    configResolved(config) {
      root = config.root
    },
    async writeBundle(options, bundle) {
      if (!options.dir) return
      const wasmEntry = Object.entries(bundle).find(
        ([name, asset]) =>
          asset.type === 'asset' &&
          /^assets\/seedfinder_bg-[\w-]+\.wasm$/.test(name)
      )
      if (wasmEntry?.[1].type !== 'asset')
        this.error('Missing built seedfinder_bg-*.wasm asset')
      const source = wasmEntry[1].source
      const bytes =
        typeof source === 'string' ? Buffer.from(source, 'utf8') : source
      const wasm = createHash('sha256').update(bytes).digest('hex')
      const version = await workspaceVersion(root)
      const manifest = { wasm, native: `native/${version}/${SHPD_VERSION}` }
      await writeFile(
        join(options.dir, 'cluster-engine.json'),
        `${JSON.stringify(manifest)}\n`
      )
    },
  }
}
