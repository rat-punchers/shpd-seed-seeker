// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import dev.seedseeker.app.ui.GuildState
import dev.seedseeker.app.ui.GuildStatus
import dev.seedseeker.app.ui.HelperState
import dev.seedseeker.app.ui.HelperStatus
import java.text.NumberFormat

internal fun ensureHelperNotificationChannel(context: Context) {
    if (Build.VERSION.SDK_INT >= 26) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(HelperService.CHANNEL_ID, "Cluster helper", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Status and stop control for helping cluster searches in the background"
            },
        )
    }
}

internal fun openEnvironmentsPendingIntent(context: Context): PendingIntent = PendingIntent.getActivity(
    context, 2, Intent(context, MainActivity::class.java).putExtra(HelperService.EXTRA_OPEN_ENVIRONMENTS, true),
    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
)

private fun baseHelperNotification(context: Context, title: String, text: String, ongoing: Boolean) =
    NotificationCompat.Builder(context, HelperService.CHANNEL_ID)
        .setSmallIcon(R.drawable.ic_search_notification)
        .setContentTitle(title).setContentText(text)
        .setOngoing(ongoing).setAutoCancel(!ongoing).setOnlyAlertOnce(ongoing).setSilent(true)

internal fun buildOngoingHelperNotification(
    context: Context,
    title: String,
    privateText: String,
    publicText: String,
    stopIntent: PendingIntent,
): Notification {
    val publicVersion = baseHelperNotification(context, title, publicText, ongoing = true)
        .setCategory(NotificationCompat.CATEGORY_PROGRESS).setVisibility(NotificationCompat.VISIBILITY_PUBLIC).build()
    return baseHelperNotification(context, title, privateText, ongoing = true)
        .setContentIntent(openEnvironmentsPendingIntent(context))
        .setCategory(NotificationCompat.CATEGORY_PROGRESS)
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setPublicVersion(publicVersion)
        .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
        .addAction(0, "Stop", stopIntent).build()
}

internal fun postStoppedHelperNotification(context: Context, isGuild: Boolean, reason: String?) = runCatching {
    ensureHelperNotificationChannel(context)
    val title = if (isGuild) "Seed Guild stopped" else "Helping stopped"
    val publicVersion = baseHelperNotification(context, title, "Open Seed Seeker to view status.", ongoing = false)
        .setVisibility(NotificationCompat.VISIBILITY_PUBLIC).build()
    val notice = baseHelperNotification(context, title, reason ?: "Rejoin to continue.", ongoing = false)
        .setContentIntent(openEnvironmentsPendingIntent(context))
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setPublicVersion(publicVersion).build()
    context.getSystemService(NotificationManager::class.java).notify(HelperService.STOPPED_NOTIFICATION_ID, notice)
}

internal fun helperNotificationCopy(
    status: HelperStatus,
    origin: String?,
    numbers: NumberFormat,
): Pair<String, String> {
    fun workersText(count: Int) = if (count == 1) "1 worker" else "$count workers"
    fun matchesText(count: Long) = if (count == 1L) "1 match" else "${numbers.format(count)} matches"
    val hostSuffix = origin?.let { " · $it" }.orEmpty()
    return when (status.state) {
        HelperState.CONNECTING ->
            "Connecting as helper…" to (origin ?: workersText(status.capacity.coerceAtLeast(1)))
        HelperState.READY -> "Ready to help" to if (status.tested > 0L) {
            "${numbers.format(status.tested)} tested · ${matchesText(status.matches)}$hostSuffix"
        } else {
            "${workersText(status.workers)}$hostSuffix"
        }
        HelperState.SEARCHING ->
            "Helping search" to "${numbers.format(status.rate)} seeds/s · ${numbers.format(status.tested)} tested · ${matchesText(status.matches)}"
        HelperState.DISABLED ->
            "Helper paused by controller" to (origin ?: "${status.workers} of ${status.capacity} workers")
        HelperState.RECONNECTING ->
            "Reconnecting to host…" to (origin ?: "Waiting for controller")
        HelperState.IDLE, HelperState.ERROR ->
            "Cluster helper" to (status.error ?: "Stopping…")
    }
}

internal fun guildNotificationCopy(
    status: GuildStatus,
    numbers: NumberFormat,
): Pair<String, String> {
    fun workersText(count: Int) = if (count == 1) "1 worker" else "$count workers"
    fun volunteersText(count: Int) = if (count == 1) "1 volunteer" else "$count volunteers"
    return when (status.state) {
        GuildState.SCHEDULED -> {
            val detail = status.nextWindow?.let { "Paused until $it" } ?: "Paused outside schedule"
            "Seed Guild · Scheduled" to "$detail · ${numbers.format(status.tested)} tested"
        }
        GuildState.CONNECTING ->
            "Connecting to Seed Guild…" to workersText(status.workers.coerceAtLeast(1))
        GuildState.STANDBY ->
            "Seed Guild · Standing by" to "${volunteersText(status.volunteers)} · ${numbers.format(status.tested)} tested"
        GuildState.WORKING ->
            "Seed Guild · Boosting" to "${numbers.format(status.rate)} seeds/s · ${numbers.format(status.tested)} tested"
        GuildState.RECONNECTING ->
            "Reconnecting to Seed Guild…" to (status.error ?: "Waiting for pool")
        GuildState.IDLE, GuildState.ERROR ->
            "Seed Guild" to (status.error ?: "Stopping…")
    }
}
