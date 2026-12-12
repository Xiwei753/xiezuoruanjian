//! 星图图元（graph / 节点 / 边）的 `AppBackend` 领域方法。
//!
//! 从 `starmap_backend.rs` 拆出：图的读取、节点与边的增删改属于同一组图元操作。
//! 布局算法本身在 `crate::starmap_view`（Linux 平台端），Core 只保存节点坐标。

use super::*;
use writer_core::api::types::{
    CreateStarMapChildEmbedResultDto, StarMapEdgeDto, StarMapEmbedDto, StarMapNodeDto,
};
use writer_core::api::WriterCoreApi;
use writer_core::search::extractor;
use writer_core::search::SearchIndexUpdate;

/// 位置与拖动轨迹不进入搜索条目。移动后不要让 Qt 再读取整张图并重建该条目。
fn patch_only_moves_position(patch: &str) -> bool {
    let Ok(serde_json::Value::Object(fields)) = serde_json::from_str(patch) else {
        return false;
    };
    fields
        .get("position")
        .is_some_and(serde_json::Value::is_object)
        && fields.keys().all(|key| {
            matches!(
                key.as_str(),
                "position" | "trajectory" | "expectedRevision" | "expectedDefinitionRevision"
            )
        })
}

fn node_search_content(node: &StarMapNodeDto) -> String {
    let content =
        match writer_core::starmap::semantic::StarMapNodeContent::try_from(node.content.clone()) {
            Ok(content) => content,
            Err(error) => {
                log::warn!(
                    "starmap node {} content is invalid for search indexing: {}",
                    node.id,
                    error
                );
                writer_core::starmap::semantic::StarMapNodeContent::Empty
            }
        };
    let mut parts = Vec::new();
    let text = content.search_text();
    if !text.is_empty() {
        parts.push(text);
    }
    parts.join(" ")
}

fn node_search_update(
    core: &WriterCoreApi,
    starmap_id: &str,
    node_id: &str,
) -> Option<SearchIndexUpdate> {
    let project_scope = AppBackend::starmap_project_scope(core, starmap_id)?;
    let graph = core.get_starmap_graph(starmap_id).ok()?;
    let node = graph.nodes.iter().find(|node| node.id == node_id)?;
    let entry = extractor::extract_starmap_node_entry(
        starmap_id,
        node_id,
        project_scope.as_deref(),
        &node.title,
        &node_search_content(node),
    );
    Some(AppBackend::search_upsert_from_entry(entry))
}

fn edge_search_update(
    core: &WriterCoreApi,
    starmap_id: &str,
    edge_id: &str,
) -> Option<SearchIndexUpdate> {
    let project_scope = AppBackend::starmap_project_scope(core, starmap_id)?;
    let graph = core.get_starmap_graph(starmap_id).ok()?;
    let edge = graph.edges.iter().find(|edge| edge.id == edge_id)?;
    let entry = extractor::extract_starmap_edge_entry(
        starmap_id,
        edge_id,
        project_scope.as_deref(),
        edge.label.as_deref().unwrap_or(""),
    );
    Some(AppBackend::search_upsert_from_entry(entry))
}

fn embed_search_update(
    core: &WriterCoreApi,
    starmap_id: &str,
    instance_id: &str,
) -> Option<SearchIndexUpdate> {
    let project_scope = AppBackend::starmap_project_scope(core, starmap_id)?;
    let graph = core.get_starmap_graph(starmap_id).ok()?;
    let embed = graph
        .embeds
        .iter()
        .find(|embed| embed.instance_id == instance_id)?;
    let entry = extractor::extract_starmap_embed_entry(
        starmap_id,
        instance_id,
        project_scope.as_deref(),
        embed.label.as_deref().unwrap_or(""),
    );
    Some(AppBackend::search_upsert_from_entry(entry))
}

