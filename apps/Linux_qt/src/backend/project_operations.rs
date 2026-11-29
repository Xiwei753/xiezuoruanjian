// =============================================================================
// project_operations.rs — AppBackend 项目/分卷/章节 CRUD 操作
// =============================================================================

use super::*;
use qmetaobject::{QJsonArray, QJsonObject, QJsonValue, QString};
use writer_core::api::{ChangedEntityDto, ChapterMetaDto, ResultEnvelope, VolumeDto, WriterError};
use writer_core::search::{extractor, IndexEntry, SearchIndexAction, SearchIndexUpdate};

fn tree_field<'a>(node: &'a serde_json::Value, key: &str) -> &'a str {
    node.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
}

fn search_upsert(entry: IndexEntry) -> SearchIndexUpdate {
    SearchIndexUpdate {
        action: SearchIndexAction::Upsert,
        object_id: entry.object_id,
        scope: entry.scope,
        title: entry.title,
        body: entry.body,
        target: Some(entry.target),
    }
}

fn search_delete(object_id: String) -> SearchIndexUpdate {
    SearchIndexUpdate {
        action: SearchIndexAction::Delete,
        object_id,
        scope: writer_core::search::SearchScope::All,
        title: String::new(),
        body: String::new(),
        target: None,
    }
}

fn chapter_delete_updates(
    updates: &mut Vec<SearchIndexUpdate>,
    project_id: &str,
    volume_id: &str,
    chapter_id: &str,
) {
    updates.push(search_delete(format!(
        "chapter_title:{project_id}:{volume_id}:{chapter_id}"
    )));
    updates.push(search_delete(format!(
        "chapter_body:{project_id}:{volume_id}:{chapter_id}"
    )));
    updates.push(search_delete(format!(
        "chapter_note:{project_id}:{volume_id}:{chapter_id}"
    )));
}

impl AppBackend {
    pub(crate) fn reconcile_selection_after_tree_reload(&mut self) -> bool {
        let mut had_chapter_deleted = false;
        let Some(api) = self.core_api() else {
            return false;
        };

        if let Some(project_id) = self.selected_project_id.clone() {
            // Issue #1069：读取失败不是“项目被删除”。保留当前选择，只有
            // Ok([]) / 明确不包含时才清空。
            let projects = match api.list_projects() {
                Ok(projects) => projects,
                Err(error) => {
                    crate::backend::app_backend::debug_error_static(
                        "project_operations",
                        "reconcile_list_projects_failed",
                        &format!("keep selected project={project_id}: {error}"),
                    );
                    return false;
                }
            };
            let project_exists = projects.iter().any(|p| p.id == project_id);
            if !project_exists {
                self.selected_project_id = None;
                self.selected_volume_id = None;
                self.clear_editor_state();
                return false;
            }
        }

        if let (Some(project_id), Some(volume_id)) = (
            self.selected_project_id.clone(),
            self.selected_volume_id.clone(),
        ) {
            let volumes = match api.list_volumes(&project_id) {
                Ok(volumes) => volumes,
                Err(error) => {
                    crate::backend::app_backend::debug_error_static(
                        "project_operations",
                        "reconcile_list_volumes_failed",
                        &format!("keep selected volume={volume_id}: {error}"),
                    );
                    return false;
                }
            };
            let volume_exists = volumes.iter().any(|v| v.id == volume_id);
            if !volume_exists {
                self.selected_volume_id = None;
                self.clear_editor_state();
                return false;
            }
        }

        if let (Some(project_id), Some(volume_id), Some(chapter_id)) = (
            self.selected_project_id.clone(),
            self.selected_volume_id.clone(),
            self.selected_chapter_id.clone(),
        ) {
            let chapters = match api.list_chapters(&project_id, &volume_id) {
                Ok(chapters) => chapters,
                Err(error) => {
                    crate::backend::app_backend::debug_error_static(
                        "project_operations",
                        "reconcile_list_chapters_failed",
                        &format!("keep selected chapter={chapter_id}: {error}"),
                    );
                    return false;
                }
            };
            let chapter_exists = chapters.iter().any(|c| c.id == chapter_id);
            if !chapter_exists {
                self.clear_editor_state();
                had_chapter_deleted = true;
            }
        }

        had_chapter_deleted
    }

    pub(crate) fn reload_tree(&mut self) -> Result<(), WriterError> {
        // Issue #1073：树刷新必须整体成功或整体失败。list_projects/卷/章任一
        // 读取失败时保留上一份权威树，并把真实错误暴露给读取入口，不能生成
        // “空树/残缺树 + success”把作品页清空。
        let result = self.reload_tree_inner();
        match &result {
            Ok(()) => self.last_tree_error = None,
            Err(error) => {
                self.last_tree_error = Some((error.message_key().to_string(), error.to_string()));
                self.debug_error("tree", "reload_tree_failed", &error.to_string());
            }
        }
        result
    }

