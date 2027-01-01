// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit

struct FinderOptions: View {
    @Bindable var model: AppModel
    @AppStorage(WorkerPersistence.defaultsKey) private var savedWorkers = WorkerPersistence.unset
    @AppStorage(GpuPersistence.defaultsKey) private var gpuEnabled = true
    @Environment(\.dynamicTypeSize) private var typeSize

    private var dungeon: String {
        let query = model.query
        var parts = [String]()
        if let quest = query.wandmakerQuest { parts.append(quest.label) }
        if query.requireBlacksmith { parts.append("Blacksmith") }
        if query.excludeBlacksmithRewards { parts.append("No smith rewards") }
        if !query.floorRequirements.isEmpty {
            parts.append("F" + query.floorRequirements.map { "\($0.depth)" }.joined(separator: ", "))
        }
        return parts.isEmpty ? "Any" : parts.joined(separator: " · ")
    }

    var body: some View {
        let ceiling = EngineInfo.availableWorkers
        let workers = WorkerPersistence.resolve(saved: savedWorkers, ceiling: ceiling)
        let gpu = model.controller.gpuSetting(enabled: gpuEnabled)
        let gpuReady = gpu.isOn && model.controller.gpuInfo.state == .ready && !gpu.offersRetry
        VStack(spacing: 0) {
            Toggle("AutoTrinket", isOn: $model.query.autoApplyTrinket)
                .accessibilityHint("Apply a +3 trinket at the first brew if it helps match.")
                .disabled(model.controller.isRunning)
                .frame(minHeight: 50)
            Divider()
            row("Quests & rooms", value: dungeon, page: .dungeon)
            Divider()
            let count = model.query.challenges.nonzeroBitCount
            row("Challenges", value: count > 0 ? "\(count) on" : "None", page: .challenges)
            if ceiling > 1 || gpu.isVisible {
                Divider()
                let unit = workers == 1 ? "worker" : "workers"
                row("Performance", value: "\(workers) \(unit)" + (gpuReady ? " · GPU" : ""), page: .power)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 2)
        .background(AppTheme.surface, in: .rect(cornerRadius: 16))
    }

    private func row(_ title: String, value: String, page: SearchSettingsView.Page) -> some View {
        Button {
            model.searchSection = page
            model.sheet = .searchSettings
        } label: {
            HStack(spacing: 8) {
                let layout = typeSize.isAccessibilitySize
                    ? AnyLayout(VStackLayout(alignment: .leading, spacing: 3))
                    : AnyLayout(HStackLayout(spacing: 10))
                layout {
                    Text(title).layoutPriority(1)
                    if !typeSize.isAccessibilitySize { Spacer(minLength: 0) }
                    Text(value).font(.subheadline).foregroundStyle(.secondary)
                }.frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary)
            }.multilineTextAlignment(.leading)
                .padding(.vertical, 6).frame(minHeight: 47).contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}
