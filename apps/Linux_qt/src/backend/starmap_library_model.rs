// =============================================================================
// starmap_library_model.rs — 星图素材库目录 QAbstractItemModel
// =============================================================================
//
// 层级：Linux_qt 平台端（Rust ↔ Qt 桥接层）
// 职责：为「全局素材库」「当前作品素材库」提供同一套扁平可缩进目录模型。
//   Core 返回素材 entry 与 folder 的原始归属；本模型只按 parentFolderId
//   组装可见行、记录展开状态，不复制星图业务状态。
//
// 边界：
//   - 模型只读 Core；新建文件夹、移动归属、复制、插入画布与删除本体仍由
//     QML 调 starmapBackend，成功后 refresh()。
//   - 行身份是 entryId / folderId；assetId 只用于创建实例引用和定位全部引用。
//   - CXX-Qt 侧基类直接用 Qt 的 QAbstractItemModel；业务状态在
//     `StarmapLibraryModelRust` 上，override 只做类型转换与基类通知。
// =============================================================================

use super::*;
use crate::backend::AppRef;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::pin::Pin;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        include!("cxx-qt-lib/qmodelindex.h");
        include!("cxx-qt-lib/qstring.h");
        include!("cxx-qt-lib/qvariant.h");
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");

        type QAbstractListModel;
        type QModelIndex = cxx_qt_lib::QModelIndex;
        type QString = cxx_qt_lib::QString;
        type QVariant = cxx_qt_lib::QVariant;
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "starmap_library_model_new"]
        fn make_unique() -> UniquePtr<StarmapLibraryModel>;
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut StarmapLibraryModel>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut StarmapLibraryModel>);
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        type StarmapLibraryModel = super::StarmapLibraryModelRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &StarmapLibraryModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &StarmapLibraryModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &StarmapLibraryModel) -> QHash_i32_QByteArray;

        #[qsignal]
        fn load_failed(self: Pin<&mut StarmapLibraryModel>, message: QString);

        #[qinvokable]
        fn set_scope_json(self: Pin<&mut StarmapLibraryModel>, scope_json: &QString);
        #[qinvokable]
        fn refresh(self: Pin<&mut StarmapLibraryModel>);
        #[qinvokable]
        fn toggle_folder(self: Pin<&mut StarmapLibraryModel>, folder_id: &QString);
    }
}

const ROLE_TITLE: i32 = 300;
const ROLE_SUBTITLE: i32 = 301;
const ROLE_ROW_KIND: i32 = 302;
const ROLE_ASSET_ID: i32 = 303;
const ROLE_ENTRY_ID: i32 = 304;
const ROLE_FOLDER_ID: i32 = 305;
const ROLE_SCOPE_JSON: i32 = 306;
const ROLE_TARGET_JSON: i32 = 307;
const ROLE_DEPTH: i32 = 308;
const ROLE_EXPANDED: i32 = 309;
const ROLE_HAS_CHILDREN: i32 = 310;

const QT_DISPLAY_ROLE: i32 = 0;

#[derive(Clone, Default)]
struct LibraryRow {
    title: String,
    subtitle: String,
    row_kind: String,
    asset_id: String,
    entry_id: String,
    folder_id: String,
    scope_json: String,
    target_json: String,
    depth: i32,
    expanded: bool,
    has_children: bool,
}

#[derive(Default)]
struct LibraryState {
    rows: Vec<LibraryRow>,
    scope_json: String,
    expanded_folders: HashSet<String>,
}

#[derive(Default)]
pub struct StarmapLibraryModelRust {
    app: AppRef,
    state: RefCell<LibraryState>,
}

impl StarmapLibraryModelRust {
    pub(crate) fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::StarmapLibraryModel> {
        let mut backend = qobject::starmap_library_model_new();
        backend.pin_mut().rust_mut().app = app;
        backend
    }

    /// Issue #1072：切换作用域（作品 A → 作品 B、或切到无归属的根星图）时，
    /// rows 与 expanded_folders 都属于旧作用域，必须整体丢掉，否则会显示并
    /// 操作上一个作品的素材；同一作用域内的普通刷新保留它们。
    pub(crate) fn replace_scope(&mut self, scope_json: &str) {
        let mut state = self.state.borrow_mut();
        state.scope_json = scope_json.to_string();
        state.rows.clear();
        state.expanded_folders.clear();
    }

