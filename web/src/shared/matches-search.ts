const normalize = (text: string) =>
  text
    .normalize('NFKD')
    .toLowerCase()
    .replace(/[\p{M}'’]/gu, '')
    .replace(/[-_/]/g, ' ')

/** “Frost wand” finds “Wand of Frost” and “timekeepers” ignores the apostrophe. */
export function matchesSearch(label: string, query: string): boolean {
  const normalized = normalize(label)
  return normalize(query)
    .split(/\s+/)
    .every((word) => normalized.includes(word))
}
