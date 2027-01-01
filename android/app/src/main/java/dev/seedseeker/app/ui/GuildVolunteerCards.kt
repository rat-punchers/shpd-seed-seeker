// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.seedseeker.app.R
import java.text.NumberFormat

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GuildInviteCard(
    session: GuildSession,
    available: Boolean,
    onVolunteer: () -> Unit,
    onSchedule: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val stack = LocalDensity.current.fontScale > 1.3f
    Surface(shape = MaterialTheme.shapes.large, color = colors.surfaceContainerLow) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text("Seed Guild", style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
                val count = if (session.workers == 1) "1 worker" else "${session.workers} workers"
                Text(
                    "$count · ${session.schedule.summary()}",
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.onSurfaceVariant,
                    maxLines = if (stack) Int.MAX_VALUE else 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            session.status.error?.let { message ->
                CommunityNoticeCard(message, error = true)
            }
            FlowRow(
                Modifier.fillMaxWidth(), maxItemsInEachRow = if (stack) 1 else 2,
                horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onVolunteer, enabled = available && session.canStart,
                    shapes = ButtonDefaults.shapes(), colors = communityButtonColors(),
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
                    modifier = Modifier.weight(1f).heightIn(min = 52.dp),
                ) { Text("Volunteer", style = MaterialTheme.typography.titleMedium) }
                ScheduleButton("Schedule", Modifier.weight(1f), onSchedule)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ScheduleButton(label: String, modifier: Modifier, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    OutlinedButton(
        onClick = onClick, shapes = ButtonDefaults.shapes(),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = colors.onSurface),
        border = BorderStroke(1.5.dp, colors.onSurfaceVariant),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
        modifier = modifier.heightIn(min = 52.dp),
    ) { Text(label, style = MaterialTheme.typography.titleMedium) }
}

@Composable
internal fun ActiveGuildCard(session: GuildSession, onSchedule: () -> Unit) {
    val status = session.status
    val colors = MaterialTheme.colorScheme
    val numbers = remember { NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 } }
    Surface(shape = MaterialTheme.shapes.extraLarge, color = colors.surfaceContainerLow) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            GuildHeading(status)
            status.error?.let { CommunityNoticeCard(it, error = true) }
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(numbers.format(status.rate), style = MaterialTheme.typography.displaySmall, color = colors.tertiary)
                    Text("Seeds/s", style = MaterialTheme.typography.titleMedium)
                }
                CommunityMetricRow("Tested seeds", numbers.format(status.tested))
                CommunityMetricRow("Volunteers", numbers.format(status.volunteers))
            }
            HorizontalDivider()
            WorkerSlider("CPU workers", session.workers, session.ceiling, onChange = session::updateWorkers)
            Text(session.schedule.summary(), style = MaterialTheme.typography.bodyLarge)
            ScheduleButton("Edit schedule", Modifier.fillMaxWidth(), onSchedule)
        }
    }
}

@Composable
private fun GuildHeading(status: GuildStatus) {
    val colors = MaterialTheme.colorScheme
    val paused = status.state == GuildState.SCHEDULED
    val working = status.state == GuildState.WORKING
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        MorphingBackdrop(
            SeekerShapes.Busy, if (paused) colors.tertiaryContainer else colors.primaryContainer,
            Modifier.size(48.dp), turning = working,
        ) {
            Icon(painterResource(R.drawable.ic_group), null, tint = if (paused) colors.tertiary else colors.onPrimaryContainer)
        }
        Column(Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }) {
            Text("Seed Guild", style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
            Text(
                when {
                    paused -> "Scheduled pause"
                    working -> "Boosting"
                    else -> status.entrySummary
                },
                style = MaterialTheme.typography.titleMedium,
                color = if (paused) colors.tertiary else colors.primary,
            )
            if (paused) status.nextWindow?.let {
                Text("Resumes $it", style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
