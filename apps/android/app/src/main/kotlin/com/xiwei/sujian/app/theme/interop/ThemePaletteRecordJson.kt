package com.xiwei.sujian.app.theme.interop

import com.google.gson.Gson
import com.google.gson.JsonObject
import com.google.gson.JsonParser
import com.xiwei.sujian.app.theme.model.ThemeColorScheme
import com.xiwei.sujian.app.theme.model.ThemePaletteRecord
import java.security.MessageDigest
import java.util.Locale
import kotlin.math.pow

/**
 * Android 本地调色板快照 JSON 编解码（Issue #1005）。
 *
 * 设备配色只留在当前 Android 设备，不再通过 Core 调色板目录跨端读写。
 * 新存储沿用旧 Core catalog 的 camelCase 结构，升级时可无转换导入旧快照；
 * 指纹算法也与旧 Core 保持一致，旧 `selectedPaletteId` 仍能定位到迁移后的记录。
 *
 * JSON 字段名必须在 encode/decode/canonical 三处保持一致；抽 48 个常量反而
 * 让字段映射更难对照。这里只豁免重复字面量，其余 detekt 规则照常检查。
 */
@Suppress("StringLiteralDuplication")
internal object ThemePaletteRecordJson {
    private val gson = Gson()

    fun encode(record: ThemePaletteRecord): String {
        val root =
            JsonObject().apply {
                addProperty("schemaVersion", record.schemaVersion.toInt())
                addProperty("paletteId", record.paletteId)
                addProperty("paletteFingerprint", record.paletteFingerprint)
                addProperty("source", record.source)
                addProperty("sourcePlatform", record.sourcePlatform)
                addProperty("sourceDeviceId", record.sourceDeviceId)
                addProperty("sourceDeviceClass", record.sourceDeviceClass)
                addProperty("capturedAtMs", record.capturedAtMs)
                addProperty("variant", record.variant)
                add("lightScheme", schemeToJson(record.lightScheme))
                add("darkScheme", schemeToJson(record.darkScheme))
            }
        return gson.toJson(root)
    }

    fun decode(json: String): ThemePaletteRecord? =
        try {
            val root = JsonParser.parseString(json).asJsonObject
            val light = root.getAsJsonObject("lightScheme") ?: return null
            val dark = root.getAsJsonObject("darkScheme") ?: return null
            ThemePaletteRecord(
                schemaVersion = root.intOrZero("schemaVersion").toUInt(),
                paletteId = root.stringOrEmpty("paletteId"),
                paletteFingerprint = root.stringOrEmpty("paletteFingerprint"),
                source = root.stringOrEmpty("source"),
                sourcePlatform = root.stringOrEmpty("sourcePlatform"),
                sourceDeviceId = root.stringOrEmpty("sourceDeviceId"),
                sourceDeviceClass = root.stringOrEmpty("sourceDeviceClass"),
                capturedAtMs = root.longOrZero("capturedAtMs"),
                variant = root.stringOrEmpty("variant"),
                lightScheme = schemeFromJson(light),
                darkScheme = schemeFromJson(dark),
            )
        } catch (_: Exception) {
            null
        }

    /** 与旧 Core 的 SHA-256(lightJson + darkJson) 取前 8 字节一致。 */
    fun fingerprint(
        light: ThemeColorScheme,
        dark: ThemeColorScheme,
    ): String {
        val digest = MessageDigest.getInstance("SHA-256")
        digest.update(canonicalSchemeJson(light).toByteArray(Charsets.UTF_8))
        digest.update(canonicalSchemeJson(dark).toByteArray(Charsets.UTF_8))
        val hash = digest.digest()
        return buildString(16) {
            for (index in 0 until 8) {
                append(String.format(Locale.ROOT, "%02x", hash[index]))
            }
        }
    }

    fun isRecordValid(record: ThemePaletteRecord): Boolean =
        record.schemaVersion > 0u &&
            record.paletteId.isNotEmpty() &&
            record.paletteFingerprint.isNotEmpty() &&
            isSchemeComplete(record.lightScheme) &&
            isSchemeComplete(record.darkScheme)

