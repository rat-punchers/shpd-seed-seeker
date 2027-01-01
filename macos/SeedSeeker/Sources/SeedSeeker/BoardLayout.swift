import SeedSeekerKit
import SwiftUI

/// A small count beside a section's name, for how many of a thing it holds.
struct CountBadge: View {
    let count: Int
    init(_ count: Int) { self.count = count }

    var body: some View {
        Text("\(count)")
            .font(.system(size: 11, weight: .bold, design: .monospaced))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
            .background(.quaternary, in: Capsule())
            .accessibilityLabel("\(count) requirement\(count == 1 ? "" : "s")")
    }
}
/// The small print under a setting; wraps rather than truncates, since a
/// column is narrower than the sentence.
struct SettingsCaption: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).font(.caption).foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// Lays its subviews out left to right, starting a new row whenever the next
/// one would overflow. Oversized subviews get the available width so nested
/// flows can wrap too. SwiftUI ships no wrapping stack.
struct FlowLayout: Layout {
    var spacing: CGFloat
    var lineSpacing: CGFloat

    /// Every subview's frame relative to the layout's top-left, plus the size
    /// the resulting rows occupy.
    ///
    /// Subviews sit on their row's centre line rather than its top edge. A
    /// cluster is a chip plus the inset its dashed capsule needs, so it stands
    /// taller than the chips beside it; centred, its members line up with them
    /// instead of hanging that inset lower.
    private func flow(_ subviews: Subviews, width: CGFloat) -> (frames: [CGRect], size: CGSize) {
        var frames: [CGRect] = []
        var size = CGSize.zero
        var cursor = CGPoint.zero
        var rowHeight: CGFloat = 0
        var rowStart = 0
        // Only once a row is closed is its height — and so its centre — known.
        func centreRow() {
            for index in rowStart..<frames.count {
                frames[index].origin.y += (rowHeight - frames[index].height) / 2
            }
        }
        for subview in subviews {
            var item = subview.sizeThatFits(.unspecified)
            if item.width > width {
                item = subview.sizeThatFits(ProposedViewSize(width: width, height: nil))
            }
            if cursor.x > 0, cursor.x + item.width > width {
                centreRow()
                rowStart = frames.count
                cursor = CGPoint(x: 0, y: cursor.y + rowHeight + lineSpacing)
                rowHeight = 0
            }
            frames.append(CGRect(origin: cursor, size: item))
            cursor.x += item.width + spacing
            rowHeight = max(rowHeight, item.height)
            size.width = max(size.width, cursor.x - spacing)
        }
        centreRow()
        size.height = cursor.y + rowHeight
        return (frames, size)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        flow(subviews, width: proposal.width ?? .infinity).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (subview, frame) in zip(subviews, flow(subviews, width: bounds.width).frames) {
            subview.place(at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
                          proposal: ProposedViewSize(frame.size))
        }
    }
}

/// Maps a floor-limit binding onto an index into `FloorLimits.options`, so
/// sliders skip the empty boss floors (5, 10, 15). Off-list values snap to
/// the nearest option below.
func floorLimitBinding(_ value: Binding<Int>) -> Binding<Double> {
    Binding(
        get: { Double(FloorLimits.index(of: value.wrappedValue)) },
        set: {
            let index = min(max(Int($0.rounded()), 0), FloorLimits.options.count - 1)
            value.wrappedValue = FloorLimits.options[index]
        }
    )
}
