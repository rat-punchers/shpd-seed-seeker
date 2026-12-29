import type { ComponentProps } from 'react'

// The same rounded spokes as the gap icon, with one eighth of a cycle
// between neighbors. Negative delays give the first frame a full trail.
const spokes = Array.from({ length: 8 }, (_, i) => (
  <path
    key={i}
    d="M8 2v2"
    transform={`rotate(${i * 45} 8 8)`}
    style={{ animationDelay: `${(i - 8) * 125}ms` }}
  />
))

export function Spinner(props: ComponentProps<'svg'>) {
  return (
    <svg
      data-slot="spinner"
      aria-hidden
      width="1em"
      height="1em"
      viewBox="0 0 16 16"
      stroke="currentColor"
      strokeLinecap="round"
      {...props}
    >
      {spokes}
    </svg>
  )
}
