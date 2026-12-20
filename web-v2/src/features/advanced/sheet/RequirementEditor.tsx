import {
  CaretDownIcon,
  CheckIcon,
  PlusIcon,
  WarningCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { Kbd } from '@seed-seeker/design/ui/kbd'
import { useRef, useState } from 'react'
import type {
  EditorChange,
  EditorForm,
  EditorSheet,
} from '../../../engine/types'
import { modifierKey } from '../../../shared/keyboard'
import { singleEffectGlow } from '../../../shared/sprites/glow'
import { requirementArt } from '../../../shared/sprites/requirement-art'
import { ItemSprite } from '../../../shared/ui/ItemSprite'
import { CategorySelector } from './CategorySelector'
import {
  DetailsSection,
  EffectPicker,
  ResinSwitches,
  StackSection,
} from './DetailSections'
import {
  ItemSection,
  ResinSection,
  TrinketSections,
  UpgradeSection,
} from './ItemSection'

/** The dialog's title for a sheet. */
export function sheetTitle({ form }: EditorSheet): string {
  const isNew = form.mode === 'new'
  if (form.blanket)
    return isNew ? 'New Blanket Requirement' : 'Edit Blanket Requirement'
  return isNew ? 'New Requirement' : 'Edit Requirement'
}

/** Show the live draft, including constraints that have scrolled out of view. */
function SheetHeader({ sheet }: { sheet: EditorSheet }) {
  const { form } = sheet
  const { preview } = form
  const summary = [
    preview?.badges.count?.text,
    preview?.badges.total?.text,
    ...(preview?.details ?? []),
  ]
    .filter(Boolean)
    .join(' · ')
  return (
    <DialogHeader className="shrink-0 flex-row items-center gap-3 border-b bg-card py-3 pr-14 pl-4 sm:py-4 sm:pl-5">
      <span className="grid size-11 shrink-0 place-items-center">
        <ItemSprite
          art={requirementArt({
            item: form.item.value,
            kind: form.kind.value,
          })}
          glow={singleEffectGlow(preview?.effect?.effects)}
        />
      </span>
      <div className="min-w-0">
        <DialogTitle>{sheetTitle(sheet)}</DialogTitle>
        <DialogDescription
          className="mt-0.5 line-clamp-2 break-words"
          aria-live="polite"
          aria-atomic="true"
          title={[form.title, summary].filter(Boolean).join(' · ')}
        >
          <span
            data-slot="sheet-subject"
            className="text-foreground font-semibold"
          >
            {form.title}
          </span>
          {summary ? ` · ${summary}` : null}
        </DialogDescription>
      </div>
    </DialogHeader>
  )
}

interface BodyProps {
  sheet: EditorSheet
  /** Why the last request failed, when the core could not answer it. */
  notice?: string | undefined
  onChange: (change: EditorChange) => void
}

/** Keep blocking errors beside the action even if its field is off screen. */
function SheetErrors({ form, notice }: { form: EditorForm; notice?: string }) {
  if (form.errors.length === 0 && !notice) return null
  return (
    <div
      role="alert"
      className="bg-destructive/10 text-destructive flex max-h-[25dvh] shrink-0 items-start gap-2 overflow-y-auto border-t px-4 py-3 text-sm sm:px-5"
    >
      <WarningCircleIcon
        aria-hidden
        weight="bold"
        className="mt-0.5 size-4 shrink-0"
      />
      <ul className="space-y-1">
        {form.errors.map((error) => (
          <li key={error}>{error}</li>
        ))}
        {notice ? <li>{notice}</li> : null}
      </ul>
    </div>
  )
}

/** Open a saved item's extra filters on edit, keeping new drafts short. */
function ItemDetails({
  form,
  onChange,
}: {
  form: EditorForm
  onChange: BodyProps['onChange']
}) {
  const {
    source,
    floor_limit: floor,
    uncursed,
    resin,
    exclude_resin: exclude,
  } = form
  const [open, setOpen] = useState(() =>
    Boolean(
      source.value ||
        floor.enabled ||
        uncursed.value ||
        exclude.value ||
        resin.visible
    )
  )
  if (
    ![source, floor, uncursed, exclude, resin.include_mage_wand].some(
      (field) => field.visible
    )
  )
    return null
  return (
    <details
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
      className="group/filters border-t"
    >
      <summary className="flex min-h-11 list-none items-center gap-2 text-sm font-semibold hover:text-primary">
        Details
        <span className="text-muted-foreground flex-1 truncate text-xs font-normal">
          {[
            source.visible && 'Source',
            floor.visible && 'Floor',
            uncursed.visible && 'Curse',
            (resin.include_mage_wand.visible || exclude.visible) && 'Resin',
          ]
            .filter(Boolean)
            .join(' · ')}
        </span>
        <CaretDownIcon
          aria-hidden
          className="size-4 transition-transform group-open/filters:rotate-180"
        />
      </summary>
      <div className="flex flex-col gap-3 pt-1">
        <DetailsSection form={form} onChange={onChange} />
        <ResinSwitches form={form} onChange={onChange} />
      </div>
    </details>
  )
}

export function SheetBody({ sheet, notice, onChange }: BodyProps) {
  const { form } = sheet
  const controls = { form, onChange }
  return (
    <div data-slot="sheet-body" className="flex min-h-0 flex-col max-sm:flex-1">
      <div className="min-h-0 flex-auto overflow-y-auto overscroll-contain p-4 sm:p-5">
        <CategorySelector
          category={form.category}
          onChange={(value) => onChange({ type: 'set_category', value })}
        />
        <div className="mt-4 flex min-w-0 flex-col gap-4">
          <ItemSection sheet={sheet} onChange={onChange} />
          <ResinSection {...controls} />
          <TrinketSections {...controls} />
          <UpgradeSection {...controls} />
          {form.effect.visible ? <EffectPicker {...controls} /> : null}
          <StackSection {...controls} />
          <ItemDetails key={form.category.value} {...controls} />
        </div>
      </div>
      <SheetErrors form={form} notice={notice} />
    </div>
  )
}

// Keep the category row in one place when switching families changes the
// sheet height. Centre a typical 42rem sheet, then let it grow downwards.
const PLACEMENT =
  'sm:[--sheet-top:max(1rem,calc(50dvh-20rem))] sm:top-(--sheet-top) sm:translate-y-0 sm:max-h-[calc(100dvh-var(--sheet-top)-1rem)] sm:max-w-[min(37rem,calc(100%-2rem))]'

/** The requirement sheet: a new or existing chip, or the resin chip. */
export function RequirementEditor({
  sheet,
  notice,
  onChange,
  onSave,
  onCancel,
}: BodyProps & {
  onSave: () => void
  onCancel: () => void
}) {
  const { form } = sheet
  const isNew = form.mode === 'new'
  const opener = useRef<HTMLElement | null>(null)
  const Icon = isNew ? PlusIcon : CheckIcon
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel()
      }}
    >
      <DialogContent
        data-slot="requirement-sheet"
        className={`flex flex-col gap-0 overflow-hidden p-0 max-sm:h-dvh max-sm:max-w-none max-sm:rounded-none max-sm:border-0 max-sm:pt-[env(safe-area-inset-top)] ${PLACEMENT}`}
        onOpenAutoFocus={() => {
          if (document.activeElement instanceof HTMLElement)
            opener.current = document.activeElement
        }}
        onCloseAutoFocus={(event) => {
          // The board focuses a saved chip. A cancel or a resin save may
          // have no chip to land on, and this dialog has no DialogTrigger.
          event.preventDefault()
          if (document.activeElement === document.body)
            opener.current?.focus({ preventScroll: true })
        }}
        onKeyDown={(event) => {
          if (!(event.ctrlKey || event.metaKey) || event.key !== 'Enter') return
          // Enter in a nested picker belongs to the picker. Neither action
          // should trigger the global shortcut to run a search.
          event.stopPropagation()
          if (
            event.target instanceof Element &&
            event.target.closest('[role="dialog"]') !== event.currentTarget
          )
            return
          event.preventDefault()
          if (!event.repeat && !event.nativeEvent.isComposing && form.can_save)
            onSave()
        }}
      >
        <SheetHeader sheet={sheet} />
        <SheetBody sheet={sheet} notice={notice} onChange={onChange} />
        <DialogFooter className="shrink-0 flex-row items-center border-t bg-card px-4 py-3 max-sm:pb-[max(0.75rem,env(safe-area-inset-bottom))] sm:px-5">
          <span className="text-muted-foreground mr-auto hidden items-center gap-1.5 text-xs sm:flex">
            <Kbd>{modifierKey} + Enter</Kbd> to save
          </span>
          <Button
            type="button"
            variant="ghost"
            className="h-11 sm:h-10"
            onClick={onCancel}
          >
            Cancel
          </Button>
          <Button
            type="button"
            aria-keyshortcuts="Control+Enter Meta+Enter"
            disabled={!form.can_save}
            className="h-11 whitespace-normal font-pixel text-px-1 font-normal max-sm:min-w-0 max-sm:flex-1 max-sm:px-2"
            onClick={onSave}
          >
            <Icon aria-hidden weight="bold" />
            {isNew
              ? form.blanket
                ? 'Add Blanket Requirement'
                : 'Add Requirement'
              : 'Save Changes'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
