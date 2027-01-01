import SeedSeekerKit
import SwiftUI

/// The GPU switch of the Performance group, laid out like AutoTrinket's row.
/// It stays enabled during a search, because the change applies at once.
struct GpuSettingRow: View {
    let setting: GpuSetting
    let controller: SearchController

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label(GpuCopy.title, systemImage: "memorychip").fontWeight(.medium)
                Spacer()
                // Shows off without a usable GPU, but only the user's own
                // change reaches the setter and the saved preference.
                Toggle(GpuCopy.title, isOn: Binding(
                    get: { setting.isOn },
                    set: { controller.setGpuEnabled($0) }))
                    .labelsHidden().toggleStyle(.switch)
                    .disabled(!setting.isAvailable)
            }
            SettingsCaption(GpuCopy.help)
            if let line = setting.statusLine {
                Label(line, systemImage: setting.offersRetry ? "exclamationmark.triangle" : "info.circle")
                    .font(.callout).foregroundStyle(setting.offersRetry ? Color.seedAccent : .secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if setting.offersRetry {
                Button(GpuCopy.retry, systemImage: "arrow.clockwise") { controller.retryGpu() }.controlSize(.small)
            }
        }
    }
}

/// Beside the live rate while the GPU is screening the search.
struct GpuTag: View {
    let info: GpuInfo

    var body: some View {
        Text(GpuCopy.tag).font(.caption2.weight(.medium))
            .padding(.horizontal, 8).padding(.vertical, 3)
            .foregroundStyle(Color.seedAccent)
            .background(Color.seedAccent.opacity(0.13), in: Capsule())
            .fixedSize()
            .help(GpuCopy.tagHelp(info))
            .accessibilityLabel(GpuCopy.tagHelp(info))
    }
}

/// The one-time note, between the search status and the results. It observes
/// the controller itself: `ResultsView` reads no search state, so that status
/// ticks cannot disturb a table selection.
struct GpuIntroNote: View {
    let controller: SearchController

    var body: some View {
        if controller.showsGpuIntro {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "memorychip").foregroundStyle(Color.seedAccent).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(GpuCopy.introTitle).font(.caption.weight(.medium))
                    // No vertical `fixedSize`: a pane is measured at zero width, where
                    // it makes the text one word per line and the split view taller
                    // than the window, which hides the Stop button.
                    Text(GpuCopy.introBody).font(.caption).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                Button { controller.dismissGpuIntro() } label: {
                    Image(systemName: "xmark").font(.caption.weight(.medium)).foregroundStyle(.secondary)
                        .padding(4).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help("Dismiss")
                .accessibilityLabel("Dismiss")
            }
            .padding(10)
            .background(Color.seedAccent.opacity(0.09), in: RoundedRectangle(cornerRadius: 8))
            .padding(.horizontal)
        }
    }
}

/// Waits for the moment to show the note. Kept apart from the note, which has
/// no view to hang a task on until it shows, and from the status, whose
/// branches would restart the wait as a search moves between them.
struct GpuIntroTrigger: View {
    let controller: SearchController
    /// False while another app or window is in front.
    @Environment(\.appearsActive) private var appearsActive

    private var isEligible: Bool { appearsActive && controller.gpuStatus.state == .active }

    var body: some View {
        Color.clear.accessibilityHidden(true)
            .task(id: isEligible) {
                if isEligible { await controller.introduceGpu() }
            }
    }
}
