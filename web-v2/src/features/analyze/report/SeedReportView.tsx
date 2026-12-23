import {
  CaretDownIcon,
  SlidersHorizontalIcon,
  SpinnerGapIcon,
} from '@phosphor-icons/react'
import { Sprite } from '@seed-seeker/design/spd/sprite'
import { Button } from '@seed-seeker/design/ui/button'
import { useEffect, useId, useMemo, useRef, useState } from 'react'
import type { ChallengeName } from '../../../engine/types'
import type { ReportItem, SeedReport } from '../../../engine/types/report'
import { CATALOG_ICON } from '../../../shared/ui/game-icons'
import { AutomaticOutcomes } from './AutomaticOutcomes'
import {
  ReportMapContext,
  type ReportMapRun,
  reportMapTargets,
} from './FloorMapButton'
import { IdentitiesPanel } from './IdentitiesPanel'
import { ItemDetailLayer } from './ItemDetail'
import { ItemAnchors } from './ItemSlot'
import { hideItemDetail } from './item-detail-store'
import { ReportNavigator } from './ReportNavigator'
import { RunHeader } from './RunHeader'
import { RunSettings, type RunSettingsChoice } from './RunSettings'
import { hasSection } from './report-text'
import type { TrinketChoice } from './trinket'

const NO_CHALLENGES: readonly ChallengeName[] = []

/** One seed's report: header, the floor strip, then every floor. */
export function SeedReportView({
  report,
  trinketChoice,
  challenges = NO_CHALLENGES,
  lorePages = false,
  runSettings,
}: {
  report: SeedReport
  trinketChoice: TrinketChoice
  /** The challenges the report was asked with; floor maps use them too. */
  challenges?: readonly ChallengeName[]
  lorePages?: boolean
  runSettings?: RunSettingsChoice
}) {
  const id = useId()
  const [panel, setPanel] = useState<'identities' | 'settings'>()
  const settings = [
    lorePages && 'Fresh journal',
    challenges.length &&
      (challenges.length === 1
        ? '1 challenge'
        : `${challenges.length} challenges`),
  ]
    .filter(Boolean)
    .join(' · ')
  const containerRef = useRef<HTMLDivElement>(null)
  const [anchors] = useState(() => new WeakMap<ReportItem, HTMLButtonElement>())
  const mapRun = useMemo<ReportMapRun>(
    () => ({
      seed: report.seed.code,
      challenges,
      lorePages,
      selectedTrinket: report.trinkets.selected,
      maps: reportMapTargets(report),
    }),
    [report, challenges, lorePages]
  )

  // Close pinned details when replay starts, finishes or leaves the screen.
  const updating = trinketChoice.busy || Boolean(runSettings?.busy)
  useEffect(() => {
    if (updating) hideItemDetail()
    return hideItemDetail
  }, [updating])

  function show(name: 'identities' | 'settings') {
    hideItemDetail()
    setPanel((current) => (current === name ? undefined : name))
  }

  // The strip is a sticky child of this wrapper, so it stays for the whole report.
  return (
    <ReportMapContext value={mapRun}>
      <ItemAnchors value={anchors}>
        <div
          ref={containerRef}
          className="space-y-3"
          data-seed-report={report.seed.code}
        >
          <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
            <RunHeader
              report={report}
              challenges={challenges}
              lorePages={lorePages}
              busy={runSettings?.busy}
            />
            <div className="flex min-w-0 flex-wrap items-center gap-1">
              {hasSection(report, 'identities') ? (
                <Button
                  type="button"
                  variant="ghost"
                  className="gap-1 px-2"
                  aria-expanded={panel === 'identities'}
                  aria-controls={`${id}-identities`}
                  onClick={() => show('identities')}
                >
                  <Sprite sprite={CATALOG_ICON} scale={1} />
                  Identities
                  <CaretDownIcon
                    aria-hidden
                    className={panel === 'identities' ? 'rotate-180' : ''}
                  />
                </Button>
              ) : null}
              {runSettings ? (
                <Button
                  type="button"
                  variant="ghost"
                  className="gap-1 px-2"
                  aria-expanded={panel === 'settings'}
                  aria-controls={`${id}-settings`}
                  onClick={() => show('settings')}
                >
                  {runSettings.busy ? (
                    <SpinnerGapIcon aria-hidden className="animate-spin" />
                  ) : (
                    <SlidersHorizontalIcon aria-hidden />
                  )}
                  Run settings
                  <CaretDownIcon
                    aria-hidden
                    className={panel === 'settings' ? 'rotate-180' : ''}
                  />
                </Button>
              ) : null}
              {runSettings?.busy && panel !== 'settings' ? (
                <span role="status" className="sr-only">
                  Regenerating floors…
                </span>
              ) : null}
              {settings ? (
                <span className="text-primary px-2 text-xs">{settings}</span>
              ) : null}
            </div>
          </div>
          {runSettings ? (
            <div id={`${id}-settings`} hidden={panel !== 'settings'}>
              <RunSettings
                report={report}
                challenges={challenges}
                lorePages={lorePages}
                choice={runSettings}
              />
            </div>
          ) : null}
          {runSettings?.error && panel !== 'settings' ? (
            <p role="alert" className="text-destructive text-sm">
              {runSettings.error}
            </p>
          ) : null}
          {hasSection(report, 'identities') ? (
            <div id={`${id}-identities`} hidden={panel !== 'identities'}>
              <IdentitiesPanel report={report} />
            </div>
          ) : null}
          {report.floors.length > 0 ? (
            <>
              <h2 id="floors-title" className="sr-only">
                Floors
              </h2>
              <ReportNavigator report={report} container={containerRef} />
            </>
          ) : null}
          <AutomaticOutcomes report={report} trinketChoice={trinketChoice} />
          {report.notes.length > 0 ? (
            <ul
              aria-label="Report notes"
              className="text-muted-foreground list-disc pl-5 text-sm"
            >
              {report.notes.map((note) => (
                <li key={note}>{note}</li>
              ))}
            </ul>
          ) : null}
          <ItemDetailLayer />
        </div>
      </ItemAnchors>
    </ReportMapContext>
  )
}
