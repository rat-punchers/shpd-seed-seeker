// SPDX-License-Identifier: GPL-3.0-or-later
#if os(iOS)
import SwiftUI

/// Only the sanitized origin is ever displayed. The token lives in this
/// transient value until explicit consent, dismissal, or loss of foreground.
struct HelperInvitation: Identifiable {
    let id = UUID()
    let link: ClusterLink
    var title: String?
    static let invalidMessage = "Use a valid Seed Seeker helper link or a private network address."

    static func parse(_ raw: String, allowHTTPSOrigin: Bool = false) -> Self? {
        if let link = ClusterLink.parseJoin(raw) { return Self(link: link) }
        guard allowHTTPSOrigin,
              let origin = ClusterLink.sanitizedOrigin(raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              origin.hasPrefix("https://"), let link = ClusterLink.parseJoin(origin + "/join")
        else { return nil }
        return Self(link: link)
    }

    var caution: String? {
        if link.origin.hasPrefix("http://") {
            return "Unencrypted HTTP connection. Only continue on a private network you trust."
        }
        if link.origin != CommunityLobby.defaultOrigin {
            return "Third-party host. Only continue if you trust this address."
        }
        return nil
    }

    @MainActor
    func join(_ session: ClusterSession, workers: Int, community: Bool) {
        let helper = session.helper
        guard session.canChangeRole, !session.hasFinders, helper.validName,
              (1...helper.maxWorkers).contains(workers) else { return }
        if community { helper.communityWorkers = workers }
        helper.capacity = workers
        helper.activeTitle = title
        session.joinHelper(link: link.value)
    }
}

extension ClusterHelper {
    var communityLimit: Int {
        get {
            let suggested = max(1, ProcessInfo.processInfo.activeProcessorCount / 2)
            return min(maxWorkers, max(1, communityWorkers ?? suggested))
        }
        set {
            let value = min(maxWorkers, max(1, newValue))
            communityWorkers = value
            capacity = value
        }
    }
}

struct JoinReview: View {
    let session: ClusterSession
    let invite: HelperInvitation
    let community: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    private var helper: ClusterHelper { session.helper }
    private var workers: Binding<Int> {
        community ? Bindable(helper).communityLimit : Bindable(helper).capacity
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    NetworkBanner(art: "Lighthouse", title: "Ready to help?", caption: "Review this connection", color: NetworkInk.mint)
                    VStack(spacing: 16) {
                        NetworkPanel {
                            NetworkHeading(invite.title ?? "Controller", "network")
                            Text(verbatim: invite.link.origin)
                                .font(.callout.monospaced()).privacySensitive()
                            if let caution = invite.caution { NetworkNote(caution, warning: true) }
                            NetworkNote("The host sees your IP address and device name, sends the search query and receives your matches.", "lock.shield")
                        }
                        DeviceSettings(helper: helper, workers: workers)
                        if !session.canChangeRole || session.hasFinders {
                            NetworkNote("Finish your current session before helping.", warning: true)
                        }
                    }.padding(.horizontal, 18)
                }
                .frame(maxWidth: 580)
                .frame(maxWidth: .infinity)
            }
            .scrollDismissesKeyboard(.interactively)
            .background(NetworkInk.night)
            .safeAreaInset(edge: .bottom) {
                NetworkAction("Join as a helper", "hand.raised.fill", color: NetworkInk.mint) {
                    guard phase == .active else { return }
                    invite.join(session, workers: workers.wrappedValue, community: community)
                    dismiss()
                }
                .disabled(!helper.validName || !session.canChangeRole || session.hasFinders)
                .padding(18).background(NetworkInk.night)
            }
            .navigationTitle("Confirm host").navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .presentationBackground(NetworkInk.night)
        .onChange(of: phase) { _, value in if value != .active { dismiss() } }
    }
}
#endif
