// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SpdGreen
import java.util.Locale

/** All ranges, including the different ceilings for Exactly and At least, come from the draft. */
@Composable
internal fun RequirementOptions(form: SheetForm, change: (SheetChange) -> Unit) {
    val tier = form.tier
    if (tier.visible) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionLabel("Tier")
            ModeButtons(tier.modes, tier.mode) { change(SheetChange.tierMode(it)) }
            if (tier.valueVisible) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    val label = when (tier.mode) {
                        "at_most" -> "Maximum tier"
                        "at_least" -> "Minimum tier"
                        else -> "Exact tier"
                    }
                    Text(label, Modifier.weight(1f), style = MaterialTheme.typography.labelLarge)
                    Text(tier.valueLabel, Modifier.weight(1f), color = SpdGreen,
                        style = MaterialTheme.typography.labelLarge, textAlign = TextAlign.End)
                }
                StepSlider(tier.value, tier.min..tier.max, tier.valueLabel) { change(SheetChange.tier(it)) }
            }
        }
    }
    val upgrade = form.upgrade
    if (upgrade.visible) {
        Column(Modifier.animateContentSize(LayoutSizeSpring), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionLabel("Upgrade")
            ModeButtons(upgrade.modes, upgrade.mode) { change(SheetChange.upgradeMode(it)) }
            if (upgrade.valueVisible) UpgradeLevels(upgrade) { change(SheetChange.upgrade(it)) }
        }
    }
    val effect = form.effect
    if (effect.visible) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionLabel(effect.label)
            ModeButtons(effect.modes, effect.mode) { change(SheetChange.effectMode(it)) }
            if (effect.choicesVisible) {
                effect.groups.forEach { group ->
                    EffectGrid(
                        heading = group.label.uppercase(Locale.ROOT),
                        choices = effect.choices.filter { it.group == group.value },
                        headingColor = if (group.value == "curse") MaterialTheme.colorScheme.error else SpdGreen,
                        onToggle = { change(SheetChange.toggleEffect(it)) },
                    )
                }
                HelpText(effect.caption)
            }
        }
    }
}

@Composable
internal fun SectionLabel(title: String) {
    Text(title, Modifier.padding(start = 6.dp).semantics { heading() },
        style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.secondary)
}

