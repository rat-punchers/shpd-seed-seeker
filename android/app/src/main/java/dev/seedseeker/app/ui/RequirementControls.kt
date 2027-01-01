// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.*
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.model.SheetFloors
import dev.seedseeker.app.model.SheetPicker
import dev.seedseeker.app.ui.theme.SpdGreen
import kotlin.math.roundToInt

/** A whole row that flips a switch, with an optional [caption] under its label. */
@Composable
internal fun SwitchRow(
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    caption: String? = null,
    style: TextStyle = LocalTextStyle.current,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(label, style = style)
            caption?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Spacer(Modifier.width(12.dp))
        Switch(checked = checked, onCheckedChange = null)
    }
}

/** A control's help text, as the form words it; nothing for a control without one. */
@Composable
internal fun HelpText(text: String?) {
    text ?: return
    Text(text, modifier = Modifier.padding(bottom = 12.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

/**
 * A slider over [range] at [value]. A drag reports only the whole steps it
 * crosses, so the editor hears one change per step rather than one per
 * pointer move; a range of one value has nothing to slide.
 */
@Composable
internal fun StepSlider(value: Int, range: IntRange, description: String, onChange: (Int) -> Unit) {
    if (range.last <= range.first) return
    Slider(
        value = value.toFloat(),
        onValueChange = { moved -> moved.roundToInt().coerceIn(range).takeIf { it != value }?.let(onChange) },
        valueRange = range.first.toFloat()..range.last.toFloat(),
        steps = range.last - range.first - 1,
        modifier = Modifier.semantics { stateDescription = description },
    )
}

/** A floor switch, its label in [style], and the slider over the floors the form offers. */
@Composable
internal fun FloorLimit(
    floors: SheetFloors,
    onEnabled: (Boolean) -> Unit,
    onFloor: (Int) -> Unit,
    style: TextStyle = MaterialTheme.typography.titleSmall,
) {
    SwitchRow(floors.label, floors.enabled, onEnabled, style = style)
    if (floors.enabled) {
        Spacer(Modifier.height(6.dp))
        Text(floors.valueLabel, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
        val index = floors.options.indexOfFirst { it.value == floors.value }.coerceAtLeast(0)
        StepSlider(index, 0..floors.options.lastIndex, floors.valueLabel) { onFloor(floors.options[it].value) }
    }
}

/** A dropdown of the sources the form offers, under [label]. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SourcePicker(
    source: SheetPicker<String?>,
    label: String,
    shape: Shape = OutlinedTextFieldDefaults.shape,
    onChange: (String?) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(
        expanded = expanded,
        onExpandedChange = { expanded = it },
    ) {
        OutlinedTextField(
            value = source.label.orEmpty(),
            onValueChange = { },
            readOnly = true,
            singleLine = true,
            shape = shape,
            label = { Text(label) },
            trailingIcon = {
                ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded)
            },
            modifier = Modifier
                .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable, enabled = true)
                .fillMaxWidth(),
        )
        ExposedDropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
        ) {
            source.options.forEach { option ->
                DropdownMenuItem(
                    text = { Text(option.label) },
                    onClick = {
                        onChange(option.value)
                        expanded = false
                    },
                )
            }
        }
    }
}

/**
 * A compact −/+ stepper for the small bounded counts the board deals in,
 * showing [label] for [value]. The value rolls up or down like an odometer as
 * it changes.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Stepper(
    value: Int,
    label: String,
    range: IntRange,
    onChange: (Int) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        FilledTonalIconButton(
            onClick = { onChange(value - 1) },
            enabled = value > range.first,
            modifier = Modifier.semantics { contentDescription = "Decrease" },
            shapes = IconButtonDefaults.shapes(),
        ) {
            Text("−", style = MaterialTheme.typography.titleLarge)
        }
        AnimatedContent(
            targetState = value to label,
            transitionSpec = {
                val up = targetState.first > initialState.first
                (slideInVertically { if (up) it else -it } + fadeIn())
                    .togetherWith(slideOutVertically { if (up) -it else it } + fadeOut())
                    .using(SizeTransform(clip = false))
            },
            label = "stepper-value",
        ) { (_, shown) ->
            Text(
                shown,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                color = SpdGreen,
                modifier = Modifier.widthIn(min = 48.dp),
                textAlign = TextAlign.Center,
            )
        }
        FilledTonalIconButton(
            onClick = { onChange(value + 1) },
            enabled = value < range.last,
            modifier = Modifier.semantics { contentDescription = "Increase" },
            shapes = IconButtonDefaults.shapes(),
        ) {
            Text("+", style = MaterialTheme.typography.titleLarge)
        }
    }
}
