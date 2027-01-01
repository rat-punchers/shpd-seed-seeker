// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui.theme

import android.os.Build
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowCompat

/** The app stays dark even when the device is set to light mode. */
internal fun ComponentActivity.enableSeedSeekerBars() {
    // Legacy button navigation has no automatic contrast protection.
    val navigationScrim = if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
        0xFF23262F.toInt()
    } else android.graphics.Color.TRANSPARENT
    enableEdgeToEdge(
        statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        navigationBarStyle = SystemBarStyle.dark(navigationScrim),
    )
}

/** "Light" in the platform API describes the background, so false requests bright icons. */
internal fun Window.useLightBarIcons() {
    WindowCompat.getInsetsController(this, decorView).apply {
        isAppearanceLightStatusBars = false
        isAppearanceLightNavigationBars = false
    }
}
