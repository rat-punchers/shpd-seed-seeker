// SPDX-License-Identifier: GPL-3.0-or-later
import UIKit
import UniformTypeIdentifiers

/// Accepts a shared image, parks it in the screenshot inbox, and opens Analyze.
final class ShareViewController: UIViewController {
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        Task { await handOff() }
    }

    private func handOff() async {
        defer { extensionContext?.completeRequest(returningItems: nil) }
        guard let item = extensionContext?.inputItems.first as? NSExtensionItem,
              let provider = item.attachments?.first(where: {
                  $0.hasItemConformingToTypeIdentifier(UTType.image.identifier)
              })
        else { return }

        let loaded = try? await provider.loadItem(forTypeIdentifier: UTType.image.identifier)
        let image: UIImage?
        if let imageValue = loaded as? UIImage {
            image = imageValue
        } else if let url = loaded as? URL, let data = try? Data(contentsOf: url) {
            image = UIImage(data: data)
        } else if let data = loaded as? Data {
            image = UIImage(data: data)
        } else {
            image = nil
        }
        guard let image, let data = image.pngData() else { return }
        // App Group when signed; pasteboard always as a sideload-safe fallback.
        try? ScreenshotInbox.save(imageData: data)
        UIPasteboard.general.image = image
        await openHost()
    }

    @MainActor
    private func openHost() async {
        guard let url = URL(string: "seedseeker://analyze-screenshot") else { return }
        var responder: UIResponder? = self
        while let current = responder {
            if let application = current as? UIApplication {
                await application.open(url)
                return
            }
            // Share extensions use the responder chain openURL selector.
            let selector = sel_registerName("openURL:")
            if current.responds(to: selector) {
                _ = current.perform(selector, with: url)
                return
            }
            responder = current.next
        }
await extensionContext?.open(url)
    }
}

/// Duplicated inbox helpers so the appex does not link SeedSeekerKit / Rust.
private enum ScreenshotInbox {
    static let appGroupID = "group.dev.seedseeker.ios"
    static let pendingName = "pending-screenshot.png"

    static var directory: URL {
        if let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroupID) {
            return group
        }
        return FileManager.default.temporaryDirectory
    }

    static func save(imageData: Data) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try imageData.write(to: directory.appendingPathComponent(pendingName), options: .atomic)
    }
}
