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
    private var foreground = false
    private var latestStartId = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        latestStartId = startId
        if (intent?.action == ACTION_STOP) {
            helper.stop()
            if (!helper.status.helping) {
                stopObserver()
                stopServiceCleanly()
                return START_NOT_STICKY
            }
            if (!foreground) {
                helper.interrupt("Stopped helping.")
                stopServiceCleanly()
            }
            return START_NOT_STICKY
        }

        // Promotion must precede any polling or early return so startForegroundService() is honored.
        try {
            createChannel()
            val notification = notification()
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            foreground = true
        } catch (failure: Exception) {
            helper.serviceUnavailable(failure)
            stopServiceCleanly()
            return START_NOT_STICKY
        }

        if (!helper.status.helping) {
            stopServiceCleanly()
            return START_NOT_STICKY
        }

        if (observer?.isActive != true) {
            val generation = ++sessionGeneration
            helper.serviceActive = true
            acquireWifiLock()
            observer = scope.launch {
                try {
                    var ticks = 0
                    while (helper.status.helping && generation == sessionGeneration) {
                        // Bound each acquisition even if the process gets stuck. Renew only while
                        // serving an active helper; no screen wake lock or battery exemption is forced.
                        if (ticks++ % 60 == 0) renewWakeLock()
                        if (ticks > 1) helper.poll()
                        if (!helper.status.helping || generation != sessionGeneration) break
                        getSystemService(NotificationManager::class.java)
                            .notify(NOTIFICATION_ID, notification())
                        withTimeoutOrNull(1_000) { helper.helpingFlow.first { !it } }
                    }
                } finally {
                    if (generation == sessionGeneration) {
                        helper.serviceActive = false
                        observer = null
                        stopServiceCleanly()
                    }
                }
            }
        }
        return START_NOT_STICKY
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        helper.interrupt("Background helping was stopped by the system. Rejoin to continue.")
        stopObserver()
        stopServiceCleanly()
    }

    override fun onDestroy() {
        // Activity recreation and task removal never get here. Unexpected service destruction
        // disconnects cleanly so native CPU workers do not keep running without a foreground service.
        if (helper.status.helping) {
            helper.interrupt("Background helping was stopped by the system. Rejoin to continue.")
        }
        sessionGeneration++
        helper.serviceActive = false
        scope.cancel()
        releaseLocks()
        removeForeground()
        super.onDestroy()
    }

    private fun stopObserver() {
        sessionGeneration++
        observer?.cancel()
        observer = null
        helper.serviceActive = false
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

    @Suppress("DEPRECATION")
    private fun acquireWifiLock() {
        runCatching {
            val manager = applicationContext.getSystemService(WifiManager::class.java) ?: return
            val mode = if (Build.VERSION.SDK_INT >= 34) {
                WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            } else {
                WifiManager.WIFI_MODE_FULL_HIGH_PERF
            }
            val lock = wifiLock ?: manager.createWifiLock(mode, "SeedSeeker:HelperWifi")
                .apply { setReferenceCounted(false) }.also { wifiLock = it }
            if (!lock.isHeld) lock.acquire()
        }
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

    private fun notification(): Notification {
        val open = PendingIntent.getActivity(
            this,
            2,
            Intent(this, MainActivity::class.java).putExtra(EXTRA_OPEN_ENVIRONMENTS, true),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            this,
            3,
            Intent(this, HelperService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val (title, text) = notificationCopy(helper.status, helper.origin)
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_search_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, "Stop", stop)
            .build()
    }

    private fun notificationCopy(status: HelperStatus, origin: String?): Pair<String, String> {
        fun workersText(count: Int) = if (count == 1) "1 worker" else "$count workers"
        fun matchesText(count: Long) = if (count == 1L) "1 match" else "${numbers.format(count)} matches"
        val hostSuffix = origin?.let { " · $it" }.orEmpty()
        return when (status.state) {
            HelperState.CONNECTING ->
                "Connecting as helper…" to (origin ?: workersText(status.capacity.coerceAtLeast(1)))
            HelperState.READY -> {
                val summary = if (status.tested > 0L) {
                    "${numbers.format(status.tested)} tested · ${matchesText(status.matches)}$hostSuffix"
                } else {
                    "${workersText(status.workers)}$hostSuffix"
                }
                "Ready to help" to summary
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
        internal const val ACTION_STOP = "dev.seedseeker.app.STOP_HELPER"
        internal const val EXTRA_OPEN_ENVIRONMENTS = "dev.seedseeker.app.OPEN_ENVIRONMENTS"

        internal fun start(context: Context) {
            ContextCompat.startForegroundService(context, Intent(context, HelperService::class.java))
        }
    }
}
