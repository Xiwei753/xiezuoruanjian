// ─── Core Wire Decoders ───
// Issue #753：Harmony 侧运行时数据解码。
//
// decoder 只认 Core 的 canonical camelCase DTO，不兼容页面私有别名。
// 发现契约不一致（字段缺失、类型错误）直接返回 `{ ok: false, error }`，
// Bridge 层据此构造 `SCHEMA_MISMATCH` ResultEnvelope，阻止 undefined 流到 UI。
//
// 设计原则：
// 1. Core DTO 是唯一数据结构，decoder 逐字段校验类型和存在性。
// 2. 不做 `as T` 整体强转——那是导致闪退的根因（字段不匹配时 as 不报错，
//    实际是 undefined，UI 访问 undefined 属性就崩）。
// 3. 必填字段缺失或类型错误 → 返回 error；可选字段缺失 → 赋 undefined。
// 4. 嵌套对象递归 decode；数组逐元素 decode。

import { LocalSettings, SyncableSettings, ThemeColorSchemeDto, BuiltinThemeDto } from '../dto/SettingsDtos'
import { DateRange, Project, ProjectSummary, Volume, ChapterMeta, ChapterContent, ChapterSaveReceipt, ChapterVersion, ProjectTree, VolumeTree, ProjectStats, ProjectWritingLifetimeStats, WritingStats, SpeedCurve, SpeedCurvePoint, CurrentWritingSpeed } from '../dto/ProjectDtos'
import { WritingStatsExplorer, WritingStatsLifetime, WritingStatsPeriodCard, WritingStatsSelectedPeriod, WritingStatsRecord, WritingStatsRecords, WritingStatsTrend, WritingStatsTrendPoint, WritingStatsHeatmap, WritingStatsHeatmapDay, ContributionCounts, ContributionActorStats, ContributionObjectTypeStats, ContributionDayStats, ContributionDeviceStats, ContributionStats, StarMapStatsSummary, StarMapStatsRecord } from '../dto/StatsDtos'
import { StarMapMeta, StarMapGraph, StarMapNode, StarMapEdge, StarMapEmbed, StarMapLink, StarMapPoint, StarMapNodeStyle, NodeType, EdgeKind, CreateStarmapChildEmbedResult } from '../dto/StarMapDtos'
import { SyncConfig, SyncState, SyncConflict, SyncResult, SyncDiagnosticsResult, FullSyncResult, FullSyncTargetResult, FullSyncDryRunResult, FullSyncTargetPlan, SyncPlan, FullSyncDiagnosticsResult, ProviderConfig, ProviderSecrets, SyncSecrets, FullSyncState, FullSyncReport, FullSyncReportFailure, AllSyncConflictEntry, SyncConflictPreview } from '../dto/SyncDtos'
import { RecentEdit, AppSummary } from '../dto/ResultEnvelope'
import { SearchResultPage, SearchResult, SearchTarget, SearchField, SearchScope } from '../dto/SearchDtos'

// ─── Decode Result ───

export interface DecodeResult<T> {
  ok: boolean
  value?: T
  error?: string
}

function ok<T>(value: T): DecodeResult<T> {
  return { ok: true, value: value }
}

function err<T>(message: string): DecodeResult<T> {
  return { ok: false, error: message }
}

// ─── Field Access Helpers ───
// null = 必填字段缺失或类型错误；undefined = 可选字段缺失。

function reqStr(obj: Object, key: string): string | null {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (typeof v === 'string') { return v }
  return null
}

function reqNum(obj: Object, key: string): number | null {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (typeof v === 'number') { return v }
  return null
}

function reqBool(obj: Object, key: string): boolean | null {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (typeof v === 'boolean') { return v }
  return null
}

function reqObj(obj: Object, key: string): Object | null {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (typeof v === 'object' && v !== null && !Array.isArray(v)) { return v }
  return null
}

// 可选对象字段。对应 Core 侧 `#[serde(default, skip_serializing_if = "Option::is_none")]`：
// canonical wire 只有两种合法情况——键不存在（合法缺省 → undefined）或键存在且为对象。
// 键存在但值为 null / 字符串 / 数字 / 数组都属于契约错误，返回 err 让 Bridge 层报
// SCHEMA_MISMATCH，不再把显式 null 静默吞成 undefined（Issue #753 评论 5815903726）。
function optObj(obj: Object, key: string): DecodeResult<Object | undefined> {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (v === undefined) { return ok<Object | undefined>(undefined) }
  if (v !== null && typeof v === 'object' && !Array.isArray(v)) { return ok<Object | undefined>(v) }
  return err<Object | undefined>(`${key}: expected object or absent, got ${v === null ? 'null' : typeof v}`)
}

function reqArray(obj: Object, key: string): Array<Object> | null {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (Array.isArray(v)) { return v as Array<Object> }
  return null
}

// ─── Nullable Field Helpers ───
// Core 侧 `Option<T>` 未标 `skip_serializing_if` 时，该键一定出现，值是 `T` 或 `null`。
// 这类字段在 ArkTS interface 上写 `T | null`，必须用 null* 取值：
// 用 opt* 会得到 undefined，赋给 `T | null` 就丢失了 null 语义，UI 读出来是空。
//
// 三态语义（Issue #753 评论 5814008597 问题 4）：
// - 键不存在（v === undefined）→ err('key missing')：契约不一致，上层报 SCHEMA_MISMATCH。
// - 键存在且为 null（v === null）→ ok(null)：合法的空值。
// - 键存在且为目标类型 → ok(value)。
// - 键存在但类型错误 → err('type error')：契约不一致。

function nullStr(obj: Object, key: string): DecodeResult<string | null> {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (v === undefined) { return err<string | null>(`${key} missing`) }
  if (v === null) { return ok<string | null>(null) }
  if (typeof v === 'string') { return ok<string | null>(v) }
  return err<string | null>(`${key}: expected string, got ${typeof v}`)
}

function nullNum(obj: Object, key: string): DecodeResult<number | null> {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (v === undefined) { return err<number | null>(`${key} missing`) }
  if (v === null) { return ok<number | null>(null) }
  if (typeof v === 'number') { return ok<number | null>(v) }
  return err<number | null>(`${key}: expected number, got ${typeof v}`)
}

function nullObj(obj: Object, key: string): DecodeResult<Object | null> {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (v === undefined) { return err<Object | null>(`${key} missing`) }
  if (v === null) { return ok<Object | null>(null) }
  if (typeof v === 'object' && !Array.isArray(v)) { return ok<Object | null>(v) }
  return err<Object | null>(`${key}: expected object, got ${typeof v}`)
}

function nullArray(obj: Object, key: string): DecodeResult<Array<Object> | null> {
  const rec = obj as Record<string, Object>
  const v: Object | undefined = rec[key]
  if (v === undefined) { return err<Array<Object> | null>(`${key} missing`) }
  if (v === null) { return ok<Array<Object> | null>(null) }
  if (Array.isArray(v)) { return ok<Array<Object> | null>(v as Array<Object>) }
  return err<Array<Object> | null>(`${key}: expected array, got ${typeof v}`)
}

// 非空 `string[]` 字段：Core 恒发该键，任一元素不是字符串都算契约不一致。
function reqStrArray(obj: Object, key: string): string[] | null {
  const arr: Array<Object> | null = reqArray(obj, key)
  if (arr === null) { return null }
  const out: string[] = []
  for (let i = 0; i < arr.length; i++) {
    const v: Object = arr[i]
    if (typeof v !== 'string') { return null }
    out.push(v as string)
  }
  return out
}

// ─── Generic Array Decoder ───

export function decodeArray<T>(data: Object, decodeItem: (item: Object) => DecodeResult<T>, typeName: string): DecodeResult<T[]> {
  if (!Array.isArray(data)) { return err<T[]>(`expected array for ${typeName}`) }
  const src: Array<Object> = data as Array<Object>
  const arr: T[] = []
  for (let i = 0; i < src.length; i++) {
    const itemR: DecodeResult<T> = decodeItem(src[i])
    if (!itemR.ok || itemR.value === undefined) {
      return err<T[]>(`${typeName}[${i}]: ${itemR.error ?? 'decode failed'}`)
    }
    arr.push(itemR.value)
  }
  return ok<T[]>(arr)
}

// ─── Nullable Nested DTO Decoder ───
// Core 侧 `Option<Dto>` 未标 skip_serializing_if 时，键一定出现：值为对象或 null。
// 值为 null 时直接返回 null，不调用子 decoder —— 这样嵌套 DTO 也不会把 undefined 漏给 UI。

export function decodeOptional<T>(data: Object, key: string, decodeItem: (item: Object) => DecodeResult<T>): DecodeResult<T | null> {
  const innerR: DecodeResult<Object | null> = nullObj(data, key)
  if (!innerR.ok || innerR.value === undefined) { return err<T | null>(`${key}: ${innerR.error ?? 'decode failed'}`) }
  if (innerR.value === null) { return ok<T | null>(null) }
  const decoded: DecodeResult<T> = decodeItem(innerR.value)
  if (!decoded.ok || decoded.value === undefined) {
    return err<T | null>(decoded.error ?? 'decode failed')
  }
  return ok<T | null>(decoded.value)
}

// ─── Settings Decoders ───

export function decodeLocalSettings(data: Object): DecodeResult<LocalSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<LocalSettings>('LocalSettings: expected object')
  }
  const appearanceMode: string | null = reqStr(data, 'appearanceMode')
  if (appearanceMode === null) { return err<LocalSettings>('LocalSettings.appearanceMode missing or not string') }
  const colorSource: string | null = reqStr(data, 'colorSource')
  if (colorSource === null) { return err<LocalSettings>('LocalSettings.colorSource missing or not string') }
  const dynamicColorEnabled: boolean | null = reqBool(data, 'dynamicColorEnabled')
  if (dynamicColorEnabled === null) { return err<LocalSettings>('LocalSettings.dynamicColorEnabled missing or not boolean') }
  const selectedBuiltinThemeId: string | null = reqStr(data, 'selectedBuiltinThemeId')
  if (selectedBuiltinThemeId === null) { return err<LocalSettings>('LocalSettings.selectedBuiltinThemeId missing or not string') }
  const selectedPaletteId: string | null = reqStr(data, 'selectedPaletteId')
  if (selectedPaletteId === null) { return err<LocalSettings>('LocalSettings.selectedPaletteId missing or not string') }
  const autoSaveEnabled: boolean | null = reqBool(data, 'autoSaveEnabled')
  if (autoSaveEnabled === null) { return err<LocalSettings>('LocalSettings.autoSaveEnabled missing or not boolean') }
  const editorFontSize: number | null = reqNum(data, 'editorFontSize')
  if (editorFontSize === null) { return err<LocalSettings>('LocalSettings.editorFontSize missing or not number') }
  const editorLineSpacingMultiplier: number | null = reqNum(data, 'editorLineSpacingMultiplier')
  if (editorLineSpacingMultiplier === null) { return err<LocalSettings>('LocalSettings.editorLineSpacingMultiplier missing or not number') }
  const autoSaveDelayMs: number | null = reqNum(data, 'autoSaveDelayMs')
  if (autoSaveDelayMs === null) { return err<LocalSettings>('LocalSettings.autoSaveDelayMs missing or not number') }
  const autoIndentEnabled: boolean | null = reqBool(data, 'autoIndentEnabled')
  if (autoIndentEnabled === null) { return err<LocalSettings>('LocalSettings.autoIndentEnabled missing or not boolean') }
  const autoIndentWidth: number | null = reqNum(data, 'autoIndentWidth')
  if (autoIndentWidth === null) { return err<LocalSettings>('LocalSettings.autoIndentWidth missing or not number') }
  const editorTypingAnimationEnabled: boolean | null = reqBool(data, 'editorTypingAnimationEnabled')
  if (editorTypingAnimationEnabled === null) { return err<LocalSettings>('LocalSettings.editorTypingAnimationEnabled missing or not boolean') }
  const editorSmoothCursorEnabled: boolean | null = reqBool(data, 'editorSmoothCursorEnabled')
  if (editorSmoothCursorEnabled === null) { return err<LocalSettings>('LocalSettings.editorSmoothCursorEnabled missing or not boolean') }
  const editorTypingAnimationDurationMs: number | null = reqNum(data, 'editorTypingAnimationDurationMs')
  if (editorTypingAnimationDurationMs === null) { return err<LocalSettings>('LocalSettings.editorTypingAnimationDurationMs missing or not number') }
  const editorSmoothCursorDurationMs: number | null = reqNum(data, 'editorSmoothCursorDurationMs')
  if (editorSmoothCursorDurationMs === null) { return err<LocalSettings>('LocalSettings.editorSmoothCursorDurationMs missing or not number') }
  const aiEnabled: boolean | null = reqBool(data, 'aiEnabled')
  if (aiEnabled === null) { return err<LocalSettings>('LocalSettings.aiEnabled missing or not boolean') }
  const editorCoordinatedTextCursorAnimationEnabled: boolean | null = reqBool(data, 'editorCoordinatedTextCursorAnimationEnabled')
  if (editorCoordinatedTextCursorAnimationEnabled === null) { return err<LocalSettings>('LocalSettings.editorCoordinatedTextCursorAnimationEnabled missing or not boolean') }
  const diagnosticsEnabled: boolean | null = reqBool(data, 'diagnosticsEnabled')
  if (diagnosticsEnabled === null) { return err<LocalSettings>('LocalSettings.diagnosticsEnabled missing or not boolean') }
  const diagnosticsVerbose: boolean | null = reqBool(data, 'diagnosticsVerbose')
  if (diagnosticsVerbose === null) { return err<LocalSettings>('LocalSettings.diagnosticsVerbose missing or not boolean') }

  const themeModeR: DecodeResult<string | null> = nullStr(data, 'themeMode')
  if (!themeModeR.ok || themeModeR.value === undefined) { return err<LocalSettings>(`LocalSettings.${themeModeR.error ?? 'themeMode decode failed'}`) }
  const localeR: DecodeResult<string | null> = nullStr(data, 'locale')
  if (!localeR.ok || localeR.value === undefined) { return err<LocalSettings>(`LocalSettings.${localeR.error ?? 'locale decode failed'}`) }
  const statsDeviceIdR: DecodeResult<string | null> = nullStr(data, 'statsDeviceId')
  if (!statsDeviceIdR.ok || statsDeviceIdR.value === undefined) { return err<LocalSettings>(`LocalSettings.${statsDeviceIdR.error ?? 'statsDeviceId decode failed'}`) }

  const value: LocalSettings = {
    themeMode: themeModeR.value,
    appearanceMode: appearanceMode,
    colorSource: colorSource,
    dynamicColorEnabled: dynamicColorEnabled,
    selectedBuiltinThemeId: selectedBuiltinThemeId,
    selectedPaletteId: selectedPaletteId,
    locale: localeR.value,
    autoSaveEnabled: autoSaveEnabled,
    editorFontSize: editorFontSize,
    editorLineSpacingMultiplier: editorLineSpacingMultiplier,
    autoSaveDelayMs: autoSaveDelayMs,
    autoIndentEnabled: autoIndentEnabled,
    autoIndentWidth: autoIndentWidth,
    editorTypingAnimationEnabled: editorTypingAnimationEnabled,
    editorSmoothCursorEnabled: editorSmoothCursorEnabled,
    editorTypingAnimationDurationMs: editorTypingAnimationDurationMs,
    editorSmoothCursorDurationMs: editorSmoothCursorDurationMs,
    aiEnabled: aiEnabled,
    statsDeviceId: statsDeviceIdR.value,
    editorCoordinatedTextCursorAnimationEnabled: editorCoordinatedTextCursorAnimationEnabled,
    diagnosticsEnabled: diagnosticsEnabled,
    diagnosticsVerbose: diagnosticsVerbose
  }
  return ok<LocalSettings>(value)
}

export function decodeSyncableSettings(data: Object): DecodeResult<SyncableSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncableSettings>('SyncableSettings: expected object')
  }
  const fontSize: number | null = reqNum(data, 'fontSize')
  if (fontSize === null) { return err<SyncableSettings>('SyncableSettings.fontSize missing or not number') }
  const themeMode: string | null = reqStr(data, 'themeMode')
  if (themeMode === null) { return err<SyncableSettings>('SyncableSettings.themeMode missing or not string') }
  const value: SyncableSettings = {
    fontSize: fontSize,
    themeMode: themeMode
  }
  return ok<SyncableSettings>(value)
}

// ─── Theme Palette Decoders ───

function decodeThemeColorScheme(data: Object): DecodeResult<ThemeColorSchemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ThemeColorSchemeDto>('ThemeColorScheme: expected object')
  }
  const required: string[] = [
    'primary', 'on_primary', 'primary_container', 'on_primary_container', 'inverse_primary',
    'secondary', 'on_secondary', 'secondary_container', 'on_secondary_container',
    'tertiary', 'on_tertiary', 'tertiary_container', 'on_tertiary_container',
    'background', 'on_background', 'surface', 'on_surface', 'surface_variant', 'on_surface_variant',
    'surface_tint', 'surface_dim', 'surface_bright',
    'surface_container_lowest', 'surface_container_low', 'surface_container',
    'surface_container_high', 'surface_container_highest',
    'inverse_surface', 'inverse_on_surface',
    'error', 'on_error', 'error_container', 'on_error_container',
    'outline', 'outline_variant', 'scrim',
    'primary_fixed', 'primary_fixed_dim', 'on_primary_fixed', 'on_primary_fixed_variant',
    'secondary_fixed', 'secondary_fixed_dim', 'on_secondary_fixed', 'on_secondary_fixed_variant',
    'tertiary_fixed', 'tertiary_fixed_dim', 'on_tertiary_fixed', 'on_tertiary_fixed_variant'
  ]
  const rec: Record<string, string> = {} as Record<string, string>
  for (let i = 0; i < required.length; i++) {
    const key: string = required[i]
    const v: string | null = reqStr(data, key)
    if (v === null) { return err<ThemeColorSchemeDto>(`ThemeColorScheme.${key} missing or not string`) }
    rec[key] = v
  }
  const value: ThemeColorSchemeDto = rec as Object as ThemeColorSchemeDto
  return ok<ThemeColorSchemeDto>(value)
}

export function decodeBuiltinTheme(data: Object): DecodeResult<BuiltinThemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<BuiltinThemeDto>('BuiltinTheme: expected object')
  }
  const themeId: string | null = reqStr(data, 'theme_id')
  if (themeId === null) { return err<BuiltinThemeDto>('theme_id missing or not string') }
  const name: string | null = reqStr(data, 'name')
  if (name === null) { return err<BuiltinThemeDto>('name missing or not string') }
  const lightSchemeObj: Object | null = reqObj(data, 'light_scheme')
  if (lightSchemeObj === null) { return err<BuiltinThemeDto>('light_scheme missing or not object') }
  const lightR: DecodeResult<ThemeColorSchemeDto> = decodeThemeColorScheme(lightSchemeObj)
  if (!lightR.ok || lightR.value === undefined) { return err<BuiltinThemeDto>(`light_scheme: ${lightR.error}`) }
  const darkSchemeObj: Object | null = reqObj(data, 'dark_scheme')
  if (darkSchemeObj === null) { return err<BuiltinThemeDto>('dark_scheme missing or not object') }
  const darkR: DecodeResult<ThemeColorSchemeDto> = decodeThemeColorScheme(darkSchemeObj)
  if (!darkR.ok || darkR.value === undefined) { return err<BuiltinThemeDto>(`dark_scheme: ${darkR.error}`) }
  const value: BuiltinThemeDto = {
    theme_id: themeId,
    name: name,
    light_scheme: lightR.value,
    dark_scheme: darkR.value
  }
  return ok<BuiltinThemeDto>(value)
}

// ─── Project / Volume / Chapter Decoders ───

export function decodeProject(data: Object): DecodeResult<Project> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Project>('Project: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<Project>('Project.id missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<Project>('Project.title missing or not string') }
  const createdAt: string | null = reqStr(data, 'createdAt')
  if (createdAt === null) { return err<Project>('Project.createdAt missing or not string') }
  const updatedAt: string | null = reqStr(data, 'updatedAt')
  if (updatedAt === null) { return err<Project>('Project.updatedAt missing or not string') }
  return ok<Project>({ id: id, title: title, createdAt: createdAt, updatedAt: updatedAt })
}

