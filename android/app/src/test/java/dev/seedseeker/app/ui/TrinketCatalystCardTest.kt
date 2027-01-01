// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.model.ScoutItemSource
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
class TrinketCatalystCardTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }
    private val deck = listOf(
        "rat_skull", "salt_cube", "cracked_spyglass", "mimic_tooth",
        "dimensional_sundial", "parchment_scrap", "exotic_crystals", "trap_mechanism",
        "thirteen_leaf_clover", "eye_of_newt", "shard_of_oblivion", "wondrous_resin",
        "vial_of_blood", "ferret_tuft", "chaotic_censer", "mossy_clump", "petrified_seed",
    ).map { requireNotNull(ItemCatalog.findById(it)) }
    private val selected = mutableStateOf("mimic_tooth")
    private val enabled = mutableStateOf(true)
    private val picks = mutableListOf<String>()
    private var activeFill = 0
    private var offerHeight = 0f

    private fun show(matches: ScoutMatches? = null, fallback: Boolean = false) {
        val atlas = compose.activity.assets.open("third_party/shattered-pixel-dungeon/items.png")
            .use(BitmapFactory::decodeStream)!!.asImageBitmap()
        // Deliberately vary the order and the original world indices.
        val choices = deck.take(4).mapIndexed { i, item ->
            IndexedValue(i + 12, ScoutItem(
                item, depth = 2, upgrade = 0, effect = null, cursed = false, secret = fallback,
                source = ScoutItemSource.HEAP,
                accessibility = if (fallback) ScoutAccessibility.Choice(1, 0) else ScoutAccessibility.Independent,
            ))
        }.reversed()
        compose.setContent {
            SeedSeekerTheme {
                activeFill = MaterialTheme.colorScheme.primary.toArgb()
                CompositionLocalProvider(LocalItemAtlas provides atlas) {
                    Column(Modifier.padding(16.dp)) {
                        TrinketCatalystCard(
                            choices, if (fallback) emptyList() else deck, matches, selected.value, enabled.value,
                            onSelect = { picks += it; selected.value = it },
                            onOffersLayout = { _, height -> offerHeight = height },
                        )
                    }
                }
            }
        }
    }

    private fun bounds() = deck.take(4).map { compose.onNodeWithText(it.name).fetchSemanticsNode().boundsInWindow }

    @Test fun changingAndClearingTheSelectionKeepsTheOffersStationary() {
        show()
        val before = bounds()
        assertTrue(before.zipWithNext().all { (a, b) -> a.top == b.top && a.right <= b.left && a.height == b.height })
        assertEquals(before.first().height, offerHeight, 1f)
        val image = capture("catalyst")
        assertEquals(activeFill, image.getPixel(before.last().center.x.toInt(), before.last().top.toInt() + 4))
        compose.onNodeWithText("Mimic Tooth").assertIsSelected()
        val spyglass = compose.onNodeWithText("Cracked Spyglass")
        spyglass.performClick()
        spyglass.assertIsSelected().assert(hasStateDescription("Applied +3"))
        assertEquals(before, bounds())
        spyglass.performClick()
        spyglass.assertIsNotSelected()
        compose.onNodeWithText("No trinket").assertIsDisplayed()
        assertEquals(before, bounds())
        assertEquals(listOf("cracked_spyglass", "none"), picks)
        compose.runOnIdle { enabled.value = false }
        spyglass.assertIsNotEnabled()
    }

    @Test fun matchesUseWorldIndicesForOffersAndDeckOffsetsForTransmutations() {
        show(ScoutMatches(setOf(13), 2, 2, transmutedTrinkets = setOf(2)))
        val salt = compose.onNodeWithText("Salt Cube")
        salt.assertIsNotSelected().assert(hasStateDescription("Matches requirement"))
        compose.onNodeWithText("Mimic Tooth").assertIsSelected().assert(hasStateDescription("Applied +3"))
        salt.performClick()
        salt.assertIsSelected().assert(hasStateDescription("Applied +3, matches requirement"))
        val order = deck.drop(4).mapIndexed { i, item ->
            val suffix = if (i == 2) ", matches requirement" else ""
            compose.onNodeWithText((i + 1).toString(), useUnmergedTree = true).assertDoesNotExist()
            compose.onNodeWithContentDescription("Transmutation #${i + 1}: ${item.name}$suffix")
                .assertIsDisplayed().assertHeightIsEqualTo(30.dp).fetchSemanticsNode().boundsInRoot
        }
        assertTrue(order.zipWithNext().all { (a, b) -> a.right <= b.left && a.top == b.top })
        capture("catalyst-matches")
    }

    @Test @Config(qualifiers = "w320dp-h915dp-xhdpi", fontScale = 1.6f)
    fun longLabelsFitTwoRowsIncludingOffersWithoutADeck() {
        show(fallback = true)
        compose.onNodeWithText("Transmutation order").assertDoesNotExist()
        compose.onNodeWithText("Secret room").assertIsDisplayed()
        compose.onNodeWithText("B").assertIsDisplayed()
        val tiles = bounds().reversed()
        assertTrue(tiles[0].right <= tiles[1].left && tiles[1].bottom <= tiles[2].top)
        assertEquals(tiles.last().bottom - tiles.first().top, offerHeight, 1f)
        for ((i, offer) in deck.take(4).reversed().withIndex()) {
            val results = mutableListOf<TextLayoutResult>()
            compose.onNodeWithText(offer.name, useUnmergedTree = true)
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(results) }
            val layout = results.single()
            assertFalse(layout.hasVisualOverflow)
            assertTrue(layout.size.height + with(compose.density) { 64.dp.toPx() } <= tiles[i].height)
        }
        capture("catalyst-large")
    }

    @Test @Config(qualifiers = "w320dp-h1100dp-xhdpi", fontScale = 1.8f)
    fun largeTextKeepsTheDeckInOrderAndTheHeadingStable() {
        show()
        val before = bounds()
        compose.onNodeWithText("Mimic Tooth").performClick()
        assertEquals(before, bounds())
        val order = deck.drop(4).mapIndexed { i, item ->
            compose.onNodeWithContentDescription("Transmutation #${i + 1}: ${item.name}")
                .assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(order.first().bottom <= order.last().top)
        assertTrue(order.zipWithNext().all { (a, b) -> a.bottom <= b.top || a.top == b.top && a.right <= b.left })
        capture("catalyst-wrapped")
    }

    private fun capture(name: String): Bitmap {
        val image = compose.captureWindow(compose.activity.window)
        if (System.getenv("SEEDSEEKER_SHOWCASE") == "1") {
            val output = File("build/outputs/scout-ui/$name.png")
            output.parentFile?.mkdirs()
            output.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        return image
    }
}
