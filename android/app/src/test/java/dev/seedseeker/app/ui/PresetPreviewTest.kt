// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.text.TextLayoutResult
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h800dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PresetPreviewTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    private var applied: QueryPreset? = null

    private fun preview(preset: QueryPreset) {
        compose.setContent {
            SeedSeekerTheme {
                PresetsDialog(listOf(preset), onApplyPreset = { applied = it }, onSavePreset = {},
                    onDeletePreset = {}, onDismiss = {})
            }
        }
        compose.onNodeWithText(preset.name).performClick()
        compose.onNodeWithText("Use preset").assertIsDisplayed()
        compose.onNodeWithText("≤ floor", substring = true).assertDoesNotExist()
    }

    @Test fun hidingTheLimitKeepsOtherConstraintsAndAppliesTheOriginalDepth() {
        val preset = BuiltInPresets.necromancer
        preview(preset)
        compose.onNodeWithText("Corpse Dust").assertIsDisplayed()
        compose.onNodeWithText("Use preset").performClick()
        compose.runOnIdle { assertEquals(14, applied?.query?.maximumDepth) }
    }

    @Test fun assassinShowsFinderTagsAndSpeaksTheFullRequirementsWithoutEditActions() {
        val preset = BuiltInPresets.guerillaAssassin
        preview(preset)
        for (text in listOf("Assassin's Blade", "+3", "F≤7", "Any armor", "Ring of Arcana", "+2↑")) {
            compose.onNodeWithText(text, useUnmergedTree = true).assertIsDisplayed()
        }
        val board = RequirementEditor.view(preset.query.requirements)
        for (item in board.items) {
            val description = item.chips.single().description
            compose.onNodeWithContentDescription(description).assertIsDisplayed().assertHasNoClickAction()
            compose.onNodeWithText(description, useUnmergedTree = true).assertDoesNotExist()
        }
        compose.onNodeWithContentDescription("Add requirement", useUnmergedTree = true).assertDoesNotExist()
        compose.onNodeWithText("Cancel").performClick()
        compose.runOnIdle { assertNull(applied) }
    }

    @Test @Config(qualifiers = "w412dp-h869dp-xhdpi", fontScale = 1.1f)
    fun longWandNameFitsBesideBothBadgesOnTheS10() {
        val preset = BuiltInPresets.disintegrate
        preview(preset)
        val wand = RequirementEditor.view(preset.query.requirements).items.first().chips.single()
        val layouts = mutableListOf<TextLayoutResult>()
        compose.onNodeWithText(wand.name, useUnmergedTree = true)
            .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
        assertFalse(layouts.single().isLineEllipsized(0))
        compose.onNodeWithText("+3↑", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithText("×3", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithContentDescription(requireNotNull(wand.countBadge).tooltip, substring = true)
            .assertIsDisplayed().assertHasNoClickAction()
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.3f)
    fun savedPreviewKeepsAlternativesResinBlanketsAndFloorRules() {
        val query = PresetQuery(
            requirements = listOf(
                ItemRequirement(1, null, 2, kind = ItemKind.WAND, alternativeGroup = 1),
                ItemRequirement(2, null, 3, kind = ItemKind.RING, alternativeGroup = 1),
                ItemRequirement(3, null, 1, kind = ItemKind.WAND, blanket = true),
            ),
            arcaneResin = 4, autoApplyTrinket = false,
            floorRequirements = listOf(FloorRequirement(17, FloorFeeling.DARK)),
        )
        val preset = QueryPreset(name = "Options", query = query)
        preview(preset)
        compose.onNodeWithText("or", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithContentDescription(" or ", substring = true).assertHasNoClickAction()
        compose.onNodeWithContentDescription("Arcane Resin,", substring = true).assertHasNoClickAction()
        compose.onNodeWithText("Blanket requirements").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Any wand, exactly +1", substring = true).assertHasNoClickAction()
        compose.onNodeWithText(query.floorRequirements.single().description).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("AutoTrinket off").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Use preset").performClick()
        compose.runOnIdle { assertEquals(preset, applied) }
    }
}
