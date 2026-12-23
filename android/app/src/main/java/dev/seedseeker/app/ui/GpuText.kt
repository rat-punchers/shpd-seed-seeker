// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.engine.GpuAvailability
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuReason
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus

internal const val GPU_SETTING_TITLE = "GPU acceleration"
internal const val GPU_SETTING_HELP = "Speeds up searches your graphics chip can help with. Results stay the same."
internal const val GPU_RETRY_LABEL = "Try Again"
internal const val GPU_INTRO_MESSAGE = "Sped up by your GPU. Results stay the same."
internal const val GPU_INTRO_ACTION = "Settings"
internal const val GPU_RATE_LABEL = "GPU seeds/s"

private const val DRIVER_PROBLEM = "Stopped after a graphics driver problem. Searches use the CPU."

/** `{device}` in every GPU line. */
private val GpuInfo.device: String get() = deviceName ?: "Your GPU"

/** What the live rate tile adds for screen readers while the GPU is screening. */
internal fun gpuScreeningText(info: GpuInfo): String = "${info.device} is ruling out seeds that can't match."

/** The GPU acceleration row of the Performance section. */
internal data class GpuSetting(
    val visible: Boolean = true,
    /** False without a usable GPU, when the switch is disabled and [checked] is false whatever is saved. */
    val available: Boolean = true,
    val checked: Boolean = false,
    /** The line under the help text. */
    val status: String? = null,
    val canRetry: Boolean = false,
)

/**
 * [enabled] is the saved choice and [status] the running search's, or the last
 * one's until its results are cleared, as [searching] tells.
 */
internal fun gpuSetting(enabled: Boolean, info: GpuInfo, status: GpuStatus, searching: Boolean): GpuSetting {
    val missing = when {
        info.state == GpuAvailability.UNAVAILABLE -> info.reason
        // The search found out before the info arrived.
        info.state == GpuAvailability.UNKNOWN && status.state == GpuState.UNAVAILABLE -> status.reason
        else -> null
    }
    if (missing == GpuReason.NOT_BUILT) return GpuSetting(visible = false, available = false)
    if (missing != null) return GpuSetting(available = false, status = "No supported graphics chip found.")
    if (!enabled) return GpuSetting()

    fun failed(reason: GpuReason) = if (reason == GpuReason.CHECK_FAILED) {
        GpuSetting(checked = true, status = "${info.device} gave different results in a check, so searches use the CPU.")
    } else {
        // Every other reason, including one a newer engine may add.
        GpuSetting(checked = true, status = DRIVER_PROBLEM, canRetry = true)
    }
    // A failure is reported even before the info arrives, since Try Again belongs to it.
    if (status.state == GpuState.FAILED) return failed(status.reason)
    // A running search knows better than info loaded earlier, unless it is not using the GPU at all.
    if (info.state == GpuAvailability.FAILED && (!searching || status.state == GpuState.OFF)) return failed(info.reason)
    val line = when {
        info.state == GpuAvailability.UNKNOWN -> null
        status.state == GpuState.ACTIVE ->
            if (searching) "${info.device} · speeding up this search" else "${info.device} · sped up the last search"
        status.state == GpuState.IDLE ->
            if (searching) "${info.device} · not used for this search, because it wouldn't be faster"
            else "${info.device} · not used for the last search, because it wouldn't be faster"
        else -> info.device
    }
    return GpuSetting(checked = true, status = line)
}
