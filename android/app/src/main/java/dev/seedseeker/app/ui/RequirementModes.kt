// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.SheetOption
import dev.seedseeker.app.model.SheetRange
import dev.seedseeker.app.ui.theme.SpdGreen
import kotlin.math.roundToInt

/** Connected Material buttons. Reserve space for the labels before expanding the selected choice. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun <T> ModeButtons(
    modes: List<SheetOption<T>>,
    selected: T,
    accent: Color = SpdGreen,
    onSelect: (T) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val style = MaterialTheme.typography.labelLarge
    val measure = rememberTextMeasurer()
    val gap = ButtonGroupDefaults.ConnectedSpaceBetween
    BoxWithConstraints(Modifier.fillMaxWidth().selectableGroup()) {
        val widths = with(LocalDensity.current) {
            modes.map { maxOf(48.dp, measure.measure(it.label, style).size.width.toDp() + 20.dp) }
        }
        val available = maxWidth - gap * (modes.size - 1)
        val spare = available - widths.reduce { a, b -> a + b }
        if (spare < 0.dp) {
            Column(Modifier.clip(MaterialTheme.shapes.large).background(colors.surfaceContainerHigh)) {
                modes.forEach { mode ->
                    val active = mode.value == selected
                    Row(
                        Modifier.fillMaxWidth().background(if (active) accent.copy(alpha = 0.14f) else Color.Transparent)
                            .selectable(active, role = Role.RadioButton) { onSelect(mode.value) }
                            .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(mode.label, Modifier.weight(1f), style = style)
                        RadioButton(active, null, colors = RadioButtonDefaults.colors(selectedColor = accent))
                    }
                }
            }
        } else {
            val expand = if (spare >= 28.dp) 24.dp else 0.dp
            val motion = if (LocalMotionEnabled.current) MaterialTheme.motionScheme.fastSpatialSpec<Float>() else snap()
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(gap)) {
                modes.forEachIndexed { index, mode ->
                    val active = mode.value == selected
                    val base = widths[index] + (spare - expand) / modes.size
                    val progress by animateFloatAsState(if (active) 1f else 0f, motion, label = "mode-expansion")
                    val width = base + expand * progress
                    ToggleButton(
                        checked = active,
                        onCheckedChange = { if (it) onSelect(mode.value) },
                        modifier = Modifier.weight(width.value).heightIn(min = 48.dp).semantics {
                            role = Role.RadioButton
                            this.selected = active
                        },
                        shapes = when (index) {
                            0 -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                            modes.lastIndex -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                            else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
                        },
                        colors = ToggleButtonDefaults.toggleButtonColors(
                            containerColor = colors.surfaceContainerHighest, contentColor = colors.onSurface,
                            checkedContainerColor = accent, checkedContentColor = colors.surfaceContainerLowest,
                        ),
                        contentPadding = PaddingValues(horizontal = 5.dp, vertical = 8.dp),
                    ) {
                        if (expand > 0.dp && progress > 0f) {
                            val fraction = progress.coerceAtMost(1f)
                            Icon(Icons.Filled.Check, null, Modifier.size(18.dp * fraction).alpha(fraction))
                            Spacer(Modifier.width(4.dp * fraction))
                        }
                        Text(mode.label, style = style)
                    }
                }
            }
        }
    }
}

/** Use Material's discrete slider for touch, keyboard, TalkBack and RTL. The thumb carries the current level. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun UpgradeSlider(upgrade: SheetRange, change: (Int) -> Unit) {
    if (upgrade.min == upgrade.max) {
        Text(upgrade.valueLabel, style = MaterialTheme.typography.labelLarge, color = SpdGreen)
        return
    }
    val interactions = remember { MutableInteractionSource() }
    val haptics = LocalHapticFeedback.current
    val colors = SliderDefaults.colors(
        activeTrackColor = SpdGreen,
        activeTickColor = MaterialTheme.colorScheme.onPrimary,
        inactiveTrackColor = MaterialTheme.colorScheme.surfaceVariant,
        inactiveTickColor = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    Slider(
        value = upgrade.value.toFloat(),
        onValueChange = { position ->
            val level = position.roundToInt().coerceIn(upgrade.min, upgrade.max)
            if (level != upgrade.value) {
                haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                change(level)
            }
        },
        valueRange = upgrade.min.toFloat()..upgrade.max.toFloat(),
        steps = upgrade.max - upgrade.min - 1,
        interactionSource = interactions,
        colors = colors,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).semantics {
            contentDescription = "Upgrade level"
            stateDescription = upgrade.valueLabel
        },
        track = { state ->
            SliderDefaults.Track(
                sliderState = state, colors = colors, modifier = Modifier.height(22.dp),
                thumbTrackGapSize = 5.dp, trackInsideCornerSize = 5.dp,
            )
        },
        thumb = {
            val dragging by interactions.collectIsDraggedAsState()
            val pressed by interactions.collectIsPressedAsState()
            val roundness by animateFloatAsState(
                if (dragging || pressed) 28f else 50f,
                if (LocalMotionEnabled.current) MaterialTheme.motionScheme.fastSpatialSpec() else snap(),
                label = "upgrade-thumb",
            )
            Box(
                Modifier.clearAndSetSemantics {}.sizeIn(minWidth = 56.dp, minHeight = 48.dp)
                    .padding(vertical = 3.dp)
                    .background(SpdGreen, RoundedCornerShape(roundness.roundToInt().coerceIn(0, 50)))
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    "+${upgrade.value}", style = MaterialTheme.typography.titleMedium,
                    fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.surfaceContainerLowest,
                )
            }
        },
    )
}
