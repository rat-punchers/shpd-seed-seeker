import { expect, it } from 'bun:test'
import { privateTarget } from '../../../src/features/environments/private-host'

const control = '4ad0'.repeat(8)
const host = 'aB_1'.repeat(8)

it('keeps each private credential on its exact host and only in the fragment', () => {
  for (const [kind, link] of [
    ['control', `http://192.168.1.44:46004/#${control}`],
    ['control', `http://100.64.0.32:46004/#${control}`],
    ['control', `https://mac.example.ts.net/#${control}`],
    ['bun', `http://10.0.0.1:46003/#host=${host}`],
    ['join', 'http://172.31.0.12:46003/join'],
  ] as const) {
    const target = privateTarget(link)
    if (typeof target === 'string') throw new Error(target)
    expect(target.kind).toBe(kind)
    expect(target.url.href).toBe(link)
  }
})

it('permits native helper sockets only through loopback forwarding or Tailscale Serve', () => {
  for (const [address, origin] of [
    ['127.0.0.1', 'http://127.0.0.1:46003'],
    ['127.0.0.1:47600', 'http://127.0.0.1:47600'],
    ['desk.example.ts.net', 'https://desk.example.ts.net'],
    ['https://desk.example.ts.net:8443/', 'https://desk.example.ts.net:8443'],
  ] as const) {
    const target = privateTarget(address)
    if (typeof target === 'string') throw new Error(target)
    expect(target.kind).toBe('native')
    expect(target.url.href).toBe(`${origin}/`)
  }
  for (const value of [
    'http://100.65.1.22:46003',
    '192.168.1.22',
    'https://example.org',
    'http://desk.example.ts.net',
    'https://desk.ts.net',
    'https://desk.example.ts.net.evil.test',
    `http://192.168.0.1@evil.test/#${control}`,
    `http://192.168.0.1/?token=${host}`,
    `https://seedseeker.nerdcoder.xyz/#${control}`,
    'http://127.0.0.1:46003/#host=short',
    `http://203.0.113.2/#${control}`,
    'javascript:alert(1)',
    'https://box.tail.ts.net/join#join=bad',
  ])
    expect(typeof privateTarget(value)).toBe('string')
})