    private fun schemeToJson(scheme: ThemeColorScheme): JsonObject =
        JsonObject().apply {
            addProperty("primary", scheme.primary)
            addProperty("onPrimary", scheme.onPrimary)
            addProperty("primaryContainer", scheme.primaryContainer)
            addProperty("onPrimaryContainer", scheme.onPrimaryContainer)
            addProperty("inversePrimary", scheme.inversePrimary)
            addProperty("secondary", scheme.secondary)
            addProperty("onSecondary", scheme.onSecondary)
            addProperty("secondaryContainer", scheme.secondaryContainer)
            addProperty("onSecondaryContainer", scheme.onSecondaryContainer)
            addProperty("tertiary", scheme.tertiary)
            addProperty("onTertiary", scheme.onTertiary)
            addProperty("tertiaryContainer", scheme.tertiaryContainer)
            addProperty("onTertiaryContainer", scheme.onTertiaryContainer)
            addProperty("background", scheme.background)
            addProperty("onBackground", scheme.onBackground)
            addProperty("surface", scheme.surface)
            addProperty("onSurface", scheme.onSurface)
            addProperty("surfaceVariant", scheme.surfaceVariant)
            addProperty("onSurfaceVariant", scheme.onSurfaceVariant)
            addProperty("surfaceTint", scheme.surfaceTint)
            addProperty("surfaceDim", scheme.surfaceDim)
            addProperty("surfaceBright", scheme.surfaceBright)
            addProperty("surfaceContainerLowest", scheme.surfaceContainerLowest)
            addProperty("surfaceContainerLow", scheme.surfaceContainerLow)
            addProperty("surfaceContainer", scheme.surfaceContainer)
            addProperty("surfaceContainerHigh", scheme.surfaceContainerHigh)
            addProperty("surfaceContainerHighest", scheme.surfaceContainerHighest)
            addProperty("inverseSurface", scheme.inverseSurface)
            addProperty("inverseOnSurface", scheme.inverseOnSurface)
            addProperty("error", scheme.error)
            addProperty("onError", scheme.onError)
            addProperty("errorContainer", scheme.errorContainer)
            addProperty("onErrorContainer", scheme.onErrorContainer)
            addProperty("outline", scheme.outline)
            addProperty("outlineVariant", scheme.outlineVariant)
            addProperty("scrim", scheme.scrim)
            addProperty("primaryFixed", scheme.primaryFixed)
            addProperty("primaryFixedDim", scheme.primaryFixedDim)
            addProperty("onPrimaryFixed", scheme.onPrimaryFixed)
            addProperty("onPrimaryFixedVariant", scheme.onPrimaryFixedVariant)
            addProperty("secondaryFixed", scheme.secondaryFixed)
            addProperty("secondaryFixedDim", scheme.secondaryFixedDim)
            addProperty("onSecondaryFixed", scheme.onSecondaryFixed)
            addProperty("onSecondaryFixedVariant", scheme.onSecondaryFixedVariant)
            addProperty("tertiaryFixed", scheme.tertiaryFixed)
            addProperty("tertiaryFixedDim", scheme.tertiaryFixedDim)
            addProperty("onTertiaryFixed", scheme.onTertiaryFixed)
            addProperty("onTertiaryFixedVariant", scheme.onTertiaryFixedVariant)
        }