export function decodeProjectSummary(data: Object): DecodeResult<ProjectSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectSummary>('ProjectSummary: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<ProjectSummary>('ProjectSummary.id missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<ProjectSummary>('ProjectSummary.title missing or not string') }
  const createdAt: string | null = reqStr(data, 'createdAt')
  if (createdAt === null) { return err<ProjectSummary>('ProjectSummary.createdAt missing or not string') }
  const updatedAt: string | null = reqStr(data, 'updatedAt')
  if (updatedAt === null) { return err<ProjectSummary>('ProjectSummary.updatedAt missing or not string') }
  const totalWordCount: number | null = reqNum(data, 'totalWordCount')
  if (totalWordCount === null) { return err<ProjectSummary>('ProjectSummary.totalWordCount missing or not number') }
  const volumeCount: number | null = reqNum(data, 'volumeCount')
  if (volumeCount === null) { return err<ProjectSummary>('ProjectSummary.volumeCount missing or not number') }
  const chapterCount: number | null = reqNum(data, 'chapterCount')
  if (chapterCount === null) { return err<ProjectSummary>('ProjectSummary.chapterCount missing or not number') }
  return ok<ProjectSummary>({
    id: id,
    title: title,
    createdAt: createdAt,
    updatedAt: updatedAt,
    totalWordCount: totalWordCount,
    volumeCount: volumeCount,
    chapterCount: chapterCount
  })
}

export function decodeVolume(data: Object): DecodeResult<Volume> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<Volume>('Volume: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<Volume>('Volume.id missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<Volume>('Volume.title missing or not string') }
  const createdAt: string | null = reqStr(data, 'createdAt')
  if (createdAt === null) { return err<Volume>('Volume.createdAt missing or not string') }
  const updatedAt: string | null = reqStr(data, 'updatedAt')
  if (updatedAt === null) { return err<Volume>('Volume.updatedAt missing or not string') }
  const order: number | null = reqNum(data, 'order')
  if (order === null) { return err<Volume>('Volume.order missing or not number') }
  return ok<Volume>({ id: id, title: title, createdAt: createdAt, updatedAt: updatedAt, order: order })
}

export function decodeChapterMeta(data: Object): DecodeResult<ChapterMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterMeta>('ChapterMeta: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<ChapterMeta>('ChapterMeta.id missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<ChapterMeta>('ChapterMeta.title missing or not string') }
  const createdAt: string | null = reqStr(data, 'createdAt')
  if (createdAt === null) { return err<ChapterMeta>('ChapterMeta.createdAt missing or not string') }
  const updatedAt: string | null = reqStr(data, 'updatedAt')
  if (updatedAt === null) { return err<ChapterMeta>('ChapterMeta.updatedAt missing or not string') }
  const order: number | null = reqNum(data, 'order')
  if (order === null) { return err<ChapterMeta>('ChapterMeta.order missing or not number') }
  const wordCount: number | null = reqNum(data, 'wordCount')
  if (wordCount === null) { return err<ChapterMeta>('ChapterMeta.wordCount missing or not number') }
  const hash: string | null = reqStr(data, 'hash')
  if (hash === null) { return err<ChapterMeta>('ChapterMeta.hash missing or not string') }
  const noteR: DecodeResult<string | null> = nullStr(data, 'note')
  if (!noteR.ok || noteR.value === undefined) { return err<ChapterMeta>(`ChapterMeta.${noteR.error ?? 'decode failed'}`) }
  const value: ChapterMeta = {
    id: id,
    title: title,
    createdAt: createdAt,
    updatedAt: updatedAt,
    order: order,
    wordCount: wordCount,
    hash: hash,
    note: noteR.value
  }
  return ok<ChapterMeta>(value)
}

export function decodeChapterVersion(data: Object): DecodeResult<ChapterVersion> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterVersion>('ChapterVersion: expected object')
  }
  const objectGeneration: string | null = reqStr(data, 'objectGeneration')
  if (objectGeneration === null) { return err<ChapterVersion>('ChapterVersion.objectGeneration missing or not string') }
  const revision: number | null = reqNum(data, 'revision')
  if (revision === null) { return err<ChapterVersion>('ChapterVersion.revision missing or not number') }
  const contentSha256: string | null = reqStr(data, 'contentSha256')
  if (contentSha256 === null) { return err<ChapterVersion>('ChapterVersion.contentSha256 missing or not string') }
  return ok<ChapterVersion>({ objectGeneration, revision, contentSha256 })
}

export function decodeChapterContent(data: Object): DecodeResult<ChapterContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterContent>('ChapterContent: expected object')
  }
  const metaObj: Object | null = reqObj(data, 'meta')
  if (metaObj === null) { return err<ChapterContent>('ChapterContent.meta missing or not object') }
  const metaR: DecodeResult<ChapterMeta> = decodeChapterMeta(metaObj)
  if (!metaR.ok || metaR.value === undefined) { return err<ChapterContent>(`meta: ${metaR.error}`) }
  const content: string | null = reqStr(data, 'content')
  if (content === null) { return err<ChapterContent>('ChapterContent.content missing or not string') }
  const versionObj: Object | null = reqObj(data, 'version')
  if (versionObj === null) { return err<ChapterContent>('ChapterContent.version missing or not object') }
  const versionR: DecodeResult<ChapterVersion> = decodeChapterVersion(versionObj)
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterContent>(`version: ${versionR.error}`) }
  return ok<ChapterContent>({ meta: metaR.value, content: content, version: versionR.value })
}

export function decodeChapterSaveReceipt(data: Object): DecodeResult<ChapterSaveReceipt> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ChapterSaveReceipt>('ChapterSaveReceipt: expected object')
  }
  const chapterRelativePath: string | null = reqStr(data, 'chapterRelativePath')
  if (chapterRelativePath === null) { return err<ChapterSaveReceipt>('chapterRelativePath missing or not string') }
  const contentLen: number | null = reqNum(data, 'contentLen')
  if (contentLen === null) { return err<ChapterSaveReceipt>('contentLen missing or not number') }
  const contentHash: string | null = reqStr(data, 'contentHash')
  if (contentHash === null) { return err<ChapterSaveReceipt>('contentHash missing or not string') }
  const metaHash: string | null = reqStr(data, 'metaHash')
  if (metaHash === null) { return err<ChapterSaveReceipt>('metaHash missing or not string') }
  const updatedAt: string | null = reqStr(data, 'updatedAt')
  if (updatedAt === null) { return err<ChapterSaveReceipt>('updatedAt missing or not string') }
  const wordCount: number | null = reqNum(data, 'wordCount')
  if (wordCount === null) { return err<ChapterSaveReceipt>('wordCount missing or not number') }
  const versionObj: Object | null = reqObj(data, 'version')
  if (versionObj === null) { return err<ChapterSaveReceipt>('version missing or not object') }
  const versionR: DecodeResult<ChapterVersion> = decodeChapterVersion(versionObj)
  if (!versionR.ok || versionR.value === undefined) { return err<ChapterSaveReceipt>(`version: ${versionR.error}`) }
  const transactionId: string | null = reqStr(data, 'transactionId')
  if (transactionId === null) { return err<ChapterSaveReceipt>('transactionId missing or not string') }
  const pendingProjections: string[] | null = reqStrArray(data, 'pendingProjections')
  if (pendingProjections === null) { return err<ChapterSaveReceipt>('pendingProjections missing or not array') }
  const value: ChapterSaveReceipt = {
    chapterRelativePath: chapterRelativePath,
    contentLen: contentLen,
    contentHash: contentHash,
    metaHash: metaHash,
    updatedAt: updatedAt,
    wordCount: wordCount,
    version: versionR.value,
    transactionId: transactionId,
    pendingProjections: pendingProjections
  }
  return ok<ChapterSaveReceipt>(value)
}

export function decodeProjectStats(data: Object): DecodeResult<ProjectStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectStats>('ProjectStats: expected object')
  }
  const totalWordCount: number | null = reqNum(data, 'totalWordCount')
  if (totalWordCount === null) { return err<ProjectStats>('totalWordCount missing or not number') }
  const volumeCount: number | null = reqNum(data, 'volumeCount')
  if (volumeCount === null) { return err<ProjectStats>('volumeCount missing or not number') }
  const chapterCount: number | null = reqNum(data, 'chapterCount')
  if (chapterCount === null) { return err<ProjectStats>('chapterCount missing or not number') }
  return ok<ProjectStats>({ totalWordCount: totalWordCount, volumeCount: volumeCount, chapterCount: chapterCount })
}

