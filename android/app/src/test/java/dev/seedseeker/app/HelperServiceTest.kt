// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.app.Notification
import android.app.NotificationManager
import android.app.Service
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ServiceInfo
import dev.seedseeker.app.ui.HelperSession
import dev.seedseeker.app.ui.HelperState
import dev.seedseeker.app.ui.ScoutRobolectricTestRunner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestCoroutineScheduler
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowPowerManager

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [23, 33, 35], application = HelperServiceTest.TestApplication::class)
class HelperServiceTest {
    private lateinit var app: TestApplication
    private var service: ServiceController<HelperService>? = null

    @Before fun prepare() {
        app = RuntimeEnvironment.getApplication() as TestApplication
        Dispatchers.setMain(app.dispatcher)
        app.helperSession
    }

    @After fun cleanUp() {
        service?.destroy()
        app.scheduler.runCurrent()
        Dispatchers.resetMain()
    }

    @Test fun foregroundNotificationManifestStopWithTaskPollingAndStopActionWorkTogether() {
        val info = app.packageManager.getServiceInfo(ComponentName(app, HelperService::class.java), 0)
        assertEquals(0, info.flags and ServiceInfo.FLAG_STOP_WITH_TASK)

        val running = startHelping()
        val shadow = shadowOf(running)
        val initial = shadow.lastForegroundNotification
        assertNotNull(initial)
        assertEquals("Stop", initial.actions.single().title)
        assertTrue(app.helperSession.serviceActive)

        val lock = ShadowPowerManager.getLatestWakeLock()
        assertTrue(lock.isHeld)
        assertTrue(running.isWifiLockHeld)

        val manager = shadowOf(app.getSystemService(NotificationManager::class.java))
        assertEquals(1, manager.allNotifications.size) // startForeground posted initial state without duplicate poll
        assertFalse("status" in app.commands)

        app.polledState = "searching"
        app.scheduler.advanceTimeBy(1_000)
        app.scheduler.runCurrent()
        assertEquals(HelperState.SEARCHING, app.helperSession.status.state)
        assertTrue("status" in app.commands)

        val latest = manager.allNotifications.last()
        assertEquals("Helping search", latest.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString())
        assertTrue(latest.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString()?.contains("250.5") == true)

        val contentIntent = shadowOf(latest.contentIntent).savedIntent
        assertEquals(MainActivity::class.java.name, contentIntent.component?.className)
        assertTrue(contentIntent.getBooleanExtra(HelperService.EXTRA_OPEN_ENVIRONMENTS, false))

        val stopIntent = shadowOf(latest.actions.single().actionIntent).savedIntent
        running.onStartCommand(stopIntent, 0, 2)
        app.scheduler.runCurrent()
        assertFalse(lock.isHeld)
        assertFalse(running.isWifiLockHeld)
        assertFalse(app.helperSession.status.helping)
        assertFalse(app.helperSession.serviceActive)
        assertTrue(shadow.isStoppedBySelf)
        assertEquals("leave", app.commands.last())
        assertNull(manager.getNotification(HelperService.STOPPED_NOTIFICATION_ID))
    }

    @Test fun stoppingFromUiReleasesPowerAndStopsServiceImmediately() {
        val running = startHelping()
        val lock = ShadowPowerManager.getLatestWakeLock()
        assertTrue(lock.isHeld)

        app.helperSession.stop()
        app.scheduler.runCurrent()
        assertFalse(lock.isHeld)
        assertFalse(running.isWifiLockHeld)
        assertFalse(app.helperSession.status.helping)
        assertFalse(app.helperSession.serviceActive)
        assertTrue(shadowOf(running).isStoppedBySelf)
        assertNull(shadowOf(app.getSystemService(NotificationManager::class.java)).getNotification(HelperService.STOPPED_NOTIFICATION_ID))
    }