#[allow(dead_code)]
impl AppBackend {
    // AppBackend::create_starmap_node_json
    pub(crate) fn create_starmap_node_json(
        &mut self,
        starmap_id: QString,
        title: QString,
        kind: QString,
        body: QString,
        x: f64,
        y: f64,
    ) -> QString {
        let sid = starmap_id.to_string();
        let t = title.to_string();
        let k = kind.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) if body.is_empty() => {
                starmap_bridge::create_starmap_node(core, &sid, &t, &k, x, y)
            }
            Some(core) => starmap_bridge::create_starmap_node_with_content(
                core,
                &sid,
                &t,
                &k,
                &body.to_string(),
                (x, y),
            ),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let node_id = serde_json::from_value::<StarMapNodeDto>(data)
                .ok()
                .map(|node| node.id);
            let updates = match (core.as_ref(), node_id.as_deref()) {
                (Some(core), Some(node_id)) => {
                    node_search_update(core, &sid, node_id).map(|update| vec![update])
                }
                _ => None,
            };
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::update_starmap_node_json
    pub(crate) fn update_starmap_node_json(
        &mut self,
        starmap_id: QString,
        node_id: QString,
        patch_json: QString,
    ) -> QString {
        let sid = starmap_id.to_string();
        let nid = node_id.to_string();
        let p = patch_json.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::update_starmap_node(core, &sid, &nid, &p),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if !patch_only_moves_position(&p) && Self::starmap_mutation_succeeded(&raw) {
            let updates = core
                .as_ref()
                .and_then(|core| node_search_update(core, &sid, &nid).map(|update| vec![update]));
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::delete_starmap_node_json
    pub(crate) fn delete_starmap_node_json(
        &mut self,
        starmap_id: QString,
        node_id: QString,
        expected_revision: u64,
    ) -> QString {
        let sid = starmap_id.to_string();
        let nid = node_id.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => {
                starmap_bridge::delete_starmap_node(core, &sid, &nid, Some(expected_revision))
            }
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if Self::starmap_mutation_succeeded(&raw) {
            self.submit_search_updates(vec![Self::search_delete_update(format!(
                "starmap_node:{}:{}",
                sid, nid
            ))]);
        }
        raw.into()
    }

    // AppBackend::resolve_starmap_path_json
    /// 按 `root starmap + 路径段` 解析当前层星图（无级星图套星图的加载入口）。
    pub(crate) fn resolve_starmap_path_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QString {
        let root = root_starmap_id.to_string();
        let segs = segments_json.to_string();
        if let Some(core) = self.core_api() {
            starmap_bridge::resolve_starmap_path(&core, &root, &segs).into()
        } else {
            crate::backend::json_utils::envelope_error_json(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .into()
        }
    }

    // AppBackend::resolve_starmap_path
    #[allow(dead_code)]
    pub(crate) fn resolve_starmap_path(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QJsonObject {
        let raw = self
            .resolve_starmap_path_json(root_starmap_id, segments_json)
            .to_string();
        qjson_object_from_json(&raw)
    }

    // -------------------------------------------------------------------------
    // 星图导航路由（独立画布）— Issue #902 / #929
    // -------------------------------------------------------------------------

    // AppBackend::resolve_starmap_navigation_json
    /// 按 root + segments 定位当前活动画布（独立画布协议，Core 是路由唯一真相）。
    pub(crate) fn resolve_starmap_navigation_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QString {
        let root = root_starmap_id.to_string();
        let segs = segments_json.to_string();
        if let Some(core) = self.core_api() {
            starmap_bridge::resolve_starmap_navigation(&core, &root, &segs).into()
        } else {
            crate::backend::json_utils::envelope_error_json(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .into()
        }
    }

    pub(crate) fn project_ancestor_starmap_edges(
        &self,
        root: QString,
        segments: QString,
    ) -> QString {
        match self.core_api() {
            Some(core) => starmap_bridge::project_ancestor_starmap_edges(
                &core,
                &root.to_string(),
                &segments.to_string(),
            )
            .into(),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            )
            .into(),
        }
    }

    // AppBackend::resolve_starmap_navigation
    #[allow(dead_code)]
    pub(crate) fn resolve_starmap_navigation(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
    ) -> QJsonObject {
        let raw = self
            .resolve_starmap_navigation_json(root_starmap_id, segments_json)
            .to_string();
        qjson_object_from_json(&raw)
    }

    // AppBackend::enter_starmap_embed_json
    /// 从当前 route 追加一个 Embed 段进入子画布，返回 EnterStarmapResultDto。
    pub(crate) fn enter_starmap_embed_json(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
        instance_id: QString,
    ) -> QString {
        let root = root_starmap_id.to_string();
        let segs = segments_json.to_string();
        let iid = instance_id.to_string();
        if let Some(core) = self.core_api() {
            starmap_bridge::enter_starmap_embed(&core, &root, &segs, &iid).into()
        } else {
            crate::backend::json_utils::envelope_error_json(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .into()
        }
    }

    // AppBackend::enter_starmap_embed
    pub(crate) fn enter_starmap_embed(
        &self,
        root_starmap_id: QString,
        segments_json: QString,
        instance_id: QString,
    ) -> QJsonObject {
        let raw = self
            .enter_starmap_embed_json(root_starmap_id, segments_json, instance_id)
            .to_string();
        qjson_object_from_json(&raw)
    }

    // AppBackend::exit_starmap_canvas_json
    /// 弹出 route 最后一个段回到父画布（纯路径操作）。
    pub(crate) fn exit_starmap_canvas_json(&self, route_json: QString) -> QString {
        let route = route_json.to_string();
        if let Some(core) = self.core_api() {
            starmap_bridge::exit_starmap_canvas(&core, &route).into()
        } else {
            crate::backend::json_utils::envelope_error_json(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .into()
        }
    }

    // AppBackend::exit_starmap_canvas
    pub(crate) fn exit_starmap_canvas(&self, route_json: QString) -> QJsonObject {
        let raw = self.exit_starmap_canvas_json(route_json).to_string();
        qjson_object_from_json(&raw)
    }

    // AppBackend::plan_cross_layer_connection_json
    /// 跨层连线宿主规划：两条从同一根星图出发的绝对端点路径交给 Core，
    /// 返回宿主星图、宿主 Scene 路径和两条相对宿主的端点路径。
    pub(crate) fn plan_cross_layer_connection_json(
        &self,
        from_path_json: QString,
        to_path_json: QString,
    ) -> QString {
        let fp = from_path_json.to_string();
        let tp = to_path_json.to_string();
        if let Some(core) = self.core_api() {
            starmap_bridge::plan_cross_layer_connection(&core, &fp, &tp).into()
        } else {
            crate::backend::json_utils::envelope_error_json(writer_core::api::WriterError::Other(
                "core api not available".to_string(),
            ))
            .into()
        }
    }

    // AppBackend::plan_cross_layer_connection
    pub(crate) fn plan_cross_layer_connection(
        &self,
        from_path_json: QString,
        to_path_json: QString,
    ) -> QJsonObject {
        let raw = self
            .plan_cross_layer_connection_json(from_path_json, to_path_json)
            .to_string();
        qjson_object_from_json(&raw)
    }

    // AppBackend::create_starmap_edge_json
    pub(crate) fn create_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        from_node_id: QString,
        to_node_id: QString,
        kind: QString,
        label: QString,
    ) -> QString {
        let sid = starmap_id.to_string();
        let from_id = from_node_id.to_string();
        let to_id = to_node_id.to_string();
        let k = kind.to_string();
        let l = label.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::create_starmap_edge(core, &sid, &from_id, &to_id, &k, &l),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let edge_id = serde_json::from_value::<StarMapEdgeDto>(data)
                .ok()
                .map(|edge| edge.id);
            let updates = match (core.as_ref(), edge_id.as_deref()) {
                (Some(core), Some(edge_id)) => {
                    edge_search_update(core, &sid, edge_id).map(|update| vec![update])
                }
                _ => None,
            };
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::create_starmap_edge_with_paths_json
    pub(crate) fn create_starmap_edge_with_paths_json(
        &mut self,
        starmap_id: QString,
        from_path_json: QString,
        to_path_json: QString,
        kind: QString,
        label: QString,
        reserved_id: QString,
    ) -> QString {
        let sid = starmap_id.to_string();
        let fp = from_path_json.to_string();
        let tp = to_path_json.to_string();
        let k = kind.to_string();
        let l = label.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::create_starmap_edge_with_paths_id(
                core,
                &sid,
                &fp,
                &tp,
                &k,
                &l,
                &reserved_id.to_string(),
            ),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let edge_id = serde_json::from_value::<StarMapEdgeDto>(data)
                .ok()
                .map(|edge| edge.id);
            let updates = match (core.as_ref(), edge_id.as_deref()) {
                (Some(core), Some(edge_id)) => {
                    edge_search_update(core, &sid, edge_id).map(|update| vec![update])
                }
                _ => None,
            };
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::update_starmap_edge_json
    pub(crate) fn update_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        edge_id: QString,
        patch_json: QString,
    ) -> QString {
        let sid = starmap_id.to_string();
        let eid = edge_id.to_string();
        let p = patch_json.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::update_starmap_edge(core, &sid, &eid, &p),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if Self::starmap_mutation_succeeded(&raw) {
            let updates = core
                .as_ref()
                .and_then(|core| edge_search_update(core, &sid, &eid).map(|update| vec![update]));
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::delete_starmap_edge_json
    pub(crate) fn delete_starmap_edge_json(
        &mut self,
        starmap_id: QString,
        edge_id: QString,
        expected_revision: u64,
    ) -> QString {
        let sid = starmap_id.to_string();
        let eid = edge_id.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => {
                starmap_bridge::delete_starmap_edge(core, &sid, &eid, Some(expected_revision))
            }
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if Self::starmap_mutation_succeeded(&raw) {
            self.submit_search_updates(vec![Self::search_delete_update(format!(
                "starmap_edge:{}:{}",
                sid, eid
            ))]);
        }
        raw.into()
    }

    // -------------------------------------------------------------------------
    // 星图子星图嵌入（embed）— Embed 是图元，放在 graph.rs
    // -------------------------------------------------------------------------

    // AppBackend::create_starmap_embed_json
    pub(crate) fn create_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        target_starmap_id: QString,
        label: QString,
        x: f64,
        y: f64,
    ) -> QString {
        let sid = starmap_id.to_string();
        let tid = target_starmap_id.to_string();
        let l = label.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::create_starmap_embed(core, &sid, &tid, &l, x, y),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let instance_id = serde_json::from_value::<StarMapEmbedDto>(data)
                .ok()
                .map(|embed| embed.instance_id);
            let updates = match (core.as_ref(), instance_id.as_deref()) {
                (Some(core), Some(instance_id)) => {
                    embed_search_update(core, &sid, instance_id).map(|update| vec![update])
                }
                _ => None,
            };
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::update_starmap_embed_json
    pub(crate) fn update_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
        patch_json: QString,
    ) -> QString {
        let sid = starmap_id.to_string();
        let iid = instance_id.to_string();
        let p = patch_json.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::update_starmap_embed(core, &sid, &iid, &p),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if !patch_only_moves_position(&p) && Self::starmap_mutation_succeeded(&raw) {
            let updates = core
                .as_ref()
                .and_then(|core| embed_search_update(core, &sid, &iid).map(|update| vec![update]));
            self.finish_starmap_search_update(&sid, updates);
        }
        raw.into()
    }

    // AppBackend::embed_existing_starmap_json
    // Issue #1014 星图首页拖放：把已存在的源根星图嵌入宿主根星图。
    pub(crate) fn embed_existing_starmap_json(
        &mut self,
        host_starmap_id: QString,
        child_starmap_id: QString,
        x: f64,
        y: f64,
    ) -> QString {
        let hid = host_starmap_id.to_string();
        let cid = child_starmap_id.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::embed_existing_starmap(core, &hid, &cid, x, y),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let instance_id = serde_json::from_value::<StarMapEmbedDto>(data)
                .ok()
                .map(|embed| embed.instance_id);
            let updates = match (core.as_ref(), instance_id.as_deref()) {
                (Some(core), Some(instance_id)) => {
                    embed_search_update(core, &hid, instance_id).map(|update| vec![update])
                }
                _ => None,
            };
            self.finish_starmap_search_update(&hid, updates);
        }
        raw.into()
    }

    // AppBackend::create_starmap_child_embed_json
    // 原子创建子星图并嵌入父图（Issue #805 评论 5907045450 第 5 部分）。
    // 替代 QML 侧 create_starmap -> create_starmap_embed -> 失败时 delete_starmap 拼接。
    pub(crate) fn create_starmap_child_embed_json(
        &mut self,
        host_starmap_id: QString,
        title: QString,
        x: f64,
        y: f64,
    ) -> QString {
        let hid = host_starmap_id.to_string();
        let t = title.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => starmap_bridge::create_starmap_child_embed(core, &hid, &t, x, y),
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if let Some(data) = Self::starmap_mutation_data(&raw) {
            let result = serde_json::from_value::<CreateStarMapChildEmbedResultDto>(data).ok();
            let updates = match (core.as_ref(), result) {
                (Some(core), Some(result)) => {
                    Self::starmap_project_scope(core, &hid).map(|host_scope| {
                        vec![
                            Self::search_upsert_from_entry(extractor::extract_starmap_title_entry(
                                &result.starmap.starmap_id,
                                result.starmap.project_id.as_deref(),
                                &result.starmap.title,
                            )),
                            Self::search_upsert_from_entry(extractor::extract_starmap_embed_entry(
                                &hid,
                                &result.embed.instance_id,
                                host_scope.as_deref(),
                                result.embed.label.as_deref().unwrap_or(""),
                            )),
                        ]
                    })
                }
                _ => None,
            };
            if updates.is_some() {
                self.finish_starmap_search_update(&hid, updates);
            } else {
                // 子星图结果无法解析时只能完整重建，确保新星图标题与 Embed 都可见。
                log::warn!(
                    "create_starmap_child_embed succeeded but response could not be indexed; falling back to full search rebuild"
                );
                self.search_bridge().rebuild_all();
            }
        }
        raw.into()
    }

    // AppBackend::delete_starmap_embed_json
    pub(crate) fn delete_starmap_embed_json(
        &mut self,
        starmap_id: QString,
        instance_id: QString,
        expected_revision: u64,
    ) -> QString {
        let sid = starmap_id.to_string();
        let iid = instance_id.to_string();
        let core = self.core_api();
        let raw = match core.as_ref() {
            Some(core) => {
                starmap_bridge::delete_starmap_embed(core, &sid, &iid, Some(expected_revision))
            }
            None => crate::backend::json_utils::envelope_error_json(
                writer_core::api::WriterError::Other("core api not available".to_string()),
            ),
        };
        if Self::starmap_mutation_succeeded(&raw) {
            self.submit_search_updates(vec![Self::search_delete_update(format!(
                "starmap_embed:{}:{}",
                sid, iid
            ))]);
        }
        raw.into()
    }
}

#[cfg(test)]
mod position_patch_tests {
    use super::patch_only_moves_position;

    #[test]
    fn only_position_updates_skip_the_qt_search_refresh() {
        assert!(patch_only_moves_position(
            r#"{"position":{"x":1,"y":2},"trajectory":[],"expectedRevision":4}"#,
        ));
        for patch in [
            r#"{"position":{"x":1,"y":2},"title":"新标题"}"#,
            r#"{"position":{"x":1,"y":2},"label":"新入口"}"#,
            r#"{"position":null}"#,
            r#"{"expectedRevision":4}"#,
        ] {
            assert!(!patch_only_moves_position(patch), "{patch}");
        }
    }
}
