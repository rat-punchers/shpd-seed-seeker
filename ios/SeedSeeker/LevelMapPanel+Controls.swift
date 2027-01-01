// SPDX-License-Identifier: GPL-3.0-or-later
import ImageIO
import Observation
import SeedSeekerKit
import SwiftUI
import UIKit

extension LevelMapPanel {
    var analyzeHeader: some View {
        AnalyzeMapHeader(
            depth: depth,
            branch: branch,
            title: analyzeTitle ?? "Floor \(depth)",
            feeling: analyzeFeeling ?? (branch == 0 ? world.feelings[depth] : nil),
            alchemyPots: analyzeAlchemyPots,
            onClose: onClose
        )
    }

    var trinketShortcuts: some View {
        TrinketGlassShortcuts(world: world, enabled: !changingTrinket, size: 38, onSelect: onSelectTrinket)
    }

    /// Secrets are an eye that opens, not a checkbox: the symbol morphs and
    /// the glass takes on the accent while hidden rooms are revealed.
    var secretToggle: some View {
        let available = (map?.document.secretCount ?? 0) > 0
        return Button {
            withAnimation(reduceMotion ? nil : .snappy) { secrets.toggle() }
        } label: {
            Label("Secrets · \(map?.document.secretCount ?? 0)", systemImage: secrets ? "eye" : "eye.slash")
                .contentTransition(.symbolEffect(.replace))
                .font(.subheadline.weight(.medium))
                .foregroundStyle(secrets ? AppTheme.upgrade : Color.primary.opacity(available ? 0.85 : 0.4))
                .padding(.horizontal, 14).padding(.vertical, 9)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.tint(secrets ? AppTheme.accent.opacity(0.24) : nil).interactive(), in: .capsule)
        .disabled(!available)
        .accessibilityHint(analyzeMode ? "Switch between pulsing and always revealed secret rooms" : "Toggle secret rooms")
        .sensoryFeedback(.selection, trigger: secrets)
        .accessibilityAddTraits(secrets ? [.isSelected] : [])
    }

