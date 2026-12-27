import {
  Alert,
  AlertDescription,
  AlertTitle,
} from '@seed-seeker/design/ui/alert'
import { Badge } from '@seed-seeker/design/ui/badge'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@seed-seeker/design/ui/tooltip'
import { useStore } from '@tanstack/react-store'
import { type RefObject, useEffect, useRef, useSyncExternalStore } from 'react'
import { $gpuIntroSeen } from '../../app/store/query'
import { $gpuNote, $gpuStatus, gpuName } from '../search/gpu'
import { openGpuNote } from '../search/gpu-control'

/** How long the GPU must visibly speed a search up before the note opens. */
const INTRO_DELAY_MS = 2_000

function onVisibilityChange(listener: () => void) {
  document.addEventListener('visibilitychange', listener)
  return () => document.removeEventListener('visibilitychange', listener)
}

/**
 * Opens the first-use note once `tag` has been in view for 2 seconds on end
 * with the page in front. On a phone the results start below the fold.
 */
function useGpuIntro(tag: RefObject<HTMLElement | null>): void {
  const seen = useStore($gpuIntroSeen)
  const inFront = useSyncExternalStore(
    onVisibilityChange,
    () => document.visibilityState === 'visible'
  )
  useEffect(() => {
    if (seen || !inFront || !tag.current) return
    let timer: number | undefined
    const observer = new IntersectionObserver((entries) => {
      window.clearTimeout(timer)
      if (entries.at(-1)?.isIntersecting)
        timer = window.setTimeout(openGpuNote, INTRO_DELAY_MS)
    })
    observer.observe(tag.current)
    return () => {
      observer.disconnect()
      window.clearTimeout(timer)
    }
  }, [seen, inFront, tag])
}

/** Beside the rate, mounted only while the GPU screens seeds. */
export function GpuTag() {
  const name = useStore($gpuStatus, ({ info }) => gpuName(info))
  const label = `${name} is ruling out seeds that can't match.`
  const ref = useRef<HTMLButtonElement>(null)
  useGpuIntro(ref)
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Badge asChild variant="outline" className="h-4 px-1">
          <button ref={ref} type="button" aria-label={label}>
            GPU
          </button>
        </Badge>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}

/** The first-use note. It outlasts the search: a fast one can end before
 * anyone reads it. */
export function GpuNote() {
  const open = useStore($gpuNote)
  if (!open) return null
  return (
    <Alert variant="info">
      <AlertTitle>Sped up by your GPU</AlertTitle>
      <AlertDescription>
        Results stay the same. You can turn this off in Advanced, under
        Performance.
      </AlertDescription>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="text-foreground mt-1 w-fit"
        onClick={() => $gpuNote.set(false)}
      >
        Got it
      </Button>
    </Alert>
  )
}
