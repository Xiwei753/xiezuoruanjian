//! # 构建脚本（Linux_qt UI 层 - Build）
//!
//! Cargo 构建脚本，负责：
//! 1. 声明 QML 文件依赖（rerun-if-changed）
//! 2. 明确探测并配置 Qt6 头文件包含路径
//! 3. 装配 `cpp!`/CXX-Qt 生成、翻译编译与着色器入包校验
//!
//! ## 使用场景
//! - `cargo build` 时自动执行
//! - QML 文件修改后触发重新编译
//!
//! ## 模块划分
//! 探测与校验步骤在 [build_support](build_support/mod.rs)：Qt 版本/路径探测、
//! `lrelease` 翻译编译、KF6 ColorScheme 头文件、`qsb` 着色器校验和构建身份
//! 注入。本文件只保留构建流程本身（`cpp_build`/`CxxQtBuilder` 装配与 rerun 清单）。

#![allow(clippy::excessive_nesting, clippy::too_many_lines)]
use std::fs;
use std::path::{Path, PathBuf};

mod build_support;

use build_support::build_env::inject_build_env_vars;
use build_support::kf6::configure_kf6_colorscheme;
use build_support::qt_probe::{format_paths, select_qt6_build_info};
use build_support::shaders::emit_qsb_validation;
use build_support::translations::compile_translations;

const CPP_STANDARD_FLAG: &str = "-std=c++17";

/// Recursively collect all files with the given extension under `dir`.
fn walkdir(dir: &str, ext: &str) -> Result<Vec<String>, std::io::Error> {
    let mut result = Vec::new();
    fn visit(path: &Path, ext: &str, result: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                visit(&path, ext, result)?;
            } else if path.extension().is_some_and(|e| e == ext) {
                result.push(path.to_string_lossy().into_owned());
            }
        }
        Ok(())
    }
    visit(Path::new(dir), ext, &mut result)?;
    Ok(result)
}

fn configure_cpp_standard(config: &mut cpp_build::Config) {
    config.flag(CPP_STANDARD_FLAG);
}

/// Find qmetaobject's public-to-its-cpp!-macros shim header for the C++ signal
/// descriptors used by the editor's frame-submission bridge.
fn qmetaobject_include_dir() -> PathBuf {
    const QMETAOBJECT_DIR: &str = "qmetaobject-0.2.10";
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    for ancestor in manifest_dir.ancestors() {
        for candidate in [
            ancestor.join("vendor").join(QMETAOBJECT_DIR),
            ancestor.join("vendor").join("qmetaobject"),
        ] {
            if candidate.join("qmetaobject_rust.hpp").is_file() {
                return candidate;
            }
        }
    }

    let mut cargo_homes = Vec::new();
    if let Some(cargo_home) = std::env::var_os("CARGO_HOME") {
        cargo_homes.push(PathBuf::from(cargo_home));
    }
    if let Some(home) = std::env::var_os("HOME") {
        cargo_homes.push(PathBuf::from(home).join(".cargo"));
    }
    for cargo_home in cargo_homes {
        let registry_src = cargo_home.join("registry").join("src");
        let Ok(registries) = fs::read_dir(registry_src) else {
            continue;
        };
        for registry in registries.flatten() {
            let candidate = registry.path().join(QMETAOBJECT_DIR);
            if candidate.join("qmetaobject_rust.hpp").is_file() {
                return candidate;
            }
        }
    }

    panic!(
        "qmetaobject 0.2.10 source header qmetaobject_rust.hpp was not found; \
         install the locked crate in CARGO_HOME or provide it under vendor/"
    );
}

