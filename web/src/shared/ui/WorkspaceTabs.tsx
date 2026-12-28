import { XIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { TabsList, TabsTrigger } from '@seed-seeker/design/ui/tabs'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode, RefObject } from 'react'

export interface WorkspaceTab {
  value: string
  label: string
  title: string
  description?: string
  icon?: ReactNode
  shortLabel?: string
  mono?: boolean
  close?: () => void
}

/** The strip scrolls as a unit. Grid columns align each close button with
 * its tab while keeping independent actions outside the ARIA tablist. */
export function WorkspaceTabs({
  list,
  name,
  tabs,
  className,
}: {
  list: RefObject<HTMLDivElement | null>
  name: string
  tabs: WorkspaceTab[]
  className?: string
}) {
  return (
    <div
      ref={list}
      className={cn(
        'grid h-12 min-w-0 flex-1 justify-start gap-x-1 overflow-x-auto [scrollbar-width:thin]',
        className
      )}
      style={{ gridTemplateColumns: `repeat(${tabs.length},max-content)` }}
    >
      <TabsList
        variant="line"
        aria-label={name}
        className="col-span-full row-start-1 grid h-full! w-full grid-cols-subgrid gap-x-1 border-b-0"
      >
        {tabs.map(
          ({
            value,
            label,
            title,
            description,
            icon,
            shortLabel,
            mono,
            close,
          }) => (
            <TabsTrigger
              key={value}
              value={value}
              className={cn(
                'min-w-0 max-w-56 gap-2 rounded-t-sm! border-b-2 border-transparent px-3.5 after:hidden data-active:bg-card data-active:border-primary focus-visible:ring-inset',
                close && 'pr-9 pointer-coarse:pr-11'
              )}
              title={title}
              aria-label={shortLabel ? label : undefined}
              aria-description={description}
              aria-keyshortcuts={close ? 'Delete' : undefined}
              onKeyDown={(event) => {
                if (!close || event.key !== 'Delete' || event.repeat) return
                event.preventDefault()
                close()
              }}
            >
              {icon}
              <span className={cn('truncate text-left', mono && 'font-mono')}>
                {shortLabel ?? label}
              </span>
            </TabsTrigger>
          )
        )}
      </TabsList>
      {tabs.map(({ value, label, close }, index) =>
        close ? (
          <Button
            key={value}
            type="button"
            variant="ghost"
            size="icon-xs"
            className="text-muted-foreground z-10 row-start-1 mr-1 self-center justify-self-end focus-visible:ring-inset pointer-coarse:size-9"
            style={{ gridColumn: index + 1 }}
            aria-label={`Close ${label}`}
            title={`Close ${label}`}
            onClick={close}
          >
            <XIcon />
          </Button>
        ) : null
      )}
    </div>
  )
}
