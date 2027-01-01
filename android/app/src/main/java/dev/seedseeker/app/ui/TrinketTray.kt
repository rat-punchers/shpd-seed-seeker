// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import dev.seedseeker.app.model.CatalogItem
import kotlin.math.PI
import kotlin.math.sin

/** A single outline grows down from the strip and opens out to the left. */
private class TrayShape(val anchor: Dp, val progress: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density) = with(density) {
        val right = size.width
        val stem = (right - anchor.toPx()).coerceAtLeast(0f)
        val top = 4.dp.toPx() * (1 - progress)
        val shoulder = 48.dp.toPx()
        val bottom = shoulder - top + (size.height - shoulder) * progress
        val radius = minOf(20.dp.toPx(), (right - stem) / 2)
        val spread = ((bottom - shoulder - radius) / size.height.coerceAtLeast(1f) * 5f).coerceIn(0f, 1f)
        val left = stem * (1 - progress * spread)
        val inner = minOf(radius, (stem - left) / 2)
        val outer = minOf(inner, (bottom - shoulder).coerceAtLeast(0f) / 2)
        Outline.Generic(Path().apply {
            moveTo(stem + radius, top)
            lineTo(right - radius, top)
            quadraticTo(right, top, right, top + radius)
            lineTo(right, bottom - radius)
            quadraticTo(right, bottom, right - radius, bottom)
            lineTo(left + radius, bottom)
            quadraticTo(left, bottom, left, bottom - radius)
            if (stem > left) {
                lineTo(left, shoulder + outer)
                quadraticTo(left, shoulder, left + outer, shoulder)
                lineTo(stem - inner, shoulder)
                quadraticTo(stem, shoulder, stem, shoulder - inner)
            }
            lineTo(stem, top + radius)
            quadraticTo(stem, top, stem + radius, top)
            close()
        })
    }
}

@Composable
internal fun TrinketTray(
    choices: List<CatalogItem>,
    current: CatalogItem?,
    anchorWidth: Dp,
    progress: Float,
    modifier: Modifier = Modifier,
    onClose: () -> Unit,
    onPick: (CatalogItem?) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    // The panel leads the sprites. Fade the labels in only after the surface
    // covers the underlying loot, also when running the animation in reverse.
    val panel = (progress / 0.68f).coerceAtMost(1f)
    val reveal = ((progress - 0.68f) / 0.32f).coerceIn(0f, 1f)
    BoxWithConstraints(modifier) {
        val width = maxWidth
        val columns = if (width < 320.dp || LocalDensity.current.fontScale > 1.15f) 2 else 4
        Surface(
            Modifier.matchParentSize(), shape = TrayShape(anchorWidth, panel),
            color = colors.surfaceContainerHigh, shadowElevation = 8.dp * progress,
        ) {}
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).selectableGroup()) {
            Row(
                Modifier.fillMaxWidth().height(48.dp).alpha(reveal)
                    .clickable(role = Role.Button, onClickLabel = "Close trinkets", onClick = onClose),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.End,
            ) {
                Row(
                    Modifier.width(anchorWidth), horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Trinkets", style = MaterialTheme.typography.titleMedium,
                        color = colors.onSurface, fontWeight = FontWeight.Bold)
                    Icon(Icons.Filled.KeyboardArrowUp, null, Modifier.padding(start = 8.dp), tint = colors.primary)
                }
            }
            Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                choices.chunked(columns).forEachIndexed { row, cells ->
                    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        cells.forEachIndexed { col, item ->
                            val fraction = (row * columns + col + 0.5f) / choices.size
                            val origin = width - anchorWidth * (1f - fraction)
                            TrinketOption(
                                item, item == current, origin, progress, reveal,
                                Modifier.weight(1f).fillMaxHeight(),
                            ) { onPick(item) }
                        }
                    }
                }
                val clear = current == null
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).alpha(reveal)
                        .clip(RoundedCornerShape(16.dp))
                        .background(if (clear) colors.primaryContainer else colors.surfaceContainerHighest)
                        .selectable(clear, role = Role.RadioButton) { onPick(null) },
                    horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (clear) Icon(Icons.Filled.Check, null, Modifier.size(18.dp), tint = colors.onPrimaryContainer)
                    Text("No trinket", Modifier.padding(6.dp), style = MaterialTheme.typography.labelLarge,
                        color = if (clear) colors.onPrimaryContainer else colors.onSurface)
                }
            }
        }
    }
}

@Composable
private fun TrinketOption(
    item: CatalogItem,
    active: Boolean,
    originX: Dp,
    progress: Float,
    reveal: Float,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val background = if (active) colors.primary else colors.surfaceContainerHighest
    Column(
        modifier.then(if (progress == 1f) Modifier.clip(RoundedCornerShape(16.dp)) else Modifier)
            .background(background.copy(alpha = reveal), RoundedCornerShape(16.dp))
            .selectable(active, role = Role.RadioButton, onClick = onClick).padding(vertical = 12.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // Translate the sprite alone. Its stable slot still measures the real destination,
        // including a second row when large text would crowd all four names.
        var center by remember { mutableStateOf(Offset.Zero) }
        Box(Modifier.size(44.dp).onGloballyPositioned {
            center = it.positionInRoot() + Offset(it.size.width / 2f, it.size.height / 2f)
        }.clearAndSetSemantics {}) {
            ItemSprite(item, modifier = Modifier.fillMaxSize().graphicsLayer {
                val remaining = 1f - progress
                translationX = (originX.toPx() - center.x) * remaining
                translationY = (24.dp.toPx() - center.y) * remaining
                val scale = 1f - (16f / 44f) * remaining + 0.18f * sin(PI * progress).toFloat()
                scaleX = scale
                scaleY = scale
            })
        }
        Text(
            item.name, Modifier.alpha(reveal), textAlign = TextAlign.Center,
            style = MaterialTheme.typography.labelMedium, fontWeight = FontWeight.Bold,
            color = if (active) colors.onPrimary else colors.onSurface,
        )
    }
}
