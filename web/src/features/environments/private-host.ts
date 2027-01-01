import { CONFIG } from '../../config'
import { validToken } from './protocol'

export interface PrivateTarget {
  kind: 'native' | 'control' | 'bun' | 'join'
  url: URL
}

function privateIPv4(hostname: string) {
  if (!/^\d+\.\d+\.\d+\.\d+$/.test(hostname)) return false
  const [a, b = 0] = hostname.split('.').map(Number)
  return (
    a === 10 ||
    a === 127 ||
    (a === 192 && b === 168) ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 100 && b >= 64 && b <= 127)
  )
}

const INVALID =
  'Enter a private host address or the full link printed by Seed Seeker.'

/** Never attach a secret to a different origin. The only direct browser
 * sockets match the production CSP, with neither a query nor a fragment. */
export function privateTarget(value: string): PrivateTarget | string {
  const input = value.trim()
  if (!input || input.length > 4096 || /[\s\\@?]/.test(input)) return INVALID
  const full = /^https?:\/\//i.test(input)
  const scheme = /^[a-z0-9.-]+\.ts\.net(?:[:/]|$)/i.test(input)
    ? 'https'
    : 'http'
  let url: URL
  try {
    url = new URL(full ? input : `${scheme}://${input}`)
  } catch {
    return INVALID
  }
  if (url.origin === CONFIG.siteOrigin || url.port === '0') return INVALID
  const tailnet =
    url.protocol === 'https:' &&
    /^(?:[a-z0-9-]+\.){2,}ts\.net$/.test(url.hostname)
  const loopback = url.protocol === 'http:' && url.hostname === '127.0.0.1'
  const local =
    privateIPv4(url.hostname) || tailnet || url.hostname === 'localhost'
  if (!local && url.protocol !== 'https:') return INVALID

  if (url.pathname === '/join' && !url.hash && full && local)
    return { kind: 'join', url }
  if (url.pathname !== '/') return INVALID
  if (url.hash) {
    if (!full) return INVALID
    if (/^#[0-9a-f]{32}$/.test(url.hash)) return { kind: 'control', url }
    if (url.hash.startsWith('#host=') && validToken(url.hash.slice(6)))
      return { kind: 'bun', url }
    return INVALID
  }
  if (loopback && !url.port && !full && !input.includes(':')) url.port = '46003'
  if (tailnet || (loopback && url.port)) return { kind: 'native', url }
  return 'For a native LAN host, forward its cluster port over SSH and use 127.0.0.1:46003, or use a Tailscale Serve HTTPS address. For a Bun host, paste its /join link.'
}
