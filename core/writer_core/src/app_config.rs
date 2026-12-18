//! # 应用配置管理模块 (App Config)
//!
//! 本模块负责管理应用程序级别的全局配置，主要是跨会话持久化的用户偏好设置。
//!
//! ## 架构
//!
//! - **配置模型**：`AppConfig` 和 `NavigationState` 是纯数据模型，与存储无关。
//! - **配置存储**：通过 `writer_platform_api::ConfigStore` trait 注入，Core 不再自行猜测平台目录。
//! - **便利函数**：`load_app_config()` / `save_app_config()` 等函数使用全局默认 `ConfigStore`，
//!   该默认存储由平台适配层在启动时通过 `set_default_config_store` 注入。
//!
//! ## 依赖方向
//!
//! ```text
//! 平台适配层 → set_default_config_store() → app_config 便利函数
//! ```
//!
//! Core 业务模块通过 `ConfigStore` trait 消费配置，不直接访问文件系统或环境变量。
//!
//! `FileConfigStore` 实现已迁移至 `writer_platform_api::FileConfigStore`，
//! 平台适配层直接使用该实现或提供自己的 `ConfigStore` 实现。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use writer_platform_api::ConfigStore;

/// 某部作品上次打开的章节（Issue #1047）。
///
/// 与全局 `last_chapter_id` 不同：作品之间互不覆盖；打开作品时优先恢复这里
/// 记录的位置，再回退到全局导航状态。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LastOpenedChapter {
    #[serde(default)]
    pub volume_id: String,
    #[serde(default)]
    pub chapter_id: String,
}

/// 章节内的阅读视口（Issue #1047）：光标字符索引 + 纵向滚动像素。
///
/// 这是本机 UI 阅读状态，不进入正文、不参与正文同步；字符索引是 Unicode
/// 标量值索引（Rust `char`），与 UTF-8 byte offset 由编辑 kernel 转换。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterViewState {
    #[serde(default)]
    pub cursor_char_index: u32,
    #[serde(default)]
    pub scroll_y: f32,
}

/// 某部作品上次查看星图时的位置：打开的星图 ID、标题、路由 segments 与视口。
///
/// 这是本机 UI 查看状态，不进入作品正文、不参与同步；`route_segments_json`
/// 始终是规范化的 JSON 数组字符串（默认 `"[]"`）。缩放/平移/视口尺寸用于
/// 恢复视图变换，非有限数会在保存时收敛为安全值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StarmapViewState {
    pub starmap_id: String,
    pub title: String,
    pub route_segments_json: String,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub view_width: f32,
    pub view_height: f32,
}

