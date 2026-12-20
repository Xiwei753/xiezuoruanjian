// WideSettingsCategoryContent — 宽屏设置浮层里的分类正文（Issue #972 评论）。
//
// 浮层外框、分类卡头由 WideSettingsOverlay / WideSettingsSection 拥有；
// 这里只画宽屏自己的设置项排版：两列信息行、宽控件、分组内的说明与操作。
// 数据与副作用仍全部走现有 SettingsViewModel / 主题适配器 / 同步控制器，
// 不复制窄屏 SectionContent 的视觉 builder。

import { HanddrawnThemeSettings } from '../HanddrawnThemeSettings'
import { BuiltinThemeDto, LocalSettings } from '../../../../corebridge/dto/SettingsDtos'
import { SyncConfig } from '../../../../corebridge/dto/SyncDtos'
import { ThemeMode } from '../../../../ui/theme/HarmonyThemeTypes'
import { DesignTokens } from '../../../../ui/theme/DesignTokens'
import { GripAdaptiveToggleRow } from '../../../../ui/components/GripAdaptiveToggleRow'
import { SettingsSectionId, SettingsViewModel } from '../../presentation/SettingsViewModel'
import { SyncDiagnosticsPresenter } from '../../presentation/SyncDiagnosticsPresenter'
import { DeviceSyncViewModel } from '../../presentation/DeviceSyncViewModel'
import { TrustedDeviceInfo } from '../../../../platform/device/TrustedDeviceService'
import { GripLayoutSide } from '../../../../ui/adaptive/GripLayoutSide'
import { EditorFontSizeSlider } from '../EditorFontSizeSlider'
import { EditorFontFileRow } from '../EditorFontFileRow'

interface WideSelectOption {
  value: string
  icon: string
}

@ComponentV2
export struct WideSettingsCategoryContent {
  @Param sectionId: SettingsSectionId = 'appearance'
  @Param viewModel: SettingsViewModel = new SettingsViewModel()
  // Issue #988：宽窄屏共用同一个附近设备 ViewModel。
  @Param deviceSync: DeviceSyncViewModel = new DeviceSyncViewModel()
  // Issue #986：智感握姿决定 Switch 所在侧；只反转开关与文字，不镜像文字方向。
  @Param gripSide: GripLayoutSide = 'right'

  // 主题变化涉及全局适配器和持久化，由 SettingsContent 统一执行。
  @Param onSetThemeMode: (mode: ThemeMode) => void = (_mode: ThemeMode) => {}
  @Param onSetBuiltinTheme: (themeId: string) => void = (_themeId: string) => {}
  @Param onRequestSync: () => void = () => {}
  @Param onOpenConflicts: () => void = () => {}
  @Param onOpenThirdPartyNotices: () => void = () => {}
  @Param onExportDiagnostics: () => void = () => {}
  @Param conflictRemaining: number = -1
  @Param conflictEntryVisible: boolean = false
  // Issue #982：搜索结果精确定位后，父组件传入需要短暂高亮的设置项 key。
  @Param highlightedSettingKey: string = ''
  /** 与父 SettingsContent 实例序号一致，避免多份设置页产生重复组件 id。 */
  @Param idPrefix: string = ''

  private rowId(settingKey: string): string {
    return `setting_${this.idPrefix}_${settingKey}`
  }

  private rowBackground(settingKey: string): ResourceColor {
    return this.highlightedSettingKey === settingKey
      ? $r('sys.color.comp_background_gray')
      : Color.Transparent
  }

  private themeLabels(): string[] {
    return [
      getContext(this).resourceManager.getStringSync($r('app.string.follow_system').id),
      getContext(this).resourceManager.getStringSync($r('app.string.light_mode').id),
      getContext(this).resourceManager.getStringSync($r('app.string.dark_mode').id)
    ]
  }

  private themeSelectOptions(): WideSelectOption[] {
    const labels: string[] = this.themeLabels()
    const options: WideSelectOption[] = []
    for (let index: number = 0; index < labels.length; index++) {
      options.push({ value: labels[index], icon: '' })
    }
    return options
  }

