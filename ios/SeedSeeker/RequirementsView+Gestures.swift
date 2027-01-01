// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

extension RequirementsView {
    func frameReader(id: String) -> some View {
        GeometryReader { geometry in
            Color.clear.preference(key: RequirementChipFrames.self,
                                   value: [id: geometry.frame(in: .global)])
        }
    }


    func liftGesture(id: String) -> some Gesture {
        LongPressGesture(minimumDuration: 0.25, maximumDistance: 12)
            .sequenced(before: DragGesture(minimumDistance: 0, coordinateSpace: .global))
            .updating($gestureActive) { value, state, _ in
                if case .second(true, _) = value { state = true }
            }
            .onChanged { value in
                guard case .second(true, let drag) = value, !settling else { return }
                if lift == nil { beginLift(id: id) }
                guard lift?.id == id else { return }
                if let drag {
                    lift?.translation = drag.translation
                    interaction.location = drag.location
                    updateHover(at: drag.location)
                }
            }
            .onEnded { value in
                guard case .second(true, _) = value, lift?.id == id else { return }
                dropLift()
            }
    }

    func beginLift(id: String) {
        guard let frame = chipFrames[id] else { return }
        let shown = snapshot
        let key = id.hasPrefix("chip-") ? Int64(id.dropFirst(5)) : nil
        // The chip carries its join candidates and refusals, read once here
        // rather than on every frame of the drag.
        let lifted = key.flatMap { shown.chip($0) }
        if let lifted {
            // A drag moves one item — for a chip with copies a bare copy of
            // it, the chip keeping its requirements — so what follows the
            // finger is that item's face, without ×N or Σ.
            interaction.preview = AnyView(chipContent(lifted.movingFace, badges: nil))
        } else if let resin = shown.resin {
            interaction.preview = AnyView(resinContent(resin))
        }
        liftGeneration = UUID()
        suppressEditingUntil = .distantFuture
        settling = false
        withAnimation(boardSpring) {
            lift = RequirementLift(id: id, frame: frame, chip: lifted,
                                   scale: reduceMotion ? 1 : 1.06)
            interaction.activeID = id
            interaction.location = CGPoint(x: frame.midX, y: frame.midY)
        }
        UIImpactFeedbackGenerator(style: .soft).impactOccurred()
    }

    func updateHover(at point: CGPoint) {
        let previous = hoverKey
        let overRemove = interaction.isOverRemove
        guard !overRemove, let source = lift?.chip else {
            if previous != nil { withAnimation(boardSpring) { hoverKey = nil } }
            return
        }
        // Only the rows the core names — joins, and refusals to explain —
        // answer the finger.
        let candidates = source.join + source.refuse.map(\.key)
        let target = candidates.first { candidate in
            chipFrames["chip-\(candidate)"]?.insetBy(dx: -6, dy: -6).contains(point) == true
        }
        if target != previous {
            withAnimation(boardSpring) { hoverKey = target }
            if target != nil { UISelectionFeedbackGenerator().selectionChanged() }
        }
    }

    func dropLift() {
        guard let current = lift, !settling else { return }
        settling = true
        let generation = liftGeneration
        if interaction.isOverRemove {
            let destination = interaction.removeFrame
            withAnimation(reduceMotion ? .easeOut(duration: 0.12) : .spring(response: 0.25, dampingFraction: 0.8)) {
                lift?.translation = CGSize(width: destination.midX - current.frame.midX,
                                           height: destination.midY - current.frame.midY)
                lift?.scale = reduceMotion ? 1 : 0.05
                lift?.opacity = 0
                hoverKey = nil
            }
            UIImpactFeedbackGenerator(style: .rigid).impactOccurred()
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(200))
                guard generation == liftGeneration else { return }
                if let key = current.chip?.key { removeOne(key: key) } else { removeResin() }
                resetLift()
            }
        } else if let target = hoverKey, let source = current.chip, let refusal = source.refusal(onto: target) {
            UINotificationFeedbackGenerator().notificationOccurred(.warning)
            show(refusal.message)
            returnLift()
        } else if let target = hoverKey, let source = current.chip {
            withAnimation(boardSpring) {
                if apply([.join(source: source.key, target: target)])?.changed == true {
                    learnedGrouping = true
                }
                resetLift()
            }
            UIImpactFeedbackGenerator(style: .soft).impactOccurred(intensity: 0.8)
        } else if let source = current.chip, source.canDetach,
                  boardFrame.contains(interaction.location),
                  !current.frame.insetBy(dx: -12, dy: -12).contains(interaction.location),
                  !chipFrames.contains(where: { $0.key != current.id && $0.value.contains(interaction.location) }) {
            withAnimation(boardSpring) {
                detach(key: source.key)
                resetLift()
            }
            UISelectionFeedbackGenerator().selectionChanged()
        } else {
            returnLift()
        }
    }

    func returnLift() {
        guard lift != nil else { return }
        settling = true
        let generation = liftGeneration
        withAnimation(boardSpring) {
            lift?.translation = .zero
            lift?.scale = 1
            hoverKey = nil
        }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(reduceMotion ? 0 : 220))
            guard generation == liftGeneration else { return }
            withAnimation(.easeOut(duration: 0.12)) { resetLift() }
        }
    }

    func resetLift() {
        // A simultaneous Button tap can arrive after the drag's onEnded. Keep
        // that release from opening an editor after a successful group/drop.
        suppressEditingUntil = .now.addingTimeInterval(0.35)
        lift = nil
        hoverKey = nil
        settling = false
        interaction.reset()
        liftGeneration = UUID()
    }
}
