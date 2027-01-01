// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

extension ScoutView {
    func summary(_ world: ScoutWorld) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(world.seed)
                    .font(.system(size: 24 - 4 * headerProgress, weight: .medium, design: .monospaced))
                    .foregroundStyle(AppTheme.seed)
                    .lineLimit(1).minimumScaleFactor(0.75)
                    .textSelection(.enabled)
                    .accessibilityIdentifier("scout-seed")
                    .transaction { $0.animation = nil }
                Spacer(minLength: 0)
                if headerCollapsed, let matches = model.matches {
                    Image(systemName: matches.matchedRequirements == matches.totalRequirements ? "checkmark" : "info.circle")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(matches.matchedRequirements == matches.totalRequirements ? AppTheme.accent : AppTheme.seed)
                        .frame(width: 28, height: 28)
                        .background(.secondary.opacity(0.12), in: Circle())
                        .transition(.scale(scale: 0.4).combined(with: .opacity))
                        .accessibilityLabel(matchText(matches))
                }
                if world.itemMappings != nil {
                    Button { showingInfo = true } label: {
                        Image(systemName: "info")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(Color.primary.opacity(0.8))
                            .frame(width: 36, height: 36)
                            .glassEffect(.regular.interactive(), in: .circle)
                    }
                    .buttonStyle(.plain)
                    .matchedTransitionSource(id: "info", in: sheetZoom)
                    .accessibilityLabel("Seed information")
                }
                GlassCopyButton(text: world.seed, label: "Copy", size: 36)
            }
            .animation(AppTheme.glassSpring(reduceMotion), value: headerCollapsed)
            HStack(spacing: 8) {
                ScoutBadge(text: "\(world.items.count) items")
                ScoutBadge(text: "\(Set(world.items.map(\.depth)).count) floors")
                Spacer(minLength: 0)
                if let matches = model.matches {
                    ScoutBadge(text: matchText(matches),
                               color: matches.matchedRequirements == matches.totalRequirements ? AppTheme.accent : AppTheme.seed)
                    .accessibilityIdentifier("scout-requirements")
                }
            }
            .padding(.top, 8)
            .opacity(1 - headerProgress)
            .frame(height: 34 * (1 - headerProgress), alignment: .top)
            .clipped()
            .accessibilityHidden(headerProgress > 0.9)
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background { KeepPanorama(artwork: "Lighthouse").opacity(0.24) }
        .background(AppTheme.surface)
        .clipShape(.rect(cornerRadius: 20))
        .accessibilityIdentifier("scout-summary")
    }

    func navigation(_ world: ScoutWorld) -> some View {
        HStack(spacing: 8) {
            if let index = resultIndex {
                HStack(spacing: 0) {
                    Button { step(-1) } label: {
                        Image(systemName: "chevron.left").frame(width: 38, height: 38).contentShape(.rect)
                    }
                    .disabled(index == 0).opacity(index == 0 ? 0.3 : 1)
                    .accessibilityLabel("Previous result")
                    Text("\(index + 1) of \(results.count)")
                        .font(.caption.weight(.semibold)).monospacedDigit()
                        .contentTransition(.numericText(value: Double(index)))
                        .frame(minWidth: 52)
                    Button { step(1) } label: {
                        Image(systemName: "chevron.right").frame(width: 38, height: 38).contentShape(.rect)
                    }
                    .disabled(index == results.count - 1).opacity(index == results.count - 1 ? 0.3 : 1)
                    .accessibilityLabel("Next result")
                }
                .font(.subheadline.weight(.semibold))
                .buttonStyle(.plain)
                .glassEffect(.regular.interactive(), in: .capsule)
                .animation(reduceMotion ? nil : .snappy, value: index)
            } else { Text("Trinkets").font(.caption) }
            Spacer(minLength: 4)
            if headerCollapsed || resultIndex == nil {
                TrinketGlassShortcuts(world: world, enabled: !model.loading, size: 36, onSelect: model.selectTrinket)
                    .transition(.scale(scale: 0.7, anchor: .trailing).combined(with: .opacity))
            } else {
                Text("swipe to browse").font(.caption2).foregroundStyle(.secondary)
                    .transition(.opacity)
            }
        }
        .frame(height: 44)
        .animation(AppTheme.glassSpring(reduceMotion), value: headerCollapsed)
        .accessibilityIdentifier("scout-navigation")
    }

    func step(_ delta: Int) {
        guard let current = resultIndex, results.indices.contains(current + delta) else { return }
        onSelectResult(results[current + delta].seed)
    }

    func matchText(_ matches: ScoutMatches) -> String {
        "\(matches.matchedRequirements) of \(matches.totalRequirements) requirement\(matches.totalRequirements == 1 ? "" : "s")"
    }

    func floorHeading(_ world: ScoutWorld, depth: Int) -> some View {
        let toggle: (() -> Void)? = EngineInfo.shared.levelMapDepths.contains(depth) ? {
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.3)) {
                openMapDepth = openMapDepth == depth ? nil : depth
            }
        } : nil
        return ScoutFloorHeading(depth: depth, world: world, mapExpanded: openMapDepth == depth,
                                 onMapToggle: toggle)
            .background(AppTheme.background)
    }

    func floorContent(_ world: ScoutWorld, depth: Int) -> some View {
        let items = Array(world.items.enumerated()).filter { $0.element.depth == depth }
        let choices = ScoutChoiceStatus(items: world.items, matched: model.matches?.matched ?? [],
                                        excluded: model.matches?.excluded ?? [])
        let trinkets = items.filter { $0.element.item.kind == .trinket }
        return VStack(spacing: 8) {
            if openMapDepth == depth {
                LevelMapView(world: world, depth: depth,
                             floors: floors.filter { EngineInfo.shared.levelMapDepths.contains($0) },
                             challenges: model.renderedChallenges,
                             changingTrinket: model.loading, onSelectTrinket: model.selectTrinket)
                    .transition(.asymmetric(insertion: .scale(scale: 0.96, anchor: .top).combined(with: .opacity),
                                            removal: .opacity))
            }
            if items.isEmpty {
                Text("No notable items on this floor.").font(.caption).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
            }
            if !trinkets.isEmpty {
                ScoutTrinketCard(world: world, choices: trinkets, matches: model.matches,
                                 enabled: !model.loading, onSelect: model.selectTrinket)
            }
            ForEach(items.filter { $0.element.item.kind != .trinket }, id: \.offset) { entry in
                let matched = model.matches?.matched.contains(entry.offset) == true
                ScoutItemCard(item: entry.element, ringGems: world.ringGems, matched: matched,
                              resinDonor: model.matches?.resinDonors.contains(entry.offset) == true,
                              dimmed: choices.isDimmed(at: entry.offset, entry.element.accessibility, matched: matched))
            }
        }.padding(.bottom, 8)
    }

    var datePicker: some View {
        NavigationStack {
            DatePicker("Daily run date (UTC)", selection: $selectedDate,
                       in: DailyRunDate.date("1970-01-01")!...DailyRunDate.date("9999-12-31")!,
                       displayedComponents: .date)
                .datePickerStyle(.graphical)
                .environment(\.calendar, DailyRunDate.calendar)
                .environment(\.timeZone, DailyRunDate.calendar.timeZone)
                .padding()
                .background(AppTheme.background)
                .navigationTitle("Daily run date (UTC)")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") { choosingDate = false }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Use date") {
                            model.editInput(DailyRunDate.code(selectedDate))
                            choosingDate = false
                        }
                    }
                }
        }
        .presentationDetents([.medium, .large])
    }
}
