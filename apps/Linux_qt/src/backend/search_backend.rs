// =============================================================================
// search_backend.rs — Linux Qt 全局搜索后端
// =============================================================================
//
// 搜索索引只属于当前工作区的 Core 实例。Qt 端普通 getter 每次都临时构造
// WriterCoreApi，临时实例里的索引为空，不能用于搜索；因此这里把打开工作区时
// 构造的 Core API 交给一个常驻 worker 线程独占：
//   - 打开工作区后重建一次索引；
//   - 之后的搜索都在该索引上执行，按键查询不再读盘；
//   - 保存/结构/设置变化提交增量索引更新，只有外部数据替换才整体重建；
//   - QML 只拿结果 JSON，不接触整章正文。
// =============================================================================

use core::pin::Pin;
use cxx_qt::CxxQtType;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};

use writer_core::api::WriterCoreApi;
use writer_core::search::{SearchContext, SearchIndexUpdate};
use writer_core::storage::git_repo_layout::GitRepoLayout;

enum SearchCommand {
    Open {
        data_root: String,
        projects_root: String,
        layout: GitRepoLayout,
    },
    ApplyUpdates(Vec<SearchIndexUpdate>),
    RebuildProject(String),
    RebuildAll,
    Query {
        request_id: String,
        query: String,
        scope: String,
        limit: u32,
        cursor: Option<String>,
        context_json: String,
        append: bool,
        reply: Box<dyn FnOnce(SearchReply) + Send>,
    },
    Close,
}

pub(crate) struct SearchReply {
    request_id: String,
    page_json: String,
    append: bool,
    error: String,
}

/// UI 线程与搜索 worker 之间的唯一通道。
#[derive(Default)]
pub(crate) struct SearchBridge {
    tx: OnceLock<Option<Sender<SearchCommand>>>,
}

impl SearchBridge {
    fn send(&self, command: SearchCommand) -> bool {
        // CXX-Qt first default-constructs its Rust state and then receives
        // AppBackend's bridge. An unused default bridge never starts a thread.
        let tx = self.tx.get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            match std::thread::Builder::new()
                .name("linux-qt-global-search".to_string())
                .spawn(move || search_worker_loop(rx))
            {
                Ok(_) => Some(tx),
                Err(error) => {
                    log::error!("failed to start global search worker: {error}");
                    None
                }
            }
        });
        tx.as_ref().is_some_and(|tx| tx.send(command).is_ok())
    }

    pub(crate) fn open(&self, data_root: String, projects_root: String, layout: GitRepoLayout) {
        let _ = self.send(SearchCommand::Open {
            data_root,
            projects_root,
            layout,
        });
    }

    pub(crate) fn apply_updates(&self, updates: Vec<SearchIndexUpdate>) {
        if !updates.is_empty() {
            let _ = self.send(SearchCommand::ApplyUpdates(updates));
        }
    }

    pub(crate) fn rebuild_project(&self, project_id: String) {
        let _ = self.send(SearchCommand::RebuildProject(project_id));
    }

    pub(crate) fn rebuild_all(&self) {
        let _ = self.send(SearchCommand::RebuildAll);
    }

    pub(crate) fn close(&self) {
        let _ = self.send(SearchCommand::Close);
    }

    fn query(
        &self,
        request_id: String,
        query: String,
        scope: String,
        limit: u32,
        cursor: Option<String>,
        context_json: String,
        append: bool,
        reply: Box<dyn FnOnce(SearchReply) + Send>,
    ) {
        let _ = self.send(SearchCommand::Query {
            request_id,
            query,
            scope,
            limit,
            cursor,
            context_json,
            append,
            reply,
        });
    }
}

struct WorkerState {
    api: Option<WriterCoreApi>,
}

