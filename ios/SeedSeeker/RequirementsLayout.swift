// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct RequirementBoardEntry: Identifiable {
    let id: String
    let item: BoardItem
}


struct RequirementChipFrames: PreferenceKey {
    static let defaultValue: [String: CGRect] = [:]
    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {
        value.merge(nextValue(), uniquingKeysWith: { _, new in new })
    }
}

struct RequirementsEditorPresentation: Identifiable {
    let id = UUID()
    let sheet: RequirementSheet
    /// The row the sheet was opened on, nil for a new chip.
    let key: Int64?
    /// The chip or Add button the editor grows from.
    let source: String
}

struct RequirementsResinPresentation: Identifiable {
    let id = UUID()
    let sheet: RequirementSheet
    /// The resin chip, or the chip whose sheet picked Arcane Resin.
    let source: String
}

struct RequirementsStackPresentation: Identifiable {
    let id: Int64
    let source: String
    /// The stack section's words and copy floor as the sheet opens.
    let control: SheetStack?
}

/// A board chip's sprite: the item with its effects' glows, or the
/// wildcard's family silhouette.
struct RequirementsChipSprite: View {
    let face: ChipFace
    var size: Int = 32
    var body: some View {
        Group {
            if let item = face.catalogItem {
                ItemSpriteView(item: item, glows: chipGlows(face.effect), pointSize: size)
            } else if let kind = face.kind {
                WildcardSpriteView(kind: kind, pointSize: size)
            }
        }
        .frame(width: CGFloat(size), height: CGFloat(size))
        .accessibilityHidden(true)
    }
}

/// Chips wrap as one board, and each either/or capsule wraps its own contents.
struct RequirementsFlowLayout: Layout {
    var spacing: CGFloat = 7
    var fillsWidth = true

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = availableWidth(proposal, subviews: subviews)
        let size = arrange(subviews, width: width).size
        return CGSize(width: fillsWidth ? width : size.width, height: size.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        // Use the proposal from measurement, not its possibly smaller intrinsic
        // result. Otherwise nested flows gain rows after their height is fixed.
        let result = arrange(subviews, width: availableWidth(proposal, subviews: subviews))
        for (index, frame) in result.frames.enumerated() {
            subviews[index].place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
                                  proposal: ProposedViewSize(frame.size))
        }
    }

    func availableWidth(_ proposal: ProposedViewSize, subviews: Subviews) -> CGFloat {
        if let width = proposal.width, width.isFinite { return max(1, width) }
        return max(1, subviews.reduce(CGFloat.zero) { $0 + $1.sizeThatFits(.unspecified).width }
                   + spacing * CGFloat(max(0, subviews.count - 1)))
    }

    func arrange(_ subviews: Subviews, width: CGFloat) -> (frames: [CGRect], size: CGSize) {
        var x: CGFloat = 0
        var y: CGFloat = 0
        var rowHeight: CGFloat = 0
        var usedWidth: CGFloat = 0
        var frames: [CGRect] = []
        var rowStart = 0
        func centerRow() {
            for index in rowStart..<frames.count {
                frames[index].origin.y += (rowHeight - frames[index].height) / 2
            }
        }
        for subview in subviews {
            let ideal = subview.sizeThatFits(.unspecified)
            let childWidth = min(ideal.width, width)
            let size = subview.sizeThatFits(ProposedViewSize(width: childWidth, height: nil))
            if x > 0 && x + childWidth > width {
                centerRow()
                x = 0
                y += rowHeight + spacing
                rowHeight = 0
                rowStart = frames.count
            }
            frames.append(CGRect(x: x, y: y, width: childWidth, height: size.height))
            usedWidth = max(usedWidth, x + childWidth)
            x += childWidth + spacing
            rowHeight = max(rowHeight, size.height)
        }
        centerRow()
        return (frames, CGSize(width: usedWidth, height: y + rowHeight))
    }
}