fn main() {
    let qt_info = select_qt6_build_info();

    // Issue #1072：CXX-Qt 生成 QObject 的 C++ 侧（逐域迁移）。每迁移一个域就把
    // 它的源文件加进 files()；尚未迁移的域继续走 qmetaobject，两套绑定可以同时
    // 存在于同一个二进制里。CxxQtBuilder 自动处理 Qt 头文件/链接与 moc。
    // Issue #1072 评论 D11：文件清单只维护在 cxxqt_bridge_files.txt 一份。
    let bridge_files: Vec<String> = include_str!("cxxqt_bridge_files.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| format!("src/{line}"))
        .collect();
    println!("cargo:rerun-if-changed=cxxqt_bridge_files.txt");
    cxx_qt_build::CxxQtBuilder::new()
        .files(&bridge_files)
        .build();

    // Compile .ts → .qm translation files
    let _qm_files = compile_translations();

    // Pages
    println!("cargo:rerun-if-changed=qml/main.qml");
    println!("cargo:rerun-if-changed=qml/SettingsDialog.qml");
    println!("cargo:rerun-if-changed=qml/KdeSettingsPage.qml");
    println!("cargo:rerun-if-changed=qml/ActionRegistryPage.qml");
    println!("cargo:rerun-if-changed=qml/SyncPage.qml");
    println!("cargo:rerun-if-changed=qml/AppController.qml");
    println!("cargo:rerun-if-changed=qml/ProjectController.qml");
    println!("cargo:rerun-if-changed=qml/StarMapController.qml");
    println!("cargo:rerun-if-changed=qml/ProjectHomePage.qml");
    println!("cargo:rerun-if-changed=qml/StatsPreviewPage.qml");
    println!("cargo:rerun-if-changed=qml/StatsSourcePanel.qml");
    println!("cargo:rerun-if-changed=qml/SelectionStyle.qml");
    println!("cargo:rerun-if-changed=qml/RoundedTextSelection.qml");
    println!("cargo:rerun-if-changed=qml/MotionDisclosure.qml");
    println!("cargo:rerun-if-changed=qml/StarMapPage.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspace.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceNavigationPane.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceToolDrawer.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceLibraryPanels.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceLibraryController.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceTreeController.qml");
    println!("cargo:rerun-if-changed=qml/StarMapWorkspaceDialogs.qml");
    println!("cargo:rerun-if-changed=qml/StarMapBacklinkOverlay.qml");
    println!("cargo:rerun-if-changed=qml/ReferenceOverlay.qml");
    // Issue #822: 递归内容容器，替代已删除的 StarMapScene.qml
    println!("cargo:rerun-if-changed=qml/StarMapSceneContent.qml");
    println!("cargo:rerun-if-changed=qml/StarMapCanvas.qml");
    // Issue #929: 独立画布的活动场景
    println!("cargo:rerun-if-changed=qml/StarMapActiveScene.qml");
    println!("cargo:rerun-if-changed=qml/StarMapActiveScenePreview.js");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneGeometry.js");
    println!("cargo:rerun-if-changed=qml/StarMapActiveScenePaths.js");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneReferences.js");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneInteraction.js");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneEdgeLayers.qml");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneEdgeLabel.qml");
    println!("cargo:rerun-if-changed=qml/StarMapActiveSceneNodeText.qml");
    // Issue #949: 星图穿越过渡的演出状态（唯一时间线）
    println!("cargo:rerun-if-changed=qml/StarMapViewportMotion.qml");
    // Issue #832: 星图唯一原始输入路由
    println!("cargo:rerun-if-changed=qml/StarMapInputRouter.qml");
    println!("cargo:rerun-if-changed=qml/StarMapGraphController.qml");
    // Issue #984: 普通节点卡片统一度量函数
    println!("cargo:rerun-if-changed=qml/StarMapNodeMetrics.js");
    // Issue #984: 平台文本排版测量组件
    println!("cargo:rerun-if-changed=qml/StarMapNodeMeasurer.qml");
    // Issue #798: 星图鼠标交互状态机
    println!("cargo:rerun-if-changed=qml/StarMapInteractionController.qml");
    // Issue #796 评论 5886483653: 子星图 Embed 组件
    println!("cargo:rerun-if-changed=qml/StarMapEmbed.qml");
    // Issue #822 评论 5972557963: 跨层连线的宿主规划（纯路径算法）
    println!("cargo:rerun-if-changed=qml/StarMapPathPlanner.js");
    // 拆分出的星图 JS 模块与界面组件
    println!("cargo:rerun-if-changed=qml/StarMapGraphModel.js");
    println!("cargo:rerun-if-changed=qml/StarMapGraphCommands.js");
    println!("cargo:rerun-if-changed=qml/StarMapGraphEdgePreview.js");
    println!("cargo:rerun-if-changed=qml/StarMapCanvasMenus.qml");
    println!("cargo:rerun-if-changed=qml/StarMapCanvasDialogs.qml");
    println!("cargo:rerun-if-changed=qml/WritingWorkspace.qml");
    println!("cargo:rerun-if-changed=qml/WritingStatusController.qml");
    println!("cargo:rerun-if-changed=qml/WritingDraftRestoreController.qml");
    println!("cargo:rerun-if-changed=qml/WritingChapterSession.js");
    println!("cargo:rerun-if-changed=qml/WritingEmptySaveDialog.qml");
    println!("cargo:rerun-if-changed=qml/WritingLeftPaneHandle.qml");
    println!("cargo:rerun-if-changed=qml/WritingToolRailRestoreButton.qml");
    println!("cargo:rerun-if-changed=qml/WritingWorkspaceShortcuts.qml");
    println!("cargo:rerun-if-changed=qml/ChapterFindBar.qml");
    println!("cargo:rerun-if-changed=qml/WritingTreeController.qml");
    // Issue #833 复核3：章节导航内容组件，与 WritingWorkspace 同批重编译。
    println!("cargo:rerun-if-changed=qml/WritingChapterNavigation.qml");
    println!("cargo:rerun-if-changed=qml/EditorController.qml");
    println!("cargo:rerun-if-changed=qml/EditorCorrectionController.qml");
    println!("cargo:rerun-if-changed=qml/EditorSaveController.qml");
    println!("cargo:rerun-if-changed=qml/SyncUiController.qml");
    println!("cargo:rerun-if-changed=qml/SearchNavigationController.qml");
    println!("cargo:rerun-if-changed=qml/ProjectInputDialog.qml");
    println!("cargo:rerun-if-changed=qml/SyncFeedbackBanner.qml");
    println!("cargo:rerun-if-changed=qml/WindowCloseController.qml");
    // Issue #977：全窗口桌面顶栏，与 main.qml 同批重编译；旧工作台外壳组件已删除。
    println!("cargo:rerun-if-changed=qml/DesktopTopBar.qml");
    println!("cargo:rerun-if-changed=qml/WritingFormatGroup.qml");
    println!("cargo:rerun-if-changed=qml/WritingToolRail.qml");
    println!("cargo:rerun-if-changed=qml/PaneFoldButton.qml");
    // Issue #829：底部状态栏 + 左树分组头
    println!("cargo:rerun-if-changed=qml/WritingStatusBar.qml");
    println!("cargo:rerun-if-changed=qml/WritingTreeGroupHeader.qml");
    // Issue #790 评论 5875963057: 全局顶栏公共入口组件
    println!("cargo:rerun-if-changed=qml/GlobalTopActions.qml");
    println!("cargo:rerun-if-changed=qml/GlobalSearchOverlay.qml");
    println!("cargo:rerun-if-changed=qml/EditorContextMenu.qml");
    println!("cargo:rerun-if-changed=qml/ChapterLinksDialog.qml");
    println!("cargo:rerun-if-changed=qml/TagsPanel.qml");
    println!("cargo:rerun-if-changed=qml/AnnotationLinkPicker.qml");
    println!("cargo:rerun-if-changed=qml/StarMapToolRail.qml");
    println!("cargo:rerun-if-changed=qml/StarMapToolDrawer.qml");
    // Issue #904：编辑区视口层组件，WritingWorkspace 直接实例化，纳入重编译列表。
    println!("cargo:rerun-if-changed=qml/EditorViewport.qml");
    println!("cargo:rerun-if-changed=qml/RightDrawer.qml");
    println!("cargo:rerun-if-changed=qml/AgentCliPicker.qml");
    println!("cargo:rerun-if-changed=qml/AiToolPanel.qml");
    println!("cargo:rerun-if-changed=qml/AiConversationView.qml");
    // Issue #1030：原生星图 QSG 着色器随 qrc 打包，任一 qsb 变化都重新生成资源。
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_edge.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_edge.frag.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_object.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_object.frag.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_grid.vert.qsb");
    println!("cargo:rerun-if-changed=src/native/shaders/starmap_grid.frag.qsb");
    println!("cargo:rerun-if-env-changed=QSB");
    emit_qsb_validation();
    println!("cargo:rerun-if-changed=qml/DesktopLayoutState.qml");
    println!("cargo:rerun-if-changed=qml/StarMapNavigationTree.qml");
    println!("cargo:rerun-if-changed=qml/StarMapTreeRow.qml");
    println!("cargo:rerun-if-changed=qml/StarMapLibraryPanel.qml");
    println!("cargo:rerun-if-changed=qml/CorrectionPanel.qml");
    // Issue #757 评论 5818193510 第 5 点：同步冲突解决面板。
    println!("cargo:rerun-if-changed=qml/SyncConflictPanel.qml");
    println!("cargo:rerun-if-changed=qml/HubPageFrame.qml");
    println!("cargo:rerun-if-changed=qml/HubPageHeader.qml");
    println!("cargo:rerun-if-changed=qml/HubContentGrid.qml");
    println!("cargo:rerun-if-changed=qml/CardCollectionPage.qml");
    // Issue #827：作品卡与「+」卡都是作品网格成员，一起纳入重编译列表。
    println!("cargo:rerun-if-changed=qml/ProjectCard.qml");
    println!("cargo:rerun-if-changed=qml/ProjectHomePage.qml");
    println!("cargo:rerun-if-changed=qml/StatCard.qml");
    // Issue #946：统计页 Explorer 主体组件，与 StatsPreviewPage 同批重编译。
    println!("cargo:rerun-if-changed=qml/StatsPeriodCard.qml");
    println!("cargo:rerun-if-changed=qml/StatsRecordPanel.qml");
    // Issue #976：展开区的时间范围热力图（折线趋势组件已移除）。
    println!("cargo:rerun-if-changed=qml/StatsCalendarHeatmap.qml");
    println!("cargo:rerun-if-changed=qml/DashboardGrid.qml");
    println!("cargo:rerun-if-changed=qml/DashboardSection.qml");
    // Components
    // Issue #965：稳定界面的轻量交互动效组件。
    println!("cargo:rerun-if-changed=qml/MotionTokens.qml");
    println!("cargo:rerun-if-changed=qml/MotionToolButton.qml");
    println!("cargo:rerun-if-changed=qml/MotionDialog.qml");
    println!("cargo:rerun-if-changed=qml/MotionMenu.qml");
    println!("cargo:rerun-if-changed=qml/MotionPopup.qml");
    println!("cargo:rerun-if-changed=qml/SectionHeader.qml");
    println!("cargo:rerun-if-changed=qml/DesktopWheelScrollHandler.qml");
    println!("cargo:rerun-if-changed=qml/StatusPill.qml");
    println!("cargo:rerun-if-changed=qml");
    println!("cargo:rerun-if-changed=qml/fonts");
    if let Ok(entries) = fs::read_dir("qml") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "qml") {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
    println!("cargo:rerun-if-changed=resources/icons/sujian.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-search.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-settings.svg");
    println!("cargo:rerun-if-changed=resources/icons/top-sync.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-add.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-close.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-chevron-left.svg");
    println!("cargo:rerun-if-changed=resources/icons/starmap-chevron-right.svg");
    // i18n translation files
    if let Ok(entries) = fs::read_dir("i18n") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|ext| ext == "ts" || ext == "qm")
            {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }

    // Recursively scan src/**/*.rs for files containing cpp! macros.
    // rust-cpp's build.rs must re-scan these files whenever they change,
    // otherwise the cpp! metadata becomes stale and causes
    // "This cpp! macro is not found in the library's rust-cpp metadata" errors.
    if let Ok(entries) = walkdir("src", "rs") {
        for path in &entries {
            if let Ok(content) = fs::read_to_string(path) {
                if content.contains("cpp!") {
                    println!("cargo:rerun-if-changed={}", path);
                }
            }
        }
    }

    let mut config = cpp_build::Config::new();
    configure_cpp_standard(&mut config);
    // Issue #1072 E14：真实 QQmlEngine 的换行守卫测试需要 QML 头文件。
    // cpp! 的「原样包含」块会被拼进 `namespace rustcpp` 内部，包含后的 Qt
    // 类型会被限定成 rustcpp::QQmlEngine；用编译器 -include 才能落在所有
    // 声明之前的文件作用域。
    for header in [
        "QByteArray",
        "QMessageLogContext",
        "QQmlComponent",
        "QQmlContext",
        "QQmlEngine",
        "QQmlError",
        "QStringList",
        "QUrl",
    ] {
        config.flag("-include");
        config.flag(header);
    }
    println!("cargo:rerun-if-env-changed=CARGO_HOME");
    let qmetaobject_dir = qmetaobject_include_dir();
    println!(
        "cargo:rerun-if-changed={}",
        qmetaobject_dir.join("qmetaobject_rust.hpp").display()
    );
    config.include(qmetaobject_dir);
    config.include("src/sujian_editor_item");
    config.include("src/editor/scene_graph");
    println!("cargo:rerun-if-changed=src/sujian_editor_item/handwriting_software.hpp");
    println!("cargo:rerun-if-changed=src/editor/scene_graph/initialized_image_node.hpp");
    qt_info.apply_to(&mut config);
    // Issue #912: KDE 应用配色方案切换桥需要 KF6 ColorScheme 头文件与链接。
    configure_kf6_colorscheme(&mut config);
    println!(
        "cargo:warning=Linux Qt binding selected Qt {} via {}",
        qt_info.version, qt_info.source
    );
    println!("cargo:warning=Linux Qt C++ standard: {CPP_STANDARD_FLAG}");
    println!(
        "cargo:warning=Linux Qt include path: {}",
        format_paths(&qt_info.include_paths)
    );
    println!(
        "cargo:warning=Linux Qt library path: {}",
        format_paths(&qt_info.library_paths)
    );
    // Verify that zh_CN.qm was generated
    let zh_cn_qm = Path::new("i18n/zh_CN.qm");
    if !zh_cn_qm.exists() {
        panic!(
            "i18n/zh_CN.qm not found after build. Ensure lrelease successfully compiled the translation files."
        );
    }

    // ===== 注入编译时环境变量（诊断 manifest 身份信息） =====
    inject_build_env_vars();

    // Issue #707 评论 5723616999: bin+lib 模式 — 只 build lib.rs。
    // lib.rs 声明所有 pub mod（backend/editor/app_main_cpp/...），包含
    // main.rs 的所有 cpp! 块（移到 app_main_cpp 模块）。main.rs 不再有
    // cpp! 宏，只调用 lib 的 pub 函数。这样 cpp_build 只需扫描 lib.rs 一次，
    // 覆盖所有 cpp! 宏，避免两次 build 的 clean_artifacts() 冲突。
    config.build("src/lib.rs");
}
