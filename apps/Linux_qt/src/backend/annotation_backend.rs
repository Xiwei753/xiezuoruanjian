//! Qt adapter for Core's shared tags, text anchors, named entries and links.
//!
//! All annotation state is owned by `WriterCoreApi`; this QObject only converts
//! JSON arguments/results for QML and never keeps a second copy of that state.

use qmetaobject::QString;
use serde::{de::DeserializeOwned, Serialize};
use writer_core::api::types::{
    AnnotationEditDto, AnnotationObjectRefDto, AnnotationTargetDto, EditorTransactionCauseDto,
};
use writer_core::api::{ResultEnvelope, WriterCoreApi, WriterError};

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};

use writer_core::storage::git_repo_layout::GitRepoLayout;

/// 标注后台任务所属工作区。AppRef / AppBackend 仍只在 GUI 线程使用。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AnnotationContext {
    data_root: String,
    projects_root: String,
    worktree_root: String,
    git_dir: String,
}

impl AnnotationContext {
    fn new(data_root: &str, projects_root: &str, layout: &GitRepoLayout) -> Self {
        Self {
            data_root: data_root.to_string(),
            projects_root: projects_root.to_string(),
            worktree_root: layout.worktree_root.to_string_lossy().into_owned(),
            git_dir: layout.git_dir.to_string_lossy().into_owned(),
        }
    }

    fn key(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{}",
            self.data_root, self.projects_root, self.worktree_root, self.git_dir
        )
    }

    fn layout(&self) -> GitRepoLayout {
        GitRepoLayout {
            worktree_root: std::path::PathBuf::from(&self.worktree_root),
            git_dir: std::path::PathBuf::from(&self.git_dir),
        }
    }
}

struct AnnotationRefreshJob {
    request_id: u32,
    document_session_id: u64,
    project_id: String,
    chapter_id: String,
    text_revision: u64,
    text: String,
    context: AnnotationContext,
    callback: AnnotationWorkerCallback,
}

struct AnnotationApplyJob {
    request_id: u32,
    document_session_id: u64,
    project_id: String,
    chapter_id: String,
    base_revision: u64,
    text_revision: u64,
    cause: String,
    ranges_json: String,
    context: AnnotationContext,
    callback: AnnotationWorkerCallback,
}

enum AnnotationJob {
    Refresh(AnnotationRefreshJob),
    Apply(AnnotationApplyJob),
    Backlinks(AnnotationContext, BacklinkQuery),
}

enum AnnotationWorkerEvent {
    Snapshot {
        request_id: u32,
        document_session_id: u64,
        project_id: String,
        chapter_id: String,
        text_revision: u64,
        result: Result<String, String>,
    },
    Edits {
        request_id: u32,
        document_session_id: u64,
        project_id: String,
        chapter_id: String,
        base_revision: u64,
        result: Result<u64, String>,
    },
}

type AnnotationWorkerCallback = Box<dyn FnOnce(AnnotationWorkerEvent) + Send>;
type BacklinkQuery = Box<dyn FnOnce(&WriterCoreApi) + Send>;

fn map_backlink_rows(
    api: &WriterCoreApi,
    references: Vec<AnnotationObjectRefDto>,
) -> Result<Vec<serde_json::Value>, WriterError> {
    let mut sources = Vec::new();
    let mut seen = BTreeSet::new();
    for reference in references {
        for link in api.find_backlinks(AnnotationTargetDto {
            object_ref: Some(reference),
            canvas_route: None,
        })? {
            if seen.insert(link.source.clone()) {
                sources.push(link.source);
            }
        }
    }
    let titles = api.annotation_reference_titles(sources.iter().cloned().map(Some).collect())?;
    Ok(sources
        .into_iter()
        .zip(titles)
        .filter_map(|(source, title)| {
            title.map(|title| serde_json::json!({ "source": source, "title": title }))
        })
        .collect())
}

#[derive(Clone)]
struct AnnotationSession {
    baseline_id: String,
    revision: u64,
    document_session_id: u64,
    last_active: Instant,
}

#[derive(Default)]
struct AnnotationApiState {
    api: Option<WriterCoreApi>,
    sessions: HashMap<String, AnnotationSession>,
    pending: HashMap<String, VecDeque<AnnotationApplyJob>>,
}

#[derive(Default)]
struct AnnotationWorkerState {
    apis: HashMap<String, AnnotationApiState>,
}

impl AnnotationWorkerState {
    fn api_state(&mut self, context: &AnnotationContext) -> &mut AnnotationApiState {
        let key = context.key();
        self.apis.entry(key).or_insert_with(|| AnnotationApiState {
            api: Some(crate::backend::app_backend::with_layout_core_api(
                &context.data_root,
                &context.projects_root,
                &context.layout(),
            )),
            ..Default::default()
        })
    }
}

static ANNOTATION_WORKER: OnceLock<mpsc::Sender<AnnotationJob>> = OnceLock::new();
static NEXT_ANNOTATION_DOCUMENT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

fn next_annotation_document_session_id() -> u64 {
    NEXT_ANNOTATION_DOCUMENT_SESSION_ID.fetch_add(1, Ordering::Relaxed)
}

fn annotation_worker() -> &'static mpsc::Sender<AnnotationJob> {
    ANNOTATION_WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("annotation-mapping".to_string())
            .spawn(move || annotation_worker_loop(rx))
            .expect("annotation mapping worker must start");
        tx
    })
}

fn annotation_worker_loop(receiver: mpsc::Receiver<AnnotationJob>) {
    let mut state = AnnotationWorkerState::default();
    while let Ok(job) = receiver.recv() {
        match job {
            AnnotationJob::Refresh(job) => handle_annotation_refresh(&mut state, job),
            AnnotationJob::Apply(job) => handle_annotation_apply(&mut state, job),
            AnnotationJob::Backlinks(context, query) => {
                if let Some(api) = state.api_state(&context).api.as_ref() {
                    query(api);
                }
            }
        }
    }
}

fn chapter_key(project_id: &str, chapter_id: &str, document_session_id: u64) -> String {
    format!("{project_id}\u{1f}{chapter_id}\u{1f}{document_session_id}")
}

fn annotation_chapter_prefix(key: &str) -> Option<&str> {
    key.rsplit_once('\u{1f}').map(|(prefix, _)| prefix)
}

fn annotation_session_id(key: &str) -> Option<u64> {
    key.rsplit_once('\u{1f}')
        .and_then(|(_, session_id)| session_id.parse::<u64>().ok())
}

