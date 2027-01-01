// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.seedseeker.app.ui.OpenEnvironmentsRequest
import dev.seedseeker.app.ui.SeedFinderApp
import dev.seedseeker.app.ui.SharedLink
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import dev.seedseeker.app.ui.theme.enableSeedSeekerBars
import dev.seedseeker.app.ui.theme.useLightBarIcons

class MainActivity : ComponentActivity() {
    private var sharedLink by mutableStateOf<SharedLink?>(null)
    private var openEnvironments by mutableStateOf<OpenEnvironmentsRequest?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableSeedSeekerBars()
        // Debug-only test hook for the update dialog:
        //   adb shell am start -n dev.seedseeker.unofficial.debug/dev.seedseeker.app.MainActivity \
        //       --es fake_latest_version 9.9.9
        val fakeLatestVersion =
            if (BuildConfig.DEBUG) intent.getStringExtra("fake_latest_version") else null
        sharedLink = intent?.dataString?.let(::SharedLink)
        val launchedFromHistory = intent != null && (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0
        if (savedInstanceState == null && !launchedFromHistory && intent?.getBooleanExtra(HelperService.EXTRA_OPEN_ENVIRONMENTS, false) == true) {
            openEnvironments = OpenEnvironmentsRequest()
        }
        setContent {
            SeedSeekerTheme {
                val app = application as SeedSeekerApplication
                SeedFinderApp(
                    app.engine,
                    app.searchController,
                    fakeLatestVersion,
                    sharedLink,
                    helperSession = app.helperSession,
                    guildSession = app.guildSession,
                    openEnvironmentsRequest = openEnvironments,
                )
            }
        }
    }

    override fun onStart() {
        super.onStart()
        val app = application as SeedSeekerApplication
        if (!app.helperSession.status.helping && !app.guildSession.status.active) app.searchController.onVisible()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        // A dialog or an app switch can return a light-system appearance to our dark window.
        if (hasFocus) window.useLightBarIcons()
    }

    // App Links and notification taps while the singleTask activity is already
    // running arrive here instead of onCreate.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        sharedLink = intent.dataString?.let(::SharedLink)
        if (intent.getBooleanExtra(HelperService.EXTRA_OPEN_ENVIRONMENTS, false)) {
            openEnvironments = OpenEnvironmentsRequest()
        }
    }
}
