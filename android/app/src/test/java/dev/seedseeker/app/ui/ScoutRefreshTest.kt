// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import android.content.Context
import androidx.activity.ComponentActivity
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import dev.seedseeker.app.BuildConfig
import dev.seedseeker.app.catalog.ItemCatalog
import dev.seedseeker.app.catalog.PackagedCatalog
import dev.seedseeker.app.engine.DemoNativeSeedFinder
import dev.seedseeker.app.engine.NativeSeedFinder
import dev.seedseeker.app.engine.ScoutMatches
import dev.seedseeker.app.model.*
import dev.seedseeker.app.ui.theme.SeedSeekerTheme
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(ScoutRobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w412dp-h1000dp-xhdpi")
class ScoutRefreshTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()
    init { PackagedCatalog.install() }

    @Test fun trinketRefreshPublishesNewLootAndItsMarksInTheSameFrame() {
        val preferences = compose.activity.getSharedPreferences(SETTINGS_PREFERENCES, Context.MODE_PRIVATE)
        val wand = requireNotNull(ItemCatalog.findById("wand_frost"))
        PresetStorage(preferences).saveCurrentQuery(PresetQuery(listOf(ItemRequirement(1, wand, 0, upgradeMatch = UpgradeMatch.ANY))))
        val offers = listOf("rat_skull", "salt_cube", "cracked_spyglass", "mimic_tooth")
            .map { requireNotNull(ItemCatalog.findById(it)) }
        val matching = CountDownLatch(1)
        val release = CountDownLatch(1)
        val engine = object : NativeSeedFinder by DemoNativeSeedFinder() {
            override fun scoutSelectedSeed(seed: String, challenges: Int, query: SearchRequest?, trinket: String?): ScoutWorld {
                val items = (offers + wand).map {
                    ScoutItem(
                        it, 1, 0, null, false, source = if (it != wand) ScoutItemSource.HEAP
                            else if (trinket == "mimic_tooth") ScoutItemSource.MIMIC else ScoutItemSource.CHEST,
                        accessibility = ScoutAccessibility.Independent,
                    )
                }
                return ScoutWorld(seed, items, emptyList(), RingGems.CATALOG, offers, selectedTrinket = trinket)
            }

            override fun scoutSelectedMatches(
                seed: String, challenges: Int, request: SearchRequest, query: SearchRequest?, trinket: String?,
            ): ScoutMatches {
                if (trinket == "mimic_tooth") {
                    matching.countDown()
                    check(release.await(15, TimeUnit.SECONDS))
                }
                return ScoutMatches(setOf(offers.size), 1, 1)
            }
        }
        compose.setContent {
            val scope = rememberCoroutineScope()
            val controller = remember {
                SearchController(engine, object : SearchCheckpointStore {
                    override fun load() = SearchSnapshot()
                    override fun save(snapshot: SearchSnapshot) {}
                }, scope, GpuController(engine, GpuPreference(preferences), scope), startService = {})
            }
            SeedSeekerTheme { SeedFinderApp(engine, controller, fakeLatestVersion = BuildConfig.VERSION_NAME) }
        }
        compose.onNodeWithText("Scout").performClick()
        compose.onNodeWithTag("scout-run-field").performTextInput("AAAAAAAAA")
        compose.onNodeWithText("Scout seed").performClick()
        fun awaitText(label: String) {
            compose.waitUntil(10_000) { compose.onAllNodesWithText(label).fetchSemanticsNodes().isNotEmpty() }
        }
        awaitText("match")
        compose.onNodeWithText("Chest").assertIsDisplayed()
        try {
            compose.onNodeWithText("Mimic Tooth").performClick()
            compose.waitUntil(10_000) { matching.count == 0L }
            compose.onNodeWithText("Chest").assertIsDisplayed()
            compose.onNodeWithText("match").assertIsDisplayed()
            compose.onNodeWithText("Mimic").assertDoesNotExist()
        } finally {
            release.countDown()
        }
        awaitText("Mimic")
        compose.onNodeWithText("match").assertIsDisplayed()
        compose.onNodeWithText("Mimic Tooth").assertIsSelected()
    }
}