/// 新文档会话建立后回收同一章节中已无 pending 事实的旧会话；超过 5 分钟
/// 且无 pending 的其他会话也回收，避免常驻 worker 的 session map 无限积累。
/// 有 pending 事实的旧会话继续保留，按原 session id 完成映射。
fn prune_annotation_sessions(api_state: &mut AnnotationApiState, keep_key: &str) {
    let keep_prefix = annotation_chapter_prefix(keep_key);
    let keep_session_id = annotation_session_id(keep_key).unwrap_or(u64::MAX);
    let mut remove = Vec::new();
    for (key, session) in &api_state.sessions {
        if key == keep_key || session.document_session_id >= keep_session_id {
            continue;
        }
        let pending_empty = api_state
            .pending
            .get(key)
            .is_none_or(|queue| queue.is_empty());
        if !pending_empty {
            continue;
        }
        let same_chapter = annotation_chapter_prefix(key) == keep_prefix;
        if same_chapter || session.last_active.elapsed() >= Duration::from_secs(300) {
            remove.push(key.clone());
        }
    }
    for key in remove {
        api_state.sessions.remove(&key);
        if api_state
            .pending
            .get(&key)
            .is_none_or(|queue| queue.is_empty())
        {
            api_state.pending.remove(&key);
        }
    }
}

fn handle_annotation_refresh(state: &mut AnnotationWorkerState, job: AnnotationRefreshJob) {
    let api_state = state.api_state(&job.context);
    let key = chapter_key(&job.project_id, &job.chapter_id, job.document_session_id);
    let existing = api_state.sessions.get(&key).cloned();
    let preferred_baseline = existing
        .as_ref()
        .filter(|session| session.revision == job.text_revision)
        .map(|session| session.baseline_id.clone())
        .unwrap_or_default();
    let api = match api_state.api.as_ref() {
        Some(api) => api,
        None => {
            (job.callback)(AnnotationWorkerEvent::Snapshot {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                text_revision: job.text_revision,
                result: Err("标注后台 API 不可用".to_string()),
            });
            return;
        }
    };
    let first = api.get_chapter_annotations(
        job.project_id.clone(),
        job.chapter_id.clone(),
        job.text_revision,
        job.text.clone(),
        preferred_baseline.clone(),
    );
    let result = match first {
        Ok(snapshot) => Ok(snapshot),
        Err(error) => {
            let first_error = error.to_string();
            if preferred_baseline.is_empty() {
                Err(first_error)
            } else {
                api.get_chapter_annotations(
                    job.project_id.clone(),
                    job.chapter_id.clone(),
                    job.text_revision,
                    job.text.clone(),
                    String::new(),
                )
                .map_err(|retry_error| format!("{first_error}; retry: {retry_error}"))
            }
        }
    };
    match result {
        Ok(snapshot) => {
            let snapshot_json = match serde_json::to_string(&snapshot) {
                Ok(json) => json,
                Err(error) => {
                    (job.callback)(AnnotationWorkerEvent::Snapshot {
                        request_id: job.request_id,
                        document_session_id: job.document_session_id,
                        project_id: job.project_id,
                        chapter_id: job.chapter_id,
                        text_revision: job.text_revision,
                        result: Err(format!("序列化标注快照失败: {error}")),
                    });
                    return;
                }
            };
            let should_update = existing
                .as_ref()
                .map(|session| session.revision <= snapshot.text_revision)
                .unwrap_or(true);
            if should_update {
                api_state.sessions.insert(
                    key.clone(),
                    AnnotationSession {
                        baseline_id: snapshot.baseline_id.clone(),
                        revision: snapshot.text_revision,
                        document_session_id: job.document_session_id,
                        last_active: Instant::now(),
                    },
                );
            }
            (job.callback)(AnnotationWorkerEvent::Snapshot {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                text_revision: snapshot.text_revision,
                result: Ok(snapshot_json),
            });
            drain_pending_annotation_edits(api_state, &key);
            prune_annotation_sessions(api_state, &key);
        }
        Err(error) => {
            (job.callback)(AnnotationWorkerEvent::Snapshot {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                text_revision: job.text_revision,
                result: Err(error.to_string()),
            });
        }
    }
}

fn handle_annotation_apply(state: &mut AnnotationWorkerState, job: AnnotationApplyJob) {
    let api_state = state.api_state(&job.context);
    let key = chapter_key(&job.project_id, &job.chapter_id, job.document_session_id);
    if let Some(session) = api_state.sessions.get(&key) {
        if job.base_revision < session.revision {
            // 更晚的标注快照已经包含这笔编辑；只回报实际消费到的 revision。
            (job.callback)(AnnotationWorkerEvent::Edits {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                base_revision: job.base_revision,
                result: Ok(session.revision),
            });
            return;
        }
        if job.base_revision == session.revision {
            let revision = {
                let api = match api_state.api.as_ref() {
                    Some(api) => api,
                    None => {
                        (job.callback)(AnnotationWorkerEvent::Edits {
                            request_id: job.request_id,
                            document_session_id: job.document_session_id,
                            project_id: job.project_id,
                            chapter_id: job.chapter_id,
                            base_revision: job.base_revision,
                            result: Err("标注后台 API 不可用".to_string()),
                        });
                        return;
                    }
                };
                let session = api_state
                    .sessions
                    .get_mut(&key)
                    .expect("annotation session checked above");
                apply_annotation_edit_job(api, session, &job)
            };
            match revision {
                Ok(revision) => {
                    (job.callback)(AnnotationWorkerEvent::Edits {
                        request_id: job.request_id,
                        document_session_id: job.document_session_id,
                        project_id: job.project_id,
                        chapter_id: job.chapter_id,
                        base_revision: job.base_revision,
                        result: Ok(revision),
                    });
                    drain_pending_annotation_edits(api_state, &key);
                    prune_annotation_sessions(api_state, &key);
                }
                Err(error) => {
                    (job.callback)(AnnotationWorkerEvent::Edits {
                        request_id: job.request_id,
                        document_session_id: job.document_session_id,
                        project_id: job.project_id,
                        chapter_id: job.chapter_id,
                        base_revision: job.base_revision,
                        result: Err(error),
                    });
                }
            }
            return;
        }
    }
    // 基准还没建立，或前序编辑尚未完成：事实进入所属章节队列，等 refresh
    // 建立 baseline 后按 base/new revision 连续消费，不丢任务。
    api_state.pending.entry(key).or_default().push_back(job);
}

