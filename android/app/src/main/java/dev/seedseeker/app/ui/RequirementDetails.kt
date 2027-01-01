// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.ChipView
import dev.seedseeker.app.model.SheetChange
import dev.seedseeker.app.model.SheetForm
import dev.seedseeker.app.ui.theme.SpdGreen

/** Keep the save action reachable even with a long list of effects or large text. */
@Composable
internal fun ColumnScope.RequirementDetails(
    form: SheetForm,
    notice: String?,
    change: (SheetChange) -> Unit,
    onRemove: (() -> Unit)?,
    onSave: () -> Unit,
) {
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        val pinPreview = maxHeight >= 480.dp && maxWidth >= 340.dp && LocalDensity.current.fontScale <= 1.3f
        Column(Modifier.padding(horizontal = 16.dp)) {
            if (pinPreview) ItemPreview(form)
            Column(
                Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()).padding(bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (!pinPreview) ItemPreview(form)
                RequirementOptions(form, change)
                RequirementRules(form, change)
            }
        }
    }
    if (notice != null || form.errors.isNotEmpty()) {
        Text(
            (listOfNotNull(notice) + form.errors).joinToString("\n"),
            modifier = Modifier.padding(horizontal = 16.dp).heightIn(max = 88.dp).verticalScroll(rememberScrollState())
                .background(MaterialTheme.colorScheme.errorContainer, MaterialTheme.shapes.medium).padding(12.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
            color = MaterialTheme.colorScheme.onErrorContainer,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    DetailActions(form, onRemove, onSave)
}

/** The engine's live chip face, with the board's tags and a single spoken summary. */
@Composable
private fun ItemPreview(form: SheetForm) {
    val chip = form.preview
    val item = chip?.item ?: form.item.value?.let(ItemCatalog::findById)
    val colors = MaterialTheme.colorScheme
    val title = chip?.title ?: form.title
    val glows = chip?.effect?.takeUnless { it.anyEnchantment }?.let { ItemGlows.forEffects(it.effects) }.orEmpty()
    val accent = glows.firstOrNull()?.color ?: SpdGreen
    Row(
        Modifier.fillMaxWidth().padding(start = 4.dp, top = 6.dp, bottom = 16.dp)
            .clearAndSetSemantics {
                heading()
                contentDescription = if (chip == null) title else
                    (listOf(chip.description) + chip.relations).joinToString(", ")
            },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        ShapeBackdrop(
            SeekerShapes.Seed, accent.copy(alpha = 0.13f),
            Modifier.size(72.dp).background(Brush.radialGradient(listOf(accent.copy(alpha = 0.15f), Color.Transparent))),
        ) {
            val sprite = Modifier.popOnChange(chip?.tags, peak = 1.08f)
            if (item == null) {
                WildcardSprite(chip?.kind ?: form.kind, 46)
            } else {
                ItemSprite(item, glows = glows, modifier = sprite.size(50.dp))
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(title, style = MaterialTheme.typography.titleLarge)
            if (chip != null) {
                PreviewBadges(chip, form.source.label.takeIf { form.source.visible && form.source.value != null })
            }
        }
    }
}

@Composable
private fun PreviewBadges(chip: ChipView, source: String?) {
    val colors = MaterialTheme.colorScheme
    FlowRow(
        modifier = Modifier.animateContentSize(LayoutSizeSpring),
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        chip.tags.forEach { ChipTag(it) }
        if (chip.uncursed) UncursedTag()
        chip.effect?.let { effect ->
            if (effect.effects.size > 1) {
                EffectCountBadge(ItemGlows.forEffects(effect.effects), effect.label)
            } else {
                Text(effect.label, style = MaterialTheme.typography.labelMedium, color = colors.onSecondaryContainer)
            }
        }
        chip.trailingTags.forEach { ChipTag(it) }
        listOfNotNull(chip.countBadge, chip.totalBadge).forEach {
            ItemTag(it.text, colors.secondaryContainer, colors.onSecondaryContainer)
        }
        if (source != null) {
            Text(source, style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
        }
        if (chip.details.isNotEmpty() && chip.tags.isEmpty() && chip.effect == null && chip.trailingTags.isEmpty() &&
            chip.countBadge == null && !chip.uncursed && source == null
        ) {
            Text(chip.details.joinToString(" · "), style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun DetailActions(form: SheetForm, onRemove: (() -> Unit)?, onSave: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, top = 10.dp, end = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (!form.adding && onRemove != null) {
            FilledTonalIconButton(
                onClick = onRemove,
                modifier = Modifier.size(54.dp),
                colors = IconButtonDefaults.filledTonalIconButtonColors(
                    containerColor = MaterialTheme.colorScheme.errorContainer,
                    contentColor = MaterialTheme.colorScheme.onErrorContainer,
                ),
            ) {
                Icon(Icons.Filled.Delete, when {
                    form.resinPicked -> "Remove Arcane Resin"
                    form.inCluster -> "Remove alternative"
                    else -> "Remove requirement"
                })
            }
        }
        val interaction = remember { MutableInteractionSource() }
        Button(
            onClick = onSave,
            enabled = form.canSave,
            colors = ButtonDefaults.buttonColors(
                disabledContainerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
            ),
            modifier = Modifier.weight(1f).heightIn(min = 54.dp)
                .pressScale(interaction, pressed = 0.96f).shakeOnChange(form.errors.firstOrNull()),
            shapes = ButtonDefaults.shapes(),
            interactionSource = interaction,
        ) {
            Icon(if (form.adding) Icons.Filled.Add else Icons.Filled.Check, null, Modifier.size(22.dp))
            Spacer(Modifier.width(8.dp))
            Text(if (form.adding) "Add" else "Save", style = MaterialTheme.typography.titleMedium)
        }
    }
}
