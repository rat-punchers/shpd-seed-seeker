import {
  ClipboardTextIcon,
  DownloadSimpleIcon,
  InfoIcon,
  SpinnerGapIcon,
  UploadSimpleIcon,
  WarningCircleIcon,
  XIcon,
} from '@phosphor-icons/react'
import {
  Alert,
  AlertAction,
  AlertDescription,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import { Textarea } from '@seed-seeker/design/ui/textarea'
import { useStore } from '@tanstack/react-store'
import { useRef, useState } from 'react'
import { isSearchActive } from '../../search/coordinator-state'
import { searchStore } from '../../search/store'
import { resultsTabsStore } from '../../search/tabs'
import { useSearchRunning } from '../../search/use-search-running'
import {
  $resultsNotice,
  exportResults,
  importClipboard,
  importFile,
  importResults,
} from './results-io'

/** Clipboard access is optional, including on an insecure origin. */
function ManualPaste() {
  const [json, setJson] = useState('')
  const [loading, setLoading] = useState(false)
  const running = useSearchRunning()
  return (
    <details className="bg-card rounded-lg border p-3 text-left text-sm">
      <summary className="cursor-pointer font-semibold">
        Paste JSON manually
      </summary>
      <Textarea
        className="mt-2 max-h-48 font-mono"
        aria-label="Search or results JSON"
        placeholder="Paste a search or results file here"
        spellCheck={false}
        autoCapitalize="none"
        value={json}
        onChange={(event) => setJson(event.currentTarget.value)}
      />
      <Button
        type="button"
        className="mt-2"
        variant="outline"
        size="sm"
        disabled={running || loading || !json.trim()}
        onClick={() => {
          setLoading(true)
          void importResults(() => Promise.resolve(json), true).finally(() =>
            setLoading(false)
          )
        }}
      >
        {loading ? 'Importing…' : 'Import JSON'}
      </Button>
    </details>
  )
}

/** The last import's failure or caveat belongs only to its results tab. */
export function ResultsNotice() {
  const notice = useStore($resultsNotice)
  const tab = useStore(resultsTabsStore, (state) => state.activeId)
  const session = useStore(searchStore, (state) => state.sessionId)
  if (
    !notice ||
    (notice.tab !== undefined && notice.tab !== tab) ||
    (notice.session !== undefined && notice.session !== session)
  )
    return null
  const error = notice.kind === 'error'
  return (
    <div className="flex w-full min-w-0 flex-col gap-2">
      <Alert
        variant={error ? 'destructive' : 'info'}
        role={error ? 'alert' : 'status'}
        data-testid="results-notice"
        className="has-data-[slot=alert-action]:pr-10"
      >
        {error ? <WarningCircleIcon /> : <InfoIcon />}
        <AlertDescription className="wrap-anywhere">
          {notice.text}
        </AlertDescription>
        <AlertAction>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Dismiss"
            title="Dismiss"
            onClick={() => $resultsNotice.set(undefined)}
          >
            <XIcon />
          </Button>
        </AlertAction>
      </Alert>
      {notice.manual ? <ManualPaste /> : null}
    </div>
  )
}

const ACTION = 'h-10 gap-1.5 px-2 text-[13px] pointer-coarse:h-11'

export function ResultsActions() {
  const running = useStore(searchStore, isSearchActive)
  const locked = useSearchRunning()
  const exportable = useStore(
    searchStore,
    (search) => search.matches.length > 0 && search.query !== undefined
  )
  const [busy, setBusy] = useState<'paste' | 'file'>()
  const input = useRef<HTMLInputElement>(null)

  return (
    <fieldset
      className="result-files flex min-w-0 flex-wrap items-center text-muted-foreground"
      aria-label="Results file"
      aria-busy={!!busy}
    >
      <Button
        type="button"
        variant="ghost"
        size="xs"
        className={ACTION}
        title="Import results or a search from a file"
        aria-label="Import results or a search from a file"
        disabled={locked || !!busy}
        onClick={() => input.current?.click()}
      >
        {busy === 'file' ? (
          <SpinnerGapIcon className="animate-spin" />
        ) : (
          <UploadSimpleIcon />
        )}
        Import
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="xs"
        className={ACTION}
        title="Paste results or a search from the clipboard"
        aria-label="Paste results or a search from the clipboard"
        disabled={locked || !!busy}
        onClick={() => {
          setBusy('paste')
          void importClipboard().finally(() => setBusy(undefined))
        }}
      >
        {busy === 'paste' ? (
          <SpinnerGapIcon className="animate-spin" />
        ) : (
          <ClipboardTextIcon />
        )}
        Paste
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="xs"
        className={exportable ? ACTION : 'hidden'}
        title="Export results to a file"
        aria-label="Export results to a file"
        hidden={!exportable}
        disabled={running || !exportable || !!busy}
        onClick={() => void exportResults()}
      >
        <DownloadSimpleIcon />
        Export
      </Button>
      <input
        ref={input}
        type="file"
        accept="application/json,.json"
        hidden
        data-testid="results-file-input"
        onChange={(event) => {
          const file = event.currentTarget.files?.[0]
          event.currentTarget.value = ''
          if (!file || locked || busy) return
          setBusy('file')
          void importFile(file).finally(() => setBusy(undefined))
        }}
      />
    </fieldset>
  )
}