fn apply_annotation_edit_job(
    api: &WriterCoreApi,
    session: &mut AnnotationSession,
    job: &AnnotationApplyJob,
) -> Result<u64, String> {
    if session.document_session_id != job.document_session_id {
        return Err("标注会话文档周期不匹配".to_string());
    }
    let cause = parse_annotation_cause(&job.cause)?;
    let edits = parse_annotation_ranges(&job.ranges_json)?;
    api.apply_annotation_edits(
        job.project_id.clone(),
        job.chapter_id.clone(),
        session.baseline_id.clone(),
        job.base_revision,
        job.text_revision,
        cause,
        edits,
    )
    .map_err(|error| error.to_string())?;
    session.revision = job.text_revision;
    session.last_active = Instant::now();
    Ok(session.revision)
}

fn drain_pending_annotation_edits(api_state: &mut AnnotationApiState, key: &str) {
    loop {
        let session_revision = match api_state.sessions.get(key) {
            Some(session) => session.revision,
            None => return,
        };
        let base_revision = match api_state
            .pending
            .get(key)
            .and_then(|queue| queue.front())
            .map(|job| job.base_revision)
        {
            Some(base_revision) => base_revision,
            None => return,
        };
        if base_revision > session_revision {
            return;
        }
        let job = api_state
            .pending
            .get_mut(key)
            .and_then(|queue| queue.pop_front())
            .expect("pending annotation job checked above");
        if base_revision < session_revision {
            (job.callback)(AnnotationWorkerEvent::Edits {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                base_revision: job.base_revision,
                result: Ok(session_revision),
            });
            continue;
        }
        let api = match api_state.api.as_ref() {
            Some(api) => api,
            None => {
                (job.callback)(AnnotationWorkerEvent::Edits {
                    request_id: job.request_id,
                    document_session_id: job.document_session_id,
                    project_id: job.project_id,
                    chapter_id: job.chapter_id,
                    base_revision: job.base_revision,
                    result: Err("标注后台 API 不可用".to_string()),
                });
                continue;
            }
        };
        let session = api_state
            .sessions
            .get_mut(key)
            .expect("annotation session checked above");
        match apply_annotation_edit_job(api, session, &job) {
            Ok(revision) => (job.callback)(AnnotationWorkerEvent::Edits {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                base_revision: job.base_revision,
                result: Ok(revision),
            }),
            Err(error) => (job.callback)(AnnotationWorkerEvent::Edits {
                request_id: job.request_id,
                document_session_id: job.document_session_id,
                project_id: job.project_id,
                chapter_id: job.chapter_id,
                base_revision: job.base_revision,
                result: Err(error),
            }),
        }
    }
}

fn parse_annotation_cause(value: &str) -> Result<EditorTransactionCauseDto, String> {
    match value {
        "Typing" => Ok(EditorTransactionCauseDto::Typing),
        "Delete" => Ok(EditorTransactionCauseDto::Delete),
        "ImeComposition" => Ok(EditorTransactionCauseDto::ImeComposition),
        "TypingCommit" => Ok(EditorTransactionCauseDto::TypingCommit),
        "Paste" => Ok(EditorTransactionCauseDto::Paste),
        "Undo" => Ok(EditorTransactionCauseDto::Undo),
        "Redo" => Ok(EditorTransactionCauseDto::Redo),
        "Load" => Ok(EditorTransactionCauseDto::Load),
        "Format" => Ok(EditorTransactionCauseDto::Format),
        "Programmatic" => Ok(EditorTransactionCauseDto::Programmatic),
        other => Err(format!("未知编辑事务来源: {other}")),
    }
}

fn parse_annotation_ranges(value: &str) -> Result<Vec<AnnotationEditDto>, String> {
    let ranges: Vec<[u32; 4]> =
        serde_json::from_str(value).map_err(|error| format!("正文标记更新范围无效: {error}"))?;
    Ok(ranges
        .into_iter()
        .map(|range| AnnotationEditDto {
            old_start_byte: range[0],
            old_end_byte: range[1],
            new_start_byte: range[2],
            new_end_byte: range[3],
        })
        .collect())
}