  private builtinThemeSelectOptions(): WideSelectOption[] {
    const options: WideSelectOption[] = []
    for (let index: number = 0; index < this.viewModel.builtinThemes.length; index++) {
      options.push({ value: this.viewModel.builtinThemes[index].name, icon: '' })
    }
    return options
  }

  private themeIndex(): number {
    const mode: string = this.viewModel.settings.appearanceMode || this.viewModel.settings.themeMode || 'system'
    const modes: string[] = ['system', 'light', 'dark']
    const index: number = modes.indexOf(mode)
    return index >= 0 ? index : 0
  }

  private builtinThemeIndex(): number {
    const id: string = this.viewModel.settings.selectedBuiltinThemeId || ''
    if (id.length === 0) {
      return 0
    }
    const index: number = this.viewModel.builtinThemes.findIndex((theme: BuiltinThemeDto) => theme.theme_id === id)
    return index >= 0 ? index : 0
  }

  private builtinThemeName(): string {
    const id: string = this.viewModel.settings.selectedBuiltinThemeId || ''
    if (id.length === 0) {
      return '素笺默认'
    }
    const theme: BuiltinThemeDto | undefined =
      this.viewModel.builtinThemes.find((item: BuiltinThemeDto) => item.theme_id === id)
    return theme ? theme.name : '素笺默认'
  }

  private conflictLabel(): string {
    if (this.conflictRemaining > 0) {
      return `同步冲突 ${this.conflictRemaining} 处，查看并解决`
    }
    return '查看同步冲突'
  }

