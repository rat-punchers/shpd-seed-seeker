// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GuildSettingsSheet(session: GuildSession, onDismiss: () -> Unit) {
    // Keep incomplete times and day selections out of the live session until Done.
    var schedule by remember(session) { mutableStateOf(session.schedule) }
    var workers by remember(session) { mutableIntStateOf(session.workers) }
    val active = session.status.active
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                if (active) "Edit schedule" else "Seed Guild settings",
                style = MaterialTheme.typography.headlineSmall, modifier = Modifier.semantics { heading() },
            )
            if (!active) WorkerSlider("CPU workers", workers, session.ceiling) { workers = it }
            VolunteerScheduleEditor(schedule) { schedule = it }
            Button(
                onClick = {
                    if (!active) session.updateWorkers(workers)
                    if (schedule != session.schedule) session.updateSchedule(schedule)
                    onDismiss()
                },
                enabled = schedule.isValid, colors = communityButtonColors(), shapes = ButtonDefaults.shapes(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
            ) { Text("Done", style = MaterialTheme.typography.titleMedium) }
        }
    }
}

@Composable
internal fun VolunteerScheduleEditor(schedule: VolunteerSchedule, onChange: (VolunteerSchedule) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            Modifier.fillMaxWidth().toggleable(schedule.enabled, role = Role.Switch) { enabled ->
                onChange(if (enabled) schedule.copy(enabled = true) else schedule.copy(enabled = false).canonicalized())
            },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Limit to a schedule", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Switch(checked = schedule.enabled, onCheckedChange = null)
        }
        if (!schedule.enabled) return@Column
        DaySelection(schedule.canonicalDays) { onChange(schedule.copy(days = it)) }
        Text("Local time · 24-hour", style = MaterialTheme.typography.titleMedium)
        FlowRow(
            Modifier.fillMaxWidth(), maxItemsInEachRow = if (LocalDensity.current.fontScale > 1.3f) 1 else 2,
            horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ClockField("Start", schedule.start, Modifier.weight(1f), ImeAction.Next) { onChange(schedule.copy(start = it)) }
            ClockField("End", schedule.end, Modifier.weight(1f), ImeAction.Done) { onChange(schedule.copy(end = it)) }
        }
        val start = VolunteerSchedule.parseTimeMinutes(schedule.start)
        val end = VolunteerSchedule.parseTimeMinutes(schedule.end)
        if (start != null && end != null && start >= end) {
            Text(
                if (start > end) "Overnight — ends next day" else "All day",
                style = MaterialTheme.typography.bodyMedium, color = colors.tertiary,
            )
        }
        schedule.validationError()?.let { CommunityNoticeCard(it, error = true) }
    }
}

@Composable
private fun DaySelection(days: List<ScheduleDay>, onChange: (List<ScheduleDay>) -> Unit) {
    val presets = listOf("Every day" to ScheduleDay.ALL, "Weekdays" to ScheduleDay.WEEKDAYS, "Weekends" to ScheduleDay.WEEKENDS)
    Column {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for ((label, preset) in presets) {
                DayChip(label, days == preset) { onChange(preset) }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (day in ScheduleDay.ALL) {
                val selected = day in days
                DayChip(day.shortLabel, selected) { onChange(if (selected) days - day else days + day) }
            }
        }
    }
}

@Composable
private fun DayChip(label: String, selected: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    FilterChip(
        selected = selected, onClick = onClick, label = { Text(label) },
        colors = FilterChipDefaults.filterChipColors(
            labelColor = colors.onSurface, selectedContainerColor = colors.secondary,
            selectedLabelColor = colors.onSecondary,
        ),
        border = BorderStroke(1.5.dp, if (selected) colors.secondary else colors.onSurfaceVariant),
    )
}

@Composable
private fun ClockField(label: String, value: String, modifier: Modifier, action: ImeAction, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = { input ->
            // Numeric keyboards don't always offer a colon. Accept both 2230 and 22:30.
            onChange(if (input.length == 4 && input.all(Char::isDigit)) "${input.take(2)}:${input.takeLast(2)}" else input)
        },
        modifier = modifier,
        label = { Text(label) }, placeholder = { Text("HH:MM") },
        singleLine = true, isError = VolunteerSchedule.parseTimeMinutes(value) == null,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = action),
    )
}
