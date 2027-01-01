// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h869dp-xhdpi", fontScale = 1.1f)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class RequirementDetailsTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    private var saved: SheetSave.Saved? = null

    private fun showWand() {
        val initial = RequirementEditor.open(emptyList())
        val wand = RequirementEditor.change(initial.draft, SheetChange.category("wand"))
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            CompositionLocalProvider(LocalItemAtlas provides atlas) {
                SeedSeekerTheme {
                    RequirementSheet(wand, emptyList(), nextKey = 7, onDismiss = {}, onSaved = { saved = it })
                }
            }
        }
        text("Wand of Lightning").performScrollTo().performClick()
        text("Next").performClick()
        text("Exactly").performScrollTo().performClick()
    }

    private fun text(label: String) = compose.onNodeWithText(label)

    private fun slider() = compose.onNodeWithContentDescription("Upgrade level")

    private fun choose(level: Int) = slider().performScrollTo()
        .performSemanticsAction(SemanticsActions.SetProgress) { it(level.toFloat()) }

    @Test fun previewModeTrackAndHandleUseTheGamesUpgradeGreen() {
        showWand()
        text("At least").performClick()
        choose(2).assert(hasStateDescription("+2 or higher"))
        val mode = text("At least").fetchSemanticsNode().boundsInWindow
        val bar = slider().fetchSemanticsNode().boundsInWindow
        val image = compose.captureWindow(requireNotNull(ShadowDialog.getLatestDialog().window))
        val upgraded = 0xFF44FF44.toInt() // Shattered Pixel Dungeon's ItemSlot.UPGRADED
        val preview = compose.onNodeWithContentDescription("Wand of Lightning, +2 or higher")
            .fetchSemanticsNode().boundsInWindow
        assertTrue("Preview pill", (preview.top.toInt() until preview.bottom.toInt()).any { y ->
            (preview.left.toInt() until preview.right.toInt()).count { x -> image.getPixel(x, y) == upgraded } >= 10
        })
        // +2 is the middle stop. Sample above the labels and between the track ticks.
        assertEquals("Mode", upgraded, image.getPixel(mode.center.x.toInt(), (mode.top + mode.height / 5).toInt()))
        assertEquals("Track", upgraded, image.getPixel((bar.left + bar.width / 4).toInt(), bar.center.y.toInt()))
        assertEquals("Handle", upgraded, image.getPixel(bar.center.x.toInt(), (bar.top + bar.height / 5).toInt()))
    }

    @Test fun upgradeSliderRespectsTheEngineCeilingAndUpdatesThePreview() {
        showWand()
        text("Exactly").assertIsSelected()
        slider().assertHeightIsAtLeast(48.dp).assert(hasStateDescription("+1"))
        slider().assert(SemanticsMatcher.expectValue(SemanticsProperties.ProgressBarRangeInfo,
            ProgressBarRangeInfo(1f, 1f..4f, 2)))
        compose.onNodeWithContentDescription("Wand of Lightning, exactly +1").assertIsDisplayed()
        text("Exclude from Auto resin").assertIsDisplayed()
        choose(3).assert(hasStateDescription("+3"))
        capture("requirement-wand")
        choose(4).assert(hasStateDescription("+4"))
        text("At least").performClick().assertIsSelected()
        slider().assert(SemanticsMatcher.expectValue(SemanticsProperties.ProgressBarRangeInfo,
            ProgressBarRangeInfo(3f, 1f..3f, 1)))
        choose(2).assert(hasStateDescription("+2 or higher"))
        compose.onNodeWithContentDescription("Wand of Lightning, +2 or higher").assertIsDisplayed()
        compose.onNode(hasText("Any") and isSelectable()).performClick()
        slider().assertDoesNotExist()
        text("At least").performClick()
        slider().assert(hasStateDescription("+2 or higher"))
        text("Require uncursed").performClick().assertIsOn()
        text("Source").performClick()
        text("Locked chest").performClick()
        text("Limit this item to a floor").performClick().assertIsOn()
        text("Within first 4 floors").assertIsDisplayed()
        capture("requirement-filters")
        text("Add").performClick()
        compose.runOnIdle {
            assertEquals(
                ItemRequirement(7, ItemCatalog.findById("wand_lightning")!!, 2, upgradeMatch = UpgradeMatch.AT_LEAST,
                    source = ScoutItemSource.LOCKED_CHEST, maximumDepth = 4, requireUncursed = true),
                saved!!.rows!!.single(),
            )
        }
    }

    @Test fun draggingAndTappingTheTrackOnlyChangeTheUpgrade() {
        showWand()
        slider().performTouchInput { swipe(centerLeft, centerRight, durationMillis = 420) }
            .assert(hasStateDescription("+4"))
        slider().performTouchInput { click(percentOffset(0.65f, 0.5f)) }
            .assert(hasStateDescription("+3"))
        text("×1").assertIsDisplayed()
        text("Add").performClick()
        compose.runOnIdle { assertEquals(3, saved!!.rows!!.single().upgrade) }
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.8f)
    fun largeTextKeepsBothWandRulesAndSaveReachable() {
        showWand()
        choose(3).assert(hasStateDescription("+3"))
        text("Wand rules").performScrollTo().performClick()
        compose.onNodeWithText("An extra wand from a stack", substring = true).performScrollTo().assertIsDisplayed()
        text("Wand rules").performScrollTo().performClick()
        compose.onNodeWithText("An extra wand from a stack", substring = true).assertDoesNotExist()
        for (label in listOf("Allow matching extra copies", "Exclude from Auto resin")) {
            text(label).performScrollTo().assertIsOff().performClick().assertIsOn()
            val results = mutableListOf<TextLayoutResult>()
            compose.onNodeWithText(label, useUnmergedTree = true)
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
            assertFalse(results.single().hasVisualOverflow)
        }
        text("Exclude from Auto resin").performScrollTo().assertIsDisplayed()
        capture("requirement-large")
        text("Add").assertIsDisplayed().performClick()
        compose.runOnIdle {
            val row = saved!!.rows!!.single()
            assertTrue(row.allowExtraCopies)
            assertTrue(row.excludeResin)
            assertEquals(3, row.upgrade)
        }
    }

    private fun capture(name: String) {
        if (System.getenv("SEEDSEEKER_SHOWCASE") != "1") return
        val image = compose.captureWindow(requireNotNull(ShadowDialog.getLatestDialog().window))
        val output = File("build/outputs/showcase/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}
