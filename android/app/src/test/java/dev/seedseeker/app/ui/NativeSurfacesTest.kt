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
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import dev.seedseeker.app.update.UpdateInfo
import dev.seedseeker.app.update.UpdateChecker
import androidx.compose.ui.unit.Density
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

    @Test fun workerChoicesAlwaysOfferDistinctInRangeCounts() {
        assertEquals(emptyList<Int>(), workerOptions(1).map { it.second })
        assertEquals(listOf(1, 2), workerOptions(2).map { it.second })
        assertEquals(listOf(1, 2, 3), workerOptions(3).map { it.second })
        assertEquals(listOf(1, 4, 8), workerOptions(8).map { it.second })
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
        compose.onNodeWithText("Balanced").performScrollTo().performClick()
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
        compose.onNodeWithText("Balanced").performScrollTo().performClick()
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
        compose.onNodeWithText("Public").assertIsSelected()
        capture("community")
        compose.onNodeWithText("Searching now").performClick()
        compose.onNodeWithText("The Wandmaker").assertDoesNotExist()
        compose.onNodeWithText("Adjust").performClick()
        compose.onNodeWithText("Balanced").performScrollTo().performClick()
        capture("workers")
        compose.onNodeWithText("Done").performClick()
        compose.onNodeWithText("Help").performScrollTo().performClick()
        compose.runOnIdle { assertEquals(4, requests.single().getInt("capacity")) }
        compose.onNodeWithText("Stop helping").assertIsDisplayed()
        capture("community-live")
        compose.onNodeWithText("Stop helping").performClick()
        compose.onNodeWithText("The Wandmaker").assertDoesNotExist()
        compose.onNodeWithText("4 of 8 CPU workers").assertIsDisplayed()
    }

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi")
    fun largerTextOnSmallPhonesLeavesInvitesAndScannerActionsReachable() {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale = 1.3f)) {
                SeedSeekerTheme {
                    CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(listings) })
                }
            }
        }
        compose.onNodeWithText("Help a hunt").assertDoesNotExist()
        compose.onNodeWithText("Public").assertIsDisplayed()
        capture("community-large-type")
        compose.onNodeWithText("Share link").performScrollTo().performClick()
        compose.onNodeWithText("Scan QR").performScrollTo().assertIsDisplayed()
        capture("link-large-type")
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
    fun compactEmptyLobbyFitsAboveTheNavigationBarAndOpensAnInvitation() = emptyLobby(1f)

    @Test @Config(qualifiers = "w360dp-h640dp-xhdpi")
    fun compactEmptyLobbyKeepsTheInvitationReachableWithLargeType() = emptyLobby(1.3f)

    private fun emptyLobby(scale: Float) {
        compose.setContent {
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, fontScale = scale)) {
                // Reserve the phone's status bar, app navigation and three-button system bar.
                Box(Modifier.fillMaxSize().padding(top = 24.dp, bottom = 128.dp)) {
                    SeedSeekerTheme {
                        CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(emptyList()) })
                    }
                }
            }
        }
        compose.onNodeWithText("0 PUBLIC HUNTS").assertDoesNotExist()
        compose.onNodeWithText("Public searches").assertDoesNotExist()
        compose.onNodeWithText("Searching now").assertDoesNotExist()
        val invitation = "Use a link or QR code"
        val list = compose.onNode(hasScrollToIndexAction())
        val card = compose.onNodeWithText(invitation).assertHasClickAction()
        assertTrue("The invitation should fit above navigation", card.getUnclippedBoundsInRoot().bottom <= 512.dp)
        capture(if (scale == 1f) "community-empty-compact" else "community-empty-large-type")
        if (scale > 1f) {
            compose.onNodeWithText("Adjust").performClick()
            list.performScrollToNode(hasText(invitation))
            capture("community-empty-expanded-text")
        }
        compose.onNodeWithText(invitation).assertIsDisplayed().performClick()
        list.performScrollToNode(hasText("Scan QR"))
        compose.onNodeWithText("Scan QR").assertIsDisplayed()
        compose.onNodeWithText("Paste link").assertIsDisplayed()
        compose.runOnIdle { assertTrue(requests.isEmpty()) }
    }

    @Test fun pastedInviteRequiresReviewAndClearsWhenSwitchingBackToPublic() {
        compose.setContent {
            SeedSeekerTheme {
                CommunityScreen(helper, false, onOpenEnvironments = {}, fetchLobby = { Result.success(emptyList()) })
            }
        }
        compose.onNodeWithText("No public hunts yet").assertIsDisplayed()
        capture("community-empty")
        compose.onNodeWithText("Share link").performClick()
        compose.runOnIdle {
            compose.activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(
                ClipData.newPlainText("Invite", CommunityLobby.joinLink("https://example.org", listings.first())))
        }
        compose.onNodeWithText("Paste link").performScrollTo().performClick()
        compose.onNodeWithText("Third-party host", substring = true).assertIsDisplayed()
        compose.onNodeWithText("#join=", substring = true).assertDoesNotExist()
        capture("invite")
        compose.onNodeWithText("Public").performScrollTo().performClick()
        compose.onNodeWithText("Share link").performClick()
        compose.onNodeWithText("Confirm share link").assertDoesNotExist()
        compose.onNodeWithText("Scan QR").performScrollTo().performClick()
        compose.onNodeWithText("Allow camera").assertIsDisplayed()
        compose.onNodeWithText("Pick image from gallery").assertIsDisplayed()
        capture("qr", true)
        compose.runOnIdle { assertTrue(requests.isEmpty()) }
    }
}
