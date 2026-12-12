//! 对象贡献事件的业务层记录器。
//!
//! 所有星图/注释写操作在 Core 持久化成功后调用这里。调用点不自行拼统计
//! 数字，也不允许平台端上报 actor；actor/entrypoint 来自当前业务入口的
//! [`MutationContext`]。事件先写入 pending journal，再追加到正式分区；
//! 记录失败会作为业务 API 错误返回，不再静默丢失来源。业务写入失败时不会
//! 留下任何事件。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::api::service::WriterCoreApi;
use crate::starmap::semantic::StarMapNodeContent;
use crate::starmap::types::{StarMapAssetKind, StarMapGraph, StarMapNodeDefinition};
use crate::starmap::StarMapMeta;
use crate::writing_stats::contribution::{
    current_mutation_context, ContributionEvent, ContributionObjectSnapshot,
    ContributionObjectType, ContributionOperation, CurrentTextSnapshot, MutationContext,
};
use crate::writing_stats::starmap_proof::{
    StarMapProofBaseline, StarMapProofDelta, StarMapProofTrajectorySample,
};

thread_local! {
    static ACTIVE_BATCH: RefCell<Option<ActiveBatch>> = const { RefCell::new(None) };
}

/// 一批业务事务内共享的事件与星图基线状态。
#[derive(Default)]
struct ActiveBatch {
    events: Vec<ContributionEvent>,
    starmap: StarmapBatchState,
}

/// 一批业务事务内共享的星图基线状态。
#[derive(Default)]
struct StarmapBatchState {
    /// 本批开始时（尚未改动磁盘）的完整星图快照，按 starmap_id 保存第一次事实。
    snapshots: HashMap<String, StarMapBatchSnapshot>,
    /// 本批已经产生过基线的星图；后续对象事件复用，不再克隆整图。
    baselined: HashSet<String>,
}

/// 一次星图写操作开始时的真实状态，供本批第一个证明事件生成基线，避免
/// 删除/解绑之后再去磁盘读一个已经不存在的对象。
#[derive(Clone)]
pub(crate) struct StarMapBatchSnapshot {
    pub meta: Option<StarMapMeta>,
    pub graph: StarMapGraph,
    pub root_starmap_ids: Vec<String>,
}

/// 一次业务事务内的来源事件批次。成功提交时整批写入 pending journal；
/// 业务返回错误时 [`Drop`] 丢弃，绝不留下假事件。
pub(crate) struct ContributionBatch {
    owns_batch: bool,
}

impl Drop for ContributionBatch {
    fn drop(&mut self) {
        if self.owns_batch {
            ACTIVE_BATCH.with(|slot| {
                slot.borrow_mut().take();
            });
        }
    }
}

