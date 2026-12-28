import {
  PixelAsterisk,
  PixelSkull,
  PixelSpark,
} from '@seed-seeker/design/spd/pixel-icons'
import type {
  EditorChange,
  EditorFloorToggle,
  EditorForm,
} from '../../../engine/types'
import { enchantGlow } from '../../../shared/sprites/glow'
import { SourceIcon } from '../../analyze/report/SourceIcon'
import {
  Caption,
  CheckBox,
  LabeledControl,
  SliderRow,
  Stepper,
  SwitchRow,
} from './controls'
import {
  checkedEffects,
  type EffectEntry,
  effectChanges,
  effectGroups,
  effectSummary,
} from './effect-choices'
import { GroupedPicker } from './GroupedPicker'
import { HEADING, SECTION } from './ItemSection'
import { type SourceEntry, sourceGroups } from './source-choices'

type SectionProps = {
  form: EditorForm
  onChange: (change: EditorChange) => void
}

/**
 * A floor switch and its slider, which offers the floors the core lists. The
 * core's value label says the whole reading ("Within first 4 floors"), so the
 * slider keeps a fixed name of its own.
 */
function FloorLimit({
  control,
  name,
  onEnabled,
  onFloor,
}: {
  control: EditorFloorToggle
  name: string
  onEnabled: (enabled: boolean) => void
  onFloor: (floor: number) => void
}) {
  return (
    <>
      <SwitchRow
        label={control.label}
        checked={control.enabled}
        onChange={onEnabled}
      />
      {control.enabled ? (
        <SliderRow
          label={control.value_label}
          ariaLabel={name}
          values={control.options.map((option) => option.value)}
          value={control.value}
          onChange={onFloor}
        />
      ) : null}
    </>
  )
}

/** How many of the item, their floor, and whether their levels count together. */
export function StackSection({ form, onChange }: SectionProps) {
  return (
    <>
      {form.allow_extra_copies.visible ? (
        <CheckBox
          control={form.allow_extra_copies}
          onChange={(value) =>
            onChange({ type: 'set_allow_extra_copies', value })
          }
        />
      ) : null}
      <StackCount form={form} onChange={onChange} />
    </>
  )
}

function StackCount({ form, onChange }: SectionProps) {
  const { stack } = form
  if (!stack.visible) return null
  const levels = stack.count_levels
  return (
    <section className={SECTION}>
      <div className="flex items-center justify-between gap-2">
        <h3 className={HEADING}>{stack.label}</h3>
        <Stepper
          value={stack.count}
          min={stack.min}
          max={stack.max}
          text={stack.value_label}
          onChange={(value) => onChange({ type: 'set_count', value })}
          ariaLabel={stack.label}
        />
      </div>
      {stack.copy_depth.visible ? (
        <FloorLimit
          control={stack.copy_depth}
          name="Copies within first"
          onEnabled={(value) =>
            onChange({ type: 'set_copy_depth_enabled', value })
          }
          onFloor={(value) => onChange({ type: 'set_copy_depth', value })}
        />
      ) : null}
      {levels.visible ? (
        <>
          <SwitchRow
            label={levels.label}
            checked={levels.enabled}
            description={
              levels.caption_visible ? (levels.caption ?? undefined) : undefined
            }
            onChange={(value) => onChange({ type: 'set_count_levels', value })}
          />
          {levels.enabled ? (
            <SliderRow
              label="Levels reach"
              valueLabel={levels.value_label}
              min={levels.min}
              max={levels.max}
              value={levels.value}
              onChange={(value) => onChange({ type: 'set_total', value })}
            />
          ) : null}
        </>
      ) : null}
    </section>
  )
}

/** The game's glow, with a distinct mark for curses. */
function EffectIcon({ entry }: { entry: EffectEntry }) {
  if (entry.effect === null)
    return entry.mode === 'any_enchantment' ? <PixelSpark /> : <PixelAsterisk />
  return <EffectMark effect={entry.effect} />
}

