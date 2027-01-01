// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.engine.JniBindings
import dev.seedseeker.app.engine.SearchWorkers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject

internal enum class GuildState { IDLE, SCHEDULED, CONNECTING, STANDBY, WORKING, RECONNECTING, ERROR }

internal data class GuildStatus(
    val state: GuildState = GuildState.IDLE,
    val origin: String = "",
    val workers: Int = 0,
    val volunteers: Int = 0,
    val searches: Int = 0,
    val tested: Long = 0,
    val packets: Long = 0,
    val rate: Double = 0.0,
    val schedule: VolunteerSchedule = VolunteerSchedule(),
    val nextWindow: String? = null,
    val error: String? = null,
) {
    val active get() = state != GuildState.IDLE && state != GuildState.ERROR

    companion object {
        fun decode(bytes: ByteArray): GuildStatus = with(JSONObject(bytes.decodeToString())) {
            val rawNext = opt("nextWindow")
            GuildStatus(
                state = GuildState.valueOf(getString("state").uppercase()),
                origin = optString("origin", ""),
                workers = optInt("workers", 0),
                volunteers = optInt("volunteers", 0),
                searches = optInt("searches", 0),
                tested = optLong("tested", 0L),
                packets = optLong("packets", 0L),
                rate = optDouble("rate", 0.0),
                schedule = VolunteerSchedule.fromJson(optJSONObject("schedule")),
                nextWindow = rawNext?.takeUnless { it == JSONObject.NULL }?.toString()?.takeIf { it.isNotEmpty() },
                error = clusterError(),
            )
        }
    }
}

/** Application-owned Seed Guild pool volunteer session with recurring local-time schedule. */
internal class GuildSession(
    availableWorkers: Int = SearchWorkers.ceiling,
    private val preference: VolunteerSchedulePreference? = null,
    private val startService: () -> Unit = {},
    private val command: (ByteArray) -> ByteArray = { JniBindings.cluster(it) },
) {
    val ceiling = availableWorkers.coerceIn(1, 1024)
    var workers by mutableIntStateOf(preference?.loadWorkers(ceiling) ?: (ceiling / 2).coerceIn(1, ceiling))
        private set
    var schedule by mutableStateOf(preference?.loadSchedule() ?: VolunteerSchedule())
        private set

    private val _activeFlow = MutableStateFlow(false)
    val activeFlow: StateFlow<Boolean> = _activeFlow.asStateFlow()
    private var _status by mutableStateOf(GuildStatus())
    var status: GuildStatus
        get() = _status
        private set(value) {
            _status = value
            _activeFlow.value = value.active
        }

    var sessionGeneration: Long = 0L
        private set
    private var activeServiceGeneration by mutableStateOf(0L)
    internal val serviceActive: Boolean
        get() = activeServiceGeneration != 0L && activeServiceGeneration == sessionGeneration

    private var closed = false
    private var stopping = false

    val canStart: Boolean
        get() = !closed && !status.active && schedule.isValid && workers in 1..ceiling

    internal fun claimService(generation: Long): Boolean {
        if (closed || !status.active || generation != sessionGeneration) return false
        activeServiceGeneration = generation
        return true
    }

    internal fun releaseService(generation: Long) {
        if (activeServiceGeneration == generation) activeServiceGeneration = 0L
    }

    fun updateWorkers(count: Int) {
        val clamped = preference?.saveWorkers(count, ceiling) ?: count.coerceIn(1, ceiling)
        if (clamped == workers) return
        workers = clamped
        if (!closed && status.active) {
            update(JSONObject().put("type", "guildConfigure").put("workers", clamped).toString())
        }
    }

    fun updateSchedule(next: VolunteerSchedule) {
        schedule = next
        if (!next.isValid) return
        val clean = next.canonicalized()
        schedule = clean
        preference?.saveSchedule(clean)
        if (!closed && status.active) {
            update(JSONObject().put("type", "guildConfigure").put("schedule", clean.toJson()).toString())
        }
    }

    fun start(origin: String? = null) {
        if (!canStart) return
        val clean = schedule.canonicalized()
        schedule = clean
        preference?.saveSchedule(clean)
        preference?.saveWorkers(workers, ceiling)
        val payload = JSONObject()
            .put("type", "guildStart")
            .put("workers", workers)
            .put("schedule", clean.toJson())
        origin?.trim()?.takeIf { it.isNotEmpty() }?.let { payload.put("origin", it) }
        update(payload.toString())
        if (status.active) {
            val generation = ++sessionGeneration
            try {
                startService()
            } catch (failure: Exception) {
                serviceUnavailable(failure, generation)
            }
        }
    }

    fun serviceUnavailable(failure: Exception, expectedGeneration: Long? = null) {
        interrupt(
            "Background volunteering is unavailable: ${failure.message ?: "could not start foreground service"}.",
            expectedGeneration,
        )
    }

    fun interrupt(reason: String, expectedGeneration: Long? = null) {
        if (closed || (expectedGeneration != null && expectedGeneration != sessionGeneration)) return
        if (status.active && !sendStop()) sendStop()
        activeServiceGeneration = 0L
        stopping = false
        status = GuildStatus(GuildState.ERROR, error = reason)
    }

    fun clearError() {
        if (!closed && status.state == GuildState.ERROR) status = GuildStatus()
    }

    fun poll() {
        if (closed || !status.active) return
        if (stopping) stop() else update("""{"type":"guildStatus"}""")
    }

    private fun update(request: String) {
        status = runCatching { GuildStatus.decode(command(request.encodeToByteArray())) }
            .getOrElse { GuildStatus(GuildState.ERROR, error = "Could not read Seed Guild status. Try again.") }
        if (!status.active) {
            sendStop()
            activeServiceGeneration = 0L
        }
    }

    private fun sendStop(): Boolean =
        runCatching { command("""{"type":"guildStop"}""".encodeToByteArray()) }.isSuccess

    fun stop() {
        if (closed) return
        stopping = status.active && !sendStop()
        if (stopping) {
            status = status.copy(error = "Could not confirm that Seed Guild stopped. Retrying…")
            return
        }
        activeServiceGeneration = 0L
        status = GuildStatus()
    }

    fun close() {
        if (closed) return
        stop()
        if (stopping) stop()
        closed = true
    }
}
