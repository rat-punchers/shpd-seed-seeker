import { isIPv4 } from 'node:net'

/** Bind one chosen interface, never the public or wildcard address of a VPS. */
export function privateAddress(address: string) {
  if (!isIPv4(address)) return false
  const [a, b = 0] = address.split('.').map(Number)
  return (
    a === 127 ||
    a === 10 ||
    (a === 192 && b === 168) ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 100 && b >= 64 && b <= 127)
  )
}
