// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SpdGreen
import dev.seedseeker.app.ui.theme.SpdUpgradeControl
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
            ModeButtons(upgrade.modes, upgrade.mode, accent = SpdUpgradeControl) { change(SheetChange.upgradeMode(it)) }
            if (upgrade.valueVisible) UpgradeSlider(upgrade) { change(SheetChange.upgrade(it)) }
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