use super::{AppBackend, AppRef};

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "annotation_backend_new"]
        fn make_unique() -> UniquePtr<AnnotationBackend>;
    }

    extern "RustQt" {
        #[qobject]
        type AnnotationBackend = super::AnnotationBackendRust;

        #[qsignal]
        fn annotation_chapter_ready(
            self: Pin<&mut AnnotationBackend>,
            request_id: u32,
            document_session_id: u64,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            snapshot_json: QString,
        );

        #[qsignal]
        fn annotation_chapter_failed(
            self: Pin<&mut AnnotationBackend>,
            request_id: u32,
            document_session_id: u64,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            message: QString,
        );

        #[qsignal]
        fn annotation_edits_applied(
            self: Pin<&mut AnnotationBackend>,
            request_id: u32,
            document_session_id: u64,
            project_id: QString,
            chapter_id: QString,
            base_revision: u64,
            text_revision: u64,
            success: bool,
            message: QString,
        );

        #[qinvokable]
        fn list_tags_json(&self, project_id: QString) -> QString;

        #[qinvokable]
        fn list_named_entries_json(&self, project_id: QString) -> QString;

        #[qinvokable]
        fn create_tag_json(
            &self,
            project_id: QString,
            name: QString,
            color_json: QString,
        ) -> QString;

        #[qinvokable]
        fn rename_tag_json(&self, project_id: QString, tag_id: QString, name: QString) -> QString;

        #[qinvokable]
        fn delete_tag_json(&self, project_id: QString, tag_id: QString) -> QString;

        #[qinvokable]
        fn merge_tags_json(
            &self,
            project_id: QString,
            source_tag_id: QString,
            target_tag_id: QString,
        ) -> QString;

        #[qinvokable]
        fn set_tag_bindings_json(
            &self,
            project_id: QString,
            target_json: QString,
            tag_ids_json: QString,
        ) -> QString;

        #[qinvokable]
        fn list_bindings_for_target_json(
            &self,
            project_id: QString,
            target_json: QString,
        ) -> QString;

        #[qinvokable]
        fn create_text_anchor_json(
            &self,
            project_id: QString,
            chapter_id: QString,
            start_byte: u32,
            end_byte: u32,
            text_revision: u64,
            text: QString,
        ) -> QString;

        #[qinvokable]
        fn create_named_entry_json(
            &self,
            project_id: QString,
            canonical_name: QString,
            aliases_json: QString,
            misspellings_json: QString,
            auto_link_enabled: bool,
        ) -> QString;

        #[qinvokable]
        fn update_named_entry_json(
            &self,
            project_id: QString,
            entry_id: QString,
            canonical_name: QString,
            aliases_json: QString,
            misspellings_json: QString,
            auto_link_enabled: bool,
        ) -> QString;

        #[qinvokable]
        fn delete_named_entry_json(&self, project_id: QString, entry_id: QString) -> QString;

        #[qinvokable]
        fn create_link_json(&self, source_json: QString, target_json: QString) -> QString;

        #[qinvokable]
        fn update_link_json(
            &self,
            project_id: QString,
            link_id: QString,
            source_json: QString,
            target_json: QString,
        ) -> QString;

        #[qinvokable]
        fn delete_link_json(&self, project_id: QString, link_id: QString) -> QString;

        #[qinvokable]
        fn annotation_reference_titles_json(&self, references_json: QString) -> QString;

        #[qinvokable]
        fn resolve_link_json(&self, target_json: QString) -> QString;

        #[qsignal]
        fn starmap_backlinks_ready(
            self: Pin<&mut AnnotationBackend>,
            request_id: QString,
            rows_json: QString,
        );

        #[qinvokable]
        fn request_starmap_backlinks(
            self: Pin<&mut AnnotationBackend>,
            references_json: QString,
        ) -> QString;

        #[qsignal]
        fn object_references_ready(
            self: Pin<&mut AnnotationBackend>,
            request_id: QString,
            rows_json: QString,
        );

        #[qinvokable]
        fn request_object_references(
            self: Pin<&mut AnnotationBackend>,
            references_json: QString,
        ) -> QString;

        #[qinvokable]
        fn find_backlinks_json(&self, target_json: QString) -> QString;

        #[qinvokable]
        fn list_links_for_source_json(&self, source_json: QString) -> QString;

        #[qinvokable]
        fn get_text_anchor_json(&self, project_id: QString, anchor_id: QString) -> QString;

        #[qinvokable]
        fn get_chapter_annotations_json(
            &self,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            text: QString,
            baseline_id: QString,
        ) -> QString;

        #[qinvokable]
        fn apply_annotation_edits_json(
            &self,
            project_id: QString,
            chapter_id: QString,
            baseline_id: QString,
            base_revision: u64,
            text_revision: u64,
            cause: QString,
            edits_json: QString,
        ) -> QString;

        #[qinvokable]
        fn begin_annotation_document_session(&self) -> u64;

        #[qinvokable]
        fn request_chapter_annotations(
            self: Pin<&mut AnnotationBackend>,
            request_id: u32,
            document_session_id: u64,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            text: QString,
        );

        #[qinvokable]
        fn queue_annotation_edits(
            self: Pin<&mut AnnotationBackend>,
            request_id: u32,
            document_session_id: u64,
            project_id: QString,
            chapter_id: QString,
            base_revision: u64,
            text_revision: u64,
            cause: QString,
            ranges_json: QString,
        );

        #[qinvokable]
        fn find_auto_name_links_json(
            &self,
            project_id: QString,
            chapter_id: QString,
            text_revision: u64,
            text: QString,
        ) -> QString;
    }

    impl cxx_qt::Threading for AnnotationBackend {}
}

/// QML 可见的标注后端在 Rust 侧的状态。
#[derive(Default)]
pub struct AnnotationBackendRust {
    app: AppRef,
}

/// 构造 QML 上下文属性用的后端实例，并注入 AppBackend 引用。
pub fn new_backend(app: AppRef) -> cxx::UniquePtr<qobject::AnnotationBackend> {
    let mut backend = qobject::annotation_backend_new();
    backend.pin_mut().rust_mut().app = app;
    backend
}

// 迁移前这个名字由 backend 模块重新导出，保留通路。
pub use qobject::AnnotationBackend;

/// qmetaobject 的 QString → CXX-Qt 的 QString。
fn to_qstring(value: QString) -> qobject::QString {
    let text: String = value.into();
    text.into()
}

/// CXX-Qt 的 QString → qmetaobject 的 QString。
fn from_qstring(value: qobject::QString) -> QString {
    let text = String::from(&value);
    text.into()
}

impl AnnotationBackendRust {
    fn with_app<R>(
        &self,
        f: impl FnOnce(&AppBackend) -> R,
    ) -> Result<R, crate::backend::AppBorrowError> {
        self.app.with_app(f)
    }

    fn execute<T: Serialize>(
        &self,
        operation: impl FnOnce(&WriterCoreApi) -> Result<T, WriterError>,
    ) -> QString {
        let result = match self.app.with_app(|app| app.core_api()) {
            Ok(Some(api)) => operation(&api),
            Ok(None) => Err(WriterError::Other("请先打开工作区".to_string())),
            Err(_) => Err(WriterError::Other("工作区状态暂不可用".to_string())),
        };
        ResultEnvelope::from_api_result(result)
            .to_json_string()
            .into()
    }

    fn decode<T: DeserializeOwned>(raw: &QString, label: &str) -> Result<T, WriterError> {
        serde_json::from_str(&raw.to_string())
            .map_err(|error| WriterError::Other(format!("{label} JSON 无效: {error}")))
    }

    fn decode_string_list(raw: &QString, label: &str) -> Result<Vec<String>, WriterError> {
        Self::decode(raw, label)
    }

    fn list_tags_json(&self, project_id: QString) -> QString {
        let project_id = project_id.to_string();
        self.execute(|api| api.list_tags(project_id.clone()))
    }

    fn list_named_entries_json(&self, project_id: QString) -> QString {
        let project_id = project_id.to_string();
        self.execute(|api| api.list_named_entries(project_id.clone()))
    }

    fn create_tag_json(&self, project_id: QString, name: QString, color_json: QString) -> QString {
        let project_id = project_id.to_string();
        let name = name.to_string();
        let color = Self::decode::<Option<String>>(&color_json, "color");
        match color {
            Ok(color) => {
                self.execute(|api| api.create_tag(project_id.clone(), name.clone(), color))
            }
            Err(error) => ResultEnvelope::<serde_json::Value>::error(error)
                .to_json_string()
                .into(),
        }
    }

