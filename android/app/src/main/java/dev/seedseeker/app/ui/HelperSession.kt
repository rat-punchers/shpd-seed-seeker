// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.engine.JniBindings
import dev.seedseeker.app.engine.SearchWorkers
import org.json.JSONObject

internal enum class HelperState { IDLE, CONNECTING, READY, SEARCHING, DISABLED, RECONNECTING, ERROR }

internal data class HelperStatus(
    val state: HelperState = HelperState.IDLE,
    val name: String = "",
    val workers: Int = 0,
    val capacity: Int = 0,
    val active: Int = 0,
    val tested: Long = 0,
    val matches: Long = 0,
    val rate: Double = 0.0,
    val error: String? = null,
) {
    val helping get() = state != HelperState.IDLE && state != HelperState.ERROR

    companion object {
        fun decode(bytes: ByteArray): HelperStatus = with(JSONObject(bytes.decodeToString())) {
            HelperStatus(
                state = HelperState.valueOf(getString("state").uppercase()),
                name = getString("name"),
                workers = getInt("workers"),
                capacity = getInt("capacity"),
                active = getInt("active"),
                tested = getLong("tested"),
                matches = getLong("matches"),
                rate = getDouble("rate"),
                error = clusterError(),
            )
        }
    }
}

/**
 * One instance per open panel. The native commands return immediately, so all
 * calls, including teardown, run in order on the UI thread. No queued join can
 * outlive the panel, and disposing an already closed panel cannot stop its successor.
 */
internal class HelperSession(
    availableWorkers: Int = SearchWorkers.ceiling,
    private val command: (ByteArray) -> ByteArray = { JniBindings.cluster(it) },
) {
    val ceiling = availableWorkers.coerceIn(1, 1024)
    var capacity by mutableIntStateOf(1)
    var name by mutableStateOf("Android")
    val validName get() = validDeviceName(name)

    var status by mutableStateOf(HelperStatus())
        private set
    var origin by mutableStateOf<String?>(null)
        private set

    // Keep the credential out of text fields, saved state, logs and error messages.
    private var invitation: String? = null
    private var closed = false
    private var stopping = false
    val canJoin get() = !closed && !status.helping && origin != null && validName && capacity in 1..ceiling

    /** Preview just the destination. Rust checks the token and network policy on join. */
    fun paste(text: String?) {
        if (closed || status.helping) return
        val link = text.orEmpty().trim()
        val destination = clusterOrigin(link, "join")
        if (destination == null) {
            invitation = null
            origin = null
            status = HelperStatus(HelperState.ERROR, error = "Copy a private helper link from Pair device and paste it here.")
            return
        }
        invitation = link
        origin = destination
        status = HelperStatus()
    }

    fun join() {
        if (!canJoin) return
        val link = invitation ?: return
        invitation = null
        update(JSONObject().put("type", "join").put("link", link)
            .put("name", name.trim()).put("capacity", capacity).toString())
    }

    fun poll() {
        if (closed || !status.helping) return
        if (stopping) stop() else update("""{"type":"status"}""")
    }

    private fun update(request: String) {
        status = runCatching { HelperStatus.decode(command(request.encodeToByteArray())) }
            .getOrElse { HelperStatus(HelperState.ERROR, error = "Could not read helper status. Try a new link.") }
        if (!status.helping) {
            // A malformed response can follow a successful native join.
            leave()
            origin = null
        }
    }

    private fun leave() = runCatching { command("""{"type":"leave"}""".encodeToByteArray()) }.isSuccess

    fun stop() {
        if (closed) return
        stopping = status.helping && !leave()
        if (stopping) {
            status = status.copy(error = "Could not confirm that helping stopped. Retrying…")
            return
        }
        invitation = null
        origin = null
        status = HelperStatus()
    }

    fun close() {
        if (closed) return
        stop()
        // The poll loop is going away. Retry a failed leave now, while this
        // panel still owns the helper, never in a delayed disposal callback.
        if (stopping) stop()
        closed = true
    }
}
