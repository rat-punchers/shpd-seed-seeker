import { CONFIG } from '../../config'
import { AppStore } from '../../shared/store/persistent'
import { CHARACTERS, TONES, TRAITS } from './profile-names'

const KEY = `${CONFIG.storagePrefix}helper-code`

function hash32(input: string, seed: number) {
  let h = seed >>> 0
  for (let i = 0; i < input.length; i++) {
    h = Math.imul(h ^ input.charCodeAt(i), 0x01000193)
  }
  h ^= h >>> 16
  h = Math.imul(h, 0x85ebca6b)
  h ^= h >>> 13
  h = Math.imul(h, 0xc2b2ae35)
  return (h ^ (h >>> 16)) >>> 0
}

export function characterIndex(id: string) {
  return hash32(id, 0x85ebca77) % CHARACTERS.length
}

export function alias(id: string) {
  const trait = TRAITS[hash32(id, 0x811c9dc5) % TRAITS.length]
  const tone = TONES[hash32(id, 0x9e3779b1) % TONES.length]
  const character = CHARACTERS[characterIndex(id)]
  return `${trait} ${tone} ${character}`
}

const hex = (bytes: Uint8Array) =>
  Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('')
async function digest(text: string) {
  if (!crypto.subtle)
    throw new Error('Open Seed Seeker over HTTPS to link a profile.')
  return hex(
    new Uint8Array(
      await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
    )
  )
}

/** The private recovery code stays on this device. Only a derived proof is
 * sent on cloud helper handshakes. The relay publishes a separate hash. */
export async function helperProfile(input?: string) {
  const normalized = input?.toLowerCase().replace(/[\s-]/g, '')
  const invalid = 'Check your private code and try again.'
  if (normalized !== undefined && !/^[a-f0-9]{36}$/.test(normalized))
    throw new Error(invalid)
  const secret =
    normalized?.slice(0, 32) ?? hex(crypto.getRandomValues(new Uint8Array(16)))
  const proof = await digest(`seed-seeker:helper:${secret}`)
  const text = secret + proof.slice(0, 4)
  if (normalized !== undefined && normalized !== text) throw new Error(invalid)
  const code = text.match(/.{6}/g)?.join('-').toUpperCase() ?? ''
  return { code, proof, id: (await digest(proof)).slice(0, 16) }
}

type Profile = Awaited<ReturnType<typeof helperProfile>>
export const $profile = new AppStore<Profile | undefined>(undefined)

export function storeProfile(profile?: Profile) {
  try {
    if (profile) localStorage.setItem(KEY, profile.code)
    else localStorage.removeItem(KEY)
  } catch {
    throw new Error(
      'Allow local storage to save or remove your code on this device.'
    )
  }
  $profile.set(profile)
}

async function readProfile() {
  try {
    const saved = localStorage.getItem(KEY)
    const profile = saved ? await helperProfile(saved) : undefined
    if (localStorage.getItem(KEY) === saved) $profile.set(profile)
  } catch {
    // Browsing and helping as a guest work without persistent storage.
    $profile.set(undefined)
  }
}
if (typeof window !== 'undefined') {
  void readProfile()
  window.addEventListener('storage', (event) => {
    if (event.key === KEY || event.key === null) void readProfile()
  })
}
