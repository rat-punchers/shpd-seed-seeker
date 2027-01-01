// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

/// The GPU rows of Search settings' Performance section. The switch stays
/// enabled during a search, because the change applies at once.
struct GpuSettingRows: View {
    let setting: GpuSetting
    let controller: SearchController

    var body: some View {
        SettingsToggle(
            title: GpuCopy.title,
            supporting: GpuCopy.help,
            // Shows off without a usable GPU, but only the user's own change
            // reaches the setter and the saved preference.
            isOn: Binding(get: { setting.isOn }, set: { controller.setGpuEnabled($0) })
        )
        .disabled(!setting.isAvailable)
        if let line = setting.statusLine {
            VStack(alignment: .leading, spacing: 10) {
                Text(line).font(.subheadline).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if setting.offersRetry {
                    Button(GpuCopy.retry) { controller.retryGpu() }
                        .buttonStyle(.bordered)
                }
            }
            .padding(.vertical, 4)
        }
    }
}

/// Beside the live figures while the GPU is screening the search. Not
/// tappable: it is well below the 44-point minimum.
struct GpuTag: View {
    let info: GpuInfo

    var body: some View {
        Text(GpuCopy.tag).font(.caption2.weight(.bold))
            .foregroundStyle(AppTheme.accent)
            .padding(.horizontal, 6).padding(.vertical, 1)
            .background(AppTheme.accent.opacity(0.13), in: .capsule)
            .fixedSize()
            .accessibilityLabel(GpuCopy.tagHelp(info))
    }
}

/// The progress lens's second line. The tag sits at its trailing end; where
/// both do not fit, the odds give way to it, and at accessibility text sizes,
/// where the line wraps, it takes a line of its own.
struct EstimateLine: View {
    let text: String
    /// The same line without the odds, for when the tag needs the room.
    let shortText: String
    /// Nil hides the tag.
    let gpu: GpuInfo?
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize

    var body: some View {
        if let gpu {
            if dynamicTypeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 3) { label(text); GpuTag(info: gpu) }
            } else {
                ViewThatFits(in: .horizontal) {
                    tagged(text, gpu)
                    tagged(shortText, gpu)
                }
            }
        } else {
            label(text)
        }
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.caption2).foregroundStyle(.secondary)
    }

    private func tagged(_ text: String, _ gpu: GpuInfo) -> some View {
        HStack(spacing: 0) {
            label(text)
            Spacer(minLength: 6)
            GpuTag(info: gpu)
        }
    }
}

/// The one-time note, styled like the result rows it sits above.
struct GpuIntroNote: View {
    let controller: SearchController

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: "cpu").font(.title3).foregroundStyle(AppTheme.accent)
                .padding(.top, 14).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(GpuCopy.introTitle).font(.subheadline.weight(.semibold))
                Text(GpuCopy.introBody).font(.footnote).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.vertical, 14)
            Spacer(minLength: 0)
            Button { controller.dismissGpuIntro() } label: {
                Image(systemName: "xmark").font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                    .frame(width: 44, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Dismiss")
        }
        .padding(.leading, 16).padding(.trailing, 4)
        .background(AppTheme.raised, in: RoundedRectangle(cornerRadius: 18))
    }
}