    fn reload_tree_inner(&mut self) -> Result<(), WriterError> {
        // Issue #982：结构增删改只提交有变化的标题条目和删除项，
        // 不再让搜索 worker 全量扫盘重建索引。
        let old_nodes = self
            .cached_tree_json
            .as_array()
            .cloned()
            .unwrap_or_default();
        let before_count = self.cached_tree.len();
        let mut list = QJsonArray::default();
        // Issue #765：并行构建 serde_json::Value 镜像，供 appState/tree model 纯转换路径使用。
        // 保持与原 build_tree_model_json 完全相同的 JSON 结构（project/volume/chapter 字段）。
        let mut tree_vec: Vec<serde_json::Value> = Vec::new();
        if let Some(core) = self.core_api() {
            let projects = core.list_projects()?;
            {
                for p in projects {
                    let mut p_map = QJsonObject::default();
                    p_map.insert("title", QJsonValue::from(QString::from(p.title.clone())));
                    p_map.insert("id", QJsonValue::from(QString::from(p.id.clone())));
                    p_map.insert("type", QJsonValue::from(QString::from("project")));
                    list.push(QJsonValue::from(p_map));

                    // serde 镜像：project 节点（与原 build_tree_model_json 结构一致）
                    tree_vec.push(serde_json::json!({
                        "title": p.title,
                        "id": p.id,
                        "type": "project",
                        "projectId": "",
                        "volumeId": ""
                    }));

                    let volumes = core.list_volumes(&p.id)?;
                    {
                        for v in volumes {
                            let mut v_map = QJsonObject::default();
                            v_map.insert("title", QJsonValue::from(QString::from(v.title.clone())));
                            v_map.insert("id", QJsonValue::from(QString::from(v.id.clone())));
                            v_map
                                .insert("projectId", QJsonValue::from(QString::from(p.id.clone())));
                            v_map.insert("type", QJsonValue::from(QString::from("volume")));
                            list.push(QJsonValue::from(v_map));

                            // serde 镜像：volume 节点
                            tree_vec.push(serde_json::json!({
                                "title": v.title,
                                "id": v.id,
                                "projectId": p.id,
                                "volumeId": v.id,
                                "type": "volume"
                            }));

                            let chapters = core.list_chapters(&p.id, &v.id)?;
                            {
                                for c in chapters {
                                    let mut c_map = QJsonObject::default();
                                    c_map.insert(
                                        "title",
                                        QJsonValue::from(QString::from(c.title.clone())),
                                    );
                                    c_map.insert(
                                        "id",
                                        QJsonValue::from(QString::from(c.id.clone())),
                                    );
                                    c_map.insert(
                                        "projectId",
                                        QJsonValue::from(QString::from(p.id.clone())),
                                    );
                                    c_map.insert(
                                        "volumeId",
                                        QJsonValue::from(QString::from(v.id.clone())),
                                    );
                                    c_map
                                        .insert("type", QJsonValue::from(QString::from("chapter")));
                                    list.push(QJsonValue::from(c_map));

                                    // serde 镜像：chapter 节点
                                    tree_vec.push(serde_json::json!({
                                        "title": c.title,
                                        "id": c.id,
                                        "projectId": p.id,
                                        "volumeId": v.id,
                                        "type": "chapter"
                                    }));
                                }
                            }
                        }
                    }
                }
            }
        }
        let new_tree_value = serde_json::Value::Array(tree_vec);
        let new_nodes = new_tree_value.as_array().cloned().unwrap_or_default();
        let mut updates: Vec<SearchIndexUpdate> = Vec::new();
        let mut projects_to_rebuild: Vec<String> = Vec::new();

        for node in &new_nodes {
            let kind = tree_field(node, "type");
            let id = tree_field(node, "id");
            if id.is_empty() {
                continue;
            }
            let project_id = tree_field(node, "projectId");
            let volume_id = tree_field(node, "volumeId");
            let title = tree_field(node, "title");
            let previous = old_nodes
                .iter()
                .find(|old| tree_field(old, "type") == kind && tree_field(old, "id") == id);
            let changed = previous
                .map(|old| {
                    tree_field(old, "title") != title
                        || tree_field(old, "projectId") != project_id
                        || tree_field(old, "volumeId") != volume_id
                })
                .unwrap_or(true);
            if !changed {
                continue;
            }
            let title_changed = previous
                .map(|old| tree_field(old, "title") != title)
                .unwrap_or(false);
            // Issue #1051：章节跨卷移动后 id 不变、volumeId 变了。搜索索引
            // 的 object_id 含 volume_id，旧卷条目要先删除，正文/备注条目
            // 需要按新路径重建，否则搜索会指向已不存在的旧卷章节。
            let volume_changed = previous
                .map(|old| tree_field(old, "volumeId") != volume_id)
                .unwrap_or(false);
            if title_changed || volume_changed {
                // 章/卷/作品改名后，正文/备注条目的展示标题也要跟着变；
                // 只重建受影响作品，不扫整个工作区。
                let rebuild_pid = if kind == "project" {
                    id.to_string()
                } else {
                    project_id.to_string()
                };
                if !rebuild_pid.is_empty() && !projects_to_rebuild.contains(&rebuild_pid) {
                    projects_to_rebuild.push(rebuild_pid);
                }
            }
            let entry = match kind {
                "project" => extractor::extract_project_title_entry(id, title),
                "volume" => extractor::extract_volume_title_entry(project_id, id, title),
                "chapter" => {
                    extractor::extract_chapter_title_entry(project_id, volume_id, id, title)
                }
                _ => continue,
            };
            updates.push(search_upsert(entry));
        }

        for node in &old_nodes {
            let kind = tree_field(node, "type");
            let id = tree_field(node, "id");
            let volume_id = tree_field(node, "volumeId");
            if id.is_empty() {
                continue;
            }
            let still_exists = new_nodes.iter().any(|new| {
                tree_field(new, "type") == kind
                    && tree_field(new, "id") == id
                    // 章节 id 在不同卷里可复用，跨卷移动后旧卷条目的路径已失效，
                    // 必须按 (id, volumeId) 判断是否还存在。
                    && (kind != "chapter" || tree_field(new, "volumeId") == volume_id)
            });
            if still_exists {
                continue;
            }
            match kind {
                "project" => updates.push(search_delete(format!("project:{id}"))),
                "volume" => updates.push(search_delete(format!(
                    "volume:{}:{id}",
                    tree_field(node, "projectId")
                ))),
                "chapter" => chapter_delete_updates(
                    &mut updates,
                    tree_field(node, "projectId"),
                    tree_field(node, "volumeId"),
                    id,
                ),
                _ => {}
            }
        }
        if !updates.is_empty() {
            self.search_bridge().apply_updates(updates);
        }
        // 标题变化会影响该作品下正文/备注条目的展示路径，按作品做一次
        // 范围重建；不扫描其他作品。
        for project_id in projects_to_rebuild {
            self.search_bridge().rebuild_project(project_id);
        }

        self.cached_tree = list;
        self.cached_tree_json = new_tree_value;
        let after_count = self.cached_tree.len();
        self.debug_log(
            "tree",
            "reload_tree",
            &format!("before_count={}, after_count={}", before_count, after_count),
        );
        Ok(())
    }

