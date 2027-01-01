// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import dev.seedseeker.app.ui.HelperState
import dev.seedseeker.app.ui.HelperStatus
import java.text.NumberFormat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Keeps the application-owned cluster helper running after the activity or screen goes away. */
class HelperService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val helper get() = (application as SeedSeekerApplication).helperSession
    private val numbers = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }
    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null
    internal val isWifiLockHeld get() = wifiLock?.isHeld == true
    private var observer: Job? = null
    private var sessionGeneration = 0
    private var ownedJoinGeneration = 0L
    private var cachedStopIntent: Pair<Long, PendingIntent>? = null
    private var foreground = false
    private var latestStartId = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        latestStartId = startId
        if (intent?.action == ACTION_STOP) {
            val targetGeneration = intent.getLongExtra(EXTRA_JOIN_GENERATION, 0L)
            if (targetGeneration != 0L && targetGeneration != helper.joinGeneration) {
                if (!foreground) stopServiceCleanly()
                return START_NOT_STICKY
            }
            helper.stop()
            if (!helper.status.helping) {
                stopObserver()
                stopServiceCleanly()
            } else if (!foreground) {
                helper.interrupt("Stopped helping.", targetGeneration.takeIf { it != 0L })
                stopServiceCleanly()
            }
            return START_NOT_STICKY
        }

        val joinGeneration = helper.joinGeneration
        // Promotion must precede any polling or early return so startForegroundService() is honored.
        try {
            createChannel()
            val notification = notification(joinGeneration)
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            foreground = true
        } catch (failure: Exception) {
            helper.serviceUnavailable(failure, joinGeneration.takeIf { it != 0L })
            stopServiceCleanly()
            return START_NOT_STICKY
        }
        if (!helper.status.helping || joinGeneration == 0L) {
            stopServiceCleanly()
            return START_NOT_STICKY
        }
        getSystemService(NotificationManager::class.java).cancel(STOPPED_NOTIFICATION_ID)
        if (observer?.isActive == true && ownedJoinGeneration != joinGeneration) stopObserver()
        if (observer?.isActive != true) startObserver(joinGeneration)
        return START_NOT_STICKY
    }

    private fun startObserver(joinGeneration: Long) {
        val generation = ++sessionGeneration
        if (!helper.claimService(joinGeneration)) {
            stopServiceCleanly()
            return
        }
        ownedJoinGeneration = joinGeneration
        acquireWifiLock()
        observer = scope.launch {
            try {
                var ticks = 0
                while (helper.status.helping && helper.joinGeneration == joinGeneration && generation == sessionGeneration) {
                    // Bound each acquisition even if the process gets stuck. Renew only while
                    // serving an active helper; no screen wake lock or battery exemption is forced.
                    if (ticks++ % 60 == 0) renewWakeLock()
                    if (ticks > 1) {
                        helper.poll()
                        if (!helper.status.helping || helper.joinGeneration != joinGeneration || generation != sessionGeneration) break
                        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(joinGeneration))
                    }
                    withTimeoutOrNull(1_000) { helper.helpingFlow.first { !it } }
                }
            } finally {
                if (generation == sessionGeneration) {
                    val errored = helper.joinGeneration == joinGeneration && helper.status.state == HelperState.ERROR
                    helper.releaseService(joinGeneration)
                    ownedJoinGeneration = 0L
                    observer = null
                    if (errored) postStoppedNotification(helper.status.error)
                    stopServiceCleanly()
                }
            }
        }
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        val owned = ownedJoinGeneration
        if (owned != 0L) {
            helper.interrupt("Background helping was stopped by the system. Rejoin to continue.", owned)
            if (helper.joinGeneration == owned && helper.status.state == HelperState.ERROR) {
                postStoppedNotification(helper.status.error)
            }
        }
        stopObserver()
        stopServiceCleanly()
    }

    override fun onDestroy() {
        // Activity recreation and task removal never get here. Unexpected service destruction
        // disconnects only the session this instance owns so a stale destroy cannot end a new join.
        val owned = ownedJoinGeneration
        if (owned != 0L && owned == helper.joinGeneration && helper.status.helping) {
            helper.interrupt("Background helping was stopped by the system. Rejoin to continue.", owned)
            if (helper.status.state == HelperState.ERROR) postStoppedNotification(helper.status.error)
        }
        if (owned != 0L) helper.releaseService(owned)
        ownedJoinGeneration = 0L
        sessionGeneration++
        scope.cancel()
        releaseLocks()
        removeForeground()
        super.onDestroy()
    }

    private fun stopObserver() {
        sessionGeneration++
        observer?.cancel()
        observer = null
        val owned = ownedJoinGeneration
        if (owned != 0L) helper.releaseService(owned)
        ownedJoinGeneration = 0L
    }

    private fun stopServiceCleanly() {
        releaseLocks()
        removeForeground()
        if (latestStartId > 0) stopSelf(latestStartId) else stopSelf()
    }

    private fun renewWakeLock() {
        val lock = wakeLock ?: getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SeedSeeker:Helper")
            .apply { setReferenceCounted(false) }.also { wakeLock = it }
        lock.acquire(10 * 60 * 1_000L)
    }

    // WIFI_MODE_FULL_HIGH_PERF keeps Wi-Fi active with the screen off on Android < 14 (API < 34).
    // On Android 14+, WIFI_MODE_FULL_LOW_LATENCY applies only while foregrounded with the screen
    // on; there is no app-side screen-off Wi-Fi lock replacement, so battery settings are advised.
    @Suppress("DEPRECATION")
    private fun acquireWifiLock() = runCatching {
        val manager = applicationContext.getSystemService(WifiManager::class.java) ?: return@runCatching
        val mode = if (Build.VERSION.SDK_INT >= 34) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
        val lock = wifiLock ?: manager.createWifiLock(mode, "SeedSeeker:HelperWifi")
            .apply { setReferenceCounted(false) }.also { wifiLock = it }
        if (!lock.isHeld) lock.acquire()
    }

    private fun releaseLocks() {
        wakeLock?.let { if (it.isHeld) it.release() }
        wakeLock = null
        runCatching { wifiLock?.let { if (it.isHeld) it.release() } }
        wifiLock = null
    }

    @Suppress("DEPRECATION")
    private fun removeForeground() {
        if (!foreground) return
        if (Build.VERSION.SDK_INT >= 24) stopForeground(STOP_FOREGROUND_REMOVE) else stopForeground(true)
        foreground = false
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= 26) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "Cluster helper", NotificationManager.IMPORTANCE_LOW).apply {
                    description = "Status and stop control for helping cluster searches in the background"
                },
            )
        }
    }

    private fun openEnvironmentsIntent(): PendingIntent = PendingIntent.getActivity(
        this, 2, Intent(this, MainActivity::class.java).putExtra(EXTRA_OPEN_ENVIRONMENTS, true),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private fun stopPendingIntent(joinGeneration: Long): PendingIntent {
        cachedStopIntent?.let { (generation, pending) -> if (generation == joinGeneration) return pending }
        val intent = Intent(this, HelperService::class.java).setAction(ACTION_STOP).putExtra(EXTRA_JOIN_GENERATION, joinGeneration)
        return PendingIntent.getService(this, 3, intent, PendingIntent.FLAG_CANCEL_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            .also { cachedStopIntent = joinGeneration to it }
    }

    private fun baseNotification(title: String, text: String, ongoing: Boolean) =
        NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_search_notification)
            .setContentTitle(title).setContentText(text)
            .setOngoing(ongoing).setAutoCancel(!ongoing).setOnlyAlertOnce(ongoing).setSilent(true)

    private fun notification(joinGeneration: Long): Notification {
        val (title, privateText) = notificationCopy(helper.status, helper.origin)
        val (_, publicText) = notificationCopy(helper.status, origin = null)
        val publicVersion = baseNotification(title, publicText, ongoing = true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS).setVisibility(NotificationCompat.VISIBILITY_PUBLIC).build()
        return baseNotification(title, privateText, ongoing = true)
            .setContentIntent(openEnvironmentsIntent())
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setPublicVersion(publicVersion)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, "Stop", stopPendingIntent(joinGeneration)).build()
    }

    private fun postStoppedNotification(reason: String?) = runCatching {
        createChannel()
        val publicVersion = baseNotification("Helping stopped", "Open Seed Seeker to view status.", ongoing = false)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC).build()
        val notice = baseNotification("Helping stopped", reason ?: "Rejoin to continue.", ongoing = false)
            .setContentIntent(openEnvironmentsIntent())
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE).setPublicVersion(publicVersion).build()
        getSystemService(NotificationManager::class.java).notify(STOPPED_NOTIFICATION_ID, notice)
    }

    private fun notificationCopy(status: HelperStatus, origin: String?): Pair<String, String> {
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

    companion object {
        internal const val CHANNEL_ID = "cluster_helper"
        internal const val NOTIFICATION_ID = 2
        internal const val STOPPED_NOTIFICATION_ID = 3
        internal const val ACTION_STOP = "dev.seedseeker.app.STOP_HELPER"
        internal const val EXTRA_OPEN_ENVIRONMENTS = "dev.seedseeker.app.OPEN_ENVIRONMENTS"
        internal const val EXTRA_JOIN_GENERATION = "dev.seedseeker.app.HELPER_JOIN_GENERATION"

        internal fun start(context: Context) {
            ContextCompat.startForegroundService(context, Intent(context, HelperService::class.java))
        }
    }
}
