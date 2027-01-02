import { CpuIcon, NetworkIcon, XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { type ReactNode, useEffect, useId, useRef } from 'react'
import {
  $settingsTarget,
  closeSettings,
  type SettingsSection,
} from '../../app/store/mode'
import { WorkspaceHeading } from '../../shared/ui/WorkspaceHeading'
import {
  EnvironmentsOverview,
  useEnvironmentsSummary,
} from '../environments/EnvironmentsOverview'
import { Performance } from './Performance'

/** Choices about this device and the ones helping it. What to search for
 * stays in Find. */
export function SettingsWorkspace() {
  const environments = useEnvironmentsSummary()
  return (
    <div className="sm:px-4">
      <div className="workbench">
        <WorkspaceHeading
          title="Settings"
          description="How your searches run."
        />
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label="Close settings"
          title="Close settings"
          onClick={closeSettings}
          className="absolute top-3 right-3 z-12 text-[#e4eed9] hover:bg-white/10 hover:text-white sm:top-4 sm:right-4"
        >
          <XIcon aria-hidden className="size-5" />
        </Button>
        <div className="grid gap-7 px-4 py-5 text-sm sm:px-7 sm:py-7">
          <Section
            id="performance"
            title="Performance"
            description="Use more of this device to search faster."
            icon={<CpuIcon weight="duotone" />}
          >
            <div className="stone divide-y border bg-card px-4">
              <Performance />
            </div>
          </Section>
          <Section
            id="environments"
            title="Environments"
            description={environments}
            icon={<NetworkIcon weight="duotone" />}
          >
            <EnvironmentsOverview />
          </Section>
        </div>
      </div>
    </div>
  )
}

function Section({
  id,
  title,
  description,
  icon,
  children,
}: {
  id: SettingsSection
  title: string
  description: string
  icon: ReactNode
  children: ReactNode
}) {
  const heading = useId()
  const section = useRef<HTMLElement>(null)
  const target = useStore($settingsTarget)
  useEffect(() => {
    if (target !== id) return
    $settingsTarget.set(undefined)
    section.current?.scrollIntoView?.({ block: 'start' })
    section.current?.focus({ preventScroll: true })
  }, [target, id])
  return (
    <section
      ref={section}
      tabIndex={-1}
      aria-labelledby={heading}
      className="grid min-w-0 scroll-mt-[calc(var(--app-bar)+1rem)] gap-3 outline-none"
    >
      <div className="grid gap-1">
        <h3
          id={heading}
          className="flex items-center gap-2 font-pixel text-px-1 [&_svg]:size-6 [&_svg]:text-primary"
        >
          {icon}
          {title}
        </h3>
        <p className="text-muted-foreground">{description}</p>
      </div>
      {children}
    </section>
  )
}
