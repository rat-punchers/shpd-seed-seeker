// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.engine.GpuAvailability
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuReason
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Every situation the GPU acceleration row can describe, word for word. */
class GpuTextTest {
    private val ready = GpuInfo(GpuAvailability.READY, deviceName = "Adreno 640", backend = "vulkan")
    private val active = GpuStatus(GpuState.ACTIVE)
    private val idle = GpuStatus(GpuState.IDLE, GpuReason.LOW_GAIN)
    private val driverProblem = "Stopped after a graphics driver problem. Searches use the CPU."

    private fun row(
        info: GpuInfo = ready,
        status: GpuStatus = GpuStatus.OFF,
        enabled: Boolean = true,
        searching: Boolean = false,
    ) = gpuSetting(enabled, info, status, searching)

    private fun on(status: String?, canRetry: Boolean = false) = GpuSetting(checked = true, status = status, canRetry = canRetry)

    @Test fun fixedCopy() {
        assertEquals("GPU acceleration", GPU_SETTING_TITLE)
        assertEquals("Speeds up searches your graphics chip can help with. Results stay the same.", GPU_SETTING_HELP)
        assertEquals("Try Again", GPU_RETRY_LABEL)
        assertEquals("Sped up by your GPU. Results stay the same.", GPU_INTRO_MESSAGE)
        assertEquals("Settings", GPU_INTRO_ACTION)
        assertEquals("GPU seeds/s", GPU_RATE_LABEL)
        assertEquals("Adreno 640 is ruling out seeds that can't match.", gpuScreeningText(ready))
        assertEquals("Your GPU is ruling out seeds that can't match.", gpuScreeningText(GpuInfo.UNKNOWN))
    }

    @Test fun offOrNotYetKnownShowsOnlyTheHelpText() {
        for (status in listOf(GpuStatus.OFF, active, idle, GpuStatus(GpuState.FAILED, GpuReason.DEVICE_LOST))) {
            assertEquals(GpuSetting(), row(status = status, enabled = false))
        }
        assertEquals(GpuSetting(), row(GpuInfo(GpuAvailability.FAILED, GpuReason.INIT_FAILED), enabled = false))
        for (status in listOf(GpuStatus.OFF, GpuStatus(GpuState.STARTING), active, idle)) {
            assertEquals(on(null), row(GpuInfo.UNKNOWN, status, searching = true))
        }
    }

    @Test fun readyOrStartingNamesTheDevice() {
        assertEquals(on("Adreno 640"), row())
        assertEquals(on("Adreno 640"), row(status = GpuStatus(GpuState.STARTING), searching = true))
        assertEquals(on("Adreno 640"), row(status = GpuStatus(GpuState.STARTING)))
        assertEquals(on("Your GPU"), row(ready.copy(deviceName = null)))
    }

    @Test fun activeDescribesThisSearchThenTheLastOne() {
        assertEquals(on("Adreno 640 · speeding up this search"), row(status = active, searching = true))
        assertEquals(on("Adreno 640 · sped up the last search"), row(status = active))
        assertEquals(on("Your GPU · speeding up this search"), row(ready.copy(deviceName = null), active, searching = true))
    }

    @Test fun idleSaysWhyForEitherReason() {
        for (reason in listOf(GpuReason.NO_FILTERS, GpuReason.LOW_GAIN)) {
            val status = GpuStatus(GpuState.IDLE, reason)
            assertEquals(on("Adreno 640 · not used for this search, because it wouldn't be faster"), row(status = status, searching = true))
            assertEquals(on("Adreno 640 · not used for the last search, because it wouldn't be faster"), row(status = status))
        }
    }

    @Test fun driverProblemsOfferTryAgainWhetherTheSearchOrTheInfoReportsThem() {
        val reasons = listOf(
            GpuReason.INIT_FAILED, GpuReason.DEVICE_LOST, GpuReason.TIMED_OUT, GpuReason.CRASHED_LAST_RUN,
            GpuReason.UNKNOWN, GpuReason.NONE,
        )
        for (reason in reasons) for (searching in listOf(true, false)) {
            assertEquals(on(driverProblem, canRetry = true), row(status = GpuStatus(GpuState.FAILED, reason), searching = searching))
            assertEquals(on(driverProblem, canRetry = true), row(GpuInfo(GpuAvailability.FAILED, reason, "Adreno 640"), searching = searching))
        }
        // Try Again must not wait for the info.
        assertTrue(row(GpuInfo.UNKNOWN, GpuStatus(GpuState.FAILED, GpuReason.TIMED_OUT)).canRetry)
    }

    @Test fun aFailedSelfCheckNamesTheDeviceAndCannotBeRetried() {
        val line = "Adreno 640 gave different results in a check, so searches use the CPU."
        assertEquals(on(line), row(status = GpuStatus(GpuState.FAILED, GpuReason.CHECK_FAILED), searching = true))
        assertEquals(on(line), row(ready.copy(state = GpuAvailability.FAILED, reason = GpuReason.CHECK_FAILED)))
        assertEquals(
            on("Your GPU gave different results in a check, so searches use the CPU."),
            row(GpuInfo.UNKNOWN, GpuStatus(GpuState.FAILED, GpuReason.CHECK_FAILED)),
        )
    }

    @Test fun aRunningSearchOverrulesAnOlderFailureButAFinishedOneDoesNotHideANewerOne() {
        val broken = ready.copy(state = GpuAvailability.FAILED, reason = GpuReason.DEVICE_LOST)
        assertEquals(on("Adreno 640 · speeding up this search"), row(broken, active, searching = true))
        assertEquals(on("Adreno 640"), row(broken, GpuStatus(GpuState.STARTING), searching = true))
        assertEquals(on(driverProblem, canRetry = true), row(broken, active))
    }

    @Test fun withoutAUsableGpuTheSwitchIsOffAndDisabledWhateverIsSaved() {
        val expected = GpuSetting(available = false, checked = false, status = "No supported graphics chip found.")
        for (reason in listOf(GpuReason.NO_ADAPTER, GpuReason.SOFTWARE_ONLY, GpuReason.UNKNOWN, GpuReason.NONE)) {
            for (enabled in listOf(true, false)) {
                assertEquals(expected, row(GpuInfo(GpuAvailability.UNAVAILABLE, reason), enabled = enabled))
            }
        }
        assertEquals(expected, row(GpuInfo.UNKNOWN, GpuStatus(GpuState.UNAVAILABLE, GpuReason.NO_ADAPTER), searching = true))
    }

    @Test fun aBuildWithoutGpuSupportHidesTheRow() {
        assertFalse(row(GpuInfo.NOT_BUILT).visible)
        assertFalse(row(GpuInfo.UNKNOWN, GpuStatus(GpuState.UNAVAILABLE, GpuReason.NOT_BUILT)).visible)
        assertTrue(row(GpuInfo.UNKNOWN).visible)
    }
}
