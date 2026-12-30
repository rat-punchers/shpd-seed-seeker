// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.view.View
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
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
@Config(sdk = [35], qualifiers = "w360dp-h800dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class EnvironmentsSheetTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val calls = mutableListOf<String>()
    private val requests = mutableListOf<JSONObject>()
    private val controller = FakeController().session
    private lateinit var panel: MutableState<HelperSession?>
    private lateinit var view: View
    private var searching by mutableStateOf(false)
    private val address = "192.168.0.2:46003"
    private var polledState = "searching"
    private var discoveryJson = """{"hosts":[]}"""
    private val helper = HelperSession(4, ioDispatcher = Dispatchers.Unconfined, initialName = "Android") { request ->
        val json = JSONObject(request.decodeToString())
        val type = json.getString("type")
        calls += type
        requests += json
        if (type == "discover") {
            discoveryJson.encodeToByteArray()
        } else {
            val state = if (type == "join") "connecting" else polledState
            """{"state":"$state","name":"Tablet","workers":1,"capacity":2,"active":1,
                "tested":500,"matches":3,"rate":250.5,"error":null}""".encodeToByteArray()
        }
    }

    private val content: @Composable () -> Unit = {
        SeedSeekerTheme {
            view = LocalView.current
            panel = retainHelperPanel()
            panel.value?.let { session ->
                EnvironmentsSheet(
                    session, controller, searching = searching,
                    onDismiss = { if (panel.value === session) panel.value = null },
                )
            }
        }
    }

    private fun mount() {
        compose.activityRule.scenario.onActivity { it.setContent(content = content) }
        compose.waitForIdle()
    }

    private fun show() {
        mount()
        compose.runOnIdle {
            assertNull(panel.value)
            assertFalse(view.keepScreenOn)
            panel.value = helper
        }
        compose.onNodeWithText("Help").performClick()
    }

    private fun join() {
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.onNodeWithText("Host address").performScrollTo().performTextReplacement(address)
        compose.onNodeWithContentDescription("Worker limit").performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(2f) }
        compose.onNodeWithText("Join as helper").assertIsEnabled().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        compose.runOnIdle { assertTrue(view.keepScreenOn) }
    }

    @Test fun discoveryListsNearbyControllersAndSupportsOneTapJoinAndRefresh() {
        discoveryJson = """{"hosts":[
            {"name":"Desk","origin":"http://192.168.1.20:46003","source":"lan","peers":1,"compatible":true},
            {"name":"OldBox","origin":"http://100.64.0.9:46003","source":"tailnet","peers":0,"compatible":false}
        ]}"""
        show()
        compose.onNodeWithText("Nearby controllers").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Desk").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("LAN · 1 helper").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("http://192.168.1.20:46003").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("OldBox").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Incompatible version").performScrollTo().assertIsDisplayed()
        val joinButtons = compose.onAllNodesWithText("Join")
        joinButtons[0].assertIsEnabled()
        joinButtons[1].assertIsNotEnabled()

        compose.onNodeWithText("Refresh").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(2, calls.count { it == "discover" }) }

        joinButtons[0].performScrollTo().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        compose.runOnIdle {
            val joinCall = requests.last { it.getString("type") == "join" }
            assertEquals("http://192.168.1.20:46003", joinCall.getString("address"))
        }
    }

    @Test fun statusPollsShowLiveCountsAndStopReturnsToHelperForm() {
        show()
        compose.onNodeWithText("Device name").performScrollTo().performTextReplacement("   ")
        compose.onNodeWithText("Use 1–40 characters on one line.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Device name").performScrollTo().performTextReplacement("Kitchen")
        join()
        compose.mainClock.advanceTimeBy(1_100)
        for (text in listOf("Tablet", "Searching", "Workers · 1 active · 1 assigned · 2 max", "500", "3", "250.5")) {
            compose.onNodeWithText(text, useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        }
        compose.onNodeWithText("Stop helping").performClick()
        compose.onNodeWithText("Nearby controllers").performScrollTo().assertIsDisplayed()
        compose.mainClock.advanceTimeBy(2_000)
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals("Kitchen", helper.name)
            assertEquals(2, helper.capacity)
            assertEquals(1, calls.count { it == "join" })
            assertTrue("status" in calls)
            assertEquals("leave", calls.last { it != "discover" })
        }
    }

    @Test fun explicitCloseAndDisposalLeaveExactlyOnce() {
        show()
        join()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.onNodeWithText("Environments").assertDoesNotExist()
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals(1, calls.count { it == "leave" })
        }
    }

    @Test fun backgroundingClosesPanelAndDoesNotReconnectOnReturn() {
        show()
        join()
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertEquals("leave", calls.last())
        assertFalse(view.keepScreenOn)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.mainClock.advanceTimeBy(2_000)
        compose.onNodeWithText("Environments").assertDoesNotExist()
        compose.runOnIdle {
            assertEquals(1, calls.count { it == "leave" })
            assertEquals("leave", calls.last())
        }
    }

    @Test fun removingThePanelWithoutADismissCallbackAlsoStopsHelping() {
        show()
        join()
        compose.runOnIdle { panel.value = null }
        compose.onNodeWithText("Stop helping").assertDoesNotExist()
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals("leave", calls.last())
        }
    }

    @Test fun recreationKeepsOneLiveSessionAndMovesTheWakeRequestToTheNewView() {
        show()
        polledState = "ready"
        join()
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Ready for searches").assertExists()
        val previous = compose.runOnIdle { view.also { assertTrue(it.keepScreenOn) } }
        compose.activityRule.scenario.recreate()
        mount()
        compose.runOnIdle {
            assertNotSame(previous, view)
            assertFalse(previous.keepScreenOn)
            assertSame(helper, panel.value)
            assertTrue(view.keepScreenOn)
            assertEquals(1, calls.count { it == "join" })
            assertFalse("leave" in calls)
        }
        polledState = "searching"
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Searching").assertExists()
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertEquals(1, calls.count { it == "leave" })
        assertFalse(view.keepScreenOn)
    }

    @Test fun recreationClosesAnIdleHelperPanel() {
        show()
        compose.runOnIdle {
            helper.address = address
            assertTrue(helper.canJoin)
            assertFalse(view.keepScreenOn)
        }
        compose.activityRule.scenario.recreate()
        mount()
        compose.runOnIdle {
            assertNull(panel.value)
            assertNull(helper.origin)
            assertFalse(helper.canJoin)
            assertFalse("join" in calls)
        }
    }

    @Test fun savedStateAloneNeverReopensOrRejoinsTheHelper() {
        val restoration = StateRestorationTester(compose)
        restoration.setContent(content)
        compose.runOnIdle { panel.value = helper }
        compose.onNodeWithText("Help").performClick()
        join()
        restoration.emulateSavedInstanceStateRestore()
        compose.mainClock.advanceTimeBy(2_000)
        compose.onNodeWithText("Environments").assertDoesNotExist()
        compose.runOnIdle {
            assertNull(panel.value)
            assertFalse(view.keepScreenOn)
            assertEquals(1, calls.count { it == "join" })
            assertEquals("leave", calls.last())
        }
    }

    @Test fun terminalErrorRestoresTheScreenTimeoutWhileThePanelRemainsOpen() {
        show()
        join()
        polledState = "error"
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Join as helper").assertIsEnabled()
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals("leave", calls.last { it != "discover" })
        }
    }

    @Test fun stoppingPreservesAnExistingKeepScreenOnRequest() {
        show()
        compose.runOnIdle { view.keepScreenOn = true }
        join()
        compose.onNodeWithText("Stop helping").performClick()
        compose.runOnIdle { assertTrue(view.keepScreenOn) }
    }

    @Test fun joiningAsHelperIsBlockedWhileLocalSearchIsRunning() {
        searching = true
        show()
        compose.onNodeWithText("Host address").performScrollTo().performTextReplacement(address)
        compose.onNodeWithText("Stop the local search before joining.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.runOnIdle { searching = false }
        compose.onNodeWithText("Join as helper").assertIsEnabled().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
    }
}
