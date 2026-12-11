// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI

/// Reports when a scroll view's header should hide: after 24pt of downward
/// drag or fling, and shown again after 24pt upward or back at the top.
/// Programmatic scrolls are ignored, and so is the bottom edge, where the
/// header's own resize moves the offset.
struct HeaderTravelTracker: ViewModifier {
    let onChange: ((Bool) -> Void)?
    @State private var phase: ScrollPhase = .idle
    @State private var travel: CGFloat = 0

    private struct Position: Equatable {
        let offset: CGFloat
        let maxOffset: CGFloat
    }

    func body(content: Content) -> some View {
        content
            .onScrollPhaseChange { _, newPhase in phase = newPhase }
            .onScrollGeometryChange(for: Position.self) { geometry in
                Position(
                    offset: geometry.contentOffset.y + geometry.contentInsets.top,
                    maxOffset: geometry.contentSize.height + geometry.contentInsets.bottom
                        - geometry.containerSize.height
                )
            } action: { old, new in
                track(from: old, to: new)
            }
    }

    private func track(from old: Position, to new: Position) {
        guard let onChange else { return }
        if new.offset <= 4 {
            travel = 0
            onChange(false)
            return
        }
        guard phase == .interacting || phase == .decelerating,
              old.offset < old.maxOffset - 2, new.offset < new.maxOffset - 2
        else { return }
        let delta = new.offset - old.offset
        if delta == 0 { return }
        if (delta > 0) != (travel > 0) { travel = 0 }
        travel += delta
        if abs(travel) >= 24 {
            onChange(travel > 0)
            travel = 0
        }
    }
}
