// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
import SwiftUI

extension ClusterControllerStatus {
    var helperGuidance: String {
        // An all-interfaces bind can still report a loopback origin when offline.
        guard let origin = ClusterLink.sanitizedOrigin(origin),
              let host = URLComponents(string: origin)?.host, ClusterLink.isLocalHttpIPv4(host) else {
            return "Keep your controller link private."
        }
        if host.hasPrefix("127.") {
            return "This address works only on this Mac. Other devices need a LAN or tailnet address."
        }
        return hosting
            ? "Trusted helpers can find this Mac under Environments → Help."
            : "Share only the host address with trusted helpers. Keep your controller link private."
    }
}

struct MacController: View {
    let session: ClusterSession
    let status: ClusterControllerStatus
    @State private var confirm = false
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                NetworkHeading(status.title, status.hosting ? "antenna.radiowaves.left.and.right" : "network")
                if !session.online { ProgressView().controlSize(.small) }
                Spacer()
                Button(status.hosting ? "Stop Hosting" : "Disconnect", role: .destructive) {
                    session.refresh()
                    if session.controlsSearch { confirm = true } else { session.disconnect() }
                }
                .tint(.red)
                .confirmationDialog("Cancel the distributed search?", isPresented: $confirm, titleVisibility: .visible) {
                    Button(status.hosting ? "Stop hosting and cancel search" : "Disconnect and cancel search",
                           role: .destructive, action: session.disconnect)
                } message: { Text("This stops all workers on the current search.") }
            }
            if let origin = session.origin {
                HStack {
                    Text(verbatim: origin).font(.body.monospacedDigit()).textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    Button(copied ? "Copied" : "Copy Address", systemImage: copied ? "checkmark" : "doc.on.doc") {
                        NSPasteboard.general.clearContents()
                        copied = NSPasteboard.general.setString(origin, forType: .string)
                    }
                    .task(id: copied) {
                        guard copied else { return }
                        do { try await Task.sleep(for: .seconds(2)) } catch { return }
                        copied = false
                    }
                }
            }
            if status.waiting { NetworkNotice("Enable this Mac or a helper to continue.") }
            if let error = session.error { NetworkNotice(error) }
            if status.state != .connecting {
                SessionTotals(rate: status.liveRate, tested: status.tested, matches: status.matches)
                if !status.searching {
                    Text("Start a search in the Finder tab.")
                        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        if status.state != .connecting {
            Divider()
            VStack(alignment: .leading, spacing: 9) {
                HStack {
                    NetworkHeading("This Mac", "desktopcomputer")
                    Spacer()
                    Toggle("Scan locally", isOn: Binding(get: { status.local }, set: { value in session.setLocal(value) }))
                        .toggleStyle(.switch).controlSize(.small)
                }
                DeviceMetrics(rate: status.localRate, tested: status.localTested, matches: status.localMatches)
            }
            Divider()
            HStack {
                NetworkHeading("Helpers", "person.2")
                Spacer()
                Text("\(status.onlineHelperCount) online  ·  \(status.peers.count) total")
                    .foregroundStyle(.secondary).monospacedDigit()
            }
            if status.peers.isEmpty {
                Text(status.helperGuidance)
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            } else {
                ForEach(status.peers) { peer in
                    if peer.id != status.peers.first?.id { Divider() }
                    ClusterPeerSection(session: session, peer: peer)
                }
            }
        }
    }
}

struct MacHelping: View {
    let helper: ClusterHelper
    let status: ClusterStatus

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                NetworkHeading(status.state.title, "waveform")
                if [.connecting, .reconnecting].contains(status.state) {
                    ProgressView().controlSize(.small)
                }
                Spacer()
                Button("Stop Helping", systemImage: "stop.fill", role: .destructive, action: helper.stop).tint(.red)
            }
            if let title = helper.activeTitle { Text(verbatim: title).font(.body.weight(.medium)) }
            SessionTotals(rate: status.rate, tested: status.tested, matches: status.matches)
            if let error = helper.error { NetworkNotice(error) }
        }
        Divider()
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                NetworkHeading(status.name, "desktopcomputer")
                Spacer()
                if let host = helper.host {
                    Text(verbatim: host).font(.callout.monospacedDigit()).textSelection(.enabled)
                        .foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle)
                        .accessibilityLabel("Host \(host)")
                }
            }
            HStack {
                Text("\(status.active) of \(status.workers) workers active")
                Spacer()
                Text("Limit \(status.capacity)").foregroundStyle(.secondary)
            }.monospacedDigit()
            ProgressView(value: Double(status.active), total: Double(max(status.workers, 1)))
                .accessibilityLabel("Active workers")
            Text("Stop helping to change the worker limit or switch searches.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

struct DeviceMetrics: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 13) {
                metric(rate.formatted(.number.precision(.fractionLength(0...1))), "seeds/s")
                metric(tested.formatted(), "tested")
                metric(matches.formatted(), matches == 1 ? "match" : "matches", .seedAccent)
            }
            ClusterMetrics(rate: rate, tested: tested, matches: matches)
        }
    }

    private func metric(_ value: String, _ title: String, _ color: Color = .primary) -> some View {
        HStack(spacing: 4) {
            Text(value).fontWeight(.medium).foregroundStyle(color)
            Text(title).foregroundStyle(.secondary)
        }
        .font(.callout.monospacedDigit()).fixedSize()
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

private struct SessionTotals: View {
    let rate: Double
    let tested, matches: UInt64

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 6) {
                number("Seeds/s", rate.formatted(.number.precision(.fractionLength(0...1))), .seedAccent)
                Divider()
                number("Tested", tested.formatted(), .primary)
                Divider()
                number("Matches", matches.formatted(), .seedAccent)
            }
            ClusterMetrics(rate: rate, tested: tested, matches: matches)
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(.vertical, 3)
    }

    private func number(_ title: String, _ value: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.callout).foregroundStyle(.secondary)
            Text(value).font(.system(size: 14, weight: .medium).monospacedDigit()).foregroundStyle(color)
        }
        .fixedSize().frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}
#endif
