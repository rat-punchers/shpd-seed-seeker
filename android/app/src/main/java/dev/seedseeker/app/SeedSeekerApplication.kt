// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app

import android.app.Application
import android.content.Context
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.engine.EngineInfo
import dev.seedseeker.app.engine.GpuMode
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.engine.NativeSeedFinderFactory
import dev.seedseeker.app.model.GpuPreference
import dev.seedseeker.app.ui.FileSearchCheckpointStore
import dev.seedseeker.app.ui.GpuController
import dev.seedseeker.app.ui.GuildSession
import dev.seedseeker.app.ui.HelperSession
import dev.seedseeker.app.ui.SETTINGS_PREFERENCES
import dev.seedseeker.app.ui.SearchController
import dev.seedseeker.app.ui.VolunteerSchedulePreference
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import java.io.File

open class SeedSeekerApplication : Application() {
    internal open val engine: NativeSeedFinder by lazy { NativeSeedFinderFactory.create() }
    private val gpuPreference by lazy {
        GpuPreference(getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE))
    }
    internal open val searchController by lazy {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        SearchController(
            engine,
            FileSearchCheckpointStore(File(noBackupFilesDir, "search-session.json"),
                "${BuildConfig.VERSION_CODE}:${EngineInfo.shpdCommit}:${BuildConfig.USE_DEMO_ENGINE}"),
            scope,
            GpuController(engine, gpuPreference, scope),
            startService = { SearchService.start(this) },
        )
    }
    internal open val helperSession by lazy {
        HelperSession(startService = { HelperService.start(this) })
    }
    internal open val guildSession by lazy {
        GuildSession(
            preference = VolunteerSchedulePreference(getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)),
            startService = { HelperService.start(this) },
        )
    }

    override fun onCreate() {
        super.onCreate()
        // The item catalog is parsed from the packaged asset. Binding it here,
        // rather than in an Activity, means every entry point into the process
        // (launcher, App Link, anything added later) finds it already in place.
        ItemCatalog.install { path -> assets.open(path) }
        configureGpu()
    }

    /**
     * Here because it must precede every search, and Android can restart SearchService, which
     * resumes one, without an Activity. The engine leaves the GPU alone until this is called, so
     * a failure only means searching with the CPU.
     */
    private fun configureGpu() {
        val stateDir = runCatching { noBackupFilesDir.apply { mkdirs() }.takeIf { it.isDirectory } }.getOrNull()
        runCatching {
            engine.gpuConfigure(stateDir?.path, if (gpuPreference.isEnabled()) GpuMode.AUTO else GpuMode.OFF)
        }
    }
}
