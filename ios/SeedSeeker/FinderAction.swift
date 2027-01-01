// SPDX-License-Identifier: GPL-3.0-or-later
import SwiftUI
import SeedSeekerKit
import UIKit

struct FinderAction: View {
    let model: AppModel
    let boardInteraction: RequirementBoardInteraction
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Namespace private var searchGlass
    private var controller: SearchController { model.controller }
    private var canSearch: Bool { controller.canStart && model.canSearch }

    /// Search grows into the live progress lens and the stop control buds off
    /// its trailing edge. A lifted chip turns the same glass into the drop target.
    var body: some View {
        GlassEffectContainer(spacing: 14) {
            HStack(spacing: 10) {
                if boardInteraction.isDragging {
                    RequirementsRemoveTarget(interaction: boardInteraction)
                        .glassEffectID("action", in: searchGlass)
                        .glassEffectTransition(.matchedGeometry)
                } else if controller.isRunning {
                    progressLens
                        .glassEffectID("action", in: searchGlass)
                        .glassEffectTransition(.matchedGeometry)
                    Button { model.backgroundSearch.stop() } label: {
                        Image(systemName: "stop.fill")
                            .font(.system(size: 18, weight: .semibold))
                            .foregroundStyle(.red)
                            .frame(width: 54, height: 54)
                            .contentShape(.circle)
                            .glassEffect(.regular.tint(.red.opacity(0.08)).interactive(), in: .circle)
                            .glassEffectID("stop", in: searchGlass)
                            .glassEffectTransition(.matchedGeometry)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Cancel")
                } else {
                    Button {
                        withAnimation(reduceMotion ? nil : .snappy(duration: 0.32)) { model.search() }
                    } label: {
                        Label("Search seeds", systemImage: "magnifyingglass")
                            .font(.headline)
                            .foregroundStyle(AppTheme.background)
                            .frame(maxWidth: .infinity, minHeight: 56)
                            .contentShape(Capsule())
                            .glassEffect(.regular.tint(AppTheme.accent).interactive(), in: .capsule)
                            .glassEffectID("action", in: searchGlass)
                            .glassEffectTransition(.matchedGeometry)
                    }
                    .buttonStyle(.plain)
                    .disabled(!canSearch)
                    .opacity(canSearch ? 1 : 0.45)
                }
            }
            .frame(maxWidth: 540)
            .animation(reduceMotion ? nil : .spring(response: 0.46, dampingFraction: 0.8), value: controller.isRunning)
            .animation(reduceMotion ? nil : .spring(response: 0.38, dampingFraction: 0.76), value: boardInteraction.isDragging)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 20).padding(.vertical, 10)
        .background {
            LinearGradient(stops: [
                .init(color: .clear, location: 0),
                .init(color: AppTheme.background, location: 0.36),
                .init(color: AppTheme.background, location: 1)
            ], startPoint: .top, endPoint: .bottom)
            .ignoresSafeArea(edges: .bottom)
            .allowsHitTesting(false)
        }
    }

    /// Each find lands in the count with a small pulse while light sweeps
    /// through the glass for as long as the engine is working.
    private var progressLens: some View {
        HStack(spacing: 12) {
            ZStack {
                if controller.isPreparing {
                    ProgressView().controlSize(.small).tint(AppTheme.seed)
                } else {
                    Text(compactCount(Int64(controller.foundCount)))
                        .font(.subheadline.weight(.bold))
                        .foregroundStyle(AppTheme.seed)
                        .contentTransition(.numericText(value: Double(controller.foundCount)))
                        .lineLimit(1).minimumScaleFactor(0.6)
                }
            }
            .padding(.horizontal, 6)
            .frame(minWidth: 36, minHeight: 36)
            .background(AppTheme.seed.opacity(0.13), in: .capsule)
            .keyframeAnimator(initialValue: 1.0, trigger: reduceMotion ? 0 : controller.foundCount) { view, scale in
                view.scaleEffect(scale)
            } keyframes: { _ in
                SpringKeyframe(1.2, duration: 0.12, spring: .snappy)
                SpringKeyframe(1, duration: 0.35, spring: .bouncy)
            }
            .accessibilityLabel("\(controller.foundCount) found")
            VStack(alignment: .leading, spacing: 3) {
                Text(progressText).font(.caption.weight(.semibold))
                EstimateLine(text: estimateText, shortText: shortEstimateText,
                             gpu: controller.showsGpuTag ? controller.gpuInfo : nil)
            }
            .monospacedDigit()
            .lineLimit(dynamicTypeSize.isAccessibilitySize ? nil : 1).minimumScaleFactor(0.8)
            .fixedSize(horizontal: false, vertical: dynamicTypeSize.isAccessibilitySize)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.leading, 9).padding(.trailing, 16).padding(.vertical, 8)
        .frame(minHeight: 54)
        .background { GlassSheen(shape: Capsule()) }
        .glassEffect(.regular.tint(AppTheme.accent.opacity(0.1)), in: .capsule)
        .animation(reduceMotion ? nil : .snappy, value: controller.foundCount)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: controller.showsGpuTag)
        .accessibilityElement(children: .combine)
    }

    private var estimateText: String {
        if let progress = controller.refineProgress { return "\(progress.checked) of \(progress.total) checked" }
        guard controller.matchProbability != nil, controller.seedsPerSecond > 0 else { return "p estimating… · est —" }
        return "p \(controller.probabilityLabel) · \(shortEstimateText)"
    }

    private var shortEstimateText: String {
        guard controller.matchProbability != nil, controller.seedsPerSecond > 0 else { return "est —" }
        return "est \(NumberFormat.estimateDuration(controller.timeToSeed))"
    }

    private var progressText: String {
        if controller.isPreparing { return "Preparing search…" }
        if controller.refineProgress != nil { return "Checking saved seeds · \(NumberFormat.duration(controller.elapsed))" }
        return "\(NumberFormat.seedRate(controller.seedsPerSecond)) seeds/s · \(NumberFormat.duration(controller.elapsed)) · \(compactCount(controller.scannedSeeds)) scanned"
    }
}

func compactCount(_ value: Int64) -> String {
    for (scale, format, suffix): (Double, String, String) in [
        (1e12, "%.2f", "T"), (1e9, "%.2f", "B"), (1e6, "%.1f", "M"), (1e3, "%.1f", "K")
    ] where Double(value) >= scale {
        return String(format: format, Double(value) / scale) + suffix
    }
    return String(value)
}
