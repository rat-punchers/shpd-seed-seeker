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
                    VStack {
                        KeepTitle(title: "Reading…", subtitle: "Looking for seed codes", artwork: "Lighthouse")
                        ProgressView("Analyzing on this device")
                    }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                case .found(let seeds):
                    foundList(seeds)
                case .error(let title, let message, let preview):
                    errorView(title: title, message: message, preview: preview)
                }
            }
            .background(AppTheme.background)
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
        .presentationBackground(AppTheme.background)
        .presentationDetents([.medium, .large])
    }

    private func foundList(_ seeds: [RecognizedSeed]) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Check each code against the screenshot before analyzing it.")
                    .font(.subheadline).foregroundStyle(.secondary)
                if seeds.count > 1 {
                    HStack {
                        Text("\(selected.count) of \(seeds.count) selected").font(.subheadline.bold())
                        Spacer()
                        Button(selected.count == seeds.count ? "Deselect all" : "Select all") {
                            selected = selected.count == seeds.count ? [] : Set(foundCodes)
                        }.frame(minHeight: 44)
                    }
                }
                ForEach(seeds) { seed in
                    let chosen = selected.contains(seed.code)
                    Button {
                        if chosen { selected.remove(seed.code) } else { selected.insert(seed.code) }
                    } label: {
                        HStack(spacing: 12) {
                            Image(systemName: chosen ? "checkmark.circle.fill" : "circle")
                                .font(.title2).foregroundStyle(chosen ? AppTheme.teal : .secondary)
                            VStack(alignment: .leading, spacing: 8) {
                                if let crop = seed.cropImage {
                                    Image(uiImage: crop).interpolation(.none).resizable().scaledToFit()
                                        .frame(maxWidth: 190, maxHeight: 42, alignment: .leading).accessibilityHidden(true)
                                }
                                Text(seed.code).font(.headline.monospaced()).foregroundStyle(AppTheme.seed)
                                if openSeeds.contains(seed.code) {
                                    Text("Already open").font(.caption.bold()).foregroundStyle(.secondary)
                                }
                            }
                        }
                        .fieldPanel().overlay { RoundedRectangle(cornerRadius: 20)
                            .strokeBorder(chosen ? AppTheme.teal.opacity(0.55) : .clear) }
                    }
                    .buttonStyle(.plain).accessibilityAddTraits(chosen ? .isSelected : [])
                }
            }.padding(18)
        }
    }

    @ViewBuilder
    private func errorView(title: String, message: String, preview: UIImage?) -> some View {
        if let preview {
            ScrollView {
                VStack(spacing: 16) {
                    Image(uiImage: preview)
                        .resizable()
                        .scaledToFit()
                        .frame(maxHeight: 220)
                        .clipShape(RoundedRectangle(cornerRadius: 10))
                        .overlay {
                            RoundedRectangle(cornerRadius: 10)
                                .strokeBorder(Color.white.opacity(0.14), lineWidth: 1)
                        }
                        .accessibilityLabel("Captured screenshot preview")
                    VStack(spacing: 6) {
                        Label(title, systemImage: "exclamationmark.triangle")
                            .font(.headline)
                        Text(message)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    if let onPickAnother {
                        Button("Try another screenshot", action: onPickAnother)
                            .buttonStyle(.bordered).controlSize(.large)
                    }
                }
                .padding(20)
                .frame(maxWidth: .infinity)
            }
        } else {
            ScrollView {
                KeepTitle(title: title, subtitle: "Screenshot reader", artwork: "Lighthouse")
                Text(message).font(.subheadline).foregroundStyle(.secondary).padding()
                if let onPickAnother {
                    Button("Try another screenshot", action: onPickAnother)
                        .buttonStyle(.bordered).controlSize(.large)
                }
            }
        }
    }
}
