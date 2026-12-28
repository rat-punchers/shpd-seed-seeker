import { CheckIcon, FloppyDiskIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useRef, useState } from 'react'
import { $userPresets, type Preset } from '../../app/store/presets'
import { $query } from '../../app/store/query'
import { IncludedPresets } from './IncludedPresets'
import {
  $presetName,
  deletePreset,
  saveNamedPreset,
  toggleNaming,
} from './presets'

/** Load an included or saved preset, save the query as one, delete saved ones. */
export function PresetsSection({
  selected,
  onChoose,
}: {
  selected: Preset | undefined
  onChoose: (preset: Preset) => void
}) {
  const query = useStore($query)
  const saved = useStore($userPresets)
  const name = useStore($presetName)
  const trigger = useRef<HTMLButtonElement>(null)
  const undo = useRef<HTMLButtonElement>(null)
  const [change, setChange] = useState<{
    message: string
    before: Preset[]
    after: Preset[]
  }>()
  const existing =
    name?.trim() &&
    saved.find(
      (preset) => preset.name.toLowerCase() === name.trim().toLowerCase()
    )

  function save() {
    if (!name?.trim()) return
    saveNamedPreset(query)
    setChange(
      existing
        ? {
            message: `Replaced “${existing.name}”`,
            before: saved,
            after: $userPresets.get(),
          }
        : undefined
    )
    trigger.current?.focus()
  }

  function remove(preset: Preset) {
    deletePreset(preset.name)
    setChange({
      message: `Deleted “${preset.name}”`,
      before: saved,
      after: $userPresets.get(),
    })
    requestAnimationFrame(() => undo.current?.focus())
  }
  return (
    <section
      aria-labelledby="presets-heading"
      className="flex min-w-0 flex-col gap-2"
    >
      <div className="flex items-center justify-between gap-2">
        <h3 id="presets-heading" className="font-pixel text-px-1">
          Search presets
        </h3>
        <Button
          type="button"
          variant="outline"
          ref={trigger}
          aria-expanded={name !== null}
          onClick={toggleNaming}
        >
          <FloppyDiskIcon aria-hidden /> Save…
        </Button>
      </div>
      {name !== null ? (
        <div className="flex gap-2">
          <Input
            autoFocus
            className="min-w-0 flex-1"
            placeholder="Preset name"
            aria-label="Preset name"
            value={name}
            onChange={(event) => $presetName.set(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (
                event.nativeEvent.isComposing ||
                !['Escape', 'Enter'].includes(event.key)
              )
                return
              event.stopPropagation()
              event.preventDefault()
              if (event.key === 'Enter') save()
              else {
                $presetName.set(null)
                trigger.current?.focus()
              }
            }}
          />
          <Button type="button" disabled={!name.trim()} onClick={save}>
            {existing ? 'Replace' : 'Save'}
          </Button>
        </div>
      ) : null}
      {saved.length > 0 ? (
        <ul className="flex flex-wrap gap-1.5" aria-label="Saved presets">
          {saved.map((preset) => (
            <li
              key={preset.name}
              className="flex min-w-0 max-w-full items-center"
            >
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="min-w-0 shrink rounded-r-none"
                title={`Apply ${preset.name}`}
                aria-current={selected === preset}
                onClick={() => onChoose(preset)}
              >
                {selected === preset ? <CheckIcon aria-hidden /> : null}
                <span className="truncate">{preset.name}</span>
              </Button>
              <Button
                type="button"
                variant="outline"
                size="icon-sm"
                className="text-muted-foreground -ml-px rounded-l-none"
                aria-label={`Delete preset ${preset.name}`}
                title="Delete preset"
                onClick={() => remove(preset)}
              >
                <XIcon />
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
      {change && saved === change.after ? (
        <div className="bg-muted flex min-w-0 items-center gap-2 rounded-sm py-1 pl-2 pr-1 text-sm">
          <span
            role="status"
            title={change.message}
            className="min-w-0 flex-1 truncate"
          >
            {change.message}
          </span>
          <Button
            ref={undo}
            type="button"
            variant="link"
            size="sm"
            aria-label="Undo preset change"
            onClick={() => {
              // Undo only the change just shown, preserving any later saves.
              if ($userPresets.get() === change.after)
                $userPresets.set(change.before)
              setChange(undefined)
              trigger.current?.focus()
            }}
          >
            Undo
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="Dismiss preset change"
            onClick={() => {
              setChange(undefined)
              trigger.current?.focus()
            }}
          >
            <XIcon />
          </Button>
        </div>
      ) : null}
      <IncludedPresets onChoose={onChoose} selected={selected} />
    </section>
  )
}