    private fun schemeFromJson(value: JsonObject): ThemeColorScheme =
        ThemeColorScheme(
            primary = value.stringOrEmpty("primary"),
            onPrimary = value.stringOrEmpty("onPrimary"),
            primaryContainer = value.stringOrEmpty("primaryContainer"),
            onPrimaryContainer = value.stringOrEmpty("onPrimaryContainer"),
            inversePrimary = value.stringOrEmpty("inversePrimary"),
            secondary = value.stringOrEmpty("secondary"),
            onSecondary = value.stringOrEmpty("onSecondary"),
            secondaryContainer = value.stringOrEmpty("secondaryContainer"),
            onSecondaryContainer = value.stringOrEmpty("onSecondaryContainer"),
            tertiary = value.stringOrEmpty("tertiary"),
            onTertiary = value.stringOrEmpty("onTertiary"),
            tertiaryContainer = value.stringOrEmpty("tertiaryContainer"),
            onTertiaryContainer = value.stringOrEmpty("onTertiaryContainer"),
            background = value.stringOrEmpty("background"),
            onBackground = value.stringOrEmpty("onBackground"),
            surface = value.stringOrEmpty("surface"),
            onSurface = value.stringOrEmpty("onSurface"),
            surfaceVariant = value.stringOrEmpty("surfaceVariant"),
            onSurfaceVariant = value.stringOrEmpty("onSurfaceVariant"),
            surfaceTint = value.stringOrEmpty("surfaceTint"),
            surfaceDim = value.stringOrEmpty("surfaceDim"),
            surfaceBright = value.stringOrEmpty("surfaceBright"),
            surfaceContainerLowest = value.stringOrEmpty("surfaceContainerLowest"),
            surfaceContainerLow = value.stringOrEmpty("surfaceContainerLow"),
            surfaceContainer = value.stringOrEmpty("surfaceContainer"),
            surfaceContainerHigh = value.stringOrEmpty("surfaceContainerHigh"),
            surfaceContainerHighest = value.stringOrEmpty("surfaceContainerHighest"),
            inverseSurface = value.stringOrEmpty("inverseSurface"),
            inverseOnSurface = value.stringOrEmpty("inverseOnSurface"),
            error = value.stringOrEmpty("error"),
            onError = value.stringOrEmpty("onError"),
            errorContainer = value.stringOrEmpty("errorContainer"),
            onErrorContainer = value.stringOrEmpty("onErrorContainer"),
            outline = value.stringOrEmpty("outline"),
            outlineVariant = value.stringOrEmpty("outlineVariant"),
            scrim = value.stringOrEmpty("scrim"),
            primaryFixed = value.stringOrEmpty("primaryFixed"),
            primaryFixedDim = value.stringOrEmpty("primaryFixedDim"),
            onPrimaryFixed = value.stringOrEmpty("onPrimaryFixed"),
            onPrimaryFixedVariant = value.stringOrEmpty("onPrimaryFixedVariant"),
            secondaryFixed = value.stringOrEmpty("secondaryFixed"),
            secondaryFixedDim = value.stringOrEmpty("secondaryFixedDim"),
            onSecondaryFixed = value.stringOrEmpty("onSecondaryFixed"),
            onSecondaryFixedVariant = value.stringOrEmpty("onSecondaryFixedVariant"),
            tertiaryFixed = value.stringOrEmpty("tertiaryFixed"),
            tertiaryFixedDim = value.stringOrEmpty("tertiaryFixedDim"),
            onTertiaryFixed = value.stringOrEmpty("onTertiaryFixed"),
            onTertiaryFixedVariant = value.stringOrEmpty("onTertiaryFixedVariant"),
        )

    private fun isSchemeComplete(scheme: ThemeColorScheme): Boolean =
        isHex(scheme.primary) &&
            isHex(scheme.onPrimary) &&
            isHex(scheme.background) &&
            isHex(scheme.onBackground) &&
            isHex(scheme.surface) &&
            isHex(scheme.onSurface) &&
            isHex(scheme.surfaceVariant) &&
            isHex(scheme.onSurfaceVariant) &&
            isReadablePair(scheme.onSurface, scheme.surface) &&
            isReadablePair(scheme.onBackground, scheme.background) &&
            isReadablePair(scheme.onSurfaceVariant, scheme.surface)

    private fun isHex(color: String): Boolean {
        val hex = color.removePrefix("#")
        return (hex.length == 6 || hex.length == 8) && hex.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' }
    }

    /**
     * 与旧 Core 调色板校验保持一致的 WCAG 对比度检查。
     * `#AARRGGBB` 与旧实现一样只取后 6 位 RGB。
     */
    private fun isReadablePair(
        foreground: String,
        background: String,
    ): Boolean {
        val foregroundLuminance = relativeLuminance(foreground) ?: return false
        val backgroundLuminance = relativeLuminance(background) ?: return false
        val lighter = maxOf(foregroundLuminance, backgroundLuminance)
        val darker = minOf(foregroundLuminance, backgroundLuminance)
        return (lighter + 0.05) / (darker + 0.05) >= MIN_READABLE_CONTRAST_RATIO
    }

    private fun relativeLuminance(color: String): Double? {
        val hex = color.removePrefix("#")
        val rgb =
            when (hex.length) {
                6 -> hex
                8 -> hex.substring(2)
                else -> return null
            }
        val red = rgb.substring(0, 2).toIntOrNull(16) ?: return null
        val green = rgb.substring(2, 4).toIntOrNull(16) ?: return null
        val blue = rgb.substring(4, 6).toIntOrNull(16) ?: return null
        return 0.2126 * linearizeChannel(red) +
            0.7152 * linearizeChannel(green) +
            0.0722 * linearizeChannel(blue)
    }

    private fun linearizeChannel(channel: Int): Double {
        val normalized = channel / 255.0
        return if (normalized <= 0.04045) {
            normalized / 12.92
        } else {
            ((normalized + 0.055) / 1.055).pow(2.4)
        }
    }

    private const val MIN_READABLE_CONTRAST_RATIO = 3.0