  build() {
    Column({ space: 4 }) {
      if (this.sectionId === 'appearance') {
        this.AppearanceRows()
        HanddrawnThemeSettings()
      } else if (this.sectionId === 'editor') {
        this.EditorRows()
      } else if (this.sectionId === 'save') {
        this.SaveRows()
      } else if (this.sectionId === 'sync') {
        this.SyncRows()
      } else if (this.sectionId === 'ai') {
        this.AiRows()
      } else if (this.sectionId === 'diagnostics') {
        this.DiagnosticsRows()
      } else if (this.sectionId === 'about') {
        this.AboutRows()
      } else if (this.sectionId === 'recovery') {
        this.PlaceholderRows('恢复功能即将上线')
      } else if (this.sectionId === 'laboratory') {
        this.PlaceholderRows('实验室功能即将上线')
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)
  }

  @Builder
  AppearanceRows() {
    // 主题模式
    Row({ space: 12 }) {
      Text($r('app.string.theme_mode'))
        .fontSize(16)
        .layoutWeight(1)
      Select(this.themeSelectOptions())
        .selected(this.themeIndex())
        .value(this.themeLabels()[this.themeIndex()])
        .width('32%')
        .onSelect((index: number) => {
          const modes: ThemeMode[] = ['system', 'light', 'dark']
          this.onSetThemeMode(modes[index])
        })
    }
    .id(this.rowId('appearanceMode'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('appearanceMode'))
    .alignItems(VerticalAlign.Center)

    // 内置主题：HarmonyOS 只使用 ArkUI 系统色与内置主题，不读取 Android 设备配色（Issue #1005）。
    if (this.viewModel.builtinThemes.length > 0) {
      Row({ space: 12 }) {
        Text('内置主题（实验性）')
          .fontSize(16)
          .layoutWeight(1)
        Select(this.builtinThemeSelectOptions())
          .selected(this.builtinThemeIndex())
          .value(this.builtinThemeName())
          .width('32%')
          .onSelect((index: number) => {
            if (index < this.viewModel.builtinThemes.length) {
              this.onSetBuiltinTheme(this.viewModel.builtinThemes[index].theme_id)
            }
          })
      }
      .id(this.rowId('selectedBuiltinThemeId'))
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
      .borderRadius(DesignTokens.radiusSm)
      .backgroundColor(this.rowBackground('selectedBuiltinThemeId'))
      .alignItems(VerticalAlign.Center)
    }

    // 界面语言
    Row({ space: 12 }) {
      Text('界面语言')
        .fontSize(16)
        .layoutWeight(1)
      Text('简体中文')
        .fontSize(13)
        .fontColor($r('sys.color.font_secondary'))
    }
    .id(this.rowId('locale'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('locale'))
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  EditorRows() {
    EditorFontFileRow()
    // 字体大小（旧同步键 fontSize 也定位到这里）
    Row() {
      EditorFontSizeSlider({
        value: this.viewModel.settings.editorFontSize,
        minValue: this.viewModel.settingsRanges.fontSize.min,
        maxValue: this.viewModel.settingsRanges.fontSize.max,
        stepValue: this.viewModel.settingsRanges.fontSize.step,
        wideLayout: true,
        onValueChange: (value: number): void => this.viewModel.setEditorFontSize(value)
      })
    }
    .id(this.rowId('editorFontSize'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('editorFontSize'))
    .alignItems(VerticalAlign.Center)

    // 行距倍数
    Row({ space: 12 }) {
      Column({ space: 2 }) {
        Text($r('app.string.line_spacing_multiplier'))
          .fontSize(16)
        Text(this.viewModel.settings.editorLineSpacingMultiplier.toFixed(1))
          .fontSize(11)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      Slider({
        value: this.viewModel.settings.editorLineSpacingMultiplier,
        min: this.viewModel.settingsRanges.lineSpacing.min,
        max: this.viewModel.settingsRanges.lineSpacing.max,
        step: this.viewModel.settingsRanges.lineSpacing.step
      })
        .width('42%')
        .onChange((value: number) => {
          const rounded: number = Math.round(value * 10) / 10
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.editorLineSpacingMultiplier = rounded
            return settings
          })
          this.viewModel.saveSettings()
        })
    }
    .id(this.rowId('editorLineSpacingMultiplier'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('editorLineSpacingMultiplier'))
    .alignItems(VerticalAlign.Center)

    Row() {
      GripAdaptiveToggleRow({
        side: this.gripSide,
        isOn: this.viewModel.settings.autoIndentEnabled,
        onChange: (isOn: boolean): void => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.autoIndentEnabled = isOn
            return settings
          })
          this.viewModel.saveSettings()
        }
      }) {
        Text($r('app.string.auto_indent')).fontSize(16)
      }
    }
    .id(this.rowId('autoIndentEnabled'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('autoIndentEnabled'))
    .alignItems(VerticalAlign.Center)

    Row({ space: 12 }) {
      Column({ space: 2 }) {
        Text($r('app.string.indent_width'))
          .fontSize(16)
        Text(`${this.viewModel.settings.autoIndentWidth}`)
          .fontSize(11)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      Slider({
        value: this.viewModel.settings.autoIndentWidth,
        min: this.viewModel.settingsRanges.autoIndentWidth.min,
        max: this.viewModel.settingsRanges.autoIndentWidth.max,
        step: this.viewModel.settingsRanges.autoIndentWidth.step
      })
        .width('42%')
        .onChange((value: number) => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.autoIndentWidth = value
            return settings
          })
          this.viewModel.saveSettings()
        })
    }
    .id(this.rowId('autoIndentWidth'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('autoIndentWidth'))
    .alignItems(VerticalAlign.Center)

    Row() {
      GripAdaptiveToggleRow({
        side: this.gripSide,
        isOn: this.viewModel.settings.editorSmoothCursorEnabled,
        onChange: (isOn: boolean): void => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.editorSmoothCursorEnabled = isOn
            return settings
          })
          this.viewModel.saveSettings()
        }
      }) {
        Text('平滑光标').fontSize(16)
      }
    }
    .id(this.rowId('editorSmoothCursorEnabled'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('editorSmoothCursorEnabled'))
    .alignItems(VerticalAlign.Center)

    Row({ space: 12 }) {
      Column({ space: 2 }) {
        Text('平滑光标时长')
          .fontSize(16)
        Text(`${this.viewModel.settings.editorSmoothCursorDurationMs}ms`)
          .fontSize(11)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      Slider({
        value: this.viewModel.settings.editorSmoothCursorDurationMs,
        min: this.viewModel.settingsRanges.animationDurationMs.min,
        max: this.viewModel.settingsRanges.animationDurationMs.max,
        step: this.viewModel.settingsRanges.animationDurationMs.step
      })
        .width('42%')
        .enabled(this.viewModel.settings.editorSmoothCursorEnabled)
        .onChange((value: number) => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.editorSmoothCursorDurationMs = value
            return settings
          })
          this.viewModel.saveSettings()
        })
    }
    .id(this.rowId('editorSmoothCursorDurationMs'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('editorSmoothCursorDurationMs'))
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  SaveRows() {
    Row() {
      GripAdaptiveToggleRow({
        side: this.gripSide,
        isOn: this.viewModel.settings.autoSaveEnabled,
        onChange: (isOn: boolean): void => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.autoSaveEnabled = isOn
            return settings
          })
          this.viewModel.saveSettings()
        }
      }) {
        Text($r('app.string.auto_save')).fontSize(16)
      }
    }
    .id(this.rowId('autoSaveEnabled'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('autoSaveEnabled'))
    .alignItems(VerticalAlign.Center)

    // 自动保存延迟始终渲染；关闭自动保存时禁用，保证搜索能定位到实际设置项。
    Row({ space: 12 }) {
      Column({ space: 2 }) {
        Text($r('app.string.auto_save_delay'))
          .fontSize(16)
        Text(`${Math.round(this.viewModel.settings.autoSaveDelayMs / 1000)} 秒`)
          .fontSize(11)
          .fontColor($r('sys.color.font_tertiary'))
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      Slider({
        value: this.viewModel.settings.autoSaveDelayMs / 1000,
        min: this.viewModel.settingsRanges.autoSaveDelayMs.min / 1000,
        max: this.viewModel.settingsRanges.autoSaveDelayMs.max / 1000,
        step: this.viewModel.settingsRanges.autoSaveDelayMs.step / 1000
      })
        .width('42%')
        .enabled(this.viewModel.settings.autoSaveEnabled)
        .onChange((value: number) => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.autoSaveDelayMs = value * 1000
            return settings
          })
          this.viewModel.saveSettings()
        })
    }
    .id(this.rowId('autoSaveDelayMs'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('autoSaveDelayMs'))
    .alignItems(VerticalAlign.Center)
  }

  // Issue #988：附近设备同步与云备份并列，不要求 GitHub 仓库或应用内账号。
  @Builder
  NearbyDeviceSyncRows() {
    Column({ space: 8 }) {
      Text('附近设备同步')
        .fontSize(16)
        .fontWeight(FontWeight.Medium)
        .width('100%')
      Text('通过系统可信设备同步作品与星图；双方都无需 GitHub 仓库，也不会传递 GitHub Token。')
        .fontSize(12)
        .opacity(0.72)
        .width('100%')
      if (this.deviceSync.devices.length > 0) {
        ForEach(this.deviceSync.devices, (device: TrustedDeviceInfo) => {
          Row({ space: 8 }) {
            Text(`${device.deviceName}${device.online ? '' : '（离线）'}`)
              .fontSize(14)
              .layoutWeight(1)
            Button(this.deviceSync.selectedNetworkId === device.networkId ? '已选择' : '选择')
              .fontSize(12)
              .height(30)
              .onClick(() => this.deviceSync.selectDevice(device))
          }
          .width('100%')
          .padding({ top: 4, bottom: 4 })
        }, (device: TrustedDeviceInfo): string => device.networkId)
      }

      Text(this.deviceSync.statusMessage)
        .fontSize(12)
        .fontColor($r('sys.color.font_secondary'))
        .width('100%')

      if (this.deviceSync.displayState === 'empty' ||
        (this.deviceSync.supported && this.deviceSync.connectionState === 'error')) {
        Button('刷新设备')
          .fontSize(12)
          .height(32)
          .onClick(() => this.deviceSync.refresh())
      }

      if (this.deviceSync.displayState === 'selected' ||
        this.deviceSync.displayState === 'connected') {
        Button(this.deviceSync.displayState === 'connected' ? '断开' : '连接')
          .fontSize(12)
          .height(32)
          .onClick(() => {
            if (this.deviceSync.displayState === 'connected') {
              this.deviceSync.disconnect()
            } else {
              this.deviceSync.connectSelected()
            }
          })
      }

      if (this.deviceSync.displayState === 'connected') {
        Text(this.deviceSync.remoteCloudLabel())
          .fontSize(12)
          .fontColor($r('sys.color.font_tertiary'))
          .width('100%')
      }
    }
    .width('100%')
    .padding({ top: 8, bottom: 8 })
  }

  @Builder
  SyncRows() {
    Column({ space: 8 }) {
      Text('云端同步')
        .fontSize(16)
        .fontWeight(FontWeight.Medium)
        .width('100%')
      Row() {
        GripAdaptiveToggleRow({
          side: this.gripSide,
          isOn: this.viewModel.syncConfig?.enabled || false,
          onChange: (isOn: boolean): void => {
            const config: SyncConfig | null = this.viewModel.syncConfig
            if (config) {
              const next: SyncConfig = {
                enabled: isOn,
                activeProvider: config.activeProvider,
                providerConfig: config.providerConfig,
                autoSync: config.autoSync,
                syncIntervalSeconds: config.syncIntervalSeconds,
                hasNetworkPermission: config.hasNetworkPermission,
                hasNetworkStatePermission: config.hasNetworkStatePermission
              }
              this.viewModel.updateSyncConfig(next)
            }
          }
        }) {
          Text($r('app.string.enable_sync')).fontSize(16)
        }
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })

      if (this.viewModel.syncConfig?.enabled) {
        Row() {
          GripAdaptiveToggleRow({
            side: this.gripSide,
            isOn: this.viewModel.syncConfig?.autoSync || false,
            onChange: (isOn: boolean): void => {
              const config: SyncConfig | null = this.viewModel.syncConfig
              if (config) {
                const next: SyncConfig = {
                  enabled: config.enabled,
                  activeProvider: config.activeProvider,
                  providerConfig: config.providerConfig,
                  autoSync: isOn,
                  syncIntervalSeconds: config.syncIntervalSeconds,
                  hasNetworkPermission: config.hasNetworkPermission,
                  hasNetworkStatePermission: config.hasNetworkStatePermission
                }
                this.viewModel.updateSyncConfig(next)
              }
            }
          }) {
            Text($r('app.string.auto_sync')).fontSize(16)
          }
        }
        .width('100%')
        .padding({ top: 12, bottom: 12 })
        .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })

      Column({ space: 6 }) {
        Text($r('app.string.repository_https_url'))
          .fontSize(13)
          .fontColor($r('sys.color.font_secondary'))
        TextInput({ text: this.viewModel.syncRemoteUrl })
          .width('100%')
          .fontSize(13)
          .borderRadius(DesignTokens.inputFieldRadius)
          .onChange((value: string) => {
            this.viewModel.updateSyncRemoteUrl(value)
          })
          .onBlur(() => { void this.viewModel.commitSyncProfile() })
          .onSubmit(() => { void this.viewModel.commitSyncProfile() })
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
      .alignItems(HorizontalAlign.Start)

      Column({ space: 6 }) {
        Text($r('app.string.access_token_optional'))
          .fontSize(13)
          .fontColor($r('sys.color.font_secondary'))
        TextInput({ text: this.viewModel.syncToken })
          .width('100%')
          .fontSize(13)
          .borderRadius(DesignTokens.inputFieldRadius)
          .type(InputType.Password)
          .showPasswordIcon(true)
          .onChange((value: string) => {
            this.viewModel.updateSyncToken(value)
          })
          .onBlur(() => {
            void this.viewModel.commitSyncProfile()
          })
          .onSubmit(() => {
            void this.viewModel.commitSyncProfile()
          })
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
      .alignItems(HorizontalAlign.Start)

      Row({ space: 12 }) {
        Text($r('app.string.advanced_settings'))
          .fontSize(16)
          .layoutWeight(1)
        Text(this.viewModel.syncAdvancedExpanded ? '−' : '+')
          .fontSize(16)
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
      .onClick(() => {
        this.viewModel.toggleSyncAdvanced()
      })
      .alignItems(VerticalAlign.Center)

      if (this.viewModel.syncAdvancedExpanded) {
        Column({ space: 6 }) {
          Text($r('app.string.branch'))
            .fontSize(13)
            .fontColor($r('sys.color.font_secondary'))
          TextInput({ text: this.viewModel.syncBranch })
            .width('100%')
            .fontSize(13)
            .borderRadius(DesignTokens.inputFieldRadius)
            .onChange((value: string) => {
              this.viewModel.updateSyncBranch(value)
            })
            .onBlur(() => { void this.viewModel.commitSyncProfile() })
            .onSubmit(() => { void this.viewModel.commitSyncProfile() })
        }
        .width('100%')
        .padding({ top: 12, bottom: 12 })
        .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
        .alignItems(HorizontalAlign.Start)

        Column({ space: 6 }) {
          Text($r('app.string.username'))
            .fontSize(13)
            .fontColor($r('sys.color.font_secondary'))
          TextInput({ text: this.viewModel.syncUsername })
            .width('100%')
            .fontSize(13)
            .borderRadius(DesignTokens.inputFieldRadius)
            .onChange((value: string) => {
              this.viewModel.updateSyncUsername(value)
            })
            .onBlur(() => { void this.viewModel.commitSyncProfile() })
            .onSubmit(() => { void this.viewModel.commitSyncProfile() })
        }
        .width('100%')
        .padding({ top: 12, bottom: 12 })
        .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
        .alignItems(HorizontalAlign.Start)
      }

      Row({ space: 12 }) {
        Column({ space: 2 }) {
          Text($r('app.string.sync_interval'))
            .fontSize(16)
          Text(`${this.viewModel.syncConfig?.syncIntervalSeconds || 300} 秒`)
            .fontSize(11)
            .fontColor($r('sys.color.font_tertiary'))
        }
        .layoutWeight(1)
        .alignItems(HorizontalAlign.Start)
        Slider({ value: this.viewModel.syncConfig?.syncIntervalSeconds || 300, min: 60, max: 3600, step: 60 })
          .width('42%')
          .onChange((value: number) => {
            const config: SyncConfig | null = this.viewModel.syncConfig
            if (config) {
              const next: SyncConfig = {
                enabled: config.enabled,
                activeProvider: config.activeProvider,
                providerConfig: config.providerConfig,
                autoSync: config.autoSync,
                syncIntervalSeconds: value,
                hasNetworkPermission: config.hasNetworkPermission,
                hasNetworkStatePermission: config.hasNetworkStatePermission
              }
              this.viewModel.updateSyncConfig(next)
            }
          })
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
      .alignItems(VerticalAlign.Center)

      }

      Row({ space: 10 }) {
        Button($r('app.string.sync_section'))
          .fontSize(13)
          .onClick(() => {
            this.onRequestSync()
          })
        Button($r('app.string.diagnose'))
          .fontSize(13)
          .enabled(!this.viewModel.isDiagnosing)
          .onClick(() => {
            this.viewModel.runSyncDiagnostics()
          })
        Blank()
      }
      .width('100%')
      .padding({ top: 12, bottom: 12 })
      .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })

      if (this.conflictEntryVisible) {
        Button(this.conflictLabel())
          .fontSize(13)
          .backgroundColor(Color.Transparent)
          .fontColor($r('sys.color.font_emphasize'))
          .padding({ left: 0, right: 0 })
          .onClick(() => {
            this.onOpenConflicts()
          })
      }

      // Issue #972 复核：读取现有 ViewModel 的诊断结果，不重新发起诊断。
      if (this.viewModel.syncDiagnostics) {
        this.SyncDiagnosticsCard()
      }
    }
    .width('100%')
    .alignItems(HorizontalAlign.Start)

    Divider()
      .color($r('sys.color.comp_divider'))
      .opacity(0.5)
    this.NearbyDeviceSyncRows()
  }

  @Builder
  SyncDiagnosticsCard() {
    Column({ space: 8 }) {
      Text($r('app.string.diagnostics_result'))
        .fontSize(14)
        .fontWeight(FontWeight.Medium)
        .width('100%')

      Row() {
        this.SyncDiagnosticItem($r('app.string.network'),
          SyncDiagnosticsPresenter.networkStatus(this.viewModel.syncDiagnostics!))
        this.SyncDiagnosticItem($r('app.string.auth'),
          SyncDiagnosticsPresenter.authStatus(this.viewModel.syncDiagnostics!))
        this.SyncDiagnosticItem($r('app.string.repository'),
          SyncDiagnosticsPresenter.repositoryStatus(this.viewModel.syncDiagnostics!))
      }
      .width('100%')
      .justifyContent(FlexAlign.SpaceAround)

      Text(SyncDiagnosticsPresenter.summary(getContext(this), this.viewModel.syncDiagnostics!))
        .fontSize(12)
        .fontColor($r('sys.color.font_secondary'))
        .width('100%')
    }
    .width('100%')
    .padding(10)
    .margin({ top: 6 })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor($r('sys.color.comp_background_gray'))
    .alignItems(HorizontalAlign.Start)
  }

  @Builder
  SyncDiagnosticItem(label: ResourceStr, status: string) {
    Column() {
      Text(label)
        .fontSize(11)
        .fontWeight(FontWeight.Medium)
      Text(status)
        .fontSize(10)
        .fontColor($r('sys.color.font_secondary'))
        .margin({ top: 2 })
    }
    .alignItems(HorizontalAlign.Center)
  }

  @Builder
  AiRows() {
    Row() {
      GripAdaptiveToggleRow({
        side: this.gripSide,
        isOn: this.viewModel.settings.aiEnabled,
        onChange: (isOn: boolean): void => {
          this.viewModel.updateSettings((settings: LocalSettings): LocalSettings => {
            settings.aiEnabled = isOn
            return settings
          })
          this.viewModel.saveSettings()
        }
      }) {
        Column({ space: 2 }) {
          Text($r('app.string.enable_ai')).fontSize(16)
          Text('AI 能力尚未接入写作工具面板')
            .fontSize(11)
            .fontColor($r('sys.color.font_tertiary'))
        }
      }
    }
    .id(this.rowId('aiEnabled'))
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .borderRadius(DesignTokens.radiusSm)
    .backgroundColor(this.rowBackground('aiEnabled'))
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  DiagnosticsRows() {
    Row() {
      Button('导出诊断包')
        .fontSize(13)
        .onClick(() => {
          this.onExportDiagnostics()
        })
      Blank()
    }
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
  }

  @Builder
  AboutRows() {
    this.AboutRow($r('app.string.about_app_name_label'), $r('app.string.about_app_name'))
    this.AboutRow($r('app.string.about_author_label'), $r('app.string.about_author'))
    this.AboutRow($r('app.string.about_license_label'), $r('app.string.about_license'))

    Column({ space: 4 }) {
      Text($r('app.string.about_project_label'))
        .fontSize(13)
        .fontColor($r('sys.color.font_secondary'))
      Text('GitHub: github.com/Xiwei753/xiezuoruanjian')
        .fontSize(13)
      Text($r('app.string.about_gitee'))
        .fontSize(13)
    }
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .alignItems(HorizontalAlign.Start)

    Button($r('app.string.about_third_party_resources'))
      .fontSize(13)
      .backgroundColor(Color.Transparent)
      .fontColor($r('sys.color.font_emphasize'))
      .padding({ left: 0, right: 0 })
      .onClick(() => {
        this.onOpenThirdPartyNotices()
      })

    Text($r('app.string.about_mirror_note'))
      .fontSize(12)
      .fontColor($r('sys.color.font_tertiary'))
      .margin({ top: 6, bottom: 6 })

    this.AboutRow($r('app.string.version_info'), $r('app.string.about_platform'))

    Row({ space: 12 }) {
      Text($r('app.string.workspace_path'))
        .fontSize(16)
        .layoutWeight(1)
      Text('—')
        .fontSize(13)
        .fontColor($r('sys.color.font_secondary'))
    }
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  AboutRow(label: Resource, value: Resource) {
    Row({ space: 12 }) {
      Text(label)
        .fontSize(16)
        .layoutWeight(1)
      Text(value)
        .fontSize(13)
        .fontColor($r('sys.color.font_secondary'))
        .maxLines(2)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
    }
    .width('100%')
    .padding({ top: 12, bottom: 12 })
    .border({ width: { bottom: 0.5 }, color: $r('sys.color.comp_divider') })
    .alignItems(VerticalAlign.Center)
  }

  @Builder
  PlaceholderRows(text: string) {
    Text(text)
      .fontSize(13)
      .fontColor($r('sys.color.font_secondary'))
      .padding({ top: 8, bottom: 8 })
  }
}