/** Move one thumb between the choices. Keep a full-sized touch target around each label. */
@Composable
private fun ModeButtons(modes: List<SheetOption<String>>, selected: String, onSelect: (String) -> Unit) {
    val style = MaterialTheme.typography.labelLarge
    val colors = MaterialTheme.colorScheme
    val measure = rememberTextMeasurer()
    BoxWithConstraints(Modifier.fillMaxWidth().selectableGroup()) {
        val widths = with(LocalDensity.current) {
            modes.map { maxOf(48.dp.toPx(), measure.measure(it.label, style).size.width + 20.dp.toPx()) }
        }
        val available = constraints.maxWidth.toFloat()
        if (widths.sum() > available) {
            // Large type can need more room than a single line can give it.
            Column(Modifier.clip(MaterialTheme.shapes.large).background(colors.surfaceContainerLow)) {
                modes.forEach { mode ->
                    val active = mode.value == selected
                    Row(
                        Modifier.fillMaxWidth().background(if (active) colors.secondaryContainer else Color.Transparent)
                            .selectable(active, role = Role.RadioButton) { onSelect(mode.value) }
                            .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(mode.label, Modifier.weight(1f), style = style)
                        RadioButton(selected = active, onClick = null)
                    }
                }
            }
        } else {
            val ideal = available / modes.size
            val weights = if (widths.all { it <= ideal }) List(modes.size) { 1f / modes.size }
                else widths.map { (it + (available - widths.sum()) / modes.size) / available }
            val index = modes.indexOfFirst { it.value == selected }.coerceAtLeast(0)
            val motion = if (LocalMotionEnabled.current) MaterialTheme.motionScheme.fastSpatialSpec<Float>() else snap()
            val start by animateFloatAsState(weights.take(index).sum(), motion, label = "mode-start")
            val span by animateFloatAsState(weights[index], motion, label = "mode-width")
            Row(
                Modifier.fillMaxWidth().clip(CircleShape).background(colors.surfaceContainerLowest)
                    .drawBehind {
                        val inset = 4.dp.toPx()
                        val x = if (layoutDirection == LayoutDirection.Ltr) start else 1f - start - span
                        drawRoundRect(
                            colors.surfaceVariant, Offset(x * size.width + inset, inset),
                            Size(size.width * span - 2 * inset, size.height - 2 * inset), CornerRadius(size.height / 2),
                        )
                    },
            ) {
                modes.forEachIndexed { i, mode ->
                    val active = mode.value == selected
                    Box(
                        Modifier.weight(weights[i]).clip(CircleShape)
                            .selectable(active, role = Role.RadioButton) { onSelect(mode.value) }
                            .heightIn(min = 48.dp).padding(vertical = 6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(mode.label, style = style, color = if (active) colors.onSurface else colors.onSurfaceVariant)
                    }
                }
            }
        }
    }
}

@Composable
private fun UpgradeLevels(upgrade: SheetRange, change: (Int) -> Unit) {
    val colors = MaterialTheme.colorScheme
    BoxWithConstraints(Modifier.fillMaxWidth().selectableGroup().semantics { stateDescription = upgrade.valueLabel }) {
        val levels = upgrade.min..upgrade.max
        val width = maxOf(48.dp, 34.dp * LocalDensity.current.fontScale)
        val columns = ((maxWidth + 6.dp) / (width + 6.dp)).toInt().coerceAtLeast(1)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            levels.chunked(columns).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    row.forEach { level ->
                        val active = level == upgrade.value
                        val fill by animateColorAsState(
                            if (active) SpdGreen else colors.surfaceContainerHighest, label = "upgrade-level",
                        )
                        Box(
                            Modifier.weight(1f).clip(MaterialTheme.shapes.medium).background(fill)
                                .selectable(active, role = Role.RadioButton) { change(level) }
                                .heightIn(min = 48.dp).padding(vertical = 6.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text("+$level", style = MaterialTheme.typography.titleMedium, fontFamily = FontFamily.Monospace,
                                fontWeight = FontWeight.Bold, color = if (active) colors.onPrimary else colors.onSurface)
                        }
                    }
                }
            }
        }
    }
}

/**
 * Effects under a small heading, as chips. Each chip carries the colour the
 * effect makes an item glow in the game, pulsing when picked.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun EffectGrid(
    heading: String,
    choices: List<SheetEffect>,
    headingColor: Color,
    onToggle: (String) -> Unit,
) {
    Text(
        heading,
        modifier = Modifier.padding(vertical = 4.dp),
        style = MaterialTheme.typography.labelSmall,
        letterSpacing = 1.sp,
        color = headingColor,
    )
    // Chips wrap tightly: the 48dp touch margin would double every row gap
    // on a list this long, and each chip is still 32dp tall and full-width tappable.
    CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 0.dp) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.fillMaxWidth().padding(bottom = 4.dp),
    ) {
        choices.forEach { choice ->
            val checked = choice.selected
            val glow = ItemGlows.forEffect(choice.value)
            FilterChip(
                selected = checked,
                onClick = { onToggle(choice.value) },
                label = { Text(choice.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                leadingIcon = {
                    val dot = glow?.color ?: MaterialTheme.colorScheme.outline
                    Box(
                        Modifier
                            .size(if (checked) 14.dp else 10.dp)
                            .popOnChange(checked, peak = 1.5f)
                            .clip(CircleShape)
                            // Black glows (curses, Grim, Stone) get a light rim to read on dark.
                            .background(MaterialTheme.colorScheme.onSurface.copy(alpha = if (dot.luminanceLow()) 0.5f else 0f))
                            .padding(if (dot.luminanceLow()) 1.5.dp else 0.dp)
                            .clip(CircleShape)
                            .background(dot),
                    )
                },
                shape = CircleShape,
            )
        }
    }
    }
}

private fun Color.luminanceLow(): Boolean = (red * 0.299f + green * 0.587f + blue * 0.114f) < 0.18f