    pub(crate) fn scope_differs(&self, scope_json: &str) -> bool {
        self.state.borrow().scope_json != scope_json
    }

    fn envelope_error_message(raw: &str) -> String {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            let text = raw.trim();
            return if text.is_empty() {
                "素材库读取失败".to_string()
            } else {
                text.to_string()
            };
        };
        ["rawError", "message", "errorCode"]
            .iter()
            .find_map(|key| value.get(*key).and_then(serde_json::Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| "素材库读取失败".to_string())
    }

    fn envelope_data(raw: &str) -> Option<serde_json::Value> {
        let value: serde_json::Value = serde_json::from_str(raw).ok()?;
        if value.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
            return None;
        }
        value.get("data").cloned()
    }

    pub(crate) fn compute_rows(&self) -> Result<Vec<LibraryRow>, String> {
        let scope_json = self.state.borrow().scope_json.clone();
        // 没有作品归属时「空素材库」是正常状态，不查 Core、也不报错。
        if scope_json.is_empty() {
            return Ok(Vec::new());
        }
        let raw = self
            .app
            .with_app(|app| {
                app.list_starmap_library_json(qmetaobject::QString::from(scope_json.as_str()))
            })
            .map_err(|_| "素材库后端不可用".to_string())?
            .to_string();
        let data = Self::envelope_data(&raw).ok_or_else(|| Self::envelope_error_message(&raw))?;
        let folders = data
            .get("folders")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let entries = data
            .get("entries")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();

        let expanded = self.state.borrow().expanded_folders.clone();
        let mut rows = Vec::new();
        Self::push_folder_children(
            &scope_json,
            None,
            0,
            &folders,
            &entries,
            &expanded,
            &mut rows,
        );

        Ok(rows)
    }

    fn replace_rows(&self, rows: Vec<LibraryRow>) {
        self.state.borrow_mut().rows = rows;
    }

    fn push_folder_children(
        scope_json: &str,
        parent: Option<&str>,
        depth: i32,
        folders: &[serde_json::Value],
        entries: &[serde_json::Value],
        expanded: &HashSet<String>,
        rows: &mut Vec<LibraryRow>,
    ) {
        for folder in folders {
            let Some(folder_id) = folder
                .get("folderId")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let folder_parent = folder
                .get("parentFolderId")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty());
            if folder_parent != parent {
                continue;
            }
            let is_expanded = expanded.contains(folder_id);
            let has_children = folders.iter().any(|candidate| {
                candidate
                    .get("parentFolderId")
                    .and_then(serde_json::Value::as_str)
                    == Some(folder_id)
            }) || entries.iter().any(|candidate| {
                candidate
                    .get("entry")
                    .and_then(|entry| entry.get("parentFolderId"))
                    .and_then(serde_json::Value::as_str)
                    == Some(folder_id)
            });
            rows.push(LibraryRow {
                title: folder
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("文件夹")
                    .to_string(),
                subtitle: String::new(),
                row_kind: "folder".to_string(),
                folder_id: folder_id.to_string(),
                scope_json: scope_json.to_string(),
                depth,
                expanded: is_expanded,
                has_children,
                ..Default::default()
            });
            if is_expanded {
                Self::push_folder_children(
                    scope_json,
                    Some(folder_id),
                    depth + 1,
                    folders,
                    entries,
                    expanded,
                    rows,
                );
            }
        }

        for wrapped in entries {
            let Some(entry) = wrapped.get("entry") else {
                continue;
            };
            let entry_parent = entry
                .get("parentFolderId")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty());
            if entry_parent != parent {
                continue;
            }
            let Some(target) = entry.get("target") else {
                continue;
            };
            // Core 的 DTO 用 camelCase，画布拖放/打开操作使用 starmap。
            let kind = match target.get("kind").and_then(serde_json::Value::as_str) {
                Some("starMap") | Some("starmap") => "starmap",
                _ => "node",
            };
            let Some(asset_id) = target
                .get("assetId")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            rows.push(LibraryRow {
                title: wrapped
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(asset_id)
                    .to_string(),
                subtitle: if kind == "starmap" {
                    "星图".to_string()
                } else {
                    "节点".to_string()
                },
                row_kind: kind.to_string(),
                asset_id: asset_id.to_string(),
                entry_id: entry
                    .get("entryId")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                scope_json: scope_json.to_string(),
                target_json: target.to_string(),
                depth,
                ..Default::default()
            });
        }
    }

    fn row_for_index(&self, index: &QModelIndex) -> Option<usize> {
        // 基类是 QAbstractListModel：Qt 默认的 index() 走 `createIndex(row, column)`，
        // 没有独立 internalId（永远是 0），行定位只能用 row()。
        if !index.is_valid() || index.column() != 0 {
            return None;
        }
        let row = usize::try_from(index.row()).ok()?;
        self.state.borrow().rows.get(row).map(|_| row)
    }

    pub(crate) fn toggle_folder(&self, folder_id: &str) {
        {
            let mut state = self.state.borrow_mut();
            if !state.expanded_folders.remove(folder_id) {
                state.expanded_folders.insert(folder_id.to_string());
            }
        }
    }
}

