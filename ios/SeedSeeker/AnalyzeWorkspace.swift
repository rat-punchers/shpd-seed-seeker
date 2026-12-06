// SPDX-License-Identifier: GPL-3.0-or-later
import PhotosUI
import SeedSeekerKit
import SwiftUI
import UniformTypeIdentifiers

struct AnalyzeWorkspace: View {
    @Bindable var model: AnalyzeModel
    @Environment(\.scenePhase) private var scenePhase
    @State private var photoItem: PhotosPickerItem?
    @State private var showingImporter = false
    @State private var hasPasteboardImage = UIPasteboard.general.hasImages
    @FocusState private var seedFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            inputBar
            if !model.sessions.isEmpty {
                sessionStrip
            }
            Divider().overlay(Color.white.opacity(0.08))
            if let session = model.active {
                SeedReportView(session: session)
            } else {
                emptyState
            }
        }
        .background(AppTheme.background)
        .sheet(isPresented: Binding(
            get: { model.screenshotScan != nil },
            set: { if !$0 { model.dismissScreenshot() } }
        )) {
            if let scan = model.screenshotScan {
                ScreenshotScanDialog(scan: scan, onAnalyze: model.analyzeScreenshotSeeds,
                                     onDismiss: model.dismissScreenshot)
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

    private var inputBar: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                TextField("Seed or daily date", text: $model.seedDraft)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .font(.body.monospaced())
                    .focused($seedFocused)
                    .onChange(of: model.seedDraft) { _, value in
                        model.seedDraft = SeedCode.formatInput(value)
                    }
                    .onSubmit { model.openDraft() }
                Button("Analyze") { model.openDraft() }
                    .buttonStyle(.borderedProminent)
                    .tint(AppTheme.accent)
                    .disabled(SeedCode.formatInput(model.seedDraft).isEmpty)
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
                    HStack(spacing: 6) {
                        Button {
                            model.activeID = session.id
                        } label: {
                            Text(session.title)
                                .font(.caption.monospaced().weight(.semibold))
                                .lineLimit(1)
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
                        Capsule().fill(session.id == model.active?.id
                                       ? AppTheme.accent.opacity(0.28)
                                       : AppTheme.raised)
                    )
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 8)
        }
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
