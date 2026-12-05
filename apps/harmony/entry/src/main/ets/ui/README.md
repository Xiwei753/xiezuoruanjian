# 跨页面的 ArkUI 显示层

[AdaptiveContext](adaptive/AdaptiveContext.ets) 读取窗口矩形与密度，将窗口变化、安全区域、折叠状态和键盘变化整理为 `AdaptiveState`。布局选择看可用宽高；窗口台创建成功才初始化，销毁时 `dispose` 解绑。页面注册 `onWindowSizeChange` 后保存返回的清理函数，或以原 observer 移除订阅。[宽屏界面参考](../../../../../../../docs/ui/reference/widescreen/README.md)

[HarmonyThemeAdapter](theme/HarmonyThemeAdapter.ets) 协调用户外观设置与系统配置；[HarmonyColorModeController](theme/HarmonyColorModeController.ets) 在 Ability 和页面就绪后应用颜色模式。布局与颜色共用 [LayoutTokens](theme/LayoutTokens.ets)、[DesignTokens](theme/DesignTokens.ets)。新增页面操作可复用 [CompactDialogs](components/CompactDialogs.ets)、[PrimaryFab](components/PrimaryFab.ets) 和 [SyncStatusStrip](components/SyncStatusStrip.ets)。跨端错误消息通过 [MessageKeyMapper](i18n/MessageKeyMapper.ets) 映射到本地资源。版本分支和材质的适用位置见[平台矩阵](../platform/API_MATRIX.md)。
