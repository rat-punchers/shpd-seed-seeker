import { REGIONS } from '@seed-seeker/design/lib/regions'
import { FLOOR_LIMIT_OPTIONS, nearestOptionIndex } from '../../query/query'

// The City includes the Imp's shop on 20. Earlier boss floors have no loot.
export const endpoints = REGIONS.map(({ id, name, floors, fill }) => ({
  name,
  label: id === 'city' ? 'City' : id === 'halls' ? 'Halls' : name,
  fill,
  depth:
    FLOOR_LIMIT_OPTIONS[nearestOptionIndex(FLOOR_LIMIT_OPTIONS, floors[1])] ??
    floors[0],
}))
