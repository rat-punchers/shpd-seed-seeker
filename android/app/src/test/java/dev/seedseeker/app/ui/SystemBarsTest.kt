// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.Intent
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.core.view.WindowCompat
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.MainActivity
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import dev.seedseeker.app.ui.theme.enableSeedSeekerBars
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowDialog

private fun assertLightIcons(window: Window) {
    val controller = WindowCompat.getInsetsController(window, window.decorView)
    assertFalse("Status icons need a dark background", controller.isAppearanceLightStatusBars)
    assertFalse("Navigation icons need a dark background", controller.isAppearanceLightNavigationBars)
}

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [36])
class SystemBarsTest {
    @Test @Config(qualifiers = "notnight")
    fun android16LightSystemKeepsLightIconsOnReturn() = verifyActivity()

    @Test @Config(qualifiers = "night")
    fun android16DarkSystemKeepsLightIconsOnReturn() = verifyActivity()

    private fun verifyActivity() {
        val intent = Intent().putExtra("fake_latest_version", BuildConfig.VERSION_NAME)
        val controller = Robolectric.buildActivity(MainActivity::class.java, intent).create().start().resume()
        try {
            val activity = controller.get()
            val window = activity.window
            assertLightIcons(window)
            // Model a stale appearance when another window gives focus back.
            activity.onWindowFocusChanged(false)
            WindowCompat.getInsetsController(window, window.decorView).apply {
                isAppearanceLightStatusBars = true
                isAppearanceLightNavigationBars = true
                assertTrue(isAppearanceLightStatusBars)
                assertTrue(isAppearanceLightNavigationBars)
            }
            activity.onWindowFocusChanged(true)
            assertLightIcons(window)
        } finally {
            controller.pause().stop().destroy()
        }
    }
}

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w412dp-h915dp-notnight-xhdpi")
class SheetSystemBarsTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun presetsKeepLightIconsOnTheSheetWindow() {
        compose.runOnUiThread { compose.activity.enableSeedSeekerBars() }
        compose.setContent {
            SeedSeekerTheme { PresetsDialog(emptyList(), {}, {}, {}, {}) }
        }
        compose.runOnIdle {
            assertLightIcons(requireNotNull(ShadowDialog.getLatestDialog().window))
            assertLightIcons(compose.activity.window)
        }
    }
}
