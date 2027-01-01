import SeedSeekerKit
import SwiftUI

// MARK: - Requirement board

/**
 The requirement board: every requirement is a chip; drop one chip onto
 another for an either/or cluster, drag a chip out of its cluster to make it
 standalone again. A drag moves one item, so a ×3 chip dragged away leaves
 ×2 behind. Everything else is a property of the chip itself, a cluster
 member's included — a stack badge (×N / ≤N) for "more of the same kind",
 and a Σ badge for a stack on its own whose items count their levels towards
 one total.

 The board draws what the shared core's ``RequirementBoard`` says — the
 folded entries, every chip's words, what each chip may join — and every
 gesture here is one of its edits, so what the board writes is always a
 query the engine will take.
 */
struct RequirementBoardView: View {
    /// Both sections' board, computed once per change of the list.
    let board: RequirementBoard
    var blanket = false

    @Binding var arcaneResin: Int
    @Binding var arcaneResinFilter: ArcaneResinFilter
    @Binding var arcaneResinAuto: Bool
    let onOpen: (Int64) -> Void
    let onEditResin: () -> Void
    let onAdd: () -> Void
    /// Runs board edits through the shared core; answers why one was refused.
    let perform: ([BoardEdit]) -> BoardRefusal?
    /// The key of the chip in flight — also what says the bin should show.
    @State private var dragging: RequirementChipDrag?
    @State private var overBin = false
    /// Why the last drop or edit was refused, shown under the chips for a moment.
    @State private var notice: String?
    @State private var noticeReset: Task<Void, Never>?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            FlowLayout(spacing: 6, lineSpacing: 8) {
                ForEach(board.section(blanket: blanket)) { item in
                    if item.cluster == nil, let chip = item.chips.first {
                        ChipView(board: board, chip: chip,
                                 dragging: $dragging, onOpen: onOpen, perform: { run($0) },
                                 onDrop: { drop($0, onto: $1) })
                    } else {
                        ClusterView(board: board, item: item, dragging: $dragging,
                                    onOpen: onOpen, perform: { run($0) },
                                    onDrop: { drop($0, onto: $1) })
                    }
                }
                if !blanket, let resin = board.resin {
                    ArcaneResinChip(chip: resin, dragging: $dragging, onEdit: onEditResin,
                                    onRemove: removeResin)
                }
                AddChipView(action: onAdd)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let notice {
                Label(notice, systemImage: "exclamationmark.triangle")
                    .font(.caption).foregroundStyle(.orange)
                    .transition(.opacity)
            }
            if dragging != nil { bin }
        }
        .padding(.vertical, 2)
        // Behind the chips, so it can never take a click meant for one: the
        // bin only exists while a drag does, and a drag that ends off the
        // board leaves nothing to tell us so.
        .background(Color.clear.contentShape(Rectangle()).onTapGesture { dragging = nil })
        // Dropped on the board rather than on a chip: how one item of a
        // cluster member goes back to standing on its own, while a lone chip
        // stays where it is. The core may refuse it (every group label in
        // use), and says why. It is also the catch-all that puts the bin away
        // when a drag ends without landing anywhere.
        .dropDestination(for: String.self) { payload, _ in
            dragging = nil
            guard let source = draggedKey(payload), let chip = board.chip(source), chip.canDetach,
                  board.item(holding: source)?.blanket == blanket else { return false }
            return run([.detach(source)]) == nil
        }
    }

    private func removeResin() {
        arcaneResin = 0
        arcaneResinAuto = false
        arcaneResinFilter = .init()
    }

    /// A drop onto the visible rows `targets` — one chip, or every member of
    /// a cluster — decided by the dragged chip's join candidates: it joins,
    /// says why it cannot, or does nothing.
    private func drop(_ payload: [String], onto targets: [Int64]) -> Bool {
        dragging = nil
        guard let source = draggedKey(payload), let chip = board.chip(source) else { return false }
        if let target = targets.first(where: { chip.join.contains($0) }) {
            _ = run([.join(source: source, target: target)])
            return true
        }
        if let refusal = chip.refuse.first(where: { targets.contains($0.key) }) { show(refusal.message) }
        return false
    }

    /// Runs the edits a drop, a menu, a stepper or the delete key sends, and
    /// says under the chips why the core refused one — a count or combined
    /// level with every group label in use, say.
    private func run(_ edits: [BoardEdit]) -> BoardRefusal? {
        let refusal = perform(edits)
        if let refusal { show(refusal.message) }
        return refusal
    }

    private func show(_ message: String) {
        withAnimation { notice = message }
        noticeReset?.cancel()
        noticeReset = Task {
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            withAnimation { notice = nil }
        }
    }

    /// The bin: only there while a chip is in flight. A drag moves one item,
    /// so the bin takes one: a ×3 chip is left ×2, a chip of one item goes.
    /// The chip's "Remove" and the delete key take its whole stack.
    private var bin: some View {
        HStack(spacing: 6) {
            Image(systemName: "xmark.circle")
            Text("drop to remove")
        }
        .font(.caption.weight(.semibold))
        .foregroundStyle(overBin ? Color.white : Color.red)
        .frame(maxWidth: .infinity)
        .padding(.vertical, 7)
        .background(overBin ? Color.red : Color.clear, in: RoundedRectangle(cornerRadius: 9))
        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(
            Color.red.opacity(overBin ? 0 : 0.5),
            style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
        .dropDestination(for: String.self) { payload, _ in
            dragging = nil; overBin = false
            if payload.first == arcaneResinItem.id { removeResin(); return true }
            guard let source = draggedKey(payload), board.chip(source) != nil else { return false }
            return run([.removeOne(source)]) == nil
        } isTargeted: { overBin = $0 }
    }
}

