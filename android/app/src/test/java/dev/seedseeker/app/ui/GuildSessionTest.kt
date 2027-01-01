// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import dev.seedseeker.app.HelperService
import dev.seedseeker.app.SeedSeekerApplication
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
@Config(sdk = [33], application = GuildSessionTest.TestApplication::class)
class GuildSessionTest {
    private lateinit var app: TestApplication
    private var service: ServiceController<HelperService>? = null

    @Before fun prepare() {
        app = RuntimeEnvironment.getApplication() as TestApplication
        Dispatchers.setMain(app.dispatcher)
    }

    @After fun cleanUp() {
        service?.destroy()
        app.scheduler.runCurrent()
        Dispatchers.resetMain()
    }

    @Test fun scheduleValidatesCanonicalizesSummarizesAndPersists() {
        val raw = VolunteerSchedule(
            enabled = true,
            days = listOf(ScheduleDay.FRI, ScheduleDay.MON, ScheduleDay.FRI),
            start = "22:00",
            end = "06:00",
        )
        assertTrue(raw.isValid)
        val clean = raw.canonicalized()
        assertEquals(listOf(ScheduleDay.MON, ScheduleDay.FRI), clean.days)
        assertEquals("Mon, Fri · 22:00–06:00 (+1d)", clean.summary())
        assertEquals("Always on", VolunteerSchedule().summary())
        assertFalse(VolunteerSchedule(enabled = true, days = emptyList()).isValid)
        assertFalse(VolunteerSchedule(enabled = true, start = "24:00").isValid)

        val prefs = app.getSharedPreferences("guild_schedule_test", Context.MODE_PRIVATE)
        val store = VolunteerSchedulePreference(prefs)
        store.saveSchedule(clean)
        assertEquals(3, store.saveWorkers(3, ceiling = 8))
        assertEquals(clean, store.loadSchedule())
        assertEquals(3, store.loadWorkers(ceiling = 8))
        assertEquals(2, store.loadWorkers(ceiling = 2))
    }

    @Test fun guildSessionStartsReconfiguresLiveAndStops() {
        val sent = mutableListOf<JSONObject>()
        var currentState = "idle"
        var nextWindow: String? = null
        val session = GuildSession(availableWorkers = 6, startService = {}) { request ->
            val json = JSONObject(request.decodeToString())
            sent += json
            when (json.getString("type")) {
                "guildStart" -> {
                    currentState = "scheduled"
                    nextWindow = "Mon 22:00"
                }
                "guildConfigure" -> {
                    if (json.has("schedule") && !json.getJSONObject("schedule").getBoolean("enabled")) {
                        currentState = "connecting"
                        nextWindow = null
                    }
                }
                "guildStop" -> {
                    currentState = "idle"
                    nextWindow = null
                }
            }
            JSONObject()
                .put("state", currentState)
                .put("origin", "https://seedseeker.nerdcoder.xyz")
                .put("workers", 2)
                .put("volunteers", 4)
                .put("searches", 1)
                .put("tested", 5_000L)
                .put("packets", 2L)
                .put("rate", 0.0)
                .put("schedule", VolunteerSchedule().toJson())
                .put("nextWindow", nextWindow ?: JSONObject.NULL)
                .put("error", JSONObject.NULL)
                .toString()
                .encodeToByteArray()
        }

        session.updateWorkers(2)
        session.updateSchedule(VolunteerSchedule(enabled = true, days = listOf(ScheduleDay.MON)))
        session.start()
        assertEquals(GuildState.SCHEDULED, session.status.state)
        assertTrue(session.status.active)
        assertEquals("Scheduled · resumes Mon 22:00", session.status.entrySummary)

        session.updateWorkers(4)
        session.updateSchedule(VolunteerSchedule(enabled = false))
        assertEquals(GuildState.CONNECTING, session.status.state)
        assertTrue(sent.any { it.getString("type") == "guildConfigure" })

        session.stop()
        assertEquals(GuildState.IDLE, session.status.state)
        assertFalse(session.status.active)
    }

    @Test fun helperServiceHandlesGuildScheduledWifiLockReleaseAndStopIntent() {
        app.guildState = "scheduled"
        app.guildNextWindow = "Tue 22:00"
        app.guildSession.start()
        assertTrue(app.guildSession.status.active)

        val running = Robolectric.buildService(HelperService::class.java).create().also { service = it }.get()
        running.onStartCommand(Intent(), 0, 1)
        app.scheduler.runCurrent()

        val shadow = shadowOf(running)
        assertTrue(app.guildSession.serviceActive)
        // Scheduled pause must NOT hold Wi-Fi lock while disconnected.
        assertFalse(running.isWifiLockHeld)
        val initial = shadow.lastForegroundNotification
        val initialTitle = initial.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val initialText = initial.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        assertEquals("Seed Guild · Scheduled", initialTitle)
        assertTrue(initialText.contains("Tue 22:00"))
        assertFalse(initialText.lowercase().contains("match"))

        // Transitioning into WORKING acquires Wi-Fi lock and updates notification without leaking matches.
        app.guildState = "working"
        app.guildNextWindow = null
        app.scheduler.advanceTimeBy(1_000)
        app.scheduler.runCurrent()
        assertEquals(GuildState.WORKING, app.guildSession.status.state)
        assertTrue(running.isWifiLockHeld)
        val manager = shadowOf(app.getSystemService(NotificationManager::class.java))
        val working = manager.allNotifications.last()
        assertEquals("Seed Guild · Boosting", working.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString())
        val workingText = working.extras.getCharSequence(Notification.EXTRA_TEXT)?.toString().orEmpty()
        assertTrue(workingText.contains("312.5"))
        assertFalse(workingText.lowercase().contains("match"))

        // Tapping Stop stops Seed Guild cleanly and releases locks.
        val stopIntent = shadowOf(working.actions.single().actionIntent).savedIntent
        running.onStartCommand(stopIntent, 0, 2)
        app.scheduler.runCurrent()
        assertFalse(app.guildSession.status.active)
        assertFalse(app.guildSession.serviceActive)
        assertFalse(running.isWifiLockHeld)
        assertFalse(ShadowPowerManager.getLatestWakeLock()?.isHeld ?: false)
        assertTrue(shadow.isStoppedBySelf)
        assertEquals("guildStop", app.commands.last())
    }

    class TestApplication : SeedSeekerApplication() {
        val scheduler = TestCoroutineScheduler()
        val dispatcher = StandardTestDispatcher(scheduler)
        val commands = mutableListOf<String>()
        var guildState = "scheduled"
        var guildNextWindow: String? = "Tue 22:00"
        internal override val guildSession by lazy {
            GuildSession(4, startService = {}) { request ->
                val type = JSONObject(request.decodeToString()).getString("type")
                commands += type
                val state = if (type == "guildStop") "idle" else guildState
                JSONObject()
                    .put("state", state)
                    .put("origin", "https://seedseeker.nerdcoder.xyz")
                    .put("workers", 2)
                    .put("volunteers", 5)
                    .put("searches", if (state == "working") 2 else 0)
                    .put("tested", 20_000L)
                    .put("packets", 4L)
                    .put("rate", if (state == "working") 312.5 else 0.0)
                    .put("schedule", VolunteerSchedule().toJson())
                    .put("nextWindow", guildNextWindow ?: JSONObject.NULL)
                    .put("error", JSONObject.NULL)
                    .toString()
                    .encodeToByteArray()
            }
        }
    }
}
