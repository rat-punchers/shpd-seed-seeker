/**
 * Stateless Hashcash Proof-of-Work for Seed Guild pool submissions.
 * Uses WebCrypto SHA-256 + HMAC-SHA256 so it works identically in browsers,
 * Bun tests, and Cloudflare Workers without touching Durable Object storage.
 */
const utf8 = new TextEncoder()

export const DEFAULT_POW_BITS = 16
export const POW_TTL_MS = 120_000
const MAX_NONCE_LEN = 32

export interface PowChallenge {
  challenge: string
  bits: number
  expiresAt: number
}

function toHex(bytes: Uint8Array): string {
  let out = ''
  for (const byte of bytes) out += byte.toString(16).padStart(2, '0')
  return out
}

function fromHex(hex: string): Uint8Array<ArrayBuffer> | null {
  if (hex.length % 2 !== 0) return null
  const out = new Uint8Array(new ArrayBuffer(hex.length / 2))
  for (let i = 0; i < out.length; i++) {
    const byte = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16)
    if (Number.isNaN(byte)) return null
    out[i] = byte
  }
  return out
}

export function leadingZeroBits(bytes: Uint8Array): number {
  let bits = 0
  for (const byte of bytes) {
    if (byte === 0) {
      bits += 8
      continue
    }
    bits += Math.clz32(byte) - 24
    break
  }
  return bits
}

async function importHmacKey(secret: string, usage: 'sign' | 'verify') {
  return crypto.subtle.importKey(
    'raw',
    utf8.encode(secret),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    [usage]
  )
}

async function signPayload(payload: string, secret: string): Promise<string> {
  const key = await importHmacKey(secret, 'sign')
  const sig = await crypto.subtle.sign('HMAC', key, utf8.encode(payload))
  return toHex(new Uint8Array(sig))
}

async function verifySignature(
  payload: string,
  sigHex: string,
  secret: string
): Promise<boolean> {
  const sigBytes = fromHex(sigHex)
  if (sigBytes?.length !== 32) return false
  const key = await importHmacKey(secret, 'verify')
  return crypto.subtle.verify('HMAC', key, sigBytes, utf8.encode(payload))
}

function parseChallenge(challenge: unknown): {
  expStr: string
  bitsStr: string
  expiresAt: number
  bits: number
  salt: string
  sig: string
} | null {
  if (typeof challenge !== 'string') return null
  const parts = challenge.split('.')
  if (parts.length !== 4) return null
  const [expStr, bitsStr, salt, sig] = parts
  if (!expStr || !bitsStr || !salt || !sig) return null
  const expiresAt = Number(expStr)
  const bits = Number(bitsStr)
  if (
    !Number.isSafeInteger(expiresAt) ||
    !Number.isInteger(bits) ||
    bits < 1 ||
    bits > 24 ||
    !/^[0-9a-f]{24}$/.test(salt) ||
    !/^[0-9a-f]{64}$/.test(sig)
  )
    return null
  return { expStr, bitsStr, expiresAt, bits, salt, sig }
}

/** Extract single-use salt and expiry from a syntactically valid challenge. */
export function extractPowSalt(
  challenge: string
): { salt: string; expiresAt: number } | null {
  const parsed = parseChallenge(challenge)
  return parsed ? { salt: parsed.salt, expiresAt: parsed.expiresAt } : null
}

export async function createChallenge(
  secret: string,
  bits = DEFAULT_POW_BITS,
  now = Date.now()
): Promise<PowChallenge> {
  const expiresAt = now + POW_TTL_MS
  const salt = toHex(crypto.getRandomValues(new Uint8Array(12)))
  const payload = `${expiresAt}.${bits}.${salt}`
  const sig = await signPayload(payload, secret)
  return { challenge: `${payload}.${sig}`, bits, expiresAt }
}

export async function verifyPow(
  challenge: string,
  nonce: string,
  secret: string,
  now = Date.now(),
  minBits = DEFAULT_POW_BITS
): Promise<boolean> {
  if (
    typeof secret !== 'string' ||
    !secret.length ||
    typeof nonce !== 'string' ||
    !nonce.length ||
    nonce.length > MAX_NONCE_LEN ||
    !/^[a-zA-Z0-9_-]+$/.test(nonce)
  )
    return false
  const parsed = parseChallenge(challenge)
  if (!parsed) return false
  const requiredBits = Math.max(1, Math.floor(minBits))
  if (
    parsed.bits < requiredBits ||
    parsed.expiresAt <= now ||
    parsed.expiresAt > now + POW_TTL_MS + 10_000
  )
    return false
  const payload = `${parsed.expStr}.${parsed.bitsStr}.${parsed.salt}`
  if (!(await verifySignature(payload, parsed.sig, secret))) return false
  const digest = await crypto.subtle.digest(
    'SHA-256',
    utf8.encode(`${challenge}:${nonce}`)
  )
  return leadingZeroBits(new Uint8Array(digest)) >= parsed.bits
}

const SOLVE_BATCH = 64
const YIELD_INTERVAL_MS = 16

/** Browser/client solver that batches WebCrypto digests and yields periodically so the UI stays responsive. */
export async function solvePow(
  challenge: string,
  bits: number,
  signal?: AbortSignal
): Promise<string> {
  let lastYield = performance.now()
  for (let i = 0; i < 10_000_000; i += SOLVE_BATCH) {
    if (signal?.aborted) throw new Error('Aborted')
    const batch: Promise<ArrayBuffer>[] = []
    for (let j = 0; j < SOLVE_BATCH; j++)
      batch.push(
        crypto.subtle.digest(
          'SHA-256',
          utf8.encode(`${challenge}:${(i + j).toString(36)}`)
        )
      )
    const digests = await Promise.all(batch)
    for (let j = 0; j < digests.length; j++) {
      const digest = digests[j]
      if (digest && leadingZeroBits(new Uint8Array(digest)) >= bits)
        return (i + j).toString(36)
    }
    if (performance.now() - lastYield >= YIELD_INTERVAL_MS) {
      await new Promise((r) => setTimeout(r, 0))
      lastYield = performance.now()
    }
  }
  throw new Error('Could not solve pool challenge')
}
