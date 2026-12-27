import {
  ToggleGroup,
  ToggleGroupItem,
} from '@seed-seeker/design/ui/toggle-group'
import type { EditorForm, ItemCategory } from '../../../engine/types'
import { requirementArt } from '../../../shared/sprites/requirement-art'
import { ItemSprite } from '../../../shared/ui/ItemSprite'

/** Examples from the catalog for categories without distinctive wildcard art. */
const EXAMPLES: Partial<Record<ItemCategory, string>> = {
  trinket: 'rat_skull',
  artifact: 'chalice_of_blood',
}

/** Keep the whole category strip visible when switching item families. */
export function CategorySelector({
  category,
  onChange,
}: {
  category: EditorForm['category']
  onChange: (value: ItemCategory) => void
}) {
  if (!category.visible) return null
  return (
    <ToggleGroup
      type="single"
      aria-label="Category"
      value={category.value}
      onValueChange={(value) => {
        const option = category.options.find((entry) => entry.value === value)
        if (option) onChange(option.value)
      }}
      spacing={0.5}
      className="grid w-full grid-cols-6"
    >
      {category.options.map(({ value, label }) => (
        <ToggleGroupItem key={value} value={value} className="item-family">
          <ItemSprite
            art={requirementArt({ item: EXAMPLES[value], kind: value })}
          />
          {label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}
