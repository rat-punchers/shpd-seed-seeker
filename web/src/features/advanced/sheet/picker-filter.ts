import { matchesSearch } from '../../../shared/matches-search'

/** One choice of a picker. Its value is unique across all groups. */
export interface PickerEntry {
  value: string
  label: string
}

/** Choices under one heading. An empty heading leaves the group unlabeled. */
export interface PickerGroup<T extends PickerEntry> {
  value: string
  items: T[]
}

/** Search titles and group names together, e.g. “tier 3 sword”. */
export function pickerFilter<T extends PickerEntry>(
  groups: PickerGroup<T>[],
  category = ''
) {
  const labels = new Map<string, string>()
  for (const group of groups) {
    for (const item of group.items)
      labels.set(item.value, `${category} ${group.value} ${item.label}`)
  }
  return (entry: T, query: string) =>
    matchesSearch(labels.get(entry.value) ?? entry.label, query)
}
