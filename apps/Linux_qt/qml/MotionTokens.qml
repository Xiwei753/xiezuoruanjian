// =============================================================================
// MotionTokens.qml — 应用自己的动画时长
// =============================================================================
//
// 这里不再从 Kirigami.Units.shortDuration / longDuration 派生：那些值会被
// KDE 平台插件按系统「动画速度 / 关闭动画」改写，导致同一份界面在不同桌面
// 行为不同。本应用的选择是**固定时长、不跟随系统**，再由设置页的
// 「界面动画」开关统一关闭（关闭后所有时长归 0，过渡立即完成）。
//
// 新增动画请使用这里的 pressMs / hoverMs / menuMs / dialogMs，
// 不要再写裸毫秒数或 Kirigami.Units.*Duration。

import QtQuick

QtObject {
    id: root

    // 设置页开关（SettingsBackend.ui_animations_enabled）。
    // settingsBackend 是 root context 注入的后端；未注入或后端还没这个属性时
    // 按开启处理，避免测试壳或早期初始化把动画误关成 0。
    readonly property bool enabled: {
        if (typeof settingsBackend === "undefined" || settingsBackend === null)
            return true
        return settingsBackend.ui_animations_enabled !== false
    }

    /// 按下 / 小范围状态变化。
    readonly property int pressMs: enabled ? 100 : 0
    /// 悬停、颜色与边框过渡。
    readonly property int hoverMs: enabled ? 100 : 0
    /// 菜单、抽屉等中等面积出现。
    readonly property int menuMs: enabled ? 140 : 0
    /// 面板展开 / 折叠（工具轨、折叠钮、原地编辑卡）。
    readonly property int paneMs: enabled ? 180 : 0
    /// 弹窗、页面级过渡。
    readonly property int dialogMs: enabled ? 200 : 0
}
