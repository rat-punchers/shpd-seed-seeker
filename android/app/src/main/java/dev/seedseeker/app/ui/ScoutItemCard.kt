// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.RingGems
import dev.seedseeker.app.model.ScoutAccessibility
import dev.seedseeker.app.model.ScoutItem
import dev.seedseeker.app.ui.theme.*

/**
 * One row of a scouted world, drawn with the gems [ringGems] says that run holds.
 * A match the engine spends as an Arcane Resin donor ([resinDonor]) is marked in
 * the resin's violet instead of green.
 */
@Composable
internal fun ScoutItemCard(
    scoutItem: ScoutItem,
    ringGems: RingGems,
    matches: Boolean,
    resinDonor: Boolean = false,
    dimmed: Boolean = false,
    modifier: Modifier = Modifier,
    shape: Shape = MaterialTheme.shapes.large,
) {
    val hasStatusBadges = scoutItem.cursed || scoutItem.secret
    val colors = MaterialTheme.colorScheme
    val choice = scoutItem.accessibility as? ScoutAccessibility.Choice
    val tint = if (resinDonor) SpdResin else SpdGreen
    val background = if (matches) {
        tint.copy(alpha = if (resinDonor) 0.17f else 0.11f).compositeOver(colors.surfaceContainer)
    } else colors.surfaceContainer
    val accessibilityLabel = when (scoutItem.accessibility) {
        ScoutAccessibility.Independent -> null
        is ScoutAccessibility.Choice -> null
        is ScoutAccessibility.Scenarios ->
            "Route group ${scoutGroupLetter(scoutItem.accessibility.group)} · access changes with room choices"
    }

    Card(
        modifier = modifier.fillMaxWidth().alpha(if (dimmed) 0.45f else 1f),
        shape = shape,
        colors = CardDefaults.cardColors(containerColor = background),
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val measurer = rememberTextMeasurer()
            val typography = MaterialTheme.typography
            val density = LocalDensity.current
            val tagStyle = itemTagStyle
            val tagPadding = itemTagPadding
            fun textWidth(text: String, style: androidx.compose.ui.text.TextStyle) =
                measurer.measure(text, style, softWrap = false).size.width
            // The end color is part of the card, clipped by its grouped corners. Both roles
            // reserve the same width, even when the icon stacks above the label.
            val compact = maxWidth < 340.dp || density.fontScale > 1.15f
            val edgeWidth = if (matches) with(density) {
                val label = textWidth("match", matchStyle).toDp()
                label + if (compact) 16.dp else 40.dp
            } else 0.dp
            val inset = if (compact && matches) 10.dp else 14.dp
            val gap = if (compact && matches) 8.dp else 14.dp
            val stackedBadges = hasStatusBadges && with(density) {
                val titleWidth = textWidth(scoutItem.item.name, typography.titleMedium)
                fun tagWidth(label: String) = textWidth(label, tagStyle) + 2 * tagPadding.roundToPx() + 8.dp.roundToPx()
                val upgradeWidth = if (scoutItem.displayedUpgrade != 0) {
                    tagWidth("+${scoutItem.displayedUpgrade}")
                } else 0
                val curseWidth = if (scoutItem.cursed) tagWidth("cursed") else 0
                val secretWidth = if (scoutItem.secret) tagWidth("secret") else 0
                val fixed = 40.dp + gap + inset * 2 + edgeWidth
                titleWidth + upgradeWidth + curseWidth + secretWidth + fixed.roundToPx() > constraints.maxWidth
            }
            Row(
                Modifier.padding(end = edgeWidth).fillMaxWidth().padding(horizontal = inset, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ItemSprite(
                    item = scoutItem.item,
                    spriteIndex = ringGems.spriteIndexFor(scoutItem.item),
                    glows = listOfNotNull(ItemGlows.forItem(
                        kind = scoutItem.item.kind, effect = scoutItem.effect, cursed = scoutItem.cursed,
                    )),
                    modifier = Modifier.size(40.dp),
                )
                Spacer(Modifier.width(gap))
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        ScoutItemTitle(scoutItem.item.name, Modifier.weight(1f, fill = false))
                        if (scoutItem.displayedUpgrade != 0) {
                            Spacer(Modifier.width(8.dp))
                            UpgradeTag("+${scoutItem.displayedUpgrade}")
                        }
                        if (!stackedBadges && hasStatusBadges) {
                            Row(Modifier.padding(start = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                ScoutItemBadges(scoutItem)
                            }
                        }
                    }
                    ScoutItemDetails(scoutItem, choice, stackedBadges)
                    accessibilityLabel?.let {
                        Spacer(Modifier.height(2.dp))
                        Text(
                            it,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            if (matches) {
                Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
                    ScoutMatchEdge(resinDonor, compact, Modifier.width(edgeWidth).fillMaxHeight())
                }
            }
        }
    }
}

@Composable
private fun ScoutItemDetails(scoutItem: ScoutItem, choice: ScoutAccessibility.Choice?, stackedBadges: Boolean) {
    val effectIsCurse = scoutItem.effect != null &&
        ItemCatalog.cursesFor(scoutItem.item.kind).contains(scoutItem.effect)
    FlowRow(
        modifier = if (stackedBadges) Modifier.padding(top = 4.dp, bottom = 2.dp) else Modifier,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (stackedBadges) ScoutItemBadges(scoutItem)
        scoutItem.effect?.let { effect ->
            Text(
                effect,
                style = MaterialTheme.typography.bodySmall,
                color = if (effectIsCurse) SpdCurse else SpdTeal,
            )
        }
        Text(
            scoutItem.source.label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        choice?.let { ChoiceGroupLabel(it) }
    }
}

/** Preserve the complete name even at narrow widths or enlarged system fonts. */
@Composable
private fun ScoutItemTitle(name: String, modifier: Modifier = Modifier) {
    val style = MaterialTheme.typography.titleMedium.copy(color = MaterialTheme.colorScheme.onSurface)
    BasicText(
        name,
        modifier = modifier,
        style = style,
        maxLines = 1,
        autoSize = TextAutoSize.StepBased(minFontSize = 1.sp, maxFontSize = style.fontSize, stepSize = 0.25.sp),
    )
}

@Composable
private fun ScoutItemBadges(scoutItem: ScoutItem) {
    if (scoutItem.cursed) ItemTag("cursed", SpdDanger.copy(alpha = 0.16f), SpdCurse)
    if (scoutItem.secret) ItemTag("secret", SpdSecret.copy(alpha = 0.16f), SpdSecret)
}

private val matchStyle
    @Composable get() = MaterialTheme.typography.labelLarge.copy(fontFamily = FontFamily.SansSerif, fontWeight = FontWeight.Bold)

/** Keep the symbol as well as the label so the two types of match are clear without color. */
@Composable
private fun ScoutMatchEdge(donor: Boolean, compact: Boolean, modifier: Modifier) {
    val ink = MaterialTheme.colorScheme.surfaceContainerLowest
    val edge = modifier.testTag("scout-match-edge")
        .background(if (donor) SpdResinPill else SpdGreen)
        .semantics(mergeDescendants = true) {
            if (donor) contentDescription = "Arcane Resin donor match"
        }
    val content = @Composable {
        if (donor) {
            ItemSprite(arcaneResinItem, modifier = Modifier.size(18.dp).clearAndSetSemantics {})
        } else {
            Icon(Icons.Filled.Check, null, Modifier.size(18.dp), tint = ink)
        }
        Text(if (donor) "resin" else "match", style = matchStyle, color = ink, maxLines = 1)
    }
    if (compact) {
        Column(edge, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            content()
        }
    } else {
        Row(edge, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterHorizontally)) {
            content()
        }
    }
}
