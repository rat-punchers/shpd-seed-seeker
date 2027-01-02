import { CpuIcon, LightningIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '@seed-seeker/design/ui/dialog'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import outdoors from '../../art/splashes/outdoors.webp'
import { isNativeHost } from '../../engine/native-host'
import { ProfileDialog } from './ProfileDialog'
import { $poolVolunteer, poolVolunteer } from './pool-volunteer'
import { $profile } from './profile'
import { VolunteerScheduleEditor } from './VolunteerScheduleEditor'
import { $volunteerSchedule } from './volunteer-schedule'
import { WorkerSelect } from './WorkerSelect'

export function GuildSignup({
  workers,
  max,
  onStarted,
}: {
  workers: number
  max: number
  onStarted: () => void
}) {
  return (
    <DialogContent
      className="guild-signup max-h-[92dvh] grid-cols-[minmax(0,1fr)] gap-0 overflow-y-auto overscroll-contain p-0 sm:max-w-lg"
      onCloseAutoFocus={(event) => {
        if ($poolVolunteer.state.active) {
          event.preventDefault()
          onStarted()
        }
      }}
    >
      <div className="guild-cover">
        <img
          src={outdoors}
          alt="The Rogue, Huntress and Warrior study a map by the campfire outside the dungeon."
          width="800"
          height="450"
        />
        <DialogTitle>Join the Seed Guild</DialogTitle>
      </div>
      <Settings initialWorkers={workers} max={max} />
    </DialogContent>
  )
}

function Settings({
  initialWorkers,
  max,
}: {
  initialWorkers: number
  max: number
}) {
  const native = isNativeHost()
  const profile = useStore($profile)
  const [ranked, setRanked] = useState(true)
  const [workers, setWorkers] = useState(Math.min(initialWorkers, max))
  const [schedule, setSchedule] = useState(() => $volunteerSchedule.state)
  const [valid, setValid] = useState(true)
  return (
    <div className="grid min-w-0 gap-4 p-4 sm:p-5">
      <DialogDescription className="text-foreground">
        {native
          ? 'The host machine automatically tests seeds for public searches and for players who request a Community boost. No room or invite needed.'
          : 'This tab automatically tests seeds for public searches and for players who request a Community boost. No room or invite needed.'}
      </DialogDescription>
      <div className="grid gap-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="flex items-center gap-2 font-semibold">
            <CpuIcon
              weight="duotone"
              className="size-5 text-primary"
              aria-hidden
            />
            CPU limit
          </span>
          <WorkerSelect
            label="Volunteer workers"
            max={max}
            value={workers}
            onChange={setWorkers}
          />
        </div>
        <p className="text-muted-foreground">
          {native
            ? 'Runs on the host machine. Closing this page keeps volunteering.'
            : 'Keep this tab open to help. Your GPU joins in when it is faster, unless you turned it off in Settings.'}
        </p>
      </div>
      <VolunteerScheduleEditor
        compact
        value={schedule}
        onChange={setSchedule}
        onValidityChange={setValid}
      />
      {!native ? (
        <div className="stone flex min-w-0 flex-wrap items-center justify-between gap-x-2 border bg-card px-3 py-2 text-sm">
          {profile ? (
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={ranked}
                onChange={(event) => setRanked(event.target.checked)}
                className="size-4 shrink-0 accent-primary"
              />
              Count my work on the public leaderboard
            </label>
          ) : (
            <span>Helping as a guest</span>
          )}
          <ProfileDialog compact />
        </div>
      ) : null}
      <p className="text-muted-foreground">
        We’ll pause while you search. Change your limit or stop anytime in
        Community.
      </p>
      <div className="flex flex-col-reverse gap-2 sm:flex-row">
        <DialogClose asChild>
          <Button variant="outline" size="lg">
            Cancel
          </Button>
        </DialogClose>
        <Button
          size="lg"
          className="sm:flex-1"
          disabled={!valid}
          onClick={() => {
            poolVolunteer.setWorkers(workers)
            poolVolunteer.setSchedule(schedule)
            poolVolunteer.start(!native && ranked ? profile?.id : undefined)
          }}
        >
          <LightningIcon weight="fill" aria-hidden /> Start volunteering
        </Button>
      </div>
    </div>
  )
}
