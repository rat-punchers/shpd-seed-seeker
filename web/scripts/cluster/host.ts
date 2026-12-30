import { networkInterfaces } from 'node:os'
import { parseArgs } from 'node:util'
import { privateAddress } from './address'
import { startServer } from './server'

const command = import.meta.path.endsWith('.ts')
  ? 'bun run cluster'
  : 'bun seed-seeker-host/host.js'
const warning =
  'HTTP is unencrypted. Use only a trusted LAN or an encrypted tailnet.'
const usage = `${command} [--host PRIVATE_IP] [--port 46003] [--origin HTTPS_ORIGIN]

Defaults to 127.0.0.1 (this machine only). To pair other devices, pass
this machine's LAN or tailnet IPv4 address to --host.
${warning}
For a local HTTPS reverse proxy, keep the default loopback address and
supply its HTTPS origin, e.g. --origin https://machine.tailnet.ts.net.
Keep the controller link private. Press Ctrl+C to stop.`

function options() {
  try {
    return parseArgs({
      options: {
        host: { type: 'string', default: '127.0.0.1' },
        port: { type: 'string', default: '46003' },
        origin: { type: 'string' },
        help: { type: 'boolean', short: 'h' },
      },
    }).values
  } catch {
    // Unexpected arguments can include private links.
    console.error(`Invalid arguments.\n${usage}`)
    process.exit(1)
  }
}

const { host, port, origin, help } = options()
if (help) {
  console.log(usage)
  process.exit(0)
}
if (!/^\d+$/.test(port)) {
  console.error('--port must be a whole number from 0 to 65535.')
  process.exit(1)
}
const server = await startServer({ host, port: Number(port), origin }).catch(
  (error) => {
    console.error(error.message)
    process.exit(1)
  }
)
process.once('SIGINT', server.stop)
process.once('SIGTERM', server.stop)
if (!origin && !host.startsWith('127.')) console.warn(warning)
console.log(
  'Open this private link in a browser or paste it in Environments to control from an app. Share only helper links.'
)
console.log(server.url)
if (!origin && host.startsWith('127.')) {
  console.log(
    'Loopback only. To pair other machines, restart with a trusted interface.'
  )
  for (const entry of Object.values(networkInterfaces()).flat())
    if (entry && !entry.internal && privateAddress(entry.address))
      console.log(`  ${command} --host ${entry.address}`)
}
