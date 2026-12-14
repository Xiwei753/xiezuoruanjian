// 设置与主题线路 DTO
//
// Issue #1077：本文件的线路类型由 core/writer_core 的 Rust serde DTO 通过
// tools/bridge_codegen 生成（Schemars 序列化契约）。新增/修改字段只改 Rust DTO，
// 然后运行：
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
// 生成块之外只保留平台本地语义（UI 输入类型、错误码、Map 适配等）。

// <wire-generated>
// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。
// 不要手改字段：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行
//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

export interface BuiltinThemeDto {
  dark_scheme: ThemeColorSchemeDto
  light_scheme: ThemeColorSchemeDto
  name: string
  theme_id: string
}


export interface DeviceInfo {
  deviceClass: string
  deviceId: string
  platform: string
}


export interface LocalSettings {
  aiEnabled: boolean
  appearanceMode: string
  autoIndentEnabled: boolean
  autoIndentWidth: number
  autoSaveDelayMs: number
  autoSaveEnabled: boolean
  colorSource: string
  diagnosticsEnabled: boolean
  diagnosticsVerbose: boolean
  dynamicColorEnabled: boolean
  editorCoordinatedTextCursorAnimationEnabled: boolean
  editorFontSize: number
  editorLineSpacingMultiplier: number
  editorSmoothCursorDurationMs: number
  editorSmoothCursorEnabled: boolean
  editorTypingAnimationDurationMs: number
  editorTypingAnimationEnabled: boolean
  locale: string | null
  selectedBuiltinThemeId: string
  selectedPaletteId: string
  statsDeviceId: string | null
  themeMode: string | null
}


export interface LocalSettingsRanges {
  animationDurationMs: SettingsRange
  autoIndentWidth: SettingsRange
  autoSaveDelayMs: SettingsRange
  fontSize: SettingsRange
  lineSpacing: SettingsRange
}


export interface SettingsRange {
  max: number
  min: number
  step: number
}


export interface SyncableSettings {
  fontSize: number
  themeMode: string
}


export interface ThemeColorSchemeDto {
  background: string
  error: string
  error_container: string
  inverse_on_surface: string
  inverse_primary: string
  inverse_surface: string
  on_background: string
  on_error: string
  on_error_container: string
  on_primary: string
  on_primary_container: string
  on_primary_fixed: string
  on_primary_fixed_variant: string
  on_secondary: string
  on_secondary_container: string
  on_secondary_fixed: string
  on_secondary_fixed_variant: string
  on_surface: string
  on_surface_variant: string
  on_tertiary: string
  on_tertiary_container: string
  on_tertiary_fixed: string
  on_tertiary_fixed_variant: string
  outline: string
  outline_variant: string
  primary: string
  primary_container: string
  primary_fixed: string
  primary_fixed_dim: string
  scrim: string
  secondary: string
  secondary_container: string
  secondary_fixed: string
  secondary_fixed_dim: string
  surface: string
  surface_bright: string
  surface_container: string
  surface_container_high: string
  surface_container_highest: string
  surface_container_low: string
  surface_container_lowest: string
  surface_dim: string
  surface_tint: string
  surface_variant: string
  tertiary: string
  tertiary_container: string
  tertiary_fixed: string
  tertiary_fixed_dim: string
}

// </wire-generated>


// ─── 平台显示用的主题模式（不是 Rust 线路枚举） ───

export type ThemeMode = 'light' | 'dark' | 'system'

