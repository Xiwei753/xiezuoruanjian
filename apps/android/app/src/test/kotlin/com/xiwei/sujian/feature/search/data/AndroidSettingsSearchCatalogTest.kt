package com.xiwei.sujian.feature.search.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidSettingsSearchCatalogTest {
    @Test
    fun monetQueryReturnsAndroidOnlySettings() {
        val hits = AndroidSettingsSearchCatalog.hits("莫奈")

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
        assertTrue(AndroidSettingsSearchCatalog.hits("   ").isEmpty())
    }
}
