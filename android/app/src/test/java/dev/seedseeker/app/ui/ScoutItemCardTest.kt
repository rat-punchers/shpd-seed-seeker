// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.RingGems
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.model.ScoutItemSource
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import java.io.File
import kotlin.math.ceil
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w600dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ScoutItemCardTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun choiceStaysWithTheSourceAndOnlyMatchesHaveAnEdge() {
        val width = mutableStateOf(360.dp)
        val fontScale = mutableStateOf(1f)
        val matched = mutableStateOf(true)
        val accessibility = mutableStateOf<ScoutAccessibility>(ScoutAccessibility.Independent)
        val item = ScoutItem(
            item = requireNotNull(ItemCatalog.findById("wand_prismatic_light")),
            depth = 4, upgrade = 2, effect = null, cursed = false,
            source = ScoutItemSource.MIMIC,
            accessibility = ScoutAccessibility.Independent,
        )
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas, LocalDensity provides Density(compose.density.density, fontScale.value)) {
                    ScoutItemCard(item.copy(accessibility = accessibility.value), RingGems.CATALOG,
                        matches = matched.value, modifier = Modifier.width(width.value).testTag("item-card"))
                }
            }
        }
        for (scale in listOf(1f, 1.5f, 2f)) {
            for (cardWidth in listOf(360.dp, 320.dp)) {
                for (hasChoice in listOf(false, true)) {
                    for (isMatch in listOf(true, false)) {
                        compose.runOnIdle {
                            width.value = cardWidth
                            fontScale.value = scale
                            accessibility.value = if (hasChoice) ScoutAccessibility.Choice(0, 0) else ScoutAccessibility.Independent
                            matched.value = isMatch
                        }
                        val title = compose.onNodeWithText(item.item.name).fetchSemanticsNode().boundsInRoot
                        val source = compose.onNodeWithText("Mimic").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                        assertTrue("Source stays below the title", source.top >= title.bottom)
                        val end = contentEnd(isMatch)
                        assertTrue(source.right < end)
                        assertTrue("No empty badge row above the source",
                            source.top - title.bottom <= with(compose.density) { 4.dp.toPx() })
                        if (hasChoice) {
                            val fork = compose.onNodeWithText("A").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                            assertEquals("Choice follows its source", source.center.y, fork.center.y, 1f)
                            assertTrue(source.right <= fork.left && fork.right < end)
                        }
                    }
                }
            }
        }
        compose.runOnIdle {
            width.value = 360.dp
            fontScale.value = 1f
            accessibility.value = ScoutAccessibility.Independent
            matched.value = true
        }
        compose.captureScoutItem(compose.activity.window, "item-source-with-match")
    }

    private fun contentEnd(matched: Boolean): Float {
        val card = compose.onNodeWithTag("item-card").fetchSemanticsNode().boundsInRoot
        val edge = compose.onNodeWithTag("scout-match-edge")
        if (!matched) {
            edge.assertDoesNotExist()
            return card.right
        }
        val bounds = edge.assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertEquals(card.right, bounds.right, 0.5f)
        assertEquals(card.top, bounds.top, 0.5f)
        assertEquals(card.bottom, bounds.bottom, 0.5f)
        return bounds.left
    }

    @Test fun matchLabelStaysVisibleWhenCardWidthChanges() {
        val width = mutableStateOf(360.dp)
        val item = ScoutItem(
            item = requireNotNull(ItemCatalog.findById("wand_fireblast")),
            depth = 1, upgrade = 2, effect = null, cursed = true,
            source = ScoutItemSource.HEAP,
            accessibility = ScoutAccessibility.Choice(group = 0, option = 0),
        )
        compose.setContent {
            SeedSeekerTheme {
                ScoutItemCard(item, RingGems.CATALOG, matches = true, modifier = Modifier.width(width.value).testTag("item-card"))
            }
        }
        compose.onNodeWithText("match").assertIsDisplayed()
        assertEquals(1, textLayout(item.item.name).lineCount)
        compose.runOnIdle { width.value = 560.dp }
        compose.onNodeWithText("match").assertIsDisplayed()
        compose.runOnIdle { width.value = 360.dp }
        compose.onNodeWithText("match").assertIsDisplayed()
    }

    @Test fun upgradeTagIsSetLikeTheBoardsAndTagsKeepTheTitleRowHeight() {
        val fontScale = mutableStateOf(1f)
        val tagged = mutableStateOf(true)
        val item = ScoutItem(
            item = requireNotNull(ItemCatalog.findById("plate_armor")),
            depth = 1, upgrade = 3, effect = "Viscosity", cursed = true,
            source = ScoutItemSource.TOMB,
            accessibility = ScoutAccessibility.Independent,
        )
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalDensity provides Density(compose.density.density, fontScale.value)) {
                    ScoutItemCard(
                        if (tagged.value) item else item.copy(upgrade = 0, cursed = false), RingGems.CATALOG,
                        matches = true, modifier = Modifier.width(560.dp).testTag("item-card"),
                    )
                }
            }
        }
        val style = textLayout("+3").layoutInput.style
        assertEquals(FontFamily.Monospace, style.fontFamily)
        assertEquals(FontWeight.SemiBold, style.fontWeight)
        for (scale in listOf(1f, 1.5f, 2f)) {
            val heights = listOf(true, false).map { withTags ->
                compose.runOnIdle {
                    fontScale.value = scale
                    tagged.value = withTags
                }
                compose.onNodeWithTag("item-card").fetchSemanticsNode().boundsInRoot.height
            }
            assertEquals("Tags must not grow the card at $scale", heights[1], heights[0], 0.5f)
        }
    }

    private fun textLayout(label: String): TextLayoutResult {
        val layouts = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(label, useUnmergedTree = true).performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        return layouts.single()
    }

    @Test fun brightUpgradeFillIsInsetEquallyAboveAndBelowTheSecretPill() {
        val item = ScoutItem(
            requireNotNull(ItemCatalog.findById("katana")), depth = 19, upgrade = 2, effect = null,
            cursed = false, secret = true, source = ScoutItemSource.SKELETON, accessibility = ScoutAccessibility.Independent,
        )
        compose.setContent { SeedSeekerTheme { ScoutItemCard(item, RingGems.CATALOG, matches = false) } }
        val image = compose.captureWindow(compose.activity.window)
        // The text boxes stay equal. Scan through the middle of each fill to find its painted edges.
        fun edges(label: String): IntRange {
            val bounds = compose.onNodeWithText(label).fetchSemanticsNode().boundsInWindow
            val x = bounds.center.x.toInt()
            val rows = bounds.top.toInt() - 6..bounds.bottom.toInt() + 6
            val card = image.getPixel(x, rows.first)
            val painted = rows.filter { image.getPixel(x, it) != card }
            return painted.first()..painted.last()
        }
        val secret = edges("secret")
        val inset = with(compose.density) { 0.75.dp.roundToPx() }
        val upgrade = edges("+2")
        assertEquals(secret.first + inset..secret.last - inset, upgrade)
        val center = compose.onNodeWithText("+2").fetchSemanticsNode().boundsInWindow.center
        assertEquals(0xFF44FF44.toInt(), image.getPixel(center.x.toInt(), upgrade.first + 3))
    }

    @Test fun longNamesStayCompleteWithBadgesAndLargeFonts() {
        val width = mutableStateOf(360.dp)
        val fontScale = mutableStateOf(1f)
        val matched = mutableStateOf(true)
        val item = ScoutItem(
            item = requireNotNull(ItemCatalog.findById("wand_disintegration")),
            depth = 1, upgrade = 1, effect = null, cursed = true, secret = true,
            source = ScoutItemSource.HEAP,
            accessibility = ScoutAccessibility.Choice(group = 0, option = 0),
        )
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        compose.setContent {
            SeedSeekerTheme {
                CompositionLocalProvider(LocalItemAtlas provides atlas, LocalDensity provides Density(compose.density.density, fontScale.value)) {
                    ScoutItemCard(item, RingGems.CATALOG, matches = matched.value, modifier = Modifier.width(width.value).testTag("item-card"))
                }
            }
        }
        for (scale in listOf(1f, 1.5f, 2f)) {
            for (cardWidth in listOf(360.dp, 320.dp, 280.dp)) {
                for (isMatch in listOf(true, false)) {
                    compose.runOnIdle {
                        width.value = cardWidth
                        fontScale.value = scale
                        matched.value = isMatch
                    }
                    val title = compose.onNodeWithText(item.item.name)
                    val layout = textLayout(item.item.name)
                    assertEquals(1, layout.lineCount)
                    assertFalse("Title overflow at $cardWidth / $scale", layout.hasVisualOverflow)
                    assertFalse(layout.isLineEllipsized(0))
                    assertEquals(item.item.name.length, layout.getLineEnd(0))
                    val titleBounds = title.fetchSemanticsNode().boundsInRoot
                    val upgrade = compose.onNodeWithText("+1").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                    val style = textLayout("+1").layoutInput.style
                    assertTrue("Upgrade must follow the title", upgrade.left >= titleBounds.right)
                    assertTrue("Upgrade must remain on the title row", upgrade.top < titleBounds.bottom && upgrade.bottom > titleBounds.top)
                    for (label in listOf("cursed", "secret")) {
                        val badge = compose.onNodeWithText(label).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                        val statusStyle = textLayout(label).layoutInput.style
                        assertEquals(style.fontFamily, statusStyle.fontFamily)
                        assertEquals(style.fontWeight, statusStyle.fontWeight)
                        assertEquals(style.fontSize, statusStyle.fontSize)
                        assertEquals(style.lineHeight, statusStyle.lineHeight)
                        assertEquals(upgrade.height, badge.height, 0.5f)
                        assertTrue("$label must be below the title", badge.top >= titleBounds.bottom)
                    }
                    if (isMatch) compose.onNodeWithText("match").assertIsDisplayed()
                    val end = contentEnd(isMatch)
                    assertTrue(upgrade.right < end)
                    assertTrue(compose.onNodeWithText("A").fetchSemanticsNode().boundsInRoot.right < end)
                }
            }
        }
        compose.runOnIdle {
            width.value = 360.dp
            fontScale.value = 1.5f
            matched.value = true
        }
        compose.captureScoutItem(compose.activity.window, "item-title-fit")
    }
}

internal fun ComposeTestRule.captureScoutItem(window: Window, name: String) {
    val image = captureWindow(window)
    val bounds = onNodeWithTag("item-card").fetchSemanticsNode().boundsInWindow
    val bitmap = Bitmap.createBitmap(image, bounds.left.toInt(), bounds.top.toInt(),
        ceil(bounds.width).toInt(), ceil(bounds.height).toInt())
    val output = File("build/outputs/scout-ui/$name.png")
    output.parentFile?.mkdirs()
    output.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
}
