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
use cpp::cpp;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ffi::CString;
use std::pin::Pin;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractItemModel>);
        include!("cxx-qt-lib/qmodelindex.h");
        include!("cxx-qt-lib/qstring.h");
        include!("cxx-qt-lib/qvariant.h");
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");

        type QAbstractItemModel;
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
        #[inherit]
        #[cxx_name = "createIndex"]
        fn create_index(
            self: &StarmapLibraryModel,
            row: i32,
            column: i32,
            id: usize,
        ) -> QModelIndex;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractItemModel]
        type StarmapLibraryModel = super::StarmapLibraryModelRust;

        #[cxx_override]
        fn index(
            self: &StarmapLibraryModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[cxx_override]
        fn parent(self: &StarmapLibraryModel, index: &QModelIndex) -> QModelIndex;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &StarmapLibraryModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        #[cxx_name = "columnCount"]
        fn column_count(self: &StarmapLibraryModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &StarmapLibraryModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &StarmapLibraryModel) -> QHash_i32_QByteArray;

        #[qinvokable]
        fn set_backend_ref(self: Pin<&mut StarmapLibraryModel>, backend: &QVariant);
        #[qinvokable]
        fn set_scope_json(self: Pin<&mut StarmapLibraryModel>, scope_json: &QString);
        #[qinvokable]
        fn refresh(self: Pin<&mut StarmapLibraryModel>);
        #[qinvokable]
        fn toggle_folder(self: Pin<&mut StarmapLibraryModel>, folder_id: &QString);
    }
}

cpp! {{
    #include <QtCore/QMetaObject>
    #include <QtCore/QObject>
    #include <QtCore/QVariant>
}}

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
    backend_ptr: usize,
    state: RefCell<LibraryState>,
}

impl StarmapLibraryModelRust {
    pub(crate) fn new_backend() -> cxx::UniquePtr<qobject::StarmapLibraryModel> {
        qobject::starmap_library_model_new()
    }
    fn set_backend_ref(&mut self, backend: &QVariant) {
        let ptr = cpp!(unsafe [backend as "const QVariant *"] -> *mut c_void as "QObject*" {
            return backend->value<QObject*>();
        });
        self.backend_ptr = ptr as usize;
    }

    pub(crate) fn set_scope_json(&mut self, scope_json: &str) {
        self.state.borrow_mut().scope_json = scope_json.to_string();
    }

    fn call_backend_json(&self, method: &str, arg: &str) -> Option<String> {
        if self.backend_ptr == 0 {
            return None;
        }
        let obj = self.backend_ptr as *mut c_void;
        let method_name = CString::new(method).ok()?;
        let method_ptr = method_name.as_ptr();
        let arg_value = QString::from(arg);
        let result: QString = cpp!(unsafe [
            obj as "QObject*",
            method_ptr as "const char*",
            arg_value as "QString"
        ] -> QString as "QString" {
            QString out;
            bool ok = QMetaObject::invokeMethod(
                obj, method_ptr, Qt::DirectConnection,
                Q_RETURN_ARG(QString, out), Q_ARG(QString, arg_value));
            return ok ? out : QString();
        });
        Some(result.to_string())
    }

    fn envelope_data(raw: &str) -> Option<serde_json::Value> {
        let value: serde_json::Value = serde_json::from_str(raw).ok()?;
        if value.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
            return None;
        }
        value.get("data").cloned()
    }

    pub(crate) fn compute_rows(&self) -> Vec<LibraryRow> {
        let scope_json = self.state.borrow().scope_json.clone();
        let data = self
            .call_backend_json("list_starmap_library_json", &scope_json)
            .as_deref()
            .and_then(Self::envelope_data)
            .unwrap_or(serde_json::Value::Null);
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

        rows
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
            let kind = target
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("node");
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
        if !index.is_valid() {
            return None;
        }
        let row = index.internal_id();
        self.state.borrow().rows.get(row).map(|_| row)
    }

    pub(crate) fn refresh_rows(&self) -> Vec<LibraryRow> {
        self.compute_rows()
    }

    pub(crate) fn toggle_folder(&self, folder_id: &str) {
        {
            let mut state = self.state.borrow_mut();
            if !state.expanded_folders.remove(folder_id) {
                state.expanded_folders.insert(folder_id.to_string());
            }
        }
        self.compute_rows();
    }
}

impl qobject::StarmapLibraryModel {
    fn index(self: &Self, row: i32, column: i32, _parent: &QModelIndex) -> QModelIndex {
        if row < 0 || column < 0 {
            return QModelIndex::default();
        }
        if row as usize >= self.rust().state.borrow().rows.len() {
            return QModelIndex::default();
        }
        self.create_index(row, column, row as usize)
    }

    fn parent(self: &Self, _index: &QModelIndex) -> QModelIndex {
        QModelIndex::default()
    }

    fn row_count(self: &Self, _parent: &QModelIndex) -> i32 {
        self.rust().state.borrow().rows.len() as i32
    }

    fn column_count(self: &Self, _parent: &QModelIndex) -> i32 {
        1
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

    fn set_backend_ref(mut self: Pin<&mut Self>, backend: &QVariant) {
        self.as_mut().rust_mut().set_backend_ref(backend);
    }

    fn set_scope_json(mut self: Pin<&mut Self>, scope_json: &QString) {
        let text: String = scope_json.into();
        self.as_mut().rust_mut().set_scope_json(&text);
    }

    fn refresh(mut self: Pin<&mut Self>) {
        let rows = self.as_mut().rust().compute_rows();
        self.as_mut().begin_reset_model();
        self.as_mut().rust_mut().replace_rows(rows);
        self.as_mut().end_reset_model();
    }

    fn toggle_folder(mut self: Pin<&mut Self>, folder_id: &QString) {
        let id: String = folder_id.into();
        self.as_mut().rust_mut().toggle_folder(&id);
        let rows = self.as_mut().rust().compute_rows();
        self.as_mut().begin_reset_model();
        self.as_mut().rust_mut().replace_rows(rows);
        self.as_mut().end_reset_model();
    }
}