    /**
     * 手写字段顺序，保证与 Rust serde 生成的紧凑 camelCase JSON 一致；
     * Gson 的 JsonObject 不保证 key 顺序，不能用于指纹计算。
     */
    private fun canonicalSchemeJson(scheme: ThemeColorScheme): String =
        buildString {
            append('{')
            appendField("primary", scheme.primary, first = true)
            appendField("onPrimary", scheme.onPrimary)
            appendField("primaryContainer", scheme.primaryContainer)
            appendField("onPrimaryContainer", scheme.onPrimaryContainer)
            appendField("inversePrimary", scheme.inversePrimary)
            appendField("secondary", scheme.secondary)
            appendField("onSecondary", scheme.onSecondary)
            appendField("secondaryContainer", scheme.secondaryContainer)
            appendField("onSecondaryContainer", scheme.onSecondaryContainer)
            appendField("tertiary", scheme.tertiary)
            appendField("onTertiary", scheme.onTertiary)
            appendField("tertiaryContainer", scheme.tertiaryContainer)
            appendField("onTertiaryContainer", scheme.onTertiaryContainer)
            appendField("background", scheme.background)
            appendField("onBackground", scheme.onBackground)
            appendField("surface", scheme.surface)
            appendField("onSurface", scheme.onSurface)
            appendField("surfaceVariant", scheme.surfaceVariant)
            appendField("onSurfaceVariant", scheme.onSurfaceVariant)
            appendField("surfaceTint", scheme.surfaceTint)
            appendField("surfaceDim", scheme.surfaceDim)
            appendField("surfaceBright", scheme.surfaceBright)
            appendField("surfaceContainerLowest", scheme.surfaceContainerLowest)
            appendField("surfaceContainerLow", scheme.surfaceContainerLow)
            appendField("surfaceContainer", scheme.surfaceContainer)
            appendField("surfaceContainerHigh", scheme.surfaceContainerHigh)
            appendField("surfaceContainerHighest", scheme.surfaceContainerHighest)
            appendField("inverseSurface", scheme.inverseSurface)
            appendField("inverseOnSurface", scheme.inverseOnSurface)
            appendField("error", scheme.error)
            appendField("onError", scheme.onError)
            appendField("errorContainer", scheme.errorContainer)
            appendField("onErrorContainer", scheme.onErrorContainer)
            appendField("outline", scheme.outline)
            appendField("outlineVariant", scheme.outlineVariant)
            appendField("scrim", scheme.scrim)
            appendField("primaryFixed", scheme.primaryFixed)
            appendField("primaryFixedDim", scheme.primaryFixedDim)
            appendField("onPrimaryFixed", scheme.onPrimaryFixed)
            appendField("onPrimaryFixedVariant", scheme.onPrimaryFixedVariant)
            appendField("secondaryFixed", scheme.secondaryFixed)
            appendField("secondaryFixedDim", scheme.secondaryFixedDim)
            appendField("onSecondaryFixed", scheme.onSecondaryFixed)
            appendField("onSecondaryFixedVariant", scheme.onSecondaryFixedVariant)
            appendField("tertiaryFixed", scheme.tertiaryFixed)
            appendField("tertiaryFixedDim", scheme.tertiaryFixedDim)
            appendField("onTertiaryFixed", scheme.onTertiaryFixed)
            appendField("onTertiaryFixedVariant", scheme.onTertiaryFixedVariant)
            append('}')
        }

    private fun StringBuilder.appendField(
        name: String,
        value: String,
        first: Boolean = false,
    ) {
        if (!first) append(',')
        append(quoteJson(name))
        append(':')
        append(quoteJson(value))
    }

    private fun JsonObject.stringOrEmpty(name: String): String =
        get(name)?.takeIf { it.isJsonPrimitive }?.asString ?: ""

    private fun JsonObject.intOrZero(name: String): Int = get(name)?.takeIf { it.isJsonPrimitive }?.asInt ?: 0

    private fun JsonObject.longOrZero(name: String): Long = get(name)?.takeIf { it.isJsonPrimitive }?.asLong ?: 0L

    private fun quoteJson(value: String): String =
        buildString(value.length + 2) {
            append('"')
            for (character in value) {
                when (character) {
                    '"' -> append("\\\"")
                    '\\' -> append("\\\\")
                    '\b' -> append("\\b")
                    '\u000C' -> append("\\f")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    '\t' -> append("\\t")
                    else ->
                        if (character < ' ') {
                            append("\\u")
                            append(character.code.toString(16).padStart(4, '0'))
                        } else {
                            append(character)
                        }
                }
            }
            append('"')
        }
}