    @Test fun stopThenImmediateRejoinIsNotInterruptedByStaleDestroyOrStopAction() {
        val firstController = Robolectric.buildService(HelperService::class.java).create()
        val first = firstController.get()
        app.helperSession.address = "100.64.0.5:46003"
        app.helperSession.join()
        first.onStartCommand(Intent(), 0, 1)
        app.scheduler.runCurrent()
        val staleStopIntent = shadowOf(shadowOf(first).lastForegroundNotification.actions.single().actionIntent).savedIntent

        app.helperSession.stop()
        app.scheduler.runCurrent()
        assertTrue(shadowOf(first).isStoppedBySelf)

        // User rejoins before Android delivers onDestroy() to the old service instance.
        app.helperSession.address = "100.64.0.6:46003"
        app.helperSession.join()
        val second = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        second.onStartCommand(Intent(), 0, 1)
        app.scheduler.runCurrent()

        firstController.destroy()
        second.onStartCommand(staleStopIntent, 0, 2)
        app.scheduler.runCurrent()

        assertTrue(app.helperSession.status.helping)
        assertTrue(app.helperSession.serviceActive)
        assertFalse(shadowOf(second).isStoppedBySelf)
        assertEquals("100.64.0.6:46003", app.helperSession.origin)
    }

    @Test fun terminalErrorPostsDismissibleNoticeAndRejoinClearsIt() {
        val running = startHelping()
        val lock = ShadowPowerManager.getLatestWakeLock()
        app.polledState = "error"
        app.polledError = "Disconnected by controller."

        app.scheduler.advanceTimeBy(1_000)
        app.scheduler.runCurrent()
        assertFalse(lock.isHeld)
        assertFalse(running.isWifiLockHeld)
        assertEquals(HelperState.ERROR, app.helperSession.status.state)
        assertEquals("Disconnected by controller.", app.helperSession.status.error)
        assertFalse(app.helperSession.serviceActive)
        assertTrue(shadowOf(running).isStoppedBySelf)
        assertEquals("leave", app.commands.last())

        val manager = shadowOf(app.getSystemService(NotificationManager::class.java))
        val notice = manager.getNotification(HelperService.STOPPED_NOTIFICATION_ID)
        assertNotNull(notice)
        assertEquals(Notification.VISIBILITY_PRIVATE, notice.visibility)
        assertEquals("Helping stopped", notice.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString())
        assertEquals("Disconnected by controller.", notice.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString())

        app.polledState = "ready"
        app.polledError = null
        app.helperSession.address = "100.64.0.5:46003"
        app.helperSession.join()
        running.onStartCommand(Intent(), 0, 2)
        app.scheduler.runCurrent()
        assertNull(manager.getNotification(HelperService.STOPPED_NOTIFICATION_ID))
    }

    @Test fun destroyingTheServiceWhileHelpingDisconnectsAndReleasesPower() {
        val running = startHelping()
        val lock = ShadowPowerManager.getLatestWakeLock()
        assertTrue(running.isWifiLockHeld)
        service!!.destroy()
        service = null
        assertFalse(lock.isHeld)
        assertFalse(running.isWifiLockHeld)
        assertFalse(app.helperSession.status.helping)
        assertEquals(HelperState.ERROR, app.helperSession.status.state)
        assertFalse(app.helperSession.serviceActive)
        assertEquals("leave", app.commands.last())
        assertNotNull(shadowOf(app.getSystemService(NotificationManager::class.java)).getNotification(HelperService.STOPPED_NOTIFICATION_ID))
    }

    @Test fun startWithIdleHelperStopsWithoutHoldingPower() {
        val running = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        assertEquals(Service.START_NOT_STICKY, running.onStartCommand(null, 0, 1))
        app.scheduler.runCurrent()
        assertFalse(app.helperSession.status.helping)
        assertTrue(shadowOf(running).isStoppedBySelf)
        assertFalse(ShadowPowerManager.getLatestWakeLock()?.isHeld ?: false)
    }

