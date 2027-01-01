// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.Context
import android.graphics.Bitmap
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.remember
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.core.view.WindowCompat
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.ui.theme.enableSeedSeekerBars
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import java.io.File

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class AdaptiveFinderTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    private lateinit var controller: SearchController
    private val preferences get() = compose.activity.getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)

    private fun show(saved: SearchSnapshot = SearchSnapshot()) {
        preferences.edit().clear().commit()
        compose.setContent {
            val scope = rememberCoroutineScope()
            val engine = remember { DemoNativeSeedFinder() }
            controller = remember {
                SearchController(engine, object : SearchCheckpointStore {
                    override fun load() = saved
                    override fun save(snapshot: SearchSnapshot) {}
                }, scope, GpuController(engine, GpuPreference(preferences), scope), startService = {})
            }
            SeedSeekerTheme { SeedFinderApp(engine, controller, fakeLatestVersion = BuildConfig.VERSION_NAME) }
        }
        compose.waitUntil { ::controller.isInitialized && controller.ready }
        compose.waitForIdle()
    }

    private fun capture(name: String, window: Window = compose.activity.window) {
        if (System.getenv("SEEDSEEKER_SHOWCASE") != "1") return
        val bitmap = compose.captureWindow(window)
        val output = File("build/outputs/showcase/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun catalogSearchCrossesFamiliesAndChangesTheBoardOnlyOnSave() {
        show()
        val prior = PresetStorage(preferences).loadCurrentQuery()
        fun choose() {
            compose.onNodeWithContentDescription("Add requirement").performClick()
            compose.onNodeWithContentDescription("Find an item").performClick()
            compose.onNodeWithText("Search all items").performTextInput("wealth ring")
            capture("catalog-global", requireNotNull(ShadowDialog.getLatestDialog().window))
            compose.onNodeWithText("Ring of Wealth", ignoreCase = true).performClick()
            compose.onNodeWithText("Details").assertIsDisplayed()
        }
        choose()
        compose.onNodeWithText("Close").performClick()
        compose.runOnIdle { assertEquals(prior, PresetStorage(preferences).loadCurrentQuery()) }
        choose()
        compose.onNode(hasText("Add") and hasAnyAncestor(isDialog())).performClick()
        compose.runOnIdle { assertEquals("ring_wealth", PresetStorage(preferences).loadCurrentQuery()!!.requirements.last().item?.id) }
    }

    @Test fun catalogSearchAlsoOffersThrownWeaponsWhileBrowsingMelee() {
        val initial = RequirementEditor.open(emptyList(), offerResin = true)
        val weapon = RequirementEditor.change(initial.draft, SheetChange.category("weapon"))
        val melee = RequirementEditor.change(weapon.draft, SheetChange.weaponType("melee"))
        val options = CatalogSearch(melee).matching("")
        assertTrue(options.any { it.item.weaponClass == WeaponClass.MELEE })
        assertTrue(options.any { it.item.weaponClass == WeaponClass.THROWN })
        assertEquals(options.size, options.map { it.item.id }.distinct().size)
        assertEquals("melee", melee.form.weaponType.value)
    }

    @Test fun presetsFindItemsAndProtectUserSaves() {
        show()
        fun tap(label: String) = compose.onNodeWithText(label).performClick()
        fun delete() = compose.onNodeWithContentDescription("Delete Wand run").assertIsDisplayed().performClick()
        tap("Presets")
        compose.onNodeWithText("Name or item").performTextInput("disintegration")
        tap("DISINTEGRATE")
        tap("Cancel")
        fun save() {
            tap("Save current query")
            compose.onNodeWithText("New preset name").performTextInput("Wand run")
            tap("Save")
        }
        save()
        save()
        compose.onNodeWithText("Replace preset?").assertIsDisplayed()
        compose.onAllNodesWithText("Cancel").onLast().performClick()
        tap("Cancel")
        delete()
        tap("Cancel")
        delete()
        tap("Delete")
        compose.onNodeWithContentDescription("Delete Wand run").assertDoesNotExist()
        tap("Done")
    }

    @Test fun licenseSearchPreservesTheAttributionsAndFullLicense() {
        show()
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("About & licenses").performClick()
        compose.onNodeWithText("Copy build details").assertIsDisplayed()
        compose.onNodeWithText("Read full license").performScrollTo().performClick()
        compose.onNodeWithText("Find in license").performTextInput("warranty")
        compose.onNodeWithText("matching paragraph", substring = true).assertIsDisplayed()
        capture("license", requireNotNull(ShadowDialog.getLatestDialog().window))
        compose.onNodeWithContentDescription("Clear search").performClick()
        compose.onNodeWithText("GNU GENERAL PUBLIC LICENSE", substring = true).assertIsDisplayed()
        compose.onNodeWithContentDescription("Close license").performClick()
        compose.onNodeWithText("Read full license").assertIsDisplayed()
    }

    @Test fun onlySearchSettingsEditsTheSavedDepth() {
        show()
        compose.onNodeWithContentDescription("Add requirement").assertIsDisplayed()
        compose.onNodeWithContentDescription("Show results").assertIsDisplayed()
        compose.onNodeWithText("Search").assertIsEnabled()
        capture("finder-launch")
        compose.onNodeWithText("Search through").assertDoesNotExist()
        compose.onNodeWithText("Sewers").assertDoesNotExist()
        compose.onNodeWithText("Search settings").assertIsDisplayed().performClick()
        compose.onNodeWithText("Choose floor", substring = true).performClick()
        compose.onNodeWithContentDescription("Floor 20").performClick()
        compose.runOnIdle { assertEquals(20, PresetStorage(preferences).loadCurrentQuery()!!.maximumDepth) }
        compose.onNodeWithText("Choose floor", substring = true).performClick()
        compose.onNodeWithContentDescription("Floor 20").assertIsSelected()
        for (boss in EMPTY_BOSS_FLOORS) compose.onNodeWithContentDescription("Floor $boss").assertDoesNotExist()
        capture("finder-depths", requireNotNull(ShadowDialog.getLatestDialog().window))
        compose.onNodeWithContentDescription("Floor 12").performClick()
        compose.onNodeWithContentDescription("Back").performClick()
        compose.onNodeWithText("≤ floor 12", substring = true).assertIsDisplayed()
        compose.runOnIdle { assertEquals(12, PresetStorage(preferences).loadCurrentQuery()!!.maximumDepth) }
    }

    @Test @Config(qualifiers = "w360dp-h800dp-night-xhdpi")
    fun darkSystemUsesBrightIconsAndTheSameFloorControls() {
        compose.runOnUiThread {
            val window = compose.activity.window
            val controller = WindowCompat.getInsetsController(window, window.decorView)
            controller.isAppearanceLightStatusBars = true
            controller.isAppearanceLightNavigationBars = true
            compose.activity.enableSeedSeekerBars()
            assertFalse(controller.isAppearanceLightStatusBars)
            assertFalse(controller.isAppearanceLightNavigationBars)
        }
        show()
        capture("finder-dark")
        compose.onNodeWithText("Search settings").performClick()
        compose.onNodeWithText("Choose floor", substring = true).performClick()
        compose.onNodeWithContentDescription("Floor 4").performClick()
        compose.onNodeWithText("Choose floor · Sewers").performClick()
        compose.onNodeWithContentDescription("Floor 4").assertIsSelected()
        capture("finder-depths-dark", requireNotNull(ShadowDialog.getLatestDialog().window))
    }

    @Test @Config(qualifiers = "w360dp-h640dp-notnight-xhdpi")
    fun lightSystemKeepsLightBarIconsAndOnlyTheToolbarPresetEntry() {
        compose.runOnUiThread {
            val window = compose.activity.window
            val controller = WindowCompat.getInsetsController(window, window.decorView)
            controller.isAppearanceLightStatusBars = true
            controller.isAppearanceLightNavigationBars = true
            compose.activity.enableSeedSeekerBars()
            assertFalse(controller.isAppearanceLightStatusBars)
            assertFalse(controller.isAppearanceLightNavigationBars)
        }
        show()
        capture("finder-compact")
        compose.onNodeWithText("Quick presets").assertDoesNotExist()
        compose.onNodeWithContentDescription("Preview ", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Search settings").assertIsDisplayed()
        compose.onNodeWithText("Search").assertIsDisplayed()
        compose.onNodeWithContentDescription("Presets").performClick()
        compose.onNodeWithText("DISINTEGRATE").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.6f)
    fun largeTypePreservesTheOriginalPaletteAndAccessibleFloorTargets() {
        val depth = mutableIntStateOf(12)
        compose.setContent {
            SeedSeekerTheme {
                assertEquals(Color(0xFF1B1D23), MaterialTheme.colorScheme.background)
                assertEquals(Color(0xFFFFFF55), MaterialTheme.colorScheme.tertiary)
                assertEquals(Color(0xFF56BD52), MaterialTheme.colorScheme.primary)
                FloorSheet("Search through floor", FLOOR_LIMIT_OPTIONS, depth.intValue,
                    onSelect = { depth.intValue = it }, onDismiss = {})
            }
        }
        for ((region, last) in listOf("Demon Halls" to 24, "Sewers" to 4)) {
            compose.onNodeWithText(region).assertExists()
            val button = compose.onNodeWithContentDescription("Floor $last")
            button.performScrollTo().assertIsDisplayed().performClick().assertIsSelected()
            val bounds = button.getUnclippedBoundsInRoot()
            assertTrue(bounds.right - bounds.left >= 48.dp && bounds.bottom - bounds.top >= 48.dp)
            compose.runOnIdle { assertEquals(last, depth.intValue) }
        }
    }

    @Test fun previewDoesNotReplaceADraftUntilConfirmed() {
        show()
        val original = PresetStorage(preferences).loadCurrentQuery()
        compose.onNodeWithText("Quick presets").assertDoesNotExist()
        compose.onNodeWithText("Presets").performClick()
        val open = compose.onNodeWithText("DISINTEGRATE")
        open.performClick()
        compose.onNodeWithText("Cancel").performClick()
        compose.runOnIdle { assertEquals(original, PresetStorage(preferences).loadCurrentQuery()) }
        open.performClick()
        compose.onNodeWithText("Use preset").performClick()
        compose.runOnIdle {
            val applied = PresetStorage(preferences).loadCurrentQuery()!!
            assertEquals(19, applied.maximumDepth)
            assertEquals("wand_disintegration", applied.requirements.first().item?.id)
        }
    }

    @Test fun theResultBadgeShowsTheExactTotalAtTheSearchLimit() {
        show(SearchSnapshot(results = List(1_024) { index ->
            val suffix = CharArray(3) { place ->
                'A' + (index / listOf(676, 26, 1)[place]) % 26
            }
            SeedResult("AAA-AAA-${suffix.concatToString()}", 1)
        }))
        compose.onNodeWithText("1024").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w1100dp-h800dp-land-xhdpi")
    fun tabletPairsBoardAndResultsAndPreservesFindsWhenClearIsCancelled() {
        val query = BuiltInPresets.necromancer.query
        val seeds = listOf("EQI-HLQ-RTU", "ABC-DEF-GHI", "KZP-QRM-WAA", "TUV-XYZ-JKL", "MNO-PQR-STU", "AAA-AAA-BUH")
        val saved = SearchSnapshot(
            results = seeds.map { SeedResult(it, query.requirements.size) },
            query = query, status = SearchStatus(SearchState.COMPLETED, 140_000, 140_000),
        )
        show(saved)
        val board = compose.onNodeWithText("Requirements").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val result = compose.onNodeWithText(seeds.first()).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val rail = compose.onNodeWithText("Finder").assertIsSelected().fetchSemanticsNode().boundsInRoot
        assertTrue(rail.right <= board.left)
        assertTrue(board.right < result.left)
        compose.onNodeWithText("Quick presets").assertDoesNotExist()
        capture("finder-tablet")
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Clear results").performClick()
        compose.onNodeWithText("Cancel").performClick()
        compose.runOnIdle { assertEquals(saved.results, controller.snapshot.results) }
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Clear results").performClick()
        compose.onNodeWithText("Clear all").performClick()
        compose.runOnIdle { assertTrue(controller.snapshot.results.isEmpty()) }
    }

    @Test fun scoutFloorsFindsTheRealListHeadingAndReturnsToFinder() {
        val seed = "AAA-AAA-AAA"
        val query = PresetQuery(listOf(ItemRequirement(1, null, 0, kind = ItemKind.WAND, upgradeMatch = UpgradeMatch.ANY)))
        show(SearchSnapshot(results = listOf(SeedResult(seed, 1)), query = query))
        // Restoring the query may open the board.
        if (compose.onAllNodesWithContentDescription("Show results").fetchSemanticsNodes().isNotEmpty()) {
            compose.onNodeWithContentDescription("Show results").performClick()
        }
        compose.onNodeWithText(seed).performClick()
        compose.waitUntil(timeoutMillis = 10_000) { compose.onAllNodesWithText("Floors").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Floors").performClick()
        compose.onNodeWithText("Jump to floor").assertIsDisplayed()
        capture("scout-floor-index", requireNotNull(ShadowDialog.getLatestDialog().window))
        compose.onNodeWithContentDescription("Floor 15", substring = true).performScrollTo().performClick()
        compose.onNodeWithText("FLOOR 15").assertIsDisplayed()
        capture("scout-jump")
        compose.onNodeWithText("Finder").performClick()
        compose.onNodeWithText(seed).assertIsDisplayed()
    }
}
