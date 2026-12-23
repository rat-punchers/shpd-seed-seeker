import { Slider as SliderPrimitive } from 'radix-ui'
import * as React from 'react'

import { cn } from '../../lib/utils'

function Slider({
  className,
  defaultValue,
  value,
  min = 0,
  max = 100,
  thumbProps,
  ...props
}: React.ComponentProps<typeof SliderPrimitive.Root> & {
  /** Props for every thumb: its accessible name and value text. */
  thumbProps?: React.ComponentProps<typeof SliderPrimitive.Thumb>
}) {
  const values = React.useMemo(
    () =>
      Array.isArray(value)
        ? value
        : Array.isArray(defaultValue)
          ? defaultValue
          : [min],
    [value, defaultValue, min]
  )
  return (
    <SliderPrimitive.Root
      data-slot="slider"
      defaultValue={defaultValue}
      value={value}
      min={min}
      max={max}
      className={cn(
        'relative flex w-full touch-none data-[orientation=horizontal]:min-h-10 pointer-coarse:data-[orientation=horizontal]:min-h-11 items-center select-none data-disabled:opacity-50 data-[orientation=vertical]:h-full data-[orientation=vertical]:min-h-40 data-[orientation=vertical]:w-auto data-[orientation=vertical]:flex-col',
        className
      )}
      {...props}
    >
      <SliderPrimitive.Track
        data-slot="slider-track"
        className="relative grow overflow-hidden rounded-full bg-input data-[orientation=horizontal]:h-[5px] data-[orientation=horizontal]:w-full data-[orientation=vertical]:h-full data-[orientation=vertical]:w-[5px]"
      >
        <SliderPrimitive.Range
          data-slot="slider-range"
          className="absolute bg-primary data-[orientation=horizontal]:h-full data-[orientation=vertical]:w-full"
        />
      </SliderPrimitive.Track>
      {values.map((current, index) => (
        <SliderPrimitive.Thumb
          data-slot="slider-thumb"
          key={index}
          className="block size-5 shrink-0 rounded-full border-[3px] border-primary bg-card shadow-[0_1px_3px_#0003] transition-[color,box-shadow] outline-none hover:ring-4 hover:ring-primary/15 active:ring-4 active:ring-primary/20 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-50"
          {...thumbProps}
          style={
            {
              '--slider-position':
                value && max > min ? (current - min) / (max - min) : undefined,
              ...thumbProps?.style,
            } as React.CSSProperties
          }
        />
      ))}
    </SliderPrimitive.Root>
  )
}

export { Slider }
