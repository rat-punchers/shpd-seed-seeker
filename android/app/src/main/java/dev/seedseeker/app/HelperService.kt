// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.app.Notification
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
import androidx.core.content.ContextCompat
import dev.seedseeker.app.ui.GuildState
import dev.seedseeker.app.ui.HelperState
import java.text.NumberFormat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Keeps the application-owned cluster helper or Seed Guild volunteer running after the screen locks. */
class HelperService : Service() {
    private enum class Target { HELPER, GUILD }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val helper get() = (application as SeedSeekerApplication).helperSession
    private val guild get() = (application as SeedSeekerApplication).guildSession
    private val numbers = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 1 }
    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null
    internal val isWifiLockHeld get() = wifiLock?.isHeld == true
    private var observer: Job? = null
    private var sessionGeneration = 0
    private var ownedTarget: Target? = null
    private var ownedGeneration = 0L
    private var cachedStopIntent: Triple<Target, Long, PendingIntent>? = null
    private var foreground = false
    private var latestStartId = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        latestStartId = startId
        if (intent?.action == ACTION_STOP) {
            handleStopAction(intent)
            return START_NOT_STICKY
        }

        val (target, generation) = activeTarget()
        // Promotion must precede any polling or early return so startForegroundService() is honored.
        try {
            ensureHelperNotificationChannel(this)
            val notification = notification(target, generation)
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            foreground = true
        } catch (failure: Exception) {
            when (target) {
                Target.HELPER -> helper.serviceUnavailable(failure, generation.takeIf { it != 0L })
                Target.GUILD -> guild.serviceUnavailable(failure, generation.takeIf { it != 0L })
            }
            stopServiceCleanly()
            return START_NOT_STICKY
        }
        if (!isTargetActive(target) || generation == 0L) {
            stopServiceCleanly()
            return START_NOT_STICKY
        }
        getSystemService(NotificationManager::class.java).cancel(STOPPED_NOTIFICATION_ID)
        if (observer?.isActive == true && (ownedTarget != target || ownedGeneration != generation)) stopObserver()
        if (observer?.isActive != true) startObserver(target, generation)
        return START_NOT_STICKY
    }

    private fun handleStopAction(intent: Intent) {
        val target = if (intent.getStringExtra(EXTRA_TARGET) == TARGET_GUILD) Target.GUILD else Target.HELPER
        val targetGeneration = intent.getLongExtra(EXTRA_JOIN_GENERATION, 0L)
        val currentGeneration = if (target == Target.GUILD) guild.sessionGeneration else helper.joinGeneration
        if (targetGeneration != 0L && targetGeneration != currentGeneration) {
            if (!foreground) stopServiceCleanly()
            return
        }
        val gen = targetGeneration.takeIf { it != 0L }
        if (target == Target.GUILD) guild.stop() else helper.stop()
        if (!isTargetActive(target)) {
            stopObserver()
            stopServiceCleanly()
        } else if (!foreground) {
            if (target == Target.GUILD) guild.interrupt("Stopped Seed Guild volunteering.", gen)
            else helper.interrupt("Stopped helping.", gen)
            stopServiceCleanly()
        }
    }

    private fun activeTarget(): Pair<Target, Long> =
        if (guild.status.active && guild.sessionGeneration != 0L) Target.GUILD to guild.sessionGeneration
        else Target.HELPER to helper.joinGeneration

    private fun isTargetActive(target: Target): Boolean =
        if (target == Target.GUILD) guild.status.active else helper.status.helping

    private fun startObserver(target: Target, targetGeneration: Long) {
        val generation = ++sessionGeneration
        val claimed = if (target == Target.GUILD) guild.claimService(targetGeneration) else helper.claimService(targetGeneration)
        if (!claimed) {
            stopServiceCleanly()
            return
        }
        ownedTarget = target
        ownedGeneration = targetGeneration
        syncWifiLock(target)
        observer = scope.launch {
            try {
                var ticks = 0
                while (matchesOwned(target, targetGeneration, generation)) {
                    if (ticks++ % 60 == 0) renewWakeLock()
                    if (ticks > 1) {
                        if (target == Target.GUILD) guild.poll() else helper.poll()
                        if (!matchesOwned(target, targetGeneration, generation)) break
                        syncWifiLock(target)
                        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(target, targetGeneration))
                    }
                    val flow = if (target == Target.GUILD) guild.activeFlow else helper.helpingFlow
                    withTimeoutOrNull(1_000) { flow.first { !it } }
                }
            } finally {
                if (generation == sessionGeneration) {
                    val erroredReason = terminalError(target, targetGeneration)
                    releaseOwned(target, targetGeneration)
                    ownedTarget = null
                    ownedGeneration = 0L
                    observer = null
                    if (erroredReason != null) postStoppedNotification(target, erroredReason.first)
                    stopServiceCleanly()
                }
            }
        }
    }

    private fun matchesOwned(target: Target, targetGeneration: Long, generation: Int): Boolean =
        generation == sessionGeneration && when (target) {
            Target.HELPER -> helper.status.helping && helper.joinGeneration == targetGeneration
            Target.GUILD -> guild.status.active && guild.sessionGeneration == targetGeneration
        }

    private fun terminalError(target: Target, targetGeneration: Long): Pair<String?, Unit>? = when (target) {
        Target.HELPER -> if (helper.joinGeneration == targetGeneration && helper.status.state == HelperState.ERROR) helper.status.error to Unit else null
        Target.GUILD -> if (guild.sessionGeneration == targetGeneration && guild.status.state == GuildState.ERROR) guild.status.error to Unit else null
    }

    private fun releaseOwned(target: Target, targetGeneration: Long) =
        if (target == Target.GUILD) guild.releaseService(targetGeneration) else helper.releaseService(targetGeneration)

    override fun onTimeout(startId: Int, fgsType: Int) {
        interruptOwned("Background helping was stopped by the system. Rejoin to continue.")
        stopObserver()
        stopServiceCleanly()
    }

    override fun onDestroy() {
        interruptOwned("Background helping was stopped by the system. Rejoin to continue.")
        clearOwned()
        sessionGeneration++
        scope.cancel()
        releaseLocks()
        removeForeground()
        super.onDestroy()
    }

    private fun clearOwned() {
        val target = ownedTarget
        val owned = ownedGeneration
        if (target != null && owned != 0L) releaseOwned(target, owned)
        ownedTarget = null
        ownedGeneration = 0L
    }

    private fun interruptOwned(reason: String) {
        val target = ownedTarget ?: return
        val owned = ownedGeneration
        if (owned == 0L) return
        when (target) {
            Target.HELPER -> if (owned == helper.joinGeneration && helper.status.helping) {
                helper.interrupt(reason, owned)
                if (helper.status.state == HelperState.ERROR) postStoppedNotification(target, helper.status.error)
            }
            Target.GUILD -> if (owned == guild.sessionGeneration && guild.status.active) {
                guild.interrupt("Background Seed Guild volunteering was stopped by the system.", owned)
                if (guild.status.state == GuildState.ERROR) postStoppedNotification(target, guild.status.error)
            }
        }
    }

    private fun stopObserver() {
        sessionGeneration++
        observer?.cancel()
        observer = null
        clearOwned()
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

    private fun syncWifiLock(target: Target) =
        if (target == Target.GUILD && guild.status.state == GuildState.SCHEDULED) releaseWifiLock()
        else acquireWifiLock()

    @Suppress("DEPRECATION")
    private fun acquireWifiLock() = runCatching {
        val manager = applicationContext.getSystemService(WifiManager::class.java) ?: return@runCatching
        val mode = if (Build.VERSION.SDK_INT >= 34) WifiManager.WIFI_MODE_FULL_LOW_LATENCY else WifiManager.WIFI_MODE_FULL_HIGH_PERF
        val lock = wifiLock ?: manager.createWifiLock(mode, "SeedSeeker:HelperWifi")
            .apply { setReferenceCounted(false) }.also { wifiLock = it }
        if (!lock.isHeld) lock.acquire()
    }

    private fun releaseWifiLock() {
        runCatching { wifiLock?.let { if (it.isHeld) it.release() } }
        wifiLock = null
    }

    private fun releaseLocks() {
        wakeLock?.let { if (it.isHeld) it.release() }
        wakeLock = null
        releaseWifiLock()
    }

    @Suppress("DEPRECATION")
    private fun removeForeground() {
        if (!foreground) return
        if (Build.VERSION.SDK_INT >= 24) stopForeground(STOP_FOREGROUND_REMOVE) else stopForeground(true)
        foreground = false
    }

    private fun stopPendingIntent(target: Target, generation: Long): PendingIntent {
        cachedStopIntent?.let { (cachedTarget, cachedGen, pending) ->
            if (cachedTarget == target && cachedGen == generation) return pending
        }
        val intent = Intent(this, HelperService::class.java).setAction(ACTION_STOP)
            .putExtra(EXTRA_JOIN_GENERATION, generation)
            .putExtra(EXTRA_TARGET, if (target == Target.GUILD) TARGET_GUILD else TARGET_HELPER)
        return PendingIntent.getService(this, 3, intent, PendingIntent.FLAG_CANCEL_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            .also { cachedStopIntent = Triple(target, generation, it) }
    }

    private fun notification(target: Target, generation: Long): Notification {
        val (title, privateText, publicText) = when (target) {
            Target.HELPER -> {
                val (t, priv) = helperNotificationCopy(helper.status, helper.origin, numbers)
                val (_, pub) = helperNotificationCopy(helper.status, origin = null, numbers)
                Triple(t, priv, pub)
            }
            Target.GUILD -> {
                val (t, text) = guildNotificationCopy(guild.status, numbers)
                Triple(t, text, text)
            }
        }
        return buildOngoingHelperNotification(this, title, privateText, publicText, stopPendingIntent(target, generation))
    }

    private fun postStoppedNotification(target: Target, reason: String?) =
        postStoppedHelperNotification(this, isGuild = target == Target.GUILD, reason = reason)

    companion object {
        internal const val CHANNEL_ID = "cluster_helper"
        internal const val NOTIFICATION_ID = 2
        internal const val STOPPED_NOTIFICATION_ID = 3
        internal const val ACTION_STOP = "dev.seedseeker.app.STOP_HELPER"
        internal const val EXTRA_OPEN_ENVIRONMENTS = "dev.seedseeker.app.OPEN_ENVIRONMENTS"
        internal const val EXTRA_JOIN_GENERATION = "dev.seedseeker.app.HELPER_JOIN_GENERATION"
        internal const val EXTRA_TARGET = "dev.seedseeker.app.HELPER_TARGET"
        internal const val TARGET_HELPER = "helper"
        internal const val TARGET_GUILD = "guild"
        internal fun start(context: Context) = ContextCompat.startForegroundService(context, Intent(context, HelperService::class.java))
    }
}