    /// Issue #765：纯转换函数，只返回 cached_tree_json 的克隆，不读磁盘、不调 Core。
    /// 若 cached_tree_json 尚未初始化（Null），归一化为空数组以保持与原 build_tree_model_json
    /// 在无 workspace 时返回 Array(vec![]) 的兼容行为。
    pub(crate) fn cached_tree_to_json(&self) -> serde_json::Value {
        match &self.cached_tree_json {
            serde_json::Value::Array(_) => self.cached_tree_json.clone(),
            _ => serde_json::Value::Array(vec![]),
        }
    }

    pub(crate) fn get_tree_model_json(&self) -> QString {
        if self.last_tree_error.is_some() {
            return self.tree_reload_error_json();
        }
        let items = self.cached_tree_to_json();
        let count = match &items {
            serde_json::Value::Array(arr) => arr.len(),
            _ => 0,
        };
        let val = serde_json::json!({
            "success": true,
            "treeCount": count,
            "items": items
        });
        val.to_string().into()
    }

    pub(crate) fn refresh_tree_model_json(&mut self) -> QString {
        let _ = self.reload_tree();
        self.get_tree_model_json()
    }

    /// 树刷新失败的唯一失败 envelope；读取入口不再返回“成功空树”。
    fn tree_reload_error_json(&self) -> QString {
        let (message_key, raw_error) = self
            .last_tree_error
            .clone()
            .unwrap_or_else(|| ("error.other".to_string(), "tree reload failed".to_string()));
        serde_json::json!({
            "success": false,
            "errorCode": "CORE_ERROR",
            "messageKey": message_key,
            "messageArgs": {},
            "rawError": raw_error,
            "state": self.current_app_state_value(),
            "changedEntities": []
        })
        .to_string()
        .into()
    }

    /// Issue #765：只读 snapshot，不调用 reload_tree，直接用 cached_tree_to_json()。
    /// 供 QML 侧普通 UI 读取 appState（纯路由、debounce、mutation else 分支等）使用。
    pub(crate) fn get_app_state_json(&self) -> QString {
        if self.last_tree_error.is_some() {
            return self.tree_reload_error_json();
        }
        let tree_json = self.cached_tree_to_json();
        let state = serde_json::json!({
            "hasWorkspace": self.current_has_data_root,
            "workspacePath": self.current_data_root,
            "saveStatus": self.current_save_status,
            "selected": {
                "projectId": self.selected_project_id.clone().unwrap_or_default(),
                "volumeId": self.selected_volume_id.clone().unwrap_or_default(),
                "chapterId": self.selected_chapter_id.clone().unwrap_or_default()
            },
            "tree": tree_json,
            "settings": {
                "fontSize": self.current_setting_font_size,
                // Issue #705: themeMode 字段改读 appearance_mode(诊断日志用)。
                "themeMode": self.current_setting_appearance_mode.clone()
            },
            "sync": {
                "status": self.current_sync_status
            }
        });
        state.to_string().into()
    }

