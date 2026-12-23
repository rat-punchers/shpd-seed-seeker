import { Switch as SwitchPrimitive } from 'radix-ui'
import type * as React from 'react'

import { cn } from '../../lib/utils'

/* Both sizes leave three pixels around the moving thumb. */
function Switch({
  className,
  size = 'default',
  ...props
}: React.ComponentProps<typeof SwitchPrimitive.Root> & {
  size?: 'sm' | 'default'
}) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        'peer group/switch relative inline-flex shrink-0 items-center rounded-full p-[3px] transition-colors duration-150 outline-none after:absolute after:-inset-x-1 after:-inset-y-2.5 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background data-[size=default]:h-6 data-[size=default]:w-11 data-[size=sm]:h-[22px] data-[size=sm]:w-[38px] data-checked:bg-primary data-unchecked:bg-[var(--track,var(--muted-foreground))] data-disabled:cursor-not-allowed data-disabled:opacity-50',
        className
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className="pointer-events-none block rounded-full bg-white shadow-[0_1px_3px_#0004] transition-transform duration-150 ease-out group-data-[size=default]/switch:size-4.5 group-data-[size=sm]/switch:size-4 data-checked:translate-x-full group-data-[size=default]/switch:data-checked:translate-x-[calc(100%+2px)] data-checked:bg-primary-foreground data-unchecked:translate-x-0"
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch }
