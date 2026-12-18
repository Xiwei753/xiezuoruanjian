use crate::api::{
    CreateStarMapChildEmbedResultDto, StarMapConnectionInfoDto, StarMapEdgeDto,
    StarMapEdgePatchInputDto, StarMapEmbedDto, StarMapEmbedPatchInputDto,
    StarMapEndpointSelectionDto, StarMapGraphDto, StarMapLinkDto, StarMapLinkPatchInputDto,
    StarMapMetaDto, StarMapNavigationLocationDto, StarMapNavigationRouteDto, StarMapNodeDto,
    StarMapNodePatchDto, StarMapNodePatchInputDto, StarMapPathSegmentDto, StarMapPhasedSnapshotDto,
    StarMapPointDto, StarMapReferenceDto, StarMapResolvedPathDto, StarMapTargetDetailDto,
    StarMapTargetPathDto, WriterError,
};

impl super::WriterAppService {
    pub fn list_starmaps(&self) -> Result<Vec<StarMapMetaDto>, WriterError> {
        self.api.list_starmaps()
    }

    pub fn list_root_starmaps(&self) -> Result<Vec<StarMapMetaDto>, WriterError> {
        self.api.list_root_starmaps()
    }

    pub fn create_starmap(
        &self,
        title: String,
        desc: String,
    ) -> Result<StarMapMetaDto, WriterError> {
        self.api.create_starmap(&title, &desc, None)
    }

    #[cfg(feature = "harmony-ffi")]
    pub(crate) fn starmap_object_exists(
        &self,
        starmap_id: &str,
        object: crate::starmap::types::StarMapObjectId<'_>,
    ) -> Result<bool, WriterError> {
        self.api.starmap_object_exists(starmap_id, object)
    }

    pub fn get_starmap_graph(&self, starmap_id: String) -> Result<StarMapGraphDto, WriterError> {
        self.api.get_starmap_graph(&starmap_id)
    }

    /// 按 `root starmap + 路径段` 解析当前层星图，转发到 Core API。
    ///
    /// 层级身份由 root + segments 逐段穿越决定，解析失败返回 `Err`，
    /// 调用方（FFI / 平台端）不得回退到点击事件传来的裸目标 ID。
    pub fn resolve_starmap_path(
        &self,
        root_starmap_id: &str,
        segments: Vec<StarMapPathSegmentDto>,
    ) -> Result<StarMapResolvedPathDto, WriterError> {
        self.api.resolve_starmap_path(root_starmap_id, segments)
    }

    pub fn add_starmap_node(
        &self,
        starmap_id: String,
        node: StarMapNodeDto,
        x: f64,
        y: f64,
    ) -> Result<StarMapNodeDto, WriterError> {
        self.api.add_starmap_node(&starmap_id, node, x, y)
    }

    pub fn update_starmap_node(
        &self,
        starmap_id: String,
        node_id: String,
        patch: StarMapNodePatchInputDto,
    ) -> Result<StarMapNodeDto, WriterError> {
        self.api
            .update_starmap_node(&starmap_id, &node_id, patch.into())
    }

    /// 只提交共享素材内容（标题/正文/样式/portal/anchors），不移动画布实例。
    ///
    /// Issue #1060：显式命令按 DTO 中携带的 `expected_definition_revision`
    /// 校验素材版本；带位置字段的补丁必须改走 [`Self::move_starmap_node`]。
    pub fn update_starmap_node_definition(
        &self,
        starmap_id: String,
        node_id: String,
        patch: StarMapNodePatchInputDto,
    ) -> Result<StarMapNodeDto, WriterError> {
        let patch: StarMapNodePatchDto = patch.into();
        // 显式命令只改共享内容；位置属于画布实例，必须走 move_starmap_node。
        if patch.position.is_some() {
            return Err(WriterError::Other(
                "update_starmap_node_definition cannot change position; use move_starmap_node"
                    .to_string(),
            ));
        }
        self.api
            .update_starmap_node_expected(&starmap_id, &node_id, patch, None)
    }

