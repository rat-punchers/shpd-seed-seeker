// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.GpuAvailability
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuMode
import dev.seedseeker.app.engine.GpuReason
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.GpuPreference
import dev.seedseeker.app.model.MemoryPreferences
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.coroutines.CoroutineContext

@OptIn(ExperimentalCoroutinesApi::class)
class GpuControllerTest {
    private val preferences = MemoryPreferences()
    private val engine = FakeEngine()
    private val worker = QueuedWorker()
    private val ready = GpuInfo(GpuAvailability.READY, deviceName = "Adreno 640")
    private val active = GpuStatus(GpuState.ACTIVE)
    private val lost = GpuStatus(GpuState.FAILED, GpuReason.DEVICE_LOST)

    private fun TestScope.controller() = GpuController(engine, GpuPreference(preferences), this, worker)

    /** Lets the queued engine calls run in the order they were made, and their results arrive. */
    private fun TestScope.drain() {
        runCurrent()
        while (worker.runNext()) runCurrent()
    }

    @Test fun nothingAsksTheEngineUntilToldTo() = runTest {
        val gpu = controller()
        drain()
        assertTrue(engine.calls.isEmpty())
        assertTrue(gpu.enabled)
        assertEquals(GpuInfo.UNKNOWN, gpu.info)
        assertEquals(GpuStatus.OFF, gpu.status)
    }

    @Test fun turningOnSetsTheModeBeforeAskingForTheInfo() = runTest {
        GpuPreference(preferences).saveEnabled(false)
        engine.info = ready
        val gpu = controller()
        assertFalse(gpu.enabled)
        gpu.choose(true)
        assertTrue("the switch answers before the engine does", gpu.enabled)
        assertTrue("engine calls stay off the main thread", engine.calls.isEmpty())
        drain()
        assertEquals(listOf("mode AUTO", "info"), engine.calls)
        assertEquals(ready, gpu.info)
        assertTrue(GpuPreference(preferences).isEnabled())
        assertTrue("using the switch makes the note pointless", GpuPreference(preferences).isIntroSeen())
    }

    @Test fun quickChangesReachTheEngineOneAtATimeAndInOrder() = runTest {
        val gpu = controller()
        for (on in listOf(false, true, false)) gpu.choose(on)
        runCurrent()
        assertEquals("one mode call at a time", 1, worker.size)
        drain()
        assertEquals(listOf("mode OFF", "mode AUTO", "mode OFF"), engine.calls.filter { it != "info" })
        assertFalse(gpu.enabled)
        assertFalse(GpuPreference(preferences).isEnabled())
    }

    @Test fun turningOffDoesNotWaitForASlowProbeAndItsLateAnswerIsDropped() = runTest {
        engine.info = ready
        val gpu = controller()
        gpu.loadInfo()
        runCurrent()
        val probe = worker.take()
        gpu.choose(false)
        runCurrent()
        assertTrue("the mode change runs while the probe is out", worker.runNext())
        assertEquals(listOf("mode OFF"), engine.calls)
        engine.info = GpuInfo.UNKNOWN
        drain()
        assertEquals(GpuInfo.UNKNOWN, gpu.info)
        engine.info = ready
        probe.run()
        runCurrent()
        assertEquals("an older answer never replaces a newer one", GpuInfo.UNKNOWN, gpu.info)
    }

    @Test fun retryClearsTheFailureThenLoadsTheInfoAgain() = runTest {
        engine.info = GpuInfo(GpuAvailability.FAILED, GpuReason.DEVICE_LOST)
        val gpu = controller()
        gpu.loadInfo()
        drain()
        gpu.sessionOpened()
        gpu.observe(lost)
        assertTrue(gpuSetting(gpu.enabled, gpu.info, gpu.status, searching = true).canRetry)
        engine.calls.clear()
        engine.info = ready
        gpu.retry()
        assertEquals("no line while the new probe runs", null, gpuSetting(true, gpu.info, gpu.status, searching = true).status)
        drain()
        assertEquals(listOf("retry", "info"), engine.calls)
        // This session never gets the GPU back, and goes on saying so.
        gpu.observe(lost)
        assertEquals("Adreno 640", gpuSetting(gpu.enabled, gpu.info, gpu.status, searching = true).status)
        // The next one failing again is news.
        gpu.sessionOpened()
        gpu.observe(lost)
        assertEquals(lost, gpu.status)
        assertFalse("Try Again is not the switch", gpu.introSeen)
    }

