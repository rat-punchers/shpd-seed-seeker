// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Info
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.R
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SpdGreen

@Composable
internal fun RequirementRules(form: SheetForm, change: (SheetChange) -> Unit) {
    val transmutations = form.transmutations
    val stack = form.stack
    if (transmutations.visible || form.selectTrinket.visible) {
        RuleGroup {
            if (transmutations.visible) {
                RuleSwitch(transmutations.label, transmutations.enabled, { change(SheetChange.transmutationsEnabled(it)) }) {
                    if (transmutations.enabled) {
                        Stepper(transmutations.value, transmutations.valueLabel, transmutations.min..transmutations.max) {
                            change(SheetChange.transmutations(it))
                        }
                    }
                    if (transmutations.captionVisible) HelpText(transmutations.caption)
                }
            }
            val select = form.selectTrinket
            if (select.visible) {
                RuleSwitch(select.label, select.value, { change(SheetChange.selectTrinket(it)) }) { HelpText(select.caption) }
            }
        }
    }
    if (stack.visible || form.uncursed.visible || form.source.visible || form.floorLimit.visible) {
        RuleGroup {
            if (stack.visible) {
                CountRow(stack) { change(SheetChange.count(it)) }
                val levels = stack.countLevels
                if (levels.visible) {
                    RuleSwitch(levels.label, levels.enabled, { change(SheetChange.countLevels(it)) }) {
                        if (levels.captionVisible) HelpText(levels.caption)
                        if (levels.enabled) {
                            ValueLabel(levels.valueLabel)
                            StepSlider(levels.value, levels.min..levels.max, levels.valueLabel) { change(SheetChange.total(it)) }
                        }
                    }
                }
            }
            if (form.uncursed.visible) {
                RuleSwitch(form.uncursed.label, form.uncursed.value, { change(SheetChange.uncursed(it)) },
                    icon = { RuleIcon(R.drawable.ic_uncursed) }) { HelpText(form.uncursed.caption) }
            }
            if (form.source.visible) {
                SourceRow(if (form.resinPicked) "Wand source" else "Source", form.source) { change(SheetChange.source(it)) }
            }
            if (form.floorLimit.visible) {
                FloorRow(form.floorLimit, { change(SheetChange.floorLimitEnabled(it)) }, { change(SheetChange.floorLimit(it)) })
            }
            if (stack.visible && stack.copyDepth.visible) {
                FloorRow(stack.copyDepth, { change(SheetChange.copyDepthEnabled(it)) }, { change(SheetChange.copyDepth(it)) })
            }
        }
    }
    if (form.allowExtraCopies.visible || form.excludeResin.visible || form.resin.includeMageWand.visible) {
        WandRules(form, change)
    }
}

@Composable
private fun WandRules(form: SheetForm, change: (SheetChange) -> Unit) {
    var help by rememberSaveable { mutableStateOf(false) }
    Column {
        Row(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium)
                .clickable(role = Role.Button, onClickLabel = if (help) "Hide explanations" else "Show explanations") { help = !help }
                .semantics { stateDescription = if (help) "Expanded" else "Collapsed" }
                .heightIn(min = 48.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SectionLabel("Wand rules")
            Icon(Icons.Filled.Info, null, Modifier.size(18.dp),
                tint = if (help) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurfaceVariant)
        }
        RuleGroup {
            val mage = form.resin.includeMageWand
            if (mage.visible) {
                RuleSwitch(mage.label, mage.value, { change(SheetChange.includeMageWand(it)) }, icon = {
                    ItemCatalog.findById("wand_magic_missile")?.let {
                        ItemSprite(it, modifier = Modifier.size(24.dp).clearAndSetSemantics {})
                    }
                }) {
                    if (help) HelpText(mage.caption)
                }
            }
            val copies = form.allowExtraCopies
            if (copies.visible) {
                RuleSwitch(copies.label, copies.value, { change(SheetChange.allowExtraCopies(it)) },
                    icon = { RuleIcon(R.drawable.ic_copies) }) {
                    if (help) HelpText(copies.caption)
                }
            }
            val resin = form.excludeResin
            if (resin.visible) {
                RuleSwitch(resin.label, resin.value, { change(SheetChange.excludeResin(it)) },
                    icon = { ItemSprite(arcaneResinItem, modifier = Modifier.size(24.dp).clearAndSetSemantics {}) }) {
                    if (help) HelpText(resin.caption)
                }
            }
        }
    }
}

