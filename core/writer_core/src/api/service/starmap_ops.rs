use super::*;

/// 节点搜索正文只取共享内容本身。
///
/// Issue #1060：标签归 annotations 管理，不再从节点/素材里取 tags；
/// 标签文本由标签关系自身的搜索条目提供，节点内容只索引一份。
fn extract_node_search_body(content: &crate::starmap::semantic::StarMapNodeContent) -> String {
    content.search_text()
}

fn get_starmap_project_id(api: &WriterCoreApi, starmap_id: &str) -> ApiResult<Option<String>> {
    Ok(api.core_write().get_starmap(starmap_id)?.project_id)
}

fn node_patch_has_shared_fields(patch: &crate::api::types::StarMapNodePatchDto) -> bool {
    patch.title.is_some()
        || patch.kind.is_some()
        || patch.payload.is_some()
        || patch.content.is_some()
        || patch.anchors.is_some()
        || patch.portal.is_some()
        || patch.style.is_some()
        || patch.provenance.is_some()
}

/// 把贡献事务与受影响的已加载画布绑定。
///
/// 事务在 Prepared 阶段回滚文件后，Guard 会立即淘汰这些 Store，禁止把失败
/// 修改留在内存中；ObjectApplied 阶段仍由贡献事务清单负责补写事件，不淘汰
/// 已落盘的 Store。星图本体/图形对象的搜索索引更新也随本 Guard 暂存，仅在
/// 来源对象真正持久化后发布，避免回滚后搜索仍能命中已创建、改名或删除的对象。
pub(crate) struct StarmapStoreTransaction<'a> {
    api: &'a WriterCoreApi,
    transaction: crate::writing_stats::contribution_transaction::ContributionTransaction,
    pending_search_actions: Vec<crate::search::SearchIndexTransactionAction>,
}

impl<'a> StarmapStoreTransaction<'a> {
    fn begin(api: &'a WriterCoreApi) -> ApiResult<Self> {
        Ok(Self {
            api,
            transaction: api.begin_starmaps_contribution_transaction()?,
            pending_search_actions: Vec::new(),
        })
    }

    pub(crate) fn from_transaction(
        api: &'a WriterCoreApi,
        transaction: crate::writing_stats::contribution_transaction::ContributionTransaction,
    ) -> Self {
        Self {
            api,
            transaction,
            pending_search_actions: Vec::new(),
        }
    }

    fn include_starmaps(&mut self, starmap_ids: &[String]) {
        self.transaction.register_affected_starmaps(starmap_ids);
    }

    /// 图形/本体对应的搜索索引更新先随事务暂存，不能立即写入全局索引。
    /// 提交成功或对象已持久化（ObjectApplied）后才发布；Prepared 回滚时丢弃。
    pub(crate) fn enqueue_search_update(&mut self, update: crate::search::SearchIndexUpdate) {
        self.pending_search_actions
            .push(crate::search::SearchIndexTransactionAction::Update(update));
    }

    /// 删除星图时按前缀清理派生索引；动作与同事务其他更新保持顺序。
    fn enqueue_search_prefix_delete(&mut self, prefix: String) {
        self.pending_search_actions.push(
            crate::search::SearchIndexTransactionAction::DeletePrefix(prefix),
        );
    }
}

impl std::ops::Deref for StarmapStoreTransaction<'_> {
    type Target = crate::writing_stats::contribution_transaction::ContributionTransaction;

    fn deref(&self) -> &Self::Target {
        &self.transaction
    }
}

impl std::ops::DerefMut for StarmapStoreTransaction<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.transaction
    }
}

impl Drop for StarmapStoreTransaction<'_> {
    fn drop(&mut self) {
        let affected = self.transaction.affected_starmaps().to_vec();
        let pending_search_actions = std::mem::take(&mut self.pending_search_actions);
        match self.transaction.rollback_prepared() {
            Ok(true) if !affected.is_empty() => {
                self.api
                    .core_write()
                    .evict_starmap_stores_after_rollback(&affected);
            }
            Ok(true) => {}
            Ok(false) => {
                // Prepared 回滚会返回 true 并丢弃索引动作；只有对象真正持久化
                // （Committed，或事件待补写的 ObjectApplied）才发布搜索索引。
                if self.transaction.objects_persisted() && !pending_search_actions.is_empty() {
                    self.api
                        .core_write()
                        .apply_search_index_transaction_actions(pending_search_actions);
                }
            }
            Err(error) => {
                log::error!("starmap contribution rollback failed: {error}");
            }
        }
    }
}

