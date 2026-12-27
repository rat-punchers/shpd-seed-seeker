import {
  ArrowsOutSimpleIcon,
  PlusIcon,
  TrashIcon,
  XIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode } from 'react'
import type { BoardItemView, ResinChipView } from '../../../engine/types'
import { BoardChip, DROP_STATE_CLASS, DragGhost, ResinChip } from './BoardChip'
import { ChipMenu } from './ChipMenu'
import { ChipPopover } from './ChipPopover'
import { dropStateOf, movingFace } from './drop'
import { type Board, type BoardHandlers, useBoard } from './use-board'

export type { BoardEditReport } from './use-board'

function Cluster({ item, board }: { item: BoardItemView; board: Board }) {
  if (item.cluster === null) return null
  return (
    <fieldset
      data-slot="cluster"
      data-drop="cluster"
      data-group={item.cluster}
      data-drop-state={dropStateOf(board.drag?.over, board.hoverAction, {
        kind: 'cluster',
        group: item.cluster,
      })}
      aria-label={item.label ?? undefined}
      className={cn(
        'border-primary/55 flex w-full min-w-0 flex-col rounded-sm border-l-2 pl-2.5',
        DROP_STATE_CLASS
      )}
    >
      {item.chips.map((chip, position) => (
        <div key={chip.key} className="min-w-0">
          {position > 0 ? (
            <span
              className="text-primary block pl-3 text-xs font-semibold"
              aria-hidden
            >
              or
            </span>
          ) : null}
          <BoardChip chip={chip} board={board} />
        </div>
      ))}
    </fieldset>
  )
}

/** The menu of the chip it was opened on. */
function BoardMenu({ board, hasResin }: { board: Board; hasResin: boolean }) {
  const { menu } = board
  if (!menu) return null
  const entry = menu.key !== 'resin' ? board.chips.get(menu.key) : undefined
  // The resin chip's menu has no requirement chip to draw from.
  if (!entry && !(menu.key === 'resin' && hasResin)) return null
  const focus = (key: string | number) =>
    board.wrapRef.current
      ?.querySelector<HTMLElement>(`[data-board-control="${key}"]`)
      ?.focus()
  const close = (restoreFocus = false) => {
    board.setMenu(null)
    if (restoreFocus)
      board.wrapRef.current
        ?.querySelector<HTMLElement>(`[data-chip-actions="${menu.key}"]`)
        ?.focus()
  }
  return (
    <ChipMenu
      state={menu}
      chip={entry?.chip ?? null}
      onClose={close}
      onEdit={() => {
        close()
        focus(menu.key)
        board.editChip(menu.key)
      }}
      onPick={(key) => {
        close()
        board.setPick({ source: key })
        focus(entry?.chip.join[0] ?? key)
      }}
      onCount={(key, count) => board.edit({ type: 'set_count', key, count })}
      onTotal={(key) => {
        close()
        focus(key)
        board.edit({ type: 'toggle_levels', key })
      }}
      onDetach={(key) => {
        close()
        focus(key)
        board.edit({ type: 'detach', key })
      }}
      onRemove={() => {
        close()
        board.removeChip(menu.key)
      }}
    />
  )
}

/**
 * The requirement board: every requirement is a chip. Drop one chip onto
 * another for an either/or cluster, drag a chip out of its cluster to make it
 * standalone again. A stack badge (×N / ≤N) means "more of the same kind", a
 * Σ badge that a stack's items count their levels towards one total. Every
 * drag moves one item: for a stack, a bare copy of it, so the chip in flight
 * draws the core's `lifted` face without badges.
 *
 * The board draws what the shared core answers (its entries, their words,
 * which drops join and which are refused) and sends gestures back as edits.
 */