/// An either/or cluster: its chips wrap within one dashed outline, each
/// member with its own stack badges; the cluster has none of its own.
struct ClusterView: View {
    let board: RequirementBoard
    let item: BoardItem
    @Binding var dragging: RequirementChipDrag?
    let onOpen: (Int64) -> Void
    let perform: ([BoardEdit]) -> BoardRefusal?
    let onDrop: ([String], [Int64]) -> Bool
    @State private var isTargeted = false

    var body: some View {
        FlowLayout(spacing: 2, lineSpacing: 6) {
            ForEach(Array(item.chips.enumerated()), id: \.element.key) { entry in
                HStack(spacing: 2) {
                    if entry.offset > 0 {
                        Text("or")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundStyle(Color.shatteredYellow.opacity(0.9))
                            .padding(.horizontal, 2)
                    }
                    ChipView(board: board, chip: entry.element,
                             dragging: $dragging, onOpen: onOpen, perform: perform, onDrop: onDrop)
                }
            }
        }
        .padding(3)
        .background(Color.shatteredYellow.opacity(0.05), in: RoundedRectangle(cornerRadius: 18))
        .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(
            hoverColour ?? Color.shatteredYellow.opacity(0.45),
            style: StrokeStyle(lineWidth: 1, dash: hoverColour != nil ? [] : [4, 3])))
        .dropDestination(for: String.self) { payload, _ in
            onDrop(payload, item.members)
        } isTargeted: { isTargeted = $0 }
    }

    /// The outline under a chip in flight: lit when it may join the cluster,
    /// red when the join is refused.
    private var hoverColour: Color? {
        guard isTargeted, case .item(let source)? = dragging, let chip = board.chip(source) else { return nil }
        return dropColour(chip, onto: item.members)
    }
}

/// The dashed "+ Add" chip that closes the board, and ⌘N with it.
struct AddChipView: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: "plus").font(.system(size: 10, weight: .bold))
                Text("Add").font(.system(size: 12, weight: .semibold))
            }
            .foregroundStyle(.secondary)
            .padding(.horizontal, 11).frame(height: 30)
            .overlay(Capsule().strokeBorder(Color.secondary.opacity(0.45),
                                            style: StrokeStyle(lineWidth: 1, dash: [4, 3])))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .keyboardShortcut("n", modifiers: .command)
        .help("Add a requirement")
    }
}

// MARK: - Drag and drop

/// The row a chip drag carries: its key, written on the pasteboard. Text
/// from anywhere else parses to no key the board shows and is refused.
func draggedKey(_ payload: [String]) -> Int64? {
    payload.first.flatMap { Int64($0) }
}

/// How a drop target lights up under the dragged chip `source`: the upgrade
/// yellow when the core offers the join, red when it refuses it, and not at
/// all otherwise (the chip itself, its own cluster, the other section).
func dropColour(_ source: BoardChip, onto targets: [Int64]) -> Color? {
    if targets.contains(where: { source.join.contains($0) }) { return .shatteredYellow }
    if source.refuse.contains(where: { targets.contains($0.key) }) { return .red }
    return nil
}

/// A popover relation line, led by the glyph of what it relates.
func relationLine(_ relation: ChipRelation) -> String {
    switch relation.glyph {
    case .or: return "or \(relation.text)"
    case .sum: return "Σ \(relation.text)"
    case .times: return "× \(relation.text)"
    }
}
