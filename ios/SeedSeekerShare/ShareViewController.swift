// SPDX-License-Identifier: GPL-3.0-or-later
import UIKit
import UniformTypeIdentifiers

/// Shows progress while Photos supplies the original, including iCloud downloads.
/// A second appearance during a handoff must not enqueue the same image again.
final class ShareViewController: UIViewController {
    private let indicator = UIActivityIndicatorView(style: .medium)
    private let symbol = UIImageView()
    private let heading = UILabel()
    private let detail = UILabel()
    private let action = UIButton(configuration: .filled())
    private let close = UIButton(configuration: .plain())
    private var started = false
    private var finished = false
    private var pendingImage: Data?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        // Extensions run in a separate process without the host app’s tint.
        let accent = UIColor { traits in
            traits.userInterfaceStyle == .dark
                ? UIColor(red: 0x98 / 255, green: 0xED / 255, blue: 0xA2 / 255, alpha: 1)
                : UIColor(red: 0x12 / 255, green: 0x53 / 255, blue: 0x31 / 255, alpha: 1)
        }
        view.tintColor = accent
        indicator.color = accent
        action.configuration?.baseBackgroundColor = accent
        action.configuration?.baseForegroundColor = UIColor { traits in
            traits.userInterfaceStyle == .dark
                ? UIColor(red: 0x10 / 255, green: 0x29 / 255, blue: 0x18 / 255, alpha: 1)
                : UIColor(red: 0xF3 / 255, green: 0xFF / 255, blue: 0xED / 255, alpha: 1)
        }
        let scroll = UIScrollView()
        let stack = UIStackView(arrangedSubviews: [indicator, symbol, heading, detail, action, close])
        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 14
        stack.isLayoutMarginsRelativeArrangement = true
        stack.directionalLayoutMargins = .init(top: 30, leading: 24, bottom: 20, trailing: 24)
        stack.setCustomSpacing(22, after: detail)
        symbol.preferredSymbolConfiguration = .init(textStyle: .largeTitle)
        symbol.isAccessibilityElement = false
        heading.font = .preferredFont(forTextStyle: .title2)
        detail.font = .preferredFont(forTextStyle: .body)
        detail.textColor = .secondaryLabel
        for label in [heading, detail] {
            label.textAlignment = .center
            label.adjustsFontForContentSizeCategory = true
            label.numberOfLines = 0
        }
        heading.accessibilityTraits.insert(.header)
        action.configuration?.cornerStyle = .capsule
        action.configuration?.buttonSize = .large
        action.addTarget(self, action: #selector(copyAndOpen), for: .touchUpInside)
        close.addTarget(self, action: #selector(finish), for: .touchUpInside)
        action.isHidden = true
        symbol.isHidden = true
        scroll.translatesAutoresizingMaskIntoConstraints = false
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(scroll)
        scroll.addSubview(stack)
        let bounds = view.safeAreaLayoutGuide
        let content = scroll.contentLayoutGuide
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: bounds.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: bounds.bottomAnchor),
            scroll.centerXAnchor.constraint(equalTo: bounds.centerXAnchor),
            scroll.widthAnchor.constraint(lessThanOrEqualToConstant: 480),
            scroll.widthAnchor.constraint(lessThanOrEqualTo: bounds.widthAnchor),
            stack.topAnchor.constraint(equalTo: content.topAnchor),
            stack.bottomAnchor.constraint(equalTo: content.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            stack.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
            close.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
        let width = scroll.widthAnchor.constraint(equalTo: bounds.widthAnchor)
        width.priority = .defaultHigh
        width.isActive = true
        close.configuration?.title = "Cancel"
        heading.text = "Preparing screenshot"
        detail.text = "Reading the dungeon seed on this device."
        indicator.startAnimating()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard !started else { return }
        started = true
        Task { await handOff() }
    }

    private func handOff() async {
        let provider = (extensionContext?.inputItems as? [NSExtensionItem])?
            .flatMap { $0.attachments ?? [] }
            .first { $0.hasItemConformingToTypeIdentifier(UTType.image.identifier) }
        guard let provider, let image = await load(provider), let data = image.pngData() else {
            show("Couldn’t read this image", "Try sharing the original screenshot from Photos, or choose it in Analyze.",
                 icon: "photo.badge.exclamationmark")
            return
        }
        guard !finished else { return }
        if let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group.dev.seedseeker.ios") {
            do {
                try data.write(to: group.appendingPathComponent("pending-screenshot.png"), options: .atomic)
                // An earlier Shortcuts request may have opted into immediate analysis.
                try? FileManager.default.removeItem(at: group.appendingPathComponent("pending-screenshot-auto.flag"))
                await openHost(inbox: true)
                return
            } catch {
                // A sideload may not have access to the shared container.
            }
        }
        pendingImage = data
        show("Copy this screenshot?", "Seed Seeker needs the clipboard to receive this image. This replaces what you copied. The clipboard copy expires after two minutes and stays on this device.",
             icon: "doc.on.clipboard")
        action.configuration?.title = "Copy and open Seed Seeker"
        action.isHidden = false
        close.configuration?.title = "Cancel"
    }

    private func load(_ provider: NSItemProvider) async -> UIImage? {
        let item = try? await provider.loadItem(forTypeIdentifier: UTType.image.identifier)
        if let image = item as? UIImage { return image }
        if let url = item as? URL, url.isFileURL, let data = try? Data(contentsOf: url) { return UIImage(data: data) }
        if let data = item as? Data { return UIImage(data: data) }
        return nil
    }

    @objc private func copyAndOpen() {
        guard let data = pendingImage, !finished else { return }
        pendingImage = nil
        UIPasteboard.general.setItems([[UTType.png.identifier: data]], options: [
            .localOnly: true, .expirationDate: Date().addingTimeInterval(120),
        ])
        Task { await openHost(inbox: false) }
    }

    private func openHost(inbox: Bool) async {
        guard !finished else { return }
        action.isHidden = true
        close.isHidden = true
        symbol.isHidden = true
        indicator.startAnimating()
        heading.text = "Opening Seed Seeker"
        detail.text = nil
        let link = "seedseeker://analyze-screenshot" + (inbox ? "?source=inbox" : "")
        if let url = URL(string: link), await launch(url) {
            finish()
        } else {
            let instructions = inbox
                ? "Open Seed Seeker to review the screenshot you shared."
                : "Within two minutes, open Analyze in Seed Seeker and choose Paste Image from the screenshot menu."
            show(inbox ? "Screenshot saved" : "Screenshot copied", instructions, icon: "checkmark.circle.fill")
        }
    }

    private func launch(_ url: URL) async -> Bool {
        var responder: UIResponder? = self
        while let current = responder {
            if let application = current as? UIApplication { return await application.open(url) }
            responder = current.next
        }
        return await extensionContext?.open(url) ?? false
    }

    private func show(_ title: String, _ message: String, icon: String) {
        guard !finished else { return }
        indicator.stopAnimating()
        symbol.image = UIImage(systemName: icon)
        symbol.isHidden = false
        heading.text = title
        detail.text = message
        close.configuration?.title = "Done"
        close.isHidden = false
        UIAccessibility.post(notification: .screenChanged, argument: heading)
    }

    @objc private func finish() {
        guard !finished else { return }
        finished = true
        pendingImage = nil
        extensionContext?.completeRequest(returningItems: nil)
    }
}
