// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Surface
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.model.ArcaneResinFilter
import dev.seedseeker.app.model.ItemRequirement
import dev.seedseeker.app.model.RequirementEditor
import dev.seedseeker.app.model.ResinCondition
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ResinCreditTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    @Test fun shieldTracksOnlyUncursedAndTheCreditFitsAtLargeType() {
        val uncursed = mutableStateOf(true)
        val compact = mutableStateOf(false)
        val scale = mutableStateOf(1f)
        val width = mutableStateOf(412.dp)
        val wand = requireNotNull(ItemCatalog.findById("wand_corruption"))
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(
                    LocalItemAtlas provides atlas,
                    LocalDensity provides Density(compose.density.density, scale.value),
                ) {
                    val board = remember(uncursed.value) {
                        val row = ItemRequirement(1, wand, 3, requireUncursed = uncursed.value)
                        val filter = ArcaneResinFilter(uncursed = uncursed.value, includeMageWand = true)
                        RequirementEditor.view(listOf(row), ResinCondition(0, true, filter))
                    }
                    Surface {
                        RequirementBoard(
                            board = board, enabled = true, compact = compact.value,
                            onChange = {}, onEdit = {}, onAdd = {}, resin = board.resin,
                            modifier = Modifier.width(width.value).padding(16.dp),
                        )
                    }
                }
            }
        }

        for (required in listOf(false, true)) {
            compose.runOnIdle { uncursed.value = required }
            val wands = if (required) "uncursed wands" else "any wands"
            val resin = compose.onNodeWithContentDescription("Arcane Resin,", substring = true)
            resin.assert(hasContentDescription(wands, substring = true))
            val image = compose.captureWindow(compose.activity.window)
            for (item in listOf("Wand of Corruption,", "Arcane Resin,")) {
                val bounds = compose.onNodeWithContentDescription(item, substring = true).fetchSemanticsNode().boundsInWindow
                // Sample the shield's mint face, away from the artwork on the left.
                val painted = (bounds.center.x.toInt() until bounds.right.toInt()).any { x ->
                    (bounds.top.toInt() until bounds.bottom.toInt()).any { y -> image.getPixel(x, y) == 0xFF90E5BC.toInt() }
                }
                assertEquals(item, required, painted)
            }
        }
        compose.captureResinScreenshot("board-mage", compose.activity.window)
        for (small in listOf(false, true)) {
            for (fontScale in listOf(1f, 1.5f, 2f)) {
                compose.runOnIdle {
                    width.value = 320.dp
                    compact.value = small
                    scale.value = fontScale
                }
                val (amount, mage) = listOf("Auto", "Mage +2").map { label ->
                    val node = compose.onNodeWithText(label, useUnmergedTree = true).assertIsDisplayed()
                    val layouts = mutableListOf<TextLayoutResult>()
                    node.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
                    val layout = layouts.single()
                    assertEquals(1, layout.lineCount)
                    assertEquals(label.length, layout.getLineEnd(0))
                    assertFalse(layout.isLineEllipsized(0))
                    assertTrue("$label clipped at $fontScale", layout.getLineRight(0) <= layout.size.width)
                    node.fetchSemanticsNode().boundsInRoot
                }
                assertTrue(amount.right < mage.left)
                assertEquals(amount.center.y, mage.center.y, 1f)
            }
        }
    }
}
