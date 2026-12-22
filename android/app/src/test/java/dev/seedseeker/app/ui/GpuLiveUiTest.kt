// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.Context
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import androidx.activity.ComponentActivity
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.lifecycle.Lifecycle
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.GpuAvailability
import dev.seedseeker.app.engine.GpuInfo
import dev.seedseeker.app.engine.GpuMode
import dev.seedseeker.app.engine.GpuReason
import dev.seedseeker.app.engine.GpuState
import dev.seedseeker.app.engine.GpuStatus
import dev.seedseeker.app.engine.NativeSearchSession
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowLooper
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit

/** The live half of the GPU interface: the rate tile, the first-use note, and both inside the whole app. */
@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h800dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class GpuLiveUiTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val engine = FakeEngine()
    private val preferences get() = compose.activity.getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)
    private val active = GpuStatus(GpuState.ACTIVE)
    private val label = "Adreno 640 is ruling out seeds that can't match."

    @After fun cleanUp() = scope.cancel()

    // The rate tile.

    private var screening by mutableStateOf<String?>(label)
    private var preparing by mutableStateOf(false)
    private var refining by mutableStateOf<RefineProgress?>(null)
    private var fontScale by mutableFloatStateOf(1f)

    private fun showPanel() {
        // The live panel never stops moving, so frames are advanced by hand.
        compose.mainClock.autoAdvance = false
        val requirements = BuiltInPresets.all.first().query.requirements
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalDensity provides Density(compose.density.density, fontScale)) {
                    FinderScreen(
                        requirements = requirements,
                        board = RequirementEditor.view(requirements, ResinCondition.of(0, auto = false, ArcaneResinFilter())),
                        maximumDepth = 24, autoApplyTrinket = true, floorRequirements = emptyList(), arcaneResin = 0,
                        arcaneResinFilter = ArcaneResinFilter(), requireBlacksmith = false, excludeBlacksmithRewards = false,
                        wandmakerQuest = null, challenges = 0, presets = emptyList(), compactChips = false,
                        results = emptyList(), foundCount = 3, status = SearchStatus(SearchState.RUNNING, 48_400_000_000, 1L shl 42),
                        seedsPerSecond = 1.24e9, gpuScreening = screening, elapsedSeconds = 263, isSearching = true,
                        isPreparing = preparing, refinePhase = null, refineProgress = refining, error = null,
                        snackbarHostState = SnackbarHostState(), onAbout = {}, onSettings = {}, onSearchSettings = {},
                        onApplyPreset = {}, onSavePreset = {}, onDeletePreset = {}, onEditResin = {}, onRemoveResin = {},
                        onAdd = {}, onEdit = {}, onBoardChange = {}, validationMessage = null, onSearch = {}, onCancel = {},
                        canExportResults = false, canClearResults = false, importNotice = null, onExportResults = {},
                        onImportResults = {}, onImportClipboard = {}, onClearResults = {}, onShareQuery = {},
                        onCopyQuery = { true }, onScoutSeed = {}, bottomBar = {},
                    )
                }
            }
        }
        pump()
    }

    @Test fun theRateTileNamesTheGpuOnlyWhileItIsScreening() {
        showPanel()
        compose.onNodeWithText(GPU_RATE_LABEL).assertIsDisplayed()
        // The description stands in for the tile's texts, so it must say the rate as well.
        compose.onNodeWithContentDescription("1.2B GPU seeds/s. $label").assertIsDisplayed()
        compose.onNodeWithText("seeds/s").assertDoesNotExist()

        for (change in listOf({ screening = null }, { screening = label; preparing = true },
            { preparing = false; refining = RefineProgress(24, 100) })) {
            compose.runOnUiThread(change)
            pump()
            compose.onNodeWithText("seeds/s").assertIsDisplayed()
            compose.onNodeWithText(GPU_RATE_LABEL).assertDoesNotExist()
            compose.onNodeWithContentDescription(label, substring = true).assertDoesNotExist()
        }
        compose.runOnUiThread { refining = null }
        pump()
        compose.onNodeWithText(GPU_RATE_LABEL).assertIsDisplayed()
    }

    @Test fun theGpuLabelFitsAndTheTilesStayEqualAtEveryFontScale() {
        showPanel()
        for (scale in listOf(1f, 1.3f, 2f)) {
            compose.runOnUiThread { fontScale = scale }
            pump()
            screenshot("gpu-tile-$scale")
            var layout: TextLayoutResult? = null
            compose.onNodeWithText(GPU_RATE_LABEL, useUnmergedTree = true).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { action ->
                layout = mutableListOf<TextLayoutResult>().also { action(it) }.single()
            }
            val text = requireNotNull(layout)
            assertTrue("$scale: at most two lines", text.lineCount <= 2)
            // Paragraph metrics are fractional pixels; the measured size rounds to whole pixels.
            assertTrue("$scale: clips vertically", text.multiParagraph.height <= text.size.height + 1f)
            for (line in 0 until text.lineCount) {
                assertTrue("$scale: clips horizontally", text.getLineRight(line) - text.getLineLeft(line) <= text.size.width + 1f)
            }
            assertEquals("$scale: every character is drawn", GPU_RATE_LABEL.length, text.getLineEnd(text.lineCount - 1, visibleEnd = true))
            assertFalse("$scale: cut off", text.didOverflowHeight)
            // Words stay whole: a line break may only replace the space.
            if (text.lineCount == 2) assertEquals("$scale", "GPU ", GPU_RATE_LABEL.substring(0, text.getLineStart(1)))
        }
    }

    // The first-use note.

    private var searching by mutableStateOf(true)
    private var onFinder by mutableStateOf(true)
    private val snackbars = SnackbarHostState()
    private var opened = 0

    private fun showNote(): GpuController {
        val gpu = GpuController(engine, GpuPreference(MemoryPreferences()), scope)
        compose.mainClock.autoAdvance = false
        compose.setContent { GpuIntroNote(gpu, searching, onFinder, snackbars, onSettings = { opened++ }) }
        compose.mainClock.advanceTimeByFrame()
        gpu.sessionOpened()
        return gpu
    }

    private fun advance(millis: Long) {
        compose.mainClock.advanceTimeBy(millis)
        // What the elapsed time changed still has to be recomposed, and its effects started.
        repeat(3) {
            compose.waitForIdle()
            compose.mainClock.advanceTimeByFrame()
        }
    }

    private val note get() = snackbars.currentSnackbarData?.visuals

    private fun set(change: () -> Unit) {
        compose.runOnUiThread(change)
        advance(32)
    }

    @Test fun theNoteWaitsForTwoSteadySecondsOnTheFinder() {
        val gpu = showNote()
        advance(5_000)
        assertNull("not while the GPU is only off", note)
        set { gpu.observe(active) }
        advance(1_500)
        assertNull(note)
        // Each interruption starts the two seconds over.
        val interruptions = listOf<Pair<() -> Unit, () -> Unit>>(
            { gpu.observe(GpuStatus(GpuState.IDLE, GpuReason.LOW_GAIN)) } to { gpu.observe(active) },
            { onFinder = false } to { onFinder = true },
            { searching = false } to { searching = true },
        )
        for ((stop, resume) in interruptions) {
            set(stop)
            advance(3_000)
            assertNull(note)
            set(resume)
            advance(1_500)
            assertNull(note)
        }
        assertFalse(gpu.introSeen)
        advance(600)
        assertEquals(GPU_INTRO_MESSAGE, note?.message)
        assertEquals(GPU_INTRO_ACTION, note?.actionLabel)
        assertEquals(androidx.compose.material3.SnackbarDuration.Long, note?.duration)
        assertTrue(gpu.introSeen)
        // A fast search ends before anyone has read the note.
        set { searching = false }
        assertNotNull(note)
        set { snackbars.currentSnackbarData?.dismiss() }
        advance(5_000)
        assertNull(note)
        assertFalse(gpu.introVisible)
        assertEquals(0, opened)
        set { searching = true }
        advance(5_000)
        assertNull("only ever once", note)
    }

    @Test fun theNoteWaitsForTheAppToBeInFront() {
        val gpu = showNote()
        set { gpu.observe(active) }
        advance(1_500)
        compose.activityRule.scenario.moveToState(Lifecycle.State.STARTED)
        advance(5_000)
        assertNull(note)
        assertFalse(gpu.introSeen)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        advance(32)
        advance(1_500)
        assertNull(note)
        advance(600)
        assertNotNull(note)
    }

    @Test fun theNoteOpensTheSettings() {
        val gpu = showNote()
        set { gpu.observe(active) }
        advance(2_100)
        set { snackbars.currentSnackbarData?.performAction() }
        assertEquals(1, opened)
        assertFalse(gpu.introVisible)
        assertNull(note)
    }

    @Test fun aNewSearchTakesTheNoteDown() {
        val gpu = showNote()
        set { gpu.observe(active) }
        advance(2_100)
        assertNotNull(note)
        set { gpu.reset() }
        assertNull(note)
        assertFalse(gpu.introVisible)
    }

    @Test fun theNoteNeverAppearsWithoutAnActiveGpu() {
        val gpu = showNote()
        for (state in GpuState.entries - GpuState.ACTIVE) {
            set { gpu.observe(GpuStatus(state)) }
            advance(3_000)
            assertNull("$state", note)
        }
        assertFalse(gpu.introSeen)
    }

    // The whole app.

    private lateinit var controller: SearchController

    private fun showApp() {
        preferences.edit().clear().commit()
        compose.mainClock.autoAdvance = false
        controller = SearchController(engine, object : SearchCheckpointStore {
            override fun load() = SearchSnapshot()
            override fun save(snapshot: SearchSnapshot) {}
        }, scope, GpuController(engine, GpuPreference(preferences), scope), startService = { controller.runPending() })
        compose.setContent {
            SeedSeekerTheme { SeedFinderApp(engine, controller, fakeLatestVersion = BuildConfig.VERSION_NAME) }
        }
        waitUntil("the saved search to load") { controller.ready }
    }

    /** Polls and engine calls run in real time, frames by hand. */
    private fun waitUntil(what: String, condition: () -> Boolean) {
        val deadline = System.nanoTime() + 10_000_000_000
        while (!condition()) {
            assertTrue("Timed out waiting for $what", System.nanoTime() < deadline)
            Thread.sleep(10)
            pump(2)
        }
        pump()
    }

    /** Scrolling to a node never ends while frames are advanced by hand, so this acts on it wherever it is. */
    private fun click(text: String) = compose.onNodeWithText(text).performSemanticsAction(SemanticsActions.OnClick)

    private fun shows(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    @Test fun aSpedUpSearchIsTaggedIntroducedOnceAndSwitchableWhileItRuns() {
        engine.gpu = active
        showApp()
        assertEquals("nothing probes the GPU at launch", listOf<String>(), engine.calls)
        compose.onNodeWithText("Search").performClick()
        waitUntil("the tag") { shows(GPU_RATE_LABEL) }
        waitUntil("the device name") { controller.gpu.info.state == GpuAvailability.READY }
        compose.onNodeWithContentDescription(label, substring = true).assertExists()
        waitUntil("the note") { shows(GPU_INTRO_MESSAGE) }
        screenshot("gpu-note")
        assertTrue(GpuPreference(preferences).isIntroSeen())

        compose.onNodeWithText("Settings").performClick()
        waitUntil("the settings") { shows("Adreno 640 · speeding up this search") }
        assertFalse(controller.gpu.introVisible)
        engine.gpu = GpuStatus.OFF
        engine.calls.clear()
        click(GPU_SETTING_TITLE)
        waitUntil("the mode change") { engine.calls.take(1) == listOf("mode OFF") }
        assertFalse(GpuPreference(preferences).isEnabled())
        assertFalse(shows("Adreno 640 · speeding up this search"))
        assertTrue("the search goes on", controller.isSearching)

        compose.onNodeWithContentDescription("Back").performClick()
        waitUntil("the finder") { shows("seeds/s") }
        assertFalse(shows(GPU_RATE_LABEL))
        assertFalse("introduced once", shows(GPU_INTRO_MESSAGE))
        stopSearch()
    }

    @Test fun anUnavailableGpuChangesNothingButItsSettingsRow() {
        engine.info = GpuInfo(GpuAvailability.UNAVAILABLE, GpuReason.NO_ADAPTER)
        engine.gpu = GpuStatus(GpuState.UNAVAILABLE, GpuReason.NO_ADAPTER)
        showApp()
        compose.onNodeWithText("Search").performClick()
        waitUntil("the rate") { controller.seedsPerSecond > 0 && shows("seeds/s") }
        assertFalse(shows(GPU_RATE_LABEL))
        compose.onNodeWithContentDescription("Show requirements").performClick()
        pump()
        click("Search settings")
        waitUntil("the reason") { shows("No supported graphics chip found.") }
        compose.onNodeWithText(GPU_SETTING_TITLE).assertIsNotEnabled().assertIsOff()
        assertTrue("the saved choice is kept", GpuPreference(preferences).isEnabled())
        stopSearch()
    }

    private fun stopSearch() {
        compose.runOnUiThread { controller.stop() }
        waitUntil("the search to stop") { !controller.isSearching }
    }

    /** The search polls on the main looper, whose clock only moves when it is told to. */
    private fun pump(frames: Int = 60) = repeat(frames) {
        compose.mainClock.advanceTimeByFrame()
        ShadowLooper.idleMainLooper(16, TimeUnit.MILLISECONDS)
    }

    private fun screenshot(name: String) {
        System.setProperty("robolectric.pixelCopyRenderMode", "hardware")
        val window = compose.activity.window
        val bitmap = Bitmap.createBitmap(window.decorView.width, window.decorView.height, Bitmap.Config.ARGB_8888)
        var result: Int? = null
        compose.activity.runOnUiThread { PixelCopy.request(window, bitmap, { result = it }, Handler(Looper.getMainLooper())) }
        repeat(50) { if (result == null) ShadowLooper.idleMainLooper() }
        assertEquals(PixelCopy.SUCCESS, result)
        val output = File("build/outputs/gpu-ui/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private class FakeEngine : NativeSeedFinder by DemoNativeSeedFinder() {
        /** Engine calls come from worker threads. */
        val calls = CopyOnWriteArrayList<String>()
        @Volatile var gpu = GpuStatus.OFF
        @Volatile var info = GpuInfo(GpuAvailability.READY, GpuReason.NONE, "Adreno 640", "vulkan")
        override fun impossibilityReason(request: SearchRequest): String? = null
        override fun gpuSetMode(mode: GpuMode): Boolean { calls += "mode $mode"; return true }
        override fun gpuInfo(): GpuInfo { calls += "info"; return info }
        override fun startSearch(request: SearchRequest, workers: Int): NativeSearchSession = object : NativeSearchSession {
            private val startedAt = System.nanoTime()
            @Volatile private var cancelled = false
            override fun poll(maxResults: Int) = SearchBatch(emptyList())
            override fun status() = SearchStatus(if (cancelled) SearchState.CANCELLED else SearchState.RUNNING,
                (System.nanoTime() - startedAt) / 1_000, TOTAL)
            override fun gpuStatus() = gpu
            override fun resumeHint() = ResumeHint(0, TOTAL)
            override fun cancel() { cancelled = true }
            override fun close() = Unit
        }
        private companion object { const val TOTAL = 5_429_503_678_976L }
    }
}
