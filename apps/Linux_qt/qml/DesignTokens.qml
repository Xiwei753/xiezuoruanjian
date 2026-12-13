import QtQuick

QtObject {
    id: dt

    // Issue #736 评论 5777408243 问题2 / 5778543593 修改2: themeApplied 信号。
    // applyThemeState() 完成 resolvedTheme 整体替换后发出，携带这份已发布的最终 token snapshot。
    // 外部（main.qml 诊断）监听此信号而非原始 themeStateJson 变化。
    // Issue #736 评论 5778543593 修改2: 信号带 snapshot 参数，让 onThemeApplied(snapshot)
    // 直接用这份已发布的快照记录诊断，不经过第二轮 QML binding（Qt 不保证 binding 求值顺序，
    // 诊断可能读到上一份值）。
    signal themeApplied(var snapshot)

    // Issue #724 评论 5751573705 问题3: DesignTokens 真正原子替换。
    //
    // 旧实现让每个颜色属性独立 binding 到 themeControllerRef.*_hex，
    // applyThemeState() 逐个写 property，导致同一帧内 isDark 已切到 dark 但 scheme
    // 还是上一套浅色值的混合中间态仍可能出现。
    //
    // 新实现：
    // - `resolvedTheme` 是完整的 theme 对象，所有派生 token 只读此对象。
    // - applyThemeState() 一次性构建新 theme 对象并整体替换 resolvedTheme，
    //   QML 引擎在下一帧统一更新所有绑定，不在帧内暴露混合中间态。
    // - 派生色（success/warning/info 等）继续从 resolvedTheme 派生。
    // - 组合色（bg/border/card 等）继续从 resolvedTheme 派生。

    /// theme_state_json 字符串（来自 Rust 侧）。
    property string themeStateJson: ""

    property var themeControllerRef: null

    /// 完整的 resolved theme 对象。所有派生 token 只读此属性。
    /// 结构：{ is_dark: bool, scheme: { primary, on_primary, ... } | null }
    /// scheme 为 null 时用 isDark 派生固定 fallback。
    property var resolvedTheme: ({
        is_dark: true,
        scheme: null,
        primary: "#92CCFF",
        on_primary: "#003351",
        primary_container: "#004B73",
        on_primary_container: "#CCE5FF",
        secondary: "#B8C8DA",
        on_secondary: "#233240",
        secondary_container: "#394857",
        on_secondary_container: "#D4E4F6",
        tertiary: "#D7BFFF",
        on_tertiary: "#3E2A5C",
        tertiary_container: "#554074",
        on_tertiary_container: "#F1DAFF",
        background: "#1A1C1E",
        on_background: "#E2E3E7",
        surface: "#1A1C1E",
        on_surface: "#E2E3E7",
        surface_variant: "#42474E",
        on_surface_variant: "#C1C6CF",
        surface_tint: "#92CCFF",
        surface_dim: "#121418",
        surface_bright: "#38393F",
        surface_container_lowest: "#0F1113",
        surface_container_low: "#1F2225",
        surface_container: "#23272A",
        surface_container_high: "#2D3135",
        surface_container_highest: "#383C40",
        inverse_surface: "#E2E2E5",
        inverse_on_surface: "#2F3033",
        inverse_primary: "#006497",
        error: "#FFB4AB",
        on_error: "#690005",
        error_container: "#93000A",
        on_error_container: "#FFDAD6",
        outline: "#8C9198",
        outline_variant: "#42474E",
        scrim: "#000000",
        // Issue #736 评论 5777408243 问题2: 初始 fallback 也带语义色字段，
        // 与 applyThemeState 构造的 next 结构一致。
        text_primary: "#E2E3E7",
        text_secondary: "#C1C6CF",
        editor_text: "#E2E3E7",
        editor_background: "#1F2225",
    })

    /// 从 theme_state_json 一次性构建 resolved theme 对象。
    /// 不再逐个写 property——整体替换 resolvedTheme 后 QML 统一更新所有绑定。
    function applyThemeState(jsonStr) {
        if (!jsonStr || jsonStr.length === 0) {
            // 空状态：保持 fallback（初始深色值）
            return
        }
        var parsed
        try {
            parsed = JSON.parse(jsonStr)
        } catch (e) {
            // 解析失败：保持上一份状态，不暴露部分更新中间态
            return
        }
        if (!parsed || typeof parsed !== "object") {
            return
        }
        var dark = !!parsed.is_dark
        // Issue #727 评论 5755858583 问题3: Rust 侧总是生成 colors（即使 scheme
        // 为 None 也根据 is_dark 生成 fallback colors），QML 侧直接读取不再 fallback。
        var colors = (parsed.colors && typeof parsed.colors === "object") ? parsed.colors : null

        // colors 为 null 是防御性情况（不应该发生），保持当前 resolvedTheme 不变
        if (!colors) {
            resolvedTheme = Object.assign({}, resolvedTheme, { is_dark: dark })
            return
        }

        // Issue #727 评论 5760020833 问题3: 去掉 QML 侧 colors.xxx || prev.xxx 静默 fallback。
        // Rust 侧已保证 colors 包含所有字段的最终值，直接读取即可。
        // 字段缺失/非法（undefined 或非 string）由 qcolor() 报成洋红，
        // 不再悄悄继承上一套主题颜色。
        //
        // Issue #736 评论 5777408243 问题2: 一次构造完整的"最终 QML token 快照"再整体替换。
        // 在 next 里直接确定基础色 + 语义色（text_primary/text_secondary/editor_text/editor_background），
        // 公开属性只读这一个 next，不再一级套一级计算（不再 textPrimary: onSurface → onSurface: qcolor(...)）。
        var next = {
            is_dark: dark,
            colors: colors,
            primary: colors.primary,
            on_primary: colors.on_primary,
            primary_container: colors.primary_container,
            on_primary_container: colors.on_primary_container,
            secondary: colors.secondary,
            on_secondary: colors.on_secondary,
            secondary_container: colors.secondary_container,
            on_secondary_container: colors.on_secondary_container,
            tertiary: colors.tertiary,
            on_tertiary: colors.on_tertiary,
            tertiary_container: colors.tertiary_container,
            on_tertiary_container: colors.on_tertiary_container,
            background: colors.background,
            on_background: colors.on_background,
            surface: colors.surface,
            on_surface: colors.on_surface,
            surface_variant: colors.surface_variant,
            on_surface_variant: colors.on_surface_variant,
            surface_tint: colors.surface_tint,
            surface_dim: colors.surface_dim,
            surface_bright: colors.surface_bright,
            surface_container_lowest: colors.surface_container_lowest,
            surface_container_low: colors.surface_container_low,
            surface_container: colors.surface_container,
            surface_container_high: colors.surface_container_high,
            surface_container_highest: colors.surface_container_highest,
            inverse_surface: colors.inverse_surface,
            inverse_on_surface: colors.inverse_on_surface,
            inverse_primary: colors.inverse_primary,
            error: colors.error,
            on_error: colors.on_error,
            error_container: colors.error_container,
            on_error_container: colors.on_error_container,
            outline: colors.outline,
            outline_variant: colors.outline_variant,
            scrim: colors.scrim,
            // Issue #736 评论 5777408243 问题2: 语义色在构造 next 时一次确定，
            // 不再让属性链 textPrimary → onSurface → qcolor(resolvedTheme.on_surface) 多层派生。
            text_primary: colors.on_surface,
            text_secondary: colors.on_surface_variant,
            editor_text: colors.on_surface,
            editor_background: colors.surface_container_low,
        }
        resolvedTheme = next
        // Issue #736 评论 5777408243 问题2: resolvedTheme 替换后发 themeApplied 信号，
        // 让外部（main.qml 诊断）监听这份已发布的最终 token snapshot，不再监听原始 JSON 变化。
        // Issue #736 评论 5778543593 修改2: 信号携带 next 快照，onThemeApplied(snapshot)
        // 直接用 snapshot 记录诊断，不经过第二轮 QML binding。
        themeApplied(next)
    }

    // Issue #724 评论 5751573705 问题3: 所有派生 token 只读 resolvedTheme，
    // 不再独立 binding 到 themeControllerRef.*_hex。
    // applyThemeState() 整体替换 resolvedTheme 后 QML 统一更新。
    // Issue #727 评论 5757225958 问题4: 唯一颜色边界 qcolor(value)。
    // 所有最终颜色都经此函数转换，异常值用明显错误色（magenta #FF00FF），
    // 不悄悄回退上一份颜色。Rust 侧 #DFE3E7 到 QML 仍是 #DFE3E7 而非 #000000。
    function qcolor(value) {
        if (typeof value !== "string" || value.length === 0) {
            // magenta 表示异常值
            return Qt.rgba(1.0, 0.0, 1.0, 1.0)
        }
        // Qt.color 非法颜色返回 null（不抛异常），用 null 检查 fallback 到洋红。
        const c = Qt.color(value)
        return c === null ? Qt.rgba(1.0, 0.0, 1.0, 1.0) : c
    }

    property bool isDark: resolvedTheme.is_dark
    property color primary: qcolor(resolvedTheme.primary)
    property color onPrimary: qcolor(resolvedTheme.on_primary)
    property color primaryContainer: qcolor(resolvedTheme.primary_container)
    property color secondary: qcolor(resolvedTheme.secondary)
    property color tertiary: qcolor(resolvedTheme.tertiary)
    property color background: qcolor(resolvedTheme.background)
    property color surface: qcolor(resolvedTheme.surface)
    property color onSurface: qcolor(resolvedTheme.on_surface)
    property color onSurfaceVariant: qcolor(resolvedTheme.on_surface_variant)
    property color surfaceContainerLow: qcolor(resolvedTheme.surface_container_low)
    property color surfaceContainer: qcolor(resolvedTheme.surface_container)
    property color inverseSurface: qcolor(resolvedTheme.inverse_surface)
    property color error: qcolor(resolvedTheme.error)
    property color onError: qcolor(resolvedTheme.on_error)
    property color errorContainer: qcolor(resolvedTheme.error_container)
    property color outline: qcolor(resolvedTheme.outline)
    property color scrim: qcolor(resolvedTheme.scrim)
    // 弹窗遮罩的唯一来源：32% 黑。页面 Popup.Overlay.modal 与全屏搜索背景
    // 统一读这里；透明度只维护这一处，避免各文件各写一份 Qt.rgba() 后漂移。
    property color scrimOverlay: Qt.rgba(scrim.r, scrim.g, scrim.b, 0.32)

    // 派生色：没有直接对应的 scheme 字段，继续用 isDark 派生
    property color success: isDark ? Qt.rgba(0.561, 0.839, 0.639, 1) : Qt.rgba(0.122, 0.478, 0.271, 1)
    property color warning: isDark ? Qt.rgba(0.957, 0.773, 0.416, 1) : Qt.rgba(0.478, 0.345, 0.000, 1)
    property color info: primary

    // 组合色：基于绑定后的基础色计算
    property color bg: background
    property color border: isDark ? Qt.rgba(outline.r, outline.g, outline.b, 0.42) : Qt.rgba(outline.r, outline.g, outline.b, 0.34)
    property color sidebar: surfaceContainer
    property color card: surfaceContainerLow
    property color selected: primaryContainer
    // Issue #736 评论 5777408243 问题2: textPrimary/textSecondary/editorText/editorBackground
    // 直接读 resolvedTheme 里的语义色字段，不再 textPrimary: onSurface → onSurface: qcolor(...) 多层派生。
    property color textPrimary: qcolor(resolvedTheme.text_primary)
    property color textSecondary: qcolor(resolvedTheme.text_secondary)
    property color textMuted: outline
    property color defaultAccentHover: isDark ? Qt.lighter(primary, 1.08) : Qt.darker(primary, 1.08)
    property color accent: primary
    property color accentSoft: primaryContainer
    property color accentHover: defaultAccentHover
    property color danger: error
    property color dangerContainer: errorContainer

    property color editorBackground: qcolor(resolvedTheme.editor_background)
    property color editorText: qcolor(resolvedTheme.editor_text)

    // 原始 hex 字符串，给 Rust/Q_PROPERTY 字符串消费者直接用；值直接取
    // resolvedTheme 的最终 token，不再经 color → toString 绕一圈。
    property string editorTextHex: resolvedTheme.editor_text
    property string primaryHex: resolvedTheme.primary
    property string selectedTextHex: resolvedTheme.on_primary_container

    property int radiusXs: 4
    property int radiusSm: 8
    property int radiusXl: 28

    property int dialogRadius: radiusXl

    property int sp12: 12
    property int sp16: 16
    property int sp20: 20

    property int maxContentWidth: 1240
    property int gridGap: 16

    // ── 逻辑像素字号（pixelSize，设备相关）──
    // 保留供非字体逻辑像素用途；字体应优先使用下面的 *Pt pointSize token。
    property int display: 28
    property int title: 24
    property int subtitle: 18
    property int body: 14
    property int label: 13
    property int caption: 12

    property real bodyPt: 10.5        // 14px → 10.5pt
    property real labelPt: 10         // 13px → 9.75pt ≈ 10pt
    property real fontSmPt: 9         // 12px → 9pt
    property real fontLgPt: 12        // 16px → 12pt

    // Issue #724 评论 5751573705 问题3: themeStateJson 变化时一次性解析并整体替换 resolvedTheme。
    // 这是唯一的颜色更新入口，不再有独立 binding 到 themeControllerRef.*_hex。
    onThemeStateJsonChanged: applyThemeState(themeStateJson)

    // Issue #724 评论 5751573705 问题3: themeControllerRef 设置时也触发一次解析，
    // 覆盖 main.qml 中 themeControllerRef 先于 themeStateJson 绑定的初始化顺序。
    onThemeControllerRefChanged: applyThemeState(themeStateJson)

    // Issue #724 评论 5751573705 问题3: Component.onCompleted 时应用一次当前状态，
    // 确保初始颜色来自 theme_state_json 而非硬编码 fallback。
    Component.onCompleted: applyThemeState(themeStateJson)
}
