// ─── Settings Wire Decoders ───
// Issue #1077：本文件的 decoder 由 tools/bridge_codegen 从 Rust serde DTO 的
// Schemars 序列化契约生成；块外只保留 Core 契约无法表达的兼容逻辑。
// 不要手改生成块；改 Rust DTO 后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
import { DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple } from './WireDecodeSupport'
import { BuiltinThemeDto, DeviceInfo, LocalSettings, LocalSettingsRanges, SettingsRange, SyncableSettings, ThemeColorSchemeDto } from '../dto/SettingsDtos'

export function decodeBuiltinTheme(data: Object): DecodeResult<BuiltinThemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<BuiltinThemeDto>('BuiltinThemeDto: expected object')
  }
  const dark_schemeR = reqObj(data, 'dark_scheme')
  if (!dark_schemeR.ok || dark_schemeR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.dark_scheme: ${dark_schemeR.error ?? 'missing object'}`) }
  const dark_schemeDecoded = decodeThemeColorScheme(dark_schemeR.value)
  if (!dark_schemeDecoded.ok || dark_schemeDecoded.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.dark_scheme: ${dark_schemeDecoded.error ?? 'decode failed'}`) }
  const dark_scheme: ThemeColorSchemeDto = dark_schemeDecoded.value
  const light_schemeR = reqObj(data, 'light_scheme')
  if (!light_schemeR.ok || light_schemeR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.light_scheme: ${light_schemeR.error ?? 'missing object'}`) }
  const light_schemeDecoded = decodeThemeColorScheme(light_schemeR.value)
  if (!light_schemeDecoded.ok || light_schemeDecoded.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.light_scheme: ${light_schemeDecoded.error ?? 'decode failed'}`) }
  const light_scheme: ThemeColorSchemeDto = light_schemeDecoded.value
  const nameR = reqStr(data, 'name')
  if (!nameR.ok || nameR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.name: ${nameR.error ?? 'missing or wrong type'}`) }
  const name: string = nameR.value
  const theme_idR = reqStr(data, 'theme_id')
  if (!theme_idR.ok || theme_idR.value === undefined) { return err<BuiltinThemeDto>(`BuiltinThemeDto.theme_id: ${theme_idR.error ?? 'missing or wrong type'}`) }
  const theme_id: string = theme_idR.value
  const value: BuiltinThemeDto = { dark_scheme: dark_scheme, light_scheme: light_scheme, name: name, theme_id: theme_id }
  return ok<BuiltinThemeDto>(value)
}

export function decodeDeviceInfo(data: Object): DecodeResult<DeviceInfo> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<DeviceInfo>('DeviceInfo: expected object')
  }
  const deviceClassR = reqStr(data, 'deviceClass')
  if (!deviceClassR.ok || deviceClassR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.deviceClass: ${deviceClassR.error ?? 'missing or wrong type'}`) }
  const deviceClass: string = deviceClassR.value
  const deviceIdR = reqStr(data, 'deviceId')
  if (!deviceIdR.ok || deviceIdR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.deviceId: ${deviceIdR.error ?? 'missing or wrong type'}`) }
  const deviceId: string = deviceIdR.value
  const platformR = reqStr(data, 'platform')
  if (!platformR.ok || platformR.value === undefined) { return err<DeviceInfo>(`DeviceInfo.platform: ${platformR.error ?? 'missing or wrong type'}`) }
  const platform: string = platformR.value
  const value: DeviceInfo = { deviceClass: deviceClass, deviceId: deviceId, platform: platform }
  return ok<DeviceInfo>(value)
}

export function decodeLocalSettings(data: Object): DecodeResult<LocalSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<LocalSettings>('LocalSettings: expected object')
  }
  const aiEnabledR = reqBool(data, 'aiEnabled')
  if (!aiEnabledR.ok || aiEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.aiEnabled: ${aiEnabledR.error ?? 'missing or wrong type'}`) }
  const aiEnabled: boolean = aiEnabledR.value
  const appearanceModeR = reqStr(data, 'appearanceMode')
  if (!appearanceModeR.ok || appearanceModeR.value === undefined) { return err<LocalSettings>(`LocalSettings.appearanceMode: ${appearanceModeR.error ?? 'missing or wrong type'}`) }
  const appearanceMode: string = appearanceModeR.value
  const autoIndentEnabledR = reqBool(data, 'autoIndentEnabled')
  if (!autoIndentEnabledR.ok || autoIndentEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoIndentEnabled: ${autoIndentEnabledR.error ?? 'missing or wrong type'}`) }
  const autoIndentEnabled: boolean = autoIndentEnabledR.value
  const autoIndentWidthR = reqNum(data, 'autoIndentWidth')
  if (!autoIndentWidthR.ok || autoIndentWidthR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoIndentWidth: ${autoIndentWidthR.error ?? 'missing or wrong type'}`) }
  const autoIndentWidth: number = autoIndentWidthR.value
  const autoSaveDelayMsR = reqNum(data, 'autoSaveDelayMs')
  if (!autoSaveDelayMsR.ok || autoSaveDelayMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoSaveDelayMs: ${autoSaveDelayMsR.error ?? 'missing or wrong type'}`) }
  const autoSaveDelayMs: number = autoSaveDelayMsR.value
  const autoSaveEnabledR = reqBool(data, 'autoSaveEnabled')
  if (!autoSaveEnabledR.ok || autoSaveEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.autoSaveEnabled: ${autoSaveEnabledR.error ?? 'missing or wrong type'}`) }
  const autoSaveEnabled: boolean = autoSaveEnabledR.value
  const colorSourceR = reqStr(data, 'colorSource')
  if (!colorSourceR.ok || colorSourceR.value === undefined) { return err<LocalSettings>(`LocalSettings.colorSource: ${colorSourceR.error ?? 'missing or wrong type'}`) }
  const colorSource: string = colorSourceR.value
  const diagnosticsEnabledR = reqBool(data, 'diagnosticsEnabled')
  if (!diagnosticsEnabledR.ok || diagnosticsEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.diagnosticsEnabled: ${diagnosticsEnabledR.error ?? 'missing or wrong type'}`) }
  const diagnosticsEnabled: boolean = diagnosticsEnabledR.value
  const diagnosticsVerboseR = reqBool(data, 'diagnosticsVerbose')
  if (!diagnosticsVerboseR.ok || diagnosticsVerboseR.value === undefined) { return err<LocalSettings>(`LocalSettings.diagnosticsVerbose: ${diagnosticsVerboseR.error ?? 'missing or wrong type'}`) }
  const diagnosticsVerbose: boolean = diagnosticsVerboseR.value
  const dynamicColorEnabledR = reqBool(data, 'dynamicColorEnabled')
  if (!dynamicColorEnabledR.ok || dynamicColorEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.dynamicColorEnabled: ${dynamicColorEnabledR.error ?? 'missing or wrong type'}`) }
  const dynamicColorEnabled: boolean = dynamicColorEnabledR.value
  const editorCoordinatedTextCursorAnimationEnabledR = reqBool(data, 'editorCoordinatedTextCursorAnimationEnabled')
  if (!editorCoordinatedTextCursorAnimationEnabledR.ok || editorCoordinatedTextCursorAnimationEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorCoordinatedTextCursorAnimationEnabled: ${editorCoordinatedTextCursorAnimationEnabledR.error ?? 'missing or wrong type'}`) }
  const editorCoordinatedTextCursorAnimationEnabled: boolean = editorCoordinatedTextCursorAnimationEnabledR.value
  const editorFontSizeR = reqNum(data, 'editorFontSize')
  if (!editorFontSizeR.ok || editorFontSizeR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorFontSize: ${editorFontSizeR.error ?? 'missing or wrong type'}`) }
  const editorFontSize: number = editorFontSizeR.value
  const editorLineSpacingMultiplierR = reqNum(data, 'editorLineSpacingMultiplier')
  if (!editorLineSpacingMultiplierR.ok || editorLineSpacingMultiplierR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorLineSpacingMultiplier: ${editorLineSpacingMultiplierR.error ?? 'missing or wrong type'}`) }
  const editorLineSpacingMultiplier: number = editorLineSpacingMultiplierR.value
  const editorSmoothCursorDurationMsR = reqNum(data, 'editorSmoothCursorDurationMs')
  if (!editorSmoothCursorDurationMsR.ok || editorSmoothCursorDurationMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorSmoothCursorDurationMs: ${editorSmoothCursorDurationMsR.error ?? 'missing or wrong type'}`) }
  const editorSmoothCursorDurationMs: number = editorSmoothCursorDurationMsR.value
  const editorSmoothCursorEnabledR = reqBool(data, 'editorSmoothCursorEnabled')
  if (!editorSmoothCursorEnabledR.ok || editorSmoothCursorEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorSmoothCursorEnabled: ${editorSmoothCursorEnabledR.error ?? 'missing or wrong type'}`) }
  const editorSmoothCursorEnabled: boolean = editorSmoothCursorEnabledR.value
  const editorTypingAnimationDurationMsR = reqNum(data, 'editorTypingAnimationDurationMs')
  if (!editorTypingAnimationDurationMsR.ok || editorTypingAnimationDurationMsR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorTypingAnimationDurationMs: ${editorTypingAnimationDurationMsR.error ?? 'missing or wrong type'}`) }
  const editorTypingAnimationDurationMs: number = editorTypingAnimationDurationMsR.value
  const editorTypingAnimationEnabledR = reqBool(data, 'editorTypingAnimationEnabled')
  if (!editorTypingAnimationEnabledR.ok || editorTypingAnimationEnabledR.value === undefined) { return err<LocalSettings>(`LocalSettings.editorTypingAnimationEnabled: ${editorTypingAnimationEnabledR.error ?? 'missing or wrong type'}`) }
  const editorTypingAnimationEnabled: boolean = editorTypingAnimationEnabledR.value
  const localeR = nullStr(data, 'locale')
  if (!localeR.ok) { return err<LocalSettings>(`LocalSettings.locale: ${localeR.error ?? 'invalid'}`) }
  const locale: string | null = localeR.value ?? null
  const selectedBuiltinThemeIdR = reqStr(data, 'selectedBuiltinThemeId')
  if (!selectedBuiltinThemeIdR.ok || selectedBuiltinThemeIdR.value === undefined) { return err<LocalSettings>(`LocalSettings.selectedBuiltinThemeId: ${selectedBuiltinThemeIdR.error ?? 'missing or wrong type'}`) }
  const selectedBuiltinThemeId: string = selectedBuiltinThemeIdR.value
  const selectedPaletteIdR = reqStr(data, 'selectedPaletteId')
  if (!selectedPaletteIdR.ok || selectedPaletteIdR.value === undefined) { return err<LocalSettings>(`LocalSettings.selectedPaletteId: ${selectedPaletteIdR.error ?? 'missing or wrong type'}`) }
  const selectedPaletteId: string = selectedPaletteIdR.value
  const statsDeviceIdR = nullStr(data, 'statsDeviceId')
  if (!statsDeviceIdR.ok) { return err<LocalSettings>(`LocalSettings.statsDeviceId: ${statsDeviceIdR.error ?? 'invalid'}`) }
  const statsDeviceId: string | null = statsDeviceIdR.value ?? null
  const themeModeR = nullStr(data, 'themeMode')
  if (!themeModeR.ok) { return err<LocalSettings>(`LocalSettings.themeMode: ${themeModeR.error ?? 'invalid'}`) }
  const themeMode: string | null = themeModeR.value ?? null
  const value: LocalSettings = { aiEnabled: aiEnabled, appearanceMode: appearanceMode, autoIndentEnabled: autoIndentEnabled, autoIndentWidth: autoIndentWidth, autoSaveDelayMs: autoSaveDelayMs, autoSaveEnabled: autoSaveEnabled, colorSource: colorSource, diagnosticsEnabled: diagnosticsEnabled, diagnosticsVerbose: diagnosticsVerbose, dynamicColorEnabled: dynamicColorEnabled, editorCoordinatedTextCursorAnimationEnabled: editorCoordinatedTextCursorAnimationEnabled, editorFontSize: editorFontSize, editorLineSpacingMultiplier: editorLineSpacingMultiplier, editorSmoothCursorDurationMs: editorSmoothCursorDurationMs, editorSmoothCursorEnabled: editorSmoothCursorEnabled, editorTypingAnimationDurationMs: editorTypingAnimationDurationMs, editorTypingAnimationEnabled: editorTypingAnimationEnabled, locale: locale, selectedBuiltinThemeId: selectedBuiltinThemeId, selectedPaletteId: selectedPaletteId, statsDeviceId: statsDeviceId, themeMode: themeMode }
  return ok<LocalSettings>(value)
}