impl WriterCoreApi {
    /// 所有会修改 `StarMapStore` 内存态的来源事务统一从这里开始：
    /// 创建 Guard 时立即登记宿主画布；跨画布影响再用 `include_starmaps` 追加。
    fn begin_starmap_store_transaction(
        &self,
        starmap_id: &str,
    ) -> ApiResult<StarmapStoreTransaction<'_>> {
        let mut transaction = StarmapStoreTransaction::begin(self)?;
        transaction.include_starmaps(&[starmap_id.to_string()]);
        Ok(transaction)
    }

    /// 在磁盘未改动前登记本批第一次真实 before（meta + 图 + 根列表）。
    ///
    /// 证明基线只能来自写前快照；调用方已经读过 before 图时直接复用，
    /// 不重复读盘，也不在事件记录阶段用 after 图反推。
    fn register_starmap_before_write(
        &self,
        starmap_id: &str,
        before_graph: Option<&crate::starmap::types::StarMapGraph>,
    ) -> ApiResult<()> {
        // 已有可用历史的普通增删/拖动不需要完整 before 快照；只在首次
        // 需要建立基线时才读取图/meta/根列表。
        if !self.starmap_baseline_needed(starmap_id)? {
            return Ok(());
        }
        let meta = self.core_write().get_starmap(starmap_id)?;
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        match before_graph {
            Some(graph) => {
                self.register_starmap_batch_snapshot(starmap_id, Some(&meta), graph, &roots_before)
            }
            None => {
                let graph = self.get_starmap_graph_snapshot(starmap_id)?;
                self.register_starmap_batch_snapshot(starmap_id, Some(&meta), &graph, &roots_before)
            }
        }
        Ok(())
    }

    pub fn list_starmaps_json(&self) -> ApiResult<String> {
        let value = self
            .core_write()
            .list_starmaps()
            .map_err(WriterError::from)?;
        Self::json_string(&value)
    }

    pub fn create_starmap_json(&self, title: &str, desc: &str) -> ApiResult<String> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let starmap_id = format!("sm_{}", uuid::Uuid::new_v4());
        let mut contribution_batch = self.begin_contribution_batch();
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_creation_contribution_transaction(&starmap_id)?,
        );
        let history_token = crate::storage::journal::workspace_change::new_token();
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        //   走 _with_changes 入口，记录本地 history。
        // 之前调用 create_starmap(title, desc, None) 没有走 change set，
        // 导致 create_starmap_json 写的 meta/index 文件不进本地 Git history。
        let (value, change_set) = self
            .core_write()
            .create_starmap_with_id_with_changes(&starmap_id, title, desc, None)
            .map_err(WriterError::from)?;
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::CreateStarMap,
        )?;
        let starmap_id = value.starmap_id.clone();
        let project_id = value.project_id.as_deref().map(|s| s.to_string());
        let entry = crate::search::extractor::extract_starmap_title_entry(
            &starmap_id,
            project_id.as_deref(),
            title,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        // 同 rename：guard 不能留在实参临时值里，否则后续记录路径一旦再取
        // core 写锁就是同线程自锁。
        let after_meta = self.core_write().get_starmap(&starmap_id)?;
        let roots_after = Some(crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids);
        self.record_starmap_meta_with_context(
            &crate::writing_stats::current_mutation_context(),
            project_id.as_deref(),
            &starmap_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after_meta),
            roots_after,
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(&starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "create_starmap_json: mark_local_applied failed for {}: {} — journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "create_starmap");
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            &starmap_id,
            "starmap",
            &starmap_id,
        ) {
            log::warn!("failed to append create_starmap structure event: {error}");
        }
        Self::json_string(&value)
    }

    pub fn add_starmap_embed(
        &self,
        starmap_id: &str,
        embed: crate::api::types::StarMapEmbedDto,
    ) -> ApiResult<crate::api::types::StarMapEmbedDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        self.register_starmap_before_write(starmap_id, None)?;
        let result = self
            .core_write()
            .add_starmap_embed(starmap_id, embed.try_into().map_err(WriterError::from)?)
            .map_err(WriterError::from)?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEmbed,
            &result.instance_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        let entry = crate::search::extractor::extract_starmap_embed_entry(
            starmap_id,
            &result.instance_id,
            project_id.as_deref(),
            &result.label.clone().unwrap_or_default(),
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            starmap_id,
            "starmap_embed",
            &result.instance_id,
        ) {
            log::warn!("failed to append add_starmap_embed structure event: {error}");
        }
        Ok(result.into())
    }

    /// 将一个已存在的一级星图嵌入宿主星图，并在同一 Workspace 写事务内
    /// 把它从一级列表移出。返回新增的 Embed。
    pub fn embed_existing_starmap(
        &self,
        host_starmap_id: &str,
        child_starmap_id: &str,
        position: crate::api::types::StarMapPointDto,
    ) -> ApiResult<crate::api::types::StarMapEmbedDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(host_starmap_id)?;
        // 根身份与 Embed 同属一次来源事务：index 在修改前登记备份，
        // 宿主图文件在 add 之后、flush 之前登记，保证失败时可整体回滚。
        contribution_txn.prepare_paths(&[self.app_data_root.join("starmaps/index.json")])?;
        let mut contribution_batch = self.begin_contribution_batch();
        self.register_starmap_before_write(host_starmap_id, None)?;
        let project_id = get_starmap_project_id(self, host_starmap_id)?;
        let result = self
            .core_write()
            .embed_existing_root_starmap(host_starmap_id, child_starmap_id, position.into())
            .map_err(WriterError::from)?;
        let after = self.get_starmap_graph_snapshot(host_starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            host_starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEmbed,
            &result.instance_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        let entry = crate::search::extractor::extract_starmap_embed_entry(
            host_starmap_id,
            &result.instance_id,
            project_id.as_deref(),
            result.label.as_deref().unwrap_or_default(),
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(std::path::PathBuf::from("starmaps/index.json"));
        let mut pending_paths = self
            .core_read()
            .pending_starmap_flush_paths(host_starmap_id);
        pending_paths.push(self.app_data_root.join("starmaps/index.json"));
        contribution_txn.prepare_paths(&pending_paths)?;
        for path in self
            .core_write()
            .flush_starmap_store(host_starmap_id)
            .map_err(WriterError::from)?
        {
            change_set = change_set.add_upsert(path);
        }
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "embed_existing_starmap")
        {
            log::warn!(
                "embed_existing_starmap: record_workspace_change_set_history failed: {}",
                error
            );
        }
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(host_starmap_id, &mut contribution_txn)?;
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            host_starmap_id,
            "starmap_embed",
            &result.instance_id,
        ) {
            log::warn!("failed to append embed_existing_starmap structure event: {error}");
        }
        Ok(result.into())
    }

    /// 原子组合操作：创建子星图并嵌入父图。
    ///
    /// 来源事务负责子图、宿主 Embed、来源事件和本地 Git history 的恢复。
    pub fn create_starmap_child_embed(
        &self,
        host_starmap_id: &str,
        title: &str,
        position: crate::api::types::StarMapPointDto,
    ) -> ApiResult<crate::api::types::CreateStarMapChildEmbedResultDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let child_starmap_id = format!("sm_{}", uuid::Uuid::new_v4());
        let embed_instance_id =
            crate::storage::journal::starmap_child_embed::new_embed_instance_id();
        // 整库迁移是独立的一次性初始化，子嵌入事务只备份自己改动的素材条目。
        if !crate::starmap::library::has_library_objects(&self.app_data_root) {
            crate::starmap::library::ensure_library_index(&self.app_data_root)?;
        }
        let library_entry_id = crate::starmap::library::new_entry_id();
        let contribution_transaction = self.begin_starmap_child_embed_contribution_transaction(
            host_starmap_id,
            &child_starmap_id,
            &embed_instance_id,
            &library_entry_id,
        )?;
        let mut contribution_txn =
            StarmapStoreTransaction::from_transaction(self, contribution_transaction);
        contribution_txn.include_starmaps(&[host_starmap_id.to_string(), child_starmap_id.clone()]);
        let core_position: crate::starmap::types::StarMapPoint = position.into();
        contribution_txn.prepare_child_embed(
            host_starmap_id,
            &child_starmap_id,
            &embed_instance_id,
            &library_entry_id,
            title,
            core_position.clone(),
        )?;
        let mut contribution_batch = self.begin_contribution_batch();
        self.register_starmap_before_write(host_starmap_id, None)?;
        let (starmap_meta, embed) = self
            .core_write()
            .stage_starmap_child_embed(
                host_starmap_id,
                &child_starmap_id,
                &embed_instance_id,
                Some(&library_entry_id),
                title,
                core_position,
                || Ok(()),
            )
            .map_err(WriterError::from)?;

        let starmap_id = starmap_meta.starmap_id.clone();
        let project_id = starmap_meta.project_id.as_deref().map(|s| s.to_string());

        // 更新搜索索引：新创建的 starmap title
        let starmap_entry = crate::search::extractor::extract_starmap_title_entry(
            &starmap_id,
            project_id.as_deref(),
            &starmap_meta.title,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: starmap_entry.object_id.clone(),
            scope: starmap_entry.scope,
            title: starmap_entry.title.clone(),
            body: starmap_entry.body.clone(),
            target: Some(starmap_entry.target.clone()),
        });

        // 更新搜索索引：新创建的 embed
        let embed_entry = crate::search::extractor::extract_starmap_embed_entry(
            host_starmap_id,
            &embed.instance_id,
            project_id.as_deref(),
            &embed.label.clone().unwrap_or_default(),
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: embed_entry.object_id.clone(),
            scope: embed_entry.scope,
            title: embed_entry.title.clone(),
            body: embed_entry.body.clone(),
            target: Some(embed_entry.target.clone()),
        });

        let context = crate::writing_stats::current_mutation_context();
        self.record_starmap_meta_with_context(
            &context,
            project_id.as_deref(),
            &starmap_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&starmap_meta),
            None,
        )?;
        let after = self.get_starmap_graph_snapshot(host_starmap_id)?;
        self.record_starmap_object_with_context(
            &context,
            project_id.as_deref(),
            host_starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEmbed,
            &embed.instance_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;

        self.commit_contribution_batch(&mut contribution_batch)?;
        let pending_paths = self
            .core_read()
            .pending_starmap_flush_paths(host_starmap_id);
        contribution_txn.prepare_paths(&pending_paths)?;
        let host_changed_paths = self.core_write().flush_starmap_store(host_starmap_id)?;
        let change_set = WriterCore::child_embed_change_set(&starmap_id, host_changed_paths)
            .add_upsert(crate::starmap::library::library_entry_rel_path(
                &library_entry_id,
            ));
        let git_layout = self.workspace_git_layout.read().map_err(|_| {
            crate::Error::Io(std::io::Error::other("workspace Git layout lock poisoned"))
        })?;
        let pending = contribution_txn.commit_with_child_embed_history(&change_set, &git_layout)?;
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            &starmap_meta.starmap_id,
            "starmap_embed",
            &embed.instance_id,
        ) {
            log::warn!("failed to append child starmap structure event: {error}");
        }
        Ok(crate::api::types::CreateStarMapChildEmbedResultDto {
            starmap: starmap_meta.into(),
            embed: embed.into(),
            pending,
        })
    }

    pub fn update_starmap_embed(
        &self,
        starmap_id: &str,
        instance_id: &str,
        patch: crate::api::types::StarMapEmbedPatchDto,
    ) -> ApiResult<crate::api::types::StarMapEmbedDto> {
        self.update_starmap_embed_expected(starmap_id, instance_id, patch, None)
    }

    pub fn update_starmap_embed_expected(
        &self,
        starmap_id: &str,
        instance_id: &str,
        patch: crate::api::types::StarMapEmbedPatchDto,
        expected_revision: Option<u64>,
    ) -> ApiResult<crate::api::types::StarMapEmbedDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .embeds
                .iter()
                .find(|embed| embed.instance_id == instance_id)
                .map(|embed| embed.updated_at),
            expected_revision,
            "embed",
            instance_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let trajectory = patch.trajectory.clone();
        let result = self
            .core_write()
            .update_starmap_embed(
                starmap_id,
                instance_id,
                patch.try_into().map_err(WriterError::from)?,
            )
            .map_err(WriterError::from)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        let context = crate::writing_stats::current_mutation_context();
        self.record_starmap_object_with_context_and_trajectory(
            &context,
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEmbed,
            instance_id,
            crate::writing_stats::ContributionOperation::Update,
            Some(&before),
            Some(&after),
            &trajectory,
        )?;
        let entry = crate::search::extractor::extract_starmap_embed_entry(
            starmap_id,
            instance_id,
            project_id.as_deref(),
            &result.label.clone().unwrap_or_default(),
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if before
            .embeds
            .iter()
            .any(|embed| embed.instance_id == instance_id && embed.label != result.label)
        {
            if let Err(error) = crate::storage::workspace_events::append_structure_event(
                &self.app_data_root,
                starmap_id,
                "starmap_embed",
                instance_id,
            ) {
                log::warn!("failed to append renamed starmap embed event: {error}");
            }
        }
        Ok(result.into())
    }

    pub fn delete_starmap_embed(&self, starmap_id: &str, instance_id: &str) -> ApiResult<bool> {
        self.delete_starmap_embed_expected(starmap_id, instance_id, None)
    }

    pub fn delete_starmap_embed_expected(
        &self,
        starmap_id: &str,
        instance_id: &str,
        expected_revision: Option<u64>,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .embeds
                .iter()
                .find(|embed| embed.instance_id == instance_id)
                .map(|embed| embed.updated_at),
            expected_revision,
            "embed",
            instance_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        // 删除事实先预览：级联链接墓碑在删除时立即写 annotations 仓库，
        // 必须在执行前登记回滚路径。
        let preview = self
            .core_write()
            .preview_starmap_deletion(
                starmap_id,
                crate::starmap::store::CascadeOrigin::Embed(instance_id.to_string()),
            )
            .map_err(WriterError::from)?;
        let preview_paths = self.deleted_starmap_object_rel_paths(starmap_id, &preview)?;
        contribution_txn.prepare_paths(&self.starmap_deletion_rollback_paths(
            starmap_id,
            &preview_paths.0,
            &preview_paths.1,
        ))?;
        let deleted = self
            .core_write()
            .delete_starmap_embed(starmap_id, instance_id)
            .map_err(WriterError::from)?;
        let deleted_paths = self.deleted_starmap_object_rel_paths(starmap_id, &deleted)?;
        if deleted_paths != preview_paths {
            log::warn!(
                "delete_starmap_embed: preview and actual deletion differ for {starmap_id}/{instance_id}"
            );
        }
        // 删除的是入口实例。无论目标还剩几个入口，都不改变它在首页的根身份。
        self.record_starmap_deletion_facts(
            &mut contribution_txn,
            project_id.as_deref(),
            starmap_id,
            &deleted,
            Some(&before),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new();
        for path in deleted_paths.0 {
            change_set = change_set.add_delete(path);
        }
        // 链接墓碑写的是 annotations 记录（文件仍在），按 upsert 登记。
        for path in deleted_paths.1 {
            change_set = change_set.add_upsert(path);
        }
        let change_set = change_set
            .add_upsert(crate::starmap::package_storage::graph_meta_rel_path(
                starmap_id,
            ))
            .add_upsert(crate::starmap::library::reference_index_rel_path());
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "delete_starmap_embed")
        {
            log::warn!("delete_starmap_embed history failed: {error}");
        }
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            starmap_id,
            "starmap_embed",
            instance_id,
        ) {
            log::warn!("failed to append delete_starmap_embed structure event: {error}");
        }
        Ok(true)
    }

    pub fn add_starmap_link(
        &self,
        starmap_id: &str,
        link: crate::api::types::StarMapLinkDto,
    ) -> ApiResult<crate::api::types::StarMapLinkDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        // 链接记录由 annotations 仓库唯一持有：写入前登记回滚路径。
        let link_rel = self.starmap_link_rel_path(starmap_id, &link.link_id)?;
        contribution_txn.prepare_paths(&[self.app_data_root.join(&link_rel)])?;
        self.register_starmap_before_write(starmap_id, None)?;
        let result = self
            .core_write()
            .add_starmap_link(starmap_id, link.try_into().map_err(WriterError::from)?)
            .map_err(WriterError::from)?;
        let label = result.label.clone().unwrap_or_default();
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapLink,
            &result.link_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        let entry = crate::search::extractor::extract_starmap_link_entry(
            starmap_id,
            &result.link_id,
            project_id.as_deref(),
            &label,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        self.record_starmap_link_path(starmap_id, &result.link_id, "add_starmap_link");
        Ok(result.into())
    }

    pub fn update_starmap_link(
        &self,
        starmap_id: &str,
        link_id: &str,
        patch: crate::api::types::StarMapLinkPatchDto,
    ) -> ApiResult<crate::api::types::StarMapLinkDto> {
        self.update_starmap_link_expected(starmap_id, link_id, patch, None)
    }

    pub fn update_starmap_link_expected(
        &self,
        starmap_id: &str,
        link_id: &str,
        patch: crate::api::types::StarMapLinkPatchDto,
        expected_revision: Option<u64>,
    ) -> ApiResult<crate::api::types::StarMapLinkDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let link_rel = self.starmap_link_rel_path(starmap_id, link_id)?;
        contribution_txn.prepare_paths(&[self.app_data_root.join(&link_rel)])?;
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .links
                .iter()
                .find(|link| link.link_id == link_id)
                .map(|link| link.updated_at),
            expected_revision,
            "link",
            link_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let result = self
            .core_write()
            .update_starmap_link(
                starmap_id,
                link_id,
                patch.try_into().map_err(WriterError::from)?,
            )
            .map_err(WriterError::from)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapLink,
            link_id,
            crate::writing_stats::ContributionOperation::Update,
            Some(&before),
            Some(&after),
        )?;
        let label = result.label.clone().unwrap_or_default();
        let entry = crate::search::extractor::extract_starmap_link_entry(
            starmap_id,
            link_id,
            project_id.as_deref(),
            &label,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        self.record_starmap_link_path(starmap_id, link_id, "update_starmap_link");
        Ok(result.into())
    }

    pub fn delete_starmap_link(&self, starmap_id: &str, link_id: &str) -> ApiResult<bool> {
        self.delete_starmap_link_expected(starmap_id, link_id, None)
    }

    pub fn delete_starmap_link_expected(
        &self,
        starmap_id: &str,
        link_id: &str,
        expected_revision: Option<u64>,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let link_rel = self.starmap_link_rel_path(starmap_id, link_id)?;
        contribution_txn.prepare_paths(&[self.app_data_root.join(&link_rel)])?;
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .links
                .iter()
                .find(|link| link.link_id == link_id)
                .map(|link| link.updated_at),
            expected_revision,
            "link",
            link_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        self.core_write().delete_starmap_link(starmap_id, link_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapLink,
            link_id,
            crate::writing_stats::ContributionOperation::Delete,
            Some(&before),
            None,
        )?;
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Delete,
            object_id: format!("starmap_link:{}:{}", starmap_id, link_id),
            scope: crate::search::SearchScope::All,
            title: String::new(),
            body: String::new(),
            target: None,
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        self.record_starmap_link_path(starmap_id, link_id, "delete_starmap_link");
        Ok(true)
    }

    pub fn find_starmap_references(
        &self,
        target_starmap_id: &str,
    ) -> ApiResult<Vec<crate::api::types::StarMapReferenceDto>> {
        self.core_write()
            .find_starmap_references(target_starmap_id)
            .map(|list| list.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    /// Fix 4: 确认星图删除 tombstone 已被同步方持久化。
    pub fn ack_starmap_deletions(
        &self,
        starmap_id: &str,
        acknowledged_revision: u64,
    ) -> ApiResult<()> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        self.core_write()
            .ack_starmap_deletions(starmap_id, acknowledged_revision)
            .map_err(WriterError::from)
    }

    /// Checks an exact canvas object under the same workspace lock as a graph read.
    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn starmap_object_exists(
        &self,
        starmap_id: &str,
        object: crate::starmap::types::StarMapObjectId<'_>,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        self.core_write()
            .starmap_object_exists(starmap_id, object)
            .map_err(WriterError::from)
    }

    pub fn get_starmap_graph(
        &self,
        starmap_id: &str,
    ) -> ApiResult<crate::api::types::StarMapGraphDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let (graph, package_revision) = self
            .core_write()
            .get_starmap_graph_with_revision(starmap_id)
            .map_err(WriterError::from)?;
        let mut graph: crate::api::types::StarMapGraphDto = graph.into();
        graph.package_revision = package_revision;
        graph.asset_bindings = self.starmap_asset_bindings(starmap_id)?;
        Ok(graph)
    }

    /// Read-only display metadata, kept separate from graph DTOs and sync manifests.
    pub fn get_starmap_canvas_graph(
        &self,
        starmap_id: &str,
    ) -> ApiResult<(crate::api::types::StarMapGraphDto, Vec<String>)> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let (graph, revision, missing_definitions) = self
            .core_write()
            .read_starmap_canvas_graph(starmap_id)
            .map_err(WriterError::from)?;
        let mut graph: crate::api::types::StarMapGraphDto = graph.into();
        graph.package_revision = revision;
        graph.asset_bindings = self.starmap_asset_bindings(starmap_id)?;
        Ok((graph, missing_definitions))
    }

    fn starmap_asset_bindings(
        &self,
        starmap_id: &str,
    ) -> ApiResult<Vec<crate::api::types::StarMapNodeAssetBindingDto>> {
        crate::starmap::library::instance_asset_bindings_for_starmap(
            &self.app_data_root,
            starmap_id,
        )
        .map(|bindings| {
            bindings
                .into_iter()
                .map(
                    |(instance_id, asset_id)| crate::api::types::StarMapNodeAssetBindingDto {
                        instance_id,
                        asset_id,
                    },
                )
                .collect()
        })
        .map_err(WriterError::from)
    }

    // ── 全局 / 作品素材库 ──

    fn parse_library_scope(
        scope_json: &str,
    ) -> ApiResult<crate::starmap::types::StarMapAssetScope> {
        serde_json::from_str(scope_json).map_err(WriterError::from)
    }

    /// 素材库写入同样必须进入来源事务和 Workspace 变更链。库索引与派生
    /// 引用索引的路径在修改前登记；对象文件由各操作显式加入 change set。
    pub(super) fn commit_library_transaction(
        &self,
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
        change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
        message: &str,
    ) -> ApiResult<()> {
        transaction.commit()?;
        if let Err(error) = self.record_workspace_change_set_history(change_set, message) {
            log::warn!("{message}: record_workspace_change_set_history failed: {error}");
        }
        Ok(())
    }

    pub(super) fn prepare_library_paths(
        &self,
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
    ) -> ApiResult<()> {
        transaction.prepare_paths(&[
            crate::starmap::library::library_index_abs_path(&self.app_data_root),
            crate::starmap::library::reference_index_abs_path(&self.app_data_root),
            // 归属条目/文件夹是独立对象文件：整目录登记回滚，避免新文件残留。
            crate::starmap::library::library_entries_dir(&self.app_data_root),
            crate::starmap::library::library_folders_dir(&self.app_data_root),
        ])?;
        Ok(())
    }

    fn prepare_library_object_path(
        &self,
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
        object_path: std::path::PathBuf,
    ) -> ApiResult<()> {
        use crate::starmap::library;
        if !library::has_library_objects(&self.app_data_root) {
            // 旧聚合索引首次拆分会创建多份对象；保留该次迁移的回滚边界。
            return self.prepare_library_paths(transaction);
        }
        transaction.prepare_paths(&[
            library::library_index_abs_path(&self.app_data_root),
            object_path,
        ])?;
        Ok(())
    }

    pub fn list_starmap_library_json(&self, scope_json: &str) -> ApiResult<String> {
        self.list_starmap_library_json_inner(scope_json, true)
    }

    pub fn list_starmap_library_for_reuse_json(&self, scope_json: &str) -> ApiResult<String> {
        self.list_starmap_library_json_inner(scope_json, false)
    }

    fn list_starmap_library_json_inner(
        &self,
        scope_json: &str,
        include_automatic: bool,
    ) -> ApiResult<String> {
        let scope = Self::parse_library_scope(scope_json)?;
        let (entries, folders) = self
            .core_write()
            .list_starmap_library(&scope)
            .map_err(WriterError::from)?;
        let mut mapped = Vec::with_capacity(entries.len());
        for entry in entries
            .into_iter()
            .filter(|entry| include_automatic || !entry.automatically_added)
        {
            let title = crate::starmap::library::asset_title(&self.app_data_root, &entry.target)?;
            // 同步或旧版可能留下尚未清理的库登记。没有星图本体的记
            // 录不能成为空白名称的跳转入口；实际读取错误仍向外返回。
            if title.is_none()
                && entry.target.kind == crate::starmap::types::StarMapAssetKind::StarMap
            {
                continue;
            }
            let title = title.unwrap_or_default();
            mapped.push(crate::api::types::StarMapLibraryEntryViewDto { entry, title });
        }
        // Issue #1077：库快照改为具名线路 DTO，字段由 Rust 序列化契约决定，
        // 不再用 json! 临时拼结构。
        Self::json_string(&crate::api::types::StarMapLibraryViewDto {
            scope,
            entries: mapped,
            folders,
        })
    }

    pub fn create_starmap_library_folder_json(
        &self,
        scope_json: &str,
        parent_folder_id: Option<String>,
        name: &str,
    ) -> ApiResult<String> {
        use crate::starmap::library;
        let scope = Self::parse_library_scope(scope_json)?;
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let folder_id = library::new_folder_id();
        let mut contribution_txn = self.begin_starmaps_contribution_transaction()?;
        let folder = {
            let _core = self.core_write();
            self.prepare_library_object_path(
                &mut contribution_txn,
                library::library_folder_abs_path(&self.app_data_root, &folder_id),
            )?;
            let index = library::ensure_library_index(&self.app_data_root)?;
            library::create_folder_in_index(
                &self.app_data_root,
                index,
                folder_id,
                &scope,
                parent_folder_id,
                name,
            )?
        };
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::library::library_folder_rel_path(
                &folder.folder_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path());
        self.commit_library_transaction(
            &mut contribution_txn,
            &change_set,
            "create_starmap_library_folder",
        )?;
        Self::json_string(&folder)
    }

    pub fn move_starmap_library_entry_json(
        &self,
        entry_id: &str,
        scope_json: &str,
        parent_folder_id: Option<String>,
    ) -> ApiResult<String> {
        let scope = Self::parse_library_scope(scope_json)?;
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        self.update_starmap_library_entry(entry_id, &scope, parent_folder_id, None)
    }

    /// 将画布对象登记为复用素材；已有归属则升级为显式登记，没有则新建。
    ///
    /// 删除素材只写归属 tombstone，本体与画布引用保持不变；因此本入口必须能
    /// 把同一对象重新登记回来：优先恢复原 entry（沿用 entry_id/scope），没有
    /// 历史归属时才按对象当前所属作品新建。
    pub fn show_starmap_library_asset_json(&self, target_json: &str) -> ApiResult<String> {
        use crate::starmap::{library, types::StarMapAssetRef};
        let target: StarMapAssetRef = serde_json::from_str(target_json)?;
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let index = library::ensure_library_index(&self.app_data_root)?;
        let existing = index
            .entries
            .iter()
            .find(|entry| entry.target == target)
            .cloned();
        if let Some(entry) = existing {
            if !entry.automatically_added {
                return Self::json_string(&entry);
            }
            return self.update_starmap_library_entry(
                &entry.entry_id,
                &entry.scope,
                entry.parent_folder_id,
                Some(index),
            );
        }

        let default_scope = self.library_scope_for_asset(&target)?;
        let mut contribution_txn = self.begin_starmaps_contribution_transaction()?;
        self.prepare_library_paths(&mut contribution_txn)?;
        let entry = library::register_missing_entry(&self.app_data_root, &target, &default_scope)?;
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::library::library_entry_rel_path(
                &entry.entry_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path());
        self.commit_library_transaction(
            &mut contribution_txn,
            &change_set,
            "register_starmap_library_asset",
        )?;
        Self::json_string(&entry)
    }

    /// 素材默认归属：节点按第一条画布引用的作品，星图按本体元数据。
    fn library_scope_for_asset(
        &self,
        target: &crate::starmap::types::StarMapAssetRef,
    ) -> ApiResult<crate::starmap::types::StarMapAssetScope> {
        use crate::starmap::types::{StarMapAssetKind, StarMapAssetScope};
        match target.kind {
            StarMapAssetKind::StarMap => {
                let meta = self.core_write().get_starmap(&target.asset_id)?;
                Ok(StarMapAssetScope::from_project_id(
                    meta.project_id.as_deref(),
                ))
            }
            StarMapAssetKind::Node => {
                if crate::starmap::library::load_node_definition(
                    &self.app_data_root,
                    &target.asset_id,
                )?
                .is_none()
                {
                    return Err(WriterError::Other(format!(
                        "素材不存在: {}",
                        target.asset_id
                    )));
                }
                let references =
                    crate::starmap::library::load_reference_index(&self.app_data_root)?;
                let project_id = references
                    .nodes
                    .iter()
                    .find(|reference| reference.asset_id == target.asset_id)
                    .and_then(|reference| reference.project_id.as_deref());
                Ok(StarMapAssetScope::from_project_id(project_id))
            }
        }
    }

    fn update_starmap_library_entry(
        &self,
        entry_id: &str,
        scope: &crate::starmap::types::StarMapAssetScope,
        parent_folder_id: Option<String>,
        index: Option<crate::starmap::types::StarMapLibraryIndex>,
    ) -> ApiResult<String> {
        use crate::starmap::library;
        // 回滚只登记一个对象文件，调用方传入的标识不能变成任意路径。
        if !std::path::Path::new(entry_id)
            .file_name()
            .is_some_and(|name| name == std::ffi::OsStr::new(entry_id))
        {
            return Err(WriterError::Other(format!(
                "invalid library entry ID: {entry_id}"
            )));
        }
        let mut contribution_txn = self.begin_starmaps_contribution_transaction()?;
        let entry = {
            let _core = self.core_write();
            self.prepare_library_object_path(
                &mut contribution_txn,
                library::library_entry_abs_path(&self.app_data_root, entry_id),
            )?;
            let index = match index {
                Some(index) => index,
                None => library::ensure_library_index(&self.app_data_root)?,
            };
            library::move_entry_in_index(
                &self.app_data_root,
                index,
                entry_id,
                scope,
                parent_folder_id,
            )?
        };
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::library::library_entry_rel_path(
                &entry.entry_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path());
        self.commit_library_transaction(
            &mut contribution_txn,
            &change_set,
            "move_starmap_library_entry",
        )?;
        Self::json_string(&entry)
    }

    pub fn add_starmap_node_reference(
        &self,
        starmap_id: &str,
        asset_id: &str,
        x: f64,
        y: f64,
    ) -> ApiResult<crate::api::types::StarMapNodeDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let instance_id = format!("n_{}", uuid::Uuid::new_v4());
        contribution_txn.prepare_paths(&[
            self.app_data_root
                .join(crate::starmap::package_storage::node_rel_path(
                    starmap_id,
                    &instance_id,
                )),
            crate::starmap::library::library_index_abs_path(&self.app_data_root),
            crate::starmap::library::reference_index_abs_path(&self.app_data_root),
        ])?;
        self.register_starmap_before_write(starmap_id, None)?;
        let position = crate::starmap::types::StarMapPoint { x, y };
        let result = self
            .core_write()
            .add_starmap_node_reference(
                starmap_id,
                asset_id,
                position,
                None,
                Some(instance_id.clone()),
            )
            .map_err(WriterError::from)?;
        let node_content = extract_node_search_body(&result.content);
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let entry = crate::search::extractor::extract_starmap_node_entry(
            starmap_id,
            &result.id,
            project_id.as_deref(),
            &result.title,
            &node_content,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapNode,
            &result.id,
            crate::writing_stats::ContributionOperation::Link,
            None,
            Some(&after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::package_storage::node_rel_path(
                starmap_id, &result.id,
            ))
            .add_upsert(crate::starmap::package_storage::graph_meta_rel_path(
                starmap_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path())
            .add_upsert(crate::starmap::library::reference_index_rel_path());
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "add_starmap_node_reference")
        {
            log::warn!("add_starmap_node_reference history failed: {error}");
        }
        Ok(result.into())
    }

    pub fn add_starmap_reference(
        &self,
        host_starmap_id: &str,
        target_starmap_id: &str,
        x: f64,
        y: f64,
    ) -> ApiResult<crate::api::types::StarMapEmbedDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(host_starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let embed_instance_id =
            crate::storage::journal::starmap_child_embed::new_embed_instance_id();
        contribution_txn.prepare_paths(&[
            self.app_data_root
                .join(crate::starmap::package_storage::embed_rel_path(
                    host_starmap_id,
                    &embed_instance_id,
                )),
            crate::starmap::library::library_index_abs_path(&self.app_data_root),
        ])?;
        self.register_starmap_before_write(host_starmap_id, None)?;
        let result = self
            .core_write()
            .add_starmap_reference(
                host_starmap_id,
                target_starmap_id,
                crate::starmap::types::StarMapPoint { x, y },
                Some(embed_instance_id),
            )
            .map_err(WriterError::from)?;
        let project_id = get_starmap_project_id(self, host_starmap_id)?;
        let after = self.get_starmap_graph_snapshot(host_starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            host_starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEmbed,
            &result.instance_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        let entry = crate::search::extractor::extract_starmap_embed_entry(
            host_starmap_id,
            &result.instance_id,
            project_id.as_deref(),
            result.label.as_deref().unwrap_or_default(),
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(host_starmap_id, &mut contribution_txn)?;
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::package_storage::embed_rel_path(
                host_starmap_id,
                &result.instance_id,
            ))
            .add_upsert(crate::starmap::package_storage::graph_meta_rel_path(
                host_starmap_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path());
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "add_starmap_reference")
        {
            log::warn!("add_starmap_reference history failed: {error}");
        }
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            host_starmap_id,
            "starmap_embed",
            &result.instance_id,
        ) {
            log::warn!("failed to append add_starmap_reference structure event: {error}");
        }
        Ok(result.into())
    }

    pub fn copy_starmap_library_asset_json(
        &self,
        target_json: &str,
        scope_json: &str,
        title: Option<String>,
    ) -> ApiResult<String> {
        let target = serde_json::from_str(target_json).map_err(WriterError::from)?;
        let scope = Self::parse_library_scope(scope_json)?;
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = StarmapStoreTransaction::begin(self)?;
        let copied = {
            let mut prepare_paths =
                |paths: &[std::path::PathBuf]| contribution_txn.prepare_paths(paths);
            self.core_write()
                .copy_starmap_library_asset(&target, &scope, title, &mut prepare_paths)
                .map_err(WriterError::from)?
        };
        // 复制不是新的手写输入；沿用当前事务 ID，但以系统来源记录，避免把
        // 副本正文再次计入人类输入速度。
        let mutation_context = crate::writing_stats::current_mutation_context();
        let context = crate::writing_stats::MutationContext::system()
            .with_transaction_id(mutation_context.transaction_id().to_string());
        match copied {
            crate::facade::StarMapAssetCopyResult::Node { asset, definition } => {
                let mut copy_batch = self.begin_contribution_batch();
                // 素材本体创建独立于画布：记录一次 Copy，容器为空。Copy 只
                // 进入证明链，不进入写作字数投影；后续拖入画布只记录 Link。
                let graph = crate::starmap::types::StarMapGraph {
                    starmap_id: String::new(),
                    nodes: vec![definition.instantiate(
                        &asset.asset_id,
                        crate::starmap::types::StarMapPoint { x: 0.0, y: 0.0 },
                    )],
                    ..crate::starmap::types::StarMapGraph::default()
                };
                let delta = crate::writing_stats::starmap_proof::StarMapProofDelta::for_object(
                    "",
                    crate::writing_stats::ContributionObjectType::StarMapNode,
                    &asset.asset_id,
                    crate::writing_stats::ContributionOperation::Copy,
                    None,
                    Some(&graph),
                );
                self.record_contribution_event_with_context_and_delta(
                    &context,
                    scope.project_id().unwrap_or_default(),
                    crate::writing_stats::ContributionObjectType::StarMapNode,
                    &asset.asset_id,
                    crate::writing_stats::ContributionOperation::Copy,
                    None,
                    None,
                    Some(crate::writing_stats::ContributionObjectSnapshot::object(
                        definition.updated_at.to_string(),
                        definition.title.clone(),
                    )),
                    Some(delta),
                )?;
                self.commit_contribution_batch(&mut copy_batch)?;
                let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
                    .add_upsert(crate::starmap::library::node_definition_rel_path(
                        &asset.asset_id,
                    ))
                    .add_upsert(crate::starmap::library::library_index_rel_path());
                // 归属条目是独立对象文件：拿到 entry_id 后登记同一份变更事实。
                if let Some(entry) =
                    crate::starmap::library::find_library_entry(&self.app_data_root, &asset)
                        .map_err(WriterError::from)?
                {
                    change_set = change_set.add_upsert(
                        crate::starmap::library::library_entry_rel_path(&entry.entry_id),
                    );
                }
                self.commit_library_transaction(
                    &mut contribution_txn,
                    &change_set,
                    "copy_starmap_library_asset",
                )?;
                Self::json_string(&asset)
            }
            crate::facade::StarMapAssetCopyResult::StarMap(result) => {
                let copied_starmaps = result
                    .starmaps
                    .iter()
                    .map(|meta| meta.starmap_id.clone())
                    .collect::<Vec<_>>();
                contribution_txn.include_starmaps(&copied_starmaps);
                let mut copy_batch = self.begin_contribution_batch();
                let mut graphs = std::collections::HashMap::new();
                let mut projects = std::collections::HashMap::new();
                let roots_after =
                    Some(crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids);
                for meta in &result.starmaps {
                    let graph = self.get_starmap_graph_snapshot(&meta.starmap_id)?;
                    graphs.insert(meta.starmap_id.clone(), graph);
                    projects.insert(meta.starmap_id.clone(), meta.project_id.clone());
                }
                // 先记录每张新画布的 Meta/Create，再按实际创建顺序记录对象。
                for meta in &result.starmaps {
                    self.record_starmap_meta_with_context(
                        &context,
                        meta.project_id.as_deref(),
                        &meta.starmap_id,
                        crate::writing_stats::ContributionOperation::Create,
                        None,
                        Some(meta),
                        roots_after.clone(),
                    )?;
                }
                let object_lists = [
                    (
                        crate::writing_stats::ContributionObjectType::StarMapNode,
                        &result.nodes,
                    ),
                    (
                        crate::writing_stats::ContributionObjectType::StarMapEmbed,
                        &result.embeds,
                    ),
                    (
                        crate::writing_stats::ContributionObjectType::StarMapEdge,
                        &result.edges,
                    ),
                    (
                        crate::writing_stats::ContributionObjectType::StarMapLink,
                        &result.links,
                    ),
                ];
                for (object_type, objects) in object_lists {
                    for (starmap_id, object_id) in objects {
                        let graph = graphs.get(starmap_id).ok_or_else(|| {
                            WriterError::Other(format!(
                                "copied starmap graph missing for object {object_id}: {starmap_id}"
                            ))
                        })?;
                        self.record_starmap_object_with_context(
                            &context,
                            projects.get(starmap_id).and_then(|p| p.as_deref()),
                            starmap_id,
                            object_type,
                            object_id,
                            crate::writing_stats::ContributionOperation::Copy,
                            None,
                            Some(graph),
                        )?;
                    }
                }
                self.commit_contribution_batch(&mut copy_batch)?;
                let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new();
                for path in &result.change_paths {
                    change_set = change_set.add_upsert(path.clone());
                }
                let asset = crate::starmap::types::StarMapAssetRef::starmap(result.root.starmap_id);
                self.commit_library_transaction(
                    &mut contribution_txn,
                    &change_set,
                    "copy_starmap_library_asset",
                )?;
                Self::json_string(&asset)
            }
        }
    }

    pub fn list_starmap_asset_references_json(&self, target_json: &str) -> ApiResult<String> {
        let target = serde_json::from_str(target_json).map_err(WriterError::from)?;
        let refs = self
            .core_write()
            .list_starmap_asset_references(&target)
            .map_err(WriterError::from)?;
        Self::json_string(&refs)
    }

    /// 取消一个画布实例与共享素材的同步：把实例改绑到独立本体。
    ///
    /// 内容在改绑瞬间复制一份，之后两边互不影响；实例 ID、位置与连线保持
    /// 不变，标签/链接仍按素材身份跟随原素材。返回新本体 ID。该操作只动
    /// 一个实例，素材库登记保持不变。
    pub fn detach_starmap_node_instance_json(
        &self,
        starmap_id: &str,
        instance_id: &str,
    ) -> ApiResult<String> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        let before_node = before
            .nodes
            .iter()
            .find(|node| node.id == instance_id)
            .cloned()
            .ok_or_else(|| WriterError::Other(format!("starmap node not found: {instance_id}")))?;
        let old_asset_id = before_node.resolved_asset_id().to_string();
        let source =
            crate::starmap::library::load_node_definition(&self.app_data_root, &old_asset_id)?
                .ok_or_else(|| {
                    WriterError::Other(format!("node asset not found: {old_asset_id}"))
                })?;
        let now = crate::starmap::now_epoch();
        let new_asset_id = format!("n_{}", uuid::Uuid::new_v4());
        let new_definition = crate::starmap::types::StarMapNodeDefinition {
            asset_id: new_asset_id.clone(),
            created_at: now,
            updated_at: now,
            ..source
        };
        contribution_txn.prepare_paths(&[
            crate::starmap::library::node_definition_abs_path(&self.app_data_root, &new_asset_id),
            self.app_data_root
                .join(crate::starmap::package_storage::node_rel_path(
                    starmap_id,
                    instance_id,
                )),
            crate::starmap::library::reference_index_abs_path(&self.app_data_root),
        ])?;
        crate::starmap::library::save_node_definition(&self.app_data_root, &new_definition)
            .map_err(WriterError::from)?;
        self.core_write()
            .rebind_starmap_node_instance(starmap_id, instance_id, &new_definition)
            .map_err(WriterError::from)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapNode,
            instance_id,
            crate::writing_stats::ContributionOperation::Update,
            Some(&before),
            Some(&after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        let change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::library::node_definition_rel_path(
                &new_asset_id,
            ))
            .add_upsert(crate::starmap::package_storage::node_rel_path(
                starmap_id,
                instance_id,
            ))
            .add_upsert(crate::starmap::package_storage::graph_meta_rel_path(
                starmap_id,
            ))
            .add_upsert(crate::starmap::library::reference_index_rel_path());
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "detach_starmap_node_instance")
        {
            log::warn!("detach_starmap_node_instance history failed: {error}");
        }
        Ok(new_asset_id)
    }

    /// 退出素材库：只把归属写成 tombstone，不删除本体、不改绑画布引用。
    ///
    /// 删除只是撤销“注册”这件事，画布上的节点/星图继续使用原来的共享本体；
    /// 再次注册由 [`Self::show_starmap_library_asset_json`] 恢复同一条归属。
    /// 与 [`Self::delete_starmap_library_asset_json`] 的“引用保护硬删除”不同，
    /// 本入口服务用户从素材库删除，已有引用必须保留。
    pub fn release_starmap_library_asset_json(&self, target_json: &str) -> ApiResult<bool> {
        let target: crate::starmap::types::StarMapAssetRef =
            serde_json::from_str(target_json).map_err(WriterError::from)?;
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let index = crate::starmap::library::ensure_library_index(&self.app_data_root)?;
        let entries: Vec<_> = index
            .entries
            .iter()
            .filter(|entry| entry.target == target)
            .cloned()
            .collect();
        if entries.is_empty() {
            return Ok(true);
        }
        let mut paths = vec![crate::starmap::library::library_index_abs_path(
            &self.app_data_root,
        )];
        for entry in &entries {
            paths.push(crate::starmap::library::library_entry_abs_path(
                &self.app_data_root,
                &entry.entry_id,
            ));
        }
        let mut contribution_txn = self.begin_starmaps_contribution_transaction()?;
        contribution_txn.prepare_paths(&paths)?;
        let written =
            crate::starmap::library::tombstone_library_entries(&self.app_data_root, &entries)?;
        let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::library::library_index_rel_path());
        for path in written {
            change_set = change_set.add_upsert(path);
        }
        self.commit_library_transaction(
            &mut contribution_txn,
            &change_set,
            "release_starmap_library_asset",
        )?;
        Ok(true)
    }

    /// 硬删除素材：星图走完整删除事务；节点要求画布零引用。
    ///
    /// 与 [`Self::release_starmap_library_asset_json`] 的“只撤销注册”不同，
    /// 本入口会删除本体。引用保护失败时返回
    /// `"asset is still referenced by N canvas instance(s)"`，由调用方决定
    /// 是否先释放引用。
    pub fn delete_starmap_library_asset_json(&self, target_json: &str) -> ApiResult<bool> {
        let target: crate::starmap::types::StarMapAssetRef =
            serde_json::from_str(target_json).map_err(WriterError::from)?;
        if matches!(
            &target.kind,
            crate::starmap::types::StarMapAssetKind::StarMap
        ) {
            // 星图本体删除必须走完整 durable 删除事务；该入口自身会做引用保护，
            // 并在成功后清理素材库归属与实例映射。
            log::info!(target: "starmap.library", "delete_asset phase=request kind=starmap");
            let result = self.delete_starmap(&target.asset_id);
            match &result {
                Ok(_) => {
                    log::info!(target: "starmap.library", "delete_asset phase=committed kind=starmap")
                }
                Err(error) => log::warn!(target: "starmap.library",
                    "delete_asset phase=failed kind=starmap error_code={}", error.code()),
            }
            return result;
        }
        let count = self.delete_starmap_node_assets(&[target.asset_id])?[0];
        if count != 0 {
            return Err(WriterError::Other(format!(
                "asset is still referenced by {count} canvas instance(s)"
            )));
        }
        Ok(true)
    }

    /// 删除选中的无引用节点素材并为每个输入返回引用数（零表示已删除）。
    /// 整批共享写锁、引用核验和回滚日志；引用存在的素材保留，持久提交前写入失败整批回滚。
    pub fn delete_starmap_node_assets(&self, asset_ids: &[String]) -> ApiResult<Vec<usize>> {
        use crate::starmap::{library, types::StarMapAssetKind};
        use std::collections::HashSet;

        if asset_ids.is_empty() {
            return Ok(Vec::new());
        }
        if asset_ids.iter().any(|id| {
            id.trim().is_empty() || id == "." || id == ".." || id.contains(['/', '\\', ':', '\0'])
        }) {
            return Err(WriterError::Other("invalid node asset ID".into()));
        }
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let _core = self.core_write();
        let mut transaction = self.begin_starmaps_contribution_transaction()?;
        transaction.prepare_paths(&[
            library::library_index_abs_path(&self.app_data_root),
            library::reference_index_abs_path(&self.app_data_root),
        ])?;
        let wanted: HashSet<_> = asset_ids.iter().map(String::as_str).collect();
        let counts = library::node_asset_reference_counts(&self.app_data_root, &wanted)?;
        let result = asset_ids
            .iter()
            .map(|id| counts.get(id).copied().unwrap_or(0))
            .collect();
        let eligible: HashSet<_> = wanted
            .into_iter()
            .filter(|id| !counts.contains_key(*id))
            .collect();
        if eligible.is_empty() {
            return Ok(result);
        }

        let mut definitions: Vec<_> = eligible.iter().copied().collect();
        definitions.sort_unstable();
        let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(library::library_index_rel_path())
            .add_upsert(library::reference_index_rel_path());
        let mut paths = Vec::new();
        for id in &definitions {
            let rel = library::node_definition_rel_path(id);
            paths.push(self.app_data_root.join(&rel));
            change_set = change_set.add_delete(rel);
        }
        // 旧布局首次读取可能迁移目录；现行布局仅登记实际改动的对象。
        if !library::has_library_objects(&self.app_data_root) {
            paths.extend([
                library::library_entries_dir(&self.app_data_root),
                library::library_folders_dir(&self.app_data_root),
            ]);
            transaction.prepare_paths(&paths)?;
            paths.clear();
        }
        let index = library::ensure_library_index(&self.app_data_root)?;
        let entries: Vec<_> = index
            .entries
            .iter()
            .filter(|entry| {
                entry.target.kind == StarMapAssetKind::Node
                    && eligible.contains(entry.target.asset_id.as_str())
            })
            .collect();
        paths.extend(entries.iter().map(|entry| {
            self.app_data_root
                .join(library::library_entry_rel_path(&entry.entry_id))
        }));
        transaction.prepare_paths(&paths)?;
        for id in definitions {
            library::delete_node_definition(&self.app_data_root, id)?;
        }
        for path in library::tombstone_library_entries(&self.app_data_root, entries)? {
            change_set = change_set.add_upsert(path);
        }
        self.commit_library_transaction(
            &mut transaction,
            &change_set,
            "delete_starmap_library_asset",
        )?;
        Ok(result)
    }

    pub fn remove_starmap_instance(
        &self,
        starmap_id: &str,
        instance_id: &str,
        is_embed: bool,
    ) -> ApiResult<bool> {
        // 必须经过 API 层的删除入口，才能同时完成贡献事件、搜索索引和
        // Workspace 事务；直接调用 facade 会绕过这些副作用。删除入口自己
        // 获取 WorkspaceWriteLock，这里不能先持锁再调用。
        if is_embed {
            self.delete_starmap_embed(starmap_id, instance_id)
        } else {
            self.delete_starmap_node(starmap_id, instance_id)
        }
    }

    /// 按 `root starmap + 路径段` 解析当前层星图。
    ///
    /// 无级星图套星图的当前层身份由 root + segments 决定：逐段走 Core
    /// resolver（`EnterEmbed` / `EnterPortal`），返回最终星图 ID。
    /// 解析失败返回错误，平台端不得回退到点击事件传来的裸目标 ID。
    pub fn resolve_starmap_path(
        &self,
        root_starmap_id: &str,
        segments: Vec<crate::api::types::StarMapPathSegmentDto>,
    ) -> ApiResult<crate::api::types::StarMapResolvedPathDto> {
        let segments = segments
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, crate::error::Error>>()
            .map_err(WriterError::from)?;
        let resolved = self
            .core_write()
            .resolve_starmap_path(root_starmap_id, segments)?;
        Ok(resolved.into())
    }

    pub fn list_starmaps(&self) -> ApiResult<Vec<crate::api::types::StarMapMetaDto>> {
        self.core_write()
            .list_starmaps()
            .map(|v| v.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    pub fn list_root_starmaps(&self) -> ApiResult<Vec<crate::api::types::StarMapMetaDto>> {
        self.core_write()
            .list_root_starmaps()
            .map(|v| v.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    /// Read only the target IDs of the canvas's immediate embeds.
    pub fn starmap_child_ids(&self, starmap_id: &str) -> ApiResult<Vec<String>> {
        if starmap_id.trim().is_empty()
            || matches!(starmap_id, "." | "..")
            || starmap_id.contains(['/', '\\', ':', '\0'])
        {
            return Err(WriterError::Other("invalid starmap ID".into()));
        }
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        self.core_read()
            .starmap_child_ids(starmap_id)
            .map_err(Into::into)
    }

    pub fn starmap_cover_counts(
        &self,
        starmap_id: &str,
    ) -> ApiResult<crate::api::types::StarMapCoverCountsDto> {
        let (node_count, edge_count, link_count) =
            self.core_read().starmap_cover_counts(starmap_id)?;
        Ok(crate::api::types::StarMapCoverCountsDto {
            node_count,
            edge_count,
            link_count,
        })
    }

    pub fn list_starmaps_for_project(
        &self,
        project_id: &str,
    ) -> ApiResult<Vec<crate::api::types::StarMapMetaDto>> {
        self.core_write()
            .list_starmaps_bound_to_project(project_id)
            .map(|v| v.into_iter().map(Into::into).collect())
            .map_err(Into::into)
    }

    pub fn get_starmap(&self, starmap_id: &str) -> ApiResult<crate::api::types::StarMapMetaDto> {
        self.core_write()
            .get_starmap(starmap_id)
            .map(Into::into)
            .map_err(Into::into)
    }

    pub fn create_starmap(
        &self,
        title: &str,
        desc: &str,
        template_id: Option<&str>,
    ) -> ApiResult<crate::api::types::StarMapMetaDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let starmap_id = format!("sm_{}", uuid::Uuid::new_v4());
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_creation_contribution_transaction(&starmap_id)?,
        );
        let history_token = crate::storage::journal::workspace_change::new_token();
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        //   用 _with_changes 版本拿变更集，
        // 调 record_workspace_change_set_history 记录本地历史。
        let (result, change_set) = self
            .core_write()
            .create_starmap_with_id_with_changes(&starmap_id, title, desc, template_id)
            .map_err(WriterError::from)?;
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::CreateStarMap,
        )?;
        let project_id = result.project_id.as_deref();
        let entry = crate::search::extractor::extract_starmap_title_entry(
            &result.starmap_id,
            project_id,
            title,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let context = crate::writing_stats::current_mutation_context();
        let after_meta = self.core_write().get_starmap(&result.starmap_id)?;
        let roots_after = Some(crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids);
        self.record_starmap_meta_with_context(
            &context,
            project_id,
            &result.starmap_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after_meta),
            roots_after,
        )?;
        let graph = self.get_starmap_graph_snapshot(&result.starmap_id)?;
        for node in &graph.nodes {
            self.record_starmap_object_with_context(
                &context,
                project_id,
                &result.starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapNode,
                &node.id,
                crate::writing_stats::ContributionOperation::Create,
                None,
                Some(&graph),
            )?;
        }
        for edge in &graph.edges {
            self.record_starmap_object_with_context(
                &context,
                project_id,
                &result.starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapEdge,
                &edge.id,
                crate::writing_stats::ContributionOperation::Create,
                None,
                Some(&graph),
            )?;
        }
        for embed in &graph.embeds {
            self.record_starmap_object_with_context(
                &context,
                project_id,
                &result.starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapEmbed,
                &embed.instance_id,
                crate::writing_stats::ContributionOperation::Create,
                None,
                Some(&graph),
            )?;
        }
        for link in &graph.links {
            self.record_starmap_object_with_context(
                &context,
                project_id,
                &result.starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapLink,
                &link.link_id,
                crate::writing_stats::ContributionOperation::Create,
                None,
                Some(&graph),
            )?;
        }
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(&result.starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "create_starmap: mark_local_applied failed for {}: {} — journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "create_starmap");
        let result_dto: crate::api::types::StarMapMetaDto = result.into();
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            &result_dto.starmap_id,
            "starmap",
            &result_dto.starmap_id,
        ) {
            log::warn!("failed to append create_starmap structure event: {error}");
        }
        Ok(result_dto)
    }

    pub fn add_starmap_node(
        &self,
        starmap_id: &str,
        node: crate::api::types::StarMapNodeDto,
        x: f64,
        y: f64,
    ) -> ApiResult<crate::api::types::StarMapNodeDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        contribution_txn.prepare_paths(&[
            crate::starmap::library::library_index_abs_path(&self.app_data_root),
            crate::starmap::library::reference_index_abs_path(&self.app_data_root),
            crate::starmap::library::node_definition_abs_path(&self.app_data_root, &node.id),
        ])?;
        self.register_starmap_before_write(starmap_id, None)?;
        let result = self
            .core_write()
            .add_starmap_node(
                starmap_id,
                node.try_into().map_err(WriterError::from)?,
                x,
                y,
            )
            .map_err(WriterError::from)?;
        let node_content = extract_node_search_body(&result.content);
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let entry = crate::search::extractor::extract_starmap_node_entry(
            starmap_id,
            &result.id,
            project_id.as_deref(),
            &result.title,
            &node_content,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapNode,
            &result.id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        let mut change_set = crate::storage::workspace_git::WorkspaceChangeSet::new()
            .add_upsert(crate::starmap::package_storage::node_rel_path(
                starmap_id, &result.id,
            ))
            .add_upsert(crate::starmap::package_storage::graph_meta_rel_path(
                starmap_id,
            ))
            .add_upsert(crate::starmap::library::library_index_rel_path())
            .add_upsert(crate::starmap::library::reference_index_rel_path())
            .add_upsert(crate::starmap::library::node_definition_rel_path(
                &result.asset_id,
            ));
        // 新素材的归属条目是独立对象文件；已有素材不重复登记。
        if let Some(entry) = crate::starmap::library::find_library_entry(
            &self.app_data_root,
            &crate::starmap::types::StarMapAssetRef::node(&result.asset_id),
        )
        .map_err(WriterError::from)?
        {
            change_set = change_set.add_upsert(crate::starmap::library::library_entry_rel_path(
                &entry.entry_id,
            ));
        }
        if let Err(error) =
            self.record_workspace_change_set_history(&change_set, "add_starmap_node")
        {
            log::warn!("add_starmap_node history failed: {error}");
        }
        Ok(result.into())
    }

    pub fn rename_starmap(
        &self,
        starmap_id: &str,
        new_title: &str,
    ) -> ApiResult<crate::api::types::StarMapMetaDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        // 原样确认不修改元数据，不进入贡献/历史事务。
        let before_meta = self.core_read().get_starmap(starmap_id)?;
        if before_meta.title == new_title {
            return Ok(before_meta.into());
        }
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_contribution_transaction()?,
        );
        let mut contribution_batch = self.begin_contribution_batch();
        let history_token = crate::storage::journal::workspace_change::new_token();
        // rename 直接写 meta：必须在修改前登记具体文件，来源事务才能回滚。
        contribution_txn.prepare_paths(&[self
            .app_data_root
            .join("starmaps")
            .join(format!("{}.meta.json", starmap_id))])?;
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        //   用 _with_changes 版本记录本地历史。
        let before_graph = self.get_starmap_graph_snapshot(starmap_id)?;
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&before_meta),
            &before_graph,
            &roots_before,
        );
        let (result, change_set) = self
            .core_write()
            .rename_starmap_with_changes(starmap_id, new_title)
            .map_err(WriterError::from)?;
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::RenameStarMap,
        )?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let entry = crate::search::extractor::extract_starmap_title_entry(
            starmap_id,
            project_id.as_deref(),
            new_title,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        // after 快照先落到局部变量再传引用：直接写在实参里会让 `core_write()`
        // 的 guard 活到整条调用语句结束，而贡献记录内部还会再取一次 core 写锁
        // （starmap_meta_replay_baseline），同一线程自锁。
        let after_meta = self.core_write().get_starmap(starmap_id)?;
        let roots_after = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.record_starmap_meta_with_context(
            &crate::writing_stats::current_mutation_context(),
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionOperation::Update,
            Some(&before_meta),
            Some(&after_meta),
            Some(roots_after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "rename_starmap: mark_local_applied failed for {}: {} — journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "rename_starmap");
        if before_meta.title != result.title {
            if let Err(error) = crate::storage::workspace_events::append_structure_event(
                &self.app_data_root,
                starmap_id,
                "starmap",
                starmap_id,
            ) {
                log::warn!("failed to append renamed starmap event: {error}");
            }
        }
        let result_dto: crate::api::types::StarMapMetaDto = result.into();
        Ok(result_dto)
    }

    pub fn delete_starmap(&self, starmap_id: &str) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_delete_contribution_transaction(starmap_id)?,
        );
        let history_token = crate::storage::journal::workspace_change::new_token();
        // 删除 journal 本身也是本次来源事务的产物：先登记为“原本不存在”，
        // 来源回滚时随对象一起删除，避免恢复流程重放已回滚的删除。
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        let mut contribution_batch = self.begin_contribution_batch();
        //   durable 删除事务：先 plan（不碰磁盘，构造完整 PlannedStarmapDelete
        // 含固定 trash 路径和完整 sync_delete_facts），再 save_pending 落盘 journal，
        // 再 apply planned delete（rename + 写 tombstone），再推进 journal 阶段。
        // 只有 save_pending 成功后才允许动本地文件，保证删除事实在物理删除前已持久化。
        // Git history 只在本来源事务提交后补记；history 失败时 journal 保留，
        // 由启动恢复用同一 token 幂等补记。
        //
        //   搜索索引是派生数据，必须在删除事实 durable 成功后才删除。
        // 之前一进函数就删搜索索引，如果 plan_delete_starmap 因外部引用拒绝删除、
        // 或 save_pending 失败，星图还在但搜索索引已经没了。现在把搜索索引删除
        // 移到 apply_planned_delete_starmap 成功 + mark_local_applied 之后。
        let before_meta = self.core_write().get_starmap(starmap_id)?;
        let contribution_project = before_meta.project_id.clone().unwrap_or_default();
        let before_graph = self.get_starmap_graph_snapshot(starmap_id)?;
        // 删除后对象已不存在：证明基线必须来自删除前的真实快照，不能等
        // record_* 时再读盘。
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&before_meta),
            &before_graph,
            &roots_before,
        );
        let device_id = crate::settings::load_device_info(&self.app_data_root)?.device_id;
        // 先 flush 全部 dirty starmap stores，确保引用扫描读到最新磁盘数据。
        self.core_write().flush_all_starmap_stores()?;
        self.core_write().remove_starmap_store(starmap_id);
        let (mut change_set, planned) =
            crate::storage::journal::starmap_delete::plan_delete_starmap(
                &self.app_data_root,
                starmap_id,
                &device_id,
            )
            .map_err(WriterError::from)?;
        // 登记与本体一起提交；不可在删除成功之后尽力而为地清理。
        use crate::starmap::library;
        let target = crate::starmap::types::StarMapAssetRef::starmap(starmap_id);
        let library_index = library::ensure_library_index(&self.app_data_root)?;
        let entry_paths: Vec<_> = library_index
            .entries
            .iter()
            .filter(|entry| entry.target == target)
            .map(|entry| library::library_entry_rel_path(&entry.entry_id))
            .collect();
        if !entry_paths.is_empty() {
            let mut rollback_paths: Vec<_> = entry_paths
                .iter()
                .map(|path| self.app_data_root.join(path))
                .collect();
            rollback_paths.push(library::library_index_abs_path(&self.app_data_root));
            contribution_txn.prepare_paths(&rollback_paths)?;
            for path in entry_paths {
                change_set = change_set.add_upsert(path);
            }
        }
        // 先落盘 journal（phase=Pending，包含完整 facts/固定 trash path），确保崩溃后能恢复。
        let planned_workspace = planned.to_workspace_planned();
        let journal =
            crate::storage::journal::workspace_change::WorkspaceChangeJournal::save_pending_with_token(
                &self.app_data_root,
                &history_token,
                &change_set,
                &device_id,
                crate::storage::journal::workspace_change::WorkspaceChangeOpType::DeleteStarMap,
                Some(planned_workspace.delete_target.clone()),
                Some(planned_workspace.clone()),
            )
            .map_err(|e| {
                log::warn!(
                    "delete_starmap: save_pending journal failed: {} — aborting before physical delete",
                    e
                );
                WriterError::Other(format!("delete_starmap: save_pending journal failed: {e}"))
            })?;
        library::remove_entries_for_asset_from_index(&self.app_data_root, &target, &library_index)?;
        // journal 落盘成功，执行物理删除（消费 plan 中固定的 trash 路径和 facts）。
        if let Err(e) = crate::storage::journal::starmap_delete::apply_planned_delete_starmap(
            &self.app_data_root,
            starmap_id,
            &planned,
        )
        .map_err(WriterError::from)
        {
            log::warn!(
                "delete_starmap: physical delete failed: {} — journal retained for recovery",
                e
            );
            return Err(e);
        }
        // 物理删除成功后失效路径依赖索引：remove_starmap_store 已在删除前失效一次，
        // 但期间可能有其他线程惰性重建了索引。物理删除后磁盘数据已变，再次失效
        // 确保索引不持有已删除图的 entry（问题1）。
        self.core_write().invalidate_path_dependency_index();
        // 本地删除已完成，推进到 LocalApplied。
        if let Err(e) = journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "delete_starmap: mark_local_applied failed: {} — journal retained for recovery",
                e
            );
        }
        //   搜索索引删除：本地删除已 durable 成功（apply + mark_local_applied），
        // 现在才把删除动作挂到来源事务；只有事务 Committed/ObjectApplied 后
        // 才真正清理派生索引，Prepared 回滚时原搜索条目保持不变。
        for prefix in &[
            format!("starmap:{}", starmap_id),
            format!("starmap_node:{}:", starmap_id),
            format!("starmap_edge:{}:", starmap_id),
            format!("starmap_link:{}:", starmap_id),
            format!("starmap_embed:{}:", starmap_id),
        ] {
            contribution_txn.enqueue_search_prefix_delete(prefix.clone());
        }
        let context = crate::writing_stats::current_mutation_context();
        let roots_after = Some(crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids);
        self.record_starmap_meta_with_context(
            &context,
            Some(&contribution_project),
            starmap_id,
            crate::writing_stats::ContributionOperation::Delete,
            Some(&before_meta),
            None,
            roots_after,
        )?;
        for node in &before_graph.nodes {
            self.record_starmap_object_with_context(
                &context,
                Some(&contribution_project),
                starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapNode,
                &node.id,
                crate::writing_stats::ContributionOperation::Delete,
                Some(&before_graph),
                None,
            )?;
        }
        for edge in &before_graph.edges {
            self.record_starmap_object_with_context(
                &context,
                Some(&contribution_project),
                starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapEdge,
                &edge.id,
                crate::writing_stats::ContributionOperation::Delete,
                Some(&before_graph),
                None,
            )?;
        }
        for embed in &before_graph.embeds {
            self.record_starmap_object_with_context(
                &context,
                Some(&contribution_project),
                starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapEmbed,
                &embed.instance_id,
                crate::writing_stats::ContributionOperation::Delete,
                Some(&before_graph),
                None,
            )?;
        }
        for link in &before_graph.links {
            self.record_starmap_object_with_context(
                &context,
                Some(&contribution_project),
                starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapLink,
                &link.link_id,
                crate::writing_stats::ContributionOperation::Delete,
                Some(&before_graph),
                None,
            )?;
        }
        self.commit_contribution_batch(&mut contribution_batch)?;
        // 对象删除与来源事件 durable 后才允许写 Git history；journal 处于
        // LocalApplied，history 失败会在下次启动用同一 token 幂等补记。
        contribution_txn.commit()?;
        self.finish_starmap_history_journal(&journal, "delete_starmap");
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            starmap_id,
            "starmap",
            starmap_id,
        ) {
            log::warn!("failed to append delete_starmap structure event: {error}");
        }
        if let Err(error) = crate::starmap::library::remove_starmap_instance_records(
            &self.app_data_root,
            starmap_id,
        ) {
            log::warn!("delete_starmap: failed to remove library node instances: {error}");
        }
        Ok(true)
    }

    // TODO(#597): 既有代码可读性技术债，待后续重构拆分
    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::type_complexity
    )]
    pub fn bind_starmap_to_project(&self, starmap_id: &str, project_id: &str) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_contribution_transaction()?,
        );
        let mut contribution_batch = self.begin_contribution_batch();
        let history_token = crate::storage::journal::workspace_change::new_token();
        // bind 直接写 meta，并可能先写 index；两者都要进入来源事务备份清单。
        contribution_txn.prepare_paths(&[
            self.app_data_root
                .join("starmaps")
                .join(format!("{}.meta.json", starmap_id)),
            self.app_data_root.join("starmaps/index.json"),
        ])?;
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        let before_meta = self.core_write().get_starmap(starmap_id)?;
        let before_graph = self.get_starmap_graph_snapshot(starmap_id)?;
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&before_meta),
            &before_graph,
            &roots_before,
        );
        //   用 _with_changes 版本记录本地历史。
        let change_set = self
            .core_write()
            .bind_starmap_to_project_with_changes(starmap_id, project_id)?;
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::BindStarMap,
        )?;
        let meta = self
            .core_write()
            .get_starmap(starmap_id)
            .map_err(WriterError::from)?;
        let entry = crate::search::extractor::extract_starmap_title_entry(
            starmap_id,
            Some(project_id),
            &meta.title,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        // 绑定不改图内容：复用操作开始时的快照，避免事后二次读图。
        let graph = before_graph;
        for node in &graph.nodes {
            if let Some(update) = crate::search::extractor::starmap_node_scope_update(
                &self.app_data_root,
                starmap_id,
                &node.id,
                Some(project_id),
                before_meta.project_id.as_deref() != Some(project_id),
            ) {
                contribution_txn.enqueue_search_update(update);
            }
        }
        for edge in &graph.edges {
            let label = edge.label.as_deref().unwrap_or("");
            if !label.is_empty() {
                let entry = crate::search::extractor::extract_starmap_edge_entry(
                    starmap_id,
                    &edge.id,
                    Some(project_id),
                    label,
                );
                contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                    action: crate::search::SearchIndexAction::Upsert,
                    object_id: entry.object_id.clone(),
                    scope: entry.scope,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    target: Some(entry.target.clone()),
                });
            }
        }
        for link in &graph.links {
            let label = link.label.as_deref().unwrap_or("");
            if !label.is_empty() {
                let entry = crate::search::extractor::extract_starmap_link_entry(
                    starmap_id,
                    &link.link_id,
                    Some(project_id),
                    label,
                );
                contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                    action: crate::search::SearchIndexAction::Upsert,
                    object_id: entry.object_id.clone(),
                    scope: entry.scope,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    target: Some(entry.target.clone()),
                });
            }
        }
        for embed in &graph.embeds {
            let label = embed.label.as_deref().unwrap_or("");
            let entry = crate::search::extractor::extract_starmap_embed_entry(
                starmap_id,
                &embed.instance_id,
                Some(project_id),
                label,
            );
            contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                action: crate::search::SearchIndexAction::Upsert,
                object_id: entry.object_id.clone(),
                scope: entry.scope,
                title: entry.title.clone(),
                body: entry.body.clone(),
                target: Some(entry.target.clone()),
            });
        }
        let roots_after = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.record_starmap_meta_with_context(
            &crate::writing_stats::current_mutation_context(),
            Some(project_id),
            starmap_id,
            crate::writing_stats::ContributionOperation::Link,
            Some(&before_meta),
            Some(&meta),
            Some(roots_after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "bind_starmap_to_project: mark_local_applied failed for {}: {} — journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "bind_starmap_to_project");
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            starmap_id,
            "starmap_binding",
            project_id,
        ) {
            log::warn!("failed to append bind structure event: {error}");
        }
        Ok(true)
    }

    // TODO(#597): 既有代码可读性技术债，待后续重构拆分
    #[allow(
        clippy::too_many_lines,
        clippy::cognitive_complexity,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::type_complexity
    )]
    pub fn unbind_starmap_from_project(&self, starmap_id: &str) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = StarmapStoreTransaction::from_transaction(
            self,
            self.begin_starmap_contribution_transaction()?,
        );
        let mut contribution_batch = self.begin_contribution_batch();
        let history_token = crate::storage::journal::workspace_change::new_token();
        // unbind 直接写 meta，并可能先写 index；两者都要进入来源事务备份清单。
        contribution_txn.prepare_paths(&[
            self.app_data_root
                .join("starmaps")
                .join(format!("{}.meta.json", starmap_id)),
            self.app_data_root.join("starmaps/index.json"),
        ])?;
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        let before_meta = self.core_write().get_starmap(starmap_id)?;
        let before_graph = self.get_starmap_graph_snapshot(starmap_id)?;
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&before_meta),
            &before_graph,
            &roots_before,
        );
        //   用 _with_changes 版本记录本地历史。
        let change_set = self
            .core_write()
            .unbind_starmap_from_project_with_changes(starmap_id)?;
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::UnbindStarMap,
        )?;
        let meta = self
            .core_write()
            .get_starmap(starmap_id)
            .map_err(WriterError::from)?;
        let entry =
            crate::search::extractor::extract_starmap_title_entry(starmap_id, None, &meta.title);
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        // 解绑不改图内容：复用操作开始时的快照。
        let graph = before_graph;
        for node in &graph.nodes {
            if let Some(update) = crate::search::extractor::starmap_node_scope_update(
                &self.app_data_root,
                starmap_id,
                &node.id,
                None,
                before_meta.project_id.is_some(),
            ) {
                contribution_txn.enqueue_search_update(update);
            }
        }
        for edge in &graph.edges {
            let label = edge.label.as_deref().unwrap_or("");
            if !label.is_empty() {
                let entry = crate::search::extractor::extract_starmap_edge_entry(
                    starmap_id, &edge.id, None, label,
                );
                contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                    action: crate::search::SearchIndexAction::Upsert,
                    object_id: entry.object_id.clone(),
                    scope: entry.scope,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    target: Some(entry.target.clone()),
                });
            }
        }
        for link in &graph.links {
            let label = link.label.as_deref().unwrap_or("");
            if !label.is_empty() {
                let entry = crate::search::extractor::extract_starmap_link_entry(
                    starmap_id,
                    &link.link_id,
                    None,
                    label,
                );
                contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                    action: crate::search::SearchIndexAction::Upsert,
                    object_id: entry.object_id.clone(),
                    scope: entry.scope,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    target: Some(entry.target.clone()),
                });
            }
        }
        for embed in &graph.embeds {
            let label = embed.label.as_deref().unwrap_or("");
            let entry = crate::search::extractor::extract_starmap_embed_entry(
                starmap_id,
                &embed.instance_id,
                None,
                label,
            );
            contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                action: crate::search::SearchIndexAction::Upsert,
                object_id: entry.object_id.clone(),
                scope: entry.scope,
                title: entry.title.clone(),
                body: entry.body.clone(),
                target: Some(entry.target.clone()),
            });
        }
        let contribution_project = before_meta.project_id.clone().unwrap_or_default();
        let roots_after = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.record_starmap_meta_with_context(
            &crate::writing_stats::current_mutation_context(),
            Some(&contribution_project),
            starmap_id,
            crate::writing_stats::ContributionOperation::Unlink,
            Some(&before_meta),
            Some(&meta),
            Some(roots_after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "unbind_starmap_from_project: mark_local_applied failed for {}: {} — \
                 journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "unbind_starmap_from_project");
        if let Err(error) = crate::storage::workspace_events::append_structure_event(
            &self.app_data_root,
            starmap_id,
            "starmap_unbind",
            starmap_id,
        ) {
            log::warn!("failed to append unbind structure event: {error}");
        }
        Ok(true)
    }

    ///   刷新单个 starmap 在搜索索引中的条目。
    ///
    /// 只更新搜索索引，不调用 core 层 unbind，不记录 history。
    /// 供 `delete_project` 在 core 层 `unbind_starmaps` 成功后刷新搜索索引使用。
    /// 读取最新的 starmap meta + graph，把 title/node/edge/link/embed
    /// 条目更新到全局索引（project_id 已清空）；缺少共享定义的节点不迁移旧范围的缓存。
    #[allow(clippy::too_many_lines, clippy::excessive_nesting)]
    pub(crate) fn refresh_starmap_search_index(&self, starmap_id: &str) {
        let meta = match self.core_write().get_starmap(starmap_id) {
            Ok(m) => m,
            Err(error) => {
                // 索引是派生缓存：对象已不存在时跳过；其它读取错误记录后
                // 跳过，下一次显式重建/写操作会补齐。
                if !matches!(error, crate::error::Error::Io(ref io) if io.kind() == std::io::ErrorKind::NotFound)
                {
                    log::warn!("skip starmap search index refresh for {starmap_id}: {error}");
                }
                return;
            }
        };
        let entry =
            crate::search::extractor::extract_starmap_title_entry(starmap_id, None, &meta.title);
        self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let graph = match self.core_write().get_starmap_graph(starmap_id) {
            Ok(graph) => graph,
            Err(error) => {
                log::warn!("starmap {starmap_id} graph unavailable, indexing title only: {error}");
                return;
            }
        };
        {
            for node in &graph.nodes {
                if let Some(update) = crate::search::extractor::starmap_node_scope_update(
                    &self.app_data_root,
                    starmap_id,
                    &node.id,
                    None,
                    true,
                ) {
                    self.enqueue_search_index_update(update);
                }
            }
            for edge in &graph.edges {
                let label = edge.label.as_deref().unwrap_or("");
                if !label.is_empty() {
                    let entry = crate::search::extractor::extract_starmap_edge_entry(
                        starmap_id, &edge.id, None, label,
                    );
                    self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
                        action: crate::search::SearchIndexAction::Upsert,
                        object_id: entry.object_id.clone(),
                        scope: entry.scope,
                        title: entry.title.clone(),
                        body: entry.body.clone(),
                        target: Some(entry.target.clone()),
                    });
                }
            }
            for link in &graph.links {
                let label = link.label.as_deref().unwrap_or("");
                if !label.is_empty() {
                    let entry = crate::search::extractor::extract_starmap_link_entry(
                        starmap_id,
                        &link.link_id,
                        None,
                        label,
                    );
                    self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
                        action: crate::search::SearchIndexAction::Upsert,
                        object_id: entry.object_id.clone(),
                        scope: entry.scope,
                        title: entry.title.clone(),
                        body: entry.body.clone(),
                        target: Some(entry.target.clone()),
                    });
                }
            }
            for embed in &graph.embeds {
                let label = embed.label.as_deref().unwrap_or("");
                let entry = crate::search::extractor::extract_starmap_embed_entry(
                    starmap_id,
                    &embed.instance_id,
                    None,
                    label,
                );
                self.enqueue_search_index_update(crate::search::SearchIndexUpdate {
                    action: crate::search::SearchIndexAction::Upsert,
                    object_id: entry.object_id.clone(),
                    scope: entry.scope,
                    title: entry.title.clone(),
                    body: entry.body.clone(),
                    target: Some(entry.target.clone()),
                });
            }
        }
    }

    pub fn set_main_starmap_for_project(
        &self,
        starmap_id: &str,
        project_id: &str,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_contribution_transaction()?;
        let history_token = crate::storage::journal::workspace_change::new_token();
        // set_main 直接写 starmaps/index.json；先登记备份并按统一阶段补 history。
        contribution_txn.prepare_paths(&[self.app_data_root.join("starmaps/index.json")])?;
        self.register_starmap_history_journal(&mut contribution_txn, &history_token)?;
        let mut contribution_batch = self.begin_contribution_batch();
        // 变更前读取真实主图关系：旧主图可能尚未设置（None），索引或 meta 读取
        // 失败必须直接报错；新主图必须真实存在，不能伪造一个 meta 充当 before。
        let previous_before = self.core_write().get_main_starmap_for_project(project_id)?;
        let new_before = self.core_write().get_starmap(starmap_id)?;
        // 主图关系的变化也进入证明：变更前抓取两张图的真实快照与根列表，
        // 事后不再读盘（旧主图/新主图都可能在本事务中改变映射）。
        let new_before_graph = self.get_starmap_graph_snapshot(starmap_id)?;
        let previous_before_graph = match previous_before.as_ref() {
            Some(previous) => Some(self.get_starmap_graph_snapshot(&previous.starmap_id)?),
            None => None,
        };
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&new_before),
            &new_before_graph,
            &roots_before,
        );
        if let (Some(previous), Some(graph)) =
            (previous_before.as_ref(), previous_before_graph.as_ref())
        {
            self.register_starmap_batch_snapshot(
                &previous.starmap_id,
                Some(previous),
                graph,
                &roots_before,
            );
        }
        //   用 _with_changes 版本记录本地历史。
        let change_set = self
            .core_write()
            .set_main_starmap_for_project_with_changes(starmap_id, project_id)
            .map_err(crate::api::error::WriterError::from)?;
        if change_set.is_empty() {
            // 核心确认主图映射没有实际变化（原主图就是新主图），也不再生成
            // 伪 Link/Unlink；此前的存在性与项目绑定校验已经由核心完成。
            return Ok(true);
        }
        let history_journal = self.save_starmap_history_journal(
            &history_token,
            &change_set,
            crate::storage::journal::workspace_change::WorkspaceChangeOpType::SetMainStarMap,
        )?;
        let context = crate::writing_stats::current_mutation_context();
        let roots_after = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        if let Some(previous_before) = previous_before {
            // 旧主图只失去 main 映射，项目绑定仍然存在：after 取变更后的真实 meta，
            // 不能用 None 冒充“已解绑”。
            let previous_after = self.core_write().get_starmap(&previous_before.starmap_id)?;
            self.record_starmap_meta_with_context(
                &context,
                Some(project_id),
                &previous_before.starmap_id,
                crate::writing_stats::ContributionOperation::Unlink,
                Some(&previous_before),
                Some(&previous_after),
                Some(roots_after.clone()),
            )?;
        }
        let new_after = self.core_write().get_starmap(starmap_id)?;
        self.record_starmap_meta_with_context(
            &context,
            Some(project_id),
            starmap_id,
            crate::writing_stats::ContributionOperation::Link,
            Some(&new_before),
            Some(&new_after),
            Some(roots_after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        if let Err(e) = history_journal.mark_local_applied(&self.app_data_root) {
            log::warn!(
                "set_main_starmap_for_project: mark_local_applied failed for {}: {} — \
                 journal retained",
                history_journal.token,
                e
            );
        }
        self.finish_starmap_history_journal(&history_journal, "set_main_starmap_for_project");
        Ok(true)
    }

    pub fn get_main_starmap_for_project(
        &self,
        project_id: &str,
    ) -> ApiResult<Option<crate::api::types::StarMapMetaDto>> {
        self.core_write()
            .get_main_starmap_for_project(project_id)
            .map(|opt| opt.map(Into::into))
            .map_err(Into::into)
    }

    pub fn update_starmap_node(
        &self,
        starmap_id: &str,
        node_id: &str,
        patch: crate::api::types::StarMapNodePatchDto,
    ) -> ApiResult<crate::api::types::StarMapNodeDto> {
        self.update_starmap_node_expected(starmap_id, node_id, patch, None)
    }

    /// 更新节点，并校验调用方读取到的对象版本。
    ///
    /// `expected_revision` 来自 `StarMapNodeDto.updated_at`。版本不一致时返回
    /// `WriterError::Conflict`，调用方必须重新读取后再提交，不能覆盖别人的修改。
    pub fn update_starmap_node_expected(
        &self,
        starmap_id: &str,
        node_id: &str,
        patch: crate::api::types::StarMapNodePatchDto,
        expected_revision: Option<u64>,
    ) -> ApiResult<crate::api::types::StarMapNodeDto> {
        self.update_starmap_node_expected_with_material(
            starmap_id,
            node_id,
            patch,
            expected_revision,
            None,
        )
    }

    /// For a library edit the sole authored event belongs to the shared asset.
    /// Canvas snapshots still receive system propagation for replay and search.
    pub(super) fn update_starmap_node_expected_with_material(
        &self,
        starmap_id: &str,
        node_id: &str,
        patch: crate::api::types::StarMapNodePatchDto,
        expected_revision: Option<u64>,
        material: Option<(
            &crate::starmap::types::StarMapAssetScope,
            &crate::starmap::types::StarMapNodeDefinition,
        )>,
    ) -> ApiResult<crate::api::types::StarMapNodeDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .nodes
                .iter()
                .find(|node| node.id == node_id)
                .map(|node| node.updated_at),
            expected_revision,
            "node",
            node_id,
        )?;
        let trajectory = patch.trajectory.clone();
        let expected_definition_revision = patch.expected_definition_revision;
        let shared_changed = node_patch_has_shared_fields(&patch);
        let position_changed = patch.position.is_some();
        let definition_asset = if shared_changed {
            Some(
                self.starmap_asset_bindings(starmap_id)?
                    .into_iter()
                    .find(|binding| binding.instance_id == node_id)
                    .map(|binding| binding.asset_id)
                    .unwrap_or_else(|| node_id.to_string()),
            )
        } else {
            None
        };
        let affected_instances = if shared_changed {
            self.shared_node_instances(starmap_id, node_id)?
        } else {
            vec![(starmap_id.to_string(), node_id.to_string())]
        };
        let mut affected_starmaps: Vec<String> = affected_instances
            .iter()
            .map(|(owner, _)| owner.clone())
            .collect();
        affected_starmaps.sort();
        affected_starmaps.dedup();
        contribution_txn.include_starmaps(&affected_starmaps);
        let mut before_graphs = std::collections::HashMap::new();
        before_graphs.insert(starmap_id.to_string(), before.clone());
        for affected_starmap in &affected_starmaps {
            if before_graphs.contains_key(affected_starmap) {
                continue;
            }
            let graph = self.read_contribution_starmap_graph(affected_starmap)?;
            before_graphs.insert(affected_starmap.clone(), graph);
        }
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        for affected_starmap in &affected_starmaps {
            let meta = self.core_write().get_starmap(affected_starmap)?;
            let Some(graph) = before_graphs.get(affected_starmap) else {
                return Err(WriterError::Other(format!(
                    "shared node update: missing pre-update graph for starmap {affected_starmap}"
                )));
            };
            self.register_starmap_batch_snapshot(
                affected_starmap,
                Some(&meta),
                graph,
                &roots_before,
            );
        }
        if let Some(definition_asset) = definition_asset.as_deref() {
            // 共享定义是唯一内容源；实例文件不因内容修改而重写。共享定义、
            // 库归属索引和反向索引都会在 facade 更新阶段直接落盘，必须在
            // 调用前登记，提交失败时才能一起恢复。
            contribution_txn.prepare_paths(&[
                crate::starmap::library::node_definition_abs_path(
                    &self.app_data_root,
                    definition_asset,
                ),
                crate::starmap::library::reference_index_abs_path(&self.app_data_root),
                crate::starmap::library::library_index_abs_path(&self.app_data_root),
            ])?;
        }
        let result = self
            .core_write()
            .update_starmap_node_with_revisions(
                starmap_id,
                node_id,
                patch.try_into().map_err(WriterError::from)?,
                expected_definition_revision,
                expected_revision,
            )
            .map_err(WriterError::from)?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        let mut after_graphs = std::collections::HashMap::new();
        after_graphs.insert(starmap_id.to_string(), after.clone());
        for affected_starmap in &affected_starmaps {
            if after_graphs.contains_key(affected_starmap) {
                continue;
            }
            let graph = self.read_contribution_starmap_graph(affected_starmap)?;
            after_graphs.insert(affected_starmap.clone(), graph);
        }
        let context = crate::writing_stats::current_mutation_context();
        if let Some((scope, definition_before)) = material {
            let definition_after = crate::starmap::library::load_node_definition(
                &self.app_data_root,
                &definition_before.asset_id,
            )?
            .ok_or_else(|| {
                WriterError::Other("updated library material definition is missing".into())
            })?;
            self.record_starmap_node_asset(
                scope.project_id(),
                &definition_before.asset_id,
                crate::writing_stats::ContributionOperation::Update,
                Some(definition_before),
                Some(&definition_after),
            )?;
        }

        let propagated_context = crate::writing_stats::MutationContext::system()
            .with_transaction_id(context.transaction_id().to_string());
        let (origin_context, origin_operation) = if material.is_some() {
            (
                &propagated_context,
                crate::writing_stats::ContributionOperation::Link,
            )
        } else {
            (
                &context,
                crate::writing_stats::ContributionOperation::Update,
            )
        };
        let mut origin_recorded = false;
        for (affected_starmap, affected_instance) in &affected_instances {
            let Some(after_graph) = after_graphs.get(affected_starmap) else {
                return Err(WriterError::Other(format!(
                    "shared node update: missing updated graph for starmap {affected_starmap}"
                )));
            };
            let Some(after_node) = after_graph
                .nodes
                .iter()
                .find(|node| node.id == *affected_instance)
            else {
                return Err(WriterError::Other(format!(
                    "shared node update: instance {affected_instance} missing from starmap \
                     {affected_starmap} after update"
                )));
            };
            self.enqueue_starmap_node_search_update(
                &mut contribution_txn,
                affected_starmap,
                after_node,
            )?;
            let before_graph = before_graphs.get(affected_starmap);
            if affected_starmap == starmap_id && affected_instance == node_id {
                self.record_starmap_object_with_context_and_trajectory(
                    origin_context,
                    project_id.as_deref(),
                    starmap_id,
                    crate::writing_stats::ContributionObjectType::StarMapNode,
                    node_id,
                    origin_operation,
                    before_graph,
                    Some(after_graph),
                    &trajectory,
                )?;
                origin_recorded = true;
            } else {
                let affected_project = get_starmap_project_id(self, affected_starmap)?;
                self.record_starmap_object_with_context_and_trajectory(
                    &propagated_context,
                    affected_project.as_deref(),
                    affected_starmap,
                    crate::writing_stats::ContributionObjectType::StarMapNode,
                    affected_instance,
                    crate::writing_stats::ContributionOperation::Link,
                    before_graph,
                    Some(after_graph),
                    &[],
                )?;
            }
        }
        if !origin_recorded {
            self.enqueue_starmap_node_search_update(&mut contribution_txn, starmap_id, &result)?;
            self.record_starmap_object_with_context_and_trajectory(
                origin_context,
                project_id.as_deref(),
                starmap_id,
                crate::writing_stats::ContributionObjectType::StarMapNode,
                node_id,
                origin_operation,
                Some(&before),
                Some(&after),
                &trajectory,
            )?;
        }
        self.commit_contribution_batch(&mut contribution_batch)?;
        let mut history_paths = self
            .finish_starmaps_contribution_transaction(&affected_starmaps, &mut contribution_txn)?;
        if position_changed {
            history_paths.push(crate::starmap::package_storage::node_rel_path(
                starmap_id, node_id,
            ));
            history_paths.push(crate::starmap::package_storage::graph_meta_rel_path(
                starmap_id,
            ));
        }
        if let Some(definition_asset) = definition_asset.as_deref() {
            history_paths.push(crate::starmap::library::node_definition_rel_path(
                definition_asset,
            ));
            history_paths.push(crate::starmap::library::library_index_rel_path());
        }
        // 实例落盘和共享本体写入属于同一次更新；事务完成后只投影一次历史。
        history_paths.sort_unstable();
        history_paths.dedup();
        self.record_workspace_paths_history(&history_paths, "update_starmap_node");
        if before.nodes.iter().any(|node| {
            node.id == node_id
                && (node.title != result.title
                    || node
                        .portal
                        .as_ref()
                        .map(|portal| &portal.destination_starmap_id)
                        != result
                            .portal
                            .as_ref()
                            .map(|portal| &portal.destination_starmap_id))
        }) {
            if let Err(error) = crate::storage::workspace_events::append_structure_event(
                &self.app_data_root,
                starmap_id,
                "starmap_node",
                node_id,
            ) {
                log::warn!("failed to append changed starmap directory node event: {error}");
            }
        }
        Ok(result.into())
    }

    /// 删除事实对应的 workspace 相对路径。
    ///
    /// 返回 `(对象文件, 链接记录)`：对象文件是真正的删除；链接记录写的是
    /// tombstone（文件仍存在），变更事实按 upsert 登记。
    fn deleted_starmap_object_rel_paths(
        &self,
        starmap_id: &str,
        deleted: &crate::starmap::store::DeletedStarmapObjects,
    ) -> ApiResult<(Vec<std::path::PathBuf>, Vec<std::path::PathBuf>)> {
        let mut objects = Vec::new();
        for node_id in &deleted.nodes {
            objects.push(crate::starmap::package_storage::node_rel_path(
                starmap_id, node_id,
            ));
        }
        for edge_id in &deleted.edges {
            objects.push(crate::starmap::package_storage::edge_rel_path(
                starmap_id, edge_id,
            ));
        }
        for instance_id in &deleted.embeds {
            objects.push(crate::starmap::package_storage::embed_rel_path(
                starmap_id,
                instance_id,
            ));
        }
        let mut links = Vec::new();
        for link_id in &deleted.links {
            links.push(
                crate::starmap::store::link_repository::annotation_link_rel_path(
                    &self.app_data_root,
                    starmap_id,
                    link_id,
                )
                .map_err(WriterError::from)?,
            );
        }
        Ok((objects, links))
    }

    /// 删除写事务的回滚路径：对象文件 + 链接记录 + graph meta + 派生索引 + 星图根索引。
    fn starmap_deletion_rollback_paths(
        &self,
        starmap_id: &str,
        object_paths: &[std::path::PathBuf],
        link_paths: &[std::path::PathBuf],
    ) -> Vec<std::path::PathBuf> {
        let mut paths: Vec<std::path::PathBuf> = object_paths
            .iter()
            .chain(link_paths.iter())
            .map(|path| self.app_data_root.join(path))
            .collect();
        paths.push(
            self.app_data_root
                .join(crate::starmap::package_storage::graph_meta_rel_path(
                    starmap_id,
                )),
        );
        paths.push(crate::starmap::library::reference_index_abs_path(
            &self.app_data_root,
        ));
        paths.push(self.app_data_root.join("starmaps/index.json"));
        paths
    }

    /// 把一次删除真正移除的对象全部登记为同一份贡献/搜索/变更事实。
    ///
    /// 级联删除的边、嵌入与链接墓碑都必须记录，不能只记被点中的对象：
    /// 否则实际业务文件已删除，历史与搜索却仍指向它们。
    fn record_starmap_deletion_facts(
        &self,
        contribution_txn: &mut StarmapStoreTransaction<'_>,
        project_id: Option<&str>,
        starmap_id: &str,
        deleted: &crate::starmap::store::DeletedStarmapObjects,
        before: Option<&crate::starmap::types::StarMapGraph>,
    ) -> ApiResult<()> {
        use crate::writing_stats::{ContributionObjectType, ContributionOperation};

        let mut record = |object_type, object_id: &str, prefix: &str| -> ApiResult<()> {
            self.record_starmap_object(
                project_id,
                starmap_id,
                object_type,
                object_id,
                ContributionOperation::Delete,
                before,
                None,
            )?;
            contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
                action: crate::search::SearchIndexAction::Delete,
                object_id: format!("{prefix}:{starmap_id}:{object_id}"),
                scope: crate::search::SearchScope::All,
                title: String::new(),
                body: String::new(),
                target: None,
            });
            Ok(())
        };

        for node_id in &deleted.nodes {
            record(ContributionObjectType::StarMapNode, node_id, "starmap_node")?;
        }
        for edge_id in &deleted.edges {
            record(ContributionObjectType::StarMapEdge, edge_id, "starmap_edge")?;
        }
        for instance_id in &deleted.embeds {
            record(
                ContributionObjectType::StarMapEmbed,
                instance_id,
                "starmap_embed",
            )?;
        }
        for link_id in &deleted.links {
            record(ContributionObjectType::StarMapLink, link_id, "starmap_link")?;
        }
        Ok(())
    }

    pub fn delete_starmap_node(&self, starmap_id: &str, node_id: &str) -> ApiResult<bool> {
        self.delete_starmap_node_expected(starmap_id, node_id, None)
    }

    pub fn delete_starmap_node_expected(
        &self,
        starmap_id: &str,
        node_id: &str,
        expected_revision: Option<u64>,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .nodes
                .iter()
                .find(|node| node.id == node_id)
                .map(|node| node.updated_at),
            expected_revision,
            "node",
            node_id,
        )?;
        let before_meta = self.core_write().get_starmap(starmap_id)?;
        let project_id = before_meta.project_id.clone();
        let roots_before = crate::starmap::load_index(&self.app_data_root)?.root_starmap_ids;
        self.register_starmap_batch_snapshot(
            starmap_id,
            Some(&before_meta),
            &before,
            &roots_before,
        );
        // 删除事实先预览：级联链接墓碑在删除时立即写 annotations 仓库，
        // 必须在执行前登记回滚路径，否则失败回滚无法恢复活动链接。
        let preview = self
            .core_write()
            .preview_starmap_deletion(
                starmap_id,
                crate::starmap::store::CascadeOrigin::Node(node_id.to_string()),
            )
            .map_err(WriterError::from)?;
        let preview_paths = self.deleted_starmap_object_rel_paths(starmap_id, &preview)?;
        contribution_txn.prepare_paths(&self.starmap_deletion_rollback_paths(
            starmap_id,
            &preview_paths.0,
            &preview_paths.1,
        ))?;
        let deleted = self
            .core_write()
            .delete_starmap_node(starmap_id, node_id)
            .map_err(WriterError::from)?;
        let deleted_paths = self.deleted_starmap_object_rel_paths(starmap_id, &deleted)?;
        if deleted_paths != preview_paths {
            log::warn!(
                "delete_starmap_node: preview and actual deletion differ for {starmap_id}/{node_id}"
            );
        }
        self.record_starmap_deletion_facts(
            &mut contribution_txn,
            project_id.as_deref(),
            starmap_id,
            &deleted,
            Some(&before),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        let mut history_paths = self.finish_starmaps_contribution_transaction(
            &[starmap_id.to_string()],
            &mut contribution_txn,
        )?;
        // The flush and the directly written link tombstones/reference index
        // are one durable deletion. Publish history and sync facts once.
        history_paths.extend(deleted_paths.0);
        history_paths.extend(deleted_paths.1);
        history_paths.push(crate::starmap::package_storage::graph_meta_rel_path(
            starmap_id,
        ));
        history_paths.push(crate::starmap::library::reference_index_rel_path());
        history_paths.sort_unstable();
        history_paths.dedup();
        self.record_workspace_paths_history(&history_paths, "delete_starmap_node");
        Ok(true)
    }

    pub fn add_starmap_edge(
        &self,
        starmap_id: &str,
        edge: crate::api::types::StarMapEdgeDto,
    ) -> ApiResult<crate::api::types::StarMapEdgeDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        self.register_starmap_before_write(starmap_id, None)?;
        let result = self
            .core_write()
            .add_starmap_edge(starmap_id, edge.try_into().map_err(WriterError::from)?)
            .map_err(WriterError::from)?;
        let label = result.label.clone().unwrap_or_default();
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEdge,
            &result.id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after),
        )?;
        let entry = crate::search::extractor::extract_starmap_edge_entry(
            starmap_id,
            &result.id,
            project_id.as_deref(),
            &label,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        Ok(result.into())
    }

    pub fn update_starmap_edge(
        &self,
        starmap_id: &str,
        edge_id: &str,
        patch: crate::api::types::StarMapEdgePatchDto,
    ) -> ApiResult<crate::api::types::StarMapEdgeDto> {
        self.update_starmap_edge_expected(starmap_id, edge_id, patch, None)
    }

    pub fn update_starmap_edge_expected(
        &self,
        starmap_id: &str,
        edge_id: &str,
        patch: crate::api::types::StarMapEdgePatchDto,
        expected_revision: Option<u64>,
    ) -> ApiResult<crate::api::types::StarMapEdgeDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .edges
                .iter()
                .find(|edge| edge.id == edge_id)
                .map(|edge| edge.updated_at),
            expected_revision,
            "edge",
            edge_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let result = self
            .core_write()
            .update_starmap_edge(
                starmap_id,
                edge_id,
                patch.try_into().map_err(WriterError::from)?,
            )
            .map_err(WriterError::from)?;
        let label = result.label.clone().unwrap_or_default();
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let entry = crate::search::extractor::extract_starmap_edge_entry(
            starmap_id,
            edge_id,
            project_id.as_deref(),
            &label,
        );
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        let after = self.get_starmap_graph_snapshot(starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEdge,
            edge_id,
            crate::writing_stats::ContributionOperation::Update,
            Some(&before),
            Some(&after),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        Ok(result.into())
    }

    pub fn delete_starmap_edge(&self, starmap_id: &str, edge_id: &str) -> ApiResult<bool> {
        self.delete_starmap_edge_expected(starmap_id, edge_id, None)
    }

    pub fn delete_starmap_edge_expected(
        &self,
        starmap_id: &str,
        edge_id: &str,
        expected_revision: Option<u64>,
    ) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let mut contribution_txn = self.begin_starmap_store_transaction(starmap_id)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let before = self.get_starmap_graph_snapshot(starmap_id)?;
        ensure_starmap_revision(
            before
                .edges
                .iter()
                .find(|edge| edge.id == edge_id)
                .map(|edge| edge.updated_at),
            expected_revision,
            "edge",
            edge_id,
        )?;
        self.register_starmap_before_write(starmap_id, Some(&before))?;
        let project_id = get_starmap_project_id(self, starmap_id)?;
        self.core_write().delete_starmap_edge(starmap_id, edge_id)?;
        contribution_txn.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Delete,
            object_id: format!("starmap_edge:{}:{}", starmap_id, edge_id),
            scope: crate::search::SearchScope::All,
            title: String::new(),
            body: String::new(),
            target: None,
        });
        self.record_starmap_object(
            project_id.as_deref(),
            starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEdge,
            edge_id,
            crate::writing_stats::ContributionOperation::Delete,
            Some(&before),
            None,
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(starmap_id, &mut contribution_txn)?;
        Ok(true)
    }

    pub fn flush_starmap_store(&self, starmap_id: &str) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let changed_paths = self
            .core_write()
            .flush_starmap_store(starmap_id)
            .map_err(WriterError::from)?;
        self.record_workspace_paths_history(&changed_paths, "flush_starmap_store");
        Ok(true)
    }

    pub fn close_starmap_store(&self, starmap_id: &str) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let changed_paths = self
            .core_write()
            .close_starmap_store(starmap_id)
            .map_err(WriterError::from)?;
        self.record_workspace_paths_history(&changed_paths, "close_starmap_store");
        Ok(true)
    }

    pub fn flush_all_starmap_stores(&self) -> ApiResult<bool> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let changed_paths = self
            .core_write()
            .flush_all_starmap_stores()
            .map_err(WriterError::from)?;
        self.record_workspace_paths_history(&changed_paths, "flush_all_starmap_stores");
        Ok(true)
    }

    pub fn list_starmap_links(
        &self,
        starmap_id: &str,
    ) -> ApiResult<crate::api::types::StarMapLinkListWithDiagnosticsDto> {
        self.core_write()
            .list_starmap_links(starmap_id)
            .map(crate::api::types::StarMapLinkListWithDiagnosticsDto::from)
            .map_err(Into::into)
    }

    pub fn get_starmap_phased_snapshot(
        &self,
        starmap_id: &str,
        request: &crate::api::types::PhasedSnapshotRequestDto,
    ) -> ApiResult<crate::api::types::StarMapPhasedSnapshotDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let core_request: crate::starmap::store::PhasedSnapshotRequest = request.clone().into();
        let mut snapshot: crate::api::types::StarMapPhasedSnapshotDto = self
            .core_write()
            .get_starmap_phased_snapshot(starmap_id, &core_request)
            .map(crate::api::types::StarMapPhasedSnapshotDto::from)
            .map_err(WriterError::from)?;
        snapshot.asset_bindings = self.starmap_asset_bindings(starmap_id)?;
        Ok(snapshot)
    }

    // -----------------------------------------------------------------
    // 星图导航与跨画布连接 API（Issue #902 §5）
    // -----------------------------------------------------------------

    /// 构建 `GraphResolverContext`，包含当前所有已完成后台全量加载的
    /// Store 的 `to_starmap_graph()` 快照作为 overlays。
    ///
    /// 先确保 `root_starmap_id` 的 Store 完全加载（`ensure_fully_loaded`），
    /// 这样它尚未 flush 的 Embed/Portal 变更会作为 overlay 进入 resolver；
    /// 其余已全量加载的 Store 同样作为 overlay，避免读到旧磁盘状态。
    fn build_resolver_context(
        &self,
        root_starmap_id: &str,
    ) -> Result<crate::starmap::graph::resolve::GraphResolverContext, WriterError> {
        let core = self.core_write();
        let mut stores = core
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        // 确保 root starmap 的 Store 完全加载
        {
            let store = stores
                .entry(root_starmap_id.to_string())
                .or_insert_with(|| {
                    crate::starmap::store::StarMapStore::new(&core.app_data_root, root_starmap_id)
                });
            core.ensure_starmap_loaded(store).map_err(|e| {
                WriterError::Other(format!(
                    "build_resolver_context: ensure_fully_loaded failed: {e:?}"
                ))
            })?;
        }

        // 只放入已完成后台全量加载的 Store 的图快照
        let mut overlays = std::collections::HashMap::new();
        for (id, store) in stores.iter() {
            if store.current_load_phase()
                == Some(crate::starmap::store::LoadPhase::BackgroundFullLoad)
            {
                overlays.insert(id.clone(), store.to_starmap_graph());
            }
        }

        Ok(crate::starmap::graph::resolve::GraphResolverContext {
            app_data_root: self.app_data_root.clone(),
            overlays,
        })
    }

    /// 解析星图导航路由，返回当前画布位置。
    ///
    /// 构造 `StarMapNavigationRoute`（root + segments），按实际路径查找入口，
    /// 优先从完整的内存 Store 取对象，否则只读磁盘上的路径成员。
    /// 解析失败返回错误，平台端不得回退到点击事件传来的裸目标 ID。
    pub fn resolve_starmap_navigation(
        &self,
        root_starmap_id: String,
        segments: Vec<crate::api::types::StarMapPathSegmentDto>,
    ) -> Result<crate::api::types::StarMapNavigationLocationDto, WriterError> {
        let core_segments = segments
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, crate::error::Error>>()
            .map_err(|e| {
                WriterError::Other(format!(
                    "resolve_starmap_navigation: segment conversion failed: {e:?}"
                ))
            })?;

        let route = crate::starmap::navigation::StarMapNavigationRoute {
            root_starmap_id,
            segments: core_segments,
        };

        let location = self.resolve_canvas_route(&route).map_err(|status| {
            log::info!(target: "starmap.navigation",
                "resolve_route phase=rejected reason={status:?} depth={}", route.segments.len());
            WriterError::StarMapRoute(status)
        })?;

        Ok(location.into())
    }

    /// 通过 Embed 实例进入子画布。
    ///
    /// 追加 `EnterEmbed` 段后逐段验证新 route，前缀及新增入口只检查一次。
    /// 返回 `EnterStarmapResultDto`（更新后的 route + location）。
    pub fn enter_starmap_embed(
        &self,
        root_starmap_id: String,
        segments: Vec<crate::api::types::StarMapPathSegmentDto>,
        instance_id: String,
    ) -> Result<crate::api::types::EnterStarmapResultDto, WriterError> {
        let core_segments = segments
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, crate::error::Error>>()
            .map_err(|e| {
                WriterError::Other(format!(
                    "enter_starmap_embed: segment conversion failed: {e:?}"
                ))
            })?;

        let mut route = crate::starmap::navigation::StarMapNavigationRoute {
            root_starmap_id,
            segments: core_segments,
        };
        route
            .segments
            .push(crate::starmap::types::reference::StarMapPathSegment::EnterEmbed { instance_id });
        let location = self
            .resolve_canvas_route(&route)
            .map_err(|e| WriterError::Other(format!("enter_starmap_embed: enter failed: {e:?}")))?;
        Ok(crate::api::types::EnterStarmapResultDto {
            route: route.into(),
            location: location.into(),
        })
    }

    /// 通过 Portal 节点进入子画布。
    ///
    /// 追加 `EnterPortal` 段后逐段验证新 route，前缀及新增入口只检查一次。
    /// 返回 `EnterStarmapResultDto`（更新后的 route + location）。
    pub fn enter_starmap_portal(
        &self,
        root_starmap_id: String,
        segments: Vec<crate::api::types::StarMapPathSegmentDto>,
        node_id: String,
    ) -> Result<crate::api::types::EnterStarmapResultDto, WriterError> {
        let core_segments = segments
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, crate::error::Error>>()
            .map_err(|e| {
                WriterError::Other(format!(
                    "enter_starmap_portal: segment conversion failed: {e:?}"
                ))
            })?;

        let mut route = crate::starmap::navigation::StarMapNavigationRoute {
            root_starmap_id,
            segments: core_segments,
        };
        route
            .segments
            .push(crate::starmap::types::reference::StarMapPathSegment::EnterPortal { node_id });
        let location = self.resolve_canvas_route(&route).map_err(|e| {
            WriterError::Other(format!("enter_starmap_portal: enter failed: {e:?}"))
        })?;
        Ok(crate::api::types::EnterStarmapResultDto {
            route: route.into(),
            location: location.into(),
        })
    }

    fn resolve_canvas_route(
        &self,
        route: &crate::starmap::navigation::StarMapNavigationRoute,
    ) -> Result<
        crate::starmap::navigation::StarMapNavigationLocation,
        crate::starmap::semantic::StarMapTargetResolveStatus,
    > {
        let core = self.core_read();
        let stores = core
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::starmap::graph::resolve::resolve_starmap_route_in_stores(
            &self.app_data_root,
            &stores,
            route,
        )
    }

    /// 只读实际路径上的祖先边，用于活动画布渲染，不建立工作区关系反向索引。
    pub fn project_ancestor_starmap_edges(
        &self,
        route: crate::api::types::StarMapNavigationRouteDto,
    ) -> ApiResult<(Vec<String>, Vec<crate::api::types::StarMapEdgeDto>)> {
        let route: crate::starmap::navigation::StarMapNavigationRoute = route
            .try_into()
            .map_err(|e: crate::error::Error| WriterError::Other(e.to_string()))?;
        let core = self.core_read();
        let stores = core
            .starmap_stores
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        use crate::starmap::graph::resolve::{fully_loaded_store, resolve_starmap_route_in_stores};
        let location = resolve_starmap_route_in_stores(&self.app_data_root, &stores, &route)
            .map_err(|e| WriterError::Other(format!("project_ancestor_starmap_edges: {e:?}")))?;
        let edges = crate::starmap::connections::project_ancestor_edges(&route, &location, |id| {
            if let Some(store) = fully_loaded_store(&stores, id) {
                return Ok(store.all_edges().cloned().collect());
            }
            crate::starmap::connections::load_graph_edges_from_disk(&self.app_data_root, id)
        })?;
        let ancestors = location
            .traversed_starmap_ids
            .into_iter()
            .take(route.segments.len())
            .collect();
        Ok((ancestors, edges.into_iter().map(Into::into).collect()))
    }

    /// 退出当前画布，返回上一层导航路由。
    ///
    /// 纯路径操作：弹出 `route.segments` 最后一个段。已在根图（`segments` 为空）
    /// 时返回原路由。对同一目标星图的多个 Embed，返回的仍是**原进入实例**，
    /// 因为路径段记录了具体的 `instance_id`。
    ///
    /// 不访问磁盘，不需要 resolver context；与 `enter_starmap_embed` /
    /// `enter_starmap_portal` 一起构成 #902 要求的"返回层级"统一 Core API。
    pub fn exit_starmap_canvas(
        &self,
        route: crate::api::types::StarMapNavigationRouteDto,
    ) -> Result<crate::api::types::StarMapNavigationRouteDto, WriterError> {
        let core_route: crate::starmap::navigation::StarMapNavigationRoute =
            route.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "exit_starmap_canvas: route conversion failed: {e:?}"
                ))
            })?;

        Ok(crate::starmap::navigation::exit_canvas(&core_route).into())
    }

    /// 跳到指定祖先层级，返回截断后的导航路由。
    ///
    /// `depth` 表示截断后保留的路径段数量：`0` = 根图，`1` = 第一层子图，
    /// `n` = 保留前 `n` 个 segments。`depth >= segments.len()` 时返回原路由。
    ///
    /// 纯路径操作，不访问磁盘；与 `exit_starmap_canvas` 一起补齐
    /// #902 的"返回层级"对外 API。
    pub fn jump_starmap_ancestor(
        &self,
        route: crate::api::types::StarMapNavigationRouteDto,
        depth: u32,
    ) -> Result<crate::api::types::StarMapNavigationRouteDto, WriterError> {
        let core_route: crate::starmap::navigation::StarMapNavigationRoute =
            route.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "jump_starmap_ancestor: route conversion failed: {e:?}"
                ))
            })?;

        Ok(crate::starmap::navigation::jump_to_ancestor(&core_route, depth as usize).into())
    }

    /// 创建跨画布边并真正写入宿主图 Store（事务操作）。
    ///
    /// 转发到 facade 的 [`WriterCore::create_cross_canvas_edge`]，后者在同一次
    /// 写操作内完成 plan + 构造 Edge + 写入 Store + validate。返回
    /// `CreateCrossCanvasEdgeResultDto`（`ownerStarmapId` + 完整 `edge`），
    /// 供平台端后续修改/删除原始边。
    pub fn create_cross_canvas_edge(
        &self,
        from: crate::api::types::StarMapEndpointSelectionDto,
        to: crate::api::types::StarMapEndpointSelectionDto,
        kind: crate::api::types::StarMapEdgeKindDto,
        label: Option<String>,
        payload: Option<String>,
    ) -> Result<crate::api::types::CreateCrossCanvasEdgeResultDto, WriterError> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        // 跨画布边同样先建立来源事务 Guard；宿主图要等 Core 完成规划后才能确定，
        // 因此在写入 Store 前先保留一个空 Guard，拿到结果后立即登记宿主并备份
        // 尚未 flush 的 Edge/GraphMeta 路径。
        let mut contribution_txn = StarmapStoreTransaction::begin(self)?;
        let mut contribution_batch = self.begin_contribution_batch();
        let from_core: crate::starmap::connections::StarMapEndpointSelection =
            from.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "create_cross_canvas_edge: from conversion failed: {e:?}"
                ))
            })?;
        let to_core: crate::starmap::connections::StarMapEndpointSelection =
            to.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "create_cross_canvas_edge: to conversion failed: {e:?}"
                ))
            })?;

        let payload_core = payload
            .map(|s| {
                serde_json::from_str::<serde_json::Value>(&s).map_err(crate::error::Error::from)
            })
            .transpose()
            .map_err(|e| {
                WriterError::Other(format!(
                    "create_cross_canvas_edge: payload parse failed: {e:?}"
                ))
            })?;

        // plan 是纯计算：写入 Store 前先确定宿主图，才能登记它真实的 before。
        let planned = {
            let context = self.build_resolver_context(&from_core.route.root_starmap_id)?;
            crate::starmap::connections::plan_cross_canvas_edge(&context, &from_core, &to_core)
                .map_err(|e| {
                    WriterError::Other(format!(
                        "create_cross_canvas_edge: plan before write failed: {e:?}"
                    ))
                })?
        };
        let owner_starmap_id = planned.1.starmap_id.clone();
        self.register_starmap_before_write(&owner_starmap_id, None)?;

        let result = self
            .core_write()
            .create_cross_canvas_edge_planned(
                from_core,
                to_core,
                kind.into(),
                label,
                payload_core,
                planned,
            )
            .map_err(|e| {
                WriterError::Other(format!("create_cross_canvas_edge: write failed: {e:?}"))
            })?;

        let project_id = get_starmap_project_id(self, &result.owner_starmap_id)?;
        let edge_id = result.edge.id.clone();
        contribution_txn.include_starmaps(std::slice::from_ref(&result.owner_starmap_id));
        contribution_txn.prepare_paths(&[
            self.app_data_root
                .join(crate::starmap::package_storage::edge_rel_path(
                    &result.owner_starmap_id,
                    &edge_id,
                )),
            self.app_data_root
                .join(crate::starmap::package_storage::graph_meta_rel_path(
                    &result.owner_starmap_id,
                )),
        ])?;
        let after_graph = self.get_starmap_graph_snapshot(&result.owner_starmap_id)?;
        self.record_starmap_object(
            project_id.as_deref(),
            &result.owner_starmap_id,
            crate::writing_stats::ContributionObjectType::StarMapEdge,
            &edge_id,
            crate::writing_stats::ContributionOperation::Create,
            None,
            Some(&after_graph),
        )?;
        self.commit_contribution_batch(&mut contribution_batch)?;
        self.finish_starmap_contribution_transaction(
            &result.owner_starmap_id,
            &mut contribution_txn,
        )?;

        Ok(crate::api::types::CreateCrossCanvasEdgeResultDto {
            owner_starmap_id: result.owner_starmap_id,
            edge: result.edge.into(),
        })
    }

    /// 规划跨层连线应当落在哪张图上（Core 唯一事实来源）。
    ///
    /// Edge 与 Link 共用同一条宿主规划规则：平台端提交两条从同一根星图出发的
    /// 绝对端点路径，Core 解析两端所在 Scene，取最长公共前缀得到宿主星图与
    /// 两条相对宿主的端点路径。自环、不可解析路径、不同根星图都会被拒绝。
    pub fn plan_cross_layer_connection(
        &self,
        from: crate::api::types::StarMapTargetPathDto,
        to: crate::api::types::StarMapTargetPathDto,
    ) -> Result<crate::api::types::CrossLayerConnectionPlanDto, WriterError> {
        let from_core: crate::starmap::types::reference::StarMapTargetPath =
            from.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "plan_cross_layer_connection: from conversion failed: {e:?}"
                ))
            })?;
        let to_core: crate::starmap::types::reference::StarMapTargetPath =
            to.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "plan_cross_layer_connection: to conversion failed: {e:?}"
                ))
            })?;
        let plan = self
            .core_write()
            .plan_cross_layer_connection(&from_core, &to_core)?;
        Ok(plan.into())
    }

    /// 列出与特定画布或目标相关的所有连接。
    ///
    /// `target` 为 `Some` 时走 `query_starmap_connections_for_target`，为 `None`
    /// 时走 `query_starmap_connections_for_canvas`，两者都从持久化路径依赖索引
    /// 收集候选祖先图，返回当前画布中的所有 Edge 以及存于祖先图但至少一端
    /// route-aware 落在当前画布的 Edge，而非逐 Edge 加载所有祖先图（问题4）。
    pub fn list_starmap_connections(
        &self,
        route: crate::api::types::StarMapNavigationRouteDto,
        target: Option<crate::api::types::StarMapTargetDetailDto>,
    ) -> Result<Vec<crate::api::types::StarMapConnectionInfoDto>, WriterError> {
        let root_starmap_id = route.root_starmap_id.clone();

        let core_route: crate::starmap::navigation::StarMapNavigationRoute =
            route.try_into().map_err(|e: crate::error::Error| {
                WriterError::Other(format!(
                    "list_starmap_connections: route conversion failed: {e:?}"
                ))
            })?;

        let connections = if let Some(target_dto) = target {
            let core_target: crate::starmap::semantic::StarMapTargetDetail =
                target_dto.try_into().map_err(|e: crate::error::Error| {
                    WriterError::Other(format!(
                        "list_starmap_connections: target conversion failed: {e:?}"
                    ))
                })?;
            // target=Some：走索引查询，从反向依赖索引获取候选 Edge 来源，
            // 只加载相关祖先图的边文件，而非遍历所有祖先图。
            self.core_write()
                .query_starmap_connections_for_target(&core_route, &core_target, &root_starmap_id)
                .map_err(|e| {
                    WriterError::Other(format!(
                        "list_starmap_connections: index query failed: {e:?}"
                    ))
                })?
        } else {
            // target=None：走索引查询，从反向依赖索引获取候选 Edge 来源，
            // 只加载相关祖先图的边文件，而非遍历所有祖先图（问题4）。
            self.core_write()
                .query_starmap_connections_for_canvas(&core_route, &root_starmap_id)
                .map_err(|e| {
                    WriterError::Other(format!(
                        "list_starmap_connections: index query failed: {e:?}"
                    ))
                })?
        };

        Ok(connections.into_iter().map(Into::into).collect())
    }

    /// 把预生成的 workspace history journal 路径登记进来源事务。
    ///
    /// 必须在写 meta/index 前调用：来源事务失败回滚时，该路径按“原本不存在”
    /// 恢复，不会留下可被启动恢复误补 history 的孤立 journal。
    pub(crate) fn register_starmap_history_journal(
        &self,
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
        token: &str,
    ) -> ApiResult<()> {
        let path = crate::storage::journal::workspace_change::journal_file_path(
            &self.app_data_root,
            token,
        );
        transaction.prepare_paths(&[path])?;
        Ok(())
    }

    /// 在对象文件已经落盘、来源事务提交前写入 history journal。
    ///
    /// journal 记录本次确定的 change set；只有来源事务提交成功后，调用方
    /// 才允许记录 Git history 并清理 journal。
    pub(crate) fn save_starmap_history_journal(
        &self,
        token: &str,
        change_set: &crate::storage::workspace_git::WorkspaceChangeSet,
        op_type: crate::storage::journal::workspace_change::WorkspaceChangeOpType,
    ) -> ApiResult<crate::storage::journal::workspace_change::WorkspaceChangeJournal> {
        let device_id = crate::settings::load_device_info(&self.app_data_root)?.device_id;
        crate::storage::journal::workspace_change::WorkspaceChangeJournal::save_pending_with_token(
            &self.app_data_root,
            token,
            change_set,
            &device_id,
            op_type,
            None,
            None,
        )
        .map_err(Into::into)
    }

    /// 在来源事务已 durable 后补记 Git history。
    ///
    /// history 失败时保留 journal，由 bootstrap 用同一 token 幂等补记；
    /// 不把对象已提交的写操作反向报告为失败，也不回滚已经提交的对象。
    pub(crate) fn finish_starmap_history_journal(
        &self,
        journal: &crate::storage::journal::workspace_change::WorkspaceChangeJournal,
        message: &str,
    ) {
        match self.record_workspace_change_set_history(&journal.change_set, message) {
            Ok(()) => {
                if let Err(e) = journal.mark_history_recorded(&self.app_data_root) {
                    log::warn!(
                        "{}: mark_history_recorded failed for {}: {} — journal retained",
                        message,
                        journal.token,
                        e
                    );
                } else if let Err(e) = journal.clear_journal(&self.app_data_root) {
                    log::warn!(
                        "{}: clear_journal failed for {}: {}",
                        message,
                        journal.token,
                        e
                    );
                }
            }
            Err(e) => {
                log::warn!(
                    "{}: record_workspace_change_set_history failed for {}: {} — \
                     journal retained, history will be补 on next startup",
                    message,
                    journal.token,
                    e
                );
            }
        }
    }

    /// 读取受影响画布的贡献事件前后态：优先使用已加载 Store 的当前内存图，
    /// 只有画布尚未加载时才用临时 Store 从磁盘只读重建，避免预热未加载画布。
    /// 两种来源都必须按同一实例的真实状态读取，不能把磁盘旧图与内存新图混用。
    fn read_contribution_starmap_graph(
        &self,
        starmap_id: &str,
    ) -> ApiResult<crate::starmap::types::StarMapGraph> {
        if let Some(graph) = self
            .core_read()
            .get_loaded_starmap_graph(starmap_id)
            .map_err(WriterError::from)?
        {
            return Ok(graph);
        }
        let mut store = crate::starmap::store::StarMapStore::new(&self.app_data_root, starmap_id);
        self.core_write()
            .ensure_starmap_loaded(&mut store)
            .map_err(WriterError::from)?;
        Ok(store.to_starmap_graph())
    }

    /// 枚举共享节点素材在全部画布中的实例；来源画布自身必须包含在内。
    ///
    /// 反向索引可能因旧数据或中断写入损坏。此时必须从画布实例文件重建后
    /// 重试，不能在索引读取失败时退化成“只更新来源实例”，否则其它画布的
    /// 回放链会缺少这次共享内容变更。
    fn shared_node_instances(
        &self,
        starmap_id: &str,
        node_id: &str,
    ) -> ApiResult<Vec<(String, String)>> {
        use crate::starmap::library;
        let source = |record: &crate::starmap::types::StarMapNodeReference| {
            record.starmap_id == starmap_id && record.instance_id == node_id
        };
        let index = library::load_reference_index_when(&self.app_data_root, |index| {
            index.nodes.iter().any(source)
        })?;
        let asset_id = &index
            .nodes
            .iter()
            .find(|record| source(record))
            .ok_or_else(|| {
                WriterError::Other(format!(
                    "shared node source {starmap_id}/{node_id} missing after rebuilding references"
                ))
            })?
            .asset_id;
        let mut instances = index
            .nodes
            .iter()
            .filter(|record| &record.asset_id == asset_id)
            .map(|record| (record.starmap_id.clone(), record.instance_id.clone()))
            .collect::<Vec<_>>();
        instances.sort();
        instances.dedup();
        Ok(instances)
    }

    fn enqueue_starmap_node_search_update(
        &self,
        transaction: &mut StarmapStoreTransaction<'_>,
        starmap_id: &str,
        node: &crate::starmap::types::StarMapNode,
    ) -> ApiResult<()> {
        let project_id = get_starmap_project_id(self, starmap_id)?;
        let node_content = extract_node_search_body(&node.content);
        let entry = crate::search::extractor::extract_starmap_node_entry(
            starmap_id,
            &node.id,
            project_id.as_deref(),
            &node.title,
            &node_content,
        );
        transaction.enqueue_search_update(crate::search::SearchIndexUpdate {
            action: crate::search::SearchIndexAction::Upsert,
            object_id: entry.object_id.clone(),
            scope: entry.scope,
            title: entry.title.clone(),
            body: entry.body.clone(),
            target: Some(entry.target.clone()),
        });
        Ok(())
    }

    /// 共享内容传播会同时修改多个画布；每个画布都在提交前 flush，保证
    /// 同一来源事务能覆盖全部派生写入。
    fn finish_starmaps_contribution_transaction(
        &self,
        starmap_ids: &[String],
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
    ) -> ApiResult<Vec<std::path::PathBuf>> {
        let mut changed_paths = Vec::new();
        for starmap_id in starmap_ids {
            let pending_paths = self.core_read().pending_starmap_flush_paths(starmap_id);
            if !pending_paths.is_empty() {
                let mut paths = pending_paths;
                paths.push(self.app_data_root.join("starmaps/index.json"));
                paths.push(self.app_data_root.join("app-meta/sync/state.local.json"));
                transaction.prepare_paths(&paths)?;
            }
            let flushed = self.core_write().flush_starmap_store(starmap_id);
            match flushed {
                Ok(paths) => changed_paths.extend(paths),
                Err(error) => {
                    self.core_write().remove_starmap_store(starmap_id);
                    return Err(WriterError::from(error));
                }
            }
        }
        transaction.commit()?;
        Ok(changed_paths)
    }

    /// 链接写入落在 annotations 仓库：把注解链接记录路径登记进本地 history，
    /// 不再登记已废弃的 `starmaps/<id>/links/*.json`。
    /// 链接记录在 annotations 仓库中的 workspace 相对路径。
    fn starmap_link_rel_path(
        &self,
        starmap_id: &str,
        link_id: &str,
    ) -> ApiResult<std::path::PathBuf> {
        crate::starmap::store::link_repository::annotation_link_rel_path(
            &self.app_data_root,
            starmap_id,
            link_id,
        )
        .map_err(WriterError::from)
    }

    fn record_starmap_link_path(&self, starmap_id: &str, link_id: &str, operation: &str) {
        match self.starmap_link_rel_path(starmap_id, link_id) {
            Ok(path) => {
                let change_set =
                    crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(path);
                if let Err(error) = self.record_workspace_change_set_history(&change_set, operation)
                {
                    log::warn!("{operation}: record link history failed: {error}");
                }
            }
            Err(error) => {
                log::warn!("{operation}: resolve annotation link path failed: {error}");
            }
        }
    }

    pub(crate) fn finish_starmap_contribution_transaction(
        &self,
        starmap_id: &str,
        transaction: &mut crate::writing_stats::contribution_transaction::ContributionTransaction,
    ) -> ApiResult<()> {
        // 先把本次 flush 会写到的具体文件登记进事务，再真正写盘；不再整图备份。
        let pending_paths = {
            let core = self.core_read();
            core.pending_starmap_flush_paths(starmap_id)
        };
        if !pending_paths.is_empty() {
            let mut paths = pending_paths;
            paths.push(self.app_data_root.join("starmaps/index.json"));
            paths.push(self.app_data_root.join("app-meta/sync/state.local.json"));
            transaction.prepare_paths(&paths)?;
        }
        if let Err(error) = self.flush_starmap_store(starmap_id) {
            self.core_write().remove_starmap_store(starmap_id);
            return Err(error);
        }
        transaction.commit()?;
        Ok(())
    }
}

fn ensure_starmap_revision(
    actual: Option<u64>,
    expected: Option<u64>,
    object_type: &str,
    object_id: &str,
) -> ApiResult<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    match actual {
        Some(actual) if actual == expected => Ok(()),
        Some(actual) => Err(WriterError::Conflict(format!(
            "revision conflict: {object_type} {object_id} expected={expected} actual={actual}"
        ))),
        None => Err(WriterError::Conflict(format!(
            "revision conflict: {object_type} {object_id} no longer exists"
        ))),
    }
}
