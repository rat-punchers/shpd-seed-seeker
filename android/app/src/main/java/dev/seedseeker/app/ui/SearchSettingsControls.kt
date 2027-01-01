// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** A slider's name and its value, which rolls like an odometer as the thumb moves. */
@Composable
internal fun SearchSliderHeading(title: String, value: String) {
    val headingStyle = MaterialTheme.typography.titleMedium.copy(fontSize = 18.sp)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, style = headingStyle, modifier = Modifier.weight(1f))
        AnimatedContent(
            targetState = value,
            transitionSpec = {
                val up = (targetState.substringBefore(' ').toIntOrNull() ?: 0) >
                    (initialState.substringBefore(' ').toIntOrNull() ?: 0)
                (slideInVertically { if (up) it else -it } + fadeIn())
                    .togetherWith(slideOutVertically { if (up) -it else it } + fadeOut())
                    .using(SizeTransform(clip = false))
            },
            label = "slider-value",
        ) { shown ->
            Text(shown, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.ExtraBold,
                color = MaterialTheme.colorScheme.tertiary)
        }
    }
}

@Composable
internal fun SettingsGroupTitle(title: String, polygon: androidx.graphics.shapes.RoundedPolygon, icon: androidx.compose.ui.graphics.vector.ImageVector) {
    SectionHeading(title, polygon, icon, modifier = Modifier.padding(start = 6.dp, top = 20.dp, bottom = 4.dp),
        color = MaterialTheme.colorScheme.tertiary)
}

@Composable
internal fun SearchSettingsCard(content: @Composable ColumnScope.() -> Unit) {
    Surface(shape = MaterialTheme.shapes.extraLarge, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}

internal fun settingRowShape(first: Boolean = false, last: Boolean = false) = RoundedCornerShape(
    topStart = if (first) 28.dp else 4.dp, topEnd = if (first) 28.dp else 4.dp,
    bottomStart = if (last) 28.dp else 4.dp, bottomEnd = if (last) 28.dp else 4.dp,
)

@Composable
internal fun SearchSettingSwitch(
    title: String,
    supporting: String,
    checked: Boolean,
    enabled: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    shape: RoundedCornerShape,
    /** What the setting is doing now, on a line of its own under [supporting]. */
    status: String? = null,
) {
    val interaction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    // Checked rows glow faintly in the primary colour.
    val container by animateColorAsState(
        if (checked && enabled) MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f)
        else MaterialTheme.colorScheme.surfaceContainerHigh,
        label = "setting-row",
    )
    Surface(shape = shape, color = container, modifier = Modifier.pressScale(interaction, pressed = 0.98f)) {
        Row(Modifier.fillMaxWidth()
            .toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onCheckedChange,
                interactionSource = interaction, indication = ripple())
            .padding(20.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(title, style = MaterialTheme.typography.titleMedium)
                for (line in listOfNotNull(supporting, status)) {
                    Text(line, style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            Switch(checked = checked, onCheckedChange = null, enabled = enabled,
                thumbContent = if (checked) ({ Icon(Icons.Filled.Check, contentDescription = null, modifier = Modifier.size(16.dp)) }) else null)
        }
    }
}

@Composable
internal fun SettingsNotice(message: String) {
    Surface(shape = MaterialTheme.shapes.large, color = MaterialTheme.colorScheme.errorContainer) {
        Text(message, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onErrorContainer,
            modifier = Modifier.fillMaxWidth().padding(16.dp))
    }
}

/** The finder's doorway into these settings; its cog turns a notch whenever it is pressed. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun SearchSettingsLink(summary: String, onClick: () -> Unit) {
    val interaction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val turn by animateFloatAsState(if (pressed) 60f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "cog")
    Surface(onClick = onClick, shape = MaterialTheme.shapes.extraLarge, interactionSource = interaction,
        color = MaterialTheme.colorScheme.surfaceContainerHigh, modifier = Modifier.pressScale(interaction, pressed = 0.97f)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            ShapeBackdrop(MaterialShapes.Cookie9Sided, MaterialTheme.colorScheme.primaryContainer, Modifier.size(40.dp)) {
                Icon(Icons.Filled.Settings, contentDescription = null, tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(24.dp).rotate(turn))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Search settings", style = MaterialTheme.typography.titleMedium)
                Text(summary, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, contentDescription = null,
                tint = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
internal fun searchSliderColors() = SliderDefaults.colors(
    inactiveTrackColor = MaterialTheme.colorScheme.surfaceVariant,
    inactiveTickColor = MaterialTheme.colorScheme.onSurfaceVariant,
)
