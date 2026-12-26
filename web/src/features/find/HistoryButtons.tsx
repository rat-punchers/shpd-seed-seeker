import {
  ArrowArcLeftIcon,
  ArrowArcRightIcon,
  BroomIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { useStore } from '@tanstack/react-store'
import { useEffect } from 'react'
import { $query } from '../../app/store/query'
import { modifierKey } from '../../shared/keyboard'
import { $history, historyShortcut, moveHistory } from './query-history'
import { isPristine } from './quick-add'
import { clearQuery } from './simple-edit'

export function HistoryButtons() {
  const { undo, redo } = useStore($history)
  const empty = useStore($query, isPristine)
  // Only the visible form owns query undo. Results keep their own undo actions.
  useEffect(() => {
    window.addEventListener('keydown', historyShortcut)
    return () => window.removeEventListener('keydown', historyShortcut)
  }, [])
  if (empty && !undo && !redo) return null
  return (
    <div className="text-muted-foreground ml-auto flex shrink-0 items-center">
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        className="pointer-coarse:size-10"
        title={`Undo (${modifierKey} + Z)`}
        aria-label="Undo search edit"
        aria-keyshortcuts="Control+Z Meta+Z"
        disabled={!undo}
        onClick={() => moveHistory('undo')}
      >
        <ArrowArcLeftIcon />
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        className="pointer-coarse:size-10"
        title={`Redo (${modifierKey} + Shift + Z)`}
        aria-label="Redo search edit"
        aria-keyshortcuts="Control+Shift+Z Meta+Shift+Z"
        disabled={!redo}
        onClick={() => moveHistory('redo')}
      >
        <ArrowArcRightIcon />
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        className="hover:text-destructive pointer-coarse:size-10"
        title="Reset search"
        aria-label="Reset search"
        disabled={empty}
        onClick={clearQuery}
      >
        <BroomIcon />
      </Button>
    </div>
  )
}
