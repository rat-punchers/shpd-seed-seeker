// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.engine

import org.json.JSONObject
import java.nio.charset.StandardCharsets

/**
 * GPU acceleration as the engine reports it. The GPU only rules out seeds that
 * cannot match; CPU workers check every seed it keeps, so none of these states
 * changes a search's results, its own state or its error code.
 */
enum class GpuMode(val code: Int) {
    /** Nothing touches the GPU. The engine's default until an app configures it. */
    OFF(0),

    /** The engine uses the GPU for the searches it speeds up. */
    AUTO(1),
}

/** Why the GPU is idle, failed or unavailable: its `gpuStatus` code and its `gpuInfo` name. */
enum class GpuReason(val code: Long, val wireName: String?) {
    NONE(0, null),
    NO_FILTERS(1, "noFilters"),
    LOW_GAIN(2, "lowGain"),
    NO_ADAPTER(10, "noAdapter"),
    SOFTWARE_ONLY(11, "softwareOnly"),
    NOT_BUILT(12, "notBuilt"),
    INIT_FAILED(20, "initFailed"),
    CHECK_FAILED(21, "checkFailed"),
    DEVICE_LOST(22, "deviceLost"),
    TIMED_OUT(23, "timedOut"),
    CRASHED_LAST_RUN(24, "crashedLastRun"),

    /** A reason a newer engine added; never sent by this one. */
    UNKNOWN(-1, null);

    companion object {
        fun of(code: Long): GpuReason = entries.find { it.code == code } ?: UNKNOWN
        fun of(wireName: String?): GpuReason =
            if (wireName == null) NONE else entries.find { it.wireName == wireName } ?: UNKNOWN
    }
}

/** What the GPU is doing for one search session. */
enum class GpuState(val code: Long) {
    OFF(0),

    /** Probing, compiling or checking, while the CPU workers already search. */
    STARTING(1),
    ACTIVE(2),

    /** The GPU works but would not speed this query up. */
    IDLE(3),

    /** It should have worked and did not; the CPU took over. */
    FAILED(4),
    UNAVAILABLE(5);

    companion object {
        /** A state this app does not know is treated as off. */
        fun of(code: Long): GpuState = entries.find { it.code == code } ?: OFF
    }
}

data class GpuStatus(
    val state: GpuState,
    val reason: GpuReason = GpuReason.NONE,
) {
    companion object {
        val OFF = GpuStatus(GpuState.OFF)

        /** Reads the native `[state, reason, screened, passed]`; the app has no use for the two seed counts. */
        fun decode(values: LongArray): GpuStatus {
            check(values.size == 4) { "Native GPU status must contain four values" }
            return GpuStatus(GpuState.of(values[0]), GpuReason.of(values[1]))
        }
    }
}

/** What the engine knows about this device's GPU. */
enum class GpuAvailability(val wireName: String) {
    READY("ready"),
    UNAVAILABLE("unavailable"),
    FAILED("failed"),

    /** Not probed yet. Also what a state this app does not know is read as. */
    UNKNOWN("unknown"),
}

/** The engine's `gpuInfo` document, without its `backend`, which the app never shows. */
data class GpuInfo(
    val state: GpuAvailability,
    val reason: GpuReason = GpuReason.NONE,
    val deviceName: String? = null,
) {
    companion object {
        val UNKNOWN = GpuInfo(GpuAvailability.UNKNOWN)

        fun decode(document: ByteArray): GpuInfo {
            val json = JSONObject(String(document, StandardCharsets.UTF_8))
            fun text(key: String) = (json.opt(key) as? String)?.takeIf { it.isNotBlank() }
            return GpuInfo(
                state = GpuAvailability.entries.find { it.wireName == text("state") } ?: GpuAvailability.UNKNOWN,
                reason = GpuReason.of(text("reason")),
                deviceName = text("deviceName"),
            )
        }
    }
}