export function decodeProjectWritingLifetimeStats(data: Object): DecodeResult<ProjectWritingLifetimeStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectWritingLifetimeStats>('ProjectWritingLifetimeStats: expected object')
  }
  const projectId: string | null = reqStr(data, 'projectId')
  if (projectId === null) { return err<ProjectWritingLifetimeStats>('projectId missing or not string') }
  const createdAt: string | null = reqStr(data, 'createdAt')
  if (createdAt === null) { return err<ProjectWritingLifetimeStats>('createdAt missing or not string') }
  const firstWrittenAtR: DecodeResult<string | null> = nullStr(data, 'firstWrittenAt')
  if (!firstWrittenAtR.ok || firstWrittenAtR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.${firstWrittenAtR.error ?? 'decode failed'}`) }
  const currentWordCount: number | null = reqNum(data, 'currentWordCount')
  if (currentWordCount === null) { return err<ProjectWritingLifetimeStats>('currentWordCount missing or not number') }
  const totalHumanTypedChars: number | null = reqNum(data, 'totalHumanTypedChars')
  if (totalHumanTypedChars === null) { return err<ProjectWritingLifetimeStats>('totalHumanTypedChars missing or not number') }
  const bestWritingDayR: DecodeResult<string | null> = nullStr(data, 'bestWritingDay')
  if (!bestWritingDayR.ok || bestWritingDayR.value === undefined) { return err<ProjectWritingLifetimeStats>(`ProjectWritingLifetimeStats.${bestWritingDayR.error ?? 'decode failed'}`) }
  const bestWritingDayChars: number | null = reqNum(data, 'bestWritingDayChars')
  if (bestWritingDayChars === null) { return err<ProjectWritingLifetimeStats>('bestWritingDayChars missing or not number') }
  const writingDays: number | null = reqNum(data, 'writingDays')
  if (writingDays === null) { return err<ProjectWritingLifetimeStats>('writingDays missing or not number') }
  const historyScope: string | null = reqStr(data, 'historyScope')
  if (historyScope === null) { return err<ProjectWritingLifetimeStats>('historyScope missing or not string') }
  const value: ProjectWritingLifetimeStats = {
    projectId: projectId,
    createdAt: createdAt,
    firstWrittenAt: firstWrittenAtR.value,
    currentWordCount: currentWordCount,
    totalHumanTypedChars: totalHumanTypedChars,
    bestWritingDay: bestWritingDayR.value,
    bestWritingDayChars: bestWritingDayChars,
    writingDays: writingDays,
    historyScope: historyScope
  }
  return ok<ProjectWritingLifetimeStats>(value)
}

export function decodeWritingStats(data: Object): DecodeResult<WritingStats> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStats>('WritingStats: expected object')
  }
  const rangeObj: Object | null = reqObj(data, 'range')
  if (rangeObj === null) { return err<WritingStats>('range missing or not object') }
  const startDate: string | null = reqStr(rangeObj, 'startDate')
  if (startDate === null) { return err<WritingStats>('range.startDate missing or not string') }
  const endDate: string | null = reqStr(rangeObj, 'endDate')
  if (endDate === null) { return err<WritingStats>('range.endDate missing or not string') }
  const totalHumanTypedChars: number | null = reqNum(data, 'totalHumanTypedChars')
  if (totalHumanTypedChars === null) { return err<WritingStats>('totalHumanTypedChars missing or not number') }
  const totalPastedChars: number | null = reqNum(data, 'totalPastedChars')
  if (totalPastedChars === null) { return err<WritingStats>('totalPastedChars missing or not number') }
  const totalDeletedChars: number | null = reqNum(data, 'totalDeletedChars')
  if (totalDeletedChars === null) { return err<WritingStats>('totalDeletedChars missing or not number') }
  const totalAiInsertedChars: number | null = reqNum(data, 'totalAiInsertedChars')
  if (totalAiInsertedChars === null) { return err<WritingStats>('totalAiInsertedChars missing or not number') }
  const totalNetDeltaChars: number | null = reqNum(data, 'totalNetDeltaChars')
  if (totalNetDeltaChars === null) { return err<WritingStats>('totalNetDeltaChars missing or not number') }
  const totalActiveSeconds: number | null = reqNum(data, 'totalActiveSeconds')
  if (totalActiveSeconds === null) { return err<WritingStats>('totalActiveSeconds missing or not number') }
  const totalSessions: number | null = reqNum(data, 'totalSessions')
  if (totalSessions === null) { return err<WritingStats>('totalSessions missing or not number') }
  const daysCount: number | null = reqNum(data, 'daysCount')
  if (daysCount === null) { return err<WritingStats>('daysCount missing or not number') }
  const value: WritingStats = {
    range: { startDate: startDate, endDate: endDate },
    totalHumanTypedChars: totalHumanTypedChars,
    totalPastedChars: totalPastedChars,
    totalDeletedChars: totalDeletedChars,
    totalAiInsertedChars: totalAiInsertedChars,
    totalNetDeltaChars: totalNetDeltaChars,
    totalActiveSeconds: totalActiveSeconds,
    totalSessions: totalSessions,
    daysCount: daysCount
  }
  return ok<WritingStats>(value)
}

// ─── Statistics Explorer Decoders（Issue #944/#945） ───
// 字段严格对应 Core `WritingStatsExplorerDto` 系列（camelCase）。
// `Option` 字段（firstWritingDate / lastWritingDate / average* / range /
// records.*.date|endDate|value）键恒出现，null 表示「无值」：
// 用 null* 取值保留 null 语义，不用 0 或空串顶替。

function decodeDateRange(data: Object): DecodeResult<DateRange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DateRange>('DateRange: expected object')
  }
  const startDate: string | null = reqStr(data, 'startDate')
  if (startDate === null) { return err<DateRange>('range.startDate missing or not string') }
  const endDate: string | null = reqStr(data, 'endDate')
  if (endDate === null) { return err<DateRange>('range.endDate missing or not string') }
  return ok<DateRange>({ startDate: startDate, endDate: endDate })
}

function decodeWritingStatsLifetime(data: Object): DecodeResult<WritingStatsLifetime> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsLifetime>('WritingStatsLifetime: expected object')
  }
  const totalHumanTypedChars: number | null = reqNum(data, 'totalHumanTypedChars')
  if (totalHumanTypedChars === null) { return err<WritingStatsLifetime>('lifetime.totalHumanTypedChars missing or not number') }
  const verifiedTypedChars: number = reqNum(data, 'verifiedTypedChars') ?? 0
  const firstWritingDateR: DecodeResult<string | null> = nullStr(data, 'firstWritingDate')
  if (!firstWritingDateR.ok || firstWritingDateR.value === undefined) { return err<WritingStatsLifetime>(`lifetime.${firstWritingDateR.error ?? 'firstWritingDate decode failed'}`) }
  const lastWritingDateR: DecodeResult<string | null> = nullStr(data, 'lastWritingDate')
  if (!lastWritingDateR.ok || lastWritingDateR.value === undefined) { return err<WritingStatsLifetime>(`lifetime.${lastWritingDateR.error ?? 'lastWritingDate decode failed'}`) }
  const elapsedCalendarDays: number | null = reqNum(data, 'elapsedCalendarDays')
  if (elapsedCalendarDays === null) { return err<WritingStatsLifetime>('lifetime.elapsedCalendarDays missing or not number') }
  const writingDays: number | null = reqNum(data, 'writingDays')
  if (writingDays === null) { return err<WritingStatsLifetime>('lifetime.writingDays missing or not number') }
  const averageCharsPerDayR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok || averageCharsPerDayR.value === undefined) { return err<WritingStatsLifetime>(`lifetime.${averageCharsPerDayR.error ?? 'averageCharsPerDay decode failed'}`) }
  const timedHumanTypedChars: number | null = reqNum(data, 'timedHumanTypedChars')
  if (timedHumanTypedChars === null) { return err<WritingStatsLifetime>('lifetime.timedHumanTypedChars missing or not number') }
  const measuredWritingSeconds: number | null = reqNum(data, 'measuredWritingSeconds')
  if (measuredWritingSeconds === null) { return err<WritingStatsLifetime>('lifetime.measuredWritingSeconds missing or not number') }
  const averageCharsPerHourR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok || averageCharsPerHourR.value === undefined) { return err<WritingStatsLifetime>(`lifetime.${averageCharsPerHourR.error ?? 'averageCharsPerHour decode failed'}`) }
  const hasMeasuredTiming: boolean | null = reqBool(data, 'hasMeasuredTiming')
  if (hasMeasuredTiming === null) { return err<WritingStatsLifetime>('lifetime.hasMeasuredTiming missing or not boolean') }
  const value: WritingStatsLifetime = {
    totalHumanTypedChars: totalHumanTypedChars,
    verifiedTypedChars: verifiedTypedChars,
    firstWritingDate: firstWritingDateR.value,
    lastWritingDate: lastWritingDateR.value,
    elapsedCalendarDays: elapsedCalendarDays,
    writingDays: writingDays,
    averageCharsPerDay: averageCharsPerDayR.value,
    timedHumanTypedChars: timedHumanTypedChars,
    measuredWritingSeconds: measuredWritingSeconds,
    averageCharsPerHour: averageCharsPerHourR.value,
    hasMeasuredTiming: hasMeasuredTiming
  }
  return ok<WritingStatsLifetime>(value)
}

function decodeWritingStatsPeriodCard(data: Object): DecodeResult<WritingStatsPeriodCard> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsPeriodCard>('WritingStatsPeriodCard: expected object')
  }
  const preset: string | null = reqStr(data, 'preset')
  if (preset === null) { return err<WritingStatsPeriodCard>('periodCard.preset missing or not string') }
  const hasSelection: boolean | null = reqBool(data, 'hasSelection')
  if (hasSelection === null) { return err<WritingStatsPeriodCard>('periodCard.hasSelection missing or not boolean') }
  const rangeObjR: DecodeResult<Object | null> = nullObj(data, 'range')
  if (!rangeObjR.ok || rangeObjR.value === undefined) { return err<WritingStatsPeriodCard>(`periodCard.${rangeObjR.error ?? 'range decode failed'}`) }
  let range: DateRange | null = null
  if (rangeObjR.value !== null) {
    const rangeR: DecodeResult<DateRange> = decodeDateRange(rangeObjR.value)
    if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStatsPeriodCard>(`periodCard.range: ${rangeR.error ?? 'decode failed'}`) }
    range = rangeR.value
  }
  const totalHumanTypedChars: number | null = reqNum(data, 'totalHumanTypedChars')
  if (totalHumanTypedChars === null) { return err<WritingStatsPeriodCard>('periodCard.totalHumanTypedChars missing or not number') }
  const verifiedTypedChars: number = reqNum(data, 'verifiedTypedChars') ?? 0
  const totalActiveSeconds: number | null = reqNum(data, 'totalActiveSeconds')
  if (totalActiveSeconds === null) { return err<WritingStatsPeriodCard>('periodCard.totalActiveSeconds missing or not number') }
  const writingDays: number | null = reqNum(data, 'writingDays')
  if (writingDays === null) { return err<WritingStatsPeriodCard>('periodCard.writingDays missing or not number') }
  const averageCharsPerDayR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok || averageCharsPerDayR.value === undefined) { return err<WritingStatsPeriodCard>(`periodCard.${averageCharsPerDayR.error ?? 'averageCharsPerDay decode failed'}`) }
  const timedHumanTypedChars: number | null = reqNum(data, 'timedHumanTypedChars')
  if (timedHumanTypedChars === null) { return err<WritingStatsPeriodCard>('periodCard.timedHumanTypedChars missing or not number') }
  const measuredWritingSeconds: number | null = reqNum(data, 'measuredWritingSeconds')
  if (measuredWritingSeconds === null) { return err<WritingStatsPeriodCard>('periodCard.measuredWritingSeconds missing or not number') }
  const averageCharsPerHourR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok || averageCharsPerHourR.value === undefined) { return err<WritingStatsPeriodCard>(`periodCard.${averageCharsPerHourR.error ?? 'averageCharsPerHour decode failed'}`) }
  const hasMeasuredTiming: boolean | null = reqBool(data, 'hasMeasuredTiming')
  if (hasMeasuredTiming === null) { return err<WritingStatsPeriodCard>('periodCard.hasMeasuredTiming missing or not boolean') }
  const value: WritingStatsPeriodCard = {
    preset: preset,
    hasSelection: hasSelection,
    range: range,
    totalHumanTypedChars: totalHumanTypedChars,
    verifiedTypedChars: verifiedTypedChars,
    totalActiveSeconds: totalActiveSeconds,
    writingDays: writingDays,
    averageCharsPerDay: averageCharsPerDayR.value,
    timedHumanTypedChars: timedHumanTypedChars,
    measuredWritingSeconds: measuredWritingSeconds,
    averageCharsPerHour: averageCharsPerHourR.value,
    hasMeasuredTiming: hasMeasuredTiming
  }
  return ok<WritingStatsPeriodCard>(value)
}

function decodeWritingStatsRecord(data: Object, field: string): DecodeResult<WritingStatsRecord> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecord>(`${field}: expected object`)
  }
  const dateR: DecodeResult<string | null> = nullStr(data, 'date')
  if (!dateR.ok || dateR.value === undefined) { return err<WritingStatsRecord>(`${field}.${dateR.error ?? 'date decode failed'}`) }
  const endDateR: DecodeResult<string | null> = nullStr(data, 'endDate')
  if (!endDateR.ok || endDateR.value === undefined) { return err<WritingStatsRecord>(`${field}.${endDateR.error ?? 'endDate decode failed'}`) }
  const valueR: DecodeResult<number | null> = nullNum(data, 'value')
  if (!valueR.ok || valueR.value === undefined) { return err<WritingStatsRecord>(`${field}.${valueR.error ?? 'value decode failed'}`) }
  return ok<WritingStatsRecord>({ date: dateR.value, endDate: endDateR.value, value: valueR.value })
}

function decodeWritingStatsRecords(data: Object): DecodeResult<WritingStatsRecords> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsRecords>('WritingStatsRecords: expected object')
  }
  const bestDayObj: Object | null = reqObj(data, 'bestDay')
  if (bestDayObj === null) { return err<WritingStatsRecords>('records.bestDay missing or not object') }
  const bestDayR: DecodeResult<WritingStatsRecord> = decodeWritingStatsRecord(bestDayObj, 'records.bestDay')
  if (!bestDayR.ok || bestDayR.value === undefined) { return err<WritingStatsRecords>(bestDayR.error ?? 'decode failed') }
  const fastestHourObj: Object | null = reqObj(data, 'fastestHour')
  if (fastestHourObj === null) { return err<WritingStatsRecords>('records.fastestHour missing or not object') }
  const fastestHourR: DecodeResult<WritingStatsRecord> = decodeWritingStatsRecord(fastestHourObj, 'records.fastestHour')
  if (!fastestHourR.ok || fastestHourR.value === undefined) { return err<WritingStatsRecords>(fastestHourR.error ?? 'decode failed') }
  const longestSessionObj: Object | null = reqObj(data, 'longestSession')
  if (longestSessionObj === null) { return err<WritingStatsRecords>('records.longestSession missing or not object') }
  const longestSessionR: DecodeResult<WritingStatsRecord> = decodeWritingStatsRecord(longestSessionObj, 'records.longestSession')
  if (!longestSessionR.ok || longestSessionR.value === undefined) { return err<WritingStatsRecords>(longestSessionR.error ?? 'decode failed') }
  const longestStreakObj: Object | null = reqObj(data, 'longestStreak')
  if (longestStreakObj === null) { return err<WritingStatsRecords>('records.longestStreak missing or not object') }
  const longestStreakR: DecodeResult<WritingStatsRecord> = decodeWritingStatsRecord(longestStreakObj, 'records.longestStreak')
  if (!longestStreakR.ok || longestStreakR.value === undefined) { return err<WritingStatsRecords>(longestStreakR.error ?? 'decode failed') }
  const value: WritingStatsRecords = {
    bestDay: bestDayR.value,
    fastestHour: fastestHourR.value,
    longestSession: longestSessionR.value,
    longestStreak: longestStreakR.value
  }
  return ok<WritingStatsRecords>(value)
}

function decodeWritingStatsTrendPoint(data: Object): DecodeResult<WritingStatsTrendPoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrendPoint>('WritingStatsTrendPoint: expected object')
  }
  const date: string | null = reqStr(data, 'date')
  if (date === null) { return err<WritingStatsTrendPoint>('trendPoint.date missing or not string') }
  const humanTypedChars: number | null = reqNum(data, 'humanTypedChars')
  if (humanTypedChars === null) { return err<WritingStatsTrendPoint>('trendPoint.humanTypedChars missing or not number') }
  return ok<WritingStatsTrendPoint>({ date: date, humanTypedChars: humanTypedChars })
}

function decodeWritingStatsTrend(data: Object): DecodeResult<WritingStatsTrend> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsTrend>('WritingStatsTrend: expected object')
  }
  const granularity: string | null = reqStr(data, 'granularity')
  if (granularity === null) { return err<WritingStatsTrend>('trend.granularity missing or not string') }
  const pointsArr: Array<Object> | null = reqArray(data, 'points')
  if (pointsArr === null) { return err<WritingStatsTrend>('trend.points missing or not array') }
  const pointsR: DecodeResult<WritingStatsTrendPoint[]> =
    decodeArray<WritingStatsTrendPoint>(pointsArr as Object, decodeWritingStatsTrendPoint, 'trend.points')
  if (!pointsR.ok || pointsR.value === undefined) { return err<WritingStatsTrend>(pointsR.error ?? 'decode failed') }
  return ok<WritingStatsTrend>({ granularity: granularity, points: pointsR.value })
}

function decodeWritingStatsSelectedPeriod(data: Object): DecodeResult<WritingStatsSelectedPeriod> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsSelectedPeriod>('WritingStatsSelectedPeriod: expected object')
  }
  const preset: string | null = reqStr(data, 'preset')
  if (preset === null) { return err<WritingStatsSelectedPeriod>('selected.preset missing or not string') }
  const rangeObj: Object | null = reqObj(data, 'range')
  if (rangeObj === null) { return err<WritingStatsSelectedPeriod>('selected.range missing or not object') }
  const rangeR: DecodeResult<DateRange> = decodeDateRange(rangeObj)
  if (!rangeR.ok || rangeR.value === undefined) { return err<WritingStatsSelectedPeriod>(`selected.range: ${rangeR.error ?? 'decode failed'}`) }
  const totalHumanTypedChars: number | null = reqNum(data, 'totalHumanTypedChars')
  if (totalHumanTypedChars === null) { return err<WritingStatsSelectedPeriod>('selected.totalHumanTypedChars missing or not number') }
  const verifiedTypedChars: number = reqNum(data, 'verifiedTypedChars') ?? 0
  const totalActiveSeconds: number | null = reqNum(data, 'totalActiveSeconds')
  if (totalActiveSeconds === null) { return err<WritingStatsSelectedPeriod>('selected.totalActiveSeconds missing or not number') }
  const writingDays: number | null = reqNum(data, 'writingDays')
  if (writingDays === null) { return err<WritingStatsSelectedPeriod>('selected.writingDays missing or not number') }
  const averageCharsPerDayR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerDay')
  if (!averageCharsPerDayR.ok || averageCharsPerDayR.value === undefined) { return err<WritingStatsSelectedPeriod>(`selected.${averageCharsPerDayR.error ?? 'averageCharsPerDay decode failed'}`) }
  const timedHumanTypedChars: number | null = reqNum(data, 'timedHumanTypedChars')
  if (timedHumanTypedChars === null) { return err<WritingStatsSelectedPeriod>('selected.timedHumanTypedChars missing or not number') }
  const measuredWritingSeconds: number | null = reqNum(data, 'measuredWritingSeconds')
  if (measuredWritingSeconds === null) { return err<WritingStatsSelectedPeriod>('selected.measuredWritingSeconds missing or not number') }
  const averageCharsPerHourR: DecodeResult<number | null> = nullNum(data, 'averageCharsPerHour')
  if (!averageCharsPerHourR.ok || averageCharsPerHourR.value === undefined) { return err<WritingStatsSelectedPeriod>(`selected.${averageCharsPerHourR.error ?? 'averageCharsPerHour decode failed'}`) }
  const hasMeasuredTiming: boolean | null = reqBool(data, 'hasMeasuredTiming')
  if (hasMeasuredTiming === null) { return err<WritingStatsSelectedPeriod>('selected.hasMeasuredTiming missing or not boolean') }
  const recordsObj: Object | null = reqObj(data, 'records')
  if (recordsObj === null) { return err<WritingStatsSelectedPeriod>('selected.records missing or not object') }
  const recordsR: DecodeResult<WritingStatsRecords> = decodeWritingStatsRecords(recordsObj)
  if (!recordsR.ok || recordsR.value === undefined) { return err<WritingStatsSelectedPeriod>(recordsR.error ?? 'decode failed') }
  const trendObj: Object | null = reqObj(data, 'trend')
  if (trendObj === null) { return err<WritingStatsSelectedPeriod>('selected.trend missing or not object') }
  const trendR: DecodeResult<WritingStatsTrend> = decodeWritingStatsTrend(trendObj)
  if (!trendR.ok || trendR.value === undefined) { return err<WritingStatsSelectedPeriod>(trendR.error ?? 'decode failed') }
  const value: WritingStatsSelectedPeriod = {
    preset: preset,
    range: rangeR.value,
    totalHumanTypedChars: totalHumanTypedChars,
    verifiedTypedChars: verifiedTypedChars,
    totalActiveSeconds: totalActiveSeconds,
    writingDays: writingDays,
    averageCharsPerDay: averageCharsPerDayR.value,
    timedHumanTypedChars: timedHumanTypedChars,
    measuredWritingSeconds: measuredWritingSeconds,
    averageCharsPerHour: averageCharsPerHourR.value,
    hasMeasuredTiming: hasMeasuredTiming,
    records: recordsR.value,
    trend: trendR.value
  }
  return ok<WritingStatsSelectedPeriod>(value)
}

function decodeContributionCounts(data: Object): DecodeResult<ContributionCounts> {
  const insertedChars: number | null = reqNum(data, 'insertedChars')
  const deletedChars: number | null = reqNum(data, 'deletedChars')
  const modifiedChars: number | null = reqNum(data, 'modifiedChars')
  const operations: number | null = reqNum(data, 'operations')
  const createdObjects: number | null = reqNum(data, 'createdObjects')
  const updatedObjects: number | null = reqNum(data, 'updatedObjects')
  const deletedObjects: number | null = reqNum(data, 'deletedObjects')
  const linkedObjects: number | null = reqNum(data, 'linkedObjects')
  const unlinkedObjects: number | null = reqNum(data, 'unlinkedObjects')
  if (insertedChars === null || deletedChars === null || modifiedChars === null ||
    operations === null || createdObjects === null || updatedObjects === null ||
    deletedObjects === null || linkedObjects === null || unlinkedObjects === null) {
    return err<ContributionCounts>('ContributionCounts: numeric field missing')
  }
  const value: ContributionCounts = {
    insertedChars: insertedChars,
    deletedChars: deletedChars,
    modifiedChars: modifiedChars,
    operations: operations,
    createdObjects: createdObjects,
    updatedObjects: updatedObjects,
    deletedObjects: deletedObjects,
    linkedObjects: linkedObjects,
    unlinkedObjects: unlinkedObjects
  }
  return ok<ContributionCounts>(value)
}

function decodeContributionActorStats(data: Object): DecodeResult<ContributionActorStats> {
  const actor: string | null = reqStr(data, 'actor')
  const countsObj: Object | null = reqObj(data, 'counts')
  const retainedChars: number | null = reqNum(data, 'retainedChars')
  if (actor === null || countsObj === null || retainedChars === null) {
    return err<ContributionActorStats>('ContributionActorStats: field missing')
  }
  const countsR: DecodeResult<ContributionCounts> = decodeContributionCounts(countsObj)
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionActorStats>(countsR.error ?? 'decode failed') }
  const value: ContributionActorStats = { actor: actor, counts: countsR.value, retainedChars: retainedChars }
  return ok<ContributionActorStats>(value)
}

function decodeContributionObjectTypeStats(data: Object): DecodeResult<ContributionObjectTypeStats> {
  const objectType: string | null = reqStr(data, 'objectType')
  const countsObj: Object | null = reqObj(data, 'counts')
  const retainedChars: number | null = reqNum(data, 'retainedChars')
  if (objectType === null || countsObj === null || retainedChars === null) {
    return err<ContributionObjectTypeStats>('ContributionObjectTypeStats: field missing')
  }
  const countsR: DecodeResult<ContributionCounts> = decodeContributionCounts(countsObj)
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionObjectTypeStats>(countsR.error ?? 'decode failed') }
  const value: ContributionObjectTypeStats = { objectType: objectType, counts: countsR.value, retainedChars: retainedChars }
  return ok<ContributionObjectTypeStats>(value)
}

function decodeContributionDayStats(data: Object): DecodeResult<ContributionDayStats> {
  const date: string | null = reqStr(data, 'date')
  const countsObj: Object | null = reqObj(data, 'counts')
  if (date === null || countsObj === null) { return err<ContributionDayStats>('ContributionDayStats: field missing') }
  const countsR: DecodeResult<ContributionCounts> = decodeContributionCounts(countsObj)
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDayStats>(countsR.error ?? 'decode failed') }
  return ok<ContributionDayStats>({ date: date, counts: countsR.value })
}

function decodeContributionDeviceStats(data: Object): DecodeResult<ContributionDeviceStats> {
  const deviceId: string | null = reqStr(data, 'deviceId')
  const countsObj: Object | null = reqObj(data, 'counts')
  if (deviceId === null || countsObj === null) { return err<ContributionDeviceStats>('ContributionDeviceStats: field missing') }
  const countsR: DecodeResult<ContributionCounts> = decodeContributionCounts(countsObj)
  if (!countsR.ok || countsR.value === undefined) { return err<ContributionDeviceStats>(countsR.error ?? 'decode failed') }
  return ok<ContributionDeviceStats>({ deviceId: deviceId, counts: countsR.value })
}

function decodeContributionStats(data: Object): DecodeResult<ContributionStats> {
  const rangeObj: Object | null = reqObj(data, 'range')
  if (rangeObj === null) { return err<ContributionStats>('ContributionStats: range missing') }
  const rangeR: DecodeResult<DateRange> = decodeDateRange(rangeObj)
  if (!rangeR.ok || rangeR.value === undefined) { return err<ContributionStats>(rangeR.error ?? 'decode failed') }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<ContributionStats>(projectIdR.error ?? 'projectId missing') }
  const totalObj: Object | null = reqObj(data, 'total')
  if (totalObj === null) { return err<ContributionStats>('ContributionStats: total missing') }
  const totalR: DecodeResult<ContributionCounts> = decodeContributionCounts(totalObj)
  if (!totalR.ok || totalR.value === undefined) { return err<ContributionStats>(totalR.error ?? 'decode failed') }
  const actorsArr: Array<Object> | null = reqArray(data, 'actors')
  if (actorsArr === null) { return err<ContributionStats>('ContributionStats: actors missing') }
  const actorsR: DecodeResult<ContributionActorStats[]> =
    decodeArray<ContributionActorStats>(actorsArr as Object, decodeContributionActorStats, 'actors')
  if (!actorsR.ok || actorsR.value === undefined) { return err<ContributionStats>(actorsR.error ?? 'decode failed') }
  const objectTypesArr: Array<Object> | null = reqArray(data, 'objectTypes')
  if (objectTypesArr === null) { return err<ContributionStats>('ContributionStats: objectTypes missing') }
  const objectTypesR: DecodeResult<ContributionObjectTypeStats[]> =
    decodeArray<ContributionObjectTypeStats>(objectTypesArr as Object, decodeContributionObjectTypeStats, 'objectTypes')
  if (!objectTypesR.ok || objectTypesR.value === undefined) { return err<ContributionStats>(objectTypesR.error ?? 'decode failed') }
  const daysArr: Array<Object> | null = reqArray(data, 'days')
  if (daysArr === null) { return err<ContributionStats>('ContributionStats: days missing') }
  const daysR: DecodeResult<ContributionDayStats[]> =
    decodeArray<ContributionDayStats>(daysArr as Object, decodeContributionDayStats, 'days')
  if (!daysR.ok || daysR.value === undefined) { return err<ContributionStats>(daysR.error ?? 'decode failed') }
  const devicesArr: Array<Object> | null = reqArray(data, 'devices')
  if (devicesArr === null) { return err<ContributionStats>('ContributionStats: devices missing') }
  const devicesR: DecodeResult<ContributionDeviceStats[]> =
    decodeArray<ContributionDeviceStats>(devicesArr as Object, decodeContributionDeviceStats, 'devices')
  if (!devicesR.ok || devicesR.value === undefined) { return err<ContributionStats>(devicesR.error ?? 'decode failed') }
  const retainedTotalChars: number | null = reqNum(data, 'retainedTotalChars')
  const historyScope: string | null = reqStr(data, 'historyScope')
  if (retainedTotalChars === null || historyScope === null) {
    return err<ContributionStats>('ContributionStats: retainedTotalChars/historyScope missing')
  }
  const value: ContributionStats = {
    range: rangeR.value,
    projectId: projectIdR.value,
    total: totalR.value,
    actors: actorsR.value,
    objectTypes: objectTypesR.value,
    days: daysR.value,
    devices: devicesR.value,
    retainedTotalChars: retainedTotalChars,
    historyScope: historyScope
  }
  return ok<ContributionStats>(value)
}

function decodeStarMapStatsRecord(data: Object): DecodeResult<StarMapStatsRecord> {
  const starmapId: string | null = reqStr(data, 'starmapId')
  const title: string | null = reqStr(data, 'title')
  const currentChars: number | null = reqNum(data, 'currentChars')
  const totalOperations: number | null = reqNum(data, 'totalOperations')
  const humanOperations: number | null = reqNum(data, 'humanOperations')
  const aiOperations: number | null = reqNum(data, 'aiOperations')
  const activeSeconds: number | null = reqNum(data, 'activeSeconds')
  if (starmapId === null || title === null || currentChars === null
      || totalOperations === null || humanOperations === null
      || aiOperations === null || activeSeconds === null) {
    return err<StarMapStatsRecord>('StarMapStatsRecord: required field missing')
  }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  return ok<StarMapStatsRecord>({
    starmapId: starmapId,
    projectId: projectIdR.ok ? projectIdR.value ?? null : null,
    title: title,
    currentChars: currentChars,
    insertedChars: reqNum(data, 'insertedChars') ?? 0,
    deletedChars: reqNum(data, 'deletedChars') ?? 0,
    modifiedChars: reqNum(data, 'modifiedChars') ?? 0,
    nodeOperations: reqNum(data, 'nodeOperations') ?? 0,
    edgeOperations: reqNum(data, 'edgeOperations') ?? 0,
    embedOperations: reqNum(data, 'embedOperations') ?? 0,
    linkOperations: reqNum(data, 'linkOperations') ?? 0,
    totalOperations: totalOperations,
    humanOperations: humanOperations,
    aiOperations: aiOperations,
    activeSeconds: activeSeconds
  })
}

function decodeStarMapStats(data: Object): DecodeResult<StarMapStatsSummary> {
  const recordsArr: Array<Object> | null = reqArray(data, 'starmaps')
  if (recordsArr === null) { return err<StarMapStatsSummary>('StarMapStatsSummary: starmaps missing') }
  const recordsR: DecodeResult<StarMapStatsRecord[]> =
    decodeArray<StarMapStatsRecord>(recordsArr as Object, decodeStarMapStatsRecord, 'starmaps')
  if (!recordsR.ok || recordsR.value === undefined) {
    return err<StarMapStatsSummary>(recordsR.error ?? 'starmaps decode failed')
  }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  return ok<StarMapStatsSummary>({
    projectId: projectIdR.ok ? projectIdR.value ?? null : null,
    totalRecords: reqNum(data, 'totalRecords') ?? recordsR.value.length,
    currentChars: reqNum(data, 'currentChars') ?? 0,
    insertedChars: reqNum(data, 'insertedChars') ?? 0,
    deletedChars: reqNum(data, 'deletedChars') ?? 0,
    modifiedChars: reqNum(data, 'modifiedChars') ?? 0,
    totalOperations: reqNum(data, 'totalOperations') ?? 0,
    humanOperations: reqNum(data, 'humanOperations') ?? 0,
    aiOperations: reqNum(data, 'aiOperations') ?? 0,
    activeSeconds: reqNum(data, 'activeSeconds') ?? 0,
    starmaps: recordsR.value,
    historyScope: reqStr(data, 'historyScope') ?? ''
  })
}


export function decodeWritingStatsExplorer(data: Object): DecodeResult<WritingStatsExplorer> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsExplorer>('WritingStatsExplorer: expected object')
  }
  const historyScope: string | null = reqStr(data, 'historyScope')
  if (historyScope === null) { return err<WritingStatsExplorer>('historyScope missing or not string') }
  const lifetimeObj: Object | null = reqObj(data, 'lifetime')
  if (lifetimeObj === null) { return err<WritingStatsExplorer>('lifetime missing or not object') }
  const lifetimeR: DecodeResult<WritingStatsLifetime> = decodeWritingStatsLifetime(lifetimeObj)
  if (!lifetimeR.ok || lifetimeR.value === undefined) { return err<WritingStatsExplorer>(lifetimeR.error ?? 'decode failed') }
  const cardsArr: Array<Object> | null = reqArray(data, 'periodCards')
  if (cardsArr === null) { return err<WritingStatsExplorer>('periodCards missing or not array') }
  const cardsR: DecodeResult<WritingStatsPeriodCard[]> =
    decodeArray<WritingStatsPeriodCard>(cardsArr as Object, decodeWritingStatsPeriodCard, 'periodCards')
  if (!cardsR.ok || cardsR.value === undefined) { return err<WritingStatsExplorer>(cardsR.error ?? 'decode failed') }
  const selectedObj: Object | null = reqObj(data, 'selected')
  if (selectedObj === null) { return err<WritingStatsExplorer>('selected missing or not object') }
  const selectedR: DecodeResult<WritingStatsSelectedPeriod> = decodeWritingStatsSelectedPeriod(selectedObj)
  if (!selectedR.ok || selectedR.value === undefined) { return err<WritingStatsExplorer>(selectedR.error ?? 'decode failed') }
  const contributionsObjR: DecodeResult<Object | undefined> = optObj(data, 'contributions')
  if (!contributionsObjR.ok) { return err<WritingStatsExplorer>(contributionsObjR.error ?? 'contributions decode failed') }
  let contributions: ContributionStats | null = null
  if (contributionsObjR.value !== undefined) {
    const contributionsR: DecodeResult<ContributionStats> = decodeContributionStats(contributionsObjR.value)
    if (!contributionsR.ok || contributionsR.value === undefined) {
      return err<WritingStatsExplorer>(contributionsR.error ?? 'contributions decode failed')
    }
    contributions = contributionsR.value
  }
  let starMap: StarMapStatsSummary | null = null
  const starMapObjR: DecodeResult<Object | undefined> = optObj(data, 'starMap')
  if (!starMapObjR.ok) { return err<WritingStatsExplorer>(starMapObjR.error ?? 'starMap decode failed') }
  if (starMapObjR.value !== undefined) {
    const starMapR: DecodeResult<StarMapStatsSummary> = decodeStarMapStats(starMapObjR.value)
    if (!starMapR.ok || starMapR.value === undefined) {
      return err<WritingStatsExplorer>(starMapR.error ?? 'starMap decode failed')
    }
    starMap = starMapR.value
  }
  const value: WritingStatsExplorer = {
    historyScope: historyScope,
    lifetime: lifetimeR.value,
    periodCards: cardsR.value,
    selected: selectedR.value,
    contributions: contributions,
    starMap: starMap
  }
  return ok<WritingStatsExplorer>(value)
}

// ─── Issue #956：每日码字日历（WritingStatsHeatmapDto） ───

function decodeWritingStatsHeatmapDay(data: Object): DecodeResult<WritingStatsHeatmapDay> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmapDay>('WritingStatsHeatmapDay: expected object')
  }
  const date: string | null = reqStr(data, 'date')
  if (date === null) { return err<WritingStatsHeatmapDay>('day.date missing or not string') }
  const humanTypedChars: number | null = reqNum(data, 'humanTypedChars')
  if (humanTypedChars === null || humanTypedChars < 0) {
    return err<WritingStatsHeatmapDay>('day.humanTypedChars missing or negative')
  }
  const intensity: number | null = reqNum(data, 'intensity')
  if (intensity === null || intensity < 0 || intensity > 4) {
    return err<WritingStatsHeatmapDay>('day.intensity missing or outside 0..4')
  }
  const status: string | null = reqStr(data, 'status')
  if (status === null || (status !== 'known' && status !== 'unknown' && status !== 'future')) {
    return err<WritingStatsHeatmapDay>('day.status missing or invalid')
  }
  return ok<WritingStatsHeatmapDay>({
    date: date,
    humanTypedChars: humanTypedChars,
    intensity: intensity,
    status: status
  })
}

export function decodeWritingStatsHeatmap(data: Object): DecodeResult<WritingStatsHeatmap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<WritingStatsHeatmap>('WritingStatsHeatmap: expected object')
  }
  const year: number | null = reqNum(data, 'year')
  if (year === null) { return err<WritingStatsHeatmap>('year missing or not number') }
  const startDate: string | null = reqStr(data, 'startDate')
  if (startDate === null) { return err<WritingStatsHeatmap>('startDate missing or not string') }
  const endDate: string | null = reqStr(data, 'endDate')
  if (endDate === null) { return err<WritingStatsHeatmap>('endDate missing or not string') }
  const historyScope: string | null = reqStr(data, 'historyScope')
  if (historyScope === null) { return err<WritingStatsHeatmap>('historyScope missing or not string') }
  const daysArr: Array<Object> | null = reqArray(data, 'days')
  if (daysArr === null) { return err<WritingStatsHeatmap>('days missing or not array') }
  const daysR: DecodeResult<WritingStatsHeatmapDay[]> =
    decodeArray<WritingStatsHeatmapDay>(daysArr as Object, decodeWritingStatsHeatmapDay, 'days')
  if (!daysR.ok || daysR.value === undefined) { return err<WritingStatsHeatmap>(daysR.error ?? 'decode failed') }
  return ok<WritingStatsHeatmap>({
    year: year,
    startDate: startDate,
    endDate: endDate,
    historyScope: historyScope,
    days: daysR.value
  })
}

export function decodeSpeedCurvePoint(data: Object): DecodeResult<SpeedCurvePoint> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurvePoint>('SpeedCurvePoint: expected object')
  }
  const startMs: number | null = reqNum(data, 'startMs')
  if (startMs === null) { return err<SpeedCurvePoint>('startMs missing or not number') }
  const endMs: number | null = reqNum(data, 'endMs')
  if (endMs === null) { return err<SpeedCurvePoint>('endMs missing or not number') }
  const charsTyped: number | null = reqNum(data, 'charsTyped')
  if (charsTyped === null) { return err<SpeedCurvePoint>('charsTyped missing or not number') }
  const charsPerMinute: number | null = reqNum(data, 'charsPerMinute')
  if (charsPerMinute === null) { return err<SpeedCurvePoint>('charsPerMinute missing or not number') }
  return ok<SpeedCurvePoint>({
    startMs: startMs,
    endMs: endMs,
    charsTyped: charsTyped,
    charsPerMinute: charsPerMinute
  })
}

export function decodeSpeedCurve(data: Object): DecodeResult<SpeedCurve> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SpeedCurve>('SpeedCurve: expected object')
  }
  const rangeObj: Object | null = reqObj(data, 'range')
  if (rangeObj === null) { return err<SpeedCurve>('range missing or not object') }
  const startDate: string | null = reqStr(rangeObj, 'startDate')
  if (startDate === null) { return err<SpeedCurve>('range.startDate missing or not string') }
  const endDate: string | null = reqStr(rangeObj, 'endDate')
  if (endDate === null) { return err<SpeedCurve>('range.endDate missing or not string') }
  const bucketMinutes: number | null = reqNum(data, 'bucketMinutes')
  if (bucketMinutes === null) { return err<SpeedCurve>('bucketMinutes missing or not number') }
  const bucketsArr: Array<Object> | null = reqArray(data, 'buckets')
  if (bucketsArr === null) { return err<SpeedCurve>('buckets missing or not array') }
  const buckets: DecodeResult<SpeedCurvePoint[]> =
    decodeArray<SpeedCurvePoint>(bucketsArr as Object, decodeSpeedCurvePoint, 'buckets')
  if (!buckets.ok || buckets.value === undefined) { return err<SpeedCurve>(buckets.error ?? 'decode failed') }
  return ok<SpeedCurve>({
    range: { startDate: startDate, endDate: endDate },
    bucketMinutes: bucketMinutes,
    buckets: buckets.value
  })
}

export function decodeCurrentWritingSpeed(data: Object): DecodeResult<CurrentWritingSpeed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CurrentWritingSpeed>('CurrentWritingSpeed: expected object')
  }
  const windowSeconds: number | null = reqNum(data, 'windowSeconds')
  if (windowSeconds === null) { return err<CurrentWritingSpeed>('windowSeconds missing or not number') }
  const sampledAtMs: number | null = reqNum(data, 'sampledAtMs')
  if (sampledAtMs === null) { return err<CurrentWritingSpeed>('sampledAtMs missing or not number') }
  const charsTyped: number | null = reqNum(data, 'charsTyped')
  if (charsTyped === null) { return err<CurrentWritingSpeed>('charsTyped missing or not number') }
  const charsPerMinute: number | null = reqNum(data, 'charsPerMinute')
  if (charsPerMinute === null) { return err<CurrentWritingSpeed>('charsPerMinute missing or not number') }
  return ok<CurrentWritingSpeed>({
    windowSeconds: windowSeconds,
    sampledAtMs: sampledAtMs,
    charsTyped: charsTyped,
    charsPerMinute: charsPerMinute
  })
}

export function decodeProjectTree(data: Object): DecodeResult<ProjectTree> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProjectTree>('ProjectTree: expected object')
  }
  const projectObj: Object | null = reqObj(data, 'project')
  if (projectObj === null) { return err<ProjectTree>('project missing or not object') }
  const projectR: DecodeResult<Project> = decodeProject(projectObj)
  if (!projectR.ok || projectR.value === undefined) { return err<ProjectTree>(`project: ${projectR.error}`) }
  const volumesArr: Array<Object> | null = reqArray(data, 'volumes')
  if (volumesArr === null) { return err<ProjectTree>('volumes missing or not array') }
  const volumes: VolumeTree[] = []
  for (let i = 0; i < volumesArr.length; i++) {
    const vtObj: Object = volumesArr[i]
    if (typeof vtObj !== 'object' || vtObj === null || Array.isArray(vtObj)) {
      return err<ProjectTree>(`volumes[${i}]: not object`)
    }
    const volObj: Object | null = reqObj(vtObj, 'volume')
    if (volObj === null) { return err<ProjectTree>(`volumes[${i}].volume missing or not object`) }
    const volR: DecodeResult<Volume> = decodeVolume(volObj)
    if (!volR.ok || volR.value === undefined) { return err<ProjectTree>(`volumes[${i}].volume: ${volR.error}`) }
    const chArr: Array<Object> | null = reqArray(vtObj, 'chapters')
    if (chArr === null) { return err<ProjectTree>(`volumes[${i}].chapters missing or not array`) }
    const chR: DecodeResult<ChapterMeta[]> = decodeArray<ChapterMeta>(chArr as Object, decodeChapterMeta, `volumes[${i}].chapters`)
    if (!chR.ok || chR.value === undefined) { return err<ProjectTree>(chR.error ?? 'decode failed') }
    volumes.push({ volume: volR.value, chapters: chR.value })
  }
  const statsObj: Object | null = reqObj(data, 'stats')
  if (statsObj === null) { return err<ProjectTree>('stats missing or not object') }
  const statsR: DecodeResult<ProjectStats> = decodeProjectStats(statsObj)
  if (!statsR.ok || statsR.value === undefined) { return err<ProjectTree>(`stats: ${statsR.error}`) }
  const value: ProjectTree = {
    project: projectR.value,
    volumes: volumes,
    stats: statsR.value
  }
  return ok<ProjectTree>(value)
}

// ─── StarMap Decoders ───

export function decodeStarMapMeta(data: Object): DecodeResult<StarMapMeta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapMeta>('StarMapMeta: expected object')
  }
  const starmapId: string | null = reqStr(data, 'starmapId')
  if (starmapId === null) { return err<StarMapMeta>('starmapId missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<StarMapMeta>('title missing or not string') }
  const description: string | null = reqStr(data, 'description')
  if (description === null) { return err<StarMapMeta>('description missing or not string') }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<StarMapMeta>(`StarMapMeta.${projectIdR.error ?? 'decode failed'}`) }
  const accentColor: string | null = reqStr(data, 'accentColor')
  if (accentColor === null) { return err<StarMapMeta>('accentColor missing or not string') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<StarMapMeta>('createdAt missing or not number') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<StarMapMeta>('updatedAt missing or not number') }
  const value: StarMapMeta = {
    starmapId: starmapId,
    title: title,
    description: description,
    projectId: projectIdR.value,
    accentColor: accentColor,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok<StarMapMeta>(value)
}

export function decodeCreateStarmapChildEmbedResult(data: Object): DecodeResult<CreateStarmapChildEmbedResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<CreateStarmapChildEmbedResult>('CreateStarmapChildEmbedResult: expected object')
  }
  const starmapObj: Object | null = reqObj(data, 'starmap')
  if (starmapObj === null) { return err<CreateStarmapChildEmbedResult>('starmap missing or not object') }
  const starmapR: DecodeResult<StarMapMeta> = decodeStarMapMeta(starmapObj)
  if (!starmapR.ok || starmapR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`starmap: ${starmapR.error ?? 'decode failed'}`) }
  const embedObj: Object | null = reqObj(data, 'embed')
  if (embedObj === null) { return err<CreateStarmapChildEmbedResult>('embed missing or not object') }
  const embedR: DecodeResult<StarMapEmbed> = decodeStarMapEmbed(embedObj)
  if (!embedR.ok || embedR.value === undefined) { return err<CreateStarmapChildEmbedResult>(`embed: ${embedR.error ?? 'decode failed'}`) }
  const pending: boolean | null = reqBool(data, 'pending')
  if (pending === null) { return err<CreateStarmapChildEmbedResult>('pending missing or not boolean') }
  const value: CreateStarmapChildEmbedResult = {
    starmap: starmapR.value,
    embed: embedR.value,
    pending: pending
  }
  return ok<CreateStarmapChildEmbedResult>(value)
}

function decodeStarMapNodeContent(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapNodeContent> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapNodeContent: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err('type missing') }
  const summaryR = nullStr(data, 'summary')
  if (!summaryR.ok || summaryR.value === undefined) { return err(`StarMapNodeContent.${summaryR.error ?? 'decode failed'}`) }
  const bodyR = nullStr(data, 'body')
  if (!bodyR.ok || bodyR.value === undefined) { return err(`StarMapNodeContent.${bodyR.error ?? 'decode failed'}`) }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err(`StarMapNodeContent.${projectIdR.error ?? 'decode failed'}`) }
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err(`StarMapNodeContent.${volumeIdR.error ?? 'decode failed'}`) }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err(`StarMapNodeContent.${chapterIdR.error ?? 'decode failed'}`) }
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok || rangeStartR.value === undefined) { return err(`StarMapNodeContent.${rangeStartR.error ?? 'decode failed'}`) }
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok || rangeEndR.value === undefined) { return err(`StarMapNodeContent.${rangeEndR.error ?? 'decode failed'}`) }
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok || entityTypeR.value === undefined) { return err(`StarMapNodeContent.${entityTypeR.error ?? 'decode failed'}`) }
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok || entityIdR.value === undefined) { return err(`StarMapNodeContent.${entityIdR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapNodeContent = {
    type: type,
    summary: summaryR.value,
    body: bodyR.value,
    projectId: projectIdR.value,
    volumeId: volumeIdR.value,
    chapterId: chapterIdR.value,
    rangeStart: rangeStartR.value,
    rangeEnd: rangeEndR.value,
    entityType: entityTypeR.value,
    entityId: entityIdR.value
  }; return ok(value)
}

function decodeStarMapAnchorTarget(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapAnchorTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapAnchorTarget: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err('type missing') }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err(`StarMapAnchorTarget.${projectIdR.error ?? 'decode failed'}`) }
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err(`StarMapAnchorTarget.${volumeIdR.error ?? 'decode failed'}`) }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err(`StarMapAnchorTarget.${chapterIdR.error ?? 'decode failed'}`) }
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok || rangeStartR.value === undefined) { return err(`StarMapAnchorTarget.${rangeStartR.error ?? 'decode failed'}`) }
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok || rangeEndR.value === undefined) { return err(`StarMapAnchorTarget.${rangeEndR.error ?? 'decode failed'}`) }
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok || entityIdR.value === undefined) { return err(`StarMapAnchorTarget.${entityIdR.error ?? 'decode failed'}`) }
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok || entityTypeR.value === undefined) { return err(`StarMapAnchorTarget.${entityTypeR.error ?? 'decode failed'}`) }
  const starmapIdR = nullStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err(`StarMapAnchorTarget.${starmapIdR.error ?? 'decode failed'}`) }
  const payloadR = nullStr(data, 'payload')
  if (!payloadR.ok || payloadR.value === undefined) { return err(`StarMapAnchorTarget.${payloadR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapAnchorTarget = {
    type: type,
    projectId: projectIdR.value,
    volumeId: volumeIdR.value,
    chapterId: chapterIdR.value,
    rangeStart: rangeStartR.value,
    rangeEnd: rangeEndR.value,
    entityId: entityIdR.value,
    entityType: entityTypeR.value,
    starmapId: starmapIdR.value,
    payload: payloadR.value
  }; return ok(value)
}

function decodeStarMapAnchor(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapAnchor> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapAnchor: expected object')
  }
  const anchorId: string | null = reqStr(data, 'anchorId')
  if (anchorId === null) { return err('anchorId missing') }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err('target missing or not object') }
  const targetR = decodeStarMapAnchorTarget(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err(`target: ${targetR.error}`) }
  const role: string | null = reqStr(data, 'role')
  if (role === null) { return err('role missing') }
  const labelR = nullStr(data, 'label')
  if (!labelR.ok || labelR.value === undefined) { return err(`StarMapAnchor.${labelR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapAnchor = {
    anchorId: anchorId,
    target: targetR.value,
    label: labelR.value,
    role: role as import('../dto/StarMapDtos').AnchorRole
  }; return ok(value)
}

function decodeStarMapPortal(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapPortal> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapPortal: expected object')
  }
  const destinationStarmapId: string | null = reqStr(data, 'destinationStarmapId')
  if (destinationStarmapId === null) { return err('destinationStarmapId missing') }
  const destinationTargetObjR: DecodeResult<Object | null> = nullObj(data, 'destinationTarget')
  if (!destinationTargetObjR.ok || destinationTargetObjR.value === undefined) { return err(`StarMapPortal.${destinationTargetObjR.error ?? 'decode failed'}`) }
  let destinationTarget: import('../dto/StarMapDtos').StarMapTargetDetail | null = null
  if (destinationTargetObjR.value !== null) {
    const destinationTargetR = decodeStarMapTargetDetail(destinationTargetObjR.value)
    if (!destinationTargetR.ok || destinationTargetR.value === undefined) { return err(`destinationTarget: ${destinationTargetR.error}`) }
    destinationTarget = destinationTargetR.value
  }
  const value: import('../dto/StarMapDtos').StarMapPortal = {
    destinationStarmapId: destinationStarmapId,
    destinationTarget: destinationTarget
  }; return ok(value)
}

function decodeStarMapProvenance(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapProvenance> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapProvenance: expected object')
  }
  const source: string | null = reqStr(data, 'source')
  if (source === null) { return err('source missing') }
  const reviewStatus: string | null = reqStr(data, 'reviewStatus')
  if (reviewStatus === null) { return err('reviewStatus missing') }
  const sourceIdR = nullStr(data, 'sourceId')
  if (!sourceIdR.ok || sourceIdR.value === undefined) { return err(`StarMapProvenance.${sourceIdR.error ?? 'decode failed'}`) }
  const generatedByR = nullStr(data, 'generatedBy')
  if (!generatedByR.ok || generatedByR.value === undefined) { return err(`StarMapProvenance.${generatedByR.error ?? 'decode failed'}`) }
  const promptIdR = nullStr(data, 'promptId')
  if (!promptIdR.ok || promptIdR.value === undefined) { return err(`StarMapProvenance.${promptIdR.error ?? 'decode failed'}`) }
  const createdFromAnchorR = nullStr(data, 'createdFromAnchor')
  if (!createdFromAnchorR.ok || createdFromAnchorR.value === undefined) { return err(`StarMapProvenance.${createdFromAnchorR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapProvenance = {
    source: source as import('../dto/StarMapDtos').SourceKind,
    sourceId: sourceIdR.value,
    generatedBy: generatedByR.value,
    promptId: promptIdR.value,
    reviewStatus: reviewStatus as import('../dto/StarMapDtos').ReviewStatus,
    createdFromAnchor: createdFromAnchorR.value
  }; return ok(value)
}

export function decodeStarMapNode(data: Object): DecodeResult<StarMapNode> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapNode>('StarMapNode: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<StarMapNode>('id missing or not string') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<StarMapNode>('title missing or not string') }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<StarMapNode>('kind missing or not string') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<StarMapNode>('createdAt missing or not number') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<StarMapNode>('updatedAt missing or not number') }
  const contentObj: Object | null = reqObj(data, 'content')
  if (contentObj === null) { return err<StarMapNode>('content missing or not object') }
  const contentR = decodeStarMapNodeContent(contentObj)
  if (!contentR.ok || contentR.value === undefined) { return err<StarMapNode>(`content: ${contentR.error}`) }
  const anchorsArr: Array<Object> | null = reqArray(data, 'anchors')
  if (anchorsArr === null) { return err<StarMapNode>('anchors missing or not array') }
  const anchors: import('../dto/StarMapDtos').StarMapAnchor[] = []
  for (let i = 0; i < anchorsArr.length; i++) {
    const aR = decodeStarMapAnchor(anchorsArr[i])
    if (!aR.ok || aR.value === undefined) { return err<StarMapNode>(`anchors[${i}]: ${aR.error}`) }
    anchors.push(aR.value)
  }
  const positionObj: Object | null = reqObj(data, 'position')
  if (positionObj === null) { return err<StarMapNode>('position missing or not object') }
  const posX: number | null = reqNum(positionObj, 'x')
  if (posX === null) { return err<StarMapNode>('position.x missing or not number') }
  const posY: number | null = reqNum(positionObj, 'y')
  if (posY === null) { return err<StarMapNode>('position.y missing or not number') }
  const position: StarMapPoint = { x: posX, y: posY }
  const styleObj: Object | null = reqObj(data, 'style')
  if (styleObj === null) { return err<StarMapNode>('style missing or not object') }
  const fillColorR: DecodeResult<string | null> = nullStr(styleObj, 'fillColor')
  if (!fillColorR.ok || fillColorR.value === undefined) { return err<StarMapNode>(`style.fillColor: ${fillColorR.error ?? 'decode failed'}`) }
  const style: StarMapNodeStyle = { fillColor: fillColorR.value }
  const provenanceObj: Object | null = reqObj(data, 'provenance')
  if (provenanceObj === null) { return err<StarMapNode>('provenance missing or not object') }
  const provenanceR = decodeStarMapProvenance(provenanceObj)
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapNode>(`provenance: ${provenanceR.error}`) }
  // #1060：节点不再有 tags（标签改 annotations 关系命令，按 assetId 绑定）。
  // assetId / definitionRevision 都带 `#[serde(default)]`：旧数据没有这两个键，
  // 分别按空串 / 0 解码；标签与内容版本由 Core 的共享素材本体负责。
  // Issue #1073：assetId 只做兼容读取——旧 Core 数据里节点本体的字段名是 targetNodeId。
  // 先读 assetId，为空再读 targetNodeId，仍为空保留空串（不报错，也不写回字段）。
  const assetIdRaw: string | null = reqStr(data, 'assetId')
  const targetNodeIdRaw: string | null = reqStr(data, 'targetNodeId')
  const assetId: string = assetIdRaw !== null && assetIdRaw.length > 0
    ? assetIdRaw
    : (targetNodeIdRaw ?? '')
  const definitionRevision: number = reqNum(data, 'definitionRevision') ?? 0
  const portalObjR: DecodeResult<Object | null> = nullObj(data, 'portal')
  if (!portalObjR.ok || portalObjR.value === undefined) { return err<StarMapNode>(`StarMapNode.${portalObjR.error ?? 'decode failed'}`) }
  let portal: import('../dto/StarMapDtos').StarMapPortal | null = null
  if (portalObjR.value !== null) {
    const portalR = decodeStarMapPortal(portalObjR.value)
    if (!portalR.ok || portalR.value === undefined) { return err<StarMapNode>(`portal: ${portalR.error}`) }
    portal = portalR.value
  }
  const payloadR: DecodeResult<string | null> = nullStr(data, 'payload')
  if (!payloadR.ok || payloadR.value === undefined) { return err<StarMapNode>(`StarMapNode.${payloadR.error ?? 'decode failed'}`) }
  const value: StarMapNode = {
    id: id,
    assetId: assetId,
    title: title,
    kind: kind as NodeType,
    payload: payloadR.value,
    content: contentR.value,
    anchors: anchors,
    portal: portal,
    position: position,
    style: style,
    provenance: provenanceR.value,
    createdAt: createdAt,
    updatedAt: updatedAt,
    definitionRevision: definitionRevision
  }
  return ok<StarMapNode>(value)
}

export function decodeStarMapEdge(data: Object): DecodeResult<StarMapEdge> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEdge>('StarMapEdge: expected object')
  }
  const id: string | null = reqStr(data, 'id')
  if (id === null) { return err<StarMapEdge>('id missing or not string') }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<StarMapEdge>('kind missing or not string') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<StarMapEdge>('createdAt missing or not number') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<StarMapEdge>('updatedAt missing or not number') }
  const fromObj: Object | null = reqObj(data, 'from')
  if (fromObj === null) { return err<StarMapEdge>('from missing or not object') }
  const fromR = decodeStarMapTargetPath(fromObj)
  if (!fromR.ok || fromR.value === undefined) { return err<StarMapEdge>(`from: ${fromR.error}`) }
  const toObj: Object | null = reqObj(data, 'to')
  if (toObj === null) { return err<StarMapEdge>('to missing or not object') }
  const toR = decodeStarMapTargetPath(toObj)
  if (!toR.ok || toR.value === undefined) { return err<StarMapEdge>(`to: ${toR.error}`) }
  const labelR: DecodeResult<string | null> = nullStr(data, 'label')
  if (!labelR.ok || labelR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.${labelR.error ?? 'decode failed'}`) }
  const payloadR: DecodeResult<string | null> = nullStr(data, 'payload')
  if (!payloadR.ok || payloadR.value === undefined) { return err<StarMapEdge>(`StarMapEdge.${payloadR.error ?? 'decode failed'}`) }
  const value: StarMapEdge = {
    id: id,
    from: fromR.value,
    to: toR.value,
    kind: kind as EdgeKind,
    label: labelR.value,
    payload: payloadR.value,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok<StarMapEdge>(value)
}

export function decodeStarMapEmbed(data: Object): DecodeResult<StarMapEmbed> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapEmbed>('StarMapEmbed: expected object')
  }
  const instanceId: string | null = reqStr(data, 'instanceId')
  if (instanceId === null) { return err<StarMapEmbed>('instanceId missing') }
  const targetStarmapId: string | null = reqStr(data, 'targetStarmapId')
  if (targetStarmapId === null) { return err<StarMapEmbed>('targetStarmapId missing') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<StarMapEmbed>('createdAt missing') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<StarMapEmbed>('updatedAt missing') }
  const positionObj: Object | null = reqObj(data, 'position')
  if (positionObj === null) { return err<StarMapEmbed>('position missing or not object') }
  const posX: number | null = reqNum(positionObj, 'x')
  if (posX === null) { return err<StarMapEmbed>('position.x missing or not number') }
  const posY: number | null = reqNum(positionObj, 'y')
  if (posY === null) { return err<StarMapEmbed>('position.y missing or not number') }
  const position: StarMapPoint = { x: posX, y: posY }
  const provenanceObj: Object | null = reqObj(data, 'provenance')
  if (provenanceObj === null) { return err<StarMapEmbed>('provenance missing or not object') }
  const provenanceR = decodeStarMapProvenance(provenanceObj)
  if (!provenanceR.ok || provenanceR.value === undefined) { return err<StarMapEmbed>(`provenance: ${provenanceR.error}`) }
  const hostPathObj: Object | null = reqObj(data, 'hostPath')
  if (hostPathObj === null) { return err<StarMapEmbed>('hostPath missing or not object') }
  const hostPathR = decodeStarMapTargetPath(hostPathObj)
  if (!hostPathR.ok || hostPathR.value === undefined) { return err<StarMapEmbed>(`hostPath: ${hostPathR.error}`) }
  const labelR: DecodeResult<string | null> = nullStr(data, 'label')
  if (!labelR.ok || labelR.value === undefined) { return err<StarMapEmbed>(`StarMapEmbed.${labelR.error ?? 'decode failed'}`) }
  const value: StarMapEmbed = {
    instanceId: instanceId,
    targetStarmapId: targetStarmapId,
    label: labelR.value,
    position: position,
    hostPath: hostPathR.value,
    provenance: provenanceR.value,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok<StarMapEmbed>(value)
}

function decodeStarMapPathSegment(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapPathSegment> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapPathSegment: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err('type missing') }
  const instanceIdR = nullStr(data, 'instanceId')
  if (!instanceIdR.ok || instanceIdR.value === undefined) { return err(`StarMapPathSegment.${instanceIdR.error ?? 'decode failed'}`) }
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok || nodeIdR.value === undefined) { return err(`StarMapPathSegment.${nodeIdR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapPathSegment = {
    type: type,
    instanceId: instanceIdR.value,
    nodeId: nodeIdR.value
  }; return ok(value)
}

function decodeStarMapTargetDetail(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapTargetDetail> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapTargetDetail: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err('type missing') }
  const nodeIdR = nullStr(data, 'nodeId')
  if (!nodeIdR.ok || nodeIdR.value === undefined) { return err(`StarMapTargetDetail.${nodeIdR.error ?? 'decode failed'}`) }
  const anchorIdR = nullStr(data, 'anchorId')
  if (!anchorIdR.ok || anchorIdR.value === undefined) { return err(`StarMapTargetDetail.${anchorIdR.error ?? 'decode failed'}`) }
  const projectIdR = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err(`StarMapTargetDetail.${projectIdR.error ?? 'decode failed'}`) }
  const volumeIdR = nullStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err(`StarMapTargetDetail.${volumeIdR.error ?? 'decode failed'}`) }
  const chapterIdR = nullStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err(`StarMapTargetDetail.${chapterIdR.error ?? 'decode failed'}`) }
  const rangeStartR = nullNum(data, 'rangeStart')
  if (!rangeStartR.ok || rangeStartR.value === undefined) { return err(`StarMapTargetDetail.${rangeStartR.error ?? 'decode failed'}`) }
  const rangeEndR = nullNum(data, 'rangeEnd')
  if (!rangeEndR.ok || rangeEndR.value === undefined) { return err(`StarMapTargetDetail.${rangeEndR.error ?? 'decode failed'}`) }
  const entityTypeR = nullStr(data, 'entityType')
  if (!entityTypeR.ok || entityTypeR.value === undefined) { return err(`StarMapTargetDetail.${entityTypeR.error ?? 'decode failed'}`) }
  const entityIdR = nullStr(data, 'entityId')
  if (!entityIdR.ok || entityIdR.value === undefined) { return err(`StarMapTargetDetail.${entityIdR.error ?? 'decode failed'}`) }
  const value: import('../dto/StarMapDtos').StarMapTargetDetail = {
    type: type,
    nodeId: nodeIdR.value,
    anchorId: anchorIdR.value,
    projectId: projectIdR.value,
    volumeId: volumeIdR.value,
    chapterId: chapterIdR.value,
    rangeStart: rangeStartR.value,
    rangeEnd: rangeEndR.value,
    entityType: entityTypeR.value,
    entityId: entityIdR.value
  }; return ok(value)
}

