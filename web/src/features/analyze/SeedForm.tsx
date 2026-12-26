import { ArrowRightIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { FieldLabel } from '@seed-seeker/design/ui/field'
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from '@seed-seeker/design/ui/input-group'
import { useStore } from '@tanstack/react-store'
import {
  type ChangeEvent,
  type ClipboardEvent,
  type FormEvent,
  type KeyboardEvent,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { formatSeedCode } from '../../engine/wasm'
import { DailyRunPicker } from './DailyRunPicker'
import {
  $seedFormatterReady,
  caretAfterSignificant,
  invalidDailyDate,
  isCompleteSeedInput,
  loadSeedFormatter,
  mayCompleteSeedInput,
  seedInputHint,
  significantCountBefore,
} from './seed-input'
import { pastedReplay } from './seed-link'
import {
  $seedInput,
  $sessions,
  MAX_OPEN_SEEDS,
  openSeed,
  type SeedDraft,
} from './sessions'

/** Deleting a separator would just put it back. Skip to the adjacent character. */
function skipSeparator(event: KeyboardEvent<HTMLInputElement>) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
  const input = event.currentTarget
  const cursor = input.selectionStart
  if (cursor === null || cursor !== input.selectionEnd) return
  if (event.key === 'Delete' && input.value[cursor] === '-')
    input.setSelectionRange(cursor + 1, cursor + 1)
  if (event.key === 'Backspace' && input.value[cursor - 1] === '-')
    input.setSelectionRange(cursor - 1, cursor - 1)
}

function submit(draft: SeedDraft) {
  const request = typeof draft === 'string' ? { seed: draft } : draft
  const { seed } = request
  if (!isCompleteSeedInput(seed) || invalidDailyDate(seed)) return
  $seedInput.set('')
  void openSeed(request)
}

/** The seed field. Both seed codes and dates group as you type. */
export function SeedForm() {
  const draft = useStore($seedInput)
  const seedInput = typeof draft === 'string' ? draft : draft.seed
  const [badLink, setBadLink] = useState(false)
  const [formatterFailed, setFormatterFailed] = useState(false)
  const ready = useStore($seedFormatterReady)
  const atLimit = useStore($sessions, (tabs) => tabs.length >= MAX_OPEN_SEEDS)
  const inputRef = useRef<HTMLInputElement>(null)
  // Count letters or digits, not dashes, so the caret survives regrouping.
  const caretRef = useRef<number | null>(null)

  function load() {
    void loadSeedFormatter().catch(() => setFormatterFailed(true))
  }

  useLayoutEffect(() => {
    const input = inputRef.current
    const count = caretRef.current
    if (!input || count == null || input.value !== seedInput) return
    const caret = caretAfterSignificant(seedInput, count)
    input.setSelectionRange(caret, caret)
  }, [seedInput])

  function onChange(event: ChangeEvent<HTMLInputElement>) {
    load()
    setBadLink(false)
    const raw = event.target.value
    const cursor = event.target.selectionStart ?? raw.length
    // Until the engine loads, keep the text as typed; it formats on load.
    const formatted = ready ? formatSeedCode(raw) : raw.toUpperCase()
    caretRef.current = significantCountBefore(raw, cursor)
    if (formatted === seedInput) {
      const caret = caretAfterSignificant(formatted, caretRef.current)
      event.target.value = formatted
      event.target.setSelectionRange(caret, caret)
      return
    }
    $seedInput.set(formatted)
  }

  function onPaste(event: ClipboardEvent<HTMLInputElement>) {
    const clipboard = event.clipboardData
    if (clipboard.files.length) return
    const replay = pastedReplay(clipboard.getData('text/plain'))
    if (replay === undefined) return
    event.preventDefault()
    setBadLink(!replay)
    if (!replay) return
    load()
    caretRef.current = null
    const seed = ready ? formatSeedCode(replay.seed) : replay.seed.toUpperCase()
    $seedInput.set({ ...replay, seed })
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault()
    setBadLink(false)
    if (window.matchMedia('(pointer: coarse)').matches) inputRef.current?.blur()
    if (ready || formatterFailed) return submit(draft)
    void loadSeedFormatter().then(
      () => {
        const current = $seedInput.get()
        const seed = formatSeedCode(seedInput)
        if ((typeof current === 'string' ? current : current.seed) === seed)
          submit(current)
      },
      () => submit(draft)
    )
  }

  const complete =
    ready || formatterFailed
      ? isCompleteSeedInput(seedInput)
      : mayCompleteSeedInput(seedInput)
  const invalid = ready && invalidDailyDate(seedInput)
  return (
    <section aria-labelledby="analyze-heading" className="flex flex-col gap-3">
      <h2 id="analyze-heading" className="sr-only">
        Analyze seed
      </h2>
      <form
        onSubmit={onSubmit}
        aria-label="Analyze a seed"
        className="flex flex-col gap-2"
      >
        <FieldLabel className="font-pixel text-px-1 font-normal" htmlFor="seed">
          Enter your seed
        </FieldLabel>
        <div className="flex min-w-0 items-center gap-2">
          <InputGroup className="h-12 min-w-0 flex-1">
            <InputGroupInput
              ref={inputRef}
              id="seed"
              value={seedInput}
              onChange={onChange}
              onPaste={onPaste}
              onKeyDown={ready ? skipSeparator : undefined}
              onFocus={load}
              onPointerDown={load}
              placeholder="ABC-DEF-GHI"
              autoCapitalize="characters"
              autoComplete="off"
              autoCorrect="off"
              spellCheck={false}
              enterKeyHint="go"
              aria-describedby="seed-hint"
              aria-invalid={invalid || undefined}
              className="h-full font-mono text-base"
            />
            {seedInput ? (
              <InputGroupAddon align="inline-end">
                <InputGroupButton
                  size="icon-sm"
                  type="button"
                  aria-label="Clear seed"
                  onClick={() => {
                    setBadLink(false)
                    $seedInput.set('')
                    inputRef.current?.focus()
                  }}
                >
                  <XIcon aria-hidden />
                </InputGroupButton>
              </InputGroupAddon>
            ) : null}
          </InputGroup>
          <Button
            type="submit"
            className="search-button h-12 px-3 font-pixel text-px-1 font-normal sm:px-6"
            disabled={!complete || invalid}
          >
            Analyze
            <ArrowRightIcon
              aria-hidden
              data-icon="inline-end"
              weight="bold"
              className="max-[365px]:hidden"
            />
          </Button>
        </div>
        {badLink || invalid ? (
          <p id="seed-hint" role="alert" className="text-destructive text-sm">
            {badLink
              ? 'Paste an Analyze link or just the seed code.'
              : 'Enter a valid date (YYYY-MM-DD) from 1970 onward.'}
          </p>
        ) : formatterFailed && !ready ? (
          <p id="seed-hint" role="alert" className="text-warning text-sm">
            Couldn’t load automatic formatting. Include the dashes or reload to
            try again.
          </p>
        ) : (
          <p id="seed-hint" className="text-muted-foreground text-sm">
            {typeof draft !== 'string' && complete
              ? 'Using the shared run settings.'
              : seedInputHint(seedInput)}
          </p>
        )}
      </form>
      <DailyRunPicker />
      {atLimit ? (
        <p role="status" className="text-warning text-sm">
          All {MAX_OPEN_SEEDS} tabs are open. A new seed will close the oldest.
        </p>
      ) : null}
    </section>
  )
}
