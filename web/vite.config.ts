import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'
import wasm from 'vite-plugin-wasm'
import { THEME_SCRIPT } from './src/app/theme-script.ts'
import { appConfig, configScript } from './src/config.ts'
import { clusterEngineManifest } from './vite/cluster-engine.ts'
import { contentSecurityPolicy } from './vite/csp.ts'
import { fontPreload } from './vite/font-preload.ts'
import { devScreenShell } from './vite/screen-shells.ts'

// Ports from the repository's block (see AGENTS.md).
const DEV_PORT = 46000
const PREVIEW_PORT = 46001

/** Embeds the build config, then the pre-paint theme script, first in `<head>`. */
function documentScripts(): Plugin {
  let script = configScript()
  return {
    name: 'seed-seeker-document-scripts',
    configResolved(config) {
      script = configScript(appConfig(config.base))
    },
    transformIndexHtml: () => [
      { tag: 'script', children: script, injectTo: 'head-prepend' },
      { tag: 'script', children: THEME_SCRIPT, injectTo: 'head' },
    ],
  }
}

export default defineConfig({
  plugins: [
    {
      name: 'seed-seeker-dev-screen-shell',
      apply: 'serve',
      transformIndexHtml: (html, ctx) =>
        devScreenShell(html, ctx.originalUrl ?? ctx.path),
    },
    {
      // Vite rewrites HTML and CSS asset paths, but leaves JSX strings alone.
      name: 'seed-seeker-preview-favicon',
      apply: 'build',
      enforce: 'pre',
      transform(code, id) {
        if (!id.endsWith('.tsx') || !code.includes('src="/favicon.svg"')) return
        return code.replaceAll(
          'src="/favicon.svg"',
          'src={import.meta.env.BASE_URL + "favicon.svg"}'
        )
      },
    },
    documentScripts(),
    fontPreload(),
    react(),
    tailwindcss(),
    wasm(),
    contentSecurityPolicy(),
    clusterEngineManifest(),
  ],
  resolve: { dedupe: ['react', 'react-dom'] },
  build: { target: 'esnext' },
  worker: { format: 'es', plugins: () => [wasm()] },
  server: { port: DEV_PORT, strictPort: true },
  preview: { port: PREVIEW_PORT, strictPort: true },
})
