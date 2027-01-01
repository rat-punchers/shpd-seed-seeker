// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.BitmapFactory
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.View
import android.view.ViewGroup
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.isDialog
import androidx.compose.ui.test.isPopup
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performScrollToKey
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.JniNativeSeedFinder
import dev.seedseeker.app.engine.LevelMapRequest
import dev.seedseeker.app.engine.LevelMaps
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.ScoutQuestGiver
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.assertSame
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
class LevelMapScreenTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun floorMapsStartClosedAndOnlyTheSelectedDisclosureStaysOpen() {
        PackagedCatalog.install()
        val original = JniNativeSeedFinder().scoutSelectedSeed("AAA-AAA-AAA", 0, null, "none")
        val world = original.copy(items = original.items.filter { it.depth in 1..2 }.groupBy { it.depth }.values.map { it.first() },
            floorFeelings = original.floorFeelings.filterKeys { it <= 2 }, quests = emptyList(), trinketOrder = emptyList())
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    ScoutScreen(seedInput = world.seed, result = world, isScouting = false, error = null, matches = null,
                        resultSeeds = emptyList(), scoutedSeed = world.seed,
                        onScoutSeed = {}, onSeedChange = {}, onScout = {}, onSelectTrinket = {}, onSettings = {}, onAbout = {}, bottomBar = {})
                }
            }
        }
        compose.onNodeWithText("Expand map").assertDoesNotExist()
        compose.onNodeWithText("FLOOR 1").performClick()
        compose.onNodeWithText("Expand map").assertIsDisplayed()
        compose.onNodeWithText("FLOOR 1").performClick()
        compose.onNodeWithText("Expand map").assertDoesNotExist()
        compose.onNodeWithTag("scout-floors").performScrollToNode(hasText("FLOOR 2"))
        compose.onNodeWithText("FLOOR 2").performClick()
        assertEquals(1, compose.onAllNodesWithText("Expand map").fetchSemanticsNodes().size)
        compose.onNodeWithTag("scout-floors").performScrollToNode(hasText("FLOOR 1"))
        compose.onNodeWithText("FLOOR 1").performClick()
        assertEquals(1, compose.onAllNodesWithText("Expand map").fetchSemanticsNodes().size)
    }

    @Test
    @Config(qualifiers = "w320dp-h915dp-xhdpi")
    fun expandedFloorSurvivesTrinketChangesAndCloseReturnsToInlineFloor() {
        PackagedCatalog.install()
        val initial = JniNativeSeedFinder().scoutSelectedSeed("MKG-FUN-IHX", 0, null, "none")
        val world = mutableStateOf(initial)
        val offer = initial.trinketOrder.first()
        runBlocking {
            LevelMaps.load(LevelMapRequest(initial.seed, 18, 0, null))
            LevelMaps.load(LevelMapRequest(initial.seed, 19, 0, null))
            LevelMaps.load(LevelMapRequest(initial.seed, 19, 0, offer.id))
        }
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    Box(Modifier.fillMaxWidth().height(350.dp)) {
                        LevelMapView(world.value, 18, listOf(18, 19), 0, false) { trinket ->
                            world.value = world.value.copy(selectedTrinket = trinket.takeUnless { it == "none" })
                        }
                    }
                }
            }
        }
        compose.onNodeWithText("Expand map").performClick()
        compose.onNodeWithContentDescription("Next floor").performClick()
        compose.onNodeWithText("FLOOR 19").assertIsDisplayed()
        compose.waitUntil(timeoutMillis = 10_000) {
            compose.onAllNodesWithText("Charting floor 19…").fetchSemanticsNodes().isEmpty()
        }
        val expanded = mapView(requireNotNull(ShadowDialog.getLatestDialog().window).decorView)!!
        compose.runOnIdle { zoomAndPanMap(expanded) }
        val transform = listOf(expanded.zoom, expanded.panX, expanded.panY)
        assertTrue(expanded.zoom > 1f)
        val picker = compose.onNodeWithContentDescription("Choose trinket")
        picker.assertIsDisplayed().performClick()
        compose.onNode(hasText("No trinket") and hasAnyAncestor(isPopup())).assertIsSelected()
        initial.trinketOrder.take(4).forEach { compose.onNodeWithText(it.name).assertIsDisplayed() }
        compose.onNodeWithText(offer.name).performClick()
        compose.onNodeWithText("FLOOR 19").assertIsDisplayed()
        compose.runOnIdle { assertEquals(offer.id, world.value.selectedTrinket) }
        picker.assert(hasStateDescription("${offer.name}, applied +3"))
        compose.onNodeWithText("+3").assertDoesNotExist()
        compose.onNodeWithText("Fit").assertDoesNotExist()
        compose.onNodeWithContentDescription("Zoom in").assertDoesNotExist()
        compose.onNodeWithContentDescription("Zoom out").assertDoesNotExist()
        compose.onNodeWithContentDescription("Next floor").assertIsNotEnabled()
        val heading = compose.onNodeWithText("FLOOR 19").fetchSemanticsNode().boundsInRoot
        val previous = compose.onNodeWithContentDescription("Previous floor").fetchSemanticsNode().boundsInRoot
        val next = compose.onNodeWithContentDescription("Next floor").fetchSemanticsNode().boundsInRoot
        assertTrue(previous.top > heading.bottom)
        assertEquals(previous.center.y, next.center.y, 1f)
        compose.waitUntil(timeoutMillis = 10_000) {
            compose.onAllNodesWithText("Charting floor 19…").fetchSemanticsNodes().isEmpty()
        }
        assertSame(expanded, mapView(requireNotNull(ShadowDialog.getLatestDialog().window).decorView))
        assertEquals(transform, listOf(expanded.zoom, expanded.panX, expanded.panY))
        screenshot("expanded-320dp")
        picker.performClick()
        compose.onNode(hasText(offer.name) and hasAnyAncestor(isPopup())).assertIsSelected()
        compose.onNodeWithText("No trinket").performClick()
        compose.runOnIdle { assertEquals(null, world.value.selectedTrinket) }
        picker.assert(hasStateDescription("No trinket"))
        compose.onNodeWithText("FLOOR 19").assertIsDisplayed()
        assertSame(expanded, mapView(requireNotNull(ShadowDialog.getLatestDialog().window).decorView))
        assertEquals(transform, listOf(expanded.zoom, expanded.panX, expanded.panY))
        compose.onNodeWithText("Floor 19").assertHasNoClickAction()
        compose.onNodeWithContentDescription("Previous floor").performClick()
        compose.onNodeWithText("FLOOR 18").assertIsDisplayed()
        compose.onNodeWithContentDescription("Previous floor").assertIsNotEnabled()
        compose.onNodeWithContentDescription("Next floor").performClick()
        compose.onNodeWithContentDescription("Close map").performClick()
        compose.onNodeWithText("Expand map").performClick()
        compose.onNodeWithText("FLOOR 18").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w320dp-h800dp-night-xhdpi")
    fun branchPickerOwnsTheVaultLabelAndPreservesMineQuestDetails() {
        PackagedCatalog.install()
        val world = JniNativeSeedFinder().scoutSelectedSeed("AAA-AAA-AAA", 0, null, "none")
        val mine = world.quests.first { it.variant.giver == ScoutQuestGiver.BLACKSMITH }
        val vault = world.quests.first { it.variant.giver == ScoutQuestGiver.IMP }
        val floors = listOf(mine.depth, vault.depth)
        runBlocking {
            for (depth in floors) {
                val request = LevelMapRequest(world.seed, depth, 0, null)
                val branch = LevelMaps.load(request).map.branches.single()
                LevelMaps.load(request.copy(branch = branch.branch))
            }
        }
        compose.setContent {
            SeedSeekerTheme {
                LevelMapView(world, mine.depth, floors, 0, false) {}
            }
        }
        compose.onNodeWithText("Expand map").performClick()
        compose.onNodeWithText(mine.variant.label).assertIsDisplayed()
        waitForPicker("Mine").performClick().assertIsSelected()
        waitForBranch()
        screenshot("mine-320dp")
        compose.onNodeWithContentDescription("Next floor").performClick()
        compose.onNodeWithText("FLOOR ${vault.depth}").assertIsDisplayed()
        waitForPicker("Vault")
        compose.onAllNodesWithText("Vault").assertCountEquals(1)
        compose.onNodeWithText("Vault").performClick().assertIsSelected()
        waitForBranch()
        screenshot("vault-320dp")
        compose.onNode(hasText("Main") and hasAnyAncestor(isDialog())).performClick().assertIsSelected()
        compose.onNodeWithContentDescription("Close map").performClick()
    }

    private fun waitForPicker(name: String, dialog: Boolean = true): androidx.compose.ui.test.SemanticsNodeInteraction {
        val picker = if (dialog) hasText(name) and hasAnyAncestor(isDialog()) else hasText(name)
        compose.waitUntil(timeoutMillis = 10_000) { compose.onAllNodes(picker).fetchSemanticsNodes().isNotEmpty() }
        return compose.onNode(picker).assertIsDisplayed()
    }

    private fun waitForBranch() {
        compose.waitUntil(timeoutMillis = 10_000) {
            compose.onAllNodesWithText("Charting the quest level…").fetchSemanticsNodes().isEmpty()
        }
        compose.onNodeWithText("Couldn’t load this map.").assertDoesNotExist()
    }

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi")
    fun inlineVaultUsesOneLabelWhenOpeningAndRestoresTheCollapsedQuest() {
        PackagedCatalog.install()
        val world = JniNativeSeedFinder().scoutSelectedSeed("AAA-AAA-AAA", 0, null, "none")
        val vault = world.quests.single { it.variant.giver == ScoutQuestGiver.IMP }
        runBlocking { LevelMaps.load(LevelMapRequest(world.seed, vault.depth, 0, null)) }
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        val icons = compose.activity.assets.open("third_party/shattered-pixel-dungeon/item_icons.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas, LocalItemIconAtlas provides icons) {
                    ScoutScreen(seedInput = world.seed, result = world, isScouting = false, error = null,
                        matches = ScoutMatches(emptySet(), 0, 1),
                        resultSeeds = emptyList(), scoutedSeed = world.seed, onScoutSeed = {}, onSeedChange = {},
                        onScout = {}, onSelectTrinket = {}, onSettings = {}, onAbout = {}, bottomBar = {})
                }
            }
        }
        val results = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText("99 items · 19 floors").assertIsDisplayed()
            .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
        screenshot("scout-summary-360dp", compose.activity.window)
        val counts = results.single()
        assertEquals(1, counts.lineCount)
        assertEquals(counts.layoutInput.text.length, counts.getLineEnd(0, visibleEnd = true))
        assertTrue(!counts.isLineEllipsized(0))
        assertTrue("Full count fits within a pixel of rounding", counts.getLineRight(0) <= counts.size.width + 1f)
        compose.onNodeWithTag("scout-navigation").assertDoesNotExist()
        compose.onNodeWithTag("scout-floors").performScrollToKey("floor-${vault.depth}")
        val header = compose.onNodeWithText("FLOOR ${vault.depth}")
        compose.onNodeWithText("Vault").assertIsDisplayed()
        header.performClick()
        waitForPicker("Vault", dialog = false)
        compose.onNodeWithContentDescription("Imp Vault").assertIsDisplayed()
        compose.onAllNodesWithText("Vault", useUnmergedTree = true).assertCountEquals(1)
        compose.onNodeWithText("Vault").performClick().assertIsSelected()
        waitForBranch()
        screenshot("vault-inline", compose.activity.window)
        header.performClick()
        compose.onNodeWithContentDescription("Imp Vault").assertDoesNotExist()
        compose.onNodeWithText("Vault").assertIsDisplayed()
    }

    private fun mapView(view: View): NativeLevelMapView? {
        if (view is NativeLevelMapView) return view
        if (view is ViewGroup) for (index in 0 until view.childCount) {
            mapView(view.getChildAt(index))?.let { return it }
        }
        return null
    }

    private fun screenshot(name: String, window: Window = requireNotNull(ShadowDialog.getLatestDialog().window)) {
        System.setProperty("robolectric.pixelCopyRenderMode", "hardware")
        val bitmap = Bitmap.createBitmap(window.decorView.width, window.decorView.height, Bitmap.Config.ARGB_8888)
        var result: Int? = null
        compose.runOnIdle { PixelCopy.request(window, bitmap, { result = it }, Handler(Looper.getMainLooper())) }
        compose.waitUntil { result != null }
        assertEquals(PixelCopy.SUCCESS, result)
        assertTrue("The native map must not paint over the Compose header", (0 until minOf(200, bitmap.height)).any { y ->
            (0 until bitmap.width).any { x -> bitmap.getPixel(x, y) != android.graphics.Color.BLACK }
        })
        val file = File("build/outputs/level-maps/$name.png")
        file.parentFile?.mkdirs()
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
