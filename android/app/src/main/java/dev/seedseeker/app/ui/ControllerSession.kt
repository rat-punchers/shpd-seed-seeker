// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.engine.JniBindings
import org.json.JSONObject

/** Panel-local draft. Never put the controller credential into a field or saved state. */
internal class HostLink {
    private var link: String? = null
    var origin by mutableStateOf<String?>(null)
        private set
    var invalid by mutableStateOf(false)
        private set

    fun paste(text: String?) {
        val value = text.orEmpty().trim()
        origin = clusterOrigin(value, "host")
        invalid = origin == null
        link = value.takeUnless { invalid }
    }

    fun take(): String? = link.also {
        link = null
        origin = null
        invalid = false
    }
}

internal class HostDraft(initialHost: String, initialPort: Int) {
    var host by mutableStateOf(initialHost)
    var portText by mutableStateOf(initialPort.toString())
    val port get() = portText.trim().takeIf { it.isNotEmpty() && it.all { c -> c in '0'..'9' } }
        ?.toIntOrNull()?.takeIf { it in 1..65535 }
    val validHost get() = host.trim().isNotEmpty()
    val validPort get() = port != null
    val canHost get() = validHost && validPort
}

/** The controller belongs to the visible app, across panel closures and navigation. */
internal class ControllerSession(
    private val onDisconnect: () -> Unit = {},
    val distributesSearches: Boolean = !BuildConfig.USE_DEMO_ENGINE,
    private val now: () -> Long = System::currentTimeMillis,
    private val command: (ByteArray) -> ByteArray = { JniBindings.cluster(it) },
) {
    // Each new ownership interval gets a distinct identity, including reconnects
    // initiated by the user to the same host. Transport retries retain it.
    @Volatile var connection: Any? = null
        private set
    var status by mutableStateOf(ControllerStatus())
        private set
    var invitationPending by mutableStateOf(false)
        private set
    private var requestedAt = 0L
    private var revoking = false
    private var previousCounts: ClusterCounts? = null
    private data class Settings(val name: String, val workers: Int, val enabled: Boolean, val requestedAt: Long) {
        fun matches(peer: ClusterPeer) = name == peer.name && workers == peer.workers && enabled == peer.enabled
    }
    private val pendingSettings = mutableMapOf<String, Settings>()

    // A successful command queues a message. Keep using the latest full set of
    // requested settings for subsequent edits until the roster catches up.
    private fun withPendingSettings(next: ControllerStatus): ControllerStatus {
        if (!next.online) pendingSettings.clear()
        if (pendingSettings.isEmpty()) return next
        val current = now()
        pendingSettings.keys.retainAll(next.peers.map { it.id }.toSet())
        return next.copy(peers = next.peers.map { peer ->
            val pending = pendingSettings[peer.id] ?: return@map peer
            if (pending.matches(peer) || current - pending.requestedAt >= PENDING_TIMEOUT_MS) {
                pendingSettings.remove(peer.id)
                peer
            } else {
                peer.copy(name = pending.name, workers = pending.workers, enabled = pending.enabled, updating = true)
            }
        })
    }

    // SearchController calls this only after draining the old session and before
    // starting its successor. Poll once more for any final reports.
    fun checkpoint(): ClusterCounts? {
        if (!status.active) return null
        poll()
        return if (status.active) ClusterCounts(status) else null
    }

    fun sessionOpened(previous: ClusterCounts?) {
        if (!status.active) return
        previousCounts = previous
        poll()
    }

    fun suggestHost(): Pair<String, Int> = runCatching {
        val json = JSONObject(command("""{"type":"suggestHost"}""".encodeToByteArray()).decodeToString())
        val host = (json.opt("host") as? String)?.trim()?.takeIf { it.isNotEmpty() } ?: DEFAULT_HOST
        val port = (json.opt("port") as? Number)?.toInt()?.takeIf { it in 1..65535 } ?: DEFAULT_PORT
        host to port
    }.getOrDefault(DEFAULT_HOST to DEFAULT_PORT)

    fun host(address: String, port: Int) {
        if (status.active) return
        val trimmed = address.trim()
        if (trimmed.isEmpty() || port !in 1..65535) return
        request("host") {
            put("host", trimmed)
            put("port", port)
        }
    }

    fun connect(host: HostLink) {
        if (status.active) return
        val link = host.take() ?: return
        request("control") { put("link", link) }
    }

    fun poll() {
        if (status.state != ControllerState.ERROR) request("controller")
    }

    fun setLocal(enabled: Boolean) {
        if (status.active) request("local") { put("enabled", enabled) }
    }

    fun invite() {
        if (!status.online || invitationPending || status.invite != null) return
        pending(revoke = false)
        request("invite")
    }

    fun revoke() {
        if (!status.online || invitationPending || status.invite == null) return
        pending(revoke = true)
        request("revoke")
    }

    private fun pending(revoke: Boolean) {
        requestedAt = now()
        revoking = revoke
        invitationPending = true
    }

    fun invitationToCopy(): String? {
        if (!status.online || invitationPending) return null
        return status.invite?.takeIf { it.expiresAt > now() }?.link
    }

    fun configure(id: String, name: String, workers: Int, enabled: Boolean? = null) {
        val peer = status.peers.find { it.id == id } ?: return
        if (!status.online || !validDeviceName(name) || workers !in 1..peer.capacity) return
        val settings = Settings(name.trim(), workers, enabled ?: peer.enabled, now())
        pendingSettings[id] = settings
        request("configure") {
            put("id", id)
            put("name", settings.name)
            put("workers", settings.workers)
            put("enabled", settings.enabled)
        }
    }

    fun forget(id: String) {
        if (status.online && status.peers.any { it.id == id }) request("forget") { put("id", id) }
    }

    private fun request(type: String, fields: JSONObject.() -> Unit = {}) {
        val request = JSONObject().put("type", type).apply(fields).toString().encodeToByteArray()
        val previous = status
        val next = runCatching { ControllerStatus.decode(command(request)) }.getOrElse {
            // A failed decode can follow a successful connection.
            if (previous.active || type == "control" || type == "host") stopNative()
            ControllerStatus(ControllerState.ERROR, error = "Could not read controller status. Reconnect to try again.")
        }
        connection = if (next.active) connection ?: Any() else null
        if (previous.active && !next.active) onDisconnect()
        val invite = next.invite?.takeIf { next.online && it.expiresAt > now() }
        val answered = if (revoking) invite == null else invite != null
        if (answered || !next.online || next.error != null || now() - requestedAt >= PENDING_TIMEOUT_MS) invitationPending = false
        if (!next.active) previousCounts = null
        status = withPendingSettings(previousCounts?.addTo(next) ?: next).copy(invite = invite)
    }

    fun disconnect() {
        connection = null
        if (status.active) {
            // Stop the Android foreground job too. It may be preparing the query or
            // between native sessions at a checkpoint and would otherwise reopen locally.
            onDisconnect()
        }
        if (status.state != ControllerState.IDLE) stopNative()
        invitationPending = false
        previousCounts = null
        pendingSettings.clear()
        status = ControllerStatus()
    }

    private fun stopNative() {
        repeat(2) {
            if (runCatching { command("""{"type":"disconnect"}""".encodeToByteArray()) }.isSuccess) return
        }
    }

    private companion object {
        const val PENDING_TIMEOUT_MS = 10_000L
        const val DEFAULT_HOST = "127.0.0.1"
        const val DEFAULT_PORT = 46003
    }
}
