import { CheckIcon, CopyIcon, LinkIcon, XIcon } from '@phosphor-icons/react'
import {
  Alert,
  AlertAction,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Textarea } from '@seed-seeker/design/ui/textarea'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useMemo, useRef, useState } from 'react'
import { $query } from '../../app/store/query'
import { requirementBoardOf } from '../query/requirements/board'
import { validateQuery } from '../query/validation'
import { AdvancedBoundary } from './AdvancedBoundary'
import { $copied, $copyError, type CopyKind, copyQuery } from './copy'
import { RequirementSections } from './RequirementSections'
import { $shareNotice, dismissShareNotice } from './share-import'
import { RequirementEditor } from './sheet/RequirementEditor'
import {
  $editor,
  $editorFailure,
  changeEditor,
  closeEditor,
  saveEditor,
} from './store'

const COPY_LABELS: Record<CopyKind, { idle: string; title: string }> = {
  search: { idle: 'Copy JSON', title: 'Copy this search as JSON' },
  link: { idle: 'Share', title: 'Copy a shareable link to this search' },
}

function CopyButton({ kind, disabled }: { kind: CopyKind; disabled: boolean }) {
  const copied = useStore($copied) === kind
  const [manual, setManual] = useState<string>()
  const trigger = useRef<HTMLButtonElement>(null)
  const field = useRef<HTMLTextAreaElement>(null)
  const label = kind === 'link' ? 'Search link' : 'Search JSON'
  const Icon = copied ? CheckIcon : kind === 'link' ? LinkIcon : CopyIcon
  return (
    <>
      <Button
        ref={trigger}
        type="button"
        variant="ghost"
        size="sm"
        className="text-muted-foreground gap-1.5 px-2 max-[360px]:px-1"
        title={COPY_LABELS[kind].title}
        aria-label={kind === 'search' ? 'Copy JSON' : 'Share this search'}
        disabled={disabled}
        onClick={async () => setManual(await copyQuery(kind))}
      >
        <Icon data-icon="inline-start" />
        <span className={kind === 'search' ? 'max-[360px]:hidden' : undefined}>
          {copied ? 'Copied' : COPY_LABELS[kind].idle}
        </span>
      </Button>
      <Dialog
        open={manual !== undefined}
        onOpenChange={(open) => {
          if (!open) setManual(undefined)
        }}
      >
        <DialogContent
          onOpenAutoFocus={(event) => {
            event.preventDefault()
            field.current?.focus()
            field.current?.select()
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault()
            trigger.current?.focus()
          }}
        >
          <DialogHeader>
            <DialogTitle>
              {kind === 'link' ? 'Copy search link' : 'Copy search JSON'}
            </DialogTitle>
            <DialogDescription>
              Clipboard access is unavailable. Copy the selected text with your
              keyboard or touch menu.
            </DialogDescription>
          </DialogHeader>
          <Textarea
            ref={field}
            aria-label={label}
            className="max-h-[45dvh] font-mono text-sm"
            readOnly
            value={manual ?? ''}
            onClick={(event) => event.currentTarget.select()}
          />
        </DialogContent>
      </Dialog>
    </>
  )
}

function ShareNotice() {
  const notice = useStore($shareNotice)
  if (!notice) return null
  return (
    <Alert variant="destructive">
      <AlertTitle>Share link not loaded</AlertTitle>
      <AlertDescription>
        This share link couldn't be loaded: {notice}
      </AlertDescription>
      <AlertAction>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Dismiss"
          title="Dismiss"
          onClick={dismissShareNotice}
        >
          <XIcon />
        </Button>
      </AlertAction>
    </Alert>
  )
}

/**
 * The query's requirements as the core draws them, the count in the header,
 * Copy JSON and Share, and the open sheet. A board or sheet the editor cannot
 * draw throws to the boundary around it.
 */
type SearchControls = { search?: ReactNode; categories?: ReactNode }

function QueryBoard({ search, categories }: SearchControls) {
  const query = useStore($query)
  const editor = useStore($editor)
  const failure = useStore($editorFailure)
  const validation = useMemo(() => validateQuery(query), [query])
  const copyError = useStore($copyError)
  // Both boards, the header count and the Copy and Share gate read one answer
  // of the shared core, drawn once per change of the requirements.
  const drawn = requirementBoardOf(query)
  if (!drawn.ok) throw new Error(drawn.error)
  if (failure) throw new Error(failure)
  const { counts } = drawn.value
  const floorCount = query.floorRequirements?.length ?? 0
  const total =
    counts.ordinary +
    counts.blanket +
    Number(Boolean(query.arcaneResin)) +
    floorCount
  return (
    <>
      <div
        className={
          total
            ? 'flex flex-wrap items-center justify-between gap-1'
            : 'sr-only'
        }
      >
        <h3 className="flex items-center gap-2 font-pixel text-px-1">
          <span aria-hidden>Requirements</span>
          {total ? (
            <span
              aria-hidden
              className="rounded-sm bg-muted px-1.5 text-xs leading-5 tabular-nums"
            >
              {total}
            </span>
          ) : null}
          <span
            className="sr-only"
            data-testid="requirement-count"
            aria-live="polite"
          >
            {total > 0
              ? `${total} requirement${total === 1 ? '' : 's'}`
              : 'No requirements'}
          </span>
        </h3>
        {total ? (
          <span className="-mr-1.5 flex">
            <CopyButton kind="search" disabled={!validation.valid} />
            <CopyButton kind="link" disabled={!validation.valid} />
          </span>
        ) : null}
      </div>
      {copyError ? (
        <p role="status" className="text-destructive text-xs">
          {copyError}
        </p>
      ) : null}
      <RequirementSections
        board={drawn.value}
        search={search}
        categories={categories}
      />
      {editor ? (
        <RequirementEditor
          sheet={editor.sheet}
          notice={editor.notice}
          onChange={changeEditor}
          onSave={saveEditor}
          onCancel={closeEditor}
        />
      ) : null}
    </>
  )
}

/**
 * Advanced: the whole saved query, as the requirement board and its sheet,
 * then the settings beyond the requirements.
 */
export function AdvancedQuery(controls: SearchControls) {
  return (
    <div
      className="flex min-w-0 flex-col gap-2 laptop:gap-1.5"
      data-testid="advanced-query"
    >
      <ShareNotice />
      <AdvancedBoundary>
        <QueryBoard {...controls} />
      </AdvancedBoundary>
    </div>
  )
}
