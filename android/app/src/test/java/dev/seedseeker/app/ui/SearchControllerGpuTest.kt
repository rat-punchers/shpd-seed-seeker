// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuReason
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus
import dev.seedseeker.app.engine.NativeSearchSession
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.GpuPreference
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.MemoryPreferences
import dev.seedseeker.app.model.ResumeHint
import dev.seedseeker.app.model.SearchBatch
import dev.seedseeker.app.model.SearchRequest
import dev.seedseeker.app.model.SearchState
import dev.seedseeker.app.model.SearchStatus
import dev.seedseeker.app.model.SeedResult
import dev.seedseeker.app.model.toPresetQuery
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a search tells the GPU state, and what the GPU can never do to a search. */
@OptIn(ExperimentalCoroutinesApi::class)
class SearchControllerGpuTest {
    init { PackagedCatalog.install() }
    private val request = SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1)))
    private val starting = GpuStatus(GpuState.STARTING)
    private val active = GpuStatus(GpuState.ACTIVE)

    @Test fun checkpointsKeepTheStatusAndTheLiveFigures() = runTest {
        val fixture = fixture()
        // Every session starts over, as the native ones do.
        fixture.engine.gpu = { elapsed -> if (elapsed < 500) starting else active }
        fixture.search()
        assertEquals(starting, fixture.gpu.status)
        assertEquals("the engine is asked about the GPU once the search starts", 1, fixture.engine.infoCalls)
        advanceTimeBy(1_000)
        assertEquals(active, fixture.gpu.status)
        val seen = mutableSetOf<Any>()
        while (fixture.engine.sessions.size < 3) {
            advanceTimeBy(10)
            seen += fixture.gpu.status
            seen += fixture.controller.isPreparing
            assertTrue(fixture.controller.seedsPerSecond > 0)
        }
        advanceTimeBy(1_000)
        assertEquals("neither the tag nor the rate blinks", setOf<Any>(active, false), seen)
        fixture.finish()
        assertEquals("kept for the last search", active, fixture.gpu.status)
        fixture.scope.cancel()
    }

    @Test fun aNewSearchAClearAndAnImportEachForgetTheStatus() = runTest {
        val fixture = fixture()
        fixture.engine.gpu = { active }
        fun runOnce() {
            fixture.search()
            fixture.finish()
            assertEquals(active, fixture.gpu.status)
            fixture.gpu.showIntro()
        }
        runOnce()
        assertTrue(fixture.gpu.introVisible)
        fixture.controller.clear()
        assertEquals(GpuStatus.OFF, fixture.gpu.status)
        assertFalse(fixture.gpu.introVisible)
        runOnce()
        fixture.controller.importResults(request.toPresetQuery(), listOf(SeedResult("BBB-BBB-BBB", 1)), null)
        assertEquals(GpuStatus.OFF, fixture.gpu.status)
        fixture.controller.clear()
        runOnce()
        fixture.controller.clearDisplayedResults()
        assertEquals(GpuStatus.OFF, fixture.gpu.status)
        runOnce()
        fixture.controller.start(request, 1)
        runCurrent()
        assertEquals("before its first session opens", GpuStatus.OFF, fixture.gpu.status)
        fixture.scope.cancel()
    }

    @Test fun anImpossibleQueryIsNotANewSearch() = runTest {
        val fixture = fixture()
        fixture.engine.gpu = { active }
        fixture.search()
        fixture.finish()
        fixture.engine.impossible = "No seed can do this."
        fixture.controller.start(request, 1)
        runCurrent()
        assertFalse(fixture.controller.isSearching)
        assertEquals(active, fixture.gpu.status)
        fixture.scope.cancel()
    }

    @Test fun gpuFailuresAndErrorsNeverReachTheSearch() = runTest {
        val fixture = fixture()
        val failed = GpuStatus(GpuState.FAILED, GpuReason.DEVICE_LOST)
        fixture.engine.gpu = { elapsed ->
            when {
                elapsed < 300 -> active
                elapsed < 600 -> failed
                else -> throw UnsatisfiedLinkError("gpuStatus")
            }
        }
        fixture.search()
        advanceTimeBy(2_000)
        assertEquals("an unreadable status leaves the last one", failed, fixture.gpu.status)
        assertTrue(fixture.controller.isSearching)
        assertEquals(SearchState.RUNNING, fixture.controller.snapshot.status?.state)
        assertNull(fixture.controller.snapshot.error)
        fixture.finish()
        assertEquals(listOf("AAA-AAA-AAA"), fixture.controller.snapshot.results.map { it.seed })
        assertEquals(SearchState.CANCELLED, fixture.controller.snapshot.status?.state)
        assertNull(fixture.controller.snapshot.error)
        fixture.scope.cancel()
    }

    @Test fun checkpointsHoldNoGpuState() = runTest {
        val fixture = fixture()
        fixture.engine.gpu = { active }
        fixture.search()
        advanceTimeBy(15_400)
        assertTrue(fixture.engine.sessions.size > 1)
        val saved = SearchCheckpointCodec.encode(fixture.saved()).toString()
        assertTrue(saved, saved.contains("\"pending\""))
        assertFalse(saved, saved.contains("gpu", ignoreCase = true))
        fixture.scope.cancel()
    }

    @Test fun theRateIsMeasuredBetweenChangesOfTheCount() = runTest {
        val fixture = fixture()
        // The count moves every 900 ms, ten times less often than it is polled.
        fixture.engine.scanned = { elapsed -> elapsed / 900 * 900_000 }
        fixture.search()
        advanceTimeBy(5_000)
        assertEquals(1_000_000.0, fixture.controller.seedsPerSecond, 1.0)
        fixture.engine.scanned = { 4_500_000 }
        advanceTimeBy(3_000)
        assertEquals("kept while nothing changes", 1_000_000.0, fixture.controller.seedsPerSecond, 1.0)
        fixture.scope.cancel()
    }

    private fun TestScope.fixture(): Fixture {
        val dispatcher = StandardTestDispatcher(testScheduler)
        val scope = CoroutineScope(SupervisorJob() + dispatcher)
        val engine = FakeEngine { testScheduler.currentTime }
        val gpu = GpuController(engine, GpuPreference(MemoryPreferences()), scope, dispatcher)
        var saved = SearchSnapshot()
        val store = object : SearchCheckpointStore {
            override fun load() = saved
            override fun save(snapshot: SearchSnapshot) { saved = snapshot }
        }
        val controller = SearchController(engine, store, scope, gpu, {}, dispatcher, dispatcher, now = { testScheduler.currentTime })
        runCurrent()
        return Fixture(this, scope, engine, gpu, controller) { saved }
    }

    private inner class Fixture(
        val test: TestScope, val scope: CoroutineScope, val engine: FakeEngine,
        val gpu: GpuController, val controller: SearchController, val saved: () -> SearchSnapshot,
    ) {
        fun search() {
            controller.start(request, 1)
            controller.runPending()
            test.runCurrent()
            assertTrue(controller.isSearching)
        }

        fun finish() {
            controller.stop()
            test.advanceTimeBy(1_000)
            assertFalse(controller.isSearching)
        }
    }

    private class FakeEngine(private val now: () -> Long) : NativeSeedFinder by DemoNativeSeedFinder() {
        var impossible: String? = null
        var infoCalls = 0
        /** By the time the session has been open. */
        var gpu: (Long) -> GpuStatus = { GpuStatus.OFF }
        var scanned: (Long) -> Long = { it * 1_000 }
        val sessions = mutableListOf<NativeSearchSession>()
        override fun impossibilityReason(request: SearchRequest) = impossible
        override fun gpuInfo() = GpuInfo.UNKNOWN.also { infoCalls++ }
        override fun startSearch(request: SearchRequest, workers: Int) = open()
        override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int) = open()

        private fun open(): NativeSearchSession {
            val openedAt = now()
            return object : NativeSearchSession {
                private var cancelled = false
                override fun poll(maxResults: Int) = SearchBatch(listOf(SeedResult("AAA-AAA-AAA", 1)))
                override fun status() = SearchStatus(
                    if (cancelled) SearchState.CANCELLED else SearchState.RUNNING, scanned(now() - openedAt), 1L shl 40)
                override fun gpuStatus() = gpu(now() - openedAt)
                override fun resumeHint() = ResumeHint(100, 1L shl 39)
                override fun cancel() { cancelled = true }
                override fun close() = Unit
            }.also { sessions += it }
        }
    }
}
