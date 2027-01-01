// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

enum NetworkInk {
    static let night = Color("Night")
    static let panel = Color(red: 0.11, green: 0.12, blue: 0.196)
    static let inset = Color(red: 0.153, green: 0.166, blue: 0.26)
    static let gold = Color(red: 1, green: 0.75, blue: 0.46)
    static let mint = Color(red: 0.47, green: 0.9, blue: 0.81)
    static let lilac = Color(red: 0.79, green: 0.71, blue: 1)
}

struct NetworkBanner: View {
    let art: String
    let title: String
    let caption: String
    var color = NetworkInk.gold
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title).font(.system(title.count > 15 ? .title : .largeTitle, design: .serif, weight: .bold))
                .accessibilityAddTraits(.isHeader)
            Text(caption).font(.subheadline.weight(.medium)).foregroundStyle(color)
        }
        .shadow(color: .black.opacity(0.8), radius: 4)
        .padding(.horizontal, 20)
        .padding(.vertical, 18)
        .frame(maxWidth: .infinity, minHeight: 134, alignment: .leading)
        .background {
            GeometryReader { proxy in
                Image(decorative: art)
                    .resizable().interpolation(.none)
                    .frame(width: 452, height: 138)
                    .frame(width: min(452, proxy.size.width), height: proxy.size.height, alignment: .trailing)
                    .clipped()
                    .mask(LinearGradient(stops: [.init(color: .clear, location: 0),
                                                 .init(color: .black.opacity(0.36), location: 0.42),
                                                 .init(color: .black, location: 0.72)],
                                         startPoint: .leading, endPoint: .trailing))
                    .opacity(type.isAccessibilitySize ? 0.35 : 1)
                    .frame(width: proxy.size.width, alignment: .trailing)
            }
        }
    }
}

struct NetworkPanel<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        VStack(alignment: .leading, spacing: 14, content: content)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(17)
            .background(NetworkInk.panel, in: .rect(cornerRadius: 22))
    }
}

struct NetworkHeading: View {
    let title: String
    let symbol: String
    var color: Color = NetworkInk.gold
    init(_ title: String, _ symbol: String, _ color: Color = NetworkInk.gold) {
        self.title = title
        self.symbol = symbol
        self.color = color
    }

    var body: some View {
        Label {
            Text(title).font(.headline)
        } icon: {
            Image(systemName: symbol).foregroundStyle(color).font(.title3)
        }
        .accessibilityAddTraits(.isHeader)
        .fixedSize(horizontal: false, vertical: true)
    }
}

struct NetworkNote: View {
    let text: String
    var symbol: String
    var warning: Bool
    init(_ text: String, _ symbol: String = "info.circle", warning: Bool = false) {
        self.text = text
        self.symbol = warning ? "exclamationmark.triangle.fill" : symbol
        self.warning = warning
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).accessibilityHidden(true)
            Text(verbatim: text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.footnote)
        .foregroundStyle(warning ? NetworkInk.gold : .secondary)
    }
}

struct NetworkAction: View {
    let title: String
    let symbol: String
    let color: Color
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    init(_ title: String, _ symbol: String, color: Color = NetworkInk.gold, action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.color = color
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Label(title, systemImage: symbol).font(.headline)
                .foregroundStyle(enabled ? NetworkInk.night : Color.secondary)
                .padding(.horizontal, 12).padding(.vertical, 10)
                .frame(maxWidth: .infinity, minHeight: 50)
                .background(enabled ? color : NetworkInk.inset, in: .capsule)
                .contentShape(.capsule)
        }.buttonStyle(.plain)
    }
}

struct NetworkColumns<Left: View, Right: View>: View {
    @ViewBuilder let left: () -> Left
    @ViewBuilder let right: () -> Right
    @State private var wide = false
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let layout = wide && !type.isAccessibilitySize
            ? AnyLayout(HStackLayout(alignment: .top, spacing: 16))
            : AnyLayout(VStackLayout(spacing: 16))
        layout {
            VStack(alignment: .leading, spacing: 16, content: left).frame(maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 16, content: right).frame(maxWidth: .infinity)
        }
        .onGeometryChange(for: Bool.self) { $0.size.width > 680 } action: { wide = $0 }
    }
}

extension View {
    func networkField() -> some View {
        self.font(.callout.monospaced())
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .padding(.horizontal, 13).frame(minHeight: 48)
            .background(NetworkInk.night.opacity(0.8), in: .rect(cornerRadius: 13))
    }
}

struct NetworkMetrics: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        let speed = rate.formatted(.number.precision(.fractionLength(0...1)))
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                metric("Seeds/s", speed, NetworkInk.mint)
                Spacer(minLength: 0)
                metric("Tested", tested.formatted(), .primary)
                Spacer(minLength: 0)
                metric("Matches", matches.formatted(), NetworkInk.gold)
            }
            VStack {
                LabeledContent("Seeds/s", value: speed)
                LabeledContent("Tested", value: tested.formatted())
                LabeledContent("Matches", value: matches.formatted())
            }
        }
        .monospacedDigit()
    }

    private func metric(_ title: String, _ value: String, _ tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(value).font(.title3.bold()).foregroundStyle(tint).contentTransition(.numericText())
            Text(title).font(.caption).foregroundStyle(.secondary)
        }.fixedSize().accessibilityElement(children: .combine)
    }
}
#endif