    fn rename_tag_json(&self, project_id: QString, tag_id: QString, name: QString) -> QString {
        let (project_id, tag_id, name) =
            (project_id.to_string(), tag_id.to_string(), name.to_string());
        self.execute(|api| api.rename_tag(project_id.clone(), tag_id.clone(), name.clone()))
    }

    fn delete_tag_json(&self, project_id: QString, tag_id: QString) -> QString {
        let (project_id, tag_id) = (project_id.to_string(), tag_id.to_string());
        self.execute(|api| api.delete_tag(project_id.clone(), tag_id.clone()))
    }

    fn merge_tags_json(
        &self,
        project_id: QString,
        source_tag_id: QString,
        target_tag_id: QString,
    ) -> QString {
        let (project_id, source_tag_id, target_tag_id) = (
            project_id.to_string(),
            source_tag_id.to_string(),
            target_tag_id.to_string(),
        );
        self.execute(|api| {
            api.merge_tags(
                project_id.clone(),
                source_tag_id.clone(),
                target_tag_id.clone(),
            )
        })
    }

    fn set_tag_bindings_json(
        &self,
        project_id: QString,
        target_json: QString,
        tag_ids_json: QString,
    ) -> QString {
        let (project_id, target, tag_ids) = match (
            Self::decode::<AnnotationObjectRefDto>(&target_json, "target"),
            Self::decode_string_list(&tag_ids_json, "tagIds"),
        ) {
            (Ok(target), Ok(tag_ids)) => (project_id.to_string(), target, tag_ids),
            (Err(error), _) | (_, Err(error)) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        self.execute(|api| api.set_tag_bindings(project_id.clone(), target, tag_ids))
    }

    fn list_bindings_for_target_json(&self, project_id: QString, target_json: QString) -> QString {
        let target = match Self::decode::<AnnotationObjectRefDto>(&target_json, "target") {
            Ok(target) => target,
            Err(error) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        let project_id = project_id.to_string();
        self.execute(|api| api.list_bindings_for_target(project_id.clone(), target))
    }

    fn create_text_anchor_json(
        &self,
        project_id: QString,
        chapter_id: QString,
        start_byte: u32,
        end_byte: u32,
        text_revision: u64,
        text: QString,
    ) -> QString {
        let (project_id, chapter_id, text) = (
            project_id.to_string(),
            chapter_id.to_string(),
            text.to_string(),
        );
        self.execute(|api| {
            api.create_text_anchor(
                project_id.clone(),
                chapter_id.clone(),
                start_byte,
                end_byte,
                text_revision,
                text.clone(),
            )
        })
    }

    fn create_named_entry_json(
        &self,
        project_id: QString,
        canonical_name: QString,
        aliases_json: QString,
        misspellings_json: QString,
        auto_link_enabled: bool,
    ) -> QString {
        let (aliases, misspellings) = match (
            Self::decode_string_list(&aliases_json, "aliases"),
            Self::decode_string_list(&misspellings_json, "misspellings"),
        ) {
            (Ok(aliases), Ok(misspellings)) => (aliases, misspellings),
            (Err(error), _) | (_, Err(error)) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        let (project_id, canonical_name) = (project_id.to_string(), canonical_name.to_string());
        self.execute(|api| {
            api.create_named_entry(
                project_id.clone(),
                canonical_name.clone(),
                aliases,
                misspellings,
                auto_link_enabled,
            )
        })
    }

    fn update_named_entry_json(
        &self,
        project_id: QString,
        entry_id: QString,
        canonical_name: QString,
        aliases_json: QString,
        misspellings_json: QString,
        auto_link_enabled: bool,
    ) -> QString {
        let (aliases, misspellings) = match (
            Self::decode_string_list(&aliases_json, "aliases"),
            Self::decode_string_list(&misspellings_json, "misspellings"),
        ) {
            (Ok(aliases), Ok(misspellings)) => (aliases, misspellings),
            (Err(error), _) | (_, Err(error)) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        let (project_id, entry_id, canonical_name) = (
            project_id.to_string(),
            entry_id.to_string(),
            canonical_name.to_string(),
        );
        self.execute(|api| {
            api.update_named_entry(
                project_id.clone(),
                entry_id.clone(),
                canonical_name.clone(),
                aliases,
                misspellings,
                auto_link_enabled,
            )
        })
    }

    fn delete_named_entry_json(&self, project_id: QString, entry_id: QString) -> QString {
        let (project_id, entry_id) = (project_id.to_string(), entry_id.to_string());
        self.execute(|api| api.delete_named_entry(project_id.clone(), entry_id.clone()))
    }

    fn create_link_json(&self, source_json: QString, target_json: QString) -> QString {
        let (source, target) = match (
            Self::decode::<AnnotationObjectRefDto>(&source_json, "source"),
            Self::decode::<AnnotationTargetDto>(&target_json, "target"),
        ) {
            (Ok(source), Ok(target)) => (source, target),
            (Err(error), _) | (_, Err(error)) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        self.execute(|api| api.create_link(source, target))
    }

    fn update_link_json(
        &self,
        project_id: QString,
        link_id: QString,
        source_json: QString,
        target_json: QString,
    ) -> QString {
        let (source, target) = match (
            Self::decode::<AnnotationObjectRefDto>(&source_json, "source"),
            Self::decode::<AnnotationTargetDto>(&target_json, "target"),
        ) {
            (Ok(source), Ok(target)) => (source, target),
            (Err(error), _) | (_, Err(error)) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        let (project_id, link_id) = (project_id.to_string(), link_id.to_string());
        self.execute(|api| api.update_link(project_id.clone(), link_id.clone(), source, target))
    }

    fn delete_link_json(&self, project_id: QString, link_id: QString) -> QString {
        let (project_id, link_id) = (project_id.to_string(), link_id.to_string());
        self.execute(|api| api.delete_link(project_id.clone(), link_id.clone()))
    }

    fn annotation_reference_titles_json(&self, references_json: QString) -> QString {
        match Self::decode::<Vec<Option<AnnotationObjectRefDto>>>(&references_json, "references") {
            Ok(references) => self.execute(|api| api.annotation_reference_titles(references)),
            Err(error) => ResultEnvelope::<serde_json::Value>::error(error)
                .to_json_string()
                .into(),
        }
    }

    fn resolve_link_json(&self, target_json: QString) -> QString {
        let target = match Self::decode::<AnnotationTargetDto>(&target_json, "target") {
            Ok(target) => target,
            Err(error) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        self.execute(|api| api.resolve_link(target))
    }

    fn find_backlinks_json(&self, target_json: QString) -> QString {
        let target = match Self::decode::<AnnotationTargetDto>(&target_json, "target") {
            Ok(target) => target,
            Err(error) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        self.execute(|api| api.find_backlinks(target))
    }

    fn list_links_for_source_json(&self, source_json: QString) -> QString {
        let source = match Self::decode::<AnnotationObjectRefDto>(&source_json, "source") {
            Ok(source) => source,
            Err(error) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        self.execute(|api| api.list_links_for_source(source))
    }

    fn get_text_anchor_json(&self, project_id: QString, anchor_id: QString) -> QString {
        let (project_id, anchor_id) = (project_id.to_string(), anchor_id.to_string());
        self.execute(|api| api.get_text_anchor(project_id.clone(), anchor_id.clone()))
    }

    fn get_chapter_annotations_json(
        &self,
        project_id: QString,
        chapter_id: QString,
        text_revision: u64,
        text: QString,
        baseline_id: QString,
    ) -> QString {
        let (project_id, chapter_id, text, baseline_id) = (
            project_id.to_string(),
            chapter_id.to_string(),
            text.to_string(),
            baseline_id.to_string(),
        );
        self.execute(|api| {
            api.get_chapter_annotations(
                project_id.clone(),
                chapter_id.clone(),
                text_revision,
                text.clone(),
                baseline_id.clone(),
            )
        })
    }

    fn apply_annotation_edits_json(
        &self,
        project_id: QString,
        chapter_id: QString,
        baseline_id: QString,
        base_revision: u64,
        text_revision: u64,
        cause: QString,
        edits_json: QString,
    ) -> QString {
        let edits = match Self::decode::<Vec<AnnotationEditDto>>(&edits_json, "edits") {
            Ok(edits) => edits,
            Err(error) => {
                return ResultEnvelope::<serde_json::Value>::error(error)
                    .to_json_string()
                    .into()
            }
        };
        let cause = match cause.to_string().as_str() {
            "Typing" => EditorTransactionCauseDto::Typing,
            "Delete" => EditorTransactionCauseDto::Delete,
            "ImeComposition" => EditorTransactionCauseDto::ImeComposition,
            "TypingCommit" => EditorTransactionCauseDto::TypingCommit,
            "Paste" => EditorTransactionCauseDto::Paste,
            "Undo" => EditorTransactionCauseDto::Undo,
            "Redo" => EditorTransactionCauseDto::Redo,
            "Load" => EditorTransactionCauseDto::Load,
            "Format" => EditorTransactionCauseDto::Format,
            "Programmatic" => EditorTransactionCauseDto::Programmatic,
            value => {
                return ResultEnvelope::<serde_json::Value>::error(WriterError::Other(format!(
                    "未知编辑事务来源: {value}"
                )))
                .to_json_string()
                .into()
            }
        };
        let (project_id, chapter_id, baseline_id) = (
            project_id.to_string(),
            chapter_id.to_string(),
            baseline_id.to_string(),
        );
        self.execute(|api| {
            api.apply_annotation_edits(
                project_id.clone(),
                chapter_id.clone(),
                baseline_id.clone(),
                base_revision,
                text_revision,
                cause,
                edits,
            )
        })
    }

    /// 每次加载 / 重建正文 EditorKernel 都分配新的进程级会话 ID。
    /// 它独立于 correctionDocumentEpoch，避免 QML 页面销毁重建后数字复用。
    fn begin_annotation_document_session(&self) -> u64 {
        next_annotation_document_session_id()
    }

    fn find_auto_name_links_json(
        &self,
        project_id: QString,
        chapter_id: QString,
        text_revision: u64,
        text: QString,
    ) -> QString {
        let (project_id, chapter_id, text) = (
            project_id.to_string(),
            chapter_id.to_string(),
            text.to_string(),
        );
        self.execute(|api| {
            api.find_auto_name_links(
                project_id.clone(),
                chapter_id.clone(),
                text_revision,
                text.clone(),
            )
        })
    }
}

impl qobject::AnnotationBackend {
    /// 工作区不可用时直接失败：保留原逻辑里的“立即回一个 failed 信号”。
    fn chapter_failed(
        mut self: Pin<&mut Self>,
        request_id: u32,
        document_session_id: u64,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        text_revision: u64,
        message: &str,
    ) {
        self.as_mut().annotation_chapter_failed(
            request_id,
            document_session_id,
            project_id,
            chapter_id,
            text_revision,
            message.into(),
        );
    }

    /// 编辑任务立即失败时的统一出口。
    fn edits_failed(
        mut self: Pin<&mut Self>,
        request_id: u32,
        document_session_id: u64,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        base_revision: u64,
        message: &str,
    ) {
        self.as_mut().annotation_edits_applied(
            request_id,
            document_session_id,
            project_id,
            chapter_id,
            base_revision,
            base_revision,
            false,
            message.into(),
        );
    }

    /// worker 线程的事件排队回到 Qt 线程后，在这里发射对应信号。
    fn dispatch_worker_event(mut self: Pin<&mut Self>, event: AnnotationWorkerEvent) {
        match event {
            AnnotationWorkerEvent::Snapshot {
                request_id,
                document_session_id,
                project_id,
                chapter_id,
                text_revision,
                result,
            } => match result {
                Ok(snapshot_json) => self.as_mut().annotation_chapter_ready(
                    request_id,
                    document_session_id,
                    project_id.into(),
                    chapter_id.into(),
                    text_revision,
                    snapshot_json.into(),
                ),
                Err(message) => self.as_mut().annotation_chapter_failed(
                    request_id,
                    document_session_id,
                    project_id.into(),
                    chapter_id.into(),
                    text_revision,
                    message.into(),
                ),
            },
            AnnotationWorkerEvent::Edits {
                request_id,
                document_session_id,
                project_id,
                chapter_id,
                base_revision,
                result,
            } => match result {
                Ok(text_revision) => self.as_mut().annotation_edits_applied(
                    request_id,
                    document_session_id,
                    project_id.into(),
                    chapter_id.into(),
                    base_revision,
                    text_revision,
                    true,
                    "".into(),
                ),
                Err(message) => self.as_mut().annotation_edits_applied(
                    request_id,
                    document_session_id,
                    project_id.into(),
                    chapter_id.into(),
                    base_revision,
                    base_revision,
                    false,
                    message.into(),
                ),
            },
        }
    }

    fn request_starmap_backlinks(
        self: Pin<&mut Self>,
        references_json: qobject::QString,
    ) -> qobject::QString {
        static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
        let Ok(references) =
            serde_json::from_str::<Vec<AnnotationObjectRefDto>>(&String::from(&references_json))
        else {
            return "".into();
        };
        let Ok(Some((data_root, projects_root, layout))) =
            self.rust().with_app(|app| app.annotation_task_context())
        else {
            return "".into();
        };
        let context = AnnotationContext::new(&data_root, &projects_root, &layout);
        let request = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed).to_string();
        let response_id = request.clone();
        let qt_thread = self.qt_thread();
        let query = Box::new(move |api: &WriterCoreApi| {
            let result = map_backlink_rows(api, references);
            if let Err(error) = &result {
                log::warn!("could not load star map hyperlinks: {error}");
            }
            let response = ResultEnvelope::from_api_result(result).to_json_string();
            let _ = qt_thread.queue(move |mut obj| {
                obj.as_mut()
                    .starmap_backlinks_ready(response_id.into(), response.into());
            });
        });
        if annotation_worker()
            .send(AnnotationJob::Backlinks(context, query))
            .is_err()
        {
            return "".into();
        }
        request.into()
    }

    /// 查询选中对象的出向链接与入向回链；结果用独立信号回投，避免旧星图
    /// 仅入向浮层的请求 ID 与新浮层互相消费。
    fn request_object_references(
        self: Pin<&mut Self>,
        references_json: qobject::QString,
    ) -> qobject::QString {
        static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
        let Ok(references) =
            serde_json::from_str::<Vec<AnnotationObjectRefDto>>(&String::from(&references_json))
        else {
            return "".into();
        };
        let Ok(Some((data_root, projects_root, layout))) =
            self.rust().with_app(|app| app.annotation_task_context())
        else {
            return "".into();
        };
        let context = AnnotationContext::new(&data_root, &projects_root, &layout);
        let request = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed).to_string();
        let response_id = request.clone();
        let qt_thread = self.qt_thread();
        let query = Box::new(move |api: &WriterCoreApi| {
            let result = api.list_reference_neighbors(references);
            if let Err(error) = &result {
                log::warn!("could not load object references: {error}");
            }
            let response = ResultEnvelope::from_api_result(result).to_json_string();
            let _ = qt_thread.queue(move |mut obj| {
                obj.as_mut()
                    .object_references_ready(response_id.into(), response.into());
            });
        });
        if annotation_worker()
            .send(AnnotationJob::Backlinks(context, query))
            .is_err()
        {
            return "".into();
        }
        request.into()
    }

    fn request_chapter_annotations(
        mut self: Pin<&mut Self>,
        request_id: u32,
        document_session_id: u64,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        text_revision: u64,
        text: qobject::QString,
    ) {
        let context = match self.rust().with_app(|app| app.annotation_task_context()) {
            Ok(Some(context)) => context,
            Ok(None) => {
                self.as_mut().chapter_failed(
                    request_id,
                    document_session_id,
                    project_id,
                    chapter_id,
                    text_revision,
                    "工作区尚未打开",
                );
                return;
            }
            Err(error) => {
                self.as_mut().chapter_failed(
                    request_id,
                    document_session_id,
                    project_id,
                    chapter_id,
                    text_revision,
                    &error.to_string(),
                );
                return;
            }
        };
        let (data_root, projects_root, layout) = context;
        let annotation_context = AnnotationContext::new(&data_root, &projects_root, &layout);
        let qt_thread = self.qt_thread();
        let callback: AnnotationWorkerCallback = Box::new(move |event| {
            // QObject 已销毁时 queue() 返回错误，直接丢弃。
            // Issue #1072 评论 C9：queue() 只在 QObject 已销毁时返回 Err，
            // 不 unwrap（先 is_destroyed 再 unwrap 有析构竞态），显式记录后丢弃。
            if qt_thread
                .queue(move |obj| obj.dispatch_worker_event(event))
                .is_err()
            {
                log::debug!("annotation worker event dropped: QObject already destroyed");
            }
        });
        let fail_project = project_id.clone();
        let fail_chapter = chapter_id.clone();
        let job = AnnotationRefreshJob {
            request_id,
            document_session_id,
            project_id: from_qstring(project_id).to_string(),
            chapter_id: from_qstring(chapter_id).to_string(),
            text_revision,
            text: from_qstring(text).to_string(),
            context: annotation_context,
            callback,
        };
        if let Err(error) = annotation_worker().send(AnnotationJob::Refresh(job)) {
            self.as_mut().chapter_failed(
                request_id,
                document_session_id,
                fail_project,
                fail_chapter,
                text_revision,
                &error.to_string(),
            );
        }
    }

    fn queue_annotation_edits(
        mut self: Pin<&mut Self>,
        request_id: u32,
        document_session_id: u64,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        base_revision: u64,
        text_revision: u64,
        cause: qobject::QString,
        ranges_json: qobject::QString,
    ) {
        let context = match self.rust().with_app(|app| app.annotation_task_context()) {
            Ok(Some(context)) => context,
            Ok(None) => {
                self.as_mut().edits_failed(
                    request_id,
                    document_session_id,
                    project_id,
                    chapter_id,
                    base_revision,
                    "工作区尚未打开",
                );
                return;
            }
            Err(error) => {
                self.as_mut().edits_failed(
                    request_id,
                    document_session_id,
                    project_id,
                    chapter_id,
                    base_revision,
                    &error.to_string(),
                );
                return;
            }
        };
        let (data_root, projects_root, layout) = context;
        let annotation_context = AnnotationContext::new(&data_root, &projects_root, &layout);
        let qt_thread = self.qt_thread();
        let callback: AnnotationWorkerCallback = Box::new(move |event| {
            // Issue #1072 评论 C9：queue() 只在 QObject 已销毁时返回 Err，
            // 不 unwrap（先 is_destroyed 再 unwrap 有析构竞态），显式记录后丢弃。
            if qt_thread
                .queue(move |obj| obj.dispatch_worker_event(event))
                .is_err()
            {
                log::debug!("annotation worker event dropped: QObject already destroyed");
            }
        });
        let fail_project = project_id.clone();
        let fail_chapter = chapter_id.clone();
        let job = AnnotationApplyJob {
            request_id,
            document_session_id,
            project_id: from_qstring(project_id).to_string(),
            chapter_id: from_qstring(chapter_id).to_string(),
            base_revision,
            text_revision,
            cause: from_qstring(cause).to_string(),
            ranges_json: from_qstring(ranges_json).to_string(),
            context: annotation_context,
            callback,
        };
        if let Err(error) = annotation_worker().send(AnnotationJob::Apply(job)) {
            self.as_mut().edits_failed(
                request_id,
                document_session_id,
                fail_project,
                fail_chapter,
                base_revision,
                &error.to_string(),
            );
        }
    }

    fn list_tags_json(&self, project_id: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().list_tags_json(from_qstring(project_id)))
    }

    fn list_named_entries_json(&self, project_id: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_named_entries_json(from_qstring(project_id)),
        )
    }

    fn create_tag_json(
        &self,
        project_id: qobject::QString,
        name: qobject::QString,
        color_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().create_tag_json(
            from_qstring(project_id),
            from_qstring(name),
            from_qstring(color_json),
        ))
    }

    fn rename_tag_json(
        &self,
        project_id: qobject::QString,
        tag_id: qobject::QString,
        name: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().rename_tag_json(
            from_qstring(project_id),
            from_qstring(tag_id),
            from_qstring(name),
        ))
    }

    fn delete_tag_json(
        &self,
        project_id: qobject::QString,
        tag_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .delete_tag_json(from_qstring(project_id), from_qstring(tag_id)),
        )
    }

    fn merge_tags_json(
        &self,
        project_id: qobject::QString,
        source_tag_id: qobject::QString,
        target_tag_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().merge_tags_json(
            from_qstring(project_id),
            from_qstring(source_tag_id),
            from_qstring(target_tag_id),
        ))
    }

    fn set_tag_bindings_json(
        &self,
        project_id: qobject::QString,
        target_json: qobject::QString,
        tag_ids_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().set_tag_bindings_json(
            from_qstring(project_id),
            from_qstring(target_json),
            from_qstring(tag_ids_json),
        ))
    }

