// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct ScreenshotScanDialog: View {
    let scan: ScreenshotScan
    var openSeeds: Set<String> = []
    let onAnalyze: ([String]) -> Void
    let onDismiss: () -> Void
    var onPickAnother: (() -> Void)?
    @State private var selected: Set<String> = []

    private var foundCodes: [String] {
        if case .found(let seeds) = scan { return seeds.map(\.code) }
        return []
    }

    private var navigationTitle: String {
        switch scan {
        case .reading: "Reading screenshot"
        case .error: "Screenshot"
        case .found(let seeds):
            seeds.count == 1 ? "Seed found" : "\(seeds.count) seeds found"
        }
    }

    private var analyzeButtonTitle: String {
        selected.count <= 1 ? "Analyze seed" : "Analyze \(selected.count) seeds"
    }

    var body: some View {
        NavigationStack {
            Group {
                switch scan {
                case .reading:
                    ProgressView("Reading screenshot")
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                case .found(let seeds):
                    foundList(seeds)
                case .error(let title, let message):
                    ContentUnavailableView {
                        Label(title, systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(message)
                    } actions: {
                        if let onPickAnother {
                            Button("Try another screenshot", action: onPickAnother)
                                .buttonStyle(.borderedProminent)
                        }
                    }
                }
            }
            .navigationTitle(navigationTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", action: onDismiss)
                }
                if case .found(let seeds) = scan {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(analyzeButtonTitle) {
                            let codes = seeds.map(\.code).filter(selected.contains)
                            onAnalyze(codes)
                        }
                        .disabled(selected.isEmpty)
                    }
                }
            }
            .onChange(of: foundCodes, initial: true) { _, codes in
                selected = Set(codes)
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func foundList(_ seeds: [RecognizedSeed]) -> some View {
        List {
            Section {
                Text("Check each code against the screenshot, then choose which to analyze.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            ForEach(seeds) { seed in
                Toggle(isOn: Binding(
                    get: { selected.contains(seed.code) },
                    set: { on in
                        if on { selected.insert(seed.code) } else { selected.remove(seed.code) }
                    }
                )) {
                    HStack(spacing: 10) {
                        if let crop = seed.cropImage {
                            Image(uiImage: crop)
                                .interpolation(.none)
                                .resizable()
                                .scaledToFit()
                                .frame(height: 28)
                                .padding(4)
                                .background(Color.black.opacity(0.35))
                                .clipShape(RoundedRectangle(cornerRadius: 4))
                        }
                        Text(seed.code)
                            .font(.body.monospaced().weight(.semibold))
                        if openSeeds.contains(seed.code) {
                            Text("Open")
                                .font(.caption2.weight(.semibold))
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(Capsule().fill(AppTheme.raised))
                        }
                    }
                }
                .tint(AppTheme.accent)
            }
        }
    }
}
