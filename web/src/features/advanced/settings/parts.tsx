import { CaretRightIcon, InfoIcon } from '@phosphor-icons/react'
import { Badge } from '@seed-seeker/design/ui/badge'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@seed-seeker/design/ui/collapsible'
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverTrigger,
} from '@seed-seeker/design/ui/popover'
import { Switch } from '@seed-seeker/design/ui/switch'
import { type ReactNode, useId, useRef } from 'react'

/**
 * Keep the current value visible even when the controls are folded away.
 * The trigger's hit target extends over the whole row, including the value.
 * The body is mounted from the start, so work for an open section belongs in
 * `onOpenChange`, not in a mount effect.
 */
export function SettingsDetails({
  title,
  icon,
  summary,
  count = 0,
  onOpenChange,
  children,
}: {
  title: string
  icon: ReactNode
  summary: string
  count?: number
  onOpenChange?: (open: boolean) => void
  children: ReactNode
}) {
  const id = useId()
  const panel = useRef<HTMLElement>(null)
  return (
    <section aria-label={title} ref={panel}>
      <Collapsible
        className="group/settings flex flex-col"
        onOpenChange={(open) => {
          onOpenChange?.(open)
          if (open)
            requestAnimationFrame(() =>
              panel.current?.scrollIntoView?.({ block: 'nearest' })
            )
        }}
      >
        <div className="hover:bg-muted/60 relative -mx-1.5 flex min-h-10 laptop:min-h-9 items-center gap-2 rounded-sm px-1.5 transition-colors pointer-coarse:min-h-11">
          <CollapsibleTrigger
            aria-describedby={id}
            title={summary}
            className="focus-visible:after:ring-ring flex shrink-0 cursor-pointer items-center gap-2 text-sm font-semibold outline-none after:absolute after:inset-0 after:rounded-sm focus-visible:after:ring-2"
          >
            <span className="grid size-5 place-items-center" aria-hidden>
              {icon}
            </span>
            <span>{title}</span>
            {count > 0 ? (
              <Badge
                variant="secondary"
                className="bg-accent text-accent-foreground h-5 min-w-5 px-1 tabular-nums"
              >
                {count}
              </Badge>
            ) : null}
          </CollapsibleTrigger>
          <span
            id={id}
            className="text-muted-foreground pointer-events-none ml-auto truncate text-xs tabular-nums"
          >
            {summary}
          </span>
          <CaretRightIcon
            aria-hidden
            className="text-muted-foreground pointer-events-none size-3.5 shrink-0 transition-transform group-data-[state=open]/settings:rotate-90"
          />
        </div>
        <CollapsibleContent forceMount className="data-[state=closed]:hidden">
          <div className="flex min-w-0 flex-col gap-3 pt-1 pb-3">
            {children}
          </div>
        </CollapsibleContent>
      </Collapsible>
    </section>
  )
}

/** The switch label also covers the optional description for touch input. */
export function SettingSwitch({
  label,
  description,
  checked,
  disabled,
  onChange,
}: {
  label: string
  description?: string
  checked: boolean
  disabled?: boolean
  onChange: (value: boolean) => void
}) {
  const id = useId()
  return (
    <div className="relative flex min-h-9 items-center gap-3 pointer-coarse:min-h-11">
      <div className="flex min-w-0 flex-1 flex-col">
        <label
          htmlFor={id}
          className={`text-sm font-medium after:absolute after:inset-0 ${disabled ? 'text-muted-foreground' : 'cursor-pointer'}`}
        >
          {label}
        </label>
        {description ? (
          <p
            id={`${id}-detail`}
            data-slot="caption"
            className="text-muted-foreground text-xs"
          >
            {description}
          </p>
        ) : null}
      </div>
      <Switch
        id={id}
        aria-describedby={description ? `${id}-detail` : undefined}
        size="sm"
        checked={checked}
        disabled={disabled}
        onCheckedChange={(next) => onChange(next === true)}
      />
    </div>
  )
}

/** An info button that opens a short explanation on click, tap or Enter. */
export function HelpNote({
  label,
  children,
}: {
  label: string
  children: ReactNode
}) {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="text-muted-foreground"
          aria-label={label}
        >
          <InfoIcon />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-64">
        <PopoverDescription>{children}</PopoverDescription>
      </PopoverContent>
    </Popover>
  )
}

/** A short help text under a setting. */
export function SettingCaption({ children }: { children: ReactNode }) {
  return <p className="text-muted-foreground text-xs">{children}</p>
}