@Composable
private fun RuleGroup(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        content = content,
    )
}

@Composable
private fun Modifier.ruleSurface() = fillMaxWidth().clip(MaterialTheme.shapes.extraSmall)
    .background(MaterialTheme.colorScheme.surfaceContainerHigh)

@Composable
private fun RuleIcon(resource: Int) {
    Icon(painterResource(resource), null, Modifier.size(24.dp), tint = Color.Unspecified)
}

/** The whole row toggles. Its optional explanation and any dependent controls sit outside the tap target. */
@Composable
private fun RuleSwitch(
    label: String,
    checked: Boolean,
    change: (Boolean) -> Unit,
    icon: (@Composable () -> Unit)? = null,
    extra: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.ruleSurface().animateContentSize(LayoutSizeSpring)) {
        Row(
            Modifier.fillMaxWidth().toggleable(checked, role = Role.Switch, onValueChange = change)
                .heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            icon?.invoke()
            Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
            Switch(checked = checked, onCheckedChange = null)
        }
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            extra()
        }
    }
}

@Composable
private fun ValueLabel(label: String) {
    Text(label, style = MaterialTheme.typography.labelLarge, color = SpdGreen)
}

@Composable
private fun FloorRow(floors: SheetFloors, enable: (Boolean) -> Unit, select: (Int) -> Unit) {
    RuleSwitch(floors.label, floors.enabled, enable, icon = { RuleIcon(R.drawable.ic_steps) }) {
        if (floors.enabled) {
            ValueLabel(floors.valueLabel)
            val index = floors.options.indexOfFirst { it.value == floors.value }.coerceAtLeast(0)
            StepSlider(index, 0..floors.options.lastIndex, floors.valueLabel) { select(floors.options[it].value) }
        }
    }
}

@Composable
private fun CountRow(stack: SheetStack, change: (Int) -> Unit) {
    FlowRow(
        Modifier.ruleSurface().heightIn(min = 56.dp).padding(start = 16.dp, end = 8.dp, top = 6.dp, bottom = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            RuleIcon(R.drawable.ic_stack)
            Text(stack.label, Modifier.padding(start = 12.dp), style = MaterialTheme.typography.bodyLarge)
        }
        Stepper(stack.count, stack.valueLabel, stack.min..stack.max, change)
    }
}

@Composable
private fun SourceRow(label: String, source: SheetPicker<String?>, change: (String?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Row(
            Modifier.ruleSurface().clickable(role = Role.DropdownList) { open = true }
                .heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RuleIcon(R.drawable.ic_loot_source)
            val color = if (source.value == null) MaterialTheme.colorScheme.onSurfaceVariant else SpdGreen
            val typography = MaterialTheme.typography
            BoxWithConstraints(Modifier.weight(1f).padding(start = 12.dp)) {
                if (maxWidth < 220.dp || LocalDensity.current.fontScale > 1.3f) {
                    Column {
                        Text(label, style = typography.bodyLarge)
                        Text(source.label.orEmpty(), style = typography.labelLarge, color = color)
                    }
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(label, Modifier.padding(end = 8.dp), style = typography.bodyLarge)
                        Text(source.label.orEmpty(), Modifier.weight(1f), textAlign = TextAlign.End,
                            style = typography.labelLarge, color = color)
                    }
                }
            }
            Icon(Icons.Filled.ArrowDropDown, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, shape = MaterialTheme.shapes.large) {
            source.options.forEach { option ->
                val active = option.value == source.value
                DropdownMenuItem(
                    text = { Text(option.label) },
                    modifier = Modifier.semantics { selected = active },
                    trailingIcon = if (active) ({ Icon(Icons.Filled.Check, null, tint = SpdGreen) }) else null,
                    onClick = {
                        open = false
                        change(option.value)
                    },
                )
            }
        }
    }
}
