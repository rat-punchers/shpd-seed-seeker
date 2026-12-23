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

/** [screened] and [passed] count seeds for tests and diagnostics; the app never shows them. */
data class GpuStatus(
    val state: GpuState,
    val reason: GpuReason = GpuReason.NONE,
    val screened: Long = 0,
    val passed: Long = 0,
) {
    companion object {
        val OFF = GpuStatus(GpuState.OFF)

        /** Reads the native `[state, reason, screened, passed]`. */
        fun decode(values: LongArray): GpuStatus {
            check(values.size == 4) { "Native GPU status must contain four values" }
            return GpuStatus(
                GpuState.of(values[0]), GpuReason.of(values[1]),
                values[2].coerceAtLeast(0), values[3].coerceAtLeast(0),
            )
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

/** The engine's `gpuInfo` document. [backend] is for bug reports; the app never shows it. */
data class GpuInfo(
    val state: GpuAvailability,
    val reason: GpuReason = GpuReason.NONE,
    val deviceName: String? = null,
    val backend: String? = null,
) {
    companion object {
        val UNKNOWN = GpuInfo(GpuAvailability.UNKNOWN)
        val NOT_BUILT = GpuInfo(GpuAvailability.UNAVAILABLE, GpuReason.NOT_BUILT)

        fun decode(document: ByteArray): GpuInfo {
            val json = JSONObject(String(document, StandardCharsets.UTF_8))
            fun text(key: String) = (json.opt(key) as? String)?.takeIf { it.isNotBlank() }
            return GpuInfo(
                state = GpuAvailability.entries.find { it.wireName == text("state") } ?: GpuAvailability.UNKNOWN,
                reason = GpuReason.of(text("reason")),
                deviceName = text("deviceName"),
                backend = text("backend"),
            )
        }
    }
}

/**
 * What [DemoNativeSeedFinder]'s pretend GPU does. Debug builds pick one with
 * the `fake_gpu` launch extra (see `MainActivity`), which puts every state the
 * GPU interface can show within reach of a device without that GPU.
 */
enum class DemoGpu {
    ACTIVE, IDLE, DRIVER_FAILURE, CHECK_FAILED, CRASHED_LAST_RUN, UNAVAILABLE, NOT_BUILT;

    companion object {
        /** The script called [name] in any case, or null when there is none. */
        fun named(name: String?): DemoGpu? = entries.find { it.name.equals(name, ignoreCase = true) }
    }
}

/** The demo engine's process-wide GPU: scripted, but following the native contract. */
internal class DemoGpuDevice(script: DemoGpu) {
    @Volatile private var mode = GpuMode.OFF
    @Volatile private var lost = false
    @Volatile private var retried = false

    /** Changing the script starts it from the beginning. */
    @Volatile var script: DemoGpu = script
        set(value) {
            lost = false
            retried = false
            field = value
        }

    fun setMode(next: GpuMode) { mode = next }

    fun retry() { retried = true }

    fun info(): GpuInfo = when {
        mode == GpuMode.OFF -> GpuInfo.UNKNOWN
        script == DemoGpu.NOT_BUILT -> GpuInfo.NOT_BUILT
        script == DemoGpu.UNAVAILABLE -> GpuInfo(GpuAvailability.UNAVAILABLE, GpuReason.NO_ADAPTER)
        else -> {
            val failure = failure()
            GpuInfo(
                if (failure == null) GpuAvailability.READY else GpuAvailability.FAILED,
                failure ?: GpuReason.NONE, DEVICE_NAME, "vulkan",
            )
        }
    }

    /** The status of a session that has run for [elapsedMillis]. */
    fun status(elapsedMillis: Long): GpuStatus {
        if (script == DemoGpu.DRIVER_FAILURE && elapsedMillis >= FAILS_AFTER_MS) lost = true
        val failure = failure()
        return when {
            mode == GpuMode.OFF -> GpuStatus.OFF
            script == DemoGpu.NOT_BUILT -> GpuStatus(GpuState.UNAVAILABLE, GpuReason.NOT_BUILT)
            script == DemoGpu.UNAVAILABLE -> GpuStatus(GpuState.UNAVAILABLE, GpuReason.NO_ADAPTER)
            failure != null -> GpuStatus(GpuState.FAILED, failure)
            elapsedMillis < STARTING_MS -> GpuStatus(GpuState.STARTING)
            script == DemoGpu.IDLE -> GpuStatus(GpuState.IDLE, GpuReason.LOW_GAIN)
            else -> GpuStatus(GpuState.ACTIVE)
        }
    }

    private fun failure(): GpuReason? = when {
        script == DemoGpu.CHECK_FAILED -> GpuReason.CHECK_FAILED // Retry never forgives this one.
        retried -> null
        script == DemoGpu.CRASHED_LAST_RUN -> GpuReason.CRASHED_LAST_RUN
        script == DemoGpu.DRIVER_FAILURE && lost -> GpuReason.DEVICE_LOST
        else -> null
    }

    private companion object {
        const val DEVICE_NAME = "Demo GPU"
        const val STARTING_MS = 600L
        const val FAILS_AFTER_MS = 2_000L
    }
}
