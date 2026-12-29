// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.JniNativeSeedFinder
import dev.seedseeker.app.engine.NativeSearchSession
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.*
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class RediscoveredRecipeTest {
    @Test fun cancelledGrimSearchResumesWithItsConfirmedRecipeAndKeepsTheOriginalRingWorld() = runTest {
        PackagedCatalog.install()
        val ring = SearchRequest(listOf(ItemRequirement(
            key = 1, item = null, upgrade = 0, kind = ItemKind.RING, upgradeMatch = UpgradeMatch.ANY,
        )), maximumDepth = 19)
        val grim = SearchRequest(listOf(ItemRequirement(
            key = 1, item = null, upgrade = 0, kind = ItemKind.WEAPON, upgradeMatch = UpgradeMatch.ANY,
            effect = EffectFilter.named("Grim"),
        )), maximumDepth = 19, autoApplyTrinket = true)
        val original = SeedResult("SRU-YSU-QHS", 1)
        val confirmed = original.copy(selectedTrinket = "parchment_scrap")
        val matcher = JniNativeSeedFinder()
        assertTrue(matcher.filterRecipes(grim, ring, listOf(original)).isEmpty())
        assertEquals(listOf(confirmed), matcher.filterRecipes(grim, grim, listOf(confirmed)))

        // Use the real matcher for every pool check. A controlled scan delivers the
        // new recipe once and leaves a window entirely past the rediscovered seed.
        val resumes = mutableListOf<ResumeHint>()
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun filterRecipes(request: SearchRequest, base: SearchRequest, recipes: List<SeedResult>) =
                matcher.filterRecipes(request, base, recipes)
            override fun startSearch(request: SearchRequest, workers: Int) = object : NativeSearchSession {
                private var cancelled = false
                override fun poll(maxResults: Int) = SearchBatch(if (request == grim && !cancelled) listOf(confirmed) else emptyList())
                override fun status() = SearchStatus(when {
                    cancelled -> SearchState.CANCELLED
                    request == grim -> SearchState.RUNNING
                    else -> SearchState.COMPLETED
                }, 1, 2)
                override fun resumeHint() = if (cancelled) ResumeHint(100, 1) else ResumeHint(101, 0)
                override fun cancel() { cancelled = true }
                override fun close() = Unit
            }
            override fun startResumedSearch(request: SearchRequest, resumeFrom: Long, scanLen: Long, workers: Int): NativeSearchSession {
                resumes += ResumeHint(resumeFrom, scanLen)
                return object : NativeSearchSession {
                    override fun poll(maxResults: Int) = SearchBatch(emptyList())
                    override fun status() = SearchStatus(SearchState.COMPLETED, 1, 1)
                    override fun resumeHint() = ResumeHint(101, 0)
                    override fun cancel() = Unit
                    override fun close() = Unit
                }
            }
        }
        var saved = SearchSnapshot()
        val dispatcher = StandardTestDispatcher(testScheduler)
        fun controller() = SearchController(
            engine, object : SearchCheckpointStore {
                override fun load() = saved
                override fun save(snapshot: SearchSnapshot) {
                    saved = SearchCheckpointCodec.decode(SearchCheckpointCodec.encode(snapshot))
                }
            }, this, GpuController(engine, GpuPreference(MemoryPreferences()), this, dispatcher),
            startService = {}, workerDispatcher = dispatcher, ioDispatcher = dispatcher,
        )
        val first = controller()
        runCurrent()
        first.importResults(ring.toPresetQuery(), listOf(original), TargetState(ring, listOf(original)))
        first.start(grim, 1)
        first.runPending()
        runCurrent()
        assertEquals(listOf(confirmed), first.snapshot.results)
        first.stop()
        advanceUntilIdle()
        assertEquals(SearchState.CANCELLED, saved.status?.state)
        assertEquals(listOf(confirmed), saved.lastRun?.results)

        val restored = controller()
        runCurrent()
        restored.start(grim, 1)
        restored.runPending()
        advanceUntilIdle()
        assertEquals(listOf(ResumeHint(100, 1)), resumes)
        assertEquals(listOf(confirmed), restored.snapshot.results)
        assertEquals(listOf(original), restored.snapshot.target?.results)
        assertEquals(ring, restored.snapshot.target?.sources?.get(original.seed))

        restored.start(ring, 1)
        restored.runPending()
        advanceUntilIdle()
        assertEquals(listOf(original), restored.snapshot.results)
        assertEquals(1, resumes.size)
    }
}