    /// 只移动画布实例，校验调用方读到的实例 revision。
    ///
    /// Issue #1060：`expected_instance_revision` 来自 `StarMapNodeDto.updated_at`；
    /// 共享素材版本不由本命令校验，也不会被本命令修改。
    pub fn move_starmap_node(
        &self,
        starmap_id: String,
        node_id: String,
        position: StarMapPointDto,
        expected_instance_revision: Option<u64>,
    ) -> Result<StarMapNodeDto, WriterError> {
        let patch = StarMapNodePatchDto {
            title: None,
            kind: None,
            payload: None,
            content: None,
            anchors: None,
            portal: None,
            position: Some(position),
            style: None,
            provenance: None,
            expected_definition_revision: None,
            trajectory: Vec::new(),
        };
        self.api.update_starmap_node_expected(
            &starmap_id,
            &node_id,
            patch,
            expected_instance_revision,
        )
    }

    pub fn delete_starmap_node(
        &self,
        starmap_id: String,
        node_id: String,
    ) -> Result<bool, WriterError> {
        self.api.delete_starmap_node(&starmap_id, &node_id)
    }

    pub fn list_starmap_library_json(&self, scope_json: String) -> Result<String, WriterError> {
        self.api.list_starmap_library_json(&scope_json)
    }

    /// 面向复用侧（画布素材区、素材库）的库快照：过滤 Core 自动生成的归属，
    /// 只返回用户显式登记过的素材。平台端不得自行按 `automaticallyAdded`
    /// 再实现一套过滤规则。
    pub fn list_starmap_library_for_reuse_json(
        &self,
        scope_json: String,
    ) -> Result<String, WriterError> {
        self.api.list_starmap_library_for_reuse_json(&scope_json)
    }

    pub fn create_starmap_library_folder_json(
        &self,
        scope_json: String,
        parent_folder_id: Option<String>,
        name: String,
    ) -> Result<String, WriterError> {
        self.api
            .create_starmap_library_folder_json(&scope_json, parent_folder_id, &name)
    }

    pub fn move_starmap_library_entry_json(
        &self,
        entry_id: String,
        scope_json: String,
        parent_folder_id: Option<String>,
    ) -> Result<String, WriterError> {
        self.api
            .move_starmap_library_entry_json(&entry_id, &scope_json, parent_folder_id)
    }

    /// 把画布上已存在的对象显式登记为可复用素材；已经登记过的条目原样返回。
    pub fn show_starmap_library_asset_json(
        &self,
        target_json: String,
    ) -> Result<String, WriterError> {
        self.api.show_starmap_library_asset_json(&target_json)
    }

    pub fn add_starmap_node_reference(
        &self,
        starmap_id: String,
        asset_id: String,
        x: f64,
        y: f64,
    ) -> Result<StarMapNodeDto, WriterError> {
        self.api
            .add_starmap_node_reference(&starmap_id, &asset_id, x, y)
    }

    pub fn add_starmap_reference(
        &self,
        host_starmap_id: String,
        target_starmap_id: String,
        x: f64,
        y: f64,
    ) -> Result<StarMapEmbedDto, WriterError> {
        self.api
            .add_starmap_reference(&host_starmap_id, &target_starmap_id, x, y)
    }

    pub fn copy_starmap_library_asset_json(
        &self,
        target_json: String,
        scope_json: String,
        title: Option<String>,
    ) -> Result<String, WriterError> {
        self.api
            .copy_starmap_library_asset_json(&target_json, &scope_json, title)
    }

    pub fn list_starmap_asset_references_json(
        &self,
        target_json: String,
    ) -> Result<String, WriterError> {
        self.api.list_starmap_asset_references_json(&target_json)
    }

    pub fn delete_starmap_library_asset_json(
        &self,
        target_json: String,
    ) -> Result<bool, WriterError> {
        self.api.delete_starmap_library_asset_json(&target_json)
    }

    /// 释放素材：只撤销库归属并写 tombstone，节点/星图本体与画布引用保持不变。
    /// 删除后同一对象可再次登记并恢复原归属；平台端不得先查引用再自己决定删除。
    pub fn release_starmap_library_asset_json(
        &self,
        target_json: String,
    ) -> Result<bool, WriterError> {
        self.api.release_starmap_library_asset_json(&target_json)
    }

    /// 让单个画布节点实例脱离共享素材，改绑到独立本体；其它引用不变。
    pub fn detach_starmap_node_instance_json(
        &self,
        starmap_id: String,
        instance_id: String,
    ) -> Result<String, WriterError> {
        self.api
            .detach_starmap_node_instance_json(&starmap_id, &instance_id)
    }