impl qobject::StarmapLibraryModel {
    fn row_count(self: &Self, parent: &QModelIndex) -> i32 {
        // Qt 扁平模型契约：有效父索引下没有子行。
        if parent.is_valid() {
            return 0;
        }
        self.rust().state.borrow().rows.len() as i32
    }

    fn data(self: &Self, index: &QModelIndex, role: i32) -> QVariant {
        let rust = self.rust();
        let Some(row_index) = rust.row_for_index(index) else {
            return QVariant::default();
        };
        let state = rust.state.borrow();
        let Some(row) = state.rows.get(row_index) else {
            return QVariant::default();
        };
        match role {
            QT_DISPLAY_ROLE => QVariant::from(&QString::from(row.title.as_str())),
            ROLE_TITLE => QVariant::from(&QString::from(row.title.as_str())),
            ROLE_SUBTITLE => QVariant::from(&QString::from(row.subtitle.as_str())),
            ROLE_ROW_KIND => QVariant::from(&QString::from(row.row_kind.as_str())),
            ROLE_ASSET_ID => QVariant::from(&QString::from(row.asset_id.as_str())),
            ROLE_ENTRY_ID => QVariant::from(&QString::from(row.entry_id.as_str())),
            ROLE_FOLDER_ID => QVariant::from(&QString::from(row.folder_id.as_str())),
            ROLE_SCOPE_JSON => QVariant::from(&QString::from(row.scope_json.as_str())),
            ROLE_TARGET_JSON => QVariant::from(&QString::from(row.target_json.as_str())),
            ROLE_DEPTH => QVariant::from(&row.depth),
            ROLE_EXPANDED => QVariant::from(&row.expanded),
            ROLE_HAS_CHILDREN => QVariant::from(&row.has_children),
            _ => QVariant::default(),
        }
    }

    fn role_names(self: &Self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        names.insert(ROLE_TITLE, cxx_qt_lib::QByteArray::from("title"));
        names.insert(ROLE_SUBTITLE, cxx_qt_lib::QByteArray::from("subtitle"));
        names.insert(ROLE_ROW_KIND, cxx_qt_lib::QByteArray::from("rowKind"));
        names.insert(ROLE_ASSET_ID, cxx_qt_lib::QByteArray::from("assetId"));
        names.insert(ROLE_ENTRY_ID, cxx_qt_lib::QByteArray::from("entryId"));
        names.insert(ROLE_FOLDER_ID, cxx_qt_lib::QByteArray::from("folderId"));
        names.insert(ROLE_SCOPE_JSON, cxx_qt_lib::QByteArray::from("scopeJson"));
        names.insert(ROLE_TARGET_JSON, cxx_qt_lib::QByteArray::from("targetJson"));
        names.insert(ROLE_DEPTH, cxx_qt_lib::QByteArray::from("depth"));
        names.insert(ROLE_EXPANDED, cxx_qt_lib::QByteArray::from("expanded"));
        names.insert(
            ROLE_HAS_CHILDREN,
            cxx_qt_lib::QByteArray::from("hasChildren"),
        );
        names
    }