export function decodeStarMapTargetPath(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapTargetPath> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('StarMapTargetPath: expected object')
  }
  const starmapId: string | null = reqStr(data, 'starmapId')
  if (starmapId === null) { return err('starmapId missing') }
  const segmentsArr: Array<Object> | null = reqArray(data, 'segments')
  if (segmentsArr === null) { return err('segments missing or not array') }
  const segments: import('../dto/StarMapDtos').StarMapPathSegment[] = []
  for (let i = 0; i < segmentsArr.length; i++) {
    const sR = decodeStarMapPathSegment(segmentsArr[i])
    if (!sR.ok || sR.value === undefined) { return err(`segments[${i}]: ${sR.error}`) }
    segments.push(sR.value)
  }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err('target missing or not object') }
  const targetR = decodeStarMapTargetDetail(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err(`target: ${targetR.error}`) }
  const value: import('../dto/StarMapDtos').StarMapTargetPath = {
    starmapId: starmapId,
    segments: segments,
    target: targetR.value
  }; return ok(value)
}

function decodeStarMapLink(data: Object): DecodeResult<StarMapLink> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapLink>('StarMapLink: expected object')
  }
  const linkId: string | null = reqStr(data, 'linkId')
  if (linkId === null) { return err<StarMapLink>('linkId missing') }
  const sourceObj: Object | null = reqObj(data, 'source')
  if (sourceObj === null) { return err<StarMapLink>('source missing or not object') }
  const sourceR = decodeStarMapTargetPath(sourceObj)
  if (!sourceR.ok || sourceR.value === undefined) { return err<StarMapLink>(`source: ${sourceR.error}`) }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err<StarMapLink>('target missing or not object') }
  const targetR = decodeStarMapTargetPath(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err<StarMapLink>(`target: ${targetR.error}`) }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<StarMapLink>('createdAt missing') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<StarMapLink>('updatedAt missing') }
  const labelR: DecodeResult<string | null> = nullStr(data, 'label')
  if (!labelR.ok || labelR.value === undefined) { return err<StarMapLink>(`StarMapLink.${labelR.error ?? 'decode failed'}`) }
  const value: StarMapLink = {
    linkId: linkId,
    source: sourceR.value,
    target: targetR.value,
    label: labelR.value,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok<StarMapLink>(value)
}