function EffectMark({ effect }: { effect: string }) {
  const glow = enchantGlow(effect)
  return glow ? (
    <PixelSpark color={glow.color} />
  ) : (
    <PixelSkull className="curse-mark size-4" />
  )
}

/** Effects can be ticked in place, leaving the picker open for more. */
export function EffectPicker({ form, onChange }: SectionProps) {
  const { effect } = form
  const noun = effect.label.toLowerCase()
  const summary = effectSummary(form)
  const selected =
    effect.mode === 'specific'
      ? effect.choices.filter((entry) => entry.selected)
      : []
  return (
    <LabeledControl label={effect.label}>
      <GroupedPicker<EffectEntry>
        label={effect.label}
        face={
          <>
            {selected.length === 1 && selected[0] ? (
              <EffectMark effect={selected[0].value} />
            ) : null}
            <span className="min-w-0 flex-1 truncate" title={summary}>
              {summary}
            </span>
          </>
        }
        groups={() => effectGroups(form)}
        value={(groups) => checkedEffects(groups, form)}
        icon={(entry) => <EffectIcon entry={entry} />}
        searchPlaceholder={`Search ${noun}s…`}
        emptyText={`No ${noun}s match.`}
        keepOpen={(entry) => entry.effect !== null}
        onPick={(entry) => {
          for (const change of effectChanges(form, entry)) onChange(change)
        }}
      />
      {effect.choices_visible ? <Caption>{effect.caption}</Caption> : null}
    </LabeledControl>
  )
}

/** Where the item comes from, as a searchable list under headings. */
function SourcePicker({ form, onChange }: SectionProps) {
  const { source } = form
  const label =
    source.options.find((option) => option.value === source.value)?.label ??
    'Any'
  return (
    <GroupedPicker<SourceEntry>
      label="Source"
      face={
        <>
          <SourceIcon source={source.value} />
          <span className="min-w-0 flex-1 truncate">{label}</span>
        </>
      }
      groups={() => sourceGroups(source.options)}
      value={(groups) =>
        groups
          .flatMap((group) => group.items)
          .find((entry) => entry.source === source.value) ?? null
      }
      icon={(entry) => <SourceIcon source={entry.source} />}
      searchPlaceholder="Search sources…"
      emptyText="No sources match."
      onPick={(entry) => onChange({ type: 'set_source', value: entry.source })}
    />
  )
}

/** Uncursed, source and floor limit. */
export function DetailsSection({ form, onChange }: SectionProps) {
  if (
    !form.uncursed.visible &&
    !form.source.visible &&
    !form.floor_limit.visible
  )
    return null
  return (
    <section className={SECTION}>
      {form.uncursed.visible ? (
        <CheckBox
          control={form.uncursed}
          onChange={(value) => onChange({ type: 'set_uncursed', value })}
        />
      ) : null}
      {form.source.visible ? (
        <LabeledControl label="Source">
          <SourcePicker form={form} onChange={onChange} />
        </LabeledControl>
      ) : null}
      {form.floor_limit.visible ? (
        <FloorLimit
          control={form.floor_limit}
          name="Within first"
          onEnabled={(value) =>
            onChange({ type: 'set_floor_limit_enabled', value })
          }
          onFloor={(value) => onChange({ type: 'set_floor_limit', value })}
        />
      ) : null}
    </section>
  )
}

/** The resin switches: the Mage's starting wand, and a wand's own exclusion. */
export function ResinSwitches({ form, onChange }: SectionProps) {
  return (
    <>
      {form.resin.include_mage_wand.visible ? (
        <section className={SECTION}>
          <CheckBox
            control={form.resin.include_mage_wand}
            onChange={(value) =>
              onChange({ type: 'set_include_mage_wand', value })
            }
          />
        </section>
      ) : null}
      {form.exclude_resin.visible ? (
        <section className={SECTION}>
          <CheckBox
            control={form.exclude_resin}
            onChange={(value) => onChange({ type: 'set_exclude_resin', value })}
          />
        </section>
      ) : null}
    </>
  )
}
