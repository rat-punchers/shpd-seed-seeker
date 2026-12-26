/**
 * Reading seed codes from a game screenshot, from the open file through the
 * player's choice of which seeds to analyze. Ephemeral.
 */

import { AppStore } from '../../../shared/store/persistent'
import { openSeed } from '../sessions'
import {
  firstImageFile,
  readSeedsFromImage,
  type ScreenshotSeed,
} from './seed-ocr/read-image'

export type ScreenshotScan =
  | { status: 'dropping' }
  | { status: 'reading' }
  | { status: 'found'; seeds: ScreenshotSeed[] }
  | { status: 'error'; title: string; message: string }

/** The screenshot dialog is open while this is non-null. */
export const $screenshotScan = new AppStore<ScreenshotScan | null>(null)

/** Bumped on every scan and dismissal so a stale read cannot reopen the dialog. */
let scanGeneration = 0
/** What the dialog showed before a drag turned it into a drop target. */
let beforeDrop: ScreenshotScan | null = null

/** A file drag entered the page: show the dialog as a drop target. */
export function showScreenshotDropTarget(): void {
  const current = $screenshotScan.get()
  // Keep corrections and selections intact when a drag leaves without dropping.
  if (current && current.status !== 'error') return
  beforeDrop = current
  $screenshotScan.set({ status: 'dropping' })
}

/** The drag left the page without dropping: put the dialog back. */
export function hideScreenshotDropTarget(): void {
  if ($screenshotScan.get()?.status !== 'dropping') return
  $screenshotScan.set(beforeDrop)
  beforeDrop = null
}

export async function readScreenshotFiles(files: FileList): Promise<void> {
  const image = firstImageFile(files)
  if (image) return scanScreenshot(image)
  scanGeneration++
  beforeDrop = null
  $screenshotScan.set({
    status: 'error',
    title: 'That file is not an image',
    message: 'Choose a PNG or JPEG screenshot of the game.',
  })
}

export async function scanScreenshot(image: Blob): Promise<void> {
  const generation = ++scanGeneration
  beforeDrop = null
  $screenshotScan.set({ status: 'reading' })
  let next: ScreenshotScan
  try {
    const seeds = await readSeedsFromImage(image)
    next =
      seeds.length > 0
        ? { status: 'found', seeds }
        : {
            status: 'error',
            title: 'No seed found',
            message:
              'Open hero stats in the game. Take a full-size screenshot with all nine letters of the Dungeon Seed visible.',
          }
  } catch {
    next = {
      status: 'error',
      title: 'Could not open that image',
      message: 'Try a PNG or JPEG screenshot.',
    }
  }
  if (generation === scanGeneration) $screenshotScan.set(next)
}

export function dismissScreenshotScan(): void {
  scanGeneration++
  beforeDrop = null
  $screenshotScan.set(null)
}

/** Opens the chosen codes as Analyze tabs in order; the last one ends up active. */
export async function analyzeScreenshotSeeds(codes: string[]): Promise<void> {
  dismissScreenshotScan()
  for (const seed of codes) {
    await openSeed({ seed })
  }
}
