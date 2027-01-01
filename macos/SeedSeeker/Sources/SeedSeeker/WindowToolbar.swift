import SeedSeekerKit
import SwiftUI
import UniformTypeIdentifiers

/// `square.and.arrow.up`/`down` carry more empty space above the glyph than
/// below it, so a toolbar label leaves them looking low against their capsule.
/// Lifting only the icon optically centres it without moving the title.
/// Both sides need an inset: hover highlights each button separately, so
/// padding one side alone draws the highlight hard against the other end of
/// the label. It also keeps the group's shared Liquid Glass container off the
/// outer labels.
///
/// The 6pt was tuned against "Import…"/"Export…", whose trailing dots sit on
/// the baseline and read as extra room on the right — enough to balance the
/// icon's own side bearing on the left. A title without an ellipsis ("Clear")
/// ends hard against the inset, so the same value leaves it visibly
/// left-heavy; `trailingEllipsis: false` trims the leading side by the
/// ellipsis's optical width to even the two gaps back out.
/// The two ways the toolbar copies the query being edited.
enum CopiedQuery { case link, search }

struct ToolbarActionLabelStyle: LabelStyle {
    /// Room a trailing ellipsis contributes on the right, which a title
    /// without one has to reclaim from the leading inset instead.
    private static let ellipsisAllowance: CGFloat = 2
    /// Whether this label's title ends in an ellipsis.
    var trailingEllipsis = true

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) {
            configuration.icon.offset(y: -1)
            configuration.title
        }
        .padding(.leading, trailingEllipsis ? 6 : 6 - Self.ellipsisAllowance)
        .padding(.trailing, 6)
    }
}

/// Each action group owns one native glass surface, including its menu control.
struct ToolbarActionBubble<Content: View>: ToolbarContent {
    /// The height of a row of plain label buttons. Menus report taller
    /// intrinsic heights than buttons (a split menu by several points), so
    /// sizing each bubble to its content left them at different heights;
    /// pinning the row keeps every bubble the same.
    private static var contentHeight: CGFloat { 18 }

    let content: Content

    init(@ViewBuilder content: () -> Content) { self.content = content() }

    @ToolbarContentBuilder var body: some ToolbarContent {
        if #available(macOS 26.0, *) {
            ToolbarItem(placement: .primaryAction) {
                HStack(spacing: 8) { content }
                    .buttonStyle(.plain)
                    .menuStyle(.borderlessButton)
                    .fixedSize(horizontal: true, vertical: false)
                    .frame(height: Self.contentHeight)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 8)
                    .glassEffect(.regular, in: .capsule)
            }
            .sharedBackgroundVisibility(.hidden)
        } else {
            ToolbarItemGroup { content }
        }
    }
}

/// Plain-text JSON payload handed to `fileExporter`.
struct ResultsFileDocument: FileDocument {
    static let readableContentTypes: [UTType] = [.json]
    var text: String

    init(text: String) { self.text = text }
    init(configuration: ReadConfiguration) throws {
        text = String(data: configuration.file.regularFileContents ?? Data(), encoding: .utf8) ?? ""
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: Data(text.utf8))
    }
}

// MARK: - Helpers

/// Captures the NSWindow hosting a SwiftUI view, so the result-navigation key
/// monitor can scope itself to its own window in a multi-window WindowGroup.
struct WindowAccessor: NSViewRepresentable {
    @Binding var window: NSWindow?

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async { window = view.window }
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {
        DispatchQueue.main.async { window = view.window }
    }
}