export function decodeStarMapGraph(data: Object): DecodeResult<StarMapGraph> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<StarMapGraph>('StarMapGraph: expected object')
  }
  const schemaVersion: number | null = reqNum(data, 'schemaVersion')
  if (schemaVersion === null) { return err<StarMapGraph>('schemaVersion missing') }
  const starmapId: string | null = reqStr(data, 'starmapId')
  if (starmapId === null) { return err<StarMapGraph>('starmapId missing') }
  const nodesArr: Array<Object> | null = reqArray(data, 'nodes')
  if (nodesArr === null) { return err<StarMapGraph>('nodes missing or not array') }
  const nodesR: DecodeResult<StarMapNode[]> = decodeArray<StarMapNode>(nodesArr as Object, decodeStarMapNode, 'nodes')
  if (!nodesR.ok || nodesR.value === undefined) { return err<StarMapGraph>(nodesR.error ?? 'decode failed') }
  const edgesArr: Array<Object> | null = reqArray(data, 'edges')
  if (edgesArr === null) { return err<StarMapGraph>('edges missing or not array') }
  const edgesR: DecodeResult<StarMapEdge[]> = decodeArray<StarMapEdge>(edgesArr as Object, decodeStarMapEdge, 'edges')
  if (!edgesR.ok || edgesR.value === undefined) { return err<StarMapGraph>(edgesR.error ?? 'decode failed') }
  const embedsArr: Array<Object> | null = reqArray(data, 'embeds')
  if (embedsArr === null) { return err<StarMapGraph>('embeds missing or not array') }
  const embedsR: DecodeResult<StarMapEmbed[]> = decodeArray<StarMapEmbed>(embedsArr as Object, decodeStarMapEmbed, 'embeds')
  if (!embedsR.ok || embedsR.value === undefined) { return err<StarMapGraph>(embedsR.error ?? 'decode failed') }
  const linksArr: Array<Object> | null = reqArray(data, 'links')
  if (linksArr === null) { return err<StarMapGraph>('links missing or not array') }
  const linksR: DecodeResult<StarMapLink[]> = decodeArray<StarMapLink>(linksArr as Object, decodeStarMapLink, 'links')
  if (!linksR.ok || linksR.value === undefined) { return err<StarMapGraph>(linksR.error ?? 'decode failed') }
  const value: StarMapGraph = {
    schemaVersion: schemaVersion,
    starmapId: starmapId,
    nodes: nodesR.value,
    edges: edgesR.value,
    embeds: embedsR.value,
    links: linksR.value
  }
  return ok<StarMapGraph>(value)
}

// ─── Sync Decoders ───

function decodeSyncConflict(data: Object): DecodeResult<SyncConflict> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConflict>('SyncConflict: expected object')
  }
  const localPath: string | null = reqStr(data, 'localPath')
  if (localPath === null) { return err<SyncConflict>('localPath missing') }
  const remotePath: string | null = reqStr(data, 'remotePath')
  if (remotePath === null) { return err<SyncConflict>('remotePath missing') }
  const localHash: string | null = reqStr(data, 'localHash')
  if (localHash === null) { return err<SyncConflict>('localHash missing') }
  const remoteHash: string | null = reqStr(data, 'remoteHash')
  if (remoteHash === null) { return err<SyncConflict>('remoteHash missing') }
  const baseHash: string | null = reqStr(data, 'baseHash')
  if (baseHash === null) { return err<SyncConflict>('baseHash missing') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<SyncConflict>('createdAt missing') }
  const description: string | null = reqStr(data, 'description')
  if (description === null) { return err<SyncConflict>('description missing') }
  // kind: Core 侧 #[serde(default = "both_changed")]，老数据可能缺失 → 默认 "both_changed"
  const kindRaw: string | null = reqStr(data, 'kind')
  const kind: string = kindRaw !== null ? kindRaw : 'both_changed'
  // remoteSnapshotPath: Core 侧 Option<String>，恒发该键（string 或 null）
  const remoteSnapshotPathR: DecodeResult<string | null> = nullStr(data, 'remoteSnapshotPath')
  if (!remoteSnapshotPathR.ok || remoteSnapshotPathR.value === undefined) { return err<SyncConflict>(`SyncConflict.${remoteSnapshotPathR.error ?? 'decode failed'}`) }
  return ok<SyncConflict>({
    localPath: localPath, remotePath: remotePath, localHash: localHash, remoteHash: remoteHash,
    baseHash: baseHash, createdAt: createdAt, description: description,
    kind: kind, remoteSnapshotPath: remoteSnapshotPathR.value
  })
}

export function decodeProviderConfig(data: Object): DecodeResult<ProviderConfig> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProviderConfig>('ProviderConfig: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err<ProviderConfig>('ProviderConfig.type missing or not string') }
  const remoteUrl: string | null = reqStr(data, 'remote_url')
  if (remoteUrl === null) { return err<ProviderConfig>('ProviderConfig.remote_url missing or not string') }
  const branch: string | null = reqStr(data, 'branch')
  if (branch === null) { return err<ProviderConfig>('ProviderConfig.branch missing or not string') }
  const username: string | null = reqStr(data, 'username')
  if (username === null) { return err<ProviderConfig>('ProviderConfig.username missing or not string') }
  const transport: string | null = nullStr(data, 'transport').value ?? null
  return ok<ProviderConfig>({ type: type, remote_url: remoteUrl, branch: branch, username: username, transport: transport })
}

