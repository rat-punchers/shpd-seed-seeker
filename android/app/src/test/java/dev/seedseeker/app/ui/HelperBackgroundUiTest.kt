// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.Context
import android.view.View
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.lifecycle.Lifecycle
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.model.GpuPreference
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
class HelperBackgroundUiTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val preferences get() = compose.activity.getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)
    private lateinit var controller: SearchController
    private lateinit var view: View
    private var openRequest by mutableStateOf<OpenEnvironmentsRequest?>(null)
    private var serviceStarts = 0
    private var polledState = "ready"
    private var polledRate = 0.0
    private var polledError: String? = null
    private val calls = mutableListOf<String>()
    private val helper = HelperSession(
        8,
        ioDispatcher = Dispatchers.Unconfined,
        initialName = "SM-G973U1",
        startService = { serviceStarts++ },
    ) { bytes ->
        val json = JSONObject(bytes.decodeToString())
        val type = json.getString("type")
        calls += type
        if (type == "discover") {
            """{"hosts":[]}""".encodeToByteArray()
        } else {
            val state = when (type) {
                "join" -> "connecting"
                "leave" -> "idle"
                else -> polledState
            }
            val errorValue: Any = if (state == "error") (polledError ?: "Disconnected") else JSONObject.NULL
            JSONObject()
                .put("state", state)
                .put("name", "SM-G973U1")
                .put("workers", 8)
                .put("capacity", 8)
                .put("active", if (state == "searching") 8 else 0)
                .put("tested", 111_141L)
                .put("matches", 0L)
                .put("rate", if (state == "searching") polledRate else 0.0)
                .put("error", errorValue)
                .toString()
                .encodeToByteArray()
        }
    }

    private fun mount() {
        preferences.edit().putBoolean("notification_permission_requested", true).apply()
        compose.activityRule.scenario.onActivity { activity ->
            activity.setContent {
                view = LocalView.current
                val scope = rememberCoroutineScope()
                val engine = remember { DemoNativeSeedFinder() }
                controller = remember {
                    SearchController(
                        engine,
                        object : SearchCheckpointStore {
                            override fun load() = SearchSnapshot()
                            override fun save(snapshot: SearchSnapshot) {}
                        },
                        scope,
                        GpuController(engine, GpuPreference(preferences), scope),
                        startService = {},
                    )
                }
                SeedSeekerTheme {
                    SeedFinderApp(
                        engine,
                        controller,
                        fakeLatestVersion = BuildConfig.VERSION_NAME,
                        helperSession = helper,
                        openEnvironmentsRequest = openRequest,
                    )
                }
            }
        }
        compose.waitUntil { ::controller.isInitialized && controller.ready }
    }

    @Test fun helperSurvivesBackgroundingShowsFinderEntryAndBlocksLocalSearchUntilStopped() {
        mount()
        compose.onNodeWithContentDescription("More options").performClick()
        compose.onNodeWithText("Environments").performClick()
        compose.onNodeWithText("Help").performClick()
        compose.onNodeWithText("Host address").performScrollTo().performTextReplacement("100.64.0.5:46003")
        compose.onNodeWithText("Join as helper").performClick()

        compose.runOnIdle {
            assertTrue(helper.status.helping)
            assertEquals(1, serviceStarts)
            assertFalse(view.keepScreenOn)
        }

        // Dismiss sheet: helping keeps running and Finder displays the live helper entry.
        compose.onNodeWithContentDescription("Close").performClick()
        compose.onNodeWithText("Environments").assertDoesNotExist()
        polledState = "searching"
        polledRate = 250.5
        compose.mainClock.advanceTimeBy(1_100)

        compose.onNodeWithText("Helping").assertIsDisplayed()
        compose.onNodeWithText("Searching · 250.5/s").assertIsDisplayed()
        compose.onNodeWithText("Requirements").assertIsDisplayed()
        compose.onNodeWithText("Stop helping before starting a local search.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Search").assertIsNotEnabled()

        // Backgrounding the Activity does not stop helping.
        compose.activityRule.scenario.moveToState(Lifecycle.State.CREATED)
        assertTrue(helper.status.helping)
        assertFalse("leave" in calls)
        compose.activityRule.scenario.moveToState(Lifecycle.State.RESUMED)

        // Tapping the Finder helper banner reopens Environments on the active Help panel.
        compose.onNodeWithText("Searching · 250.5/s").performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed().performClick()
        compose.onNodeWithContentDescription("Close").performClick()

        compose.runOnIdle { assertFalse(helper.status.helping) }
        compose.onNodeWithText("Search").assertIsEnabled()
    }

    @Test fun notificationRequestOpensEnvironmentsAndBackgroundErrorAppearsOnFinder() {
        mount()
        compose.runOnIdle {
            helper.address = "100.64.0.5:46003"
            helper.join()
            openRequest = OpenEnvironmentsRequest()
        }
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        compose.onNodeWithContentDescription("Close").performClick()

        compose.runOnIdle { helper.interrupt("Disconnected by controller.") }
        compose.onNodeWithText("Disconnected by controller.").assertIsDisplayed().performClick()
        compose.onNodeWithText("Join as helper").assertIsDisplayed()
        compose.onAllNodesWithText("Disconnected by controller.").assertCountEquals(2)
        compose.onNodeWithContentDescription("Close").performClick()
        compose.runOnIdle { assertEquals(HelperState.IDLE, helper.status.state) }
    }
}
