// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.retain.retain
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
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
class ControllerHostUiTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val fake = FakeController()
    private lateinit var panel: MutableState<HelperSession?>
    private lateinit var session: ControllerSession
    private var searching by mutableStateOf(false)
    private val content: @Composable () -> Unit = {
        SeedSeekerTheme {
            session = retain { ControllerSession(deviceName = { "Pixel" }, command = fake::command) }
            ControllerLifecycle(session)
            panel = retainHelperPanel()
            panel.value?.let {
                EnvironmentsSheet(it, session, searching = searching) { panel.value = null }
            }
        }
    }

    private fun openSheet() {
        compose.activityRule.scenario.onActivity { it.setContent(content = content) }
        compose.waitForIdle()
        compose.runOnIdle { panel.value = HelperSession(4, command = fake::command) }
    }

    @Test fun directHostingDefaultsToAllInterfacesAndSupportsCustomPortOverride() {
        openSheet()
        compose.onNodeWithText("Host on this device").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Or connect to an external host").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Network settings").performScrollTo().performClick()
        compose.onNodeWithText("0.0.0.0").assertExists()
        compose.onNodeWithText("46003").assertExists()

        compose.onNodeWithText("46003").performScrollTo().performTextReplacement("+46003")
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("+46003").performScrollTo().performTextReplacement("70000")
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("70000").performScrollTo().performTextReplacement("46009")
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsEnabled().performClick()

        compose.onNodeWithText("Hosting cluster").assertIsDisplayed()
        compose.onNodeWithText("http://192.168.1.20:46009").assertIsDisplayed()
        compose.onNodeWithText("Broadcasting on LAN and tailnet").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Workers and GPU from Search settings").performScrollTo().assertIsDisplayed()
        compose.runOnIdle {
            val hostCall = fake.calls.last { it.getString("type") == "host" }
            assertEquals("0.0.0.0", hostCall.getString("host"))
            assertEquals(46009, hostCall.getInt("port"))
            assertEquals("Pixel", hostCall.getString("name"))
            assertTrue(session.status.hosting)
        }
        compose.onNodeWithText("Stop hosting").performClick()
        compose.onNodeWithText("Host on this device").performScrollTo().assertIsDisplayed()
        compose.runOnIdle { assertFalse(session.status.hosting) }
    }

    @Test fun loopbackHostingDisablesDiscoveryAndDoesNotOfferALocalAddressToHelpers() {
        openSheet()
        compose.onNodeWithText("Network settings").performScrollTo().performClick()
        for (host in listOf("127.0.0.1", "127.42.1.9")) {
            compose.onNodeWithText("Bind IPv4").performScrollTo().performTextReplacement(host)
            compose.onNodeWithText("Only this device can connect. Nearby discovery is off.").assertExists()
            compose.onNodeWithText("Start hosting").performScrollTo().performClick()
            compose.runOnIdle { session.poll() }
            compose.onNodeWithText("This device only").performScrollTo().assertIsDisplayed()
            compose.onNodeWithText("http://$host:46003").performScrollTo().assertIsDisplayed()
            compose.onNodeWithText("Discovery is off.", substring = true).performScrollTo().assertIsDisplayed()
            compose.onNodeWithText("Copy address").assertDoesNotExist()
            compose.onNodeWithText("Broadcasting on LAN and tailnet").assertDoesNotExist()
            compose.onNodeWithText("Stop hosting").performClick()
            compose.onNodeWithText("Network settings").performScrollTo().performClick()
        }
        compose.onNodeWithText("Restore defaults").performScrollTo().performClick()
        compose.onNodeWithText("Start hosting").performScrollTo().performClick()
        compose.onNodeWithText("Broadcasting on LAN and tailnet").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Copy address").performScrollTo().assertIsDisplayed()
    }

    @Test fun wildcardHostWithLoopbackFallbackDoesNotClaimItsListenerIsDeviceOnly() {
        openSheet()
        compose.onNodeWithText("Start hosting").performScrollTo().performClick()
        compose.runOnIdle {
            fake.origin = "http://127.0.0.1:46003"
            session.poll()
        }
        compose.onNodeWithText("No network address available").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("This device only").assertDoesNotExist()
        compose.onNodeWithText("Copy address").assertDoesNotExist()
    }

    @Test fun blankBindAddressStillHostsOnAllInterfaces() {
        openSheet()
        compose.onNodeWithText("Network settings").performScrollTo().performClick()
        compose.onNodeWithText("0.0.0.0").performScrollTo().performTextReplacement("")
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsEnabled().performClick()
        compose.onNodeWithText("Hosting cluster").assertIsDisplayed()
        compose.runOnIdle {
            val hostCall = fake.calls.last { it.getString("type") == "host" }
            assertEquals("0.0.0.0", hostCall.getString("host"))
            assertEquals(46003, hostCall.getInt("port"))
            assertEquals("Pixel", hostCall.getString("name"))
        }
    }

    @Test fun hostingShowsStartingHostAndConfirmsStopHostingWhileSearching() {
        openSheet()
        compose.runOnIdle {
            fake.state = "connecting"
            fake.hosting = true
            fake.origin = "http://192.168.1.20:46003"
            session.poll()
        }
        compose.onNodeWithText("Starting host…").assertIsDisplayed()
        compose.onNodeWithText("Stop hosting").assertIsDisplayed()

        compose.runOnIdle {
            fake.state = "online"
            fake.searching = true
            session.poll()
        }
        compose.onNodeWithText("Stop hosting").performClick()
        compose.onNodeWithText("Stop searching and stop hosting? Finder keeps your results.").assertIsDisplayed()
        compose.onNodeWithText("Stop hosting").performClick()
        compose.onNodeWithText("Host on this device").performScrollTo().assertIsDisplayed()
        compose.runOnIdle {
            assertFalse(session.status.active)
            assertEquals("disconnect", fake.types.last())
        }
    }

    @Test fun hostingIsDisabledWhileLocalSearchIsRunning() {
        searching = true
        openSheet()
        compose.onNodeWithText("Stop the local search before hosting or connecting.").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("Connect").performScrollTo().assertIsNotEnabled()
        compose.runOnIdle { searching = false }
        compose.onNodeWithText("Start hosting").performScrollTo().assertIsEnabled()
    }

    @Test fun entrySummaryShowsConnectedHelperCount() {
        fun peer(id: String, online: Boolean, enabled: Boolean = true) = ClusterPeer(
            id = id, kind = "native", name = id, workers = 2, capacity = 4,
            enabled = enabled, online = online, active = 0, metrics = ScanMetrics(), error = null,
        )
        val base = ControllerStatus(state = ControllerState.ONLINE, hosting = true)
        assertEquals("Hosting cluster · 0 helpers", base.entrySummary)
        assertEquals("Hosting cluster · 1 helper", base.copy(peers = listOf(peer("a", true), peer("b", false))).entrySummary)
        assertEquals(
            "Distributed search · 2 helpers",
            base.copy(searching = true, peers = listOf(peer("a", true), peer("b", true, enabled = false))).entrySummary,
        )
        assertEquals("Waiting for workers", base.copy(waiting = true, peers = listOf(peer("a", true))).entrySummary)
    }
}