export function decodeProviderSecrets(data: Object): DecodeResult<ProviderSecrets> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ProviderSecrets>('ProviderSecrets: expected object')
  }
  const type: string | null = reqStr(data, 'type')
  if (type === null) { return err<ProviderSecrets>('ProviderSecrets.type missing or not string') }
  if (type !== 'github' && type !== 'git_https') {
    return err<ProviderSecrets>(`ProviderSecrets.type: expected "github" or "git_https", got "${type}"`)
  }
  if (type === 'git_https') {
    const secret: string | null = reqStr(data, 'secret')
    if (secret === null) { return err<ProviderSecrets>('ProviderSecrets.secret missing or not string') }
    return ok<ProviderSecrets>({ type: type, token: null, secret: secret })
  }
  const token: string | null = reqStr(data, 'token')
  if (token === null) { return err<ProviderSecrets>('ProviderSecrets.token missing or not string') }
  return ok<ProviderSecrets>({ type: type, token: token, secret: null })
}

export function decodeSyncSecrets(data: Object): DecodeResult<SyncSecrets> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncSecrets>('SyncSecrets: expected object')
  }
  const providerSecretsR = decodeOptional<ProviderSecrets>(data, 'providerSecrets', decodeProviderSecrets)
  if (!providerSecretsR.ok || providerSecretsR.value === undefined) {
    return err<SyncSecrets>(`providerSecrets: ${providerSecretsR.error ?? 'decode failed'}`)
  }
  return ok<SyncSecrets>({ providerSecrets: providerSecretsR.value })
}

export function decodeSyncConfig(data: Object): DecodeResult<SyncConfig> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConfig>('SyncConfig: expected object')
  }
  const enabled: boolean | null = reqBool(data, 'enabled')
  if (enabled === null) { return err<SyncConfig>('SyncConfig.enabled missing or not boolean') }
  const activeProvider: string | null = reqStr(data, 'activeProvider')
  if (activeProvider === null) { return err<SyncConfig>('SyncConfig.activeProvider missing or not string') }
  const autoSync: boolean | null = reqBool(data, 'autoSync')
  if (autoSync === null) { return err<SyncConfig>('SyncConfig.autoSync missing or not boolean') }
  const syncIntervalSeconds: number | null = reqNum(data, 'syncIntervalSeconds')
  if (syncIntervalSeconds === null) { return err<SyncConfig>('SyncConfig.syncIntervalSeconds missing or not number') }
  const hasNetworkPermission: boolean | null = reqBool(data, 'hasNetworkPermission')
  if (hasNetworkPermission === null) { return err<SyncConfig>('SyncConfig.hasNetworkPermission missing or not boolean') }
  const hasNetworkStatePermission: boolean | null = reqBool(data, 'hasNetworkStatePermission')
  if (hasNetworkStatePermission === null) { return err<SyncConfig>('SyncConfig.hasNetworkStatePermission missing or not boolean') }

  const providerConfig = decodeOptional(data, 'providerConfig', decodeProviderConfig)
  if (!providerConfig.ok || providerConfig.value === undefined) { return err<SyncConfig>(`providerConfig: ${providerConfig.error ?? 'decode failed'}`) }

  const value: SyncConfig = {
    enabled: enabled,
    activeProvider: activeProvider,
    providerConfig: providerConfig.value ?? null,
    autoSync: autoSync,
    syncIntervalSeconds: syncIntervalSeconds,
    hasNetworkPermission: hasNetworkPermission,
    hasNetworkStatePermission: hasNetworkStatePermission
  }
  return ok<SyncConfig>(value)
}

export function decodeSyncState(data: Object): DecodeResult<SyncState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncState>('SyncState: expected object')
  }
  const status: string | null = reqStr(data, 'status')
  if (status === null) { return err<SyncState>('status missing') }
  const conflictsArrR: DecodeResult<Array<Object> | null> = nullArray(data, 'conflicts')
  if (!conflictsArrR.ok || conflictsArrR.value === undefined) { return err<SyncState>(`SyncState.${conflictsArrR.error ?? 'decode failed'}`) }
  let conflicts: SyncConflict[] | null = null
  if (conflictsArrR.value !== null) {
    const cR: DecodeResult<SyncConflict[]> = decodeArray<SyncConflict>(conflictsArrR.value as Object, decodeSyncConflict, 'conflicts')
    if (!cR.ok || cR.value === undefined) { return err<SyncState>(cR.error ?? 'decode failed') }
    conflicts = cR.value
  }
  const lastSyncTimeR: DecodeResult<number | null> = nullNum(data, 'lastSyncTime')
  if (!lastSyncTimeR.ok || lastSyncTimeR.value === undefined) { return err<SyncState>(`SyncState.${lastSyncTimeR.error ?? 'decode failed'}`) }
  const lastErrorR: DecodeResult<string | null> = nullStr(data, 'lastError')
  if (!lastErrorR.ok || lastErrorR.value === undefined) { return err<SyncState>(`SyncState.${lastErrorR.error ?? 'decode failed'}`) }
  const value: SyncState = {
    status: status,
    lastSyncTime: lastSyncTimeR.value,
    lastError: lastErrorR.value,
    conflicts: conflicts
  }
  return ok<SyncState>(value)
}

export function decodeFullSyncState(data: Object): DecodeResult<FullSyncState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncState>('FullSyncState: expected object')
  }
  // FullSyncStateDto 无 rename_all，线格式保持 Rust snake_case 字段名。
  const overallStatus: string | null = reqStr(data, 'overall_status')
  if (overallStatus === null) { return err<FullSyncState>('FullSyncState.overall_status missing or not string') }
  const failedTargets: string[] | null = reqStrArray(data, 'failed_targets')
  if (failedTargets === null) { return err<FullSyncState>('FullSyncState.failed_targets missing or not string[]') }
  const lastAttemptTimeR: DecodeResult<number | null> = nullNum(data, 'last_attempt_time')
  if (!lastAttemptTimeR.ok || lastAttemptTimeR.value === undefined) { return err<FullSyncState>(`FullSyncState.${lastAttemptTimeR.error ?? 'decode failed'}`) }
  const lastSuccessTimeR: DecodeResult<number | null> = nullNum(data, 'last_success_time')
  if (!lastSuccessTimeR.ok || lastSuccessTimeR.value === undefined) { return err<FullSyncState>(`FullSyncState.${lastSuccessTimeR.error ?? 'decode failed'}`) }
  const value: FullSyncState = {
    overall_status: overallStatus,
    last_attempt_time: lastAttemptTimeR.value,
    last_success_time: lastSuccessTimeR.value,
    failed_targets: failedTargets
  }
  return ok<FullSyncState>(value)
}

function decodeFullSyncReportFailure(data: Object): DecodeResult<FullSyncReportFailure> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncReportFailure>('FullSyncReportFailure: expected object')
  }
  const targetKind: string | null = reqStr(data, 'target_kind')
  if (targetKind === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.target_kind missing or not string') }
  const groupId: string | null = reqStr(data, 'group_id')
  if (groupId === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.group_id missing or not string') }
  const path: string | null = reqStr(data, 'path')
  if (path === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.path missing or not string') }
  const phase: string | null = reqStr(data, 'phase')
  if (phase === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.phase missing or not string') }
  const errorCategory: string | null = reqStr(data, 'error_category')
  if (errorCategory === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.error_category missing or not string') }
  const messageKey: string | null = reqStr(data, 'message_key')
  if (messageKey === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.message_key missing or not string') }
  const detail: string | null = reqStr(data, 'detail')
  if (detail === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.detail missing or not string') }
  const occurredAt: number | null = reqNum(data, 'occurred_at')
  if (occurredAt === null) { return err<FullSyncReportFailure>('FullSyncReportFailure.occurred_at missing or not number') }
  return ok<FullSyncReportFailure>({
    target_kind: targetKind,
    group_id: groupId,
    path: path,
    phase: phase,
    error_category: errorCategory,
    message_key: messageKey,
    detail: detail,
    occurred_at: occurredAt
  })
}

export function decodeFullSyncReport(data: Object): DecodeResult<FullSyncReport> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncReport>('FullSyncReport: expected object')
  }
  const attemptedAt: number | null = reqNum(data, 'attempted_at')
  if (attemptedAt === null) { return err<FullSyncReport>('FullSyncReport.attempted_at missing or not number') }
  const completedGroups: number | null = reqNum(data, 'completed_groups')
  if (completedGroups === null) { return err<FullSyncReport>('FullSyncReport.completed_groups missing or not number') }
  const failedGroups: number | null = reqNum(data, 'failed_groups')
  if (failedGroups === null) { return err<FullSyncReport>('FullSyncReport.failed_groups missing or not number') }
  const pendingGroups: number | null = reqNum(data, 'pending_groups')
  if (pendingGroups === null) { return err<FullSyncReport>('FullSyncReport.pending_groups missing or not number') }
  const failuresArray: Array<Object> | null = reqArray(data, 'failures')
  if (failuresArray === null) { return err<FullSyncReport>('FullSyncReport.failures missing or not array') }
  const failuresResult: DecodeResult<FullSyncReportFailure[]> =
    decodeArray<FullSyncReportFailure>(failuresArray as Object, decodeFullSyncReportFailure, 'FullSyncReportFailure')
  if (!failuresResult.ok || failuresResult.value === undefined) {
    return err<FullSyncReport>(failuresResult.error ?? 'FullSyncReport.failures decode failed')
  }
  return ok<FullSyncReport>({
    attempted_at: attemptedAt,
    completed_groups: completedGroups,
    failed_groups: failedGroups,
    pending_groups: pendingGroups,
    failures: failuresResult.value
  })
}

export function decodeAllSyncConflictEntry(data: Object): DecodeResult<AllSyncConflictEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AllSyncConflictEntry>('AllSyncConflictEntry: expected object')
  }
  const projectId: string | null = reqStr(data, 'projectId')
  if (projectId === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.projectId missing or not string') }
  const projectTitle: string | null = reqStr(data, 'projectTitle')
  if (projectTitle === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.projectTitle missing or not string') }
  const path: string | null = reqStr(data, 'path')
  if (path === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.path missing or not string') }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.kind missing or not string') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.createdAt missing or not number') }
  const targetKind: string | null = reqStr(data, 'targetKind')
  if (targetKind === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.targetKind missing or not string') }
  const conflictRevision: string | null = reqStr(data, 'conflictRevision')
  if (conflictRevision === null) { return err<AllSyncConflictEntry>('AllSyncConflictEntry.conflictRevision missing or not string') }
  const value: AllSyncConflictEntry = {
    projectId: projectId,
    projectTitle: projectTitle,
    path: path,
    kind: kind,
    createdAt: createdAt,
    conflictRevision: conflictRevision,
    targetKind: targetKind
  }
  return ok<AllSyncConflictEntry>(value)
}

export function decodeSyncConflictPreview(data: Object): DecodeResult<SyncConflictPreview> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncConflictPreview>('SyncConflictPreview: expected object')
  }
  const path: string | null = reqStr(data, 'path')
  if (path === null) { return err<SyncConflictPreview>('SyncConflictPreview.path missing or not string') }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<SyncConflictPreview>('SyncConflictPreview.kind missing or not string') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<SyncConflictPreview>('SyncConflictPreview.createdAt missing or not number') }
  const localContent: string | null = reqStr(data, 'localContent')
  if (localContent === null) { return err<SyncConflictPreview>('SyncConflictPreview.localContent missing or not string') }
  const remoteContentR: DecodeResult<string | null> = nullStr(data, 'remoteContent')
  if (!remoteContentR.ok || remoteContentR.value === undefined) { return err<SyncConflictPreview>(`SyncConflictPreview.${remoteContentR.error ?? 'decode failed'}`) }
  const remoteDeleted: boolean | null = reqBool(data, 'remoteDeleted')
  if (remoteDeleted === null) { return err<SyncConflictPreview>('SyncConflictPreview.remoteDeleted missing or not boolean') }
  const conflictRevision: string | null = reqStr(data, 'conflictRevision')
  if (conflictRevision === null) { return err<SyncConflictPreview>('SyncConflictPreview.conflictRevision missing or not string') }
  const mergeToken = nullStr(data, 'mergeToken')
  if (!mergeToken.ok || mergeToken.value === undefined) { return err<SyncConflictPreview>('SyncConflictPreview.mergeToken invalid') }
  const value: SyncConflictPreview = {
    path: path,
    kind: kind,
    createdAt: createdAt,
    conflictRevision: conflictRevision,
    mergeToken: mergeToken.value,
    localContent: localContent,
    remoteContent: remoteContentR.value,
    remoteDeleted: remoteDeleted
  }
  return ok<SyncConflictPreview>(value)
}

function decodeSyncResult(data: Object): DecodeResult<SyncResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncResult>('SyncResult: expected object')
  }
  const status: string | null = reqStr(data, 'status')
  if (status === null) { return err<SyncResult>('status missing') }
  const conflictsArr: Array<Object> | null = reqArray(data, 'conflicts')
  if (conflictsArr === null) { return err<SyncResult>('conflicts missing or not array') }
  const conflictsR: DecodeResult<SyncConflict[]> = decodeArray<SyncConflict>(conflictsArr as Object, decodeSyncConflict, 'conflicts')
  if (!conflictsR.ok || conflictsR.value === undefined) { return err<SyncResult>(conflictsR.error ?? 'decode failed') }
  const uploadedFiles: string[] | null = reqStrArray(data, 'uploadedFiles')
  if (uploadedFiles === null) { return err<SyncResult>('uploadedFiles missing or not string[]') }
  const downloadedFiles: string[] | null = reqStrArray(data, 'downloadedFiles')
  if (downloadedFiles === null) { return err<SyncResult>('downloadedFiles missing or not string[]') }
  const localDeletes: string[] | null = reqStrArray(data, 'localDeletes')
  if (localDeletes === null) { return err<SyncResult>('localDeletes missing or not string[]') }
  const remoteDeletes: string[] | null = reqStrArray(data, 'remoteDeletes')
  if (remoteDeletes === null) { return err<SyncResult>('remoteDeletes missing or not string[]') }
  const overwrittenFiles: string[] | null = reqStrArray(data, 'overwrittenFiles')
  if (overwrittenFiles === null) { return err<SyncResult>('overwrittenFiles missing or not string[]') }
  const ignoredFiles: string[] | null = reqStrArray(data, 'ignoredFiles')
  if (ignoredFiles === null) { return err<SyncResult>('ignoredFiles missing or not string[]') }
  const errorR: DecodeResult<string | null> = nullStr(data, 'error')
  if (!errorR.ok || errorR.value === undefined) { return err<SyncResult>(`SyncResult.${errorR.error ?? 'decode failed'}`) }
  const errorCategoryR: DecodeResult<string | null> = nullStr(data, 'errorCategory')
  if (!errorCategoryR.ok || errorCategoryR.value === undefined) { return err<SyncResult>(`SyncResult.${errorCategoryR.error ?? 'decode failed'}`) }
  const messageKeyR: DecodeResult<string | null> = nullStr(data, 'messageKey')
  if (!messageKeyR.ok || messageKeyR.value === undefined) { return err<SyncResult>(`SyncResult.${messageKeyR.error ?? 'decode failed'}`) }
  const searchIndexRebuildErrorR: DecodeResult<string | null> = nullStr(data, 'searchIndexRebuildError')
  if (!searchIndexRebuildErrorR.ok || searchIndexRebuildErrorR.value === undefined) { return err<SyncResult>(`SyncResult.${searchIndexRebuildErrorR.error ?? 'decode failed'}`) }
  const value: SyncResult = {
    status: status,
    uploadedFiles: uploadedFiles,
    downloadedFiles: downloadedFiles,
    localDeletes: localDeletes,
    remoteDeletes: remoteDeletes,
    overwrittenFiles: overwrittenFiles,
    ignoredFiles: ignoredFiles,
    conflicts: conflictsR.value,
    error: errorR.value,
    errorCategory: errorCategoryR.value,
    messageKey: messageKeyR.value,
    searchIndexRebuildError: searchIndexRebuildErrorR.value
  }
  return ok<SyncResult>(value)
}

function decodeSyncPlan(data: Object): DecodeResult<SyncPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncPlan>('SyncPlan: expected object')
  }
  const filesToUpload: string[] | null = reqStrArray(data, 'filesToUpload')
  if (filesToUpload === null) { return err<SyncPlan>('filesToUpload missing or not string[]') }
  const filesToDownload: string[] | null = reqStrArray(data, 'filesToDownload')
  if (filesToDownload === null) { return err<SyncPlan>('filesToDownload missing or not string[]') }
  const filesToDeleteLocal: string[] | null = reqStrArray(data, 'filesToDeleteLocal')
  if (filesToDeleteLocal === null) { return err<SyncPlan>('filesToDeleteLocal missing or not string[]') }
  const filesToDeleteRemote: string[] | null = reqStrArray(data, 'filesToDeleteRemote')
  if (filesToDeleteRemote === null) { return err<SyncPlan>('filesToDeleteRemote missing or not string[]') }
  const ignoredFiles: string[] | null = reqStrArray(data, 'ignoredFiles')
  if (ignoredFiles === null) { return err<SyncPlan>('ignoredFiles missing or not string[]') }
  const conflicts: string[] | null = reqStrArray(data, 'conflicts')
  if (conflicts === null) { return err<SyncPlan>('conflicts missing or not string[]') }
  const value: SyncPlan = {
    filesToUpload: filesToUpload,
    filesToDownload: filesToDownload,
    filesToDeleteLocal: filesToDeleteLocal,
    filesToDeleteRemote: filesToDeleteRemote,
    ignoredFiles: ignoredFiles,
    conflicts: conflicts
  }
  return ok<SyncPlan>(value)
}

function decodeFullSyncTargetResult(data: Object): DecodeResult<FullSyncTargetResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncTargetResult>('FullSyncTargetResult: expected object')
  }
  const targetKind: string | null = reqStr(data, 'targetKind')
  if (targetKind === null) { return err<FullSyncTargetResult>('targetKind missing') }
  const remotePrefix: string | null = reqStr(data, 'remotePrefix')
  if (remotePrefix === null) { return err<FullSyncTargetResult>('remotePrefix missing') }
  const resultObj: Object | null = reqObj(data, 'result')
  if (resultObj === null) { return err<FullSyncTargetResult>('result missing or not object') }
  const resultR: DecodeResult<SyncResult> = decodeSyncResult(resultObj)
  if (!resultR.ok || resultR.value === undefined) { return err<FullSyncTargetResult>(`result: ${resultR.error}`) }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<FullSyncTargetResult>(`FullSyncTargetResult.${projectIdR.error ?? 'decode failed'}`) }
  const value: FullSyncTargetResult = {
    targetKind: targetKind,
    projectId: projectIdR.value,
    remotePrefix: remotePrefix,
    result: resultR.value
  }
  return ok<FullSyncTargetResult>(value)
}

function decodeFullSyncTargetPlan(data: Object): DecodeResult<FullSyncTargetPlan> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncTargetPlan>('FullSyncTargetPlan: expected object')
  }
  const targetKind: string | null = reqStr(data, 'targetKind')
  if (targetKind === null) { return err<FullSyncTargetPlan>('targetKind missing') }
  const remotePrefix: string | null = reqStr(data, 'remotePrefix')
  if (remotePrefix === null) { return err<FullSyncTargetPlan>('remotePrefix missing') }
  const planObj: Object | null = reqObj(data, 'plan')
  if (planObj === null) { return err<FullSyncTargetPlan>('plan missing or not object') }
  const planR: DecodeResult<SyncPlan> = decodeSyncPlan(planObj)
  if (!planR.ok || planR.value === undefined) { return err<FullSyncTargetPlan>(`plan: ${planR.error}`) }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<FullSyncTargetPlan>(`FullSyncTargetPlan.${projectIdR.error ?? 'decode failed'}`) }
  const value: FullSyncTargetPlan = {
    targetKind: targetKind,
    projectId: projectIdR.value,
    remotePrefix: remotePrefix,
    plan: planR.value
  }
  return ok<FullSyncTargetPlan>(value)
}

