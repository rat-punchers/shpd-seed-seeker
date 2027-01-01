// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import androidx.core.graphics.ColorUtils.calculateContrast
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import kotlinx.coroutines.Dispatchers
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class GuildCommunityUiTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private var searching by mutableStateOf(false)
    private var controlling by mutableStateOf(false)
    private var opened = false
    private var fetches = 0
    private val listing = PublicSearchListing("A".repeat(24), "b".repeat(32), "Wandmaker", 2, true, 0)
    private val helper = HelperSession(8, Dispatchers.Unconfined, "Pixel") {
        """{"state":"ready","name":"Pixel","workers":1,"capacity":1,"active":0,"tested":0,"matches":0,"rate":0}"""
            .encodeToByteArray()
    }
    private val requests = mutableListOf<JSONObject>()
    private val commands get() = requests.map { it.getString("type") }
    private var state = "working"
    private var schedule = VolunteerSchedule()
    private val guild = GuildSession(8) { input ->
        val request = JSONObject(input.decodeToString())
        requests += request
        request.optJSONObject("schedule")?.let {
            schedule = VolunteerSchedule.fromJson(it)
            state = if (schedule.enabled) "scheduled" else "working"
        }
        JSONObject()
            .put("state", if (request.getString("type") == "guildStop") "idle" else state)
            .put("rate", if (state == "working") 312.5 else 0)
            .put("tested", 789).put("volunteers", 13).put("matches", 987654)
            .put("schedule", schedule.toJson())
            .put("nextWindow", if (state == "scheduled") "Tue 22:00" else JSONObject.NULL)
            .toString().encodeToByteArray()
    }

    private fun show(manageLifecycle: Boolean = false) {
        compose.setContent {
            SeedSeekerTheme {
                CommunityScreen(
                    helper, searching, controlling, onOpenEnvironments = { opened = true },
                    guildSession = guild, origin = "https://example.org",
                    fetchLobby = { fetches++; Result.success(listOf(listing)) },
                    manageLifecycle = manageLifecycle,
                )
            }
        }
    }

    private fun text(label: String) = compose.onNodeWithText(label)
    private fun tap(label: String) = text(label).performScrollTo().performClick()
    private fun workers(count: Int) {
        compose.onNodeWithContentDescription("CPU workers").performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(count.toFloat()) }
    }

    private fun assertNoMatches() {
        compose.onNodeWithText("match", substring = true, ignoreCase = true).assertDoesNotExist()
        compose.onNodeWithText("987654", substring = true).assertDoesNotExist()
    }

    @Test fun actionsPrecedeInviteAndWorkingSessionHasLiveControlsWithoutMatchCounts() {
        show()
        val actions = text("Environments").assertIsDisplayed().getUnclippedBoundsInRoot()
        val title = text("Seed Guild").assertIsDisplayed().getUnclippedBoundsInRoot()
        assertTrue(actions.bottom <= title.top)
        assertTrue(title.bottom < text("Public searches").getUnclippedBoundsInRoot().top)
        text("4 workers · Always on").assertIsDisplayed()
        compose.onNodeWithContentDescription("CPU workers").assertDoesNotExist()
        tap("Schedule")
        for (label in listOf("One", "Balanced", "All")) text(label).assertDoesNotExist()
        workers(6)
        tap("Done")
        text("6 workers · Always on").assertIsDisplayed()
        tap("Volunteer")
        compose.runOnIdle {
            assertEquals("guildStart", commands.single())
            assertEquals(6, requests.single().getInt("workers"))
            assertEquals("https://example.org", requests.single().getString("origin"))
        }
        for (label in listOf("Boosting", "Seeds/s", "312.5", "Tested seeds", "789", "Volunteers", "13", "Always on")) {
            text(label).assertIsDisplayed()
        }
        assertNoMatches()
        workers(3)
        compose.runOnIdle {
            assertEquals("guildConfigure", commands.last())
            assertEquals(3, requests.last().getInt("workers"))
        }
        text("Stop volunteering").assertHeightIsAtLeast(52.dp).performClick()
        text("Volunteer").assertIsEnabled()
        compose.runOnIdle { assertEquals("guildStop", commands.last()) }
    }

    @Test fun invalidDaysAndTimesStayEditableAndOnlyAValidLocalWindowIsSaved() {
        show()
        tap("Schedule")
        tap("Limit to a schedule").assertIsOn()
        text("Overnight — ends next day").assertExists()
        tap("Weekends")
        tap("Sat")
        tap("Sun")
        text("Select at least one day for the volunteer schedule.").performScrollTo().assertIsDisplayed()
        text("Done").assertIsNotEnabled()
        tap("Every day")
        for (day in ScheduleDay.ALL) text(day.shortLabel).assertIsSelected()
        tap("Weekdays")
        text("Sat").assertIsNotSelected()
        text("Start").performScrollTo().performTextReplacement("24:00")
        text("Start time must be HH:MM (00:00–23:59).").assertExists()
        text("Done").assertIsNotEnabled()
        text("Start").performTextReplacement("0830")
        text("End").performScrollTo().performTextReplacement("13:61")
        text("End time must be HH:MM (00:00–23:59).").assertExists()
        text("Done").assertIsNotEnabled()
        text("End").performTextReplacement("17:45")
        text("Overnight — ends next day").assertDoesNotExist()
        tap("Done")
        text("4 workers · Mon–Fri · 08:30–17:45").assertExists()
        tap("Volunteer")
        compose.runOnIdle {
            assertEquals(VolunteerSchedule(true, ScheduleDay.WEEKDAYS, "08:30", "17:45"), schedule)
            assertEquals("guildStart", commands.single())
        }
    }

    @Test fun pausedGuildOwnsCommunityAndCanResumeThroughScheduleEdits() {
        guild.updateSchedule(VolunteerSchedule(true, listOf(ScheduleDay.TUE)))
        show()
        tap("Volunteer")
        for (label in listOf("Scheduled pause", "Resumes Tue 22:00", "Tue · 22:00–06:00 (+1d)", "Stop volunteering")) {
            text(label).assertIsDisplayed()
        }
        assertNoMatches()
        for (label in listOf("Paste link", "Scan QR", "1 worker", "Wandmaker", "Volunteer")) text(label).assertDoesNotExist()
        compose.onNodeWithContentDescription("Refresh").assertDoesNotExist()
        compose.onNodeWithContentDescription("Environments").performClick()
        compose.mainClock.advanceTimeBy(16_000)
        compose.runOnIdle {
            assertTrue(opened)
            assertEquals(1, fetches)
            assertEquals(listOf("guildStart"), commands)
        }
        tap("Edit schedule")
        tap("Tue")
        text("Done").assertIsNotEnabled()
        tap("Limit to a schedule").assertIsOff()
        tap("Done")
        text("Boosting").assertIsDisplayed()
        text("Always on").assertIsDisplayed()
        compose.runOnIdle {
            assertEquals(listOf("guildStart", "guildConfigure"), commands)
            assertFalse(schedule.enabled)
        }
        text("Stop volunteering").performClick()
        text("Wandmaker").assertExists()
        compose.runOnIdle { assertEquals(2, fetches) }
    }

    @Test fun localPollingHandsOffToServiceAndResumesWhenReleased() {
        guild.updateSchedule(VolunteerSchedule(enabled = true))
        guild.start()
        show(manageLifecycle = true)
        text("Scheduled pause").assertIsDisplayed()
        compose.runOnIdle { state = "working" }
        compose.mainClock.advanceTimeBy(1_100)
        text("Boosting").assertIsDisplayed()
        compose.runOnIdle { assertTrue(guild.claimService(guild.sessionGeneration)) }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(2_100)
        compose.runOnIdle {
            assertEquals(1, commands.count { it == "guildStatus" })
            guild.releaseService(guild.sessionGeneration)
            state = "scheduled"
        }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(1_100)
        text("Scheduled pause").assertIsDisplayed()
        text("Stop volunteering").performClick()
        text("Volunteer").assertIsEnabled()
    }

    @Test fun inviteLabelsAndScheduleOutlineHaveSixToOneContrast() {
        show()
        for (blocked in listOf(false, true)) {
            compose.runOnIdle { searching = blocked }
            val bitmap = compose.captureWindow(compose.activity.window)
            val inset = with(compose.density) { 6.dp.roundToPx() }
            for (label in listOf("Volunteer", "Schedule")) {
                val bounds = text(label).fetchSemanticsNode().boundsInWindow
                val left = bounds.left.toInt()
                val y = bounds.center.y.toInt()
                val fill = bitmap.getPixel(left + inset, y)
                val center = bounds.center.x.toInt()
                val ink = (center - inset * 3..center + inset * 3).maxOf { calculateContrast(bitmap.getPixel(it, y), fill) }
                assertTrue("$label text contrast $ink", ink >= 6.0)
                if (label == "Schedule") {
                    val edge = (left..left + inset).maxOf { calculateContrast(bitmap.getPixel(it, y), fill) }
                    assertTrue("Schedule outline contrast $edge", edge >= 6.0)
                }
            }
        }
    }

    @Test fun localSearchControllerAndHelpingExcludeGuild() {
        searching = true
        show()
        text("Volunteer").assertIsNotEnabled()
        compose.runOnIdle { controlling = true; searching = false }
        text("Volunteer").assertIsNotEnabled()
        compose.runOnIdle { controlling = false }
        text("Volunteer").assertIsEnabled()
        tap("Help")
        text("Stop helping").assertIsDisplayed()
        text("Seed Guild").assertDoesNotExist()
        compose.runOnIdle { assertTrue(requests.isEmpty()) }
    }

    @Test fun volunteeringClearsUnsubmittedInvitationsAndReportsInterruptions() {
        show()
        compose.runOnIdle {
            compose.activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(
                ClipData.newPlainText("Invite", CommunityLobby.joinLink("https://example.org", listing)),
            )
        }
        tap("Paste link")
        text("Join this search?").assertIsDisplayed()
        compose.runOnIdle { guild.start() }
        text("Join this search?").assertDoesNotExist()
        compose.runOnIdle { guild.interrupt("Connection interrupted") }
        text("Connection interrupted").assertIsDisplayed()
        text("Join this search?").assertDoesNotExist()
        tap("Volunteer")
        text("Connection interrupted").assertDoesNotExist()
        text("Stop volunteering").assertIsDisplayed()
    }

    @Test fun environmentsDuringGuildOffersNoClusterActions() {
        val fake = FakeController()
        var dismissed = false
        compose.setContent {
            SeedSeekerTheme {
                EnvironmentsSheet(helper, fake.session, false, guildActive = true) { dismissed = true }
            }
        }
        text("Stop volunteering for Seed Guild before hosting or joining a cluster.").assertIsDisplayed()
        for (label in listOf("Control", "Help", "Start hosting", "Connect", "Join as helper", "Host address")) {
            text(label).assertDoesNotExist()
        }
        compose.onNodeWithContentDescription("Close").performClick()
        compose.runOnIdle { assertTrue(dismissed); assertTrue(fake.calls.isEmpty()) }
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.6f)
    fun largeTypeStacksButtonsAndKeepsAllScheduleControlsReachable() {
        show()
        val volunteer = text("Volunteer").assertHeightIsAtLeast(52.dp).getUnclippedBoundsInRoot()
        val settings = text("Schedule").assertHeightIsAtLeast(52.dp).getUnclippedBoundsInRoot()
        assertTrue(volunteer.bottom <= settings.top)
        tap("Schedule")
        workers(2)
        tap("Limit to a schedule")
        tap("Weekends")
        text("Start").performScrollTo().assertIsDisplayed()
        text("End").performScrollTo().assertIsDisplayed()
        text("Overnight — ends next day").performScrollTo().assertIsDisplayed()
        tap("Done")
        tap("Volunteer")
        text("Stop volunteering").assertIsDisplayed()
        tap("Edit schedule")
        tap("Done")
        text("Stop volunteering").performClick()
        text("Volunteer").performScrollTo().assertIsDisplayed()
    }
}
