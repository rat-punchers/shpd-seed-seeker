// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.layout.layout
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import dev.seedseeker.app.model.CatalogItem
import dev.seedseeker.app.ui.theme.SpdGreen

private val tileLabelStyle
    @Composable get() = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)

/** Measure names at their destination width once. They must not rewrap as the cells move. */
@Composable
internal fun rememberTrinketCells(choices: List<CatalogItem>, width: Dp, top: Dp): List<TrinketCell> {
    val density = LocalDensity.current
    val measure = rememberTextMeasurer()
    val style = tileLabelStyle
    return remember(choices, width, top, density, measure, style) {
        with(density) {
            val columns = if (width < 320.dp || fontScale > 1.15f) 2 else 4
            var y = top
            buildList {
                for (row in choices.chunked(columns)) {
                    val w = (width - 20.dp - 4.dp * (row.size - 1)) / row.size
                    val constraints = Constraints(maxWidth = (w - 4.dp).roundToPx().coerceAtLeast(1))
                    val h = 76.dp + row.maxOf { measure.measure(it.name, style, constraints = constraints).size.height }.toDp()
                    repeat(row.size) { i -> add(TrinketCell(10.dp + (w + 4.dp) * i, y, w, h)) }
                    y += h + 6.dp
                }
            }
        }
    }
}

@Composable
internal fun TrinketTray(
    choices: List<CatalogItem>,
    current: CatalogItem?,
    anchorWidth: Dp,
    progress: () -> Float,
    modifier: Modifier = Modifier,
    onClose: () -> Unit,
    onPick: (CatalogItem?) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val scroll = rememberScrollState()
    val layoutDirection = LocalLayoutDirection.current
    val open by remember(progress) { derivedStateOf { progress() == 1f } }
    BoxWithConstraints(modifier) {
        val width = maxWidth
        val destinations = rememberTrinketCells(choices, width, top = 58.dp)
        // Read the clock in layout and drawing. In particular, don't recompose
        // or remeasure the names at every intermediate tile width.
        val frame by remember(progress, anchorWidth, width, destinations) {
            derivedStateOf { TrayFrame(progress(), anchorWidth, width, destinations) }
        }
        val clear = current == null
        val clearTop = destinations.last().let { it.y + it.height + 6.dp }
        val clearPress = remember { MutableInteractionSource() }
        val closePress = remember { MutableInteractionSource() }
        Box(
            Modifier.fillMaxWidth().verticalScroll(scroll, enabled = open)
                .graphicsLayer { translationY = scroll.value * (1 - frame.travel) }
                .selectableGroup(),
        ) {
            Spacer(
                Modifier.matchParentSize().graphicsLayer {
                    alpha = frame.progress.phase(0f, 0.17f)
                    shape = TrayShape(anchorWidth, frame)
                    clip = true
                    shadowElevation = 8.dp.toPx() * frame.travel
                }.background(colors.surfaceContainerHigh),
            )
            // Reserve the final footprint throughout. The footer emerges from
            // behind the last row at its natural text size.
            Column(Modifier.fillMaxWidth().padding(horizontal = 10.dp).padding(top = clearTop, bottom = 10.dp)) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp)
                        .graphicsLayer {
                            alpha = frame.footer.phase(0.38f, 1f)
                            val inset = (width - anchorWidth).toPx() * (1 - frame.spread)
                            translationX = if (layoutDirection == LayoutDirection.Ltr) inset / 2 else -inset / 2
                            scaleX = (1f - inset / size.width).coerceIn(0f, 1f)
                            scaleY = scaleX
                            translationY = frame.lastEdge.toPx() - (clearTop - 6.dp).toPx() - (1 - frame.footer) * size.height
                        }
                        .clip(RoundedCornerShape(16.dp))
                        .background(if (clear) colors.primaryContainer else colors.surfaceContainerHighest)
                        .selectable(clear, clearPress, indication = null, enabled = open, role = Role.RadioButton) { onPick(null) },
                    horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (clear) Icon(Icons.Filled.Check, null, Modifier.size(18.dp), tint = colors.onPrimaryContainer)
                    Text("No trinket", Modifier.padding(6.dp), style = MaterialTheme.typography.labelLarge,
                        color = if (clear) colors.onPrimaryContainer else colors.onSurface)
                }
            }
            Row(
                Modifier.align(Alignment.TopEnd).width(anchorWidth).height(48.dp)
                    .graphicsLayer { alpha = frame.travel.phase(0.63f, 0.96f) }
                    .clickable(closePress, indication = null, enabled = open, role = Role.Button, onClickLabel = "Close trinkets", onClick = onClose),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center,
            ) {
                Text("Trinkets", style = MaterialTheme.typography.titleMedium, color = colors.onSurface, fontWeight = FontWeight.Bold)
                Icon(Icons.Filled.KeyboardArrowUp, null, Modifier.padding(start = 8.dp), tint = colors.primary)
            }
            choices.forEachIndexed { i, item ->
                TrinketTile(
                    item, i, choices.lastIndex, item == current, destinations[i],
                    frame = { frame }, enabled = open, onPick = { onPick(item) },
                )
            }
        }
    }
}

