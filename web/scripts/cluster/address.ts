import { isIPv4 } from 'node:net'
import { networkInterfaces } from 'node:os'

/** Private, loopback, or Tailnet (CGNAT 100.64.0.0/10) IPv4 addresses only. */
export function privateAddress(address: string) {
  const clean = address.startsWith('::ffff:') ? address.slice(7) : address
  if (!isIPv4(clean)) return false
  const [a, b = 0] = clean.split('.').map(Number)
  return (
    a === 127 ||
    a === 10 ||
    (a === 192 && b === 168) ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 100 && b >= 64 && b <= 127)
  )
}

/** Allow wildcard 0.0.0.0 (enforcing privateAddress on every accepted peer) or a private IPv4. */
export function bindAddress(address: string) {
  return address === '0.0.0.0' || privateAddress(address)
}

/** Return the first non-internal private IPv4 address for display, or loopback. */
export function suggestedAddress() {
  for (const entry of Object.values(networkInterfaces()).flat()) {
    if (entry && !entry.internal && privateAddress(entry.address))
      return entry.address
  }
  return '127.0.0.1'
}