    fn set_scope_json(mut self: Pin<&mut Self>, scope_json: &QString) {
        let text: String = scope_json.into();
        if !self.as_mut().rust().scope_differs(&text) {
            return;
        }
        self.as_mut().begin_reset_model();
        self.as_mut().rust_mut().replace_scope(&text);
        self.as_mut().end_reset_model();
    }

    fn refresh(mut self: Pin<&mut Self>) {
        match self.as_mut().rust().compute_rows() {
            Ok(rows) => {
                self.as_mut().begin_reset_model();
                self.as_mut().rust_mut().replace_rows(rows);
                self.as_mut().end_reset_model();
            }
            // 读取失败时保留已显示的行，只把真实错误文本抛给 QML。
            Err(message) => self.as_mut().load_failed(message.into()),
        }
    }

    fn toggle_folder(mut self: Pin<&mut Self>, folder_id: &QString) {
        let id: String = folder_id.into();
        self.as_mut().rust_mut().toggle_folder(&id);
        match self.as_mut().rust().compute_rows() {
            Ok(rows) => {
                self.as_mut().begin_reset_model();
                self.as_mut().rust_mut().replace_rows(rows);
                self.as_mut().end_reset_model();
            }
            Err(message) => self.as_mut().load_failed(message.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #1072：全局素材库与作品素材库各用一份模型实例，
    /// 作用域与展开状态互不影响（同屏两个 ListView）。
    #[test]
    fn library_models_keep_scope_and_expansion_independent() {
        let mut global = StarmapLibraryModelRust::default();
        let mut project = StarmapLibraryModelRust::default();
        global.replace_scope("{\"kind\":\"global\"}");
        project.replace_scope("{\"kind\":\"project\",\"projectId\":\"p1\"}");
        global.toggle_folder("folder-a");

        assert_eq!(global.state.borrow().scope_json, "{\"kind\":\"global\"}");
        assert_eq!(
            project.state.borrow().scope_json,
            "{\"kind\":\"project\",\"projectId\":\"p1\"}"
        );
        assert!(global.state.borrow().expanded_folders.contains("folder-a"));
        assert!(project.state.borrow().expanded_folders.is_empty());
        assert!(global.state.borrow().rows.is_empty());
        assert!(project.state.borrow().rows.is_empty());
    }

    /// Issue #1072：切换作品时旧作用域的 rows / 展开状态必须整体丢弃，
    /// 否则会显示并操作上一个作品的素材；同一作用域内刷新要保留。
    #[test]
    fn switching_scope_drops_previous_workspace_rows() {
        let mut model = StarmapLibraryModelRust::default();
        model.replace_scope("{\"kind\":\"project\",\"projectId\":\"a\"}");
        model.state.borrow_mut().rows.push(LibraryRow {
            title: "旧作品素材".to_string(),
            ..Default::default()
        });
        model.toggle_folder("folder-a");

        // 同一作用域：只是刷新，状态保留。
        assert!(!model.scope_differs("{\"kind\":\"project\",\"projectId\":\"a\"}"));
        assert_eq!(model.state.borrow().rows.len(), 1);
        assert!(model.state.borrow().expanded_folders.contains("folder-a"));

        // 切到另一个作品：旧行与展开状态都要清掉。
        assert!(model.scope_differs("{\"kind\":\"project\",\"projectId\":\"b\"}"));
        model.replace_scope("{\"kind\":\"project\",\"projectId\":\"b\"}");
        assert!(model.state.borrow().rows.is_empty());
        assert!(model.state.borrow().expanded_folders.is_empty());
    }

    /// 没有作品归属（scope 为空）时是正常空库，不查 Core、也不报错。
    #[test]
    fn empty_scope_is_an_empty_library() {
        let model = StarmapLibraryModelRust::default();
        let rows = model.compute_rows().expect("空作用域不应报错");
        assert!(rows.is_empty());
    }
}
