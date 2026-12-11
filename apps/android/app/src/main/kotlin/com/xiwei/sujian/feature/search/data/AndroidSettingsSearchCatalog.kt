package com.xiwei.sujian.feature.search.data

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
        val title: String,
        val aliases: String,
        val description: String,
        val section: String,
    )

    private val entries =
        listOf(
            Entry(
                key = "colorSource",
                title = "颜色来源",
                aliases = "配色 动态取色 内置主题 莫奈 monet dynamic color 壁纸 color source",
                description = "选择 Android 动态取色或内置主题配色",
                section = "appearance",
            ),
            Entry(
                key = "dynamicColorEnabled",
                title = "动态取色",
                aliases = "莫奈 monet 壁纸 dynamic color android dynamic material you",
                description = "根据 Android 系统壁纸生成界面配色（仅本机）",
                section = "appearance",
            ),
            Entry(
                key = "selectedPaletteId",
                title = "已保存配色",
                aliases = "调色板 主题 palette saved palette",
                description = "选择本机保存的配色方案",
                section = "appearance",
            ),
        )

    /** 设置命中只在“全部”或“设置”范围返回，避免混入正文/星图查询。 */
    fun acceptsScope(scope: String): Boolean = scope == "all" || scope == "setting"

    fun hits(query: String): List<SearchHit> {
        val terms = query.lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotBlank() }
        if (terms.isEmpty()) return emptyList()
        return entries
            .filter { entry ->
                val haystack =
                    "${entry.title} ${entry.aliases} ${entry.description}"
                        .lowercase(Locale.ROOT)
                terms.all { it in haystack }
            }
            .map { entry ->
                SearchHit(
                    objectId = "setting:local:${entry.key}",
                    title = entry.title,
                    path = "设置 / 外观",
                    summary = entry.description,
                    field = "setting",
                    scope = "setting",
                    score = 1.0,
                    target =
                        SearchTarget(
                            settingKey = entry.key,
                            settingSection = entry.section,
                        ),
                )
            }
    }
}
