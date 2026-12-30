// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipboardManager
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
    private val controller = FakeController().session
    private lateinit var panel: MutableState<HelperSession?>
    private lateinit var view: View
    private var searching by mutableStateOf(false)
    private val link = "http://192.168.0.2:46003/join#join=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    private var polledState = "searching"
    private val helper = HelperSession(4) { request ->
        val type = JSONObject(request.decodeToString()).getString("type")
        calls += type
        val state = if (type == "join") "connecting" else polledState
        """{"state":"$state","name":"Tablet","workers":1,"capacity":2,"active":1,
            "tested":500,"matches":3,"rate":250.5,"error":null}""".encodeToByteArray()
    }

    private val content: @Composable () -> Unit = {
        SeedSeekerTheme {
            view = LocalView.current
            panel = retainHelperPanel()
            panel.value?.let { session ->
                EnvironmentsSheet(session, controller, searching = searching, onDismiss = { if (panel.value === session) panel.value = null })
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
        compose.runOnIdle {
            compose.activity.getSystemService(ClipboardManager::class.java)
                .setPrimaryClip(ClipData.newPlainText("Invitation", link))
        }
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.onNodeWithText("Paste helper link").performScrollTo().performClick()
        compose.onNodeWithText("#join=", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Host · http://192.168.0.2:46003").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Worker limit").performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(2f) }
        compose.onNodeWithText("Join as helper").assertIsEnabled().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        compose.runOnIdle { assertTrue(view.keepScreenOn) }
    }

    @Test fun statusPollsShowLiveCountsAndStopForgetsTheLink() {
        show()
        compose.onNode(hasSetTextAction()).performTextReplacement("   ")
        compose.onNodeWithText("Use 1–40 characters on one line.").performScrollTo().assertIsDisplayed()
        compose.onNode(hasSetTextAction()).performTextReplacement("Kitchen")
        join()
        compose.mainClock.advanceTimeBy(1_100)
        for (text in listOf("Tablet", "Searching", "Workers · 1 active · 1 assigned · 2 max", "500", "3", "250.5")) {
            compose.onNodeWithText(text, useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        }
        compose.onNodeWithText("Stop helping").performClick()
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.onNodeWithText("Paste helper link").assertExists()
        compose.mainClock.advanceTimeBy(2_000)
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals("Kitchen", helper.name)
            assertEquals(2, helper.capacity)
            assertEquals(1, calls.count { it == "join" })
            assertTrue("status" in calls)
            assertEquals("leave", calls.last())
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

    @Test fun recreationForgetsAnUnsubmittedInvitation() {
        show()
        compose.runOnIdle {
            helper.paste(link)
            assertTrue(helper.canJoin)
            assertFalse(view.keepScreenOn)
        }
        compose.activityRule.scenario.recreate()
        mount()
        compose.runOnIdle {
            assertNull(panel.value)
            assertNull(helper.origin)
            assertFalse(helper.canJoin)
            assertTrue(calls.isEmpty())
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
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals("leave", calls.last())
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
        compose.runOnIdle {
            compose.activity.getSystemService(ClipboardManager::class.java)
                .setPrimaryClip(ClipData.newPlainText("Invitation", link))
        }
        compose.onNodeWithText("Paste helper link").performScrollTo().performClick()
        compose.onNodeWithText("Stop the local search before joining.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Join as helper").assertIsNotEnabled()
        compose.runOnIdle { searching = false }
        compose.onNodeWithText("Join as helper").assertIsEnabled().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
    }
}
