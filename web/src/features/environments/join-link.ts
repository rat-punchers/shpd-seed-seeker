import type { Enrollment } from './entry'
import { JOIN_PATH, validRoom, validToken } from './protocol'

export function parseJoinLink(
  input: string,
  origin: string,
  engine: string
): Enrollment | string {
  let url: URL
  try {
    url = new URL(input.trim())
  } catch {
    return 'Paste a full pairing link starting with https:// or http://.'
  }
  if (url.origin !== origin)
    return `This browser tab can only open links for ${new URL(origin).host}. Open external links directly in your browser.`
  if (url.pathname !== JOIN_PATH) return 'That link is not a cluster join link.'
  const roomParam = url.searchParams.get('room')
  const room = roomParam ? (validRoom(roomParam) ? roomParam : null) : undefined
  if (room === null) return 'That link has an invalid room ID.'
  const params = new URLSearchParams(url.hash.slice(1))
  const token = params.get('join') ?? ''
  if (!validToken(token)) return 'That link is missing a valid join token.'
  return {
    endpoint: { origin, engine, ...(room ? { room } : {}) },
    invitation: token,
  }
}