    /// Issue #765：reload + snapshot。只供真正需要重扫 Core 的场景调用
    ///（QML 侧 reloadProjectState：工作区打开/切换/创建、restoreWorkspace 首次恢复）。
    /// 不再调用 build_tree_model_json 做第二遍全量扫描。
    pub(crate) fn refresh_app_state_json(&mut self) -> QString {
        let _ = self.reload_tree();
        if self.last_tree_error.is_some() {
            return self.tree_reload_error_json();
        }
        let tree_json = self.cached_tree_to_json();
        let state = serde_json::json!({
            "hasWorkspace": self.current_has_data_root,
            "workspacePath": self.current_data_root,
            "saveStatus": self.current_save_status,
            "selected": {
                "projectId": self.selected_project_id.clone().unwrap_or_default(),
                "volumeId": self.selected_volume_id.clone().unwrap_or_default(),
                "chapterId": self.selected_chapter_id.clone().unwrap_or_default()
            },
            "tree": tree_json,
            "settings": {
                "fontSize": self.current_setting_font_size,
                // Issue #705: themeMode 字段改读 appearance_mode(诊断日志用)。
                // setting_theme_mode() 方法已删除,运行时只认 appearance_mode。
                "themeMode": self.current_setting_appearance_mode.clone()
            },
            "sync": {
                "status": self.current_sync_status
            }
        });
        state.to_string().into()
    }

    fn current_app_state_value(&self) -> serde_json::Value {
        serde_json::json!({
            "hasWorkspace": self.current_has_data_root,
            "workspacePath": self.current_data_root,
            "saveStatus": self.current_save_status,
            "selected": {
                "projectId": self.selected_project_id.clone().unwrap_or_default(),
                "volumeId": self.selected_volume_id.clone().unwrap_or_default(),
                "chapterId": self.selected_chapter_id.clone().unwrap_or_default()
            },
            "tree": self.cached_tree_to_json(),
            "settings": {
                "fontSize": self.current_setting_font_size,
                // Issue #705: themeMode 字段改读 appearance_mode(诊断日志用)。
                "themeMode": self.current_setting_appearance_mode.clone()
            },
            "sync": {
                "status": self.current_sync_status
            }
        })
    }

    fn mutation_error_json(&mut self, message_key: String, raw_error: String) -> QString {
        // message_key 供 QML 侧做 qsTr 翻译
        // 不再输出 userMessage
        self.set_error(&message_key);
        serde_json::json!({
            "success": false,
            "errorCode": "CORE_ERROR",
            "messageKey": message_key,
            "messageArgs": {},
            "rawError": raw_error,
            "state": self.current_app_state_value(),
            "changedEntities": []
        })
        .to_string()
        .into()
    }

    // -------------------------------------------------------------------------
    // Envelope 消费辅助函数
    // -------------------------------------------------------------------------
    fn typed_envelope_to_result<T: serde::Serialize>(
        &mut self,
        envelope: writer_core::api::ResultEnvelope<T>,
        on_success: impl FnOnce(&mut Self, &T),
    ) -> QString {
        if envelope.success {
            if let Some(ref data) = envelope.data {
                on_success(self, data);
            }
            let value_envelope = envelope.into_value_envelope();
            let mut value = serde_json::to_value(&value_envelope).unwrap_or_default();
            value["state"] = self.current_app_state_value();
            value.to_string().into()
        } else {
            let message_key = envelope.message_key.as_deref().unwrap_or("");
            let resolved_key = if !message_key.is_empty() {
                crate::backend::message_key_mapper::resolve_message_key(message_key).to_string()
            } else {
                "error.other".to_string()
            };
            let raw_error = envelope.raw_error.as_deref().unwrap_or("").to_string();
            self.mutation_error_json(resolved_key, raw_error)
        }
    }

