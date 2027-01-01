// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

struct NetworkStatusTitle: View {
    let title: String
    let caption: String

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(.title2.bold()).accessibilityAddTraits(.isHeader)
            Text(verbatim: caption).font(.subheadline).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 18).padding(.top, 12)
    }
}

struct NetworkPanel<Content: View>: View {
    @ViewBuilder let content: () -> Content
    var body: some View {
        VStack(alignment: .leading, spacing: 12, content: content)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .background(IOSDesign.surface, in: .rect(cornerRadius: 16))
    }
}

struct NetworkHeading: View {
    let title: String
    init(_ title: String) { self.title = title }

    var body: some View {
        Text(title).font(.headline)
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
        .foregroundStyle(warning ? Color.primary : Color.secondary)
    }
}

struct NetworkAction: View {
    let title: String
    let symbol: String
    let action: () -> Void

    init(_ title: String, _ symbol: String, action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Label(title, systemImage: symbol).frame(maxWidth: .infinity)
        }.buttonStyle(SeedActionStyle())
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
        self.font(.body.monospacedDigit())
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .padding(.horizontal, 13).frame(minHeight: 44)
            .background(IOSDesign.raised, in: .rect(cornerRadius: 10))
    }
}

struct NetworkMetrics: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        let speed = rate.formatted(.number.precision(.fractionLength(0...1)))
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                metric("Seeds/s", speed, IOSDesign.accent)
                Spacer(minLength: 0)
                metric("Tested", tested.formatted(), .primary)
                Spacer(minLength: 0)
                metric("Matches", matches.formatted(), IOSDesign.accent)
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
