// Bun worker preload. Let the retry fetch the real engine from disk.
const originalFetch = globalThis.fetch
Object.assign(globalThis, {
  fetch: async () => {
    globalThis.fetch = originalFetch
    throw new Error('Engine download failed')
  },
})