    pub fn remove_starmap_instance(
        &self,
        starmap_id: String,
        instance_id: String,
        is_embed: bool,
    ) -> Result<bool, WriterError> {
        self.api
            .remove_starmap_instance(&starmap_id, &instance_id, is_embed)
    }

    pub fn add_starmap_edge(
        &self,
        starmap_id: String,
        edge: StarMapEdgeDto,
    ) -> Result<StarMapEdgeDto, WriterError> {
        self.api.add_starmap_edge(&starmap_id, edge)
    }

    pub fn update_starmap_edge(
        &self,
        starmap_id: String,
        edge_id: String,
        patch: StarMapEdgePatchInputDto,
    ) -> Result<StarMapEdgeDto, WriterError> {
        self.api
            .update_starmap_edge(&starmap_id, &edge_id, patch.into())
    }

    pub fn delete_starmap_edge(
        &self,
        starmap_id: String,
        edge_id: String,
    ) -> Result<bool, WriterError> {
        self.api.delete_starmap_edge(&starmap_id, &edge_id)
    }

    pub fn add_starmap_embed(
        &self,
        starmap_id: String,
        embed: StarMapEmbedDto,
    ) -> Result<StarMapEmbedDto, WriterError> {
        self.api.add_starmap_embed(&starmap_id, embed)
    }

    pub fn embed_existing_starmap(
        &self,
        host_starmap_id: String,
        child_starmap_id: String,
        position: StarMapPointDto,
    ) -> Result<StarMapEmbedDto, WriterError> {
        self.api
            .embed_existing_starmap(&host_starmap_id, &child_starmap_id, position)
    }

    pub fn create_starmap_child_embed(
        &self,
        host_starmap_id: String,
        title: String,
        position: StarMapPointDto,
    ) -> Result<CreateStarMapChildEmbedResultDto, WriterError> {
        self.api
            .create_starmap_child_embed(&host_starmap_id, &title, position)
    }

    pub fn update_starmap_embed(
        &self,
        starmap_id: String,
        instance_id: String,
        patch: StarMapEmbedPatchInputDto,
    ) -> Result<StarMapEmbedDto, WriterError> {
        self.api
            .update_starmap_embed(&starmap_id, &instance_id, patch.into())
    }

    pub fn delete_starmap_embed(
        &self,
        starmap_id: String,
        instance_id: String,
    ) -> Result<bool, WriterError> {
        self.api.delete_starmap_embed(&starmap_id, &instance_id)
    }

    pub fn add_starmap_link(
        &self,
        starmap_id: String,
        link: StarMapLinkDto,
    ) -> Result<StarMapLinkDto, WriterError> {
        self.api.add_starmap_link(&starmap_id, link)
    }

    pub fn update_starmap_link(
        &self,
        starmap_id: String,
        link_id: String,
        patch: StarMapLinkPatchInputDto,
    ) -> Result<StarMapLinkDto, WriterError> {
        self.api
            .update_starmap_link(&starmap_id, &link_id, patch.into())
    }

    pub fn delete_starmap_link(
        &self,
        starmap_id: String,
        link_id: String,
    ) -> Result<bool, WriterError> {
        self.api.delete_starmap_link(&starmap_id, &link_id)
    }

    pub fn find_starmap_references(
        &self,
        target_starmap_id: String,
    ) -> Result<Vec<StarMapReferenceDto>, WriterError> {
        self.api.find_starmap_references(&target_starmap_id)
    }

    /// Fix 4: 确认星图删除 tombstone 已被同步方持久化。
    pub fn ack_starmap_deletions(
        &self,
        starmap_id: String,
        acknowledged_revision: u64,
    ) -> Result<(), WriterError> {
        self.api
            .ack_starmap_deletions(&starmap_id, acknowledged_revision)
    }

    pub fn flush_starmap_store(&self, starmap_id: String) -> Result<bool, WriterError> {
        self.api.flush_starmap_store(&starmap_id)
    }

    pub fn close_starmap_store(&self, starmap_id: String) -> Result<bool, WriterError> {
        self.api.close_starmap_store(&starmap_id)
    }

