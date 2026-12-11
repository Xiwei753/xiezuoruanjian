package com.xiwei.sujian.feature.search.data

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AndroidSettingsSearchCatalogTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    @Test
    fun monetQueryReturnsAndroidOnlySettings() {
        val hits = AndroidSettingsSearchCatalog.hits(context, "莫奈")

        assertEquals(
            listOf("colorSource", "dynamicColorEnabled"),
            hits.mapNotNull { it.target.settingKey },
        )
        assertTrue(hits.all { it.scope == "setting" && it.target.settingSection == "appearance" })
    }

    @Test
    fun catalogOnlyJoinsAllOrSettingScopes() {
        assertTrue(AndroidSettingsSearchCatalog.acceptsScope("all"))
        assertTrue(AndroidSettingsSearchCatalog.acceptsScope("setting"))
        assertFalse(AndroidSettingsSearchCatalog.acceptsScope("chapterBody"))
    }

    @Test
    fun emptyQueryReturnsNothing() {
        assertTrue(AndroidSettingsSearchCatalog.hits(context, "   ").isEmpty())
    }
}
