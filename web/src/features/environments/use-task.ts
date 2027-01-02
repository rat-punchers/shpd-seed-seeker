import { useState } from 'react'

/** Run one request at a time and keep its error for the form that started it. */
export function useTask() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  async function run(task: () => Promise<unknown>): Promise<boolean> {
    setBusy(true)
    setError(undefined)
    try {
      await task()
      return true
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Request failed.')
      return false
    } finally {
      setBusy(false)
    }
  }
  return { busy, error, run, setError }
}
