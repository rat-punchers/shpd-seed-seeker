import { PixelSkull } from '@seed-seeker/design/spd/pixel-icons'
import { Badge } from '@seed-seeker/design/ui/badge'
import { cn } from '@seed-seeker/design/utils'

export function CurseBadge({
  label = 'Cursed',
  compact = false,
}: {
  label?: string
  compact?: boolean
}) {
  return (
    <Badge
      variant="destructive"
      className={cn('[&>svg]:size-4!', compact && 'h-5 px-1.5')}
    >
      <PixelSkull className="curse-mark" />
      {label}
    </Badge>
  )
}
