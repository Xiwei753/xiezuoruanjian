package com.xiwei.sujian.feature.search.data

import android.content.Context
import androidx.annotation.StringRes
import com.xiwei.sujian.R
import com.xiwei.sujian.feature.search.data.model.SearchHit
import com.xiwei.sujian.feature.search.data.model.SearchTarget
import java.util.Locale

/**
 * Android 本机设置项的搜索目录。
 *
 * 设备取色与配色是 Android 独有能力（Issue #1005），其设置键不能进入
 * Core 的跨端设置目录；Android 搜索页在本机补齐这些命中，保证设置页
 * 仍能搜到「动态取色 / 已保存配色」。
 */
internal object AndroidSettingsSearchCatalog {
    private data class Entry(
        val key: String,
        @StringRes val titleRes: Int,
        @StringRes val aliasesRes: Int,
        @StringRes val descriptionRes: Int,
        val section: String,
    )

    private val entries =
        listOf(
            Entry(
                key = "colorSource",
                titleRes = R.string.search_setting_color_source_title,
                aliasesRes = R.string.search_setting_color_source_aliases,
                descriptionRes = R.string.search_setting_color_source_description,
                section = SECTION_APPEARANCE,
            ),
            Entry(
                key = "dynamicColorEnabled",
                titleRes = R.string.search_setting_dynamic_color_title,
                aliasesRes = R.string.search_setting_dynamic_color_aliases,
                descriptionRes = R.string.search_setting_dynamic_color_description,
                section = SECTION_APPEARANCE,
            ),
            Entry(
                key = "selectedPaletteId",
                titleRes = R.string.search_setting_saved_palette_title,
                aliasesRes = R.string.search_setting_saved_palette_aliases,
                descriptionRes = R.string.search_setting_saved_palette_description,
                section = SECTION_APPEARANCE,
            ),
        )

    /** 设置命中只在“全部”或“设置”范围返回，避免混入正文/星图查询。 */
    fun acceptsScope(scope: String): Boolean = scope == SCOPE_ALL || scope == SCOPE_SETTING

    fun hits(
        context: Context,
        query: String,
    ): List<SearchHit> {
        val terms = query.lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotBlank() }
        if (terms.isEmpty()) return emptyList()
        val path = context.getString(R.string.search_setting_appearance_path)
        return entries
            .map { entry ->
                entry to
                    listOf(
                        context.getString(entry.titleRes),
                        context.getString(entry.aliasesRes),
                        context.getString(entry.descriptionRes),
                    )
            }
            .filter { (_, values) ->
                val haystack = values.joinToString(" ").lowercase(Locale.ROOT)
                terms.all { it in haystack }
            }
            .map { (entry, values) ->
                SearchHit(
                    objectId = "setting:local:${entry.key}",
                    title = values[0],
                    path = path,
                    summary = values[2],
                    field = SCOPE_SETTING,
                    scope = SCOPE_SETTING,
                    score = 1.0,
                    target =
                        SearchTarget(
                            settingKey = entry.key,
                            settingSection = entry.section,
                        ),
                )
            }
    }

    private const val SECTION_APPEARANCE = "appearance"
    private const val SCOPE_ALL = "all"
    private const val SCOPE_SETTING = "setting"
}
