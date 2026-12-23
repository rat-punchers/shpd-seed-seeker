// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.content.Context
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.GpuMode
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.model.GpuPreference
import dev.seedseeker.app.ui.SETTINGS_PREFERENCES
import dev.seedseeker.app.ui.ScoutRobolectricTestRunner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

/** By the time anything can resume a search, the engine knows the saved GPU choice and where its marker goes. */
@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35])
class SeedSeekerApplicationTest {
    private val app get() = RuntimeEnvironment.getApplication() as RecordingApplication

    @Test @Config(application = RecordingApplication::class)
    fun launchConfiguresTheGpuOnByDefaultWithAPrivateDirectory() {
        assertEquals(listOf(app.noBackupFilesDir.path to GpuMode.AUTO), app.configured)
        assertTrue(File(checkNotNull(app.configured.single().first)).isDirectory)
    }

    @Test @Config(application = GpuOffApplication::class)
    fun launchKeepsTheGpuOffWhenTheUserTurnedItOff() {
        assertEquals(listOf(GpuMode.OFF), app.configured.map { it.second })
    }

    @Test @Config(application = BrokenGpuApplication::class)
    fun aFailingEngineCallDoesNotStopTheLaunch() {
        assertTrue(app.launched)
    }

    open class RecordingApplication : SeedSeekerApplication() {
        val configured = mutableListOf<Pair<String?, GpuMode>>()
        var launched = false
        internal override val engine: NativeSeedFinder = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun gpuConfigure(stateDir: String?, mode: GpuMode) = configure(stateDir, mode)
        }
        protected open fun configure(stateDir: String?, mode: GpuMode) { configured += stateDir to mode }
        override fun onCreate() {
            super.onCreate()
            launched = true
        }
    }

    class GpuOffApplication : RecordingApplication() {
        override fun onCreate() {
            GpuPreference(getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)).saveEnabled(false)
            super.onCreate()
        }
    }

    class BrokenGpuApplication : RecordingApplication() {
        override fun configure(stateDir: String?, mode: GpuMode): Unit = throw UnsatisfiedLinkError("gpuConfigure")
    }
}