impl WorkerState {
    fn rebuild(&mut self) -> Result<(), String> {
        if let Some(api) = self.api.as_ref() {
            api.search_service_rebuild(None)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn apply_updates(&mut self, updates: Vec<SearchIndexUpdate>) {
        if let Some(api) = self.api.as_ref() {
            for update in updates {
                api.apply_search_index_update(update);
            }
        }
    }

    fn rebuild_project(&mut self, project_id: &str) {
        if let Some(api) = self.api.as_ref() {
            if let Err(error) = api.search_service_rebuild(Some(project_id)) {
                log::warn!("global search project rebuild failed for {project_id}: {error}");
            }
        }
    }

    fn query(
        &mut self,
        query: &str,
        scope: &str,
        limit: u32,
        cursor: Option<&str>,
        context_json: &str,
    ) -> Result<String, String> {
        let Some(api) = self.api.as_ref() else {
            return Err("search.index.not_ready".to_string());
        };
        let context = serde_json::from_str::<SearchContext>(context_json).unwrap_or_default();
        api.global_search_page_json(query, scope, limit, cursor, Some(&context))
            .map_err(|error| error.to_string())
    }
}

fn search_worker_loop(rx: Receiver<SearchCommand>) {
    let mut state = WorkerState { api: None };
    while let Ok(command) = rx.recv() {
        match command {
            SearchCommand::Open {
                data_root,
                projects_root,
                layout,
            } => {
                let api = crate::backend::app_backend::with_layout_core_api(
                    &data_root,
                    &projects_root,
                    &layout,
                );
                state.api = Some(api);
                if let Err(error) = state.rebuild() {
                    log::warn!("global search index rebuild failed on open: {error}");
                }
            }
            SearchCommand::ApplyUpdates(updates) => state.apply_updates(updates),
            SearchCommand::RebuildProject(project_id) => {
                state.rebuild_project(&project_id);
            }
            SearchCommand::RebuildAll => {
                if let Err(error) = state.rebuild() {
                    log::warn!("global search index full rebuild failed: {error}");
                }
            }
            SearchCommand::Query {
                request_id,
                query,
                scope,
                limit,
                cursor,
                context_json,
                append,
                reply,
            } => {
                let result = state.query(&query, &scope, limit, cursor.as_deref(), &context_json);
                let (page_json, error) = match result {
                    Ok(page) => (page, String::new()),
                    Err(error) => (String::new(), error),
                };
                reply(SearchReply {
                    request_id,
                    page_json,
                    append,
                    error,
                });
            }
            SearchCommand::Close => {
                state.api = None;
            }
        }
    }
}

// ── CXX-Qt QObject（Issue #1072：域级迁移的第一个对象）──
//
// 这个对象只暴露一个 invokable 和一个跨线程 signal，用来验证三件事：
//   1. `cxx_qt_build` 生成 C++ 并与既有 cpp_build 共存；
//   2. QML 通过 `rootContext()->setContextProperty` 拿到的是 CXX-Qt 生成的
//      QObject（不再经过 qmetaobject 的 QObjectBox）；
//   3. worker 线程通过 CxxQtThread 把结果排队回 Qt 线程再发射 signal，
//      替代原先的 `qmetaobject::queued_callback` + QPointer。
#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "search_backend_new"]
        fn make_unique() -> UniquePtr<SearchBackend>;
    }

    extern "RustQt" {
        #[qobject]
        type SearchBackend = super::SearchBackendRust;

        /// 提交一次全局搜索；返回本次请求的 request_id，结果通过
        /// `results_ready` 异步回传。
        #[qinvokable]
        fn search(
            self: Pin<&mut SearchBackend>,
            query: QString,
            scope: QString,
            limit: u32,
            cursor: QString,
            context_json: QString,
            append: bool,
        ) -> QString;

        /// 一页搜索结果（或错误）就绪。由 worker 线程排队到 Qt 线程后发射。
        #[qsignal]
        fn results_ready(
            self: Pin<&mut SearchBackend>,
            request_id: QString,
            page_json: QString,
            append: bool,
            error: QString,
        );
    }

    impl cxx_qt::Threading for SearchBackend {}
}

/// CXX-Qt QObject 的 Rust 内部状态。字段只在这里保存，QML 只看到 invokable/signal。
#[derive(Default)]
pub struct SearchBackendRust {
    bridge: Arc<SearchBridge>,
    next_request_id: u64,
}

/// 构造 QML 上下文属性用的后端实例，并注入 AppBackend 持有的 search bridge。
pub(crate) fn new_backend(bridge: Arc<SearchBridge>) -> cxx::UniquePtr<qobject::SearchBackend> {
    let mut backend = qobject::search_backend_new();
    backend.pin_mut().rust_mut().bridge = bridge;
    backend
}

impl qobject::SearchBackend {
    /// 查询始终走 worker：这里只做参数搬运与 request_id 分配，不阻塞 UI 线程。
    fn search(
        self: Pin<&mut Self>,
        query: qobject::QString,
        scope: qobject::QString,
        limit: u32,
        cursor: qobject::QString,
        context_json: qobject::QString,
        append: bool,
    ) -> qobject::QString {
        let qt_thread = cxx_qt::Threading::qt_thread(&*self);
        let mut rust = self.rust_mut();
        rust.next_request_id = rust.next_request_id.wrapping_add(1);
        let request_id = format!("search-{}", rust.next_request_id);
        let cursor = String::from(cursor);
        let callback = move |reply: SearchReply| {
            // Issue #1072 评论 C9：QObject 已销毁时 queue() 返回 Err；
            // 不 unwrap（先 is_destroyed 再 unwrap 有析构竞态），记录后丢弃。
            let queued = qt_thread.queue(move |obj| {
                obj.results_ready(
                    reply.request_id.into(),
                    reply.page_json.into(),
                    reply.append,
                    reply.error.into(),
                );
            });
            if queued.is_err() {
                log::debug!("search result dropped: QObject already destroyed");
            }
        };
        rust.bridge.query(
            request_id.clone(),
            String::from(query),
            String::from(scope),
            limit,
            if cursor.is_empty() {
                None
            } else {
                Some(cursor)
            },
            String::from(context_json),
            append,
            Box::new(callback),
        );
        request_id.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_bridge_stays_idle_and_commands_share_one_worker() {
        let bridge = SearchBridge::default();
        assert!(bridge.tx.get().is_none());

        for request_id in ["first", "second"] {
            let (reply_tx, reply_rx) = mpsc::channel();
            bridge.query(
                request_id.into(),
                "query".into(),
                "workspace".into(),
                10,
                None,
                "{}".into(),
                false,
                Box::new(move |reply| reply_tx.send(reply).unwrap()),
            );
            let reply = reply_rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            assert_eq!(reply.request_id, request_id);
            assert_eq!(reply.error, "search.index.not_ready");
            assert!(bridge.tx.get().is_some_and(Option::is_some));
        }
    }
}
