// SPDX-License-Identifier: GPL-3.0-or-later
import SeedSeekerKit
import SwiftUI

struct ScreenshotScanDialog: View {
    let scan: ScreenshotScan
    let onAnalyze: ([String]) -> Void
    let onDismiss: () -> Void
    @State private var selected: Set<String> = []

    private var foundCodes: [String] {
        if case .found(let seeds) = scan { return seeds.map(\.code) }
        return []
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
                    ContentUnavailableView(title, systemImage: "exclamationmark.triangle",
                                           description: Text(message))
                }
            }
            .navigationTitle("Screenshot")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", action: onDismiss)
                }
                if case .found(let seeds) = scan {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Analyze") {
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
                    HStack(spacing: 12) {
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
                    }
                }
                .tint(AppTheme.accent)
            }
        }
    }
}
