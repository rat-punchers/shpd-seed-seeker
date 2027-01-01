// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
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

    private fun render(progress: Float, name: String) {
        val fraction = mutableFloatStateOf(progress)
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopEnd) {
                        TrinketTray(offers, offers[2], 184.dp, fraction.floatValue, Modifier.fillMaxWidth(), {}, {})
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
