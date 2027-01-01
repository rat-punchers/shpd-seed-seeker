// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.ToggleButtonDefaults
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.CatalogItem
import dev.seedseeker.app.model.SheetChange
import dev.seedseeker.app.model.SheetForm

/** The item step: the category, the wildcard and weapon type, and the item grid. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ColumnScope.ItemStep(
    form: SheetForm,
    onChange: (SheetChange) -> Unit,
    onPickResin: (() -> Unit)?,
    onNext: () -> Unit,
) {
    // Category — connected toggle-button group (fixed chrome).
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        form.category.options.forEach { option ->
            ToggleButton(
                checked = option.value == form.category.value,
                onCheckedChange = { checked -> if (checked) onChange(SheetChange.category(option.value)) },
                colors = ToggleButtonDefaults.toggleButtonColors(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                ),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
            ) {
                Text(option.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }

    // The wildcard and Arcane Resin lead the item picker's options; the
    // items themselves are the grid's.
    val (choices, named) = remember(form.item.options) {
        form.item.options.partition { it.value == null || it.value == SheetChange.ARCANE_RESIN }
    }
    val tiles = remember(named) {
        named.mapNotNull { option -> option.value?.let(ItemCatalog::findById)?.let { option to it } }
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        choices.forEach { option ->
            if (option.value == SheetChange.ARCANE_RESIN) {
                // The query's resin is edited on a sheet of its own.
                if (onPickResin != null) FilterChip(selected = false, onClick = onPickResin, label = { Text(option.label) })
            } else {
                FilterChip(
                    selected = form.item.value == null,
                    onClick = { onChange(SheetChange.item(null)) },
                    label = { Text(option.label, maxLines = 1, softWrap = false) },
                )
            }
        }
        if (form.weaponType.visible) {
            form.weaponType.options.forEach { option ->
                FilterChip(
                    selected = option.value == form.weaponType.value,
                    onClick = { onChange(SheetChange.weaponType(option.value)) },
                    label = { Text(option.label, maxLines = 1, softWrap = false) },
                )
            }
        }
    }

    // Item picker — the only scrollable region on this step.
    LazyVerticalGrid(
        columns = GridCells.Adaptive(92.dp),
        modifier = Modifier
            .fillMaxWidth()
            .weight(1f),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(tiles, key = { (_, item) -> item.id }) { (option, item) ->
            ItemTile(
                item = item,
                label = option.label,
                selected = option.value == form.item.value,
                onClick = { onChange(SheetChange.item(option.value)) },
            )
        }
    }

    val nextInteraction = remember { MutableInteractionSource() }
    Button(
        onClick = onNext,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp)
            .padding(top = 10.dp)
            .heightIn(min = 56.dp)
            .pressScale(nextInteraction, pressed = 0.95f),
        shapes = ButtonDefaults.shapes(),
        interactionSource = nextInteraction,
    ) {
        Text("Next", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.width(8.dp))
        Icon(Icons.AutoMirrored.Filled.ArrowForward, contentDescription = null, modifier = Modifier.size(20.dp))
    }
}

/**
 * One pickable item, named [label]. Picking it grows a seal behind its
 * sprite, springs the tile and tints it in the primary colours.
 */
@Composable
internal fun ItemTile(item: CatalogItem, label: String, selected: Boolean, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val seal by animateFloatAsState(
        if (selected) 1f else 0f,
        spring(dampingRatio = 0.5f, stiffness = 400f),
        label = "tile-seal",
    )
    val container by animateColorAsState(
        if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHigh,
        label = "tile-container",
    )
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 118.dp)
            .pressScale(interaction)
            .selectable(selected = selected, interactionSource = interaction, indication = ripple(), onClick = onClick),
        shape = MaterialTheme.shapes.large,
        color = container,
        border = if (selected) {
            BorderStroke(2.dp, MaterialTheme.colorScheme.primary)
        } else {
            null
        },
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 7.dp, vertical = 9.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            // The seal is painted behind the sprite's own fixed box, spilling past
            // it, so its spring never moves the name below.
            val sealColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.28f)
            Box(
                Modifier.size(42.dp).drawBehind {
                    val side = 52.dp.toPx() * seal
                    if (side > 0.5f) {
                        drawPolygon(SeekerShapes.Seed, Offset((size.width - side) / 2f, (size.height - side) / 2f), side, sealColor)
                    }
                },
                contentAlignment = Alignment.Center,
            ) {
                ItemSprite(item, modifier = Modifier.fillMaxSize().graphicsLayer {
                    val scale = 1f + 0.12f * seal
                    scaleX = scale
                    scaleY = scale
                })
            }
            Spacer(Modifier.height(5.dp))
            Text(
                label,
                style = MaterialTheme.typography.labelSmall,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                textAlign = TextAlign.Center,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
            )
            item.tier?.let {
                Text(
                    "Tier $it",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}
