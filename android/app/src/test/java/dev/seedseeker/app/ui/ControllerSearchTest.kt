// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.NativeSearchSession
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.*
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ControllerSearchTest {
    @Test fun disconnectDuringPreparationCannotStartALateLocalSession() = runTest {
        PackagedCatalog.install()
        val dispatcher = StandardTestDispatcher(testScheduler)
        val fake = FakeController()
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {}
        val search = SearchController(
            engine, object : SearchCheckpointStore {
                override fun load() = SearchSnapshot()
                override fun save(snapshot: SearchSnapshot) { assertNull(snapshot.pending) }
            }, this, GpuController(engine, GpuPreference(MemoryPreferences()), this, dispatcher),
            startService = { fail("Disconnected search started a service") },
            workerDispatcher = dispatcher, ioDispatcher = dispatcher, clusterCommand = fake::command,
        )
        runCurrent()
        search.cluster.connect(HostLink().apply { paste(FakeController.HOST) })
        search.start(SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1))), 2)
        assertTrue(search.isPreparing)
        search.cluster.disconnect()
        advanceUntilIdle()
        assertFalse(search.isSearching)
        assertNull(search.snapshot.pending)
        assertEquals(listOf("control", "disconnect"), fake.types)
    }

    @Test fun waitingAcrossTwoCheckpointsKeepsTheLeaseButSavesVerifiedRecipesAndZeroRate() = runTest {
        PackagedCatalog.install()
        val request = SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1)))
        val result = SeedResult("AAA-AAA-AAA", 1, "mossy_clump")
        val dispatcher = StandardTestDispatcher(testScheduler)
        val fake = FakeController().apply { state = "online"; searching = true }
        val saves = mutableListOf<SearchSnapshot>()
        val store = object : SearchCheckpointStore {
            override fun load() = SearchSnapshot()
            override fun save(snapshot: SearchSnapshot) { saves += snapshot }
        }
        var opens = 0
        var cancelled = false
        var closed = false
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun startSearch(request: SearchRequest, workers: Int): NativeSearchSession {
                opens++
                return object : NativeSearchSession {
                    override fun poll(maxResults: Int) = SearchBatch(listOf(result))
                    override fun status() = SearchStatus(if (cancelled) SearchState.CANCELLED else SearchState.RUNNING, 50, 1000)
                    override fun resumeHint(): ResumeHint {
                        check(cancelled) { "A live cursor is unsafe" }
                        return ResumeHint(12, 988)
                    }
                    override fun cancel() { cancelled = true }
                    override fun close() { closed = true }
                }
            }
            override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int): NativeSearchSession =
                error("Reopening the native session would reset the stalled worker's timeout")
        }
        val search = SearchController(
            engine, store, this, GpuController(engine, GpuPreference(MemoryPreferences()), this, dispatcher),
            startService = {}, workerDispatcher = dispatcher, ioDispatcher = dispatcher,
            now = { testScheduler.currentTime }, clusterCommand = fake::command,
        )
        runCurrent()
        search.cluster.poll()
        search.start(request, 2)
        search.runPending()
        runCurrent()
        assertEquals(442.75, search.seedsPerSecond, 0.0)
        fake.local = false
        fake.peer!!.put("enabled", false)
        search.cluster.poll()
        assertEquals(0.0, search.seedsPerSecond, 0.0) // Before waiting reaches the next snapshot.
        fake.waiting = true
        fake.peer!!.put("enabled", true)
        search.cluster.poll()
        assertEquals(0.0, search.seedsPerSecond, 0.0)
        advanceTimeBy(31_000)
        runCurrent()
        assertTrue(search.isSearching)
        assertEquals(1, opens)
        assertFalse(cancelled)
        assertFalse(closed)
        assertTrue(saves.size >= 3)
        assertTrue(saves.all { it.pending == null })
        assertEquals(listOf(result), saves.last().results)
        assertEquals(listOf(result), saves.last().target?.results)
        assertEquals(SearchState.CANCELLED, saves.last().status?.state)
        assertEquals(SearchState.RUNNING, search.snapshot.status?.state)
        fake.waiting = false
        fake.local = true
        search.cluster.poll()
        assertEquals(442.75, search.seedsPerSecond, 0.0)
        search.stop()
        advanceUntilIdle()
        assertTrue(search.cluster.status.active)
        assertFalse(search.isSearching)
        assertTrue(cancelled && closed)
        assertEquals(12L, saves.last().lastRun?.resumeFrom)
        assertEquals(988L, saves.last().lastRun?.remaining)
    }

    @Test fun controllerTakeoverBetweenCappedSessionsNeverContinuesLocally() = runTest {
        PackagedCatalog.install()
        val request = SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1)))
        val dispatcher = StandardTestDispatcher(testScheduler)
        val fake = FakeController().apply { state = "online"; searching = true }
        var saved = SearchSnapshot()
        var resumed = false
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun startSearch(request: SearchRequest, workers: Int) = object : NativeSearchSession {
                override fun poll(maxResults: Int) = SearchBatch(emptyList())
                override fun status() = SearchStatus(SearchState.COMPLETED, 100, 1000)
                override fun resumeHint() = ResumeHint(100, 900)
                override fun cancel() = Unit
                override fun close() { fake.state = "error" }
            }
            override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int): NativeSearchSession {
                resumed = true
                error("A new local session must never start")
            }
        }
        val search = SearchController(
            engine, object : SearchCheckpointStore {
                override fun load() = SearchSnapshot()
                override fun save(snapshot: SearchSnapshot) { saved = snapshot }
            }, this, GpuController(engine, GpuPreference(MemoryPreferences()), this, dispatcher),
            startService = {}, workerDispatcher = dispatcher, ioDispatcher = dispatcher,
            clusterCommand = fake::command,
        )
        runCurrent()
        search.cluster.poll()
        search.start(request, 2)
        search.runPending()
        advanceUntilIdle()
        assertFalse(resumed)
        assertFalse(search.isSearching)
        assertNull(saved.pending)
        assertEquals(SearchState.CANCELLED, saved.status?.state)
        assertEquals(100L, saved.lastRun?.resumeFrom)
    }

    @Test fun nativeCancellationBetweenControllerPollsKeepsResultsAndWaitsForExplicitResume() = runTest {
        PackagedCatalog.install()
        val request = SearchRequest(listOf(ItemRequirement(1, ItemCatalog.wands.first(), 1)))
        val result = SeedResult("AAA-AAA-AAA", 1, "mossy_clump")
        val dispatcher = StandardTestDispatcher(testScheduler)
        var saved = SearchSnapshot()
        val store = object : SearchCheckpointStore {
            override fun load() = saved
            override fun save(snapshot: SearchSnapshot) { saved = snapshot }
        }
        val windows = mutableListOf<ResumeHint>()
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun startSearch(request: SearchRequest, workers: Int) = object : NativeSearchSession {
                override fun poll(maxResults: Int) = SearchBatch(listOf(result))
                override fun status() = SearchStatus(SearchState.CANCELLED, 100, 1000)
                override fun resumeHint() = ResumeHint(100, 900)
                override fun cancel() = Unit
                override fun close() = Unit
            }
            override fun filterRecipes(request: SearchRequest, base: SearchRequest, recipes: List<SeedResult>) = recipes
            override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int): NativeSearchSession {
                windows += ResumeHint(resumeFrom, scanLen)
                return object : NativeSearchSession {
                    override fun poll(maxResults: Int) = SearchBatch(emptyList())
                    override fun status() = SearchStatus(SearchState.COMPLETED, scanLen, scanLen)
                    override fun resumeHint() = ResumeHint(1000, 0)
                    override fun cancel() = Unit
                    override fun close() = Unit
                }
            }
        }
        val search = SearchController(
            engine, store, this, GpuController(engine, GpuPreference(MemoryPreferences()), this, dispatcher),
            startService = {}, workerDispatcher = dispatcher, ioDispatcher = dispatcher,
        )
        runCurrent()
        search.start(request, 2)
        search.runPending()
        advanceUntilIdle()
        assertFalse(search.isSearching)
        assertEquals(SearchState.CANCELLED, saved.status?.state)
        assertNull(saved.pending)
        assertEquals(listOf(result), saved.results)
        assertTrue(windows.isEmpty())

        search.start(request, 2)
        search.runPending()
        advanceUntilIdle()
        assertEquals(listOf(ResumeHint(100, 900)), windows)
        assertEquals(SearchState.COMPLETED, saved.status?.state)
        assertEquals(listOf(result), saved.results)
    }
}