    pub fn flush_all_starmap_stores(&self) -> Result<bool, WriterError> {
        self.api.flush_all_starmap_stores()
    }

    pub fn list_starmap_links(
        &self,
        starmap_id: String,
    ) -> Result<crate::api::types::StarMapLinkListWithDiagnosticsDto, WriterError> {
        self.api.list_starmap_links(&starmap_id)
    }

    pub fn get_starmap_phased_snapshot(
        &self,
        starmap_id: String,
        request: crate::api::types::PhasedSnapshotRequestDto,
    ) -> Result<StarMapPhasedSnapshotDto, WriterError> {
        self.api.get_starmap_phased_snapshot(&starmap_id, &request)
    }

    /// 解析星图导航路由，返回当前画布位置。转发到 Core API。
    pub fn resolve_starmap_navigation(
        &self,
        root_starmap_id: String,
        segments: Vec<StarMapPathSegmentDto>,
    ) -> Result<StarMapNavigationLocationDto, WriterError> {
        self.api
            .resolve_starmap_navigation(root_starmap_id, segments)
    }

    /// 通过 Embed 实例进入子画布。转发到 Core API。
    pub fn enter_starmap_embed(
        &self,
        root_starmap_id: String,
        segments: Vec<StarMapPathSegmentDto>,
        instance_id: String,
    ) -> Result<crate::api::types::EnterStarmapResultDto, WriterError> {
        self.api
            .enter_starmap_embed(root_starmap_id, segments, instance_id)
    }

    /// 通过 Portal 节点进入子画布。转发到 Core API。
    pub fn enter_starmap_portal(
        &self,
        root_starmap_id: String,
        segments: Vec<StarMapPathSegmentDto>,
        node_id: String,
    ) -> Result<crate::api::types::EnterStarmapResultDto, WriterError> {
        self.api
            .enter_starmap_portal(root_starmap_id, segments, node_id)
    }

    /// 退出当前画布，返回上一层导航路由。转发到 Core API。
    pub fn exit_starmap_canvas(
        &self,
        route: StarMapNavigationRouteDto,
    ) -> Result<StarMapNavigationRouteDto, WriterError> {
        self.api.exit_starmap_canvas(route)
    }

    /// 跳到指定祖先层级，返回截断后的导航路由。转发到 Core API。
    pub fn jump_starmap_ancestor(
        &self,
        route: StarMapNavigationRouteDto,
        depth: u32,
    ) -> Result<StarMapNavigationRouteDto, WriterError> {
        self.api.jump_starmap_ancestor(route, depth)
    }

    /// 创建跨画布边并真正写入宿主图 Store（事务操作）。转发到 Core API。
    ///
    /// 返回 `CreateCrossCanvasEdgeResultDto`（`ownerStarmapId` + 完整 `edge`），
    /// 供平台端后续修改/删除原始边。
    pub fn create_cross_canvas_edge(
        &self,
        from: StarMapEndpointSelectionDto,
        to: StarMapEndpointSelectionDto,
        kind: crate::api::types::StarMapEdgeKindDto,
        label: Option<String>,
        payload: Option<String>,
    ) -> Result<crate::api::types::CreateCrossCanvasEdgeResultDto, WriterError> {
        self.api
            .create_cross_canvas_edge(from, to, kind, label, payload)
    }

    /// 列出与特定画布或目标相关的所有连接。转发到 Core API。
    pub fn list_starmap_connections(
        &self,
        route: StarMapNavigationRouteDto,
        target: Option<StarMapTargetDetailDto>,
    ) -> Result<Vec<StarMapConnectionInfoDto>, WriterError> {
        self.api.list_starmap_connections(route, target)
    }

    /// 规划跨层连线应当落在哪张图上。转发到 Core API。
    ///
    /// 输入是两条从同一根星图出发的绝对端点路径，返回宿主星图、宿主 Scene
    /// 路径和两条相对宿主的端点路径；自环/不可解析/不同根都返回 `Err`。
    pub fn plan_cross_layer_connection(
        &self,
        from: StarMapTargetPathDto,
        to: StarMapTargetPathDto,
    ) -> Result<crate::api::types::CrossLayerConnectionPlanDto, WriterError> {
        self.api.plan_cross_layer_connection(from, to)
    }
}
