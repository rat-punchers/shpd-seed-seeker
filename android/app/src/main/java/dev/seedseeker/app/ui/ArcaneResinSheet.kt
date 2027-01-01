// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SpdResinPill

internal val arcaneResinItem = CatalogItem("arcane_resin", "Arcane Resin", ItemKind.WAND, 317)

/** The editor owns the resin condition. Only the text being typed lives outside the draft. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArcaneResinSheet(
    sheet: EditorSheet,
    rows: List<ItemRequirement>,
    nextKey: Long? = null,
    onDismiss: () -> Unit,
    onSaved: (SheetSave.Saved) -> Unit,
    onRemove: (() -> Unit)? = null,
) {
    val edited = rememberEditedSheet(sheet)
    val form = edited.sheet.form
    val resin = form.resin
    var typed by rememberSaveable(sheet.draft) { mutableStateOf(resin.amount?.let(::amountText).orEmpty()) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        sheetGesturesEnabled = false,
        dragHandle = null,
        containerColor = MaterialTheme.colorScheme.surface,
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth().navigationBarsPadding().padding(bottom = 12.dp)) {
            val pinPreview = maxHeight >= 480.dp && maxWidth >= 340.dp && LocalDensity.current.fontScale <= 1.3f
            Column {
                if (pinPreview) ResinPreview(form, onDismiss, Modifier.padding(start = 16.dp, end = 8.dp))
                Column(
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp).padding(bottom = 6.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    if (!pinPreview) ResinPreview(form, onDismiss)
                    val focus = LocalFocusManager.current
                    ModeButtons(resin.modes, resin.auto, accent = SpdResinPill) {
                        focus.clearFocus()
                        edited.change(SheetChange.resinAuto(it))
                    }
                    Column(Modifier.fillMaxWidth().animateContentSize(LayoutSizeSpring)) {
                        if (resin.auto) {
                            AutoCaption(resin.caption)
                        } else {
                            ResinAmount(resin, typed, form.errors.firstOrNull()) {
                                typed = it
                                edited.change(SheetChange.resinAmount(typedAmount(it)))
                            }
                        }
                    }
                    RequirementRules(form, edited::change)
                    edited.notice?.let {
                        Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onErrorContainer,
                            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                    }
                }
                DetailActions(form, onRemove) { edited.save(rows, nextKey, onSaved) }
            }
        }
    }
}

/** Resin has no item preview in the form. Ask the board for the exact chip and spoken summary. */
private fun SheetForm.resinChip(): ResinChipView? {
    if (!canSave) return null
    val filter = ArcaneResinFilter(
        uncursed = uncursed.value,
        maximumDepth = floorLimit.value.takeIf { floorLimit.enabled },
        source = ScoutItemSource.entries.firstOrNull { it.name.lowercase() == source.value },
        includeMageWand = resin.includeMageWand.value,
    )
    val amount = if (resin.auto) 0 else resin.amount?.toInt() ?: return null
    return RequirementEditor.view(emptyList(), ResinCondition(amount, resin.auto, filter)).resin
}

@Composable
private fun ResinPreview(form: SheetForm, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val chip = remember(form) { form.resinChip() }
    val accent = SpdResinPill
    val wideTags = LocalDensity.current.fontScale > 1.3f
    Row(
        modifier.fillMaxWidth().padding(top = 16.dp, bottom = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).clearAndSetSemantics {
            heading()
            contentDescription = chip?.description ?: form.title
        }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                ShapeBackdrop(
                    SeekerShapes.Seed, accent.copy(alpha = 0.14f),
                    Modifier.size(if (wideTags) 48.dp else 72.dp).background(Brush.radialGradient(listOf(accent.copy(alpha = 0.18f), Color.Transparent))),
                ) {
                    ItemSprite(arcaneResinItem, modifier = Modifier.size(if (wideTags) 34.dp else 50.dp).popOnChange(chip?.tags, peak = 1.08f))
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(form.title, style = MaterialTheme.typography.titleLarge)
                    if (!wideTags && chip != null) ResinBadges(chip, form.source)
                }
            }
            if (wideTags && chip != null) {
                Spacer(Modifier.height(6.dp))
                ResinBadges(chip, form.source)
            }
        }
        IconButton(onClick = onDismiss) { Icon(Icons.Filled.Close, "Close") }
    }
}