/** A single surface carries its own artwork, press, selection and label from end to end. */
@Composable
internal fun TrinketTile(
    item: CatalogItem,
    index: Int,
    last: Int,
    active: Boolean,
    destination: TrinketCell,
    frame: (() -> TrayFrame)? = null,
    enabled: Boolean = false,
    onPick: (() -> Unit)? = null,
    matched: Boolean = false,
) {
    val colors = MaterialTheme.colorScheme
    val motion = LocalMotionEnabled.current
    val color by animateColorAsState(
        if (active) colors.primary else colors.surfaceContainerHighest,
        if (motion) tween(125) else snap(), label = "trinket-color",
    )
    val press = remember { MutableInteractionSource() }
    val hit = if (onPick == null) Modifier.clearAndSetSemantics {} else {
        Modifier.selectable(active, press, indication = null, enabled = enabled, role = Role.RadioButton, onClick = onPick)
            .semantics {
                when {
                    active && matched -> stateDescription = "Applied +3, matches requirement"
                    active -> stateDescription = "Applied +3"
                    matched -> stateDescription = "Matches requirement"
                }
            }
    }
    fun cell() = frame?.invoke()?.cells?.get(index) ?: destination
    // Inline offers rest at their expanded size. Only the non-interactive strip omits names.
    fun spread() = frame?.invoke()?.spread ?: if (onPick == null) 0f else 1f
    Box(
        Modifier.offset { val c = cell(); IntOffset(c.x.roundToPx(), c.y.roundToPx()) }
            .layout { child, _ ->
                val c = cell()
                val tile = child.measure(Constraints.fixed(c.width.roundToPx(), c.height.roundToPx()))
                layout(tile.width, tile.height) { tile.placeRelative(0, 0) }
            }
            .then(if (motion && onPick != null) Modifier.pressScale(press, pressed = 0.96f) else Modifier)
            .graphicsLayer { shape = trinketShape(index, last, spread()); clip = true }
            .drawBehind { drawRect(color) }.then(hit),
        contentAlignment = Alignment.TopCenter,
    ) {
        ItemSprite(
            item,
            modifier = Modifier.layout { child, _ ->
                val side = lerp(28.dp, 44.dp, spread()).roundToPx()
                val sprite = child.measure(Constraints.fixed(side, side))
                layout(side, side) { sprite.placeRelative(0, lerp(6.dp, 12.dp, spread()).roundToPx()) }
            }.clearAndSetSemantics {},
        )
        if (matched) {
            Icon(
                Icons.Filled.Check, null,
                Modifier.align(Alignment.TopStart).padding(4.dp).size(16.dp)
                    .background(if (active) colors.onPrimary else SpdGreen, CircleShape).padding(2.dp),
                tint = if (active) colors.primary else colors.surfaceContainerLowest,
            )
        }
        if (onPick != null) {
            val darkInk by remember { derivedStateOf { color.luminance() > 0.18f } }
            Text(
                item.name,
                Modifier.requiredWidth(destination.width - 4.dp)
                    .graphicsLayer {
                        transformOrigin = TransformOrigin(0.5f, 0f)
                        translationY = lerp(34.dp, 64.dp, spread()).toPx()
                        // Keep each name within its own tile as the two rows unfold.
                        scaleX = minOf(1f, (cell().width - 4.dp).toPx() / size.width,
                            (cell().height.toPx() - translationY - 3.dp.toPx()) / size.height).coerceAtLeast(0f)
                        scaleY = scaleX
                        alpha = spread().phase(0.50f, 0.93f)
                    },
                style = tileLabelStyle,
                color = if (darkInk) colors.onPrimary else colors.onSurface,
            )
        }
    }
}
