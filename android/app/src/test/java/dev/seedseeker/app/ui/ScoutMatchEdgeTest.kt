// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.RingGems
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.model.ScoutItemSource
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import dev.seedseeker.app.ui.theme.SpdGreen
import dev.seedseeker.app.ui.theme.SpdResinPill
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w600dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ScoutMatchEdgeTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun matchAndResinPaintTheEntireEndWithTheSameWidthAndSansSerifType() {
        val donor = mutableStateOf(true)
        val item = ScoutItem(
            item = requireNotNull(ItemCatalog.findById("wand_frost")),
            depth = 3, upgrade = 1, effect = null, cursed = false,
            source = ScoutItemSource.GOLDEN_MIMIC,
            accessibility = ScoutAccessibility.Independent,
        )
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    ScoutItemCard(item, RingGems.CATALOG, matches = true, resinDonor = donor.value,
                        shape = groupedRowShape(), modifier = Modifier.width(380.dp).testTag("item-card"))
                }
            }
        }
        // A spent wand must be distinguishable from a direct match even without color.
        compose.onNodeWithText("resin").assertIsDisplayed()
        compose.onNodeWithText("match").assertDoesNotExist()
        compose.onNodeWithContentDescription("Arcane Resin donor match").assertIsDisplayed()
        compose.onAllNodesWithContentDescription("Arcane Resin", useUnmergedTree = true).assertCountEquals(0)
        fun checkEdge(label: String, fill: Int): Float {
            val layouts = mutableListOf<TextLayoutResult>()
            compose.onNodeWithText(label, useUnmergedTree = true)
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
            val style = layouts.single().layoutInput.style
            assertEquals(FontFamily.SansSerif, style.fontFamily)
            assertEquals(FontWeight.Bold, style.fontWeight)
            val card = compose.onNodeWithTag("item-card").fetchSemanticsNode().boundsInWindow
            val image = compose.captureWindow(compose.activity.window)
            val edge = compose.onNodeWithTag("scout-match-edge").fetchSemanticsNode().boundsInWindow
            for (y in listOf(card.top.toInt() + 1, card.bottom.toInt() - 2)) {
                assertEquals(fill, image.getPixel(edge.center.x.toInt(), y))
            }
            assertEquals(fill, image.getPixel(card.right.toInt() - 2, card.center.y.toInt()))
            return edge.left
        }
        val resinStart = checkEdge("resin", SpdResinPill.toArgb())
        compose.captureScoutItem(compose.activity.window, "item-resin-donor-match")
        compose.runOnIdle { donor.value = false }
        compose.onNodeWithText("match").assertIsDisplayed()
        compose.onAllNodesWithContentDescription("Arcane Resin donor match").assertCountEquals(0)
        assertEquals(resinStart, checkEdge("match", SpdGreen.toArgb()), 0f)
        compose.captureScoutItem(compose.activity.window, "item-frost-match")
    }
}
