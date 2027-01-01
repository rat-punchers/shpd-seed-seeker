// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.engine.JniBindings
import dev.seedseeker.app.engine.SearchWorkers
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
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
 * Application-owned helper session. Join, status, and teardown commands return immediately on
 * the UI thread, while host discovery probes run on [ioDispatcher] (`Dispatchers.IO`).
 */
internal class HelperSession(
    availableWorkers: Int = SearchWorkers.ceiling,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    initialName: String = defaultDeviceName(),
    private val startService: () -> Unit = {},
    private val command: (ByteArray) -> ByteArray = { JniBindings.cluster(it) },
) {
    val ceiling = availableWorkers.coerceIn(1, 1024)
    var capacity by mutableIntStateOf(1)
    var name by mutableStateOf(initialName)
    val validName get() = validDeviceName(name)
    var address by mutableStateOf("")
    val validAddress get() = address.trim().let { it.isNotEmpty() && it.length <= 4096 && it.none(Char::isISOControl) }

    var discovered by mutableStateOf<List<DiscoveredHost>>(emptyList())
        private set
    var discovering by mutableStateOf(false)
        private set
    private val _helpingFlow = MutableStateFlow(false)
    val helpingFlow: StateFlow<Boolean> = _helpingFlow.asStateFlow()
    private var _status by mutableStateOf(HelperStatus())
    var status: HelperStatus
        get() = _status
        private set(value) {
            _status = value
            _helpingFlow.value = value.helping
        }
    var origin by mutableStateOf<String?>(null)
        private set
    var joinGeneration: Long = 0L
        private set
    private var activeServiceGeneration by mutableStateOf(0L)
    internal val serviceActive: Boolean
        get() = activeServiceGeneration != 0L && activeServiceGeneration == joinGeneration

    internal fun claimService(generation: Long): Boolean {
        if (closed || !status.helping || generation != joinGeneration) return false
        activeServiceGeneration = generation
        return true
    }

    internal fun releaseService(generation: Long) {
        if (activeServiceGeneration == generation) activeServiceGeneration = 0L
    }

    private var closed = false
    private var stopping = false
    private var discoveryGeneration = 0

    val canJoin get() = !closed && !status.helping && validAddress && validName && capacity in 1..ceiling

    fun canJoinHost(host: DiscoveredHost) =
        !closed && !status.helping && host.compatible && validName && capacity in 1..ceiling

    suspend fun refreshDiscovery() {
        if (closed || status.helping || discovering) return
        discovering = true
        val generation = discoveryGeneration
        try {
            val found = withContext(ioDispatcher) {
                runCatching {
                    parseDiscoveredHosts(command("""{"type":"discover"}""".encodeToByteArray()).decodeToString())
                }.getOrDefault(emptyList())
            }
            if (!closed && !status.helping && generation == discoveryGeneration) {
                discovered = found
            }
        } finally {
            if (generation == discoveryGeneration) {
                discovering = false
            }
        }
    }

    fun join(addressOverride: String? = null) {
        if (closed || status.helping || !validName || capacity !in 1..ceiling) return
        val resolved = (addressOverride ?: address).trim()
        if (resolved.isEmpty() || resolved.length > 4096 || resolved.any(Char::isISOControl)) return
        val parsedOrigin = parseJoinLink(resolved)
        if (addressOverride != null) {
            if (parsedOrigin == null && "#join=" !in resolved) address = resolved
        } else if ("#join=" in address) {
            address = ""
        }
        origin = parsedOrigin ?: resolved.takeUnless { "#join=" in it }
        sendJoin(resolved)
    }

    /** Joins directly using a share or lobby [link], validating it and updating [name] and [capacity]. */
    fun join(link: String, name: String, capacity: Int) {
        if (closed || status.helping) return
        this.name = name
        this.capacity = capacity
        val trimmed = link.trim()
        val parsedOrigin = parseJoinLink(trimmed)
        if (parsedOrigin == null) {
            origin = null
            status = HelperStatus(HelperState.ERROR, error = "Paste or scan a valid Seed Seeker helper link.")
            return
        }
        if (!validName || capacity !in 1..ceiling) return
        origin = parsedOrigin
        sendJoin(trimmed)
    }

    private fun sendJoin(target: String) {
        discoveryGeneration++
        discovering = false
        update(
            JSONObject()
                .put("type", "join")
                .put("address", target)
                .put("name", name.trim())
                .put("capacity", capacity)
                .toString(),
        )
        if (status.helping) {
            val generation = ++joinGeneration
            try {
                startService()
            } catch (failure: Exception) {
                serviceUnavailable(failure, generation)
            }
        }
    }

    /** Called when background foreground-service promotion fails or cannot be started. */
    fun serviceUnavailable(failure: Exception, expectedGeneration: Long? = null) {
        interrupt(
            "Background helping is unavailable: ${failure.message ?: "could not start foreground service"}.",
            expectedGeneration,
        )
    }

    /** Called when Android stops or times out the foreground service while helping. */
    fun interrupt(reason: String, expectedGeneration: Long? = null) {
        if (closed || (expectedGeneration != null && expectedGeneration != joinGeneration)) return
        if (status.helping && !leave()) leave()
        activeServiceGeneration = 0L
        stopping = false
        discoveryGeneration++
        discovering = false
        origin = null
        status = HelperStatus(HelperState.ERROR, error = reason)
    }

    /** Clears unsubmitted draft state without closing a shared session. */
    fun clearDraft() {
        if (closed || status.helping) return
        discoveryGeneration++
        discovering = false
        address = ""
        origin = null
        if (status.state == HelperState.ERROR) status = HelperStatus()
    }

    fun poll() {
        if (closed || !status.helping) return
        if (stopping) stop() else update("""{"type":"status"}""")
    }

    private fun update(request: String) {
        status = runCatching { HelperStatus.decode(command(request.encodeToByteArray())) }
            .getOrElse { HelperStatus(HelperState.ERROR, error = "Could not read helper status. Try rejoining.") }
        if (!status.helping) {
            // A malformed response can follow a successful native join.
            leave()
            activeServiceGeneration = 0L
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
        activeServiceGeneration = 0L
        discoveryGeneration++
        discovering = false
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
