// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.engine.JniBindings
import org.json.JSONObject

internal fun defaultDeviceName(): String {
    val model = runCatching { Build.MODEL?.trim() }.getOrNull()
    return if (model != null && validDeviceName(model)) model else "Android"
}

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

internal class HostDraft(
    initialHost: String = ControllerSession.DEFAULT_HOST,
    initialPort: Int = ControllerSession.DEFAULT_PORT,
) {
    var host by mutableStateOf(initialHost)
    var portText by mutableStateOf(initialPort.toString())
    val port get() = portText.trim().takeIf { it.isNotEmpty() && it.all { c -> c in '0'..'9' } }
        ?.toIntOrNull()?.takeIf { it in 1..65535 }
    val validHost get() = host.none(Char::isISOControl)
    val validPort get() = port != null
    val canHost get() = validHost && validPort
}

/** The controller belongs to the visible app, across panel closures and navigation. */
internal class ControllerSession(
    private val onDisconnect: () -> Unit = {},
    val distributesSearches: Boolean = !BuildConfig.USE_DEMO_ENGINE,
    private val now: () -> Long = System::currentTimeMillis,
    private val deviceName: () -> String = ::defaultDeviceName,
    private val command: (ByteArray) -> ByteArray = { JniBindings.cluster(it) },
) {
    // Each new ownership interval gets a distinct identity, including reconnects
    // initiated by the user to the same host. Transport retries retain it.
    @Volatile var connection: Any? = null
        private set
    var status by mutableStateOf(ControllerStatus())
        private set
    // A wildcard listener can also report a loopback origin when there is no private route.
    // Remember the actual bind choice across polls and sheet recreation.
    var loopbackOnly by mutableStateOf(false)
        private set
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

    fun host(address: String = DEFAULT_HOST, port: Int = DEFAULT_PORT) {
        if (status.active || port !in 1..65535 || address.any(Char::isISOControl)) return
        val resolved = address.trim().ifEmpty { DEFAULT_HOST }
        loopbackOnly = isLoopbackIpv4(resolved)
        request("host") {
            put("host", resolved)
            put("port", port)
            put("name", deviceName())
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
        if (!next.active || !next.hosting) loopbackOnly = false
        connection = if (next.active) connection ?: Any() else null
        if (previous.active && !next.active) onDisconnect()
        if (!next.active) previousCounts = null
        status = withPendingSettings(previousCounts?.addTo(next) ?: next)
    }

    fun disconnect() {
        connection = null
        loopbackOnly = false
        if (status.active) {
            // Stop the Android foreground job too. It may be preparing the query or
            // between native sessions at a checkpoint and would otherwise reopen locally.
            onDisconnect()
        }
        if (status.state != ControllerState.IDLE) stopNative()
        previousCounts = null
        pendingSettings.clear()
        status = ControllerStatus()
    }

    private fun stopNative() {
        repeat(2) {
            if (runCatching { command("""{"type":"disconnect"}""".encodeToByteArray()) }.isSuccess) return
        }
    }

    companion object {
        private const val PENDING_TIMEOUT_MS = 10_000L
        internal const val DEFAULT_HOST = "0.0.0.0"
        internal const val DEFAULT_PORT = 46003
    }
}
