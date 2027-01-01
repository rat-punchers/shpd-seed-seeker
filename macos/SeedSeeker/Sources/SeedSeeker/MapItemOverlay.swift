// SPDX-License-Identifier: GPL-3.0-or-later
import AppKit
import ImageIO
import SeedSeekerKit
import SwiftUI

@MainActor final class MapItemPresentation: ObservableObject {
    struct Card {
        let tip: LevelMapDocument.ItemTooltip
        let frame: CGRect
    }

    @Published private(set) var card: Card?

    func show(_ card: Card?, animated: Bool) {
        if #available(macOS 26, *), animated, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            // The SDK owns the glass materialization, including its motion.
            withAnimation { self.card = card }
        } else {
            var transaction = Transaction()
            transaction.disablesAnimations = true
            withTransaction(transaction) { self.card = card }
        }
    }
}

/// Keep the glass container alive through dismissal so SwiftUI can finish its
/// native removal transition. The transparent area passes map gestures through.
@MainActor final class MapItemOverlayHost: NSHostingView<MapItemOverlay> {
    let presentation: MapItemPresentation

    init(frame: NSRect) {
        let presentation = MapItemPresentation()
        self.presentation = presentation
        super.init(rootView: MapItemOverlay(presentation: presentation))
        self.frame = frame
        sizingOptions = []
        autoresizingMask = [.width, .height]
    }

    required init(rootView: MapItemOverlay) { fatalError("init(rootView:) has not been implemented") }
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard let frame = presentation.card?.frame, frame.contains(convert(point, from: superview)) else { return nil }
        return super.hitTest(point)
    }
}

struct MapItemOverlay: View {
    @ObservedObject var presentation: MapItemPresentation
    @Environment(\.accessibilityReduceTransparency) private var opaque
    @Namespace private var glassNamespace

    var body: some View {
        if #available(macOS 26, *), !opaque {
            GlassEffectContainer {
                ZStack(alignment: .topLeading) {
                    if let card = presentation.card {
                        content(card)
                            .glassEffect(.regular.tint(Color(nsColor: .windowBackgroundColor).opacity(0.35)), in: .rect(cornerRadius: 9))
                            .glassEffectID(card.tip.cell, in: glassNamespace)
                            .glassEffectTransition(.materialize)
                            .offset(x: card.frame.minX, y: card.frame.minY)
                    }
                }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
        } else {
            ZStack(alignment: .topLeading) {
                if let card = presentation.card {
                    content(card)
                        .background(Color.inspector, in: RoundedRectangle(cornerRadius: 9))
                        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Color(nsColor: .separatorColor), lineWidth: 1))
                        .offset(x: card.frame.minX, y: card.frame.minY)
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private func content(_ card: MapItemPresentation.Card) -> some View {
        ScrollView {
            MapItemCard(tip: card.tip)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(width: card.frame.width, height: card.frame.height)
    }
}

struct MapItemCard: View {
    let tip: LevelMapDocument.ItemTooltip
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !tip.label.isEmpty { Label(tip.label, systemImage: "mappin.and.ellipse").font(.callout.weight(.medium)).foregroundStyle(Color.seedAccent).padding(.bottom, 4) }
            ForEach(Array(tip.items.enumerated()), id: \.offset) { index, item in
                if index > 0 { Divider() }
                MapItemHeading(item: item)
                if item.cursed == true || item.curse != nil {
                    Label(item.cursed == true ? "Cursed" : "Curse", systemImage: "exclamationmark.diamond").font(.caption.weight(.medium)).foregroundStyle(.red)
                }
                if !item.deterministic { Text("Varies with play").font(.caption).foregroundStyle(.primary.opacity(0.75)) }
                if !item.description.isEmpty { Text(item.description).font(.callout).foregroundStyle(.primary.opacity(0.85)).fixedSize(horizontal: false, vertical: true) }
            }
        }.padding(10).frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct MapItemHeading: View {
    let item: LevelMapDocument.TooltipItem

    var body: some View {
        HStack(spacing: 10) {
            MapItemSpriteView(item: item)
            title.font(.system(size: 15, weight: .medium))
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityLabel(item.name + (item.upgrade.flatMap { $0 > 0 ? ", upgrade +\($0)" : nil } ?? ""))
            if item.quantity > 1 {
                Spacer()
                Text("×\(item.quantity)").foregroundStyle(.primary.opacity(0.75)).fixedSize()
            }
        }
    }

    private var title: Text {
        guard let upgrade = item.upgrade, upgrade > 0 else { return Text(item.name) }
        let font = NSFont.systemFont(ofSize: 11, weight: .medium)
        let text = "+\(upgrade)" as NSString
        let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor(Color.seedAccent)]
        let size = NSSize(width: ceil(text.size(withAttributes: attributes).width) + 8,
                          height: ceil(font.ascender - font.descender) + 4)
        let badge = NSImage(size: size, flipped: false) { rect in
            NSColor(Color.seedAccent).withAlphaComponent(0.12).setFill()
            NSBezierPath(roundedRect: rect, xRadius: 4, yRadius: 4).fill()
            text.draw(at: NSPoint(x: 4, y: 2), withAttributes: attributes)
            return true
        }
        // An inline attachment and nonbreaking space keep the chip with the last word.
        return Text("\(Text(item.name))\u{00a0}\(Text(Image(nsImage: badge)).baselineOffset(font.descender - 2))")
    }
}
