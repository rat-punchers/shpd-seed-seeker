import { AppStore } from '../../shared/store/persistent'

export interface PoolVolunteerState {
  active: boolean
  pausedBySearch: boolean
  pausedBySchedule: boolean
  status:
    | 'idle'
    | 'scheduled'
    | 'connecting'
    | 'working'
    | 'standby'
    | 'paused'
    | 'error'
  workers: number
  rate: number
  tested: number
  packets: number
  matches: number
  poolVolunteers: number
  poolSearches: number
  nextWindow?: string
  error?: string
}

const defaultWorkers = () =>
  typeof navigator !== 'undefined'
    ? Math.max(
        1,
        Math.min(8, Math.floor((navigator.hardwareConcurrency ?? 4) / 2))
      )
    : 2

export const $poolVolunteer = new AppStore<PoolVolunteerState>({
  active: false,
  pausedBySearch: false,
  pausedBySchedule: false,
  status: 'idle',
  workers: defaultWorkers(),
  rate: 0,
  tested: 0,
  packets: 0,
  matches: 0,
  poolVolunteers: 0,
  poolSearches: 0,
})
