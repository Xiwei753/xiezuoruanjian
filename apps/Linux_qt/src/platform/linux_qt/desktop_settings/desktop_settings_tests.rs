use super::*;

#[test]
fn default_desktop_settings_are_sane() {
    let d = DesktopSettings::default();
    assert_eq!(d.window_width, 1100.0);
    assert_eq!(d.window_height, 768.0);
    assert_eq!(d.desktop_sidebar_width, 240.0);
    assert_eq!(d.desktop_tool_pane_width, 240.0);
    assert_eq!(d.desktop_editor_width, 0.0);
}

#[test]
fn first_writing_pane_override_preserves_right_collapse_default() {
    for part in ["left", "topBar"] {
        let mut layout = DesktopSettings::default();
        layout.set_page_part_collapsed("writing", part, true);
        let saved = serde_json::to_string(&layout).unwrap();
        let reloaded: DesktopSettings = serde_json::from_str(&saved).unwrap();
        let page = &reloaded.page_collapsed["writing"];
        assert!(
            page.right,
            "unmodified writing tools stay folded after reload"
        );
        assert_eq!(page.left, part == "left");
        assert_eq!(page.top_bar, part == "topBar");
    }
}

#[test]
fn page_pane_override_keeps_non_writing_defaults_and_existing_choices() {
    let mut layout = DesktopSettings::default();
    layout.set_page_part_collapsed("starmap.workspace", "left", true);
    assert!(!layout.page_collapsed["starmap.workspace"].right);

    layout = serde_json::from_str(r#"{"pageCollapsed":{"writing":{"right":false}}}"#).unwrap();
    layout.set_page_part_collapsed("writing", "topBar", true);
    assert!(!layout.page_collapsed["writing"].right);
    assert!(layout.page_collapsed["writing"].top_bar);
}

#[test]
fn desktop_settings_roundtrip_camel_case() {
    let d = DesktopSettings {
        window_width: 1280.0,
        window_height: 800.0,
        desktop_sidebar_width: 320.0,
        desktop_tool_pane_width: 360.0,
        desktop_editor_width: 640.0,
        ..DesktopSettings::default()
    };
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.contains("\"windowWidth\""));
    assert!(json.contains("\"desktopSidebarWidth\""));
    assert!(json.contains("\"desktopToolPaneWidth\""));
    let back: DesktopSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, d);
}

