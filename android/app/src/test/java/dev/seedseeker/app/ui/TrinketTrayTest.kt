// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TrinketTrayTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }
    private val offers = listOf("cracked_spyglass", "dimensional_sundial", "mimic_tooth", "trap_mechanism")
        .map { requireNotNull(ItemCatalog.findById(it)) }

    @Test fun stripIsAtTheRightEdgeAndDoesNotChangeSelectionWhenDismissed() {
        val enabled = mutableStateOf(false)
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalMotionEnabled provides false) {
                    Box(Modifier.fillMaxWidth()) {
                        TrinketPicker(offers, "mimic_tooth", enabled.value, { fail() }, Modifier.fillMaxWidth())
                    }
                }
            }
        }
        val trigger = compose.onNodeWithContentDescription("Choose trinket")
        trigger.assertIsNotEnabled().assert(hasStateDescription("Mimic Tooth, applied +3"))
        assertEquals(compose.onRoot().getUnclippedBoundsInRoot().right, trigger.getUnclippedBoundsInRoot().right)
        compose.runOnIdle { enabled.value = true }
        trigger.performClick()
        compose.onNodeWithText("Mimic Tooth").assertIsSelected()
        compose.onNodeWithText("Trinkets").performClick()
        compose.onNode(isPopup()).assertDoesNotExist()
        trigger.assertIsEnabled()
    }

    @Test fun choiceMovesBeforeRescoutAndSurvivesUntilTheNewWorldArrives() {
        val enabled = mutableStateOf(true)
        val selected = mutableStateOf("mimic_tooth")
        val picks = mutableListOf<String>()
        compose.setContent {
            SeedSeekerTheme {
                TrinketPicker(offers, selected.value, enabled.value, onSelect = {
                    picks += it
                    enabled.value = false
                })
            }
        }
        val trigger = compose.onNodeWithContentDescription("Choose trinket")
        compose.mainClock.autoAdvance = false
        trigger.performClick()
        compose.mainClock.advanceTimeByFrame()
        val choice = compose.onNodeWithText("Cracked Spyglass").assertIsNotEnabled()
        compose.mainClock.advanceTimeBy(128)
        choice.assertIsNotEnabled()
        compose.mainClock.advanceTimeBy(176)
        choice.assertIsEnabled()
        choice.performClick()
        compose.mainClock.advanceTimeBy(96)
        choice.assertIsSelected().assertIsNotEnabled()
        assertTrue(picks.isEmpty())
        compose.mainClock.advanceTimeBy(144)
        compose.onNode(isPopup()).assertDoesNotExist()
        trigger.assertIsNotEnabled().assert(hasStateDescription("Cracked Spyglass, applied +3"))
        compose.mainClock.autoAdvance = true
        compose.runOnIdle {
            selected.value = picks.single()
            enabled.value = true
        }
        trigger.assertIsEnabled().assert(hasStateDescription("Cracked Spyglass, applied +3"))
        assertEquals(listOf("cracked_spyglass"), picks)
    }

    @Test fun clearingWithMotionDisabledCommitsExactlyOnce() {
        val picks = mutableListOf<String>()
        val selected = mutableStateOf<String?>("mimic_tooth")
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalMotionEnabled provides false) {
                    TrinketPicker(offers, selected.value, true, onSelect = {
                        picks += it
                        selected.value = null
                    })
                }
            }
        }
        val trigger = compose.onNodeWithContentDescription("Choose trinket")
        trigger.performClick()
        compose.onNodeWithText("No trinket").performClick()
        compose.onNode(isPopup()).assertDoesNotExist()
        trigger.assert(hasStateDescription("No trinket"))
        assertEquals(listOf("none"), picks)
    }

    @Test fun everyTileCarriesItsBackgroundThroughoutTravelInBothDirections() {
        val fraction = mutableFloatStateOf(0f)
        var active = 0
        var inactive = 0
        compose.setContent {
            SeedSeekerTheme {
                active = MaterialTheme.colorScheme.primary.toArgb()
                inactive = MaterialTheme.colorScheme.surfaceContainerHighest.toArgb()
                TrinketTray(offers, offers[2], 184.dp, { fraction.floatValue }, Modifier.fillMaxWidth(), {}, {})
            }
        }
        val steps = listOf(0f, 0.14f, 0.36f, 0.57f, 0.76f, 1f)
        val opening = steps.associateWith { step ->
            compose.runOnIdle { fraction.floatValue = step }
            val image = compose.captureWindow(compose.activity.window)
            offers.mapIndexed { i, offer ->
                val bounds = compose.onNodeWithText(offer.name).fetchSemanticsNode().boundsInWindow
                val y = bounds.top.toInt() + with(compose.density) { 3.dp.roundToPx() }
                assertEquals("Tile $i at $step", if (i == 2) active else inactive, image.getPixel(bounds.center.x.toInt(), y))
                bounds
            }.also { row -> assertTrue(row.zipWithNext().all { (a, b) -> a.right <= b.left }) }
        }
        opening.values.zipWithNext().forEach { (earlier, later) ->
            earlier.zip(later).forEach { (a, b) ->
                assertTrue(b.top > a.top && b.left < a.left && b.height > a.height)
            }
        }
        for (step in steps.reversed()) {
            compose.runOnIdle { fraction.floatValue = step }
            assertEquals(opening[step], offers.map { compose.onNodeWithText(it.name).fetchSemanticsNode().boundsInWindow })
        }
    }

    @Test fun twoRowsSeparateBeforeSwappingHorizontalPositions() {
        val targets = listOf(
            TrinketCell(10.dp, 58.dp, 148.dp, 130.dp), TrinketCell(162.dp, 58.dp, 148.dp, 130.dp),
            TrinketCell(10.dp, 194.dp, 148.dp, 98.dp), TrinketCell(162.dp, 194.dp, 148.dp, 98.dp),
        )
        for (step in 0..100) {
            val frame = TrayFrame(step / 100f, 184.dp, 320.dp, targets)
            for ((index, a) in frame.cells.withIndex()) {
                assertTrue(a.x >= 0.dp && a.x + a.width <= 320.dp && a.y >= 0.dp)
                for (b in frame.cells.drop(index + 1)) {
                    assertTrue("Overlap at $step%: $a, $b", a.x + a.width <= b.x || a.y + a.height <= b.y)
                }
            }
        }
        assertEquals(targets, TrayFrame(1f, 184.dp, 320.dp, targets).cells)
    }

    private fun render(progress: Float, name: String) {
        val fraction = mutableFloatStateOf(progress)
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopEnd) {
                        TrinketTray(offers, offers[2], 184.dp, { fraction.floatValue }, Modifier.fillMaxWidth(), {}, {})
                    }
                }
            }
        }
        if (progress != 1f) {
            capture("trinket-opening")
            compose.runOnIdle { fraction.floatValue = 1f }
        }
        for (offer in offers) {
            compose.onNodeWithText(offer.name).performScrollTo().assertIsDisplayed().assertHasClickAction()
        }
        compose.onNodeWithText("Mimic Tooth").assertIsSelected()
        compose.onNodeWithText("No trinket").performScrollTo().assertIsNotSelected()
        capture(name)
    }

    private fun capture(name: String) {
        if (System.getenv("SEEDSEEKER_SHOWCASE") != "1") return
        val image = compose.captureWindow(compose.activity.window)
        val output = File("build/outputs/scout-ui/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun allFourNamedOffersAppearInOneRow() {
        render(0.6f, "trinket-tray")
        val bounds = offers.map { compose.onNodeWithText(it.name).getUnclippedBoundsInRoot() }
        assertTrue(bounds.zipWithNext().all { (a, b) -> a.top == b.top && a.right <= b.left })
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.6f)
    fun longNamesKeepTheirOwnSpaceAtLargeTextSizes() {
        render(1f, "trinket-tray-large")
        val first = compose.onNodeWithText(offers.first().name).getUnclippedBoundsInRoot()
        val last = compose.onNodeWithText(offers.last().name).getUnclippedBoundsInRoot()
        assertTrue(first.bottom <= last.top)
    }
}