    pub(crate) fn create_project_json(&mut self, title: QString, _action_id: QString) -> QString {
        let title_str = title.to_string();

        if title_str.trim().is_empty() {
            return self.mutation_error_json(
                "error.empty_title".to_string(),
                "作品名不能为空".to_string(),
            );
        }

        if !self.current_has_data_root || self.current_data_root.is_empty() {
            return self.mutation_error_json(
                "error.core_error".to_string(),
                "未打开工作区，无法创建作品。请先新建或打开一个工作区。".to_string(),
            );
        }

        if let Some(api) = self.core_api() {
            let result = api.create_project(&title_str);
            let envelope = match result {
                Ok(project) => {
                    let project_id = project.id.clone();
                    ResultEnvelope::success_with_changes(
                        project,
                        Vec::new(),
                        vec![ChangedEntityDto {
                            entity_type: "ProjectCreated".to_string(),
                            entity_id: Some(project_id),
                        }],
                    )
                }
                Err(error) => ResultEnvelope::<writer_core::api::types::ProjectDto>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, data| {
                let proj_id = &data.id;
                app.selected_project_id = Some(proj_id.clone());
                app.selected_volume_id = None;
                app.selected_chapter_id = None;

                let default_volume_id = {
                    if let Ok(volumes) = api.list_volumes(proj_id) {
                        volumes.first().map(|v| v.id.clone())
                    } else {
                        None
                    }
                };
                if let Some(ref vol_id) = default_volume_id {
                    app.selected_volume_id = Some(vol_id.clone());
                }

                let _ = app.reload_tree();
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn create_volume_json(
        &mut self,
        project_id: QString,
        title: QString,
        action_id: QString,
    ) -> QString {
        let action_id_str = action_id.to_string();
        self.debug_log(
            "volume",
            "create_volume_start",
            &format!(
                "[actionId={}] project_id={}, title={}",
                action_id_str, project_id, title
            ),
        );
        if let Some(api) = self.core_api() {
            let result = api.create_volume(&project_id.to_string(), &title.to_string());
            let envelope = match result {
                Ok(volume) => {
                    let volume_id = volume.id.clone();
                    ResultEnvelope::success_with_changes(
                        volume,
                        Vec::new(),
                        vec![ChangedEntityDto {
                            entity_type: "VolumeCreated".to_string(),
                            entity_id: Some(volume_id),
                        }],
                    )
                }
                Err(error) => ResultEnvelope::<writer_core::api::types::VolumeDto>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, data| {
                app.selected_project_id = Some(project_id.to_string());
                app.selected_volume_id = Some(data.id.clone());
                app.selected_chapter_id = None;
                let _ = app.reload_tree();
                app.debug_log(
                    "volume",
                    "create_volume_success",
                    &format!("[actionId={}] volume_id", action_id_str),
                );
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn create_chapter_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        title: QString,
        action_id: QString,
    ) -> QString {
        let action_id_str = action_id.to_string();
        self.debug_log(
            "chapter",
            "create_chapter_start",
            &format!(
                "[actionId={}] project_id={}, volume_id={}, title={}",
                action_id_str, project_id, volume_id, title
            ),
        );
        if let Some(api) = self.core_api() {
            let result = api.create_chapter(
                &project_id.to_string(),
                &volume_id.to_string(),
                &title.to_string(),
            );
            let envelope = match result {
                Ok(chapter) => {
                    let chapter_id = chapter.id.clone();
                    ResultEnvelope::success_with_changes(
                        chapter,
                        Vec::new(),
                        vec![ChangedEntityDto {
                            entity_type: "ChapterCreated".to_string(),
                            entity_id: Some(chapter_id),
                        }],
                    )
                }
                Err(error) => ResultEnvelope::<writer_core::api::ChapterMetaDto>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, data| {
                app.selected_project_id = Some(project_id.to_string());
                app.selected_volume_id = Some(volume_id.to_string());
                app.selected_chapter_id = Some(data.id.clone());
                let _ = app.reload_tree();
                app.debug_log(
                    "chapter",
                    "create_chapter_success",
                    &format!("[actionId={}]", action_id_str),
                );
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn delete_project_json(
        &mut self,
        project_id: QString,
        action_id: QString,
    ) -> QString {
        let project_id_str = project_id.to_string();
        let action_id_str = action_id.to_string();
        self.debug_log(
            "project",
            "delete_project_start",
            &format!("[actionId={}] project_id={}", action_id_str, project_id_str),
        );
        if let Some(api) = self.core_api() {
            let result = api.delete_project(&project_id_str);
            let envelope = match result {
                Ok(_) => ResultEnvelope::success_with_changes(
                    true,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "ProjectDeleted".to_string(),
                        entity_id: Some(project_id_str.clone()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                if app.selected_project_id.as_deref() == Some(&project_id_str) {
                    app.selected_project_id = None;
                    app.selected_volume_id = None;
                    app.clear_editor_state();
                }
                let _ = app.reload_tree();
                app.debug_log(
                    "project",
                    "delete_project_success",
                    &format!("[actionId={}] deleted", action_id_str),
                );
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn delete_volume_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        action_id: QString,
    ) -> QString {
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        let action_id_str = action_id.to_string();
        self.debug_log(
            "volume",
            "delete_volume_start",
            &format!(
                "[actionId={}] project_id={}, volume_id={}",
                action_id_str, project_id_str, volume_id_str
            ),
        );
        if let Some(api) = self.core_api() {
            let result = api.delete_volume(&project_id_str, &volume_id_str);
            let envelope = match result {
                Ok(_) => ResultEnvelope::success_with_changes(
                    true,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "VolumeDeleted".to_string(),
                        entity_id: Some(volume_id_str.clone()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                if app.selected_volume_id.as_deref() == Some(&volume_id_str) {
                    app.selected_volume_id = None;
                    app.clear_editor_state();
                }
                let _ = app.reload_tree();
                app.debug_log(
                    "volume",
                    "delete_volume_success",
                    &format!("[actionId={}] deleted", action_id_str),
                );
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn delete_chapter_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        action_id: QString,
    ) -> QString {
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        let chapter_id_str = chapter_id.to_string();
        let action_id_str = action_id.to_string();
        self.debug_log(
            "chapter",
            "delete_chapter_start",
            &format!(
                "[actionId={}] project_id={}, volume_id={}, chapter_id={}",
                action_id_str, project_id_str, volume_id_str, chapter_id_str
            ),
        );
        if let Some(api) = self.core_api() {
            let result = api.delete_chapter(&project_id_str, &volume_id_str, &chapter_id_str);
            let envelope = match result {
                Ok(_) => ResultEnvelope::success_with_changes(
                    true,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "ChapterDeleted".to_string(),
                        entity_id: Some(chapter_id_str.clone()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                if app.selected_chapter_id.as_deref() == Some(&chapter_id_str) {
                    app.clear_editor_state();
                }
                let _ = app.reload_tree();
                app.debug_log(
                    "chapter",
                    "delete_chapter_success",
                    &format!("[actionId={}] deleted", action_id_str),
                );
            })
        } else {
            self.mutation_error_json(
                "error.core_error".to_string(),
                "核心模块未初始化".to_string(),
            )
        }
    }

    pub(crate) fn get_project_summaries_json(&self) -> QString {
        let mut summaries = Vec::new();
        if let Some(core) = self.core_api() {
            let projects = match core.list_projects() {
                Ok(projects) => projects,
                Err(error) => {
                    return serde_json::json!({
                        "success": false,
                        "errorCode": error.code(),
                        "messageKey": error.message_key(),
                        "messageArgs": {},
                        "rawError": error.to_string()
                    })
                    .to_string()
                    .into();
                }
            };
            {
                for p in &projects {
                    let stats = core.get_project_stats(&p.id).ok();
                    let summary = serde_json::json!({
                        "projectId": p.id,
                        "title": p.title,
                        "totalWordCount": stats.as_ref().map(|s| s.total_word_count).unwrap_or(0),
                        "volumeCount": stats.as_ref().map(|s| s.volume_count).unwrap_or(0),
                        "chapterCount": stats.as_ref().map(|s| s.chapter_count).unwrap_or(0),
                        "updatedAt": p.updated_at,
                        "syncStatus": "none"
                    });
                    summaries.push(summary);
                }
            }
        }
        serde_json::to_string(&summaries)
            .unwrap_or_else(|_| "[]".to_string())
            .into()
    }

    pub(crate) fn create_new_volume(
        &mut self,
        project_id: QString,
        title: QString,
    ) -> Result<VolumeDto, WriterError> {
        let Some(api) = self.core_api() else {
            return Err(WriterError::Other("core api not available".to_string()));
        };
        let project_id_str = project_id.to_string();
        let vol = api.create_volume(&project_id_str, &title.to_string())?;
        self.selected_project_id = Some(project_id_str);
        self.selected_volume_id = Some(vol.id.clone());
        self.selected_chapter_id = None;
        let _ = self.reload_tree();
        Ok(vol)
    }

    pub(crate) fn create_new_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        title: QString,
    ) -> Result<ChapterMetaDto, WriterError> {
        let Some(api) = self.core_api() else {
            return Err(WriterError::Other("core api not available".to_string()));
        };
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        let chap = api.create_chapter(&project_id_str, &volume_id_str, &title.to_string())?;
        self.selected_project_id = Some(project_id_str);
        self.selected_volume_id = Some(volume_id_str);
        self.selected_chapter_id = Some(chap.id.clone());
        let _ = self.reload_tree();
        Ok(chap)
    }

    pub(crate) fn rename_project_json(
        &mut self,
        project_id: QString,
        new_title: QString,
    ) -> QString {
        if let Some(api) = self.core_api() {
            let result = api.rename_project(&project_id.to_string(), &new_title.to_string());
            let envelope = match result {
                Ok(data) => ResultEnvelope::success_with_changes(
                    data,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "ProjectRenamed".to_string(),
                        entity_id: Some(project_id.to_string()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                let _ = app.reload_tree();
            })
        } else {
            let raw_error = WriterError::Other("core api not available".to_string()).to_string();
            self.mutation_error_json("error.core_error".to_string(), raw_error)
        }
    }

    pub(crate) fn delete_project(&mut self, project_id: QString) -> Result<bool, WriterError> {
        let Some(api) = self.core_api() else {
            return Err(WriterError::Other("core api not available".to_string()));
        };
        let project_id_str = project_id.to_string();
        api.delete_project(&project_id_str)?;
        if self.selected_project_id.as_deref() == Some(&project_id_str) {
            self.selected_project_id = None;
            self.selected_volume_id = None;
            self.clear_editor_state();
        }
        let _ = self.reload_tree();
        Ok(true)
    }

    pub(crate) fn reorder_projects(&mut self, ordered_ids_joined: QString) {
        if let Some(api) = self.core_api() {
            let ordered_ids_str = ordered_ids_joined.to_string();
            let ids: Vec<String> = ordered_ids_str
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            let result = api.reorder_projects(&ids);
            match result {
                Ok(_) => {
                    let _ = self.reload_tree();
                }
                Err(e) => self.set_error(&format!("重排作品失败: {}", e)),
            }
        }
    }

    pub(crate) fn rename_volume_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        new_title: QString,
    ) -> QString {
        if let Some(api) = self.core_api() {
            let result = api.rename_volume(
                &project_id.to_string(),
                &volume_id.to_string(),
                &new_title.to_string(),
            );
            let envelope = match result {
                Ok(data) => ResultEnvelope::success_with_changes(
                    data,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "VolumeRenamed".to_string(),
                        entity_id: Some(volume_id.to_string()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                let _ = app.reload_tree();
            })
        } else {
            let raw_error = WriterError::Other("core api not available".to_string()).to_string();
            self.mutation_error_json("error.core_error".to_string(), raw_error)
        }
    }

    pub(crate) fn delete_volume(
        &mut self,
        project_id: QString,
        volume_id: QString,
    ) -> Result<bool, WriterError> {
        let Some(api) = self.core_api() else {
            return Err(WriterError::Other("core api not available".to_string()));
        };
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        api.delete_volume(&project_id_str, &volume_id_str)?;
        if self.selected_volume_id.as_deref() == Some(&volume_id_str) {
            self.selected_volume_id = None;
            self.clear_editor_state();
        }
        let _ = self.reload_tree();
        Ok(true)
    }

    /// Issue #1051：把 `orderedIdsJoined` 解析成 Core 需要的 ID 列表。
    fn parse_ordered_ids(ordered_ids_joined: QString) -> Vec<String> {
        ordered_ids_joined
            .to_string()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect()
    }

    /// Issue #1051：卷排序。返回 `(带完整 state 的结果 JSON, 是否成功)`，
    /// QML 侧据此判定是否需要刷新拖动结果；失败走既有错误 JSON 约定。
    pub(crate) fn reorder_volumes_json(
        &mut self,
        project_id: QString,
        ordered_ids_joined: QString,
    ) -> (QString, bool) {
        let project_id_str = project_id.to_string();
        let ids = Self::parse_ordered_ids(ordered_ids_joined);
        if ids.is_empty() {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "重排分卷失败: 排序结果为空".to_string(),
                ),
                false,
            );
        }
        let Some(api) = self.core_api() else {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "核心模块未初始化".to_string(),
                ),
                false,
            );
        };
        let envelope = match api.reorder_volumes(&project_id_str, &ids) {
            Ok(_) => ResultEnvelope::success_with_changes(
                true,
                Vec::new(),
                vec![ChangedEntityDto {
                    entity_type: "VolumesReordered".to_string(),
                    entity_id: None,
                }],
            ),
            Err(error) => ResultEnvelope::<bool>::error(error),
        };
        // 一次排序只做一次 Core 调用、一次树重建。
        let success = envelope.success;
        let json = self.typed_envelope_to_result(envelope, |app, _data| {
            let _ = app.reload_tree();
        });
        (json, success)
    }

    pub(crate) fn rename_chapter_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
        new_title: QString,
    ) -> QString {
        if let Some(api) = self.core_api() {
            let result = api.rename_chapter(
                &project_id.to_string(),
                &volume_id.to_string(),
                &chapter_id.to_string(),
                &new_title.to_string(),
            );
            let envelope = match result {
                Ok(data) => ResultEnvelope::success_with_changes(
                    data,
                    Vec::new(),
                    vec![ChangedEntityDto {
                        entity_type: "ChapterRenamed".to_string(),
                        entity_id: Some(chapter_id.to_string()),
                    }],
                ),
                Err(error) => ResultEnvelope::<bool>::error(error),
            };
            self.typed_envelope_to_result(envelope, |app, _data| {
                let _ = app.reload_tree();
            })
        } else {
            let raw_error = WriterError::Other("core api not available".to_string()).to_string();
            self.mutation_error_json("error.core_error".to_string(), raw_error)
        }
    }

    pub(crate) fn delete_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) -> Result<bool, WriterError> {
        let Some(api) = self.core_api() else {
            return Err(WriterError::Other("core api not available".to_string()));
        };
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        let chapter_id_str = chapter_id.to_string();
        api.delete_chapter(&project_id_str, &volume_id_str, &chapter_id_str)?;
        if self.selected_chapter_id.as_deref() == Some(&chapter_id_str) {
            self.clear_editor_state();
        }
        let _ = self.reload_tree();
        Ok(true)
    }

    /// Issue #1051：卷内章节排序。返回 `(结果 JSON, 是否成功)`。
    pub(crate) fn reorder_chapters_json(
        &mut self,
        project_id: QString,
        volume_id: QString,
        ordered_ids_joined: QString,
    ) -> (QString, bool) {
        let project_id_str = project_id.to_string();
        let volume_id_str = volume_id.to_string();
        let ids = Self::parse_ordered_ids(ordered_ids_joined);
        if ids.is_empty() {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "重排章节失败: 排序结果为空".to_string(),
                ),
                false,
            );
        }
        let Some(api) = self.core_api() else {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "核心模块未初始化".to_string(),
                ),
                false,
            );
        };
        let envelope = match api.reorder_chapters(&project_id_str, &volume_id_str, &ids) {
            Ok(_) => ResultEnvelope::success_with_changes(
                true,
                Vec::new(),
                vec![ChangedEntityDto {
                    entity_type: "ChaptersReordered".to_string(),
                    entity_id: None,
                }],
            ),
            Err(error) => ResultEnvelope::<bool>::error(error),
        };
        // 一次排序只做一次 Core 调用、一次树重建。
        let success = envelope.success;
        let json = self.typed_envelope_to_result(envelope, |app, _data| {
            let _ = app.reload_tree();
        });
        (json, success)
    }

    /// Issue #1051：跨卷移动章节（一次原子 Core 更新）。返回 `(结果 JSON, 是否成功)`。
    pub(crate) fn move_chapter_to_volume_json(
        &mut self,
        project_id: QString,
        source_volume_id: QString,
        target_volume_id: QString,
        chapter_id: QString,
        target_index: u32,
    ) -> (QString, bool) {
        let project_id_str = project_id.to_string();
        let source_volume_id_str = source_volume_id.to_string();
        let target_volume_id_str = target_volume_id.to_string();
        let chapter_id_str = chapter_id.to_string();
        if source_volume_id_str == target_volume_id_str {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "移动章节失败: 源卷与目标卷相同".to_string(),
                ),
                false,
            );
        }
        let Some(api) = self.core_api() else {
            return (
                self.mutation_error_json(
                    "error.core_error".to_string(),
                    "核心模块未初始化".to_string(),
                ),
                false,
            );
        };
        let envelope = match api.move_chapter_to_volume(
            &project_id_str,
            &source_volume_id_str,
            &target_volume_id_str,
            &chapter_id_str,
            target_index,
        ) {
            // 失败只在文件事务未提交时出现；history 未补记也按成功返回，
            // 让编辑器立刻迁移到目标卷，避免身份与磁盘分裂。
            Ok(outcome) => ResultEnvelope::success_with_changes(
                outcome,
                Vec::new(),
                vec![ChangedEntityDto {
                    entity_type: "ChapterMoved".to_string(),
                    entity_id: Some(chapter_id_str.clone()),
                }],
            ),
            Err(error) => ResultEnvelope::<writer_core::api::MoveChapterOutcome>::error(error),
        };
        // 一次移动只做一次 Core 调用、一次树重建。
        let success = envelope.success;
        let json = self.typed_envelope_to_result(envelope, |app, _data| {
            // 正在编辑/选中的章节被移到新卷后，Core 侧选中卷也跟着换到目标卷，
            // 避免后续按 selected_volume_id 重建的选择态指向旧卷。
            if app.selected_project_id.as_deref() == Some(project_id_str.as_str())
                && app.selected_chapter_id.as_deref() == Some(chapter_id_str.as_str())
            {
                app.selected_volume_id = Some(target_volume_id_str.clone());
            }
            let _ = app.reload_tree();
        });
        (json, success)
    }

    pub(crate) fn select_project(&mut self, project_id: QString) {
        self.selected_project_id = Some(project_id.to_string());
        self.selected_volume_id = None;
        self.selected_chapter_id = None;
    }

    pub(crate) fn select_volume(&mut self, project_id: QString, volume_id: QString) {
        self.selected_project_id = Some(project_id.to_string());
        self.selected_volume_id = Some(volume_id.to_string());
        self.selected_chapter_id = None;
    }

    pub(crate) fn select_chapter(
        &mut self,
        project_id: QString,
        volume_id: QString,
        chapter_id: QString,
    ) {
        self.selected_project_id = Some(project_id.to_string());
        self.selected_volume_id = Some(volume_id.to_string());
        self.selected_chapter_id = Some(chapter_id.to_string());
    }
}