    var toolbar: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    Spacer(minLength: 0)
                    if !branches.isEmpty {
                        branchButton("Main", branch: 0)
                        ForEach(branches) { area in
                            branchButton(area.kind == "imp_vault" ? "Vault" : "Mine", branch: area.branch)
                                .accessibilityLabel(area.label)
                        }
                    }
                    secretToggle
                }
                .padding(.horizontal, 10).padding(.vertical, 8)
                .frame(minWidth: toolbarWidth)
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { toolbarWidth = $0 }
        .scrollClipDisabled()
        .defaultScrollAnchor(.trailing, for: .alignment)
    }

    private func branchButton(_ label: String, branch value: Int) -> some View {
        Button {
            withAnimation(AppTheme.glassSpring(reduceMotion)) { branchSelection = (profile, value) }
        } label: {
            Text(label).font(.subheadline.weight(.medium))
                .padding(.horizontal, 14).padding(.vertical, 9)
                .contentShape(.capsule)
                .glassChoice("branch-\(value)", selected: branch == value, lens: "branch", in: branchLens)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(branch == value ? [.isSelected] : [])
    }

    var stage: some View {
        ZStack {
            Color.black
            NativeLevelMap(bundle: map, request: request, secrets: secrets,
                           fadeSecrets: analyzeMode && !secrets,
                           animated: animated && scenePhase == .active, reduceMotion: reduceMotion,
                           expanded: expanded, label: analyzeTitle ?? title, navigate: navigate)
                .id(resetID)
            if let error {
                VStack(spacing: 12) {
                    Text("Couldn’t load this map.").font(.headline)
                    Text(error).font(.caption).foregroundStyle(.white.opacity(0.7))
                        .multilineTextAlignment(.center)
                    Button("Try again") { retry += 1 }.buttonStyle(.glass)
                }.foregroundStyle(.white).padding(24)
            } else if map == nil {
                VStack(spacing: 12) {
                    ProgressView().tint(.white)
                    Text("Charting \(branch == 0 ? "floor \(depth)" : "the quest level")…")
                        .font(.subheadline).foregroundStyle(.white.opacity(0.7))
                }
            }
        }
        .clipped()
        .overlay(alignment: .topTrailing) {
            if expanded, map != nil {
                HStack(spacing: 8) {
                    if analyzeMode && (map?.document.secretCount ?? 0) > 0 { secretToggle }
                    Button("Fit map", systemImage: "arrow.down.right.and.arrow.up.left") { resetID += 1 }
                        .labelStyle(.iconOnly).buttonStyle(.glass).buttonBorderShape(.circle).controlSize(.large)
                        .accessibilityHint("Reset zoom and center the map")
                }
                .padding(12)
            } else if let onExpand {
                Button("Expand map", systemImage: "arrow.up.left.and.arrow.down.right") { onExpand(branch, secrets) }
                    .labelStyle(.iconOnly)
                    .font(.subheadline.weight(.semibold))
                    .buttonStyle(.glass(.clear))
                    .buttonBorderShape(.circle)
                    .controlSize(.large)
                    .padding(10)
            }
        }
        .overlay(alignment: .bottom) {
            if expanded {
                let prevEnabled = canStepPrevious ?? (floorIndex > 0)
                let nextEnabled = canStepNext ?? (floorIndex < floors.count - 1)
                let stepperLabel = analyzeStepperTitle ?? "Floor \(depth)"
                // Clear glass lets the dungeon refract through the stepper.
                HStack(spacing: 0) {
                    Button { navigate(-1) } label: {
                        Image(systemName: "chevron.left").frame(width: 52, height: 48).contentShape(.rect)
                    }
                    .disabled(!prevEnabled).opacity(prevEnabled ? 1 : 0.3)
                    .accessibilityLabel("Previous map")
                    Menu {
                        if analyzeMode {
                            let current = mapTargets.firstIndex { $0.depth == depth && $0.branch == branch } ?? 0
                            ForEach(mapTargets.indices, id: \.self) { index in
                                Button { navigate(index - current) } label: {
                                    if index == current { Label(mapTargets[index].dialogTitle, systemImage: "checkmark") }
                                    else { Text(mapTargets[index].dialogTitle) }
                                }
                            }
                        } else {
                            ForEach(floors.indices, id: \.self) { index in
                                Button { navigate(index - floorIndex) } label: {
                                    if index == floorIndex { Label("Floor \(floors[index])", systemImage: "checkmark") }
                                    else { Text("Floor \(floors[index])") }
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 7) {
                            Text(stepperLabel).font(.subheadline.weight(.semibold)).monospacedDigit()
                            Image(systemName: "chevron.up.chevron.down").font(.caption2.bold())
                        }
                        .foregroundStyle(AppTheme.seed)
                        .frame(minWidth: 76, minHeight: 48)
                    }.accessibilityLabel("Choose map").accessibilityValue(stepperLabel)
                    Button { navigate(1) } label: {
                        Image(systemName: "chevron.right").frame(width: 52, height: 48).contentShape(.rect)
                    }
                    .disabled(!nextEnabled).opacity(nextEnabled ? 1 : 0.3)
                    .accessibilityLabel("Next map")
                }
                .font(.headline).buttonStyle(.plain)
                .foregroundStyle(.white)
                .glassEffect(.regular.tint(AppTheme.background.opacity(0.7)).interactive(), in: .capsule)
                .animation(reduceMotion ? nil : .snappy, value: stepperLabel)
                .sensoryFeedback(.selection, trigger: stepperLabel)
                .padding(12)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }
}

private struct NativeLevelMap: UIViewRepresentable {
    let bundle: LevelMapBundle?
    let request: LevelMapRequest
    let secrets: Bool
    var fadeSecrets: Bool = false
    let animated: Bool
    let reduceMotion: Bool
    let expanded: Bool
    let label: String
    let navigate: (Int) -> Void

    func makeUIView(context: Context) -> MapViewport { MapViewport() }
    func updateUIView(_ view: MapViewport, context: Context) {
        view.update(bundle: bundle, request: request, secrets: secrets,
                    fadeSecrets: fadeSecrets,
                    animated: animated, reduceMotion: reduceMotion, expanded: expanded,
                    label: label, navigate: navigate)
    }
    static func dismantleUIView(_ view: MapViewport, coordinator: ()) { view.stopAnimation() }
}
