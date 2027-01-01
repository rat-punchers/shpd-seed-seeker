// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.*
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.ui.theme.SpdGreen
import kotlin.math.roundToInt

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
