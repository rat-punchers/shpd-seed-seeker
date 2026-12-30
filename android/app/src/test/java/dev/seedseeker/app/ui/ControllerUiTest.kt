// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.view.View
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.retain.retain
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
import dev.seedseeker.app.ui.FakeController.Companion.HOST
import dev.seedseeker.app.ui.FakeController.Companion.INVITE
import dev.seedseeker.app.ui.FakeController.Companion.ORIGIN
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h800dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ControllerUiTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val fake = FakeController()
    private val clipboard get() = compose.activity.getSystemService(ClipboardManager::class.java)
    private lateinit var panel: MutableState<HelperSession?>
    private lateinit var session: ControllerSession
    private lateinit var view: View
    private var searching by mutableStateOf(false)
    private var distributesSearches = true
    private var commandOverride: ((ByteArray) -> ByteArray)? = null
    private val content: @Composable () -> Unit = {
        SeedSeekerTheme {
            view = LocalView.current
            session = retain {
                ControllerSession(distributesSearches = distributesSearches) { bytes ->
                    commandOverride?.invoke(bytes) ?: fake.command(bytes)
                }
            }
            ControllerLifecycle(session)
            panel = retainHelperPanel()
            panel.value?.let {
                EnvironmentsSheet(it, session, searching = searching) { panel.value = null }
            }
        }
    }

    private fun mount() {
        compose.activityRule.scenario.onActivity { it.setContent(content = content) }
        compose.waitForIdle()
    }

    private fun tap(text: String) = compose.onNodeWithText(text).performScrollTo().performClick()

    private fun paste() {
        compose.runOnIdle {
            panel.value = HelperSession(4, fake::command)
            clipboard.setPrimaryClip(ClipData.newPlainText("Controller", HOST))
        }
        compose.onNodeWithText("Connect").assertIsNotEnabled()
        tap("Paste controller link")
        compose.onNodeWithText("#host=", substring = true).assertDoesNotExist()
        compose.onNodeWithText("Host · $ORIGIN").performScrollTo().assertIsDisplayed()
        compose.runOnIdle { assertEquals(listOf("suggestHost", "controller"), fake.types) }
    }

    private fun connect() {
        paste()
        compose.onNodeWithText("Connect").performClick()
        compose.onNodeWithText("Connecting…").assertExists()
        compose.onNodeWithText("Help").assertDoesNotExist()
        fake.state = "online"
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Connected").assertExists()
        compose.runOnIdle { assertTrue(view.keepScreenOn) }
    }

    @Test fun rotationMovesTheWakeRequestAndBackgroundingStopsEvenWithPanelClosed() {
        mount()
        connect()
        val previous = view
        val original = session
        compose.activityRule.scenario.recreate()
        mount()
        compose.onNodeWithText("Connected").assertExists()
        compose.onNodeWithText("Back to Finder").performClick()
        compose.runOnIdle {
            assertSame(original, session)
            assertFalse(previous.keepScreenOn)
            assertTrue(view.keepScreenOn)
            assertNull(panel.value)
            assertEquals(1, fake.types.count { it == "control" })
        }
        compose.activityRule.scenario.moveToState(Lifecycle.State.STARTED)
        assertFalse("disconnect" in fake.types)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        fake.searching = true
        compose.mainClock.advanceTimeBy(1_100)
        compose.runOnIdle { assertTrue(session.status.searching) }
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertEquals("disconnect", fake.types.last())
        assertFalse(view.keepScreenOn)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)
        compose.mainClock.advanceTimeBy(2_000)
        compose.runOnIdle {
            assertFalse(session.status.active)
            assertEquals("disconnect", fake.types.last())
            assertEquals(1, fake.types.count { it == "disconnect" })
        }
    }

    @Test fun draftIsDiscardedOnRoleChangeAndRecreation() {
        mount()
        paste()
        tap("Help")
        compose.onNodeWithText("Paste helper link").assertExists()
        tap("Control")
        compose.onNodeWithText("Connect").assertIsNotEnabled()
        tap("Paste controller link")
        compose.onNodeWithText("Connect").assertIsEnabled()
        compose.activityRule.scenario.recreate()
        mount()
        compose.runOnIdle {
            assertNull(panel.value)
            assertFalse(session.status.active)
            assertFalse("control" in fake.types)
        }
    }

    @Test fun savedStateCannotRejoinOrRestoreThePanel() {
        val restoration = StateRestorationTester(compose)
        restoration.setContent(content)
        connect()
        restoration.emulateSavedInstanceStateRestore()
        compose.mainClock.advanceTimeBy(1_100)
        compose.runOnIdle {
            assertNull(panel.value)
            assertFalse(session.status.active)
            assertEquals(1, fake.types.count { it == "control" })
            assertEquals("disconnect", fake.types.last())
        }
    }

    @Test fun inviteWaitsForTheHostAndCopiesOnlyOnTapWithSensitiveFlag() {
        mount()
        connect()
        tap("Invite helper")
        compose.onNodeWithText("Creating link…").assertIsNotEnabled()
        fake.issue()
        compose.mainClock.advanceTimeBy(1_100)
        compose.runOnIdle { assertEquals(HOST, clipboard.primaryClip!!.getItemAt(0).text.toString()) }
        compose.onNodeWithText("#join=", substring = true).assertDoesNotExist()
        tap("Copy helper link")
        compose.onNodeWithText("Helper link copied").assertExists()
        compose.runOnIdle {
            assertEquals(INVITE, clipboard.primaryClip!!.getItemAt(0).text.toString())
            assertTrue(clipboard.primaryClipDescription!!.extras.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE))
        }
        tap("Revoke link")
        compose.onNodeWithText("Copy helper link").assertIsNotEnabled()
        fake.invite = null
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Invite helper").assertIsEnabled()
    }

    @Test fun editsAndSwitchesSendFullSettingsWhilePollsUpdateRates() {
        mount()
        connect()
        tap("This device")
        compose.onNodeWithText("Only helpers scan new seeds").assertExists()
        fake.deferSettings = true
        tap("Kitchen")
        compose.onNodeWithText("Kitchen").assertIsOff()
        compose.runOnIdle { assertTrue(fake.peer!!.getBoolean("enabled")) }
        compose.onNodeWithContentDescription("Edit Kitchen").performScrollTo().performClick()
        compose.onNode(hasSetTextAction()).performTextReplacement("  Desk ")
        compose.onNodeWithContentDescription("Workers").performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(3f) }
        fake.peer!!.put("rate", 42.5)
        compose.mainClock.advanceTimeBy(1_100)
        tap("Save")
        compose.onNodeWithText("Desk").assertIsOff()
        compose.onNodeWithText("42.5", useUnmergedTree = true).performScrollTo().assertIsDisplayed()
        compose.runOnIdle {
            val settings = fake.calls.filter { it.getString("type") == "configure" }
            assertEquals(2, settings.size)
            assertEquals(3, settings.last().getInt("workers"))
            assertFalse(settings.last().getBoolean("enabled"))
            fake.acknowledgeSettings(0)
        }
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Desk").assertIsOff()
        compose.runOnIdle { fake.acknowledgeSettings(1) }
        compose.mainClock.advanceTimeBy(1_100)
        compose.onNodeWithText("Desk").assertIsOff().assertIsEnabled()
        compose.onNodeWithContentDescription("Edit Desk").performScrollTo().performClick()
        tap("Forget…")
        tap("Forget")
        compose.onNodeWithText("Desk").assertDoesNotExist()
        compose.onNodeWithText("Disconnect").performClick()
        compose.onNodeWithText("Help").assertIsDisplayed()
        compose.runOnIdle {
            assertFalse(view.keepScreenOn)
            assertEquals(1, fake.types.count { it == "forget" })
            assertEquals("disconnect", fake.types.last())
        }
    }

    @Test fun openingSheetPreservesDecodeErrorAndClosingDisconnectsErroredController() {
        mount()
        connect()
        compose.onNodeWithText("Back to Finder").performClick()
        commandOverride = { bytes ->
            if (org.json.JSONObject(bytes.decodeToString()).getString("type") == "controller") byteArrayOf()
            else fake.command(bytes)
        }
        compose.mainClock.advanceTimeBy(1_100)
        compose.runOnIdle {
            assertEquals(ControllerState.ERROR, session.status.state)
            commandOverride = null
            panel.value = HelperSession(4, fake::command)
        }
        compose.onNodeWithText("Could not read controller status. Reconnect to try again.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.runOnIdle {
            assertNull(panel.value)
            assertEquals(ControllerState.IDLE, session.status.state)
            assertEquals("disconnect", fake.types.last())
        }
        fake.state = "error"
        fake.error = "Host disconnected."
        compose.runOnIdle {
            session.poll()
            panel.value = HelperSession(4, fake::command)
        }
        compose.onNodeWithText("Host disconnected.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Close").performClick()
        compose.runOnIdle {
            assertEquals(ControllerState.IDLE, session.status.state)
            assertEquals("disconnect", fake.types.last())
        }
    }

    @Test fun demoBuildDisconnectsWithoutSearchStopPrompt() {
        distributesSearches = false
        mount()
        connect()
        compose.runOnIdle { searching = true }
        compose.onNodeWithText("Disconnect").performClick()
        compose.onNodeWithText("Stop searching and disconnect? Finder keeps your results.").assertDoesNotExist()
        compose.onNodeWithText("Help").assertIsDisplayed()
        compose.runOnIdle { assertEquals("disconnect", fake.types.last()) }
    }

    @Test fun realEngineConfirmsBeforeStoppingSearchOnDisconnect() {
        distributesSearches = true
        mount()
        connect()
        compose.runOnIdle { searching = true }
        compose.onNodeWithText("Disconnect").performClick()
        compose.onNodeWithText("Stop searching and disconnect? Finder keeps your results.").assertIsDisplayed()
        compose.onNodeWithText("Stop and disconnect").performClick()
        compose.onNodeWithText("Help").assertIsDisplayed()
        compose.runOnIdle { assertEquals("disconnect", fake.types.last()) }
    }
}