impl WriterCoreApi {
    /// 记录操作开始前的真实星图快照（meta + 完整图 + 根列表）。
    ///
    /// 删除、解绑、改主图这些操作完成后对象可能已不存在；证明基线必须来自
    /// 这里，不能在记录事件时重新读盘。
    pub(crate) fn register_starmap_batch_snapshot(
        &self,
        starmap_id: &str,
        meta: Option<&StarMapMeta>,
        graph: &StarMapGraph,
        root_starmap_ids: &[String],
    ) {
        ACTIVE_BATCH.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(batch) = slot.as_mut() else {
                log::error!(
                    "starmap batch snapshot for {starmap_id} registered without an active contribution batch"
                );
                return;
            };
            // 第一次登记的 before 才是本批事实；同批后续登记不能覆盖它。
            batch.starmap.snapshots.entry(starmap_id.to_string()).or_insert_with(|| {
                StarMapBatchSnapshot {
                    meta: meta.cloned(),
                    graph: graph.clone(),
                    root_starmap_ids: root_starmap_ids.to_vec(),
                }
            });
        });
    }

    pub(crate) fn begin_contribution_batch(&self) -> ContributionBatch {
        let owns_batch = ACTIVE_BATCH.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_some() {
                false
            } else {
                *slot = Some(ActiveBatch::default());
                true
            }
        });
        ContributionBatch { owns_batch }
    }

    pub(crate) fn commit_contribution_batch(
        &self,
        batch: &mut ContributionBatch,
    ) -> super::ApiResult<()> {
        if !batch.owns_batch {
            return Ok(());
        }
        batch.owns_batch = false;
        let active = ACTIVE_BATCH
            .with(|slot| slot.borrow_mut().take())
            .ok_or_else(|| {
                super::WriterError::Other(
                    "contribution batch missing while committing; no events written".into(),
                )
            })?;
        self.record_contribution_events(active.events)
    }

    pub(crate) fn record_contribution_event(
        &self,
        project_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        container_id: Option<String>,
        before: Option<ContributionObjectSnapshot>,
        after: Option<ContributionObjectSnapshot>,
    ) -> super::ApiResult<()> {
        let context = current_mutation_context();
        self.record_contribution_event_with_context(
            &context,
            project_id,
            object_type,
            object_id,
            operation,
            container_id,
            before,
            after,
        )
    }

    /// 同一业务事务里的多个对象变更必须共享事务 ID。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_contribution_event_with_context(
        &self,
        context: &MutationContext,
        project_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        container_id: Option<String>,
        before: Option<ContributionObjectSnapshot>,
        after: Option<ContributionObjectSnapshot>,
    ) -> super::ApiResult<()> {
        self.record_contribution_event_with_context_and_delta(
            context,
            project_id,
            object_type,
            object_id,
            operation,
            container_id,
            before,
            after,
            None,
        )
    }

    /// 记录一条对象事件，并可附带星图回放增量。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_contribution_event_with_context_and_delta(
        &self,
        context: &MutationContext,
        project_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        container_id: Option<String>,
        before: Option<ContributionObjectSnapshot>,
        after: Option<ContributionObjectSnapshot>,
        replay_delta: Option<StarMapProofDelta>,
    ) -> super::ApiResult<()> {
        let mut event = ContributionEvent::new(
            context,
            project_id,
            object_type,
            object_id,
            operation,
            container_id,
            before,
            after,
        );
        let batched = ACTIVE_BATCH.with(|slot| slot.borrow().is_some());
        if batched {
            let order = ACTIVE_BATCH.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .map(|batch| {
                        u32::try_from(
                            batch
                                .events
                                .iter()
                                .filter(|event| event.replay_delta.is_some())
                                .count(),
                        )
                        .unwrap_or(u32::MAX)
                    })
                    .unwrap_or(0)
            });
            if let Some(delta) = replay_delta {
                event.attach_replay(delta, Some(order));
            }
            ACTIVE_BATCH.with(|slot| {
                if let Some(batch) = slot.borrow_mut().as_mut() {
                    batch.events.push(event);
                }
            });
            return Ok(());
        }
        if let Some(delta) = replay_delta {
            event.attach_replay(delta, Some(0));
        }
        self.record_contribution_events(vec![event])
    }

    pub(crate) fn record_contribution_events(
        &self,
        events: Vec<ContributionEvent>,
    ) -> super::ApiResult<()> {
        if events.is_empty() {
            return Ok(());
        }
        if crate::writing_stats::contribution_transaction::queue_active_events(events.clone()) {
            return Ok(());
        }
        self.core_write()
            .get_stats_api()
            .record_contribution_events(events)
            .map(|_| ())
            .map_err(Into::into)
    }

    pub(crate) fn begin_starmap_contribution_transaction(
        &self,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin_deferred(
            &self.app_data_root,
        )
        .map_err(Into::into)
    }

    pub(crate) fn begin_starmaps_contribution_transaction(
        &self,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin_deferred(
            &self.app_data_root,
        )
        .map_err(Into::into)
    }

    /// 子星图创建来源事务。
    ///
    /// 在写任何宿主文件前调用：子图 meta/index、宿主 Embed/graph meta、全局
    /// index、素材库 entry/cache 和同步状态都进入同一份恢复清单。
    pub(crate) fn begin_starmap_child_embed_contribution_transaction(
        &self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        embed_instance_id: &str,
        library_entry_id: &str,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        let starmaps = self.app_data_root.join("starmaps");
        let host_embed_path =
            self.app_data_root
                .join(crate::starmap::package_storage::embed_rel_path(
                    host_starmap_id,
                    embed_instance_id,
                ));
        let host_graph_meta_path =
            self.app_data_root
                .join(crate::starmap::package_storage::graph_meta_rel_path(
                    host_starmap_id,
                ));
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin(
            &self.app_data_root,
            vec![
                starmaps.join(child_starmap_id),
                starmaps.join(format!("{child_starmap_id}.meta.json")),
                starmaps.join("index.json"),
                crate::starmap::library::library_entry_abs_path(
                    &self.app_data_root,
                    library_entry_id,
                ),
                crate::starmap::library::library_index_abs_path(&self.app_data_root),
                self.app_data_root.join("app-meta/sync/state.local.json"),
                host_embed_path,
                host_graph_meta_path,
            ],
        )
        .map_err(Into::into)
    }

    pub(crate) fn begin_starmap_creation_contribution_transaction(
        &self,
        starmap_id: &str,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        let starmaps = self.app_data_root.join("starmaps");
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin(
            &self.app_data_root,
            vec![
                starmaps.join(starmap_id),
                starmaps.join(format!("{starmap_id}.meta.json")),
                starmaps.join("index.json"),
                self.app_data_root.join("app-meta/sync/state.local.json"),
            ],
        )
        .map_err(Into::into)
    }

    /// 删除星图会在事务提交前物理移除 graph 目录，因此必须在删除前把
    /// 将被删除的路径登记到预备事务里，不能依赖 flush 时的 dirty 文件列表。
    pub(crate) fn begin_starmap_delete_contribution_transaction(
        &self,
        starmap_id: &str,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        let starmaps = self.app_data_root.join("starmaps");
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin(
            &self.app_data_root,
            vec![
                starmaps.join(starmap_id),
                starmaps.join(format!("{starmap_id}.meta.json")),
                starmaps.join("index.json"),
                self.app_data_root.join("app-meta/sync/state.local.json"),
            ],
        )
        .map_err(Into::into)
    }

    pub(crate) fn begin_annotation_contribution_transaction(
        &self,
        project_id: &str,
    ) -> super::ApiResult<crate::writing_stats::contribution_transaction::ContributionTransaction>
    {
        crate::writing_stats::contribution_transaction::ContributionTransaction::begin_with_project_root(
            &self.app_data_root,
            vec![self.projects_root.join(project_id).join("annotations")],
            &self.projects_root.join(project_id),
        )
        .map_err(Into::into)
    }

    /// 从星图当前快照生成对象来源快照；不存在返回 `None`（删除后）。
    pub(crate) fn starmap_object_snapshot(
        graph: &StarMapGraph,
        object_type: ContributionObjectType,
        object_id: &str,
    ) -> Option<ContributionObjectSnapshot> {
        match object_type {
            ContributionObjectType::StarMapNode => graph
                .nodes
                .iter()
                .find(|node| node.id == object_id)
                .map(|node| {
                    ContributionObjectSnapshot::text(
                        node.updated_at.to_string(),
                        node.title.clone(),
                        Self::node_contributing_text(&node.title, &node.content),
                    )
                }),
            ContributionObjectType::StarMapEdge => graph
                .edges
                .iter()
                .find(|edge| edge.id == object_id)
                .map(|edge| {
                    ContributionObjectSnapshot::object(
                        edge.updated_at.to_string(),
                        edge.label.clone().unwrap_or_else(|| edge.id.clone()),
                    )
                }),
            ContributionObjectType::StarMapEmbed => graph
                .embeds
                .iter()
                .find(|embed| embed.instance_id == object_id)
                .map(|embed| {
                    ContributionObjectSnapshot::object(
                        embed.updated_at.to_string(),
                        embed
                            .label
                            .clone()
                            .unwrap_or_else(|| embed.instance_id.clone()),
                    )
                }),
            ContributionObjectType::StarMapLink => graph
                .links
                .iter()
                .find(|link| link.link_id == object_id)
                .map(|link| {
                    ContributionObjectSnapshot::object(
                        link.updated_at.to_string(),
                        link.label.clone().unwrap_or_else(|| link.link_id.clone()),
                    )
                }),
            _ => None,
        }
    }

    pub(crate) fn starmap_meta_snapshot(meta: &StarMapMeta) -> ContributionObjectSnapshot {
        ContributionObjectSnapshot::object(meta.updated_at.to_string(), meta.title.clone())
    }

    /// 记录一次星图对象写入。`before`/`after` 是同一对象的图快照，
    /// 节点文本差异由 [`ContributionEvent::new`] 计算；同时保存完整对象增量
    /// 供星图手写证明回放。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_starmap_object_with_context(
        &self,
        context: &MutationContext,
        project_id: Option<&str>,
        starmap_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        before_graph: Option<&StarMapGraph>,
        after_graph: Option<&StarMapGraph>,
    ) -> super::ApiResult<()> {
        self.record_starmap_object_with_context_and_trajectory(
            context,
            project_id,
            starmap_id,
            object_type,
            object_id,
            operation,
            before_graph,
            after_graph,
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_starmap_object_with_context_and_trajectory(
        &self,
        context: &MutationContext,
        project_id: Option<&str>,
        starmap_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        before_graph: Option<&StarMapGraph>,
        after_graph: Option<&StarMapGraph>,
        trajectory: &[StarMapProofTrajectorySample],
    ) -> super::ApiResult<()> {
        let before = before_graph
            .and_then(|graph| Self::starmap_object_snapshot(graph, object_type, object_id));
        let after = after_graph
            .and_then(|graph| Self::starmap_object_snapshot(graph, object_type, object_id));
        let revision = match after.as_ref() {
            Some(snapshot) => snapshot.version.parse::<u64>().map_err(|error| {
                super::WriterError::Other(format!(
                    "invalid starmap object version for {object_type:?} {object_id}: {:?}: {error}",
                    snapshot.version
                ))
            })?,
            None => 0,
        };
        let mut delta = StarMapProofDelta::for_object(
            starmap_id,
            object_type,
            object_id,
            operation,
            before_graph,
            after_graph,
        )
        .with_trajectory(trajectory.to_vec());
        if let Some(baseline) = self.starmap_replay_baseline(starmap_id)? {
            delta = delta.with_baseline(baseline);
        }
        let result = self.record_contribution_event_with_context_and_delta(
            context,
            project_id.unwrap_or_default(),
            object_type,
            object_id,
            operation,
            Some(starmap_id.to_string()),
            before,
            after,
            Some(delta),
        );
        if result.is_ok() {
            if let Err(error) = crate::storage::workspace_events::append_event(
                &self.app_data_root,
                "starmap",
                starmap_id,
                object_type.as_str(),
                object_id,
                revision,
            ) {
                log::warn!("failed to append workspace change event: {error}");
            }
        }
        result
    }

    /// 记录星图元数据操作（创建/重命名/删除/绑定项目等）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_starmap_meta_with_context(
        &self,
        context: &MutationContext,
        project_id: Option<&str>,
        starmap_id: &str,
        operation: ContributionOperation,
        before: Option<&StarMapMeta>,
        after: Option<&StarMapMeta>,
        roots_after: Option<Vec<String>>,
    ) -> super::ApiResult<()> {
        let before_snapshot = before.map(Self::starmap_meta_snapshot);
        let after_snapshot = after.map(Self::starmap_meta_snapshot);
        let mut delta = StarMapProofDelta::for_meta(starmap_id, operation, before, after);
        if let Some(roots) = roots_after {
            delta = delta.with_roots_after(roots);
        }
        if operation == ContributionOperation::Create {
            // 新星图从空白开始：位置 0 的空基线同时充当“已开始记录”标记，
            // 之后的普通写操作不会再误判为旧星图而补历史基线。
            let graph = StarMapGraph {
                starmap_id: starmap_id.to_string(),
                ..StarMapGraph::default()
            };
            delta = delta.with_baseline(StarMapProofBaseline {
                meta: None,
                graph,
                root_starmap_ids: Vec::new(),
                history_complete: true,
            });
        } else if let Some(baseline) = self.starmap_replay_baseline(starmap_id)? {
            delta = delta.with_baseline(baseline);
        }
        self.record_contribution_event_with_context_and_delta(
            context,
            project_id.unwrap_or_default(),
            ContributionObjectType::StarMap,
            starmap_id,
            operation,
            None,
            before_snapshot,
            after_snapshot,
            Some(delta),
        )
    }

    /// 本批第一个证明事件是否需要基线；已存在可用检查点时不伪造基线。
    pub(super) fn starmap_baseline_needed(&self, starmap_id: &str) -> super::ApiResult<bool> {
        if starmap_created_in_active_batch(starmap_id) {
            return Ok(false);
        }
        let already_baselined = ACTIVE_BATCH.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|batch| batch.starmap.baselined.contains(starmap_id))
        });
        if already_baselined {
            return Ok(false);
        }
        let device_id = self
            .core_write()
            .get_stats_api()
            .contribution_store()
            .resolve_origin_device_id()?;
        // 不把“文件存在”当成可用历史：按索引/快照/旧 JSONL 的实际读取
        // 结果判断，读不出来就报错而不是伪造基线。
        if crate::writing_stats::starmap_checkpoint::has_starmap_checkpoints(
            &self.app_data_root,
            &device_id,
            starmap_id,
        )? {
            ACTIVE_BATCH.with(|slot| {
                if let Some(batch) = slot.borrow_mut().as_mut() {
                    batch.starmap.baselined.insert(starmap_id.to_string());
                }
            });
            return Ok(false);
        }
        Ok(true)
    }

    fn mark_starmap_baselined(&self, starmap_id: &str) {
        ACTIVE_BATCH.with(|slot| {
            if let Some(batch) = slot.borrow_mut().as_mut() {
                batch.starmap.baselined.insert(starmap_id.to_string());
            }
        });
    }

    /// 生成基线时把快照移出批次状态；每份快照只使用一次。
    fn take_starmap_batch_snapshot(&self, starmap_id: &str) -> Option<StarMapBatchSnapshot> {
        ACTIVE_BATCH.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|batch| batch.starmap.snapshots.remove(starmap_id))
        })
    }

    /// 旧星图第一次进入回放账本时，把操作开始前登记的 before 快照移动为基线。
    ///
    /// 事件记录阶段不再读盘：删除/解绑/改主图之后磁盘已经是 after，读回来
    /// 的不是事实。所有真实写入口都必须在磁盘未改动前登记快照。
    fn starmap_replay_baseline(
        &self,
        starmap_id: &str,
    ) -> super::ApiResult<Option<StarMapProofBaseline>> {
        if !self.starmap_baseline_needed(starmap_id)? {
            return Ok(None);
        }
        let Some(snapshot) = self.take_starmap_batch_snapshot(starmap_id) else {
            return Err(super::WriterError::Other(format!(
                "starmap {starmap_id} proof baseline requires a pre-operation snapshot"
            )));
        };
        self.mark_starmap_baselined(starmap_id);
        Ok(Some(StarMapProofBaseline {
            meta: snapshot.meta,
            graph: snapshot.graph,
            root_starmap_ids: snapshot.root_starmap_ids,
            history_complete: false,
        }))
    }

    pub(crate) fn record_starmap_object(
        &self,
        project_id: Option<&str>,
        starmap_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        before_graph: Option<&StarMapGraph>,
        after_graph: Option<&StarMapGraph>,
    ) -> super::ApiResult<()> {
        let context = current_mutation_context();
        self.record_starmap_object_with_context(
            &context,
            project_id,
            starmap_id,
            object_type,
            object_id,
            operation,
            before_graph,
            after_graph,
        )
    }

    pub(crate) fn get_starmap_graph_snapshot(
        &self,
        starmap_id: &str,
    ) -> super::ApiResult<StarMapGraph> {
        self.core_write()
            .get_starmap_graph(starmap_id)
            .map_err(Into::into)
    }

    /// 收集当前仍存在的星图节点文字快照。
    ///
    /// 快照包含节点标题和正文，带 project/container/version；统计投影用它
    /// 与事件历史对账，删除或外部改盘的内容不会被错误计入当前保留来源。
    pub(crate) fn collect_current_starmap_texts(
        &self,
        project_id: Option<&str>,
    ) -> super::ApiResult<Vec<CurrentTextSnapshot>> {
        let starmaps = self.list_starmaps()?;
        let mut snapshots = Vec::new();
        for starmap in starmaps {
            let starmap_project = starmap.project_id.clone().unwrap_or_default();
            if project_id.is_some_and(|value| value != starmap_project) {
                continue;
            }
            let Ok(graph) = self.get_starmap_graph(&starmap.starmap_id) else {
                continue;
            };
            for node in graph.nodes {
                let text = dto_node_contributing_text(&node.title, &node.content);
                if text.is_empty() {
                    continue;
                }
                snapshots.push(CurrentTextSnapshot {
                    project_id: starmap_project.clone(),
                    object_type: ContributionObjectType::StarMapNode,
                    object_id: node.id,
                    container_id: Some(starmap.starmap_id.clone()),
                    version: node.updated_at.to_string(),
                    text,
                });
            }
        }
        Ok(snapshots)
    }

    /// 库本体的直接改动以 asset ID 记一次，不附会到任何画布回放。
    pub(crate) fn record_starmap_node_asset(
        &self,
        project_id: Option<&str>,
        asset_id: &str,
        operation: ContributionOperation,
        before: Option<&StarMapNodeDefinition>,
        after: Option<&StarMapNodeDefinition>,
    ) -> super::ApiResult<()> {
        let snapshot = |node: &StarMapNodeDefinition| {
            ContributionObjectSnapshot::text(
                node.revision().to_string(),
                node.title.clone(),
                Self::node_contributing_text(&node.title, &node.content),
            )
        };
        self.record_contribution_event(
            project_id.unwrap_or_default(),
            ContributionObjectType::StarMapNode,
            asset_id,
            operation,
            None,
            before.map(snapshot),
            after.map(snapshot),
        )
    }

    /// 全局贡献以素材本体为单位。库中还未投放、或已移除最后一个实例的
    /// 本体仍然存在；同一本体跨图引用只计一次，按当前库归属过滤。
    pub(crate) fn collect_current_starmap_asset_texts(
        &self,
        project_id: Option<&str>,
    ) -> super::ApiResult<Vec<CurrentTextSnapshot>> {
        let index = crate::starmap::library::load_library_index(&self.app_data_root)?;
        let mut known = HashSet::new();
        let mut snapshots = Vec::new();
        for entry in index.entries {
            if entry.target.kind != StarMapAssetKind::Node
                || !known.insert(entry.target.asset_id.clone())
                || project_id.is_some_and(|project| entry.scope.project_id() != Some(project))
            {
                continue;
            }
            let Some(definition) = crate::starmap::library::load_node_definition(
                &self.app_data_root,
                &entry.target.asset_id,
            )?
            else {
                continue;
            };
            snapshots.push(CurrentTextSnapshot {
                project_id: entry.scope.project_id().unwrap_or_default().to_string(),
                object_type: ContributionObjectType::StarMapNode,
                object_id: entry.target.asset_id,
                container_id: None,
                version: definition.revision().to_string(),
                text: Self::node_contributing_text(&definition.title, &definition.content),
            });
        }
        // 尚未拆出定义的旧画布可能仍保存内联节点；保留已能核对的内容，
        // 不能把旧存量全抹掉，也不能用此回退把其它库归属的素材算进来。
        for starmap in self.list_starmaps()? {
            let starmap_project = starmap.project_id.unwrap_or_default();
            if project_id.is_some_and(|project| project != starmap_project) {
                continue;
            }
            let Ok(graph) = self.get_starmap_graph(&starmap.starmap_id) else {
                continue;
            };
            for node in graph.nodes {
                if known.insert(node.asset_id.clone()) {
                    snapshots.push(CurrentTextSnapshot {
                        project_id: starmap_project.clone(),
                        object_type: ContributionObjectType::StarMapNode,
                        object_id: node.asset_id,
                        container_id: None,
                        version: node.definition_revision.to_string(),
                        text: dto_node_contributing_text(&node.title, &node.content),
                    });
                }
            }
        }
        Ok(snapshots)
    }

    pub(crate) fn node_contributing_text(title: &str, content: &StarMapNodeContent) -> String {
        let mut text = String::new();
        text.push_str(title);
        if let StarMapNodeContent::Inline { summary, body } = content {
            if let Some(summary) = summary {
                text.push('\n');
                text.push_str(summary);
            }
            if let Some(body) = body {
                text.push('\n');
                text.push_str(body);
            }
        }
        text
    }

    /// 注释对象（标签、绑定、锚点、链接）事件。
    pub(crate) fn record_annotation_object(
        &self,
        project_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        before: Option<ContributionObjectSnapshot>,
        after: Option<ContributionObjectSnapshot>,
    ) -> super::ApiResult<()> {
        let context = current_mutation_context();
        self.record_annotation_object_with_context(
            &context,
            project_id,
            object_type,
            object_id,
            operation,
            before,
            after,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_annotation_object_with_context(
        &self,
        context: &MutationContext,
        project_id: &str,
        object_type: ContributionObjectType,
        object_id: &str,
        operation: ContributionOperation,
        before: Option<ContributionObjectSnapshot>,
        after: Option<ContributionObjectSnapshot>,
    ) -> super::ApiResult<()> {
        self.record_contribution_event_with_context(
            context,
            project_id,
            object_type,
            object_id,
            operation,
            None,
            before,
            after,
        )
    }

    pub(crate) fn annotation_snapshot(
        version: impl Into<String>,
        summary: impl Into<String>,
    ) -> ContributionObjectSnapshot {
        ContributionObjectSnapshot::object(version, summary)
    }
}

/// 当前批次的星图创建事件会从空白开始回放，不能再生成“旧图基线”。
fn starmap_created_in_active_batch(starmap_id: &str) -> bool {
    ACTIVE_BATCH.with(|slot| {
        slot.borrow().as_ref().is_some_and(|batch| {
            batch.events.iter().any(|event| {
                event.object_type == ContributionObjectType::StarMap
                    && event.object_id == starmap_id
                    && event.operation == ContributionOperation::Create
            })
        })
    })
}

fn dto_node_contributing_text(
    title: &str,
    content: &crate::api::types::StarMapNodeContentDto,
) -> String {
    let mut text = title.to_string();
    if content.kind != "inline" {
        return text;
    }
    if let Some(summary) = &content.summary {
        text.push('\n');
        text.push_str(summary);
    }
    if let Some(body) = &content.body {
        text.push('\n');
        text.push_str(body);
    }
    text
}
