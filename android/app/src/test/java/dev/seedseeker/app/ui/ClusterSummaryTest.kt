// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.graphics.Bitmap
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import kotlinx.coroutines.Dispatchers

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "en-rUS-w412dp-h915dp-xhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ClusterSummaryTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private fun host(fake: FakeController) {
        val helper = HelperSession(8, Dispatchers.Unconfined, "Pixel") { error("Unexpected helper request") }
        compose.setContent { SeedSeekerTheme { EnvironmentsSheet(helper, fake.session, false) {} } }
        compose.onNodeWithText("Start hosting").performScrollTo().performClick()
        compose.onNodeWithText(if (fake.searching) "Distributed search" else "Hosting cluster").assertIsDisplayed()
    }

    private fun capture(name: String, dialog: Boolean = true) {
        if (System.getenv("SEEDSEEKER_SHOWCASE") != "1") return
        val window = if (dialog) requireNotNull(ShadowDialog.getLatestDialog().window) else compose.activity.window
        val shot = compose.captureWindow(window)
        val output = File("build/outputs/showcase/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { shot.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test fun idleHostDoesNotRepeatTheEmptyCountersForThisDevice() {
        host(FakeController().apply {
            peer = null
            total = ScanMetrics()
            device = ScanMetrics()
        })
        compose.onAllNodesWithText("Seeds/s").assertCountEquals(1)
        compose.onNodeWithText("Helpers (0)").assertIsDisplayed()
        capture("hosting-idle")
    }

    @Test fun activeHostShowsAllThreeSetsOfCounts() {
        host(FakeController().apply {
            searching = true
            device = ScanMetrics(18_704, 5, 410.0)
            total = ScanMetrics(53_924, 12, 849.0)
            peer?.put("tested", 35_220)?.put("matches", 7)?.put("rate", 439.0)
        })
        compose.onNodeWithText("53,924").assertIsDisplayed()
        compose.onNodeWithText("18,704").assertIsDisplayed()
        capture("hosting-active")
        compose.onNodeWithText("35,220").performScrollTo().assertIsDisplayed()
        compose.onAllNodesWithText("Seeds/s").assertCountEquals(3)
    }

    @Test fun idleClusterShowsThreeAlignedTotalsAndWhereToStart() {
        compose.setContent {
            SeedSeekerTheme { ClusterSummary(ControllerStatus(state = ControllerState.ONLINE, hosting = true)) }
        }
        val labels = listOf("Seeds/s", "Tested", "Matches").map {
            compose.onNodeWithText(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(labels.zipWithNext().all { (a, b) -> a.top == b.top && a.right < b.left })
        compose.onNodeWithText("Start a search", substring = true).assertIsDisplayed()
        compose.onNodeWithText("Scan speed by source").assertDoesNotExist()
    }

    @Test @Config(qualifiers = "en-rUS-w320dp-h640dp-xhdpi", fontScale = 1.4f)
    fun narrowScreenKeepsLargeCountsPairedWithTheirLabels() {
        compose.setContent {
            SeedSeekerTheme {
                ClusterSummary(ControllerStatus(
                    state = ControllerState.ONLINE, searching = true,
                    total = ScanMetrics(5_429_503_679_476L, 1_024, 442.75),
                    device = ScanMetrics(5_429_503_679_476L, 1_024, 442.75),
                ))
            }
        }
        val tested = compose.onNode(hasText("Tested") and hasText("5,429,503,679,476")).assertIsDisplayed()
        val matches = compose.onNode(hasText("Matches") and hasText("1,024")).assertIsDisplayed()
        assertTrue(tested.fetchSemanticsNode().boundsInRoot.bottom < matches.fetchSemanticsNode().boundsInRoot.top)
        capture("cluster-large-text", dialog = false)
    }
}
