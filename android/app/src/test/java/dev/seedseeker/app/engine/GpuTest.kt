// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.engine

import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.SearchRequest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The GPU half of the JNI contract: the `gpuInfo` document, the `gpuStatus` codes, and their bridge. */
class GpuTest {
    init { PackagedCatalog.install() }
    private val request = SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1)))

    private fun info(json: String) = GpuInfo.decode(json.toByteArray())

    @Test fun aReadyGpuIsReadWithItsNameAndBackend() {
        assertEquals(
            GpuInfo(GpuAvailability.READY, GpuReason.NONE, "Adreno 640", "vulkan"),
            info("""{"state":"ready","reason":null,"deviceName":"Adreno 640","backend":"vulkan"}"""),
        )
    }

    @Test fun everyDocumentedInfoStateAndReasonIsRead() {
        val states = mapOf(
            "ready" to GpuAvailability.READY, "unavailable" to GpuAvailability.UNAVAILABLE,
            "failed" to GpuAvailability.FAILED, "unknown" to GpuAvailability.UNKNOWN,
        )
        for ((name, state) in states) assertEquals(state, info("""{"state":"$name"}""").state)
        val reasons = mapOf(
            "noFilters" to GpuReason.NO_FILTERS, "lowGain" to GpuReason.LOW_GAIN, "noAdapter" to GpuReason.NO_ADAPTER,
            "softwareOnly" to GpuReason.SOFTWARE_ONLY, "notBuilt" to GpuReason.NOT_BUILT, "initFailed" to GpuReason.INIT_FAILED,
            "checkFailed" to GpuReason.CHECK_FAILED, "deviceLost" to GpuReason.DEVICE_LOST, "timedOut" to GpuReason.TIMED_OUT,
            "crashedLastRun" to GpuReason.CRASHED_LAST_RUN,
        )
        for ((name, reason) in reasons) assertEquals(reason, info("""{"state":"failed","reason":"$name"}""").reason)
    }

    @Test fun missingNamesAndFutureInfoValuesAreReadSafely() {
        val unnamed = info("""{"state":"ready","reason":null,"deviceName":null,"backend":null}""")
        assertNull(unnamed.deviceName)
        assertNull(unnamed.backend)
        assertNull(info("""{"state":"ready","deviceName":"  "}""").deviceName)
        assertEquals(GpuInfo.UNKNOWN, info("""{"state":"hibernating"}"""))
        assertEquals(GpuInfo.UNKNOWN, info("{}"))
        val future = info("""{"state":"failed","reason":"overheated","deviceName":"X","throttled":true}""")
        assertEquals(GpuInfo(GpuAvailability.FAILED, GpuReason.UNKNOWN, "X"), future)
    }

    @Test fun everyDocumentedStatusCodeIsRead() {
        val states = listOf(GpuState.OFF, GpuState.STARTING, GpuState.ACTIVE, GpuState.IDLE, GpuState.FAILED, GpuState.UNAVAILABLE)
        states.forEachIndexed { code, state ->
            assertEquals(state, GpuStatus.decode(longArrayOf(code.toLong(), 0, 0, 0)).state)
        }
        val reasons = mapOf(
            0L to GpuReason.NONE, 1L to GpuReason.NO_FILTERS, 2L to GpuReason.LOW_GAIN, 10L to GpuReason.NO_ADAPTER,
            11L to GpuReason.SOFTWARE_ONLY, 12L to GpuReason.NOT_BUILT, 20L to GpuReason.INIT_FAILED, 21L to GpuReason.CHECK_FAILED,
            22L to GpuReason.DEVICE_LOST, 23L to GpuReason.TIMED_OUT, 24L to GpuReason.CRASHED_LAST_RUN,
        )
        for ((code, reason) in reasons) assertEquals(reason, GpuStatus.decode(longArrayOf(4, code, 0, 0)).reason)
        assertEquals(GpuStatus(GpuState.ACTIVE, GpuReason.NONE, 5_000_000_000, 7), GpuStatus.decode(longArrayOf(2, 0, 5_000_000_000, 7)))
    }

    @Test fun futureStatusCodesReadAsOffAndAsAnUnknownFailure() {
        assertEquals(GpuState.OFF, GpuStatus.decode(longArrayOf(6, 0, 0, 0)).state)
        assertEquals(GpuState.OFF, GpuStatus.decode(longArrayOf(-1, 0, 0, 0)).state)
        assertEquals(GpuStatus(GpuState.FAILED, GpuReason.UNKNOWN), GpuStatus.decode(longArrayOf(4, 25, 0, 0)))
        assertThrows(IllegalStateException::class.java) { GpuStatus.decode(longArrayOf(2, 0)) }
    }

    @Test fun theAdapterPassesModesPathsAndStatusThroughTheBindings() {
        val calls = mutableListOf<String>()
        val bindings = object : NativeBindings by StubBindings {
            override fun gpuConfigure(stateDir: ByteArray, mode: Int) { calls += "configure '${String(stateDir)}' $mode" }
            override fun gpuSetMode(mode: Int): Int { calls += "mode $mode"; return if (mode == 0) 1 else 0 }
            override fun gpuInfo() = """{"state":"ready","reason":null,"deviceName":"Mali-G78","backend":"vulkan"}""".toByteArray()
            override fun gpuRetry() { calls += "retry" }
            override fun gpuStatus(handle: Long) = longArrayOf(3, 2, handle, 0)
        }
        val finder = JniNativeSeedFinder(bindings)
        finder.gpuConfigure("/data/é", GpuMode.AUTO)
        finder.gpuConfigure(null, GpuMode.OFF)
        assertTrue(finder.gpuSetMode(GpuMode.AUTO))
        assertFalse("work is still draining", finder.gpuSetMode(GpuMode.OFF))
        finder.gpuRetry()
        assertEquals(listOf("configure '/data/é' 1", "configure '' 0", "mode 1", "mode 0", "retry"), calls)
        assertEquals("Mali-G78", finder.gpuInfo().deviceName)
        val session = finder.startSearch(request, 1)
        assertEquals(GpuStatus(GpuState.IDLE, GpuReason.LOW_GAIN, 42, 0), session.gpuStatus())
        session.close()
        assertThrows(IllegalStateException::class.java) { session.gpuStatus() }
    }

    @Test fun enginesWithoutGpuSupportReportItMissingAndOff() {
        val finder = JniNativeSeedFinder(StubBindings)
        assertEquals(GpuInfo.NOT_BUILT, finder.gpuInfo())
        assertTrue(finder.gpuSetMode(GpuMode.AUTO))
        finder.gpuConfigure(null, GpuMode.AUTO)
        finder.gpuRetry()
        assertEquals(GpuStatus.OFF, finder.startSearch(request, 1).gpuStatus())
        // The interfaces' own defaults, which test fakes rely on.
        val plain = object : NativeSeedFinder {
            override fun startSearch(request: SearchRequest, workers: Int) = error("unused")
            override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int) = error("unused")
            override fun filterSeeds(request: SearchRequest, seeds: List<String>) = seeds
            override fun scoutSeed(seed: String, challenges: Int) = error("unused")
            override fun scoutMatches(seed: String, challenges: Int, request: SearchRequest): ScoutMatches? = null
        }
        assertEquals(GpuInfo.NOT_BUILT, plain.gpuInfo())
    }

    @Test fun theDemoEngineFollowsTheModeAndRecoversOnRetry() {
        val engine = DemoNativeSeedFinder(DemoGpu.CRASHED_LAST_RUN)
        assertEquals("off until configured, like the native engine", GpuInfo.UNKNOWN, engine.gpuInfo())
        engine.gpuConfigure(null, GpuMode.AUTO)
        assertEquals(GpuReason.CRASHED_LAST_RUN, engine.gpuInfo().reason)
        engine.startSearch(request, 1).use { assertEquals(GpuState.FAILED, it.gpuStatus().state) }
        engine.gpuRetry()
        assertEquals(GpuAvailability.READY, engine.gpuInfo().state)
        engine.startSearch(request, 1).use {
            assertEquals(GpuState.STARTING, it.gpuStatus().state)
            engine.gpuSetMode(GpuMode.OFF)
            assertEquals(GpuStatus.OFF, it.gpuStatus())
        }
    }

    @Test fun demoScriptsReachEveryStateAnAppCanShow() {
        fun device(script: DemoGpu) = DemoGpuDevice(script).apply { setMode(GpuMode.AUTO) }
        fun states(script: DemoGpu) = device(script).let { gpu -> listOf(0L, 1_000L, 3_000L).map { gpu.status(it).state } }
        assertEquals(listOf(GpuState.STARTING, GpuState.ACTIVE, GpuState.ACTIVE), states(DemoGpu.ACTIVE))
        assertEquals(listOf(GpuState.STARTING, GpuState.IDLE, GpuState.IDLE), states(DemoGpu.IDLE))
        assertEquals(listOf(GpuState.STARTING, GpuState.ACTIVE, GpuState.FAILED), states(DemoGpu.DRIVER_FAILURE))
        assertEquals(GpuReason.CHECK_FAILED, device(DemoGpu.CHECK_FAILED).apply { retry() }.info().reason)
        assertEquals(GpuReason.NO_ADAPTER, device(DemoGpu.UNAVAILABLE).info().reason)
        assertEquals(GpuInfo.NOT_BUILT, device(DemoGpu.NOT_BUILT).info())
        assertEquals(DemoGpu.DRIVER_FAILURE, DemoGpu.named("driver_failure"))
        assertNull(DemoGpu.named("nonsense"))
        assertNull(DemoGpu.named(null))
    }

    /** Only what starting a session needs; the GPU calls keep [NativeBindings]' defaults. */
    private object StubBindings : NativeBindings {
        override fun startSearch(request: ByteArray, workers: Int) = 42L
        override fun startResumedSearch(request: ByteArray, resumeFrom: Long, scanLen: Long, workers: Int) = 42L
        override fun availableWorkers() = 1
        override fun poll(handle: Long, maxResults: Int) = byteArrayOf()
        override fun status(handle: Long) = longArrayOf()
        override fun resumeHint(handle: Long) = longArrayOf()
        override fun cancel(handle: Long) = Unit
        override fun close(handle: Long) = Unit
        override fun scoutSeed(request: ByteArray) = byteArrayOf()
        override fun scoutMatches(request: ByteArray, query: ByteArray) = byteArrayOf()
        override fun filterSeeds(request: ByteArray, seeds: LongArray) = byteArrayOf()
    }
}