export function decodeFullSyncResult(data: Object): DecodeResult<FullSyncResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncResult>('FullSyncResult: expected object')
  }
  const overallStatus: string | null = reqStr(data, 'overallStatus')
  if (overallStatus === null) { return err<FullSyncResult>('overallStatus missing') }
  const targetsArr: Array<Object> | null = reqArray(data, 'targets')
  if (targetsArr === null) { return err<FullSyncResult>('targets missing or not array') }
  const targetsR: DecodeResult<FullSyncTargetResult[]> = decodeArray<FullSyncTargetResult>(targetsArr as Object, decodeFullSyncTargetResult, 'targets')
  if (!targetsR.ok || targetsR.value === undefined) { return err<FullSyncResult>(targetsR.error ?? 'decode failed') }
  const errorR: DecodeResult<string | null> = nullStr(data, 'error')
  if (!errorR.ok || errorR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.${errorR.error ?? 'decode failed'}`) }
  const errorCategoryR: DecodeResult<string | null> = nullStr(data, 'errorCategory')
  if (!errorCategoryR.ok || errorCategoryR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.${errorCategoryR.error ?? 'decode failed'}`) }
  const messageKeyR: DecodeResult<string | null> = nullStr(data, 'messageKey')
  if (!messageKeyR.ok || messageKeyR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.${messageKeyR.error ?? 'decode failed'}`) }
  const failureStageR: DecodeResult<string | null> = nullStr(data, 'failureStage')
  if (!failureStageR.ok || failureStageR.value === undefined) { return err<FullSyncResult>(`FullSyncResult.${failureStageR.error ?? 'decode failed'}`) }
  const totalUploaded: number | null = reqNum(data, 'totalUploaded')
  if (totalUploaded === null) { return err<FullSyncResult>('FullSyncResult.totalUploaded missing or not number') }
  const totalDownloaded: number | null = reqNum(data, 'totalDownloaded')
  if (totalDownloaded === null) { return err<FullSyncResult>('FullSyncResult.totalDownloaded missing or not number') }
  const totalLocalDeletes: number | null = reqNum(data, 'totalLocalDeletes')
  if (totalLocalDeletes === null) { return err<FullSyncResult>('FullSyncResult.totalLocalDeletes missing or not number') }
  const totalRemoteDeletes: number | null = reqNum(data, 'totalRemoteDeletes')
  if (totalRemoteDeletes === null) { return err<FullSyncResult>('FullSyncResult.totalRemoteDeletes missing or not number') }
  const totalOverwritten: number | null = reqNum(data, 'totalOverwritten')
  if (totalOverwritten === null) { return err<FullSyncResult>('FullSyncResult.totalOverwritten missing or not number') }
  const totalIgnored: number | null = reqNum(data, 'totalIgnored')
  if (totalIgnored === null) { return err<FullSyncResult>('FullSyncResult.totalIgnored missing or not number') }
  const totalConflicts: number | null = reqNum(data, 'totalConflicts')
  if (totalConflicts === null) { return err<FullSyncResult>('FullSyncResult.totalConflicts missing or not number') }
  const chapterChanges: Array<Object> = reqArray(data, 'chapterChanges') ?? []
  const value: FullSyncResult = {
    overallStatus: overallStatus,
    targets: targetsR.value,
    totalUploaded: totalUploaded,
    totalDownloaded: totalDownloaded,
    totalLocalDeletes: totalLocalDeletes,
    totalRemoteDeletes: totalRemoteDeletes,
    totalOverwritten: totalOverwritten,
    totalIgnored: totalIgnored,
    totalConflicts: totalConflicts,
    localChapterChanged: chapterChanges.some((receipt: Object) =>
      typeof receipt === 'object' && receipt !== null && reqBool(receipt, 'contentChanged') === true),
    error: errorR.value,
    errorCategory: errorCategoryR.value,
    messageKey: messageKeyR.value,
    failureStage: failureStageR.value
  }
  return ok<FullSyncResult>(value)
}

export function decodeFullSyncDryRunResult(data: Object): DecodeResult<FullSyncDryRunResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncDryRunResult>('FullSyncDryRunResult: expected object')
  }
  const targetsArr: Array<Object> | null = reqArray(data, 'targets')
  if (targetsArr === null) { return err<FullSyncDryRunResult>('targets missing or not array') }
  const targetsR: DecodeResult<FullSyncTargetPlan[]> = decodeArray<FullSyncTargetPlan>(targetsArr as Object, decodeFullSyncTargetPlan, 'targets')
  if (!targetsR.ok || targetsR.value === undefined) { return err<FullSyncDryRunResult>(targetsR.error ?? 'decode failed') }
  const totalToUpload: number | null = reqNum(data, 'totalToUpload')
  if (totalToUpload === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalToUpload missing or not number') }
  const totalToDownload: number | null = reqNum(data, 'totalToDownload')
  if (totalToDownload === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalToDownload missing or not number') }
  const totalToDeleteLocal: number | null = reqNum(data, 'totalToDeleteLocal')
  if (totalToDeleteLocal === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalToDeleteLocal missing or not number') }
  const totalToDeleteRemote: number | null = reqNum(data, 'totalToDeleteRemote')
  if (totalToDeleteRemote === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalToDeleteRemote missing or not number') }
  const totalIgnored: number | null = reqNum(data, 'totalIgnored')
  if (totalIgnored === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalIgnored missing or not number') }
  const totalConflicts: number | null = reqNum(data, 'totalConflicts')
  if (totalConflicts === null) { return err<FullSyncDryRunResult>('FullSyncDryRunResult.totalConflicts missing or not number') }
  const value: FullSyncDryRunResult = {
    targets: targetsR.value,
    totalToUpload: totalToUpload,
    totalToDownload: totalToDownload,
    totalToDeleteLocal: totalToDeleteLocal,
    totalToDeleteRemote: totalToDeleteRemote,
    totalIgnored: totalIgnored,
    totalConflicts: totalConflicts
  }
  return ok<FullSyncDryRunResult>(value)
}

function decodeSyncDiagnosticsResult(data: Object): DecodeResult<SyncDiagnosticsResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncDiagnosticsResult>('SyncDiagnosticsResult: expected object')
  }
  const success: boolean | null = reqBool(data, 'success')
  if (success === null) { return err<SyncDiagnosticsResult>('success missing or not boolean') }
  const providerType: string | null = reqStr(data, 'providerType')
  if (providerType === null) { return err<SyncDiagnosticsResult>('providerType missing or not string') }
  const hasNetworkPermission: boolean | null = reqBool(data, 'hasNetworkPermission')
  if (hasNetworkPermission === null) { return err<SyncDiagnosticsResult>('hasNetworkPermission missing or not boolean') }
  const hasNetworkStatePermission: boolean | null = reqBool(data, 'hasNetworkStatePermission')
  if (hasNetworkStatePermission === null) { return err<SyncDiagnosticsResult>('hasNetworkStatePermission missing or not boolean') }
  const networkState: string | null = reqStr(data, 'networkState')
  if (networkState === null) { return err<SyncDiagnosticsResult>('networkState missing or not string') }
  const networkOk: boolean | null = reqBool(data, 'networkOk')
  if (networkOk === null) { return err<SyncDiagnosticsResult>('networkOk missing or not boolean') }
  const authOk: boolean | null = reqBool(data, 'authOk')
  if (authOk === null) { return err<SyncDiagnosticsResult>('authOk missing or not boolean') }
  const remoteOk: boolean | null = reqBool(data, 'remoteOk')
  if (remoteOk === null) { return err<SyncDiagnosticsResult>('remoteOk missing or not boolean') }
  const networkStatus: string | null = reqStr(data, 'networkStatus')
  if (networkStatus === null) { return err<SyncDiagnosticsResult>('networkStatus missing or not string') }
  const authStatus: string | null = reqStr(data, 'authStatus')
  if (authStatus === null) { return err<SyncDiagnosticsResult>('authStatus missing or not string') }
  const errorCategory: string | null = reqStr(data, 'errorCategory')
  if (errorCategory === null) { return err<SyncDiagnosticsResult>('errorCategory missing or not string') }
  const rawErrorR: DecodeResult<string | null> = nullStr(data, 'rawError')
  if (!rawErrorR.ok || rawErrorR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.${rawErrorR.error ?? 'decode failed'}`) }
  const providerDetailsR: DecodeResult<string | null> = nullStr(data, 'providerDetails')
  if (!providerDetailsR.ok || providerDetailsR.value === undefined) { return err<SyncDiagnosticsResult>(`SyncDiagnosticsResult.${providerDetailsR.error ?? 'decode failed'}`) }
  const value: SyncDiagnosticsResult = {
    success: success,
    providerType: providerType,
    hasNetworkPermission: hasNetworkPermission,
    hasNetworkStatePermission: hasNetworkStatePermission,
    networkState: networkState,
    networkOk: networkOk,
    authOk: authOk,
    remoteOk: remoteOk,
    networkStatus: networkStatus,
    authStatus: authStatus,
    errorCategory: errorCategory,
    rawError: rawErrorR.value,
    providerDetails: providerDetailsR.value
  }
  return ok<SyncDiagnosticsResult>(value)
}

export function decodeFullSyncDiagnosticsResult(data: Object): DecodeResult<FullSyncDiagnosticsResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<FullSyncDiagnosticsResult>('FullSyncDiagnosticsResult: expected object')
  }
  const diagObj: Object | null = reqObj(data, 'diagnostics')
  if (diagObj === null) { return err<FullSyncDiagnosticsResult>('diagnostics missing or not object') }
  const diagR: DecodeResult<SyncDiagnosticsResult> = decodeSyncDiagnosticsResult(diagObj)
  if (!diagR.ok || diagR.value === undefined) { return err<FullSyncDiagnosticsResult>(`diagnostics: ${diagR.error}`) }
  return ok<FullSyncDiagnosticsResult>({ diagnostics: diagR.value })
}

// ─── App State / Recent Edits Decoders ───

export function decodeRecentEdit(data: Object): DecodeResult<RecentEdit> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<RecentEdit>('RecentEdit: expected object')
  }
  const projectId: string | null = reqStr(data, 'projectId')
  if (projectId === null) { return err<RecentEdit>('projectId missing') }
  const volumeId: string | null = reqStr(data, 'volumeId')
  if (volumeId === null) { return err<RecentEdit>('volumeId missing') }
  const chapterId: string | null = reqStr(data, 'chapterId')
  if (chapterId === null) { return err<RecentEdit>('chapterId missing') }
  const timestamp: string | null = reqStr(data, 'timestamp')
  if (timestamp === null) { return err<RecentEdit>('timestamp missing') }
  return ok<RecentEdit>({ projectId: projectId, volumeId: volumeId, chapterId: chapterId, timestamp: timestamp })
}

export function decodeAppSummary(data: Object): DecodeResult<AppSummary> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<AppSummary>('AppSummary: expected object')
  }
  const projectsArr: Array<Object> | null = reqArray(data, 'projects')
  if (projectsArr === null) { return err<AppSummary>('projects missing or not array') }
  const projectsR: DecodeResult<ProjectSummary[]> = decodeArray<ProjectSummary>(projectsArr as Object, decodeProjectSummary, 'projects')
  if (!projectsR.ok || projectsR.value === undefined) { return err<AppSummary>(projectsR.error ?? 'decode failed') }
  const recentEditObjR: DecodeResult<Object | null> = nullObj(data, 'recentEdit')
  if (!recentEditObjR.ok || recentEditObjR.value === undefined) { return err<AppSummary>(`AppSummary.${recentEditObjR.error ?? 'decode failed'}`) }
  if (recentEditObjR.value === null) {
    return ok<AppSummary>({ projects: projectsR.value, recentEdit: null })
  }
  const reR: DecodeResult<RecentEdit> = decodeRecentEdit(recentEditObjR.value)
  if (!reR.ok || reR.value === undefined) { return err<AppSummary>(`recentEdit: ${reR.error}`) }
  return ok<AppSummary>({ projects: projectsR.value, recentEdit: reR.value })
}

// ─── Editor Session Decoders ───
// Core api/types/editor.rs 的编辑 DTO（EditorEditResultDto / EditorSessionSnapshotDto）。
// skip_serializing_if 的可选子结构（offsetMap / compositionSession / composition）
// 用 opt* 取值：Core 省略该键时 ArkTS 侧保持 undefined，与 interface 的 `?` 一致。

function decodeEditorContentDelta(data: Object): DecodeResult<import('../dto/EditorDtos').EditorContentDelta> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('EditorContentDelta: expected object')
  }
  const insertedChars: number | null = reqNum(data, 'insertedChars')
  if (insertedChars === null) { return err('EditorContentDelta.insertedChars missing') }
  const deletedChars: number | null = reqNum(data, 'deletedChars')
  if (deletedChars === null) { return err('EditorContentDelta.deletedChars missing') }
  const insertedNonWhitespaceChars: number | null = reqNum(data, 'insertedNonWhitespaceChars')
  if (insertedNonWhitespaceChars === null) { return err('EditorContentDelta.insertedNonWhitespaceChars missing') }
  const deletedNonWhitespaceChars: number | null = reqNum(data, 'deletedNonWhitespaceChars')
  if (deletedNonWhitespaceChars === null) { return err('EditorContentDelta.deletedNonWhitespaceChars missing') }
  const value: import('../dto/EditorDtos').EditorContentDelta = {
    insertedChars: insertedChars,
    deletedChars: deletedChars,
    insertedNonWhitespaceChars: insertedNonWhitespaceChars,
    deletedNonWhitespaceChars: deletedNonWhitespaceChars
  }; return ok(value)
}

function decodeDisplayPatch(data: Object): DecodeResult<import('../dto/EditorDtos').DisplayPatch> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('DisplayPatch: expected object')
  }
  const baseRevision: number | null = reqNum(data, 'baseRevision')
  if (baseRevision === null) { return err('DisplayPatch.baseRevision missing') }
  const newRevision: number | null = reqNum(data, 'newRevision')
  if (newRevision === null) { return err('DisplayPatch.newRevision missing') }
  const replaceByteStart: number | null = reqNum(data, 'replaceByteStart')
  if (replaceByteStart === null) { return err('DisplayPatch.replaceByteStart missing') }
  const replaceByteEndExclusive: number | null = reqNum(data, 'replaceByteEndExclusive')
  if (replaceByteEndExclusive === null) { return err('DisplayPatch.replaceByteEndExclusive missing') }
  // Issue #826 评论 9 阻塞 1：最终新正文里的 inserted 区间，由 Core 直接给出。
  const insertedByteStart: number | null = reqNum(data, 'insertedByteStart')
  if (insertedByteStart === null) { return err('DisplayPatch.insertedByteStart missing') }
  const insertedByteEndExclusive: number | null = reqNum(data, 'insertedByteEndExclusive')
  if (insertedByteEndExclusive === null) { return err('DisplayPatch.insertedByteEndExclusive missing') }
  const insertedText: string | null = reqStr(data, 'insertedText')
  if (insertedText === null) { return err('DisplayPatch.insertedText missing') }
  const resultingSelectionStart: number | null = reqNum(data, 'resultingSelectionStart')
  if (resultingSelectionStart === null) { return err('DisplayPatch.resultingSelectionStart missing') }
  const resultingSelectionEnd: number | null = reqNum(data, 'resultingSelectionEnd')
  if (resultingSelectionEnd === null) { return err('DisplayPatch.resultingSelectionEnd missing') }
  const value: import('../dto/EditorDtos').DisplayPatch = {
    baseRevision: baseRevision,
    newRevision: newRevision,
    replaceByteStart: replaceByteStart,
    replaceByteEndExclusive: replaceByteEndExclusive,
    insertedByteStart: insertedByteStart,
    insertedByteEndExclusive: insertedByteEndExclusive,
    insertedText: insertedText,
    resultingSelectionStart: resultingSelectionStart,
    resultingSelectionEnd: resultingSelectionEnd
  }; return ok(value)
}

function decodeCompositionSession(data: Object): DecodeResult<import('../dto/EditorDtos').CompositionSession> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('CompositionSession: expected object')
  }
  const sessionId: number | null = reqNum(data, 'sessionId')
  if (sessionId === null) { return err('CompositionSession.sessionId missing') }
  const baseRevision: number | null = reqNum(data, 'baseRevision')
  if (baseRevision === null) { return err('CompositionSession.baseRevision missing') }
  const generation: number | null = reqNum(data, 'generation')
  if (generation === null) { return err('CompositionSession.generation missing') }
  const value: import('../dto/EditorDtos').CompositionSession = { sessionId: sessionId, baseRevision: baseRevision, generation: generation }
  return ok(value)
}

function decodeEditorCompositionState(data: Object): DecodeResult<import('../dto/EditorDtos').EditorCompositionState> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('EditorCompositionState: expected object')
  }
  const sessionId: number | null = reqNum(data, 'sessionId')
  if (sessionId === null) { return err('EditorCompositionState.sessionId missing') }
  const baseRevision: number | null = reqNum(data, 'baseRevision')
  if (baseRevision === null) { return err('EditorCompositionState.baseRevision missing') }
  const generation: number | null = reqNum(data, 'generation')
  if (generation === null) { return err('EditorCompositionState.generation missing') }
  const replaceByteStart: number | null = reqNum(data, 'replaceByteStart')
  if (replaceByteStart === null) { return err('EditorCompositionState.replaceByteStart missing') }
  const replaceByteEndExclusive: number | null = reqNum(data, 'replaceByteEndExclusive')
  if (replaceByteEndExclusive === null) { return err('EditorCompositionState.replaceByteEndExclusive missing') }
  const preeditText: string | null = reqStr(data, 'preeditText')
  if (preeditText === null) { return err('EditorCompositionState.preeditText missing') }
  const preeditCursorUtf16: number | null = reqNum(data, 'preeditCursorUtf16')
  if (preeditCursorUtf16 === null) { return err('EditorCompositionState.preeditCursorUtf16 missing') }
  const value: import('../dto/EditorDtos').EditorCompositionState = {
    sessionId: sessionId,
    baseRevision: baseRevision,
    generation: generation,
    replaceByteStart: replaceByteStart,
    replaceByteEndExclusive: replaceByteEndExclusive,
    preeditText: preeditText,
    preeditCursorUtf16: preeditCursorUtf16
  }; return ok(value)
}

function decodeOffsetMapEntry(data: Object): DecodeResult<import('../dto/EditorDtos').OffsetMapEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('OffsetMapEntry: expected object')
  }
  const oldByteOffset: number | null = reqNum(data, 'oldByteOffset')
  if (oldByteOffset === null) { return err('OffsetMapEntry.oldByteOffset missing') }
  const newByteOffset: number | null = reqNum(data, 'newByteOffset')
  if (newByteOffset === null) { return err('OffsetMapEntry.newByteOffset missing') }
  const length: number | null = reqNum(data, 'length')
  if (length === null) { return err('OffsetMapEntry.length missing') }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err('OffsetMapEntry.kind missing') }
  const value: import('../dto/EditorDtos').OffsetMapEntry = {
    oldByteOffset: oldByteOffset,
    newByteOffset: newByteOffset,
    length: length,
    kind: kind as import('../dto/EditorDtos').OffsetMapKind
  }; return ok(value)
}

function decodeOffsetMap(data: Object): DecodeResult<import('../dto/EditorDtos').OffsetMap> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('OffsetMap: expected object')
  }
  const entriesArr: Array<Object> | null = reqArray(data, 'entries')
  if (entriesArr === null) { return err('OffsetMap.entries missing or not array') }
  const entriesR = decodeArray<import('../dto/EditorDtos').OffsetMapEntry>(entriesArr as Object, decodeOffsetMapEntry, 'entries')
  if (!entriesR.ok || entriesR.value === undefined) { return err(`entries: ${entriesR.error}`) }
  const value: import('../dto/EditorDtos').OffsetMap = { entries: entriesR.value }
  return ok(value)
}

