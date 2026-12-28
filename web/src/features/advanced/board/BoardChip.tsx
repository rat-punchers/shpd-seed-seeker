import { DotsSixVerticalIcon, DotsThreeIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { cn } from '@seed-seeker/design/utils'
import type { ReactNode } from 'react'
import type { ChipView, ResinChipView } from '../../../engine/types'
import { RemainingBadges, StackBadges } from './ChipBadges'
import { CHIP_CLASS, ItemFace, ResinChipBody } from './ChipFace'
import { type DragSource, dropStateOf, movingFace } from './drop'
import type { Board } from './use-board'

/** How a chip or the board looks while a chip in flight is held over it. */
export const DROP_STATE_CLASS =
  'data-[drop-state=alternative]:ring-2 data-[drop-state=alternative]:ring-primary data-[drop-state=refused]:ring-2 data-[drop-state=refused]:ring-destructive data-[drop-state=detach]:ring-2 data-[drop-state=detach]:ring-ring'

/** A native button keeps the badge steppers and the menu out of its tab stop. */
function EditButton({
  id,
  board,
  label,
  description,
  children,
}: {
  id: DragSource
  board: Board
  label?: string
  description?: string
  children: ReactNode
}) {
  return (
    <button
      type="button"
      data-slot={id === 'resin' ? 'edit-resin' : 'chip'}
      data-board-control={id}
      aria-label={label}
      aria-description={description}
      aria-keyshortcuts="Delete Backspace Shift+F10 ."
      className="focus-visible:ring-ring flex min-h-11 min-w-0 grow basis-40 cursor-pointer items-center gap-1.5 rounded-sm pr-1 max-[360px]:gap-1 max-[360px]:pr-0 text-left outline-none focus-visible:ring-2"
      onClick={(event) => board.activate(id, event)}
      onPointerMove={(event) => {
        if (
          id !== 'resin' &&
          event.pointerType === 'mouse' &&
          !event.buttons &&
          board.hovered?.key !== id &&
          !board.drag
        )
          board.setHovered(
            id,
            event.currentTarget.closest('fieldset') ?? event.currentTarget
          )
      }}
      onPointerLeave={() => {
        if (board.hovered?.key === id) board.setHovered(null)
      }}
    >
      <span
        data-drag-handle
        aria-hidden
        className="text-muted-foreground hover:text-foreground flex w-5 shrink-0 cursor-grab touch-none items-center justify-center self-stretch pl-1 active:cursor-grabbing pointer-coarse:w-7"
      >
        <DotsSixVerticalIcon className="size-4" weight="bold" />
      </span>
      {children}
    </button>
  )
}

/** Keep Edit, Either/or, count and removal visible to touch and keyboard. */
function Actions({
  board,
  id,
  name,
}: {
  board: Board
  id: DragSource
  name: string
}) {
  const open = board.menu?.key === id
  return (
    <Button
      type="button"
      variant="ghost"
      size="icon"
      data-no-drag
      data-chip-actions={id}
      aria-haspopup="menu"
      aria-expanded={open}
      aria-label={`Actions for ${name}`}
      title={`Actions for ${name}`}
      className="text-muted-foreground size-9 pointer-coarse:size-11"
      onClick={(event) => {
        if (open) return board.setMenu(null)
        const rect = event.currentTarget.getBoundingClientRect()
        board.openMenu(id, rect.left, rect.bottom)
      }}
    >
      <DotsThreeIcon className="size-5" weight="bold" />
    </Button>
  )
}

/** A requirement's face edits it. Its stack controls and menu are siblings. */
export function BoardChip({ chip, board }: { chip: ChipView; board: Board }) {
  const { drag, pick, hovered, hoverAction, chips } = board
  const picked = pick?.source === chip.key
  const face = picked ? movingFace(chip) : chip
  const pickable =
    pick && !picked && chips.get(pick.source)?.chip.join.includes(chip.key)
  const dragged = drag?.source === chip.key
  return (
    <fieldset
      tabIndex={-1}
      data-drop="chip"
      data-chip={chip.key}
      data-dragging={dragged || undefined}
      data-problem={chip.problem ? true : undefined}
      data-pick={picked ? 'source' : pickable ? 'pickable' : undefined}
      data-drop-state={dropStateOf(drag?.over, hoverAction, {
        kind: 'chip',
        key: chip.key,
      })}
      aria-label={face.description}
      className={cn(
        CHIP_CLASS,
        'w-full gap-1 p-0.5 transition-colors hover:bg-secondary data-[dragging]:opacity-40 data-[problem]:ring-1 data-[problem]:ring-destructive data-[pick=source]:ring-2 data-[pick=source]:ring-primary data-[pick=pickable]:ring-1 data-[pick=pickable]:ring-primary data-[pick=pickable]:bg-accent',
        DROP_STATE_CLASS
      )}
      {...board.gestures(chip.key)}
      onFocus={(event) => {
        const target = event.target as HTMLElement
        if (
          target === event.currentTarget ||
          (target.dataset.slot === 'chip' &&
            (chip.problem || chip.relations.length > 0) &&
            target.matches(':focus-visible'))
        )
          board.setHovered(chip.key, event.currentTarget)
      }}
      onBlur={() => {
        if (hovered?.key === chip.key) board.setHovered(null)
      }}
    >
      <div className="flex min-w-0 flex-1 flex-wrap items-center justify-end gap-x-1 gap-y-0.5">
        <EditButton
          id={chip.key}
          board={board}
          description={
            picked
              ? 'Cancel either/or'
              : pickable
                ? 'Choose this alternative'
                : [
                    face.description,
                    chip.problem,
                    ...chip.relations.map((relation) => relation.text),
                  ]
                    .filter(Boolean)
                    .join(' ')
          }
        >
          <ItemFace face={face} />
        </EditButton>
        {/* A dragged stack keeps its remaining badges. A stack picked for
            either/or represents just the single item that will move. */}
        {picked ? null : dragged && chip.remaining_badges ? (
          <RemainingBadges {...chip.remaining_badges} />
        ) : (
          <StackBadges
            chip={chip}
            stepper={board.stepper}
            onStepper={board.setStepper}
            edit={board.edit}
          />
        )}
      </div>
      <Actions board={board} id={chip.key} name={chip.name} />
    </fieldset>
  )
}

export function ResinChip({
  board,
  chip,
}: {
  board: Board
  chip: ResinChipView
}) {
  return (
    <fieldset
      data-slot="resin-chip"
      data-drop="resin"
      data-dragging={board.drag?.source === 'resin' || undefined}
      aria-label={chip.name}
      title={chip.tooltip ?? undefined}
      className={cn(
        CHIP_CLASS,
        'w-full gap-1 p-0.5 transition-colors hover:bg-secondary data-[dragging]:opacity-40'
      )}
      {...board.gestures('resin')}
    >
      <EditButton
        id="resin"
        board={board}
        label={`Edit ${chip.name} ${chip.tags.map((tag) => tag.text).join(' ')}`}
        description={chip.description}
      >
        <ResinChipBody chip={chip} />
      </EditButton>
      <Actions board={board} id="resin" name={chip.name} />
    </fieldset>
  )
}

/** The chip in flight under the pointer: the one item that moves, never its badges. */
export function DragGhost({
  board,
  resin,
}: {
  board: Board
  resin: ResinChipView | undefined
}) {
  const { drag, hoverAction } = board
  if (!drag) return null
  const source =
    drag.source === 'resin' ? undefined : board.chips.get(drag.source)?.chip
  const resinChip = drag.source === 'resin' ? resin : undefined
  if (!source && !resinChip) return null
  return (
    <div
      data-slot="chip-ghost"
      aria-hidden
      className={cn(
        CHIP_CLASS,
        'pointer-events-none fixed z-50 w-max max-w-[min(20rem,90vw)] -translate-x-1/2 gap-2 px-2 py-1 shadow-window',
        drag.y > 90 ? '-translate-y-[calc(100%+0.5rem)]' : 'translate-y-2'
      )}
      style={{ left: drag.x, top: drag.y }}
    >
      {source ? <ItemFace face={movingFace(source)} /> : null}
      {resinChip ? <ResinChipBody chip={resinChip} amountOnly /> : null}
      {hoverAction?.type === 'join' ? (
        <span
          data-slot="ghost-tag"
          data-kind="or"
          className="text-primary font-mono text-xs font-bold"
        >
          or
        </span>
      ) : null}
      {drag.over?.kind === 'delete' ? (
        <span
          data-slot="ghost-tag"
          data-kind="remove"
          className="text-destructive font-mono text-xs font-bold"
        >
          remove
        </span>
      ) : null}
    </div>
  )
}
