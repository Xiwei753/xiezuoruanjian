import SwiftUI

/// 与 Harmony 端 DesignTokens 对齐的尺寸与排版比例（单位 pt）。
enum DesignTokens {
    // 圆角
    static let radiusXs: CGFloat = 4
    static let radiusSm: CGFloat = 8
    static let radiusMd: CGFloat = 12
    static let radiusLg: CGFloat = 16
    static let radiusXl: CGFloat = 28
    static let radiusPill: CGFloat = 999
    static let cardRadius: CGFloat = 16
    static let dialogRadius: CGFloat = 28
    static let inputRadius: CGFloat = 12

    // 布局
    static let pagePaddingCompact: CGFloat = 16
    static let pagePaddingWide: CGFloat = 32
    static let sideInset: CGFloat = 24
    static let contentPadding: CGFloat = 20
    static let cardSpacing: CGFloat = 10
    static let cardPadding: CGFloat = 16
    static let fabSize: CGFloat = 56
    static let fabBottomInset: CGFloat = 112
    static let projectCardMinWidth: CGFloat = 180
    static let wideRailWidth: CGFloat = 240
    static let wideTopBarHeight: CGFloat = 64
    static let wideSidebarWidth: CGFloat = 240
    static let wideToolPanelWidth: CGFloat = 240
    static let wideToolRailWidth: CGFloat = 56
    static let wideCoverMinWidth: CGFloat = 140
    static let compactDialogMaxWidth: CGFloat = 420
    static let floatingBarHeight: CGFloat = 56
    static let floatingBarBottomMargin: CGFloat = 28

    // 字号
    static let cardTitle: CGFloat = 17
    static let supporting: CGFloat = 13
    static let pageTitleCompact: CGFloat = 28
    static let pageTitleWide: CGFloat = 34
    static let sectionTitle: CGFloat = 18
}

extension ThemePalette {
    /// 当前色板下卡片容器的填充色。
    var cardFill: Color { surfaceContainerLow }
    var elevatedFill: Color { surfaceContainerHigh }
}