export function decodeEditorSessionSnapshot(data: Object): DecodeResult<import('../dto/EditorDtos').EditorSessionSnapshot> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('EditorSessionSnapshot: expected object')
  }
  const text: string | null = reqStr(data, 'text')
  if (text === null) { return err('text missing') }
  const revision: number | null = reqNum(data, 'revision')
  if (revision === null) { return err('revision missing') }
  const cursor: number | null = reqNum(data, 'cursor')
  if (cursor === null) { return err('cursor missing') }
  const selectionAnchor: number | null = reqNum(data, 'selectionAnchor')
  if (selectionAnchor === null) { return err('selectionAnchor missing') }
  const generation: number | null = reqNum(data, 'generation')
  if (generation === null) { return err('generation missing') }
  const chapterId: string | null = reqStr(data, 'chapterId')
  if (chapterId === null) { return err('chapterId missing') }
  let composition: import('../dto/EditorDtos').EditorCompositionState | undefined = undefined
  const compositionObjR: DecodeResult<Object | undefined> = optObj(data, 'composition')
  if (!compositionObjR.ok) { return err(`composition: ${compositionObjR.error ?? 'decode failed'}`) }
  if (compositionObjR.value !== undefined) {
    const compositionR = decodeEditorCompositionState(compositionObjR.value)
    if (!compositionR.ok || compositionR.value === undefined) { return err(`composition: ${compositionR.error}`) }
    composition = compositionR.value
  }
  const value: import('../dto/EditorDtos').EditorSessionSnapshot = {
    text: text,
    revision: revision,
    cursor: cursor,
    selectionAnchor: selectionAnchor,
    generation: generation,
    chapterId: chapterId,
    composition: composition
  }; return ok(value)
}

export function decodeEditorEditResult(data: Object): DecodeResult<import('../dto/EditorDtos').EditorEditResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err('EditorEditResult: expected object')
  }
  const outcome: string | null = reqStr(data, 'outcome')
  if (outcome === null) { return err('outcome missing') }
  const transactionId: number | null = reqNum(data, 'transactionId')
  if (transactionId === null) { return err('transactionId missing') }
  const baseRevision: number | null = reqNum(data, 'baseRevision')
  if (baseRevision === null) { return err('baseRevision missing') }
  const newRevision: number | null = reqNum(data, 'newRevision')
  if (newRevision === null) { return err('newRevision missing') }
  const patchesArr: Array<Object> | null = reqArray(data, 'displayPatches')
  if (patchesArr === null) { return err('displayPatches missing or not array') }
  const patchesR = decodeArray<import('../dto/EditorDtos').DisplayPatch>(patchesArr as Object, decodeDisplayPatch, 'displayPatches')
  if (!patchesR.ok || patchesR.value === undefined) { return err(patchesR.error ?? 'decode failed') }
  const oldSelectionAnchor: number | null = reqNum(data, 'oldSelectionAnchor')
  if (oldSelectionAnchor === null) { return err('oldSelectionAnchor missing') }
  const oldSelectionHead: number | null = reqNum(data, 'oldSelectionHead')
  if (oldSelectionHead === null) { return err('oldSelectionHead missing') }
  const newSelectionAnchor: number | null = reqNum(data, 'newSelectionAnchor')
  if (newSelectionAnchor === null) { return err('newSelectionAnchor missing') }
  const newSelectionHead: number | null = reqNum(data, 'newSelectionHead')
  if (newSelectionHead === null) { return err('newSelectionHead missing') }
  const cause: string | null = reqStr(data, 'cause')
  if (cause === null) { return err('cause missing') }
  const operationKind: string | null = reqStr(data, 'operationKind')
  if (operationKind === null) { return err('operationKind missing') }
  const contentDeltaObj: Object | null = reqObj(data, 'contentDelta')
  if (contentDeltaObj === null) { return err('contentDelta missing or not object') }
  const contentDeltaR = decodeEditorContentDelta(contentDeltaObj)
  if (!contentDeltaR.ok || contentDeltaR.value === undefined) { return err(`contentDelta: ${contentDeltaR.error}`) }

  let offsetMap: import('../dto/EditorDtos').OffsetMap | undefined = undefined
  const offsetMapObjR: DecodeResult<Object | undefined> = optObj(data, 'offsetMap')
  if (!offsetMapObjR.ok) { return err(`offsetMap: ${offsetMapObjR.error ?? 'decode failed'}`) }
  if (offsetMapObjR.value !== undefined) {
    const offsetMapR = decodeOffsetMap(offsetMapObjR.value)
    if (!offsetMapR.ok || offsetMapR.value === undefined) { return err(`offsetMap: ${offsetMapR.error}`) }
    offsetMap = offsetMapR.value
  }
  let compositionSession: import('../dto/EditorDtos').CompositionSession | undefined = undefined
  const compositionSessionObjR: DecodeResult<Object | undefined> = optObj(data, 'compositionSession')
  if (!compositionSessionObjR.ok) { return err(`compositionSession: ${compositionSessionObjR.error ?? 'decode failed'}`) }
  if (compositionSessionObjR.value !== undefined) {
    const compositionSessionR = decodeCompositionSession(compositionSessionObjR.value)
    if (!compositionSessionR.ok || compositionSessionR.value === undefined) { return err(`compositionSession: ${compositionSessionR.error}`) }
    compositionSession = compositionSessionR.value
  }
  let composition: import('../dto/EditorDtos').EditorCompositionState | undefined = undefined
  const compositionObjR: DecodeResult<Object | undefined> = optObj(data, 'composition')
  if (!compositionObjR.ok) { return err(`composition: ${compositionObjR.error ?? 'decode failed'}`) }
  if (compositionObjR.value !== undefined) {
    const compositionR = decodeEditorCompositionState(compositionObjR.value)
    if (!compositionR.ok || compositionR.value === undefined) { return err(`composition: ${compositionR.error}`) }
    composition = compositionR.value
  }

  const value: import('../dto/EditorDtos').EditorEditResult = {
    outcome: outcome as import('../dto/EditorDtos').EditorEditOutcome,
    transactionId: transactionId,
    baseRevision: baseRevision,
    newRevision: newRevision,
    displayPatches: patchesR.value,
    oldSelectionAnchor: oldSelectionAnchor,
    oldSelectionHead: oldSelectionHead,
    newSelectionAnchor: newSelectionAnchor,
    newSelectionHead: newSelectionHead,
    cause: cause as import('../dto/EditorDtos').EditorTransactionCause,
    operationKind: operationKind as import('../dto/EditorDtos').EditorOperationKind,
    offsetMap: offsetMap,
    compositionSession: compositionSession,
    contentDelta: contentDeltaR.value,
    composition: composition
  }; return ok(value)
}

// ─── Global Search Decoders (Issue #982) ───
// SearchTarget 的所有字段在 Core 侧都是 Option，未设置时序列化为 null。
// summaryMatchRanges 是 Vec<(usize, usize)>，wire 上是数字二元数组。

function decodeSearchTarget(data: Object): DecodeResult<SearchTarget> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchTarget>('SearchTarget: expected object')
  }
  const projectIdR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectIdR.ok || projectIdR.value === undefined) { return err<SearchTarget>(`target.${projectIdR.error ?? 'projectId'}`) }
  const volumeIdR: DecodeResult<string | null> = nullStr(data, 'volumeId')
  if (!volumeIdR.ok || volumeIdR.value === undefined) { return err<SearchTarget>(`target.${volumeIdR.error ?? 'volumeId'}`) }
  const chapterIdR: DecodeResult<string | null> = nullStr(data, 'chapterId')
  if (!chapterIdR.ok || chapterIdR.value === undefined) { return err<SearchTarget>(`target.${chapterIdR.error ?? 'chapterId'}`) }
  const starmapIdR: DecodeResult<string | null> = nullStr(data, 'starmapId')
  if (!starmapIdR.ok || starmapIdR.value === undefined) { return err<SearchTarget>(`target.${starmapIdR.error ?? 'starmapId'}`) }
  const nodeIdR: DecodeResult<string | null> = nullStr(data, 'nodeId')
  if (!nodeIdR.ok || nodeIdR.value === undefined) { return err<SearchTarget>(`target.${nodeIdR.error ?? 'nodeId'}`) }
  const edgeIdR: DecodeResult<string | null> = nullStr(data, 'edgeId')
  if (!edgeIdR.ok || edgeIdR.value === undefined) { return err<SearchTarget>(`target.${edgeIdR.error ?? 'edgeId'}`) }
  const linkIdR: DecodeResult<string | null> = nullStr(data, 'linkId')
  if (!linkIdR.ok || linkIdR.value === undefined) { return err<SearchTarget>(`target.${linkIdR.error ?? 'linkId'}`) }
  const embedIdR: DecodeResult<string | null> = nullStr(data, 'embedId')
  if (!embedIdR.ok || embedIdR.value === undefined) { return err<SearchTarget>(`target.${embedIdR.error ?? 'embedId'}`) }
  const settingKeyR: DecodeResult<string | null> = nullStr(data, 'settingKey')
  if (!settingKeyR.ok || settingKeyR.value === undefined) { return err<SearchTarget>(`target.${settingKeyR.error ?? 'settingKey'}`) }
  const settingSectionR: DecodeResult<string | null> = nullStr(data, 'settingSection')
  if (!settingSectionR.ok || settingSectionR.value === undefined) { return err<SearchTarget>(`target.${settingSectionR.error ?? 'settingSection'}`) }
  return ok<SearchTarget>({
    projectId: projectIdR.value,
    volumeId: volumeIdR.value,
    chapterId: chapterIdR.value,
    starmapId: starmapIdR.value,
    nodeId: nodeIdR.value,
    edgeId: edgeIdR.value,
    linkId: linkIdR.value,
    embedId: embedIdR.value,
    settingKey: settingKeyR.value,
    settingSection: settingSectionR.value
  })
}

function decodeSearchSummaryRange(data: Object): DecodeResult<number[]> {
  if (!Array.isArray(data)) {
    return err<number[]>('summaryMatchRange: expected array')
  }
  const raw: Array<Object> = data as Array<Object>
  if (raw.length < 2) {
    return err<number[]>('summaryMatchRange: expected [start, end]')
  }
  const start: Object | undefined = raw[0]
  const end: Object | undefined = raw[1]
  if (typeof start !== 'number' || typeof end !== 'number') {
    return err<number[]>('summaryMatchRange: offsets must be numbers')
  }
  return ok<number[]>([start, end])
}

function decodeSearchResult(data: Object): DecodeResult<SearchResult> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResult>('SearchResult: expected object')
  }
  const objectId: string | null = reqStr(data, 'objectId')
  if (objectId === null) { return err<SearchResult>('objectId missing') }
  const title: string | null = reqStr(data, 'title')
  if (title === null) { return err<SearchResult>('title missing') }
  const path: string | null = reqStr(data, 'path')
  if (path === null) { return err<SearchResult>('path missing') }
  const summary: string | null = reqStr(data, 'summary')
  if (summary === null) { return err<SearchResult>('summary missing') }
  const byteStart: number | null = reqNum(data, 'byteStart')
  if (byteStart === null) { return err<SearchResult>('byteStart missing') }
  const byteEnd: number | null = reqNum(data, 'byteEnd')
  if (byteEnd === null) { return err<SearchResult>('byteEnd missing') }
  const rangesArr: Array<Object> | null = reqArray(data, 'summaryMatchRanges')
  if (rangesArr === null) { return err<SearchResult>('summaryMatchRanges missing or not array') }
  const rangesR: DecodeResult<number[][]> = decodeArray<number[]>(rangesArr as Object, decodeSearchSummaryRange, 'summaryMatchRanges')
  if (!rangesR.ok || rangesR.value === undefined) { return err<SearchResult>(rangesR.error ?? 'summaryMatchRanges decode failed') }
  const field: string | null = reqStr(data, 'field')
  if (field === null) { return err<SearchResult>('field missing') }
  if (field !== 'title' && field !== 'body') { return err<SearchResult>(`field invalid: ${field}`) }
  const score: number | null = reqNum(data, 'score')
  if (score === null) { return err<SearchResult>('score missing') }
  const scope: string | null = reqStr(data, 'scope')
  if (scope === null) { return err<SearchResult>('scope missing') }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err<SearchResult>('target missing or not object') }
  const targetR: DecodeResult<SearchTarget> = decodeSearchTarget(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err<SearchResult>(`target: ${targetR.error ?? 'decode failed'}`) }
  return ok<SearchResult>({
    objectId: objectId,
    title: title,
    path: path,
    summary: summary,
    byteStart: byteStart,
    byteEnd: byteEnd,
    summaryMatchRanges: rangesR.value,
    field: field as SearchField,
    score: score,
    scope: scope as SearchScope,
    target: targetR.value
  })
}

export function decodeSearchResultPage(data: Object): DecodeResult<SearchResultPage> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SearchResultPage>('SearchResultPage: expected object')
  }
  const itemsArr: Array<Object> | null = reqArray(data, 'items')
  if (itemsArr === null) { return err<SearchResultPage>('items missing or not array') }
  const itemsR: DecodeResult<SearchResult[]> = decodeArray<SearchResult>(itemsArr as Object, decodeSearchResult, 'items')
  if (!itemsR.ok || itemsR.value === undefined) { return err<SearchResultPage>(itemsR.error ?? 'items decode failed') }
  const nextCursorR: DecodeResult<string | null> = nullStr(data, 'nextCursor')
  if (!nextCursorR.ok || nextCursorR.value === undefined) { return err<SearchResultPage>(`nextCursor: ${nextCursorR.error ?? 'decode failed'}`) }
  return ok<SearchResultPage>({ items: itemsR.value, nextCursor: nextCursorR.value })
}

// ─── 素材库（#1037）───

function decodeStarMapAssetRef(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapAssetRef> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapAssetRef>('StarMapAssetRef: expected object')
  }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<import('../dto/StarMapDtos').StarMapAssetRef>('kind missing') }
  const assetId: string | null = reqStr(data, 'assetId')
  if (assetId === null) { return err<import('../dto/StarMapDtos').StarMapAssetRef>('assetId missing') }
  const value: import('../dto/StarMapDtos').StarMapAssetRef = { kind: kind, assetId: assetId }
  return ok(value)
}

function decodeStarMapAssetScope(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapAssetScope> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapAssetScope>('StarMapAssetScope: expected object')
  }
  const kind: string | null = reqStr(data, 'kind')
  if (kind === null) { return err<import('../dto/StarMapDtos').StarMapAssetScope>('kind missing') }
  if (kind === 'project') {
    const projectId: string | null = reqStr(data, 'projectId')
    if (projectId === null) { return err<import('../dto/StarMapDtos').StarMapAssetScope>('projectId missing') }
    const value: import('../dto/StarMapDtos').StarMapAssetScope = { kind: kind, projectId: projectId }
    return ok(value)
  }
  const value: import('../dto/StarMapDtos').StarMapAssetScope = { kind: kind }
  return ok(value)
}

export function decodeStarMapLibraryEntry(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapLibraryEntry> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('StarMapLibraryEntry: expected object')
  }
  const entryId: string | null = reqStr(data, 'entryId')
  if (entryId === null) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('entryId missing') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('createdAt missing') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('updatedAt missing') }
  const parentR: DecodeResult<string | null> = nullStr(data, 'parentFolderId')
  if (!parentR.ok || parentR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>(`parentFolderId: ${parentR.error ?? 'decode failed'}`) }
  const scopeObj: Object | null = reqObj(data, 'scope')
  if (scopeObj === null) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('scope missing') }
  const scopeR = decodeStarMapAssetScope(scopeObj)
  if (!scopeR.ok || scopeR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>(`scope: ${scopeR.error}`) }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>('target missing') }
  const targetR = decodeStarMapAssetRef(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryEntry>(`target: ${targetR.error}`) }
  const value: import('../dto/StarMapDtos').StarMapLibraryEntry = {
    entryId: entryId,
    parentFolderId: parentR.value,
    scope: scopeR.value,
    target: targetR.value,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok(value)
}

export function decodeStarMapLibraryFolder(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapLibraryFolder> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('StarMapLibraryFolder: expected object')
  }
  const folderId: string | null = reqStr(data, 'folderId')
  if (folderId === null) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('folderId missing') }
  const name: string | null = reqStr(data, 'name')
  if (name === null) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('name missing') }
  const createdAt: number | null = reqNum(data, 'createdAt')
  if (createdAt === null) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('createdAt missing') }
  const updatedAt: number | null = reqNum(data, 'updatedAt')
  if (updatedAt === null) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('updatedAt missing') }
  const parentR: DecodeResult<string | null> = nullStr(data, 'parentFolderId')
  if (!parentR.ok || parentR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>(`parentFolderId: ${parentR.error ?? 'decode failed'}`) }
  const scopeObj: Object | null = reqObj(data, 'scope')
  if (scopeObj === null) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>('scope missing') }
  const scopeR = decodeStarMapAssetScope(scopeObj)
  if (!scopeR.ok || scopeR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryFolder>(`scope: ${scopeR.error}`) }
  const value: import('../dto/StarMapDtos').StarMapLibraryFolder = {
    folderId: folderId,
    parentFolderId: parentR.value,
    scope: scopeR.value,
    name: name,
    createdAt: createdAt,
    updatedAt: updatedAt
  }
  return ok(value)
}

export function decodeStarMapLibraryView(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapLibraryView> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapLibraryView>('StarMapLibraryView: expected object')
  }
  const scopeObj: Object | null = reqObj(data, 'scope')
  if (scopeObj === null) { return err<import('../dto/StarMapDtos').StarMapLibraryView>('scope missing') }
  const scopeR = decodeStarMapAssetScope(scopeObj)
  if (!scopeR.ok || scopeR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryView>(`scope: ${scopeR.error}`) }
  const entriesArr: Array<Object> | null = reqArray(data, 'entries')
  if (entriesArr === null) { return err<import('../dto/StarMapDtos').StarMapLibraryView>('entries missing') }
  const entries: import('../dto/StarMapDtos').StarMapLibraryEntryView[] = []
  for (let i = 0; i < entriesArr.length; i++) {
    const itemObj: Object | null = reqObj(entriesArr[i], 'entry')
    if (itemObj === null) { return err<import('../dto/StarMapDtos').StarMapLibraryView>(`entries[${i}].entry missing`) }
    const entryR = decodeStarMapLibraryEntry(itemObj)
    if (!entryR.ok || entryR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryView>(`entries[${i}]: ${entryR.error}`) }
    const title: string | null = reqStr(entriesArr[i], 'title')
    if (title === null) { return err<import('../dto/StarMapDtos').StarMapLibraryView>(`entries[${i}].title missing`) }
    entries.push({ entry: entryR.value, title: title })
  }
  const foldersArr: Array<Object> | null = reqArray(data, 'folders')
  if (foldersArr === null) { return err<import('../dto/StarMapDtos').StarMapLibraryView>('folders missing') }
  const foldersR = decodeArray<import('../dto/StarMapDtos').StarMapLibraryFolder>(foldersArr as Object, decodeStarMapLibraryFolder, 'folders')
  if (!foldersR.ok || foldersR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapLibraryView>(foldersR.error ?? 'folders decode failed') }
  const value: import('../dto/StarMapDtos').StarMapLibraryView = {
    scope: scopeR.value,
    entries: entries,
    folders: foldersR.value
  }
  return ok(value)
}

export function decodeStarMapAssetReference(data: Object): DecodeResult<import('../dto/StarMapDtos').StarMapAssetReference> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<import('../dto/StarMapDtos').StarMapAssetReference>('StarMapAssetReference: expected object')
  }
  const starmapId: string | null = reqStr(data, 'starmapId')
  if (starmapId === null) { return err<import('../dto/StarMapDtos').StarMapAssetReference>('starmapId missing') }
  const instanceId: string | null = reqStr(data, 'instanceId')
  if (instanceId === null) { return err<import('../dto/StarMapDtos').StarMapAssetReference>('instanceId missing') }
  const projectR: DecodeResult<string | null> = nullStr(data, 'projectId')
  if (!projectR.ok || projectR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapAssetReference>(`projectId: ${projectR.error ?? 'decode failed'}`) }
  const targetObj: Object | null = reqObj(data, 'target')
  if (targetObj === null) { return err<import('../dto/StarMapDtos').StarMapAssetReference>('target missing') }
  const targetR = decodeStarMapAssetRef(targetObj)
  if (!targetR.ok || targetR.value === undefined) { return err<import('../dto/StarMapDtos').StarMapAssetReference>(`target: ${targetR.error}`) }
  const value: import('../dto/StarMapDtos').StarMapAssetReference = {
    target: targetR.value,
    projectId: projectR.value,
    starmapId: starmapId,
    instanceId: instanceId
  }
  return ok(value)
}