impl Default for StarmapViewState {
    fn default() -> Self {
        Self {
            starmap_id: String::new(),
            title: String::new(),
            route_segments_json: "[]".to_string(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            view_width: 0.0,
            view_height: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub last_route: Option<String>,
    #[serde(default)]
    pub last_project_id: Option<String>,
    #[serde(default)]
    pub last_volume_id: Option<String>,
    #[serde(default)]
    pub last_chapter_id: Option<String>,
    #[serde(default)]
    pub last_starmap_id: Option<String>,
    #[serde(default)]
    pub last_workspace_path: Option<String>,
    /// 每部作品上次打开的章节；旧配置缺少该字段时自然为空。
    #[serde(default)]
    pub last_chapter_by_project: HashMap<String, LastOpenedChapter>,
    /// 每部作品下每个章节的光标/滚动位置；第二层键为稳定章节 ID。
    #[serde(default)]
    pub chapter_view_by_project: HashMap<String, HashMap<String, ChapterViewState>>,
    /// 每部作品上次查看星图的位置；旧配置缺少该字段时自然为空。
    #[serde(default)]
    pub starmap_view_by_project: HashMap<String, StarmapViewState>,
    /// 作品每日字数目标，仅本机偏好，不写入作品或参与同步。
    #[serde(default)]
    pub daily_writing_goal_by_project: HashMap<String, i32>,
}

#[derive(Debug, Clone, Default)]
pub struct NavigationState {
    pub route: Option<String>,
    pub project_id: Option<String>,
    pub volume_id: Option<String>,
    pub chapter_id: Option<String>,
    pub starmap_id: Option<String>,
}

static DEFAULT_CONFIG_STORE: Mutex<Option<Box<dyn ConfigStore>>> = Mutex::new(None);

pub fn set_default_config_store(store: Box<dyn ConfigStore>) {
    let mut guard = DEFAULT_CONFIG_STORE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = Some(store);
}

fn with_default_store<R, F: FnOnce(&dyn ConfigStore) -> R>(f: F) -> Option<R> {
    let guard = DEFAULT_CONFIG_STORE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|s| f(s.as_ref()))
}

pub fn load_app_config() -> AppConfig {
    if let Some(result) = with_default_store(|store| match store.load() {
        Ok(Some(bytes)) => serde_json::from_slice::<AppConfig>(&bytes).unwrap_or_default(),
        Ok(None) => AppConfig::default(),
        Err(_) => AppConfig::default(),
    }) {
        return result;
    }
    AppConfig::default()
}

pub fn save_app_config(config: &AppConfig) -> Result<(), String> {
    if let Some(result) = with_default_store(|store| {
        let content = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        store.save(content.as_bytes())
    }) {
        return result;
    }
    Err("No default ConfigStore configured".to_string())
}

fn update_app_config(update: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
    with_default_store(|store| {
        let mut config = match store.load()? {
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|err| err.to_string())?,
            None => AppConfig::default(),
        };
        update(&mut config);
        let bytes = serde_json::to_vec_pretty(&config).map_err(|err| err.to_string())?;
        store.save(&bytes)
    })
    .unwrap_or_else(|| Err("No default ConfigStore configured".to_string()))
}

const DEFAULT_DAILY_WRITING_GOAL: i32 = 2_000;
const DAILY_WRITING_GOAL_RANGE: std::ops::RangeInclusive<i32> = 1..=999_999;

pub fn get_project_daily_writing_goal(project_id: &str) -> i32 {
    load_app_config()
        .daily_writing_goal_by_project
        .get(project_id)
        .copied()
        .filter(|goal| DAILY_WRITING_GOAL_RANGE.contains(goal))
        .unwrap_or(DEFAULT_DAILY_WRITING_GOAL)
}

pub fn save_project_daily_writing_goal(project_id: &str, goal: i32) -> Result<(), String> {
    if project_id.trim().is_empty() || !DAILY_WRITING_GOAL_RANGE.contains(&goal) {
        return Err("无效的作品 ID 或每日字数目标".to_string());
    }
    update_app_config(|config| {
        config
            .daily_writing_goal_by_project
            .insert(project_id.to_owned(), goal);
    })
}

pub fn save_last_navigation_state(
    route: &str,
    project_id: Option<&str>,
    volume_id: Option<&str>,
    chapter_id: Option<&str>,
    starmap_id: Option<&str>,
) -> Result<(), String> {
    update_app_config(|config| {
        config.last_route = if route.is_empty() {
            None
        } else {
            Some(route.to_string())
        };
        config.last_project_id = project_id.map(|s| s.to_string());
        config.last_volume_id = volume_id.map(|s| s.to_string());
        config.last_chapter_id = chapter_id.map(|s| s.to_string());
        config.last_starmap_id = starmap_id.map(|s| s.to_string());
    })
}

pub fn get_last_navigation_state() -> NavigationState {
    let config = load_app_config();
    NavigationState {
        route: config.last_route,
        project_id: config.last_project_id,
        volume_id: config.last_volume_id,
        chapter_id: config.last_chapter_id,
        starmap_id: config.last_starmap_id,
    }
}

pub fn clear_last_navigation_state() -> Result<(), String> {
    update_app_config(|config| {
        config.last_route = None;
        config.last_project_id = None;
        config.last_volume_id = None;
        config.last_chapter_id = None;
        config.last_starmap_id = None;
    })
}

/// 记录某部作品上次打开的章节（Issue #1047）。
///
/// 与全局导航状态分开保存：切换作品时只更新该作品自己的书签，不会把上一部
/// 作品的章节带到下一部作品。空 ID 直接拒绝，避免用空记录覆盖真实书签。
pub fn save_project_last_chapter(
    project_id: &str,
    volume_id: &str,
    chapter_id: &str,
) -> Result<(), String> {
    if project_id.is_empty() || chapter_id.is_empty() {
        return Err("project_id/chapter_id 不能为空".to_string());
    }
    update_app_config(|config| {
        config.last_chapter_by_project.insert(
            project_id.to_string(),
            LastOpenedChapter {
                volume_id: volume_id.to_string(),
                chapter_id: chapter_id.to_string(),
            },
        );
    })
}

/// 读取某部作品上次打开的章节；没有记录时返回 `None`。
pub fn get_project_last_chapter(project_id: &str) -> Option<LastOpenedChapter> {
    if project_id.is_empty() {
        return None;
    }
    load_app_config()
        .last_chapter_by_project
        .get(project_id)
        .cloned()
}

/// 保存某部作品下某章节的光标与滚动位置（Issue #1047）。
///
/// NaN/Infinity 会被 serde_json 写成 `null`，读回时会让整份配置回退默认值；
/// 因此这里把非有限的滚动值收敛为 0，保证配置始终可解析。
pub fn save_chapter_view_state(
    project_id: &str,
    chapter_id: &str,
    state: ChapterViewState,
) -> Result<(), String> {
    if project_id.is_empty() || chapter_id.is_empty() {
        return Err("project_id/chapter_id 不能为空".to_string());
    }
    let sanitized = ChapterViewState {
        cursor_char_index: state.cursor_char_index,
        scroll_y: if state.scroll_y.is_finite() {
            state.scroll_y.max(0.0)
        } else {
            0.0
        },
    };
    update_app_config(|config| {
        config
            .chapter_view_by_project
            .entry(project_id.to_string())
            .or_default()
            .insert(chapter_id.to_string(), sanitized);
    })
}

/// 读取某章节的阅读视口；没有记录时返回 `None`（调用方回到顶部）。
pub fn get_chapter_view_state(project_id: &str, chapter_id: &str) -> Option<ChapterViewState> {
    if project_id.is_empty() || chapter_id.is_empty() {
        return None;
    }
    load_app_config()
        .chapter_view_by_project
        .get(project_id)
        .and_then(|views| views.get(chapter_id))
        .copied()
}

/// 保存某部作品上次查看星图的位置。
///
/// 拒绝空作品 ID / 空星图 ID；`route_segments_json` 为空视为 `"[]"`，否则必须
/// 能解析为 JSON 数组并规范化后保存。缩放/平移/视口尺寸中的 NaN、Infinity
/// 会在 `serde_json` 写回时变成 `null` 并破坏整份配置，因此这里统一收敛：
/// zoom 非有限或 <= 0 回退 1.0，pan 非有限回退 0.0，视口尺寸非有限或负数回退 0.0。
pub fn save_project_starmap_view(
    project_id: &str,
    state: StarmapViewState,
) -> Result<(), String> {
    if project_id.is_empty() || state.starmap_id.is_empty() {
        return Err("project_id/starmap_id 不能为空".to_string());
    }
    let route_segments_json = if state.route_segments_json.is_empty() {
        "[]".to_string()
    } else {
        let parsed: serde_json::Value = serde_json::from_str(&state.route_segments_json)
            .map_err(|err| format!("route_segments_json 不是合法 JSON：{err}"))?;
        if !parsed.is_array() {
            return Err("route_segments_json 必须是 JSON 数组".to_string());
        }
        serde_json::to_string(&parsed).map_err(|err| err.to_string())?
    };
    let sanitized = StarmapViewState {
        starmap_id: state.starmap_id,
        title: state.title,
        route_segments_json,
        zoom: if state.zoom.is_finite() && state.zoom > 0.0 {
            state.zoom
        } else {
            1.0
        },
        pan_x: if state.pan_x.is_finite() {
            state.pan_x
        } else {
            0.0
        },
        pan_y: if state.pan_y.is_finite() {
            state.pan_y
        } else {
            0.0
        },
        view_width: if state.view_width.is_finite() && state.view_width >= 0.0 {
            state.view_width
        } else {
            0.0
        },
        view_height: if state.view_height.is_finite() && state.view_height >= 0.0 {
            state.view_height
        } else {
            0.0
        },
    };
    update_app_config(|config| {
        config
            .starmap_view_by_project
            .insert(project_id.to_string(), sanitized);
    })
}

/// 读取某部作品上次查看星图的位置；没有记录时返回 `None`。
pub fn get_project_starmap_view(project_id: &str) -> Option<StarmapViewState> {
    if project_id.is_empty() {
        return None;
    }
    load_app_config()
        .starmap_view_by_project
        .get(project_id)
        .cloned()
}

/// 清除某部作品上次查看星图的位置；不存在视为成功。
pub fn clear_project_starmap_view(project_id: &str) -> Result<(), String> {
    if project_id.is_empty() {
        return Err("project_id 不能为空".to_string());
    }
    update_app_config(|config| {
        config.starmap_view_by_project.remove(project_id);
    })
}

/// 持久化上次打开的工作区（数据根）路径，供下次启动自动恢复。
/// 空字符串视为无路径，存为 None。
pub fn save_last_workspace_path(path: &str) -> Result<(), String> {
    update_app_config(|config| {
        config.last_workspace_path = if path.is_empty() {
            None
        } else {
            Some(path.to_string())
        };
    })
}

/// 读取上次打开的工作区（数据根）路径。返回 None 表示无可恢复路径。
pub fn get_last_workspace_path() -> Option<String> {
    load_app_config().last_workspace_path
}

/// 清除持久化的上次工作区路径。显式关闭工作区时调用，避免下次启动自动恢复。
pub fn clear_last_workspace_path() -> Result<(), String> {
    update_app_config(|config| {
        config.last_workspace_path = None;
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use writer_platform_api::FileConfigStore;

    /// 全局 config store 是进程级单例，多个测试并行设置会互相覆盖。
    /// 用互斥锁串行化所有使用全局 store 的测试，避免竞争条件。
    static GLOBAL_STORE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    fn global_store_lock() -> &'static Mutex<()> {
        GLOBAL_STORE_LOCK.get_or_init(|| Mutex::new(()))
    }

    fn with_test_store<R, F: FnOnce(&FileConfigStore) -> R>(f: F) -> R {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = FileConfigStore::new(dir.path().to_path_buf());
        f(&store)
    }

    #[test]
    fn test_file_config_store_roundtrip() {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = FileConfigStore::new(dir.path().to_path_buf());

        assert!(store.load().unwrap().is_none());

        let config = AppConfig {
            last_route: Some("home".to_string()),
            ..Default::default()
        };
        let content = serde_json::to_string_pretty(&config).unwrap();
        store.save(content.as_bytes()).unwrap();

        let loaded_bytes = store.load().unwrap().unwrap();
        let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
        assert_eq!(loaded.last_route, Some("home".to_string()));
    }

    #[test]
    fn test_file_config_store_replaces_existing() {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = FileConfigStore::new(dir.path().to_path_buf());

        let config1 = AppConfig {
            last_route: Some("home".to_string()),
            ..Default::default()
        };
        let content1 = serde_json::to_string_pretty(&config1).unwrap();
        store.save(content1.as_bytes()).unwrap();

        let config2 = AppConfig {
            last_route: Some("editor".to_string()),
            ..Default::default()
        };
        let content2 = serde_json::to_string_pretty(&config2).unwrap();
        store.save(content2.as_bytes()).unwrap();

        let loaded_bytes = store.load().unwrap().unwrap();
        let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
        assert_eq!(loaded.last_route, Some("editor".to_string()));
    }

    #[test]
    fn test_file_config_store_no_leftover_tmp_file() {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = FileConfigStore::new(dir.path().to_path_buf());

        let config = AppConfig::default();
        let content = serde_json::to_string_pretty(&config).unwrap();
        store.save(content.as_bytes()).unwrap();

        let files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(files, vec![store.config_file_path()]);
    }

    #[test]
    fn test_file_config_store_creates_parent_dirs() {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let nested = dir.path().join("nested").join("dir");
        let store = FileConfigStore::new(nested.clone());

        let config = AppConfig {
            last_route: Some("test".to_string()),
            ..Default::default()
        };
        let content = serde_json::to_string_pretty(&config).unwrap();
        store.save(content.as_bytes()).unwrap();

        let config_path = nested.join("app_config.json");
        assert!(config_path.exists());
    }

    #[test]
    fn test_app_config_route_roundtrip() {
        with_test_store(|store| {
            let config = AppConfig {
                last_route: Some("editor".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, Some("editor".to_string()));
        });
    }

    #[test]
    fn test_app_config_clear_route() {
        with_test_store(|store| {
            let config = AppConfig {
                last_route: Some("home".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let config2 = AppConfig {
                last_route: None,
                ..Default::default()
            };
            let content2 = serde_json::to_string_pretty(&config2).unwrap();
            store.save(content2.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, None);
        });
    }

    #[test]
    fn test_app_config_navigation_state_roundtrip() {
        with_test_store(|store| {
            let config = AppConfig {
                last_route: Some("editor".to_string()),
                last_project_id: Some("proj-001".to_string()),
                last_volume_id: Some("vol-001".to_string()),
                last_chapter_id: Some("chap-001".to_string()),
                last_starmap_id: Some("star-001".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, Some("editor".to_string()));
            assert_eq!(loaded.last_project_id, Some("proj-001".to_string()));
            assert_eq!(loaded.last_volume_id, Some("vol-001".to_string()));
            assert_eq!(loaded.last_chapter_id, Some("chap-001".to_string()));
            assert_eq!(loaded.last_starmap_id, Some("star-001".to_string()));
        });
    }

    #[test]
    fn test_app_config_navigation_state_partial() {
        with_test_store(|store| {
            let config = AppConfig {
                last_route: Some("home".to_string()),
                last_project_id: Some("proj-002".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, Some("home".to_string()));
            assert_eq!(loaded.last_project_id, Some("proj-002".to_string()));
            assert_eq!(loaded.last_volume_id, None);
            assert_eq!(loaded.last_chapter_id, None);
            assert_eq!(loaded.last_starmap_id, None);
        });
    }

    #[test]
    fn test_app_config_clear_navigation_state() {
        with_test_store(|store| {
            let config = AppConfig {
                last_route: Some("editor".to_string()),
                last_project_id: Some("proj-001".to_string()),
                last_volume_id: Some("vol-001".to_string()),
                last_chapter_id: Some("chap-001".to_string()),
                last_starmap_id: Some("star-001".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let config2 = AppConfig::default();
            let content2 = serde_json::to_string_pretty(&config2).unwrap();
            store.save(content2.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, None);
            assert_eq!(loaded.last_project_id, None);
            assert_eq!(loaded.last_volume_id, None);
            assert_eq!(loaded.last_chapter_id, None);
            assert_eq!(loaded.last_starmap_id, None);
        });
    }

    #[test]
    fn test_load_app_config_from_missing_file_returns_default() {
        with_test_store(|store| {
            let loaded_bytes = store.load().unwrap();
            assert!(loaded_bytes.is_none());
        });
    }

    #[test]
    fn test_load_app_config_from_invalid_json_returns_default() {
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let config_path = dir.path().join("app_config.json");
        std::fs::write(&config_path, "this is not json{{{").unwrap();

        let loaded: AppConfig = std::fs::read(&config_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<AppConfig>(&bytes).ok())
            .unwrap_or_default();
        assert_eq!(loaded.last_route, None);
    }

    #[test]
    fn test_last_workspace_path_roundtrip() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = Box::new(FileConfigStore::new(dir.path().to_path_buf()));
        set_default_config_store(store);

        // 初始无保存路径
        assert_eq!(get_last_workspace_path(), None);

        // save 后 get 应返回相同路径
        save_last_workspace_path("/home/user/sujian-data").expect("save 应成功");
        assert_eq!(
            get_last_workspace_path(),
            Some("/home/user/sujian-data".to_string())
        );

        // 覆盖写入新路径
        save_last_workspace_path("/data/another").expect("save 覆盖应成功");
        assert_eq!(get_last_workspace_path(), Some("/data/another".to_string()));

        // clear 后应为 None
        clear_last_workspace_path().expect("clear 应成功");
        assert_eq!(get_last_workspace_path(), None);
    }

    #[test]
    fn test_save_last_workspace_path_empty_string_is_none() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = Box::new(FileConfigStore::new(dir.path().to_path_buf()));
        set_default_config_store(store);

        save_last_workspace_path("/some/path").expect("save 应成功");
        assert_eq!(get_last_workspace_path(), Some("/some/path".to_string()));

        // 空字符串视为无路径
        save_last_workspace_path("").expect("save 空串应成功");
        assert_eq!(get_last_workspace_path(), None);
    }

    #[test]
    fn test_last_workspace_path_preserves_navigation_state() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().expect("无法创建临时目录");
        let store = Box::new(FileConfigStore::new(dir.path().to_path_buf()));
        set_default_config_store(store);

        // 先保存导航状态
        save_last_navigation_state("editor", Some("p1"), Some("v1"), Some("c1"), Some("s1"))
            .expect("save nav 应成功");
        // 再保存工作区路径
        save_last_workspace_path("/workspace/path").expect("save ws 应成功");

        // 导航状态不应被工作区路径保存破坏
        let nav = get_last_navigation_state();
        assert_eq!(nav.route, Some("editor".to_string()));
        assert_eq!(nav.project_id, Some("p1".to_string()));
        assert_eq!(nav.volume_id, Some("v1".to_string()));
        assert_eq!(nav.chapter_id, Some("c1".to_string()));
        assert_eq!(nav.starmap_id, Some("s1".to_string()));
        assert_eq!(
            get_last_workspace_path(),
            Some("/workspace/path".to_string())
        );

        // 清工作区路径不应破坏导航状态
        clear_last_workspace_path().expect("clear ws 应成功");
        let nav2 = get_last_navigation_state();
        assert_eq!(nav2.route, Some("editor".to_string()));
        assert_eq!(nav2.project_id, Some("p1".to_string()));
        assert_eq!(get_last_workspace_path(), None);
    }

    #[test]
    fn test_app_config_workspace_path_serde_roundtrip() {
        with_test_store(|store| {
            let config = AppConfig {
                last_workspace_path: Some("/home/user/data".to_string()),
                ..Default::default()
            };
            let content = serde_json::to_string_pretty(&config).unwrap();
            store.save(content.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(
                loaded.last_workspace_path,
                Some("/home/user/data".to_string())
            );
        });
    }

    #[test]
    fn test_app_config_workspace_path_absent_defaults_none() {
        with_test_store(|store| {
            // 不含 lastWorkspacePath 字段的旧配置应默认为 None
            let legacy_json = r#"{"lastRoute":"editor"}"#;
            store.save(legacy_json.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_workspace_path, None);
            assert_eq!(loaded.last_route, Some("editor".to_string()));
        });
    }
    #[test]
    fn project_daily_goals_are_independent_and_preserve_other_preferences() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = FileConfigStore::new(dir.path().to_path_buf());
        store.save(br#"{"lastRoute":"editor"}"#).unwrap();
        set_default_config_store(Box::new(store));

        assert_eq!(get_project_daily_writing_goal("a"), 2000);
        save_project_daily_writing_goal("a", 3500).unwrap();
        assert_eq!(get_last_navigation_state().route.as_deref(), Some("editor"));
        clear_last_navigation_state().unwrap();
        assert_eq!(get_project_daily_writing_goal("b"), 2000);
        save_project_daily_writing_goal("b", 1200).unwrap();
        assert!(save_project_daily_writing_goal("", 1).is_err());
        assert!(save_project_daily_writing_goal("a", 0).is_err());
        assert!(save_project_daily_writing_goal("b", 1_000_000).is_err());

        set_default_config_store(Box::new(FileConfigStore::new(dir.path().to_path_buf())));
        assert_eq!(get_project_daily_writing_goal("a"), 3500);
        assert_eq!(get_project_daily_writing_goal("b"), 1200);
        assert_eq!(get_project_daily_writing_goal("c"), 2000);
        assert_eq!(get_last_navigation_state().route, None);
    }

    #[test]
    fn starmap_view_save_get_clear_roundtrip_per_project() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        set_default_config_store(Box::new(FileConfigStore::new(
            dir.path().to_path_buf(),
        )));

        assert!(get_project_starmap_view("p1").is_none());
        assert!(get_project_starmap_view("").is_none());

        let state = StarmapViewState {
            starmap_id: "star-1".to_string(),
            title: "主线星图".to_string(),
            route_segments_json: r#"[{"from":"a","to":"b"}]"#.to_string(),
            zoom: 1.5,
            pan_x: -12.0,
            pan_y: 34.0,
            view_width: 800.0,
            view_height: 600.0,
        };
        save_project_starmap_view("p1", state.clone()).expect("save 应成功");
        assert_eq!(get_project_starmap_view("p1"), Some(state.clone()));
        assert!(get_project_starmap_view("p2").is_none());

        // 空 route JSON 规范化为 "[]"
        let mut empty_route = state.clone();
        empty_route.starmap_id = "star-2".to_string();
        empty_route.route_segments_json.clear();
        save_project_starmap_view("p1", empty_route).expect("save 应成功");
        let loaded = get_project_starmap_view("p1").expect("应有记录");
        assert_eq!(loaded.starmap_id, "star-2");
        assert_eq!(loaded.route_segments_json, "[]");

        // 另一部作品的记录互不覆盖
        save_project_starmap_view("p2", state.clone()).expect("save 应成功");
        assert_eq!(get_project_starmap_view("p1").unwrap().starmap_id, "star-2");
        assert_eq!(get_project_starmap_view("p2").unwrap().starmap_id, "star-1");

        // 清除只影响指定作品；不存在的作品清除视为成功
        clear_project_starmap_view("p1").expect("clear 应成功");
        assert!(get_project_starmap_view("p1").is_none());
        assert_eq!(get_project_starmap_view("p2").unwrap().starmap_id, "star-1");
        clear_project_starmap_view("not-exists").expect("清除不存在记录应成功");
        assert!(get_project_starmap_view("p2").is_some());

        // 空 project_id / 空 starmap_id 拒绝
        assert!(get_project_starmap_view("").is_none());
        assert!(clear_project_starmap_view("").is_err());
        let mut no_starmap = state.clone();
        no_starmap.starmap_id.clear();
        assert!(save_project_starmap_view("p1", no_starmap).is_err());
        assert!(save_project_starmap_view("", state).is_err());
    }

    #[test]
    fn starmap_view_legacy_config_defaults_to_empty_map() {
        with_test_store(|store| {
            let legacy_json = r#"{"lastRoute":"editor"}"#;
            store.save(legacy_json.as_bytes()).unwrap();

            let loaded_bytes = store.load().unwrap().unwrap();
            let loaded: AppConfig = serde_json::from_slice(&loaded_bytes).unwrap();
            assert_eq!(loaded.last_route, Some("editor".to_string()));
            assert!(loaded.starmap_view_by_project.is_empty());
        });
    }

    #[test]
    fn starmap_view_rejects_invalid_route_json() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        set_default_config_store(Box::new(FileConfigStore::new(
            dir.path().to_path_buf(),
        )));

        let base = StarmapViewState {
            starmap_id: "star-1".to_string(),
            title: "t".to_string(),
            ..Default::default()
        };

        // 语法错误
        let mut malformed = base.clone();
        malformed.route_segments_json = "{not json".to_string();
        assert!(save_project_starmap_view("p1", malformed).is_err());

        // 合法 JSON 但不是数组
        let mut not_array = base.clone();
        not_array.route_segments_json = r#"{"a":1}"#.to_string();
        assert!(save_project_starmap_view("p1", not_array).is_err());

        let mut string_value = base;
        string_value.route_segments_json = "\"text\"".to_string();
        assert!(save_project_starmap_view("p1", string_value).is_err());

        // 失败的保存不应留下记录
        assert!(get_project_starmap_view("p1").is_none());
    }

    #[test]
    fn starmap_view_sanitizes_non_finite_and_negative_values() {
        let _lock = global_store_lock().lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        set_default_config_store(Box::new(FileConfigStore::new(
            dir.path().to_path_buf(),
        )));

        let state = StarmapViewState {
            starmap_id: "star-1".to_string(),
            title: "t".to_string(),
            route_segments_json: "[]".to_string(),
            zoom: f32::NAN,
            pan_x: f32::INFINITY,
            pan_y: f32::NEG_INFINITY,
            view_width: -100.0,
            view_height: f32::NAN,
        };
        save_project_starmap_view("p1", state).expect("save 应成功");
        let loaded = get_project_starmap_view("p1").expect("应有记录");
        assert_eq!(loaded.zoom, 1.0);
        assert_eq!(loaded.pan_x, 0.0);
        assert_eq!(loaded.pan_y, 0.0);
        assert_eq!(loaded.view_width, 0.0);
        assert_eq!(loaded.view_height, 0.0);
        assert!(loaded.zoom.is_finite());
        assert!(loaded.pan_x.is_finite());
        assert!(loaded.pan_y.is_finite());
        assert!(loaded.view_width.is_finite());
        assert!(loaded.view_height.is_finite());

        // zoom <= 0 也回退 1.0；正常值保持不变
        let mut zero_zoom = StarmapViewState {
            starmap_id: "star-2".to_string(),
            zoom: 0.0,
            pan_x: 5.0,
            pan_y: -6.0,
            view_width: 1024.0,
            view_height: 768.0,
            ..Default::default()
        };
        save_project_starmap_view("p1", zero_zoom.clone()).expect("save 应成功");
        zero_zoom.zoom = 1.0;
        assert_eq!(get_project_starmap_view("p1"), Some(zero_zoom));
    }
}