    @Test fun engineErrorsKeepTheLastKnownState() = runTest {
        engine.info = ready
        val gpu = controller()
        gpu.loadInfo()
        drain()
        engine.failure = UnsatisfiedLinkError("gpuInfo")
        gpu.loadInfo()
        gpu.choose(false)
        drain()
        assertEquals(ready, gpu.info)
        assertFalse(gpu.enabled)
        engine.failure = IllegalStateException("internal error")
        gpu.retry()
        drain()
        assertEquals(GpuInfo.UNKNOWN, gpu.info)
    }

    @Test fun aReopenedSessionKeepsTheStatusWhileItStartsOver() = runTest {
        val gpu = controller()
        gpu.sessionOpened()
        gpu.observe(GpuStatus(GpuState.STARTING))
        assertEquals("the first session does start", GpuState.STARTING, gpu.status.state)
        gpu.observe(active)
        gpu.sessionOpened()
        gpu.observe(null)
        gpu.observe(GpuStatus(GpuState.STARTING))
        assertEquals(active, gpu.status)
        gpu.observe(GpuStatus(GpuState.IDLE, GpuReason.LOW_GAIN))
        assertEquals("anything but starting is news", GpuState.IDLE, gpu.status.state)
        gpu.reset()
        assertEquals(GpuStatus.OFF, gpu.status)
        gpu.sessionOpened()
        gpu.observe(GpuStatus(GpuState.STARTING))
        assertEquals("a new search starts afresh", GpuState.STARTING, gpu.status.state)
    }

    @Test fun seedCountsAloneAreNotAChange() = runTest {
        val gpu = controller()
        gpu.sessionOpened()
        gpu.observe(GpuStatus(GpuState.ACTIVE, screened = 10))
        val first = gpu.status
        gpu.observe(GpuStatus(GpuState.ACTIVE, screened = 20, passed = 1))
        assertTrue(first === gpu.status)
    }

    @Test fun theNoteIsShownOnceAndRememberedAcrossLaunches() = runTest {
        val gpu = controller()
        assertFalse(gpu.introVisible)
        gpu.showIntro()
        assertTrue(gpu.introVisible)
        assertTrue("stored as it appears, not when it is dismissed", GpuPreference(preferences).isIntroSeen())
        gpu.dismissIntro()
        gpu.showIntro()
        assertFalse(gpu.introVisible)
        val relaunched = controller()
        relaunched.showIntro()
        assertFalse(relaunched.introVisible)
    }

    @Test fun theSwitchAndANewSearchTakeTheNoteDown() = runTest {
        val gpu = controller()
        gpu.showIntro()
        gpu.reset()
        assertFalse(gpu.introVisible)

        preferences.edit().clear().commit()
        val other = controller()
        other.showIntro()
        other.choose(true)
        assertFalse(other.introVisible)
        drain()
    }

    private class FakeEngine : NativeSeedFinder by DemoNativeSeedFinder() {
        val calls = mutableListOf<String>()
        var info = GpuInfo.UNKNOWN
        var failure: Throwable? = null
        private fun call(name: String) {
            failure?.let { throw it }
            calls += name
        }
        override fun gpuSetMode(mode: GpuMode): Boolean { call("mode $mode"); return true }
        override fun gpuInfo(): GpuInfo { call("info"); return info }
        override fun gpuRetry() = call("retry")
    }

    /** Runs engine calls only when told, so a test can hold one back. */
    private class QueuedWorker : CoroutineDispatcher() {
        private val tasks = ArrayDeque<Runnable>()
        val size get() = tasks.size
        override fun dispatch(context: CoroutineContext, block: Runnable) { tasks += block }
        fun take(): Runnable = tasks.removeFirst()
        fun runNext(): Boolean = tasks.removeFirstOrNull()?.run() != null
    }
}
