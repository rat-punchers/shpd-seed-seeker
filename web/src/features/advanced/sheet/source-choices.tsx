import type { EditorOption, ItemSource } from '../../../engine/types'
import type { PickerEntry, PickerGroup } from './GroupedPicker'

/** One choice of the sheet's source picker; `source` is `null` for any. */
export interface SourceEntry extends PickerEntry {
  source: ItemSource | null
}

/** The picker's headings, in menu order; the app's grouping of the core's options. */
const SOURCE_GROUPS: readonly [string, readonly ItemSource[]][] = [
  ['Floor', ['heap', 'skeleton', 'tomb', 'sacrificial_fire']],
  ['Chests', ['chest', 'locked_chest', 'crystal_chest']],
  ['Mimics', ['mimic', 'golden_mimic', 'crystal_mimic']],
  ['Statues', ['statue', 'armored_statue']],
  [
    'Shops and quests',
    [
      'shop',
      'ghost_reward',
      'wandmaker_reward',
      'blacksmith_reward',
      'imp_reward',
      'vault_treasure',
    ],
  ],
]

const entryOf = (option: EditorOption<ItemSource | null>): SourceEntry => ({
  value: option.value ?? 'any',
  label: option.label,
  source: option.value,
})

/** The core's sources under the picker's headings; any it adds later go last. */
export function sourceGroups(
  options: EditorOption<ItemSource | null>[]
): PickerGroup<SourceEntry>[] {
  const grouped = new Set(SOURCE_GROUPS.flatMap(([, sources]) => sources))
  const of = (keep: (source: ItemSource | null) => boolean) =>
    options.filter((option) => keep(option.value)).map(entryOf)
  return [
    { value: '', items: of((source) => source === null) },
    ...SOURCE_GROUPS.map(([value, sources]) => ({
      value,
      items: sources.flatMap((source) =>
        of((candidate) => candidate === source)
      ),
    })),
    {
      value: 'Other',
      items: of((source) => source !== null && !grouped.has(source)),
    },
  ].filter((group) => group.items.length > 0)
}