#[test]
fn missing_layout_version_is_zero_for_one_time_migration() {
    let old: DesktopSettings =
        serde_json::from_str(r#"{"windowWidth":1280.0,"windowHeight":800.0}"#).unwrap();
    assert_eq!(old.layout_version, 0);
    assert_eq!(old.window_width, 1280.0);
    assert_eq!(old.desktop_sidebar_width, 240.0);
}

#[test]
fn legacy_camel_case_keys_migrate() {
    let legacy = serde_json::json!({
        "windowWidth": 1280.0,
        "windowHeight": 800.0,
        "desktopSidebarWidth": 320.0,
        "desktopEditorWidth": 640.0,
    });
    assert_eq!(
        desktop_settings_from_legacy(&legacy),
        DesktopSettings {
            layout_version: 0,
            window_width: 1280.0,
            window_height: 800.0,
            desktop_sidebar_width: 320.0,
            desktop_tool_pane_width: 240.0,
            desktop_editor_width: 640.0,
            ..DesktopSettings::default()
        }
    );
}

#[test]
fn legacy_old_alias_keys_migrate() {
    let legacy = serde_json::json!({
        "linux_qt_sidebar_width": 300.0,
        "linux_qt_editor_width": 520.0,
    });
    let migrated = desktop_settings_from_legacy(&legacy);
    assert_eq!(migrated.desktop_sidebar_width, 300.0);
    assert_eq!(migrated.desktop_editor_width, 520.0);
    // 窗口尺寸缺失时回退默认值。
    assert_eq!(
        migrated.window_width,
        DesktopSettings::default().window_width
    );
    assert_eq!(
        migrated.window_height,
        DesktopSettings::default().window_height
    );
}

#[test]
fn legacy_snake_case_keys_migrate() {
    let legacy = serde_json::json!({
        "window_width": 1440.0,
        "window_height": 900.0,
        "desktop_sidebar_width": 260.0,
        "desktop_editor_width": 700.0,
    });
    assert_eq!(
        desktop_settings_from_legacy(&legacy),
        DesktopSettings {
            layout_version: 0,
            window_width: 1440.0,
            window_height: 900.0,
            desktop_sidebar_width: 260.0,
            desktop_tool_pane_width: 240.0,
            desktop_editor_width: 700.0,
            ..DesktopSettings::default()
        }
    );
}

#[test]
fn legacy_tool_pane_width_migrates() {
    let legacy = serde_json::json!({
        "desktopToolPaneWidth": 300.0,
        "linux_qt_tool_pane_width": 200.0,
    });
    assert_eq!(
        desktop_settings_from_legacy(&legacy).desktop_tool_pane_width,
        300.0
    );
    let snake = serde_json::json!({ "desktop_tool_pane_width": 280.0 });
    assert_eq!(
        desktop_settings_from_legacy(&snake).desktop_tool_pane_width,
        280.0
    );
    // 缺失时回退默认值。
    assert_eq!(
        desktop_settings_from_legacy(&serde_json::json!({})).desktop_tool_pane_width,
        DesktopSettings::default().desktop_tool_pane_width
    );
}

#[test]
fn legacy_camel_case_takes_precedence_over_aliases() {
    let legacy = serde_json::json!({
        "desktopSidebarWidth": 320.0,
        "linux_qt_sidebar_width": 200.0,
    });
    assert_eq!(
        desktop_settings_from_legacy(&legacy).desktop_sidebar_width,
        320.0
    );
}

#[test]
fn legacy_missing_or_invalid_fields_fall_back_to_defaults() {
    let defaults = DesktopSettings {
        layout_version: 0,
        ..DesktopSettings::default()
    };
    assert_eq!(
        desktop_settings_from_legacy(&serde_json::json!({})),
        defaults
    );
    let invalid = serde_json::json!({ "windowWidth": "wide", "desktopSidebarWidth": null });
    assert_eq!(desktop_settings_from_legacy(&invalid), defaults);
}

#[test]
fn default_widths_do_not_create_manual_writing_overrides() {
    let mut settings = DesktopSettings {
        layout_version: 0,
        ..DesktopSettings::default()
    };
    assert!(settings.normalize_page_overrides());
    assert!(settings.page_pane_overrides.is_empty());
    assert_eq!(settings.layout_version, CURRENT_LAYOUT_VERSION);
    // 已升级的配置不会再次根据旧字段补写覆盖。
    assert!(!settings.normalize_page_overrides());
    assert!(settings.page_pane_overrides.is_empty());
}

#[test]
fn synthetic_default_writing_overrides_are_removed_once() {
    let mut settings = DesktopSettings {
        layout_version: 0,
        ..DesktopSettings::default()
    };
    settings.page_pane_overrides.insert(
        "writing".to_string(),
        PagePaneWidths {
            left: Some(240.0),
            right: Some(240.0 + TOOL_RAIL_WIDTH),
        },
    );
    assert!(settings.normalize_page_overrides());
    assert!(settings.page_pane_overrides.is_empty());
}

fn unique_temp_dir(suffix: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "sujian-desktop-settings-{}-{}-{suffix}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ))
}

/// 真实文件迁移：旧 `settings.local.json` 只存在于用户数据根目录，
/// 与新平台配置目录（`linux_qt_desktop.json`）不同，仍应按值迁移并落盘。
#[test]
fn migrates_legacy_file_from_data_root_into_platform_config_dir() {
    let base = unique_temp_dir("migrate");
    let config_dir = base.join("xdg-config-writer");
    let data_root = base.join("user-chosen-workspace");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(&data_root).unwrap();
    let new_path = config_dir.join(DESKTOP_SETTINGS_FILE);

    std::fs::write(
        legacy_settings_path(&data_root),
        br#"{"windowWidth":1280.0,"windowHeight":800.0,"desktopSidebarWidth":360.0,"linux_qt_editor_width":520.0}"#,
    )
    .unwrap();

    assert!(!new_path.exists());
    let migrated = read_from_disk_at(&new_path, &data_root).expect("legacy migration");
    assert_eq!(migrated.window_width, 1280.0);
    assert_eq!(migrated.window_height, 800.0);
    assert_eq!(migrated.desktop_sidebar_width, 360.0);
    assert_eq!(migrated.desktop_editor_width, 520.0);
    assert_eq!(migrated.layout_version, CURRENT_LAYOUT_VERSION);
    assert_eq!(
        migrated
            .page_pane_overrides
            .get("writing")
            .and_then(|writing| writing.left),
        Some(360.0)
    );
    assert_eq!(
        migrated
            .page_pane_overrides
            .get("writing")
            .and_then(|writing| writing.right),
        None
    );
    // 迁移后立刻写入平台配置目录。
    assert!(new_path.exists());

    // 此后以平台文件为准：旧文件被删除也不影响。
    std::fs::remove_file(legacy_settings_path(&data_root)).unwrap();
    let reread = read_from_disk_at(&new_path, &data_root).expect("platform file");
    assert_eq!(reread, migrated);

    let _ = std::fs::remove_dir_all(&base);
}

/// 平台文件已存在时，数据根目录下的旧文件不再覆盖它。
#[test]
fn platform_file_wins_over_legacy_data_root_file() {
    let base = unique_temp_dir("precedence");
    let config_dir = base.join("xdg-config-writer");
    let data_root = base.join("workspace");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(&data_root).unwrap();
    let new_path = config_dir.join(DESKTOP_SETTINGS_FILE);

    let existing = DesktopSettings {
        desktop_sidebar_width: 300.0,
        ..DesktopSettings::default()
    };
    write_to_disk_at(&new_path, &existing).unwrap();
    std::fs::write(
        legacy_settings_path(&data_root),
        br#"{"desktopSidebarWidth":999.0}"#,
    )
    .unwrap();

    let loaded = read_from_disk_at(&new_path, &data_root).unwrap();
    assert_eq!(loaded.desktop_sidebar_width, 300.0);

    let _ = std::fs::remove_dir_all(&base);
}
