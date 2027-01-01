// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.Modifier
import androidx.core.graphics.ColorUtils.calculateContrast
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import dev.seedseeker.app.update.UpdateInfo
import dev.seedseeker.app.update.UpdateChecker
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import kotlinx.coroutines.Dispatchers
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import java.io.File

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class NativeSurfacesTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    private val fake = FakeController()
    private val requests = mutableListOf<JSONObject>()
    private val helper = HelperSession(8, Dispatchers.Unconfined, "Pixel") { bytes ->
        val request = JSONObject(bytes.decodeToString())
        requests += request
        when (request.getString("type")) {
            "discover" -> """{"hosts":[{"name":"Loft","origin":"http://192.168.1.20:46003","source":"lan","peers":2,"compatible":true}]}"""
            else -> """{"state":"searching","name":"Pixel","workers":4,"capacity":4,"active":3,"tested":392341,"matches":12,"rate":3128.4,"error":null}"""
        }.encodeToByteArray()
    }
    private val listings = listOf(
        PublicSearchListing("ABCDEFGHIJKLMNOPQRSTUVWX", "a".repeat(32), "Early Ring of Wealth", 3, true, 0),
        PublicSearchListing("0123456789abcdefghij_-AB", "b".repeat(32), "The Wandmaker", 1, false, 0),
    )

    private fun capture(name: String, dialog: Boolean = false) {
        if (System.getenv("SEEDSEEKER_SHOWCASE") != "1") return
        compose.waitForIdle()
        val window = if (dialog) requireNotNull(ShadowDialog.getLatestDialog().window) else compose.activity.window
        val bitmap = compose.captureWindow(window)
        val output = File("build/outputs/showcase/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun setWorkers(label: String, count: Int) {
        compose.onNodeWithContentDescription(label).performScrollTo()
            .performSemanticsAction(SemanticsActions.SetProgress) { it(count.toFloat()) }
    }

    @Test fun aSingleCoreNeedsNoWorkerControls() {
        compose.setContent { SeedSeekerTheme { WorkerSlider("Workers", 1, 1) { fail() } } }
        compose.onNodeWithText("1 / 1").assertIsDisplayed()
        compose.onNodeWithContentDescription("Workers").assertDoesNotExist()
        compose.onAllNodes(hasClickAction()).assertCountEquals(0)
    }

    @Test fun controlHasSafeDefaultsAndCollapsibleAdvancedFields() {
        compose.setContent {
            SeedSeekerTheme { EnvironmentsSheet(helper, fake.session, false) {} }
        }
        compose.onNodeWithText("All interfaces · Port 46003").assertIsDisplayed()
        compose.onNodeWithText("Bind IPv4").assertDoesNotExist()
        capture("control", true)
        compose.onNodeWithText("Network settings").performClick()
        compose.onNodeWithText("46003").performTextReplacement("99999")
        compose.onNodeWithText("Start hosting").assertIsNotEnabled()
        compose.onNodeWithText("Enter a port from 1 to 65535.").assertIsDisplayed()
        compose.onNodeWithText("Restore defaults").performScrollTo().performClick()
        compose.onNodeWithText("Network settings").performScrollTo().performClick()
        compose.onNodeWithText("Start hosting").performScrollTo().performClick()
        compose.onNodeWithText("Scan speed by source").assertIsDisplayed()
        capture("hosting", true)
        compose.onNodeWithContentDescription("Edit Kitchen").performScrollTo().performClick()
        setWorkers("Workers", 2)
        compose.onNodeWithText("2 / 4").assertExists()
        capture("peer", true)
    }

    @Test fun helperLimitAppliesToTheDiscoveredController() {
        compose.setContent {
            SeedSeekerTheme { EnvironmentsSheet(helper, fake.session, false) {} }
        }
        compose.onNodeWithText("Help").performClick()
        compose.onNodeWithText("Loft").assertIsDisplayed()
        capture("help", true)
        setWorkers("Worker limit", 4)
        compose.onNodeWithText("4 / 8").assertExists()
        compose.onNodeWithText("Join").performScrollTo().performClick()
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        compose.runOnIdle { assertEquals(4, requests.first { it.getString("type") == "join" }.getInt("capacity")) }
        capture("helper-live", true)
    }

    @Test fun filterAndAllocationStayInPlaceAcrossTheCommunityJoin() {
        var opened = false
        compose.setContent {
            SeedSeekerTheme {
                CommunityScreen(helper, false, onOpenEnvironments = { opened = true },
                    fetchLobby = { Result.success(listings) }, manageLifecycle = false)
            }
        }
        compose.onNodeWithText("Environments").performClick()
        compose.runOnIdle { assertTrue(opened) }
        compose.onNodeWithText("The Wandmaker").assertExists()
        compose.onAllNodesWithText("Early Ring of Wealth", substring = true).assertCountEquals(1)
        compose.onNodeWithText("Paste link").assertIsDisplayed()
        compose.onNodeWithText("Scan QR").assertIsDisplayed()
        capture("community")
        compose.onNodeWithText("Searching now").performClick()
        compose.onNodeWithText("The Wandmaker").assertDoesNotExist()
        compose.onNodeWithText("1 worker").performClick()
        setWorkers("CPU workers", 4)
        capture("workers", true)
        compose.runOnIdle { assertEquals(1, helper.capacity) }
        compose.onNodeWithText("Done").performClick()
        compose.onNodeWithText("Help").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(4, requests.single().getInt("capacity")) }
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        capture("community-live")
        compose.onNodeWithText("Stop helping").performClick()
        compose.onNodeWithText("The Wandmaker").assertDoesNotExist()
        compose.onNodeWithText("4 workers").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi", fontScale = 1.3f)
    fun largerTextOnSmallPhonesLeavesInvitesAndScannerActionsReachable() {
        compose.setContent {
            SeedSeekerTheme {
                CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(listings) })
            }
        }
        compose.onNodeWithText("Help a hunt").assertDoesNotExist()
        compose.onNodeWithText("Public searches").assertIsDisplayed()
        capture("community-large-type")
        compose.onNodeWithText("Paste link").assertIsDisplayed()
        compose.onNodeWithText("Scan QR").performScrollTo().assertIsDisplayed()
        compose.onNodeWithContentDescription("Helper settings").performClick()
        capture("link-large-type", true)
        compose.onNodeWithText("Done").performScrollTo().performClick()
        compose.onNodeWithText("Scan QR").performClick()
        compose.onNodeWithText("Pick image from gallery").assertIsDisplayed()
        capture("qr-large-type", true)
    }

    @Test fun unavailableBrowserKeepsTheReleaseLinkAccessible() {
        var dismissed = false
        val blocked = object : UriHandler {
            override fun openUri(uri: String) { throw IllegalArgumentException("Missing browser") }
        }
        compose.setContent {
            CompositionLocalProvider(LocalUriHandler provides blocked) {
                SeedSeekerTheme {
                    UpdatePrompt(UpdateInfo("99.0", UpdateChecker.RELEASES_PAGE), { dismissed = true }, {})
                }
            }
        }
        compose.onNodeWithText("Download").performClick()
        compose.onNodeWithText(UpdateChecker.RELEASES_PAGE).assertIsDisplayed()
        compose.onNodeWithText("Copy release link").performClick()
        compose.runOnIdle {
            assertFalse(dismissed)
            assertEquals(UpdateChecker.RELEASES_PAGE,
                compose.activity.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString())
        }
        compose.onNodeWithText("Not now").performClick()
        compose.runOnIdle { assertTrue(dismissed) }
    }

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi")
    fun compactEmptyLobbyShowsBothWaysToJoinAboveNavigation() = emptyLobby()

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi", fontScale = 1.3f)
    fun compactEmptyLobbyKeepsTheInvitationReachableWithLargeType() = emptyLobby()

    private fun emptyLobby() {
        val scale = compose.density.fontScale
        compose.setContent {
            // Reserve the phone's status bar, app navigation and three-button system bar.
            Box(Modifier.fillMaxSize().padding(top = 24.dp, bottom = 128.dp)) {
                SeedSeekerTheme {
                    CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(emptyList()) })
                }
            }
        }
        compose.onNodeWithText("0 PUBLIC HUNTS").assertDoesNotExist()
        compose.onNodeWithText("Public searches").assertDoesNotExist()
        compose.onNodeWithText("Searching now").assertDoesNotExist()
        for (label in listOf("Paste link", "Scan QR", "Environments")) {
            val action = compose.onNodeWithText(label).assertIsDisplayed().assertHasClickAction()
            assertTrue("The action should fit above navigation", action.getUnclippedBoundsInRoot().bottom <= 512.dp)
        }
        capture(if (scale == 1f) "community-empty-compact" else "community-empty-large-type")
        if (scale > 1f) {
            compose.onNodeWithContentDescription("Helper settings").performClick()
            compose.onNodeWithText("Pixel").performTextReplacement("")
            compose.onNodeWithText("Done").assertIsNotEnabled()
            compose.onNodeWithText("Device name").performTextReplacement("Library")
            capture("community-empty-expanded-text", true)
            compose.onNodeWithText("Done").performScrollTo().performClick()
            compose.runOnIdle { assertEquals("Library", helper.name) }
        }
        compose.onNodeWithText("Paste link").performClick()
        compose.onNodeWithText("Paste or scan a valid Seed Seeker helper link.").assertIsDisplayed()
        compose.runOnIdle { assertTrue(requests.isEmpty()) }
    }

    @Test @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.6f)
    fun largeTextStacksInvitationButtonsAndExplainsAnUnavailableConnection() {
        var cancelled = false
        compose.setContent {
            SeedSeekerTheme {
                JoinInvitationSheet("http://127.0.0.1:46003", "Stop your local search before helping.",
                    onConnect = { fail("Blocked invitation") }, onCancel = { cancelled = true })
            }
        }
        compose.onNodeWithText("Unencrypted HTTP host", substring = true).assertExists()
        compose.onNodeWithText("Stop your local search before helping.").performScrollTo().assertIsDisplayed()
        val connect = compose.onNodeWithText("Connect").performScrollTo().assertIsNotEnabled().assertIsDisplayed()
        val cancel = compose.onNodeWithText("Cancel").assertIsEnabled()
        capture("invite-large-type", true)
        checkButtonContrast(connectEnabled = false)
        val cancelBounds = cancel.getUnclippedBoundsInRoot()
        val connectBounds = connect.getUnclippedBoundsInRoot()
        assertTrue("Cancel must sit above Connect", cancelBounds.bottom <= connectBounds.top)
        cancel.performScrollTo().performClick()
        compose.runOnIdle { assertTrue(cancelled) }
    }

    /** Sample the rendered edge, fill and label so the actual sheet backdrop participates. */
    private fun checkButtonContrast(connectEnabled: Boolean = true) {
        val image = compose.captureWindow(requireNotNull(ShadowDialog.getLatestDialog().window))
        val margin = with(compose.density) { 6.dp.roundToPx() }
        for (label in listOf("Cancel", "Connect")) {
            val enabled = label == "Cancel" || connectEnabled
            val node = compose.onNodeWithText(label)
            if (enabled) node.assertIsEnabled() else node.assertIsNotEnabled()
            val bounds = node.fetchSemanticsNode().boundsInWindow
            val x = bounds.left.toInt()
            val y = bounds.center.y.toInt()
            val background = image.getPixel(x - margin, y)
            val fill = image.getPixel(x + margin, y)
            val edge = (x..x + margin).maxOf { calculateContrast(image.getPixel(it, y), background) }
            if (enabled) assertTrue("$label boundary contrast $edge", edge >= 3.0)
            val middle = bounds.center.x.toInt()
            val ink = (middle - margin * 3..middle + margin * 3).maxOf { calculateContrast(image.getPixel(it, y), fill) }
            assertTrue("$label text contrast $ink", ink >= 4.5)
        }
    }

    @Test fun pastedInviteRequiresReviewAndCancellationClearsIt() {
        compose.setContent {
            SeedSeekerTheme {
                CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(emptyList()) })
            }
        }
        compose.onNodeWithText("No public searches yet").assertIsDisplayed()
        capture("community-empty")
        compose.runOnIdle {
            compose.activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(
                ClipData.newPlainText("Invite", CommunityLobby.joinLink("https://example.org", listings.first())))
        }
        compose.onNodeWithText("Paste link").performScrollTo().performClick()
        compose.onNodeWithText("Third-party host", substring = true).assertIsDisplayed()
        compose.onNodeWithText("#join=", substring = true).assertDoesNotExist()
        capture("invite", true)
        checkButtonContrast()
        compose.onNodeWithText("Cancel").performClick()
        compose.onNodeWithText("Join this search?").assertDoesNotExist()
        compose.onNodeWithText("Scan QR").performScrollTo().performClick()
        compose.onNodeWithText("Allow camera").assertIsDisplayed()
        compose.onNodeWithText("Pick image from gallery").assertIsDisplayed()
        capture("qr", true)
        compose.runOnIdle { assertTrue(requests.isEmpty()) }
    }
}