export function decodeLocalSettingsRanges(data: Object): DecodeResult<LocalSettingsRanges> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<LocalSettingsRanges>('LocalSettingsRanges: expected object')
  }
  const animationDurationMsR = reqObj(data, 'animationDurationMs')
  if (!animationDurationMsR.ok || animationDurationMsR.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.animationDurationMs: ${animationDurationMsR.error ?? 'missing object'}`) }
  const animationDurationMsDecoded = decodeSettingsRange(animationDurationMsR.value)
  if (!animationDurationMsDecoded.ok || animationDurationMsDecoded.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.animationDurationMs: ${animationDurationMsDecoded.error ?? 'decode failed'}`) }
  const animationDurationMs: SettingsRange = animationDurationMsDecoded.value
  const autoIndentWidthR = reqObj(data, 'autoIndentWidth')
  if (!autoIndentWidthR.ok || autoIndentWidthR.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.autoIndentWidth: ${autoIndentWidthR.error ?? 'missing object'}`) }
  const autoIndentWidthDecoded = decodeSettingsRange(autoIndentWidthR.value)
  if (!autoIndentWidthDecoded.ok || autoIndentWidthDecoded.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.autoIndentWidth: ${autoIndentWidthDecoded.error ?? 'decode failed'}`) }
  const autoIndentWidth: SettingsRange = autoIndentWidthDecoded.value
  const autoSaveDelayMsR = reqObj(data, 'autoSaveDelayMs')
  if (!autoSaveDelayMsR.ok || autoSaveDelayMsR.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.autoSaveDelayMs: ${autoSaveDelayMsR.error ?? 'missing object'}`) }
  const autoSaveDelayMsDecoded = decodeSettingsRange(autoSaveDelayMsR.value)
  if (!autoSaveDelayMsDecoded.ok || autoSaveDelayMsDecoded.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.autoSaveDelayMs: ${autoSaveDelayMsDecoded.error ?? 'decode failed'}`) }
  const autoSaveDelayMs: SettingsRange = autoSaveDelayMsDecoded.value
  const fontSizeR = reqObj(data, 'fontSize')
  if (!fontSizeR.ok || fontSizeR.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.fontSize: ${fontSizeR.error ?? 'missing object'}`) }
  const fontSizeDecoded = decodeSettingsRange(fontSizeR.value)
  if (!fontSizeDecoded.ok || fontSizeDecoded.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.fontSize: ${fontSizeDecoded.error ?? 'decode failed'}`) }
  const fontSize: SettingsRange = fontSizeDecoded.value
  const lineSpacingR = reqObj(data, 'lineSpacing')
  if (!lineSpacingR.ok || lineSpacingR.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.lineSpacing: ${lineSpacingR.error ?? 'missing object'}`) }
  const lineSpacingDecoded = decodeSettingsRange(lineSpacingR.value)
  if (!lineSpacingDecoded.ok || lineSpacingDecoded.value === undefined) { return err<LocalSettingsRanges>(`LocalSettingsRanges.lineSpacing: ${lineSpacingDecoded.error ?? 'decode failed'}`) }
  const lineSpacing: SettingsRange = lineSpacingDecoded.value
  const value: LocalSettingsRanges = { animationDurationMs: animationDurationMs, autoIndentWidth: autoIndentWidth, autoSaveDelayMs: autoSaveDelayMs, fontSize: fontSize, lineSpacing: lineSpacing }
  return ok<LocalSettingsRanges>(value)
}

export function decodeSettingsRange(data: Object): DecodeResult<SettingsRange> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SettingsRange>('SettingsRange: expected object')
  }
  const maxR = reqNum(data, 'max')
  if (!maxR.ok || maxR.value === undefined) { return err<SettingsRange>(`SettingsRange.max: ${maxR.error ?? 'missing or wrong type'}`) }
  const max: number = maxR.value
  const minR = reqNum(data, 'min')
  if (!minR.ok || minR.value === undefined) { return err<SettingsRange>(`SettingsRange.min: ${minR.error ?? 'missing or wrong type'}`) }
  const min: number = minR.value
  const stepR = reqNum(data, 'step')
  if (!stepR.ok || stepR.value === undefined) { return err<SettingsRange>(`SettingsRange.step: ${stepR.error ?? 'missing or wrong type'}`) }
  const step: number = stepR.value
  const value: SettingsRange = { max: max, min: min, step: step }
  return ok<SettingsRange>(value)
}

export function decodeSyncableSettings(data: Object): DecodeResult<SyncableSettings> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<SyncableSettings>('SyncableSettings: expected object')
  }
  const fontSizeR = reqNum(data, 'fontSize')
  if (!fontSizeR.ok || fontSizeR.value === undefined) { return err<SyncableSettings>(`SyncableSettings.fontSize: ${fontSizeR.error ?? 'missing or wrong type'}`) }
  const fontSize: number = fontSizeR.value
  const themeModeR = reqStr(data, 'themeMode')
  if (!themeModeR.ok || themeModeR.value === undefined) { return err<SyncableSettings>(`SyncableSettings.themeMode: ${themeModeR.error ?? 'missing or wrong type'}`) }
  const themeMode: string = themeModeR.value
  const value: SyncableSettings = { fontSize: fontSize, themeMode: themeMode }
  return ok<SyncableSettings>(value)
}

export function decodeThemeColorScheme(data: Object): DecodeResult<ThemeColorSchemeDto> {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) {
    return err<ThemeColorSchemeDto>('ThemeColorSchemeDto: expected object')
  }
  const backgroundR = reqStr(data, 'background')
  if (!backgroundR.ok || backgroundR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.background: ${backgroundR.error ?? 'missing or wrong type'}`) }
  const background: string = backgroundR.value
  const errorR = reqStr(data, 'error')
  if (!errorR.ok || errorR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.error: ${errorR.error ?? 'missing or wrong type'}`) }
  const error: string = errorR.value
  const error_containerR = reqStr(data, 'error_container')
  if (!error_containerR.ok || error_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.error_container: ${error_containerR.error ?? 'missing or wrong type'}`) }
  const error_container: string = error_containerR.value
  const inverse_on_surfaceR = reqStr(data, 'inverse_on_surface')
  if (!inverse_on_surfaceR.ok || inverse_on_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_on_surface: ${inverse_on_surfaceR.error ?? 'missing or wrong type'}`) }
  const inverse_on_surface: string = inverse_on_surfaceR.value
  const inverse_primaryR = reqStr(data, 'inverse_primary')
  if (!inverse_primaryR.ok || inverse_primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_primary: ${inverse_primaryR.error ?? 'missing or wrong type'}`) }
  const inverse_primary: string = inverse_primaryR.value
  const inverse_surfaceR = reqStr(data, 'inverse_surface')
  if (!inverse_surfaceR.ok || inverse_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.inverse_surface: ${inverse_surfaceR.error ?? 'missing or wrong type'}`) }
  const inverse_surface: string = inverse_surfaceR.value
  const on_backgroundR = reqStr(data, 'on_background')
  if (!on_backgroundR.ok || on_backgroundR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_background: ${on_backgroundR.error ?? 'missing or wrong type'}`) }
  const on_background: string = on_backgroundR.value
  const on_errorR = reqStr(data, 'on_error')
  if (!on_errorR.ok || on_errorR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_error: ${on_errorR.error ?? 'missing or wrong type'}`) }
  const on_error: string = on_errorR.value
  const on_error_containerR = reqStr(data, 'on_error_container')
  if (!on_error_containerR.ok || on_error_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_error_container: ${on_error_containerR.error ?? 'missing or wrong type'}`) }
  const on_error_container: string = on_error_containerR.value
  const on_primaryR = reqStr(data, 'on_primary')
  if (!on_primaryR.ok || on_primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary: ${on_primaryR.error ?? 'missing or wrong type'}`) }
  const on_primary: string = on_primaryR.value
  const on_primary_containerR = reqStr(data, 'on_primary_container')
  if (!on_primary_containerR.ok || on_primary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_container: ${on_primary_containerR.error ?? 'missing or wrong type'}`) }
  const on_primary_container: string = on_primary_containerR.value
  const on_primary_fixedR = reqStr(data, 'on_primary_fixed')
  if (!on_primary_fixedR.ok || on_primary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_fixed: ${on_primary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_primary_fixed: string = on_primary_fixedR.value
  const on_primary_fixed_variantR = reqStr(data, 'on_primary_fixed_variant')
  if (!on_primary_fixed_variantR.ok || on_primary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_primary_fixed_variant: ${on_primary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_primary_fixed_variant: string = on_primary_fixed_variantR.value
  const on_secondaryR = reqStr(data, 'on_secondary')
  if (!on_secondaryR.ok || on_secondaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary: ${on_secondaryR.error ?? 'missing or wrong type'}`) }
  const on_secondary: string = on_secondaryR.value
  const on_secondary_containerR = reqStr(data, 'on_secondary_container')
  if (!on_secondary_containerR.ok || on_secondary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_container: ${on_secondary_containerR.error ?? 'missing or wrong type'}`) }
  const on_secondary_container: string = on_secondary_containerR.value
  const on_secondary_fixedR = reqStr(data, 'on_secondary_fixed')
  if (!on_secondary_fixedR.ok || on_secondary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_fixed: ${on_secondary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_secondary_fixed: string = on_secondary_fixedR.value
  const on_secondary_fixed_variantR = reqStr(data, 'on_secondary_fixed_variant')
  if (!on_secondary_fixed_variantR.ok || on_secondary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_secondary_fixed_variant: ${on_secondary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_secondary_fixed_variant: string = on_secondary_fixed_variantR.value
  const on_surfaceR = reqStr(data, 'on_surface')
  if (!on_surfaceR.ok || on_surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_surface: ${on_surfaceR.error ?? 'missing or wrong type'}`) }
  const on_surface: string = on_surfaceR.value
  const on_surface_variantR = reqStr(data, 'on_surface_variant')
  if (!on_surface_variantR.ok || on_surface_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_surface_variant: ${on_surface_variantR.error ?? 'missing or wrong type'}`) }
  const on_surface_variant: string = on_surface_variantR.value
  const on_tertiaryR = reqStr(data, 'on_tertiary')
  if (!on_tertiaryR.ok || on_tertiaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary: ${on_tertiaryR.error ?? 'missing or wrong type'}`) }
  const on_tertiary: string = on_tertiaryR.value
  const on_tertiary_containerR = reqStr(data, 'on_tertiary_container')
  if (!on_tertiary_containerR.ok || on_tertiary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_container: ${on_tertiary_containerR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_container: string = on_tertiary_containerR.value
  const on_tertiary_fixedR = reqStr(data, 'on_tertiary_fixed')
  if (!on_tertiary_fixedR.ok || on_tertiary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_fixed: ${on_tertiary_fixedR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_fixed: string = on_tertiary_fixedR.value
  const on_tertiary_fixed_variantR = reqStr(data, 'on_tertiary_fixed_variant')
  if (!on_tertiary_fixed_variantR.ok || on_tertiary_fixed_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.on_tertiary_fixed_variant: ${on_tertiary_fixed_variantR.error ?? 'missing or wrong type'}`) }
  const on_tertiary_fixed_variant: string = on_tertiary_fixed_variantR.value
  const outlineR = reqStr(data, 'outline')
  if (!outlineR.ok || outlineR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.outline: ${outlineR.error ?? 'missing or wrong type'}`) }
  const outline: string = outlineR.value
  const outline_variantR = reqStr(data, 'outline_variant')
  if (!outline_variantR.ok || outline_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.outline_variant: ${outline_variantR.error ?? 'missing or wrong type'}`) }
  const outline_variant: string = outline_variantR.value
  const primaryR = reqStr(data, 'primary')
  if (!primaryR.ok || primaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary: ${primaryR.error ?? 'missing or wrong type'}`) }
  const primary: string = primaryR.value
  const primary_containerR = reqStr(data, 'primary_container')
  if (!primary_containerR.ok || primary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_container: ${primary_containerR.error ?? 'missing or wrong type'}`) }
  const primary_container: string = primary_containerR.value
  const primary_fixedR = reqStr(data, 'primary_fixed')
  if (!primary_fixedR.ok || primary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_fixed: ${primary_fixedR.error ?? 'missing or wrong type'}`) }
  const primary_fixed: string = primary_fixedR.value
  const primary_fixed_dimR = reqStr(data, 'primary_fixed_dim')
  if (!primary_fixed_dimR.ok || primary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.primary_fixed_dim: ${primary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const primary_fixed_dim: string = primary_fixed_dimR.value
  const scrimR = reqStr(data, 'scrim')
  if (!scrimR.ok || scrimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.scrim: ${scrimR.error ?? 'missing or wrong type'}`) }
  const scrim: string = scrimR.value
  const secondaryR = reqStr(data, 'secondary')
  if (!secondaryR.ok || secondaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary: ${secondaryR.error ?? 'missing or wrong type'}`) }
  const secondary: string = secondaryR.value
  const secondary_containerR = reqStr(data, 'secondary_container')
  if (!secondary_containerR.ok || secondary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_container: ${secondary_containerR.error ?? 'missing or wrong type'}`) }
  const secondary_container: string = secondary_containerR.value
  const secondary_fixedR = reqStr(data, 'secondary_fixed')
  if (!secondary_fixedR.ok || secondary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_fixed: ${secondary_fixedR.error ?? 'missing or wrong type'}`) }
  const secondary_fixed: string = secondary_fixedR.value
  const secondary_fixed_dimR = reqStr(data, 'secondary_fixed_dim')
  if (!secondary_fixed_dimR.ok || secondary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.secondary_fixed_dim: ${secondary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const secondary_fixed_dim: string = secondary_fixed_dimR.value
  const surfaceR = reqStr(data, 'surface')
  if (!surfaceR.ok || surfaceR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface: ${surfaceR.error ?? 'missing or wrong type'}`) }
  const surface: string = surfaceR.value
  const surface_brightR = reqStr(data, 'surface_bright')
  if (!surface_brightR.ok || surface_brightR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_bright: ${surface_brightR.error ?? 'missing or wrong type'}`) }
  const surface_bright: string = surface_brightR.value
  const surface_containerR = reqStr(data, 'surface_container')
  if (!surface_containerR.ok || surface_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container: ${surface_containerR.error ?? 'missing or wrong type'}`) }
  const surface_container: string = surface_containerR.value
  const surface_container_highR = reqStr(data, 'surface_container_high')
  if (!surface_container_highR.ok || surface_container_highR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_high: ${surface_container_highR.error ?? 'missing or wrong type'}`) }
  const surface_container_high: string = surface_container_highR.value
  const surface_container_highestR = reqStr(data, 'surface_container_highest')
  if (!surface_container_highestR.ok || surface_container_highestR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_highest: ${surface_container_highestR.error ?? 'missing or wrong type'}`) }
  const surface_container_highest: string = surface_container_highestR.value
  const surface_container_lowR = reqStr(data, 'surface_container_low')
  if (!surface_container_lowR.ok || surface_container_lowR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_low: ${surface_container_lowR.error ?? 'missing or wrong type'}`) }
  const surface_container_low: string = surface_container_lowR.value
  const surface_container_lowestR = reqStr(data, 'surface_container_lowest')
  if (!surface_container_lowestR.ok || surface_container_lowestR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_container_lowest: ${surface_container_lowestR.error ?? 'missing or wrong type'}`) }
  const surface_container_lowest: string = surface_container_lowestR.value
  const surface_dimR = reqStr(data, 'surface_dim')
  if (!surface_dimR.ok || surface_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_dim: ${surface_dimR.error ?? 'missing or wrong type'}`) }
  const surface_dim: string = surface_dimR.value
  const surface_tintR = reqStr(data, 'surface_tint')
  if (!surface_tintR.ok || surface_tintR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_tint: ${surface_tintR.error ?? 'missing or wrong type'}`) }
  const surface_tint: string = surface_tintR.value
  const surface_variantR = reqStr(data, 'surface_variant')
  if (!surface_variantR.ok || surface_variantR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.surface_variant: ${surface_variantR.error ?? 'missing or wrong type'}`) }
  const surface_variant: string = surface_variantR.value
  const tertiaryR = reqStr(data, 'tertiary')
  if (!tertiaryR.ok || tertiaryR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary: ${tertiaryR.error ?? 'missing or wrong type'}`) }
  const tertiary: string = tertiaryR.value
  const tertiary_containerR = reqStr(data, 'tertiary_container')
  if (!tertiary_containerR.ok || tertiary_containerR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_container: ${tertiary_containerR.error ?? 'missing or wrong type'}`) }
  const tertiary_container: string = tertiary_containerR.value
  const tertiary_fixedR = reqStr(data, 'tertiary_fixed')
  if (!tertiary_fixedR.ok || tertiary_fixedR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_fixed: ${tertiary_fixedR.error ?? 'missing or wrong type'}`) }
  const tertiary_fixed: string = tertiary_fixedR.value
  const tertiary_fixed_dimR = reqStr(data, 'tertiary_fixed_dim')
  if (!tertiary_fixed_dimR.ok || tertiary_fixed_dimR.value === undefined) { return err<ThemeColorSchemeDto>(`ThemeColorSchemeDto.tertiary_fixed_dim: ${tertiary_fixed_dimR.error ?? 'missing or wrong type'}`) }
  const tertiary_fixed_dim: string = tertiary_fixed_dimR.value
  const value: ThemeColorSchemeDto = { background: background, error: error, error_container: error_container, inverse_on_surface: inverse_on_surface, inverse_primary: inverse_primary, inverse_surface: inverse_surface, on_background: on_background, on_error: on_error, on_error_container: on_error_container, on_primary: on_primary, on_primary_container: on_primary_container, on_primary_fixed: on_primary_fixed, on_primary_fixed_variant: on_primary_fixed_variant, on_secondary: on_secondary, on_secondary_container: on_secondary_container, on_secondary_fixed: on_secondary_fixed, on_secondary_fixed_variant: on_secondary_fixed_variant, on_surface: on_surface, on_surface_variant: on_surface_variant, on_tertiary: on_tertiary, on_tertiary_container: on_tertiary_container, on_tertiary_fixed: on_tertiary_fixed, on_tertiary_fixed_variant: on_tertiary_fixed_variant, outline: outline, outline_variant: outline_variant, primary: primary, primary_container: primary_container, primary_fixed: primary_fixed, primary_fixed_dim: primary_fixed_dim, scrim: scrim, secondary: secondary, secondary_container: secondary_container, secondary_fixed: secondary_fixed, secondary_fixed_dim: secondary_fixed_dim, surface: surface, surface_bright: surface_bright, surface_container: surface_container, surface_container_high: surface_container_high, surface_container_highest: surface_container_highest, surface_container_low: surface_container_low, surface_container_lowest: surface_container_lowest, surface_dim: surface_dim, surface_tint: surface_tint, surface_variant: surface_variant, tertiary: tertiary, tertiary_container: tertiary_container, tertiary_fixed: tertiary_fixed, tertiary_fixed_dim: tertiary_fixed_dim }
  return ok<ThemeColorSchemeDto>(value)
}

// </wire-generated>
