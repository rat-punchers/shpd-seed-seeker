// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import androidx.core.net.toUri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.widget.Toast
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import dev.seedseeker.app.R
import dev.seedseeker.app.SearchService

private data class BackgroundState(val optimized: Boolean, val appNotifications: Boolean, val channelMuted: Boolean)

private fun Context.readBackgroundState() = BackgroundState(
    optimized = !getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName),
    appNotifications = NotificationManagerCompat.from(this).areNotificationsEnabled(),
    channelMuted = Build.VERSION.SDK_INT >= 26 && getSystemService(NotificationManager::class.java)
        .getNotificationChannel(SearchService.CHANNEL_ID)?.importance == NotificationManager.IMPORTANCE_NONE,
)

/** Read on resume since both controls take you out to the Settings app. */
@Composable
internal fun BackgroundSettings() {
    val context = LocalContext.current
    var state by remember { mutableStateOf(context.readBackgroundState()) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { state = context.readBackgroundState() }
    val alerts = state.appNotifications && !state.channelMuted
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Local searches and helping continue with the screen locked. Keep the app open while hosting.",
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 4.dp, vertical = 4.dp),
        )
        SystemSetting(
            "Battery settings",
            if (state.optimized) "Optimized" else "Unrestricted",
            if (state.optimized) "If Android pauses searches, allow unrestricted battery use. This uses more power."
            else "Android’s battery optimization is off for Seed Seeker.",
        ) { context.openSystemSetting(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
        SystemSetting(
            "Search notifications",
            if (alerts) "On" else "Off",
            "See progress and stop a search from the notification shade.",
        ) {
            val destination = when {
                Build.VERSION.SDK_INT < 26 -> null
                state.channelMuted && state.appNotifications ->
                    Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                        .putExtra(Settings.EXTRA_CHANNEL_ID, SearchService.CHANNEL_ID)
                else -> Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            }
            context.openSystemSetting(destination)
        }
    }
}

private fun Context.openSystemSetting(preferred: Intent?) {
    val appInfo = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:$packageName".toUri())
    for (intent in listOfNotNull(preferred, appInfo)) {
        if (runCatching { startActivity(intent) }.isSuccess) return
    }
    Toast.makeText(this, "Open Seed Seeker in Android settings.", Toast.LENGTH_SHORT).show()
}

@Composable
private fun SystemSetting(title: String, value: String, subtitle: String, open: () -> Unit) {
    Surface(
        onClick = open, shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    Text(title, style = MaterialTheme.typography.titleMedium)
                    Text(value, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.secondary)
                }
                Text(subtitle, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Icon(painterResource(R.drawable.ic_open_in_new), "Open Android settings",
                Modifier.padding(start = 12.dp).size(20.dp), tint = MaterialTheme.colorScheme.secondary)
        }
    }
}
