import { parseArgs } from 'node:util'
import { startServer } from './server'

const command = import.meta.path.endsWith('.ts')
  ? 'bun run cluster'
  : 'bun seed-seeker-host/host.js'
const warning =
  'HTTP is unencrypted. Use only a trusted LAN or an encrypted tailnet.'
const usage = `${command} [--host IPv4] [--port 46003] [--origin HTTPS_ORIGIN] [--name LABEL]

Defaults to 0.0.0.0 (broadcasting on LAN and Tailnet; only private IPv4 peers
are accepted). Pass --host 127.0.0.1 for this machine only, or a specific
private IPv4 address.
${warning}
For a local HTTPS reverse proxy, pass --host 127.0.0.1 and its bare HTTPS
origin, e.g. --origin https://machine.tailnet.ts.net.
Keep the controller link private. Helpers on LAN or tailnet can join openly.
Press Ctrl+C to stop.`

function options() {
  try {
    return parseArgs({
      options: {
        host: { type: 'string', default: '0.0.0.0' },
        port: { type: 'string', default: '46003' },
        origin: { type: 'string' },
        name: { type: 'string' },
        help: { type: 'boolean', short: 'h' },
      },
    }).values
  } catch {
    console.error(`Invalid arguments.\n${usage}`)
    process.exit(1)
  }
}

const { host, port, origin, name, help } = options()
if (help) {
  console.log(usage)
  process.exit(0)
}
if (!/^\d+$/.test(port)) {
  console.error('--port must be a whole number from 0 to 65535.')
  process.exit(1)
}
const server = await startServer({
  host,
  port: Number(port),
  origin,
  name,
}).catch((error) => {
  console.error(error.message)
  process.exit(1)
})
process.once('SIGINT', server.stop)
process.once('SIGTERM', server.stop)
if (!origin && !host.startsWith('127.')) console.warn(warning)
console.log(
  'Controller link (keep private — open in a browser or paste in Environments):'
)
console.log(server.url)
console.log('Helpers on LAN or tailnet can auto-discover this host or open:')
console.log(server.joinUrl)
