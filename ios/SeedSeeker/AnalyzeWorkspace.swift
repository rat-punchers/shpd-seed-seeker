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
    @State private var showingPhotoPicker = false
    @State private var hasPasteboardImage = UIPasteboard.general.hasImages
    @State private var headerHidden = false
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
            if !headerHidden {
                VStack(spacing: 0) {
                    inputBar
                    if let position = resultPosition {
                        resultsBar(index: position.index, total: position.total)
                    }
                }
                .transition(.move(edge: .top).combined(with: .opacity))
            }
            Divider().overlay(Color.white.opacity(0.08))
            if let session = model.active {
                SeedReportView(session: session, onPersist: model.persist, onHeaderHiddenChange: setHeaderHidden)
                    .simultaneousGesture(resultSwipeGesture)
            } else {
                emptyState
            }
        }
        .background(AppTheme.background)
        .toolbarVisibility(headerHidden ? .hidden : .visible, for: .navigationBar)
        .navigationTitle(model.active?.title ?? "Analyze")
        .toolbarTitleMenu { AnalyzeSessionMenu(model: model) }
        .onChange(of: model.activeID) { _, _ in setHeaderHidden(false) }
        .onChange(of: seedFocused) { _, focused in if focused { setHeaderHidden(false) } }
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
        .photosPicker(isPresented: $showingPhotoPicker, selection: $photoItem, matching: .images)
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
        HStack(spacing: 8) {
            HStack(spacing: 4) {
                TextField("Seed or date", text: $model.seedDraft)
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
                screenshotMenu
            }
            .padding(.leading, 14)
            .padding(.trailing, 4)
            .frame(height: Self.inputHeight)
            .glassEffect(.regular, in: .capsule)
            Button {
                model.openDraft()
            } label: {
                Text("Analyze")
                    .font(.body.weight(.semibold))
                    .padding(.horizontal, 6)
                    .frame(height: Self.inputHeight - 14)
            }
            .buttonStyle(.glassProminent)
            .tint(AppTheme.accent)
            .disabled(!canSubmitDraft)
        }
        .padding(.horizontal, 16)
        .padding(.top, 2)
        .padding(.bottom, 10)
    }

    private static let inputHeight: CGFloat = 44

    /// One menu for reading a seed from a hero-stats screenshot.
    private var screenshotMenu: some View {
        Menu {
            Section("Read a seed from a screenshot") {
                Button("Photo Library", systemImage: "photo.on.rectangle") {
                    showingPhotoPicker = true
                }
                Button("Files", systemImage: "folder") {
                    showingImporter = true
                }
                Button("Paste Image", systemImage: "doc.on.clipboard") {
                    if let image = UIPasteboard.general.image {
                        model.beginScreenshot(image)
                    } else {
                        hasPasteboardImage = false
                        model.showScreenshotLoadError()
                    }
                }
                .disabled(!hasPasteboardImage)
            }
        } label: {
            Image(systemName: "text.viewfinder")
                .font(.body.weight(.medium))
                .foregroundStyle(AppTheme.accent)
                .frame(width: 36, height: 36)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Open screenshot")
    }

    /// Scrolling the report down tucks the navigation bar and seed input
    /// away so the floor rail sits at the top; scrolling up brings them back.
    private func setHeaderHidden(_ hidden: Bool) {
        let hidden = hidden && model.active != nil
        guard hidden != headerHidden else { return }
        withAnimation(.snappy(duration: 0.25)) { headerHidden = hidden }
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