    fn list_bindings_for_target_json(
        &self,
        project_id: qobject::QString,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_bindings_for_target_json(from_qstring(project_id), from_qstring(target_json)),
        )
    }

    fn create_text_anchor_json(
        &self,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        start_byte: u32,
        end_byte: u32,
        text_revision: u64,
        text: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().create_text_anchor_json(
            from_qstring(project_id),
            from_qstring(chapter_id),
            start_byte,
            end_byte,
            text_revision,
            from_qstring(text),
        ))
    }

    fn create_named_entry_json(
        &self,
        project_id: qobject::QString,
        canonical_name: qobject::QString,
        aliases_json: qobject::QString,
        misspellings_json: qobject::QString,
        auto_link_enabled: bool,
    ) -> qobject::QString {
        to_qstring(self.rust().create_named_entry_json(
            from_qstring(project_id),
            from_qstring(canonical_name),
            from_qstring(aliases_json),
            from_qstring(misspellings_json),
            auto_link_enabled,
        ))
    }

    fn update_named_entry_json(
        &self,
        project_id: qobject::QString,
        entry_id: qobject::QString,
        canonical_name: qobject::QString,
        aliases_json: qobject::QString,
        misspellings_json: qobject::QString,
        auto_link_enabled: bool,
    ) -> qobject::QString {
        to_qstring(self.rust().update_named_entry_json(
            from_qstring(project_id),
            from_qstring(entry_id),
            from_qstring(canonical_name),
            from_qstring(aliases_json),
            from_qstring(misspellings_json),
            auto_link_enabled,
        ))
    }

    fn delete_named_entry_json(
        &self,
        project_id: qobject::QString,
        entry_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .delete_named_entry_json(from_qstring(project_id), from_qstring(entry_id)),
        )
    }

    fn create_link_json(
        &self,
        source_json: qobject::QString,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .create_link_json(from_qstring(source_json), from_qstring(target_json)),
        )
    }

    fn update_link_json(
        &self,
        project_id: qobject::QString,
        link_id: qobject::QString,
        source_json: qobject::QString,
        target_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().update_link_json(
            from_qstring(project_id),
            from_qstring(link_id),
            from_qstring(source_json),
            from_qstring(target_json),
        ))
    }

    fn delete_link_json(
        &self,
        project_id: qobject::QString,
        link_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .delete_link_json(from_qstring(project_id), from_qstring(link_id)),
        )
    }

    fn annotation_reference_titles_json(
        &self,
        references_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .annotation_reference_titles_json(from_qstring(references_json)),
        )
    }

    fn resolve_link_json(&self, target_json: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().resolve_link_json(from_qstring(target_json)))
    }

    fn find_backlinks_json(&self, target_json: qobject::QString) -> qobject::QString {
        to_qstring(self.rust().find_backlinks_json(from_qstring(target_json)))
    }

    fn list_links_for_source_json(&self, source_json: qobject::QString) -> qobject::QString {
        to_qstring(
            self.rust()
                .list_links_for_source_json(from_qstring(source_json)),
        )
    }

    fn get_text_anchor_json(
        &self,
        project_id: qobject::QString,
        anchor_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(
            self.rust()
                .get_text_anchor_json(from_qstring(project_id), from_qstring(anchor_id)),
        )
    }

    fn get_chapter_annotations_json(
        &self,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        text_revision: u64,
        text: qobject::QString,
        baseline_id: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().get_chapter_annotations_json(
            from_qstring(project_id),
            from_qstring(chapter_id),
            text_revision,
            from_qstring(text),
            from_qstring(baseline_id),
        ))
    }

    fn apply_annotation_edits_json(
        &self,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        baseline_id: qobject::QString,
        base_revision: u64,
        text_revision: u64,
        cause: qobject::QString,
        edits_json: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().apply_annotation_edits_json(
            from_qstring(project_id),
            from_qstring(chapter_id),
            from_qstring(baseline_id),
            base_revision,
            text_revision,
            from_qstring(cause),
            from_qstring(edits_json),
        ))
    }

    fn begin_annotation_document_session(&self) -> u64 {
        self.rust().begin_annotation_document_session()
    }

    fn find_auto_name_links_json(
        &self,
        project_id: qobject::QString,
        chapter_id: qobject::QString,
        text_revision: u64,
        text: qobject::QString,
    ) -> qobject::QString {
        to_qstring(self.rust().find_auto_name_links_json(
            from_qstring(project_id),
            from_qstring(chapter_id),
            text_revision,
            from_qstring(text),
        ))
    }
}