    @Test fun foregroundPromotionFailureStopsHelperAndService() {
        app.helperSession.address = "100.64.0.5:46003"
        app.helperSession.join()
        assertTrue(app.helperSession.status.helping)
        val running = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        shadowOf(running).setThrowInStartForeground(SecurityException("foreground denied"))
        assertEquals(Service.START_NOT_STICKY, running.onStartCommand(Intent(), 0, 1))
        app.scheduler.runCurrent()
        assertFalse(app.helperSession.status.helping)
        assertEquals(HelperState.ERROR, app.helperSession.status.state)
        assertTrue(app.helperSession.status.error.orEmpty().contains("foreground denied"))
        assertEquals("leave", app.commands.last())
        assertFalse(ShadowPowerManager.getLatestWakeLock()?.isHeld ?: false)
        assertTrue(shadowOf(running).isStoppedBySelf)
    }

    @Test @Config(sdk = [35]) fun timeoutReleasesPowerImmediatelyAndDisconnectsHelper() {
        val running = startHelping()
        val lock = ShadowPowerManager.getLatestWakeLock()
        running.onTimeout(1, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        assertFalse(lock.isHeld)
        assertFalse(running.isWifiLockHeld)
        assertTrue(shadowOf(running).isStoppedBySelf)
        assertFalse(app.helperSession.status.helping)
        assertEquals(HelperState.ERROR, app.helperSession.status.state)
        assertEquals("leave", app.commands.last())
        assertNotNull(shadowOf(app.getSystemService(NotificationManager::class.java)).getNotification(HelperService.STOPPED_NOTIFICATION_ID))
    }

    @Test fun notificationRedactsOriginOnLockScreenAndNeverLeaksCloudJoinTokens() {
        val token = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        val link = "https://seedseeker.nerdcoder.xyz/join?room=ABCDEFGHIJKLMNOPQRSTUVWX#join=$token"
        app.helperSession.join(link, "Phone", 2)
        val running = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        assertEquals(Service.START_NOT_STICKY, running.onStartCommand(Intent(), 0, 1))
        app.scheduler.runCurrent()
        val notification = shadowOf(running).lastForegroundNotification
        assertEquals(Notification.VISIBILITY_PRIVATE, notification.visibility)
        val privateText = notification.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        assertTrue(privateText.contains("https://seedseeker.nerdcoder.xyz"))
        assertFalse(privateText.contains(token))
        val publicText = notification.publicVersion?.extras?.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        assertTrue(publicText.isNotEmpty())
        assertFalse(publicText.contains("seedseeker.nerdcoder.xyz"))
        assertFalse(publicText.contains(token))
    }

    private fun startHelping(): HelperService {
        app.helperSession.address = "100.64.0.5:46003"
        app.helperSession.join()
        assertTrue(app.helperSession.status.helping)
        val running = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        assertEquals(Service.START_NOT_STICKY, running.onStartCommand(Intent(), 0, 1))
        app.scheduler.runCurrent()
        return running
    }

    class TestApplication : SeedSeekerApplication() {
        val scheduler = TestCoroutineScheduler()
        val dispatcher = StandardTestDispatcher(scheduler)
        val commands = mutableListOf<String>()
        var polledState = "ready"
        var polledError: String? = null
        internal override val helperSession by lazy {
            HelperSession(4, ioDispatcher = dispatcher, initialName = "SM-G973U1", startService = {}) { request ->
                val type = JSONObject(request.decodeToString()).getString("type")
                commands += type
                val state = when (type) {
                    "join" -> "connecting"
                    "leave" -> "idle"
                    else -> polledState
                }
                val errorValue: Any = if (state == "error") (polledError ?: "Disconnected") else JSONObject.NULL
                JSONObject()
                    .put("state", state)
                    .put("name", "SM-G973U1")
                    .put("workers", 4)
                    .put("capacity", 4)
                    .put("active", if (state == "searching") 4 else 0)
                    .put("tested", 111_141L)
                    .put("matches", 2L)
                    .put("rate", if (state == "searching") 250.5 else 0.0)
                    .put("error", errorValue)
                    .toString()
                    .encodeToByteArray()
            }
        }
    }
}
