// SPDX-License-Identifier: GPL-3.0-or-later
import PhotosUI
import SeedSeekerKit
import SwiftUI
import UniformTypeIdentifiers

struct AnalyzeWorkspace: View {
    @Bindable var model: AnalyzeModel
    var results: [SeedResult] = []
    var onSelectResult: ((String) -> Void)?
    @Environment(\.scenePhase) private var scenePhase
    @State private var photoItem: PhotosPickerItem?
    @State private var showingImporter = false
    @State private var hasPasteboardImage = UIPasteboard.general.hasImages
    @FocusState private var seedFocused: Bool

    private var canSubmitDraft: Bool {
        SeedCode.isScoutable(SeedCode.formatInput(model.seedDraft))
    }

    private var resultPosition: (index: Int, total: Int)? {
        guard let active = model.active, active.isResultsTab, !results.isEmpty,
              let index = ResultNavigation.position(of: active.displaySeedCode, in: results.map(\.seed))
        else { return nil }
        return (index, results.count)
    }

    var body: some View {
        VStack(spacing: 0) {
            inputBar
            if !model.sessions.isEmpty {
                sessionStrip
            }
            if let position = resultPosition {
                resultsBar(index: position.index, total: position.total)
            }
            Divider().overlay(Color.white.opacity(0.08))
            if let session = model.active {
                SeedReportView(session: session, onPersist: model.persist)
                    .simultaneousGesture(resultSwipeGesture)
            } else {
                emptyState
            }
        }
        .background(AppTheme.background)
        .dropDestination(for: Data.self) { items, _ in
            guard let data = items.first else { return false }
            if let image = UIImage(data: data) {
                model.beginScreenshot(image)
            } else {
                model.showScreenshotLoadError()
            }
            return true
        }
        .sheet(isPresented: Binding(
            get: { model.screenshotScan != nil },
            set: { if !$0 { model.dismissScreenshot() } }
        )) {
            if let scan = model.screenshotScan {
                ScreenshotScanDialog(
                    scan: scan,
                    openSeeds: model.openSeedCodes,
                    onAnalyze: model.analyzeScreenshotSeeds,
                    onDismiss: model.dismissScreenshot,
                    onPickAnother: {
                        model.dismissScreenshot()
                        showingImporter = true
                    }
                )
            }
        }
        .fileImporter(isPresented: $showingImporter, allowedContentTypes: [.png, .jpeg, .image]) { result in
            if case .success(let url) = result { openImageFile(url) }
        }
        .onChange(of: photoItem) { _, item in
            guard let item else { return }
            Task {
                if let data = try? await item.loadTransferable(type: Data.self),
                   let image = UIImage(data: data) {
                    model.beginScreenshot(image)
                } else {
                    model.showScreenshotLoadError()
                }
                photoItem = nil
            }
        }
        .onAppear { hasPasteboardImage = UIPasteboard.general.hasImages }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { hasPasteboardImage = UIPasteboard.general.hasImages }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIPasteboard.changedNotification)) { _ in
            hasPasteboardImage = UIPasteboard.general.hasImages
        }
    }

    private var resultSwipeGesture: some Gesture {
        DragGesture(minimumDistance: 32).onEnded { value in
            guard resultPosition != nil,
                  abs(value.translation.width) >= 60,
                  abs(value.translation.width) >= abs(value.translation.height) * 1.5
            else { return }
            stepResult(value.translation.width < 0 ? 1 : -1)
        }
    }

    private func stepResult(_ delta: Int) {
        guard let active = model.active,
              let next = ResultNavigation.seed(from: active.displaySeedCode, in: results.map(\.seed), offset: delta)
        else { return }
        onSelectResult?(next)
    }

    private var inputBar: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                TextField("XXX-XXX-XXX or YYYY-MM-DD", text: $model.seedDraft)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.body.monospaced())
                    .focused($seedFocused)
                    .onChange(of: model.seedDraft) { _, value in
                        model.seedDraft = SeedCode.formatInput(value)
                    }
                    .onSubmit {
                        if canSubmitDraft { model.openDraft() }
                    }
                Button("Analyze") { model.openDraft() }
                    .buttonStyle(.borderedProminent)
                    .tint(AppTheme.accent)
                    .disabled(!canSubmitDraft)
            }
            HStack(spacing: 12) {
                PhotosPicker(selection: $photoItem, matching: .images) {
                    Label("Open screenshot", systemImage: "photo.on.rectangle")
                }
                Button {
                    showingImporter = true
                } label: {
                    Label("Choose file", systemImage: "doc")
                }
                Button {
                    if let image = UIPasteboard.general.image {
                        model.beginScreenshot(image)
                    } else {
                        hasPasteboardImage = false
                        model.showScreenshotLoadError()
                    }
                } label: {
                    Label("Paste", systemImage: "doc.on.clipboard")
                }
                .disabled(!hasPasteboardImage)
            }
            .font(.caption)
            .labelStyle(.titleAndIcon)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
    }

    private var sessionStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(model.sessions) { session in
                    let isActive = session.id == model.active?.id
                    HStack(spacing: 6) {
                        Button {
                            model.select(session.id)
                        } label: {
                            HStack(spacing: 5) {
                                if session.loading {
                                    ProgressView().controlSize(.mini)
                                }
                                Text(session.title)
                                    .font(session.isResultsTab
                                          ? .caption.weight(.semibold)
                                          : .caption.monospaced().weight(.semibold))
                                    .lineLimit(1)
                            }
                        }
                        .buttonStyle(.plain)
                        Button {
                            model.close(session.id)
                        } label: {
                            Image(systemName: "xmark")
                                .font(.caption2.weight(.bold))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Close \(session.title)")
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(
                        Capsule().fill(isActive ? AppTheme.accent.opacity(0.28) : AppTheme.raised)
                    )
                    .overlay {
                        Capsule().strokeBorder(
                            isActive ? AppTheme.accent.opacity(0.6) : Color.white.opacity(0.08),
                            lineWidth: 1
                        )
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 8)
        }
    }

    private func resultsBar(index: Int, total: Int) -> some View {
        HStack(spacing: 10) {
            Button {
                stepResult(-1)
            } label: {
                Image(systemName: "chevron.left")
                    .font(.caption.weight(.semibold))
                    .frame(width: 28, height: 28)
            }
            .buttonStyle(.glass)
            .buttonBorderShape(.circle)
            .disabled(index <= 0)
            .accessibilityLabel("Previous result")

            Text("Result \(index + 1) of \(total)")
                .font(.caption.monospacedDigit().weight(.semibold))
                .foregroundStyle(.secondary)

            Button {
                stepResult(1)
            } label: {
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .frame(width: 28, height: 28)
            }
            .buttonStyle(.glass)
            .buttonBorderShape(.circle)
            .disabled(index >= total - 1)
            .accessibilityLabel("Next result")

            Spacer()
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }

    private var emptyState: some View {
        ContentUnavailableView {
            Label("Analyze a seed", systemImage: "square.stack.3d.up")
        } description: {
            Text("Enter a seed code or open a game screenshot of the hero stats window.")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func openImageFile(_ url: URL) {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url), let image = UIImage(data: data) else {
            model.showScreenshotLoadError()
            return
        }
        model.beginScreenshot(image)
    }
}
