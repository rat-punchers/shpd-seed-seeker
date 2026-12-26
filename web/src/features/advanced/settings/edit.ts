import { $query } from '../../../app/store/query'
import type {
  ChallengeName,
  FloorRequirement,
  QueryState,
} from '../../../engine/types'
import {
  floorRequirementErrors,
  toggleFarmingFloor,
} from '../../../shared/game/floor-requirements'
import { FLOOR_LIMIT_OPTIONS, MAX_DEPTH } from '../../query/query'

/** Writes `patch` over the saved query. */
export function patchQuery(patch: Partial<QueryState>): void {
  $query.set({ ...$query.get(), ...patch })
}

/** Turns one challenge on or off, keeping the others in their order. */
export function toggleChallenge(name: ChallengeName): void {
  const { challenges } = $query.get()
  patchQuery({
    challenges: challenges.includes(name)
      ? challenges.filter((value) => value !== name)
      : [...challenges, name],
  })
}

/** Adds or removes a Ring of Wealth farming floor (dark, with a garden). */
export function toggleFarming(depth: number): void {
  $query.set(toggleFarmingFloor($query.get(), depth))
}

/** A regular floor can carry just one filter. Keep the current one editable. */
export function availableFloors(
  floors: readonly FloorRequirement[],
  editing?: number
) {
  return FLOOR_LIMIT_OPTIONS.filter(
    (depth) =>
      depth % 5 !== 0 &&
      (depth === editing || !floors.some((floor) => floor.depth === depth))
  )
}

/** Save a new or edited floor without replacing a different filter. */
export function saveFloorRequirement(
  floor: FloorRequirement,
  editing?: number
): boolean {
  const { maxDepth, floorRequirements = [] } = $query.get()
  const floors = [
    ...floorRequirements.filter((other) => other.depth !== editing),
    floor,
  ]
  if (floorRequirementErrors(floors, MAX_DEPTH).length > 0) return false
  patchQuery({
    floorRequirements: floors.sort((a, b) => a.depth - b.depth),
    maxDepth: Math.max(maxDepth, floor.depth),
  })
  return true
}

/** Drops the requirement on one floor. */
export function removeFloorRequirement(depth: number): void {
  const floors = $query.get().floorRequirements ?? []
  patchQuery({
    floorRequirements: floors.filter((floor) => floor.depth !== depth),
  })
}