@Composable
private fun ResinBadges(chip: ResinChipView, source: SheetPicker<String?>) {
    FlowRow(
        Modifier.animateContentSize(LayoutSizeSpring),
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        ResinTags(chip)
        if (chip.uncursed) UncursedTag()
        if (source.value != null) {
            Text(source.label.orEmpty(), style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun AutoCaption(caption: String) {
    val colors = MaterialTheme.colorScheme
    val text = buildAnnotatedString {
        append(caption)
        val lead = caption.substringBefore('.')
        addStyle(SpanStyle(color = colors.onSurface, fontWeight = FontWeight.SemiBold), 0, lead.length)
        val level = lead.indexOf('+')
        if (level >= 0) addStyle(SpanStyle(color = SpdResinPill), level, lead.length)
    }
    Text(text, Modifier.padding(horizontal = 6.dp), color = colors.onSurfaceVariant,
        style = MaterialTheme.typography.bodyMedium)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ResinAmount(resin: SheetResin, typed: String, error: String?, change: (String) -> Unit) {
    val focus = LocalFocusManager.current
    val palette = MaterialTheme.colorScheme
    TextField(
        value = typed,
        onValueChange = change,
        label = { Text(resin.label) },
        modifier = Modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = palette.surfaceContainerHighest,
            unfocusedContainerColor = palette.surfaceContainerHigh,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            errorIndicatorColor = Color.Transparent,
            focusedLabelColor = SpdResinPill,
            cursorColor = SpdResinPill,
        ),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
        singleLine = true,
        isError = error != null,
        supportingText = error?.let { { Text(it) } },
    )
    Spacer(Modifier.height(6.dp))
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        listOf(resin.min, 3, 6, 9).distinct().filter { it in resin.min..resin.max }.forEach { count ->
            val active = resin.amount == count.toDouble()
            FilledTonalButton(
                onClick = {
                    focus.clearFocus()
                    change(count.toString())
                },
                modifier = Modifier.weight(1f).heightIn(min = 48.dp).semantics {
                    selected = active
                    contentDescription = "$count resin"
                },
                shapes = ButtonDefaults.shapes(),
                contentPadding = PaddingValues(horizontal = 4.dp, vertical = 6.dp),
                colors = ButtonDefaults.filledTonalButtonColors(
                    containerColor = if (active) SpdResinPill else SpdResinPill.copy(alpha = 0.12f),
                    contentColor = if (active) palette.surfaceContainerLowest else SpdResinPill,
                ),
            ) {
                ItemSprite(arcaneResinItem, modifier = Modifier.size(20.dp).clearAndSetSemantics {})
                Spacer(Modifier.width(5.dp))
                Text(count.toString(), Modifier.clearAndSetSemantics {}, style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}

/** A typed amount as the field shows it: a whole number without its ".0". */
private fun amountText(amount: Double): String =
    if (amount % 1.0 == 0.0) amount.toLong().toString() else amount.toString()

/**
 * The number the amount field holds, for the editor to judge, or null when
 * it holds none. Only plain decimal digits count: Kotlin's own parser would
 * also read `3d`, `1e3`, `0x1p2` or `NaN` as numbers the field never meant.
 */
internal fun typedAmount(text: String): Double? {
    val trimmed = text.trim()
    return trimmed.toLongOrNull()?.toDouble() ?: trimmed.takeIf(PLAIN_DECIMAL::matches)?.toDouble()
}

private val PLAIN_DECIMAL = Regex("[+-]?([0-9]+\\.[0-9]*|\\.[0-9]+)")