export function RequirementBoard({
  items,
  onEdits,
  onEdit,
  onAdd,
  resin,
  blanket = false,
  search,
}: {
  blanket?: boolean
  search?: ReactNode
  /** This section's entries, as the core drew them. */
  items: BoardItemView[]
  onEdits: BoardHandlers['onEdits']
  onEdit: BoardHandlers['onEdit']
  onAdd: () => void
  resin?: { chip: ResinChipView; onEdit: () => void; onRemove: () => void }
}) {
  const board = useBoard(items, {
    onEdits,
    onEdit,
    ...(resin
      ? { onResinEdit: resin.onEdit, onResinRemove: resin.onRemove }
      : {}),
  })
  const { drag, pick, menu, hovered, hoverAction, chips } = board
  const hoveredChip = hovered ? chips.get(hovered.key)?.chip : undefined
  const pickSource = pick ? chips.get(pick.source)?.chip : undefined
  const canDetach =
    drag && drag.source !== 'resin' && chips.get(drag.source)?.chip.can_detach
  const canJoin = items.some((item) =>
    item.chips.some((chip) => chip.join.length)
  )
  // The pick prompt names the item that moves, as its chip now draws it.
  const statusLine =
    hoverAction?.type === 'refuse'
      ? hoverAction.message
      : pick
        ? `Either/or with… choose a chip${pickSource ? ` for ${movingFace(pickSource).title}` : ''}`
        : board.notice

  const renderItem = (item: BoardItemView): ReactNode => {
    if (item.cluster !== null)
      return <Cluster key={item.id} item={item} board={board} />
    const [chip] = item.chips
    return chip ? <BoardChip key={chip.key} chip={chip} board={board} /> : null
  }

  return (
    <div ref={board.wrapRef} className="flex flex-col gap-2">
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a press on the board's empty space only closes its menu and stepper. */}
      <div
        data-slot="board"
        data-drop="board"
        data-drop-state={dropStateOf(drag?.over, hoverAction, {
          kind: 'board',
        })}
        className={cn(
          'flex min-w-0 flex-col gap-1.5 rounded-sm',
          DROP_STATE_CLASS
        )}
        onMouseDown={(event) => {
          // The steppers stop pointerdown, but the compatibility mousedown
          // still bubbles; closing the stepper here would unmount its buttons
          // before their click fires.
          if ((event.target as HTMLElement).closest('[data-no-drag]')) return
          board.setMenu(null)
          board.setStepper(null)
        }}
      >
        {items.map(renderItem)}
        {resin ? <ResinChip chip={resin.chip} board={board} /> : null}
        {drag ? (
          <div
            className={cn(
              'flex gap-2 text-sm font-medium',
              search ? 'min-h-12' : 'min-h-10'
            )}
          >
            {canDetach ? (
              <div className="text-primary border-primary/60 flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-dashed">
                <ArrowsOutSimpleIcon className="size-4" />
                On its own
              </div>
            ) : null}
            <div
              data-slot="delete-zone"
              data-drop="delete"
              data-over={drag.over?.kind === 'delete' || undefined}
              className="text-destructive flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-dashed border-destructive/60 data-[over]:bg-destructive/15"
            >
              <TrashIcon className="size-4" />
              Drop to remove
            </div>
          </div>
        ) : pick ? (
          <Button
            type="button"
            variant="outline"
            onClick={() => board.setPick(null)}
          >
            <XIcon />
            Cancel either/or
          </Button>
        ) : (
          <div className="flex min-w-0 items-center gap-2">
            {search}
            <Button
              type="button"
              data-board-control="add"
              aria-haspopup="dialog"
              variant="secondary"
              title={
                blanket ? undefined : 'Set an item, upgrade or enchantment'
              }
              aria-label={
                blanket
                  ? 'Add blanket requirement'
                  : search
                    ? 'Custom item'
                    : 'Add requirement'
              }
              aria-description={
                blanket ? undefined : 'Choose an item, an upgrade or an effect.'
              }
              className={search ? 'h-12 min-w-12 gap-1.5 px-3.5' : 'w-full'}
              onClick={onAdd}
            >
              <PlusIcon className="size-5 shrink-0" weight="bold" />
              {search ? (
                <span className="hidden sm:inline">Custom item</span>
              ) : blanket ? (
                'Add blanket requirement'
              ) : (
                'Add requirement'
              )}
            </Button>
          </div>
        )}
      </div>
      {statusLine ? (
        <div
          data-slot="board-status"
          className={pick ? 'text-primary text-sm' : 'text-warning text-sm'}
          aria-live="polite"
        >
          {statusLine}
        </div>
      ) : canJoin ? (
        <p className={cn('text-muted-foreground text-xs', drag && 'invisible')}>
          Drag one item onto another to match either.
        </p>
      ) : null}
      {hovered && hoveredChip && !drag && !menu ? (
        <ChipPopover
          chip={hoveredChip}
          moving={pick?.source === hoveredChip.key}
          left={hovered.left}
          top={hovered.top}
        />
      ) : null}
      <DragGhost board={board} resin={resin?.chip} />
      <BoardMenu board={board} hasResin={resin !== undefined} />
    </div>
  )
}
