// =============================================================================
// starmap_bridge.rs — 星图 Core DTO / CRUD 适配层
// =============================================================================
//
// 引用了什么：
// - writer_core::api::types::*：星图节点、边、布局及相关 Patch 更新 DTO。
// - writer_core::api::WriterCoreApi：核心库主业务 API。
//
// 干什么的：
// - 负责星图领域核心 DTO 到客户端需要的兼容 JSON 字符串的双向数据编解码与类型转换。
// - 提供星图生命周期（列表获取、绑定/解绑作品、创建/重命名/删除星图）的底层桥接。
// - 提供图数据点、线、嵌入式富文本元素（add_starmap_embed 等）的增删改查动作。
//
// 不干什么：
// - 不再实现边渲染、命中测试、网格布局等纯显示几何算法——它们归
//   apps/Linux_qt/src/starmap_view/bridge.rs（Linux 平台端显示层入口）。
// - graph 读取的布局派生已移到 backend 组合边界，本模块只做 Core DTO/CRUD/
//   ResultEnvelope 适配，不调用 starmap_view::bridge::*。
//
// 被什么引用：
// - 被 apps/Linux_qt/src/backend/starmap_backend.rs 及其分文件引用，作为后端
//   QObject 完成星图数据管理（CRUD）的执行模块。
// =============================================================================

use writer_core::api::types::{
    StarMapEdgeDto, StarMapEdgeKindDto, StarMapEdgePatchDto, StarMapEmbedDto, StarMapEmbedPatchDto,
    StarMapEmbedPatchInputDto, StarMapLinkDto, StarMapLinkPatchDto, StarMapLinkPatchInputDto,
    StarMapNavigationRouteDto, StarMapNodeContentDto, StarMapNodeDto, StarMapNodeKindDto,
    StarMapNodePatchDto, StarMapPathSegmentDto, StarMapPointDto, StarMapProvenanceDto,
    StarMapTargetDetailDto, StarMapTargetPathDto,
};
use writer_core::api::{WriterCoreApi, WriterError};

fn take_expected_revision(value: &mut serde_json::Value) -> Option<u64> {
    value
        .as_object_mut()
        .and_then(|object| object.remove("expectedRevision"))
        .and_then(|revision| revision.as_u64())
}

fn parse_node_kind(kind: &str) -> StarMapNodeKindDto {
    serde_json::from_value(serde_json::json!(kind)).unwrap_or(StarMapNodeKindDto::Note)
}

fn parse_edge_kind(kind: &str) -> StarMapEdgeKindDto {
    serde_json::from_value(serde_json::json!(kind)).unwrap_or(StarMapEdgeKindDto::RelatedTo)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or(std::time::Duration::ZERO)
        .as_millis() as u64
}

fn envelope<T: serde::Serialize>(result: Result<T, WriterError>) -> String {
    match result {
        Ok(data) => writer_core::api::ResultEnvelope::success(data).to_json_string(),
        Err(error) => writer_core::api::ResultEnvelope::<T>::error(error).to_json_string(),
    }
}

/// 包装 Core 的 `*_json` API：这些函数返回的是**已经序列化好的 JSON 文本**
/// （对象或数组），直接放进 `ResultEnvelope.data` 会变成「字符串里再套一层
/// JSON」，QML 与 Rust 模型读 `data.get("folders")` / `Array.isArray(data)`
/// 全部落空。这里先把文本还原成 `serde_json::Value` 再包 envelope，`data`
/// 才真的是对象/数组。
fn envelope_json(result: Result<String, WriterError>) -> String {
    let result = result.and_then(|text| {
        serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|error| WriterError::Other(error.to_string()))
    });
    envelope(result)
}

fn envelope_err_str(msg: &str) -> String {
    envelope::<serde_json::Value>(Err(WriterError::Other(msg.to_string())))
}

pub fn list_starmaps(api: &WriterCoreApi) -> String {
    envelope(api.list_starmaps())
}

pub fn starmap_cover_counts(api: &WriterCoreApi, starmap_id: &str) -> String {
    envelope(api.starmap_cover_counts(starmap_id))
}

pub fn list_starmap_library(api: &WriterCoreApi, scope_json: &str) -> String {
    envelope_json(api.list_starmap_library_for_reuse_json(scope_json))
}

pub fn show_starmap_library_asset(api: &WriterCoreApi, target_json: &str) -> String {
    envelope_json(api.show_starmap_library_asset_json(target_json))
}

pub fn create_starmap_library_folder(
    api: &WriterCoreApi,
    scope_json: &str,
    parent_folder_id: Option<&str>,
    name: &str,
) -> String {
    envelope_json(api.create_starmap_library_folder_json(
        scope_json,
        parent_folder_id.map(ToOwned::to_owned),
        name,
    ))
}

pub fn move_starmap_library_entry(
    api: &WriterCoreApi,
    entry_id: &str,
    scope_json: &str,
    parent_folder_id: Option<&str>,
) -> String {
    envelope_json(api.move_starmap_library_entry_json(
        entry_id,
        scope_json,
        parent_folder_id.map(ToOwned::to_owned),
    ))
}

pub fn add_starmap_node_reference(
    api: &WriterCoreApi,
    starmap_id: &str,
    asset_id: &str,
    x: f64,
    y: f64,
) -> String {
    envelope(api.add_starmap_node_reference(starmap_id, asset_id, x, y))
}

pub fn add_starmap_reference(
    api: &WriterCoreApi,
    host_starmap_id: &str,
    target_starmap_id: &str,
    x: f64,
    y: f64,
) -> String {
    envelope(api.add_starmap_reference(host_starmap_id, target_starmap_id, x, y))
}

pub fn copy_starmap_library_asset(
    api: &WriterCoreApi,
    target_json: &str,
    scope_json: &str,
    title: Option<&str>,
) -> String {
    envelope_json(api.copy_starmap_library_asset_json(
        target_json,
        scope_json,
        title.map(ToOwned::to_owned),
    ))
}

pub fn list_starmap_asset_references(api: &WriterCoreApi, target_json: &str) -> String {
    envelope_json(api.list_starmap_asset_references_json(target_json))
}

pub fn delete_starmap_library_asset(api: &WriterCoreApi, target_json: &str) -> String {
    envelope(api.delete_starmap_library_asset_json(target_json))
}

pub fn release_starmap_library_asset(api: &WriterCoreApi, target_json: &str) -> String {
    envelope(api.release_starmap_library_asset_json(target_json))
}

pub fn detach_starmap_node_instance(
    api: &WriterCoreApi,
    starmap_id: &str,
    instance_id: &str,
) -> String {
    envelope_json(api.detach_starmap_node_instance_json(starmap_id, instance_id))
}

pub fn delete_starmap_node_assets(api: &WriterCoreApi, asset_ids_json: &str) -> String {
    let ids = serde_json::from_str::<Vec<String>>(asset_ids_json).map_err(WriterError::from);
    envelope(ids.and_then(|ids| api.delete_starmap_node_assets(&ids)))
}

pub fn remove_starmap_instance(
    api: &WriterCoreApi,
    starmap_id: &str,
    instance_id: &str,
    is_embed: bool,
) -> String {
    envelope(api.remove_starmap_instance(starmap_id, instance_id, is_embed))
}

pub fn list_starmaps_for_project(api: &WriterCoreApi, project_id: &str) -> String {
    envelope(api.list_starmaps_for_project(project_id))
}

pub fn get_starmap(api: &WriterCoreApi, starmap_id: &str) -> String {
    envelope(api.get_starmap(starmap_id))
}

pub fn create_starmap(
    api: &WriterCoreApi,
    title: &str,
    description: &str,
    accent_color: Option<&str>,
) -> String {
    envelope(api.create_starmap(title, description, accent_color))
}

pub fn rename_starmap(api: &WriterCoreApi, starmap_id: &str, new_title: &str) -> String {
    envelope(api.rename_starmap(starmap_id, new_title))
}

pub fn delete_starmap(api: &WriterCoreApi, starmap_id: &str) -> String {
    envelope(api.delete_starmap(starmap_id))
}

pub fn create_starmap_node(
    api: &WriterCoreApi,
    starmap_id: &str,
    title: &str,
    kind: &str,
    x: f64,
    y: f64,
) -> String {
    create_starmap_node_with_content(api, starmap_id, title, kind, "", (x, y))
}

pub fn create_starmap_node_with_content(
    api: &WriterCoreApi,
    starmap_id: &str,
    title: &str,
    kind: &str,
    body: &str,
    (x, y): (f64, f64),
) -> String {
    let now = now_ms();
    let node = StarMapNodeDto {
        id: format!("n_{}", uuid::Uuid::new_v4()),
        asset_id: String::new(),
        title: title.to_string(),
        kind: parse_node_kind(kind),
        payload: None,
        content: if body.is_empty() {
            StarMapNodeContentDto::default()
        } else {
            StarMapNodeContentDto {
                kind: "inline".to_string(),
                body: Some(body.to_string()),
                ..Default::default()
            }
        },
        anchors: vec![],
        portal: None,
        // Core 收口后显示策略由平台端自理，DTO 只保留 position 坐标与 style 外观。
        position: StarMapPointDto { x, y },
        style: Default::default(),
        provenance: Default::default(),
        created_at: now,
        updated_at: now,
        definition_revision: 0,
    };

    envelope(api.add_starmap_node(starmap_id, node, x, y))
}

pub fn update_starmap_node(
    api: &WriterCoreApi,
    starmap_id: &str,
    node_id: &str,
    patch_json: &str,
) -> String {
    let mut value: serde_json::Value = match serde_json::from_str(patch_json) {
        Ok(value) => value,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let expected_revision = take_expected_revision(&mut value);
    let patch: StarMapNodePatchDto = match serde_json::from_value(value) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };

    envelope(api.update_starmap_node_expected(starmap_id, node_id, patch, expected_revision))
}

pub fn delete_starmap_node(
    api: &WriterCoreApi,
    starmap_id: &str,
    node_id: &str,
    expected_revision: Option<u64>,
) -> String {
    envelope(api.delete_starmap_node_expected(starmap_id, node_id, expected_revision))
}

/// 解析 `root starmap + 路径段`，返回最终星图 ID。
///
/// `segments_json` 是 `StarMapPathSegmentDto` 数组的 JSON（QML 的
/// `currentPathSegments`：`enterEmbed{instanceId}` / `enterPortal{nodeId}`）。
/// 当前层身份由 root + segments 逐段穿越决定，解析失败返回错误 envelope，
/// 调用方不得回退到点击事件传来的裸目标 ID。
pub fn resolve_starmap_path(
    api: &WriterCoreApi,
    root_starmap_id: &str,
    segments_json: &str,
) -> String {
    let segments: Vec<StarMapPathSegmentDto> = match serde_json::from_str(segments_json) {
        Ok(s) => s,
        Err(e) => return envelope_err_str(&format!("Invalid path segments JSON: {}", e)),
    };
    envelope(api.resolve_starmap_path(root_starmap_id, segments))
}

// -----------------------------------------------------------------------------
// 星图导航路由（独立画布）envelope 接口 — Issue #902 / #929
// -----------------------------------------------------------------------------
//
// 每张星图是独立画布，Core 只保存"根星图 + 语义路径段"的导航路由，
// 不保存任何镜头/相机/视口参数。平台端用这三个接口做画布切换：
//   - resolve_starmap_navigation：按 root + segments 定位当前活动画布；
//   - enter_starmap_embed：从当前 route 追加一个 Embed 段进入子画布；
//   - exit_starmap_canvas：弹出 route 最后一个段回到父画布（纯路径操作）。
// 路由语义完全在 Core，平台端不得用点击事件传来的裸 targetStarmapId 当路由。

/// 解析导航路由（root + segments），返回 `StarMapNavigationLocationDto`。
///
/// `segments_json` 是 `StarMapPathSegmentDto` 数组的 JSON
/// （`enterEmbed{instanceId}` / `enterPortal{nodeId}`，camelCase）。
pub fn resolve_starmap_navigation(
    api: &WriterCoreApi,
    root_starmap_id: &str,
    segments_json: &str,
) -> String {
    let segments: Vec<StarMapPathSegmentDto> = match serde_json::from_str(segments_json) {
        Ok(s) => s,
        Err(e) => return envelope_err_str(&format!("Invalid path segments JSON: {}", e)),
    };
    envelope(api.resolve_starmap_navigation(root_starmap_id.to_string(), segments))
}

/// 通过 Embed 实例进入子画布，返回 `EnterStarmapResultDto`（route + location）。
///
/// `segments_json` 是**当前活动画布**的路径段；Core 会校验当前位置有效后
/// 追加新的 `enterEmbed{instanceId}` 段，并返回更新后的完整 route。
pub fn enter_starmap_embed(
    api: &WriterCoreApi,
    root_starmap_id: &str,
    segments_json: &str,
    instance_id: &str,
) -> String {
    let segments: Vec<StarMapPathSegmentDto> = match serde_json::from_str(segments_json) {
        Ok(s) => s,
        Err(e) => return envelope_err_str(&format!("Invalid path segments JSON: {}", e)),
    };
    // Qt 把旧传送门画成子图入口，但这类显示键对应的是节点，不是 Embed 实例。
    let root = root_starmap_id.to_string();
    let result = match instance_id.strip_prefix("legacy-portal:") {
        Some(node_id) => api.enter_starmap_portal(root, segments, node_id.to_string()),
        None => api.enter_starmap_embed(root, segments, instance_id.to_string()),
    };
    envelope(result)
}

/// 退出当前画布，返回父 `StarMapNavigationRouteDto`（纯路径操作，不访问磁盘）。
///
/// `route_json` 是 `StarMapNavigationRouteDto`（camelCase：rootStarmapId + segments）。
/// 对同一目标星图的多个 Embed，返回的父路由仍保留**原进入实例**。
pub fn exit_starmap_canvas(api: &WriterCoreApi, route_json: &str) -> String {
    let route: StarMapNavigationRouteDto = match serde_json::from_str(route_json) {
        Ok(r) => r,
        Err(e) => return envelope_err_str(&format!("Invalid route JSON: {}", e)),
    };
    envelope(api.exit_starmap_canvas(route))
}

pub fn create_starmap_edge(
    api: &WriterCoreApi,
    starmap_id: &str,
    from_node_id: &str,
    to_node_id: &str,
    kind: &str,
    label: &str,
) -> String {
    let now = now_ms();
    let from = StarMapTargetPathDto {
        starmap_id: starmap_id.to_string(),
        segments: vec![],
        target: StarMapTargetDetailDto {
            kind: "node".to_string(),
            node_id: Some(from_node_id.to_string()),
            ..Default::default()
        },
    };
    let to = StarMapTargetPathDto {
        starmap_id: starmap_id.to_string(),
        segments: vec![],
        target: StarMapTargetDetailDto {
            kind: "node".to_string(),
            node_id: Some(to_node_id.to_string()),
            ..Default::default()
        },
    };
    let edge = StarMapEdgeDto {
        id: format!("e_{}", uuid::Uuid::new_v4()),
        from,
        to,
        kind: parse_edge_kind(kind),
        label: if label.is_empty() {
            None
        } else {
            Some(label.to_string())
        },
        payload: None,
        created_at: now,
        updated_at: now,
    };

    envelope(api.add_starmap_edge(starmap_id, edge))
}

/// 用 fromPath/toPath 建边（path 版，支持 Node 和 Embed 作为端点）。
///
/// `from_path_json` / `to_path_json` 是 StarMapTargetPathDto 的 JSON，
/// 反序列化后直接作为 edge 的 from/to，调用 Core 的 add_starmap_edge。
/// 与 `create_starmap_edge`（仅支持 Node 端点）互补，供 QML 在 connect 模式下
/// 把 Node 或 Embed 作为连线端点使用。
pub fn create_starmap_edge_with_paths(
    api: &WriterCoreApi,
    starmap_id: &str,
    from_path_json: &str,
    to_path_json: &str,
    kind: &str,
    label: &str,
) -> String {
    create_starmap_edge_with_paths_id(
        api,
        starmap_id,
        from_path_json,
        to_path_json,
        kind,
        label,
        "",
    )
}

pub fn create_starmap_edge_with_paths_id(
    api: &WriterCoreApi,
    starmap_id: &str,
    from_path_json: &str,
    to_path_json: &str,
    kind: &str,
    label: &str,
    reserved_id: &str,
) -> String {
    let id = if reserved_id.is_empty() {
        format!("e_{}", uuid::Uuid::new_v4())
    } else if reserved_id
        .strip_prefix("e_")
        .and_then(|value| uuid::Uuid::parse_str(value).ok())
        .is_some()
    {
        reserved_id.to_string()
    } else {
        return envelope_err_str("Invalid reserved edge ID");
    };
    let from: StarMapTargetPathDto = match serde_json::from_str(from_path_json) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid fromPath JSON: {}", e)),
    };
    let to: StarMapTargetPathDto = match serde_json::from_str(to_path_json) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid toPath JSON: {}", e)),
    };
    let now = now_ms();
    let edge = StarMapEdgeDto {
        id,
        from,
        to,
        kind: parse_edge_kind(kind),
        label: if label.is_empty() {
            None
        } else {
            Some(label.to_string())
        },
        payload: None,
        created_at: now,
        updated_at: now,
    };

    envelope(api.add_starmap_edge(starmap_id, edge))
}

/// 跨层连线宿主规划（Core 唯一事实来源）。
///
/// `from_path_json` / `to_path_json` 是两条从同一根星图出发的
/// `StarMapTargetPathDto`（`starmapId` 相同）。Core 解析两端所在 Scene，取
/// 最长公共前缀得到宿主星图和两条相对宿主的端点路径，返回
/// `hostStarmapId` / `hostSegments` / `from` / `to` 的 envelope。
/// 自环、不可解析路径、不同根星图都会返回错误 envelope，调用方不得自行猜测宿主。
pub fn plan_cross_layer_connection(
    api: &WriterCoreApi,
    from_path_json: &str,
    to_path_json: &str,
) -> String {
    let from: StarMapTargetPathDto = match serde_json::from_str(from_path_json) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid fromPath JSON: {}", e)),
    };
    let to: StarMapTargetPathDto = match serde_json::from_str(to_path_json) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid toPath JSON: {}", e)),
    };
    envelope(api.plan_cross_layer_connection(from, to))
}

pub fn workspace_changes_since(api: &WriterCoreApi, offset: u64) -> String {
    envelope(api.workspace_changes_since(offset))
}

/// 只投影两个端点都落在当前画布的祖先边；真实边仍保存在原宿主。
pub fn project_ancestor_starmap_edges(
    api: &WriterCoreApi,
    root_starmap_id: &str,
    segments_json: &str,
) -> String {
    let segments: Vec<StarMapPathSegmentDto> = match serde_json::from_str(segments_json) {
        Ok(segments) => segments,
        Err(error) => return envelope_err_str(&error.to_string()),
    };
    let result = api
        .project_ancestor_starmap_edges(StarMapNavigationRouteDto {
            root_starmap_id: root_starmap_id.to_string(),
            segments,
        })
        .map(|(ancestors, edges)| serde_json::json!({ "edges": edges, "ancestors": ancestors }));
    envelope(result)
}

pub fn update_starmap_edge(
    api: &WriterCoreApi,
    starmap_id: &str,
    edge_id: &str,
    patch_json: &str,
) -> String {
    let mut value: serde_json::Value = match serde_json::from_str(patch_json) {
        Ok(value) => value,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let expected_revision = take_expected_revision(&mut value);
    let patch: StarMapEdgePatchDto = match serde_json::from_value(value) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };

    envelope(api.update_starmap_edge_expected(starmap_id, edge_id, patch, expected_revision))
}

pub fn delete_starmap_edge(
    api: &WriterCoreApi,
    starmap_id: &str,
    edge_id: &str,
    expected_revision: Option<u64>,
) -> String {
    envelope(api.delete_starmap_edge_expected(starmap_id, edge_id, expected_revision))
}

// -----------------------------------------------------------------------------
// 星图子星图嵌入（embed）envelope 接口
// -----------------------------------------------------------------------------
//
// 子星图改回正式 Embed 语义：Core 的 StarMapEmbedDto 是嵌入的唯一真相源。
// bridge 层只负责生成 instance_id（`em_{uuid}`，与节点 `n_{uuid}` 模式一致）、
// 组装 host_path（指向当前星图）、调用 Core API，不复制业务状态机。

/// 创建子星图嵌入。
///
/// - `starmap_id`：宿主星图 id（当前星图）。
/// - `target_starmap_id`：被嵌入的子星图 id（由调用方先建好子星图再传入）。
/// - `label`：用户输入的子星图名称；空字符串存为 None。
/// - `x` / `y`：右键放置位置（宿主星图坐标系）。
///
/// `host_path` 指向当前星图（segments 空，target 用 Default），provenance 用默认值。
pub fn create_starmap_embed(
    api: &WriterCoreApi,
    starmap_id: &str,
    target_starmap_id: &str,
    label: &str,
    x: f64,
    y: f64,
) -> String {
    let now = now_ms();
    let embed = StarMapEmbedDto {
        instance_id: format!("em_{}", uuid::Uuid::new_v4()),
        target_starmap_id: target_starmap_id.to_string(),
        label: if label.is_empty() {
            None
        } else {
            Some(label.to_string())
        },
        position: StarMapPointDto { x, y },
        host_path: StarMapTargetPathDto {
            starmap_id: starmap_id.to_string(),
            segments: vec![],
            target: StarMapTargetDetailDto::default(),
        },
        provenance: StarMapProvenanceDto::default(),
        created_at: now,
        updated_at: now,
    };

    envelope(api.add_starmap_embed(starmap_id, embed))
}

/// 把一个已存在的一级星图嵌入宿主星图（Issue #1014 星图首页拖放）。
///
/// Core 会在同一写事务里新增 Embed、把被嵌入星图移出一级列表；返回新增 Embed。
pub fn embed_existing_starmap(
    api: &WriterCoreApi,
    host_starmap_id: &str,
    child_starmap_id: &str,
    x: f64,
    y: f64,
) -> String {
    envelope(api.embed_existing_starmap(
        host_starmap_id,
        child_starmap_id,
        StarMapPointDto { x, y },
    ))
}

/// 原子创建子星图并嵌入父图（Issue #805 评论 5907045450 第 5 部分）。
///
/// 调用 Core 的 `WriterCoreApi::create_starmap_child_embed`，一次性完成：
/// 1. 创建子星图 meta + index；
/// 2. 在父图添加 Embed；
/// 3. 记录 workspace history。
///
/// 替代 QML 侧 `create_starmap -> create_starmap_embed -> 失败时 delete_starmap`
/// 的非原子拼接。Core 侧通过 `starmap_child_embed` journal 保证 crash-safe。
///
/// - `host_starmap_id`：宿主星图 id（当前星图）。
/// - `title`：子星图标题。
/// - `x` / `y`：Embed 在宿主图中的位置（宿主星图坐标系）。
///
/// 返回 `CreateStarMapChildEmbedResultDto` 的 JSON envelope。
pub fn create_starmap_child_embed(
    api: &WriterCoreApi,
    host_starmap_id: &str,
    title: &str,
    x: f64,
    y: f64,
) -> String {
    let position = StarMapPointDto { x, y };
    envelope(api.create_starmap_child_embed(host_starmap_id, title, position))
}

/// 更新子星图嵌入。
///
/// `patch_json` 按 `StarMapEmbedPatchInputDto` 格式（label/clearLabel/position/hostPath），
/// 反序列化后 `Into<StarMapEmbedPatchDto>` 再调 Core。
pub fn update_starmap_embed(
    api: &WriterCoreApi,
    starmap_id: &str,
    instance_id: &str,
    patch_json: &str,
) -> String {
    let mut value: serde_json::Value = match serde_json::from_str(patch_json) {
        Ok(value) => value,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let expected_revision = take_expected_revision(&mut value);
    let input: StarMapEmbedPatchInputDto = match serde_json::from_value(value) {
        Ok(p) => p,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let patch: StarMapEmbedPatchDto = input.into();

    envelope(api.update_starmap_embed_expected(starmap_id, instance_id, patch, expected_revision))
}

/// 删除子星图嵌入。
pub fn delete_starmap_embed(
    api: &WriterCoreApi,
    starmap_id: &str,
    instance_id: &str,
    expected_revision: Option<u64>,
) -> String {
    envelope(api.delete_starmap_embed_expected(starmap_id, instance_id, expected_revision))
}

pub fn bind_starmap_to_project(api: &WriterCoreApi, starmap_id: &str, project_id: &str) -> String {
    envelope(api.bind_starmap_to_project(starmap_id, project_id))
}

pub fn set_main_starmap(api: &WriterCoreApi, starmap_id: &str, project_id: &str) -> String {
    envelope(api.set_main_starmap_for_project(starmap_id, project_id))
}

pub fn get_main_starmap(api: &WriterCoreApi, project_id: &str) -> String {
    envelope(api.get_main_starmap_for_project(project_id))
}

pub fn unbind_starmap(api: &WriterCoreApi, starmap_id: &str) -> String {
    envelope(api.unbind_starmap_from_project(starmap_id))
}

// -----------------------------------------------------------------------------
// 星图内部跳转链接（link）envelope 接口
// -----------------------------------------------------------------------------
//
// StarMapLink 是图内二元关系（source + target 两条 StarMapTargetPath），
// 用于引用/跳转/打开另一个内部目标。
// bridge 层生成 link_id（`lk_{uuid}`，与节点 `n_`/边 `e_`/embed `em_` 模式一致）、
// created_at/updated_at，调用 Core API。

/// 平台端创建内部链接的 JSON 入参：只收 source/target/label，
/// link_id/created_at/updated_at 由 bridge 层统一生成。
///
/// 字段命名 camelCase 与 Core DTO 序列化口径一致，避免 QML 端 snake_case 解析失败。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StarMapLinkCreateInput {
    source: StarMapTargetPathDto,
    target: StarMapTargetPathDto,
    label: Option<String>,
}

pub fn add_starmap_link(api: &WriterCoreApi, starmap_id: &str, link_json: &str) -> String {
    let input: StarMapLinkCreateInput = match serde_json::from_str(link_json) {
        Ok(i) => i,
        Err(e) => return envelope_err_str(&format!("Invalid link JSON: {}", e)),
    };
    // link_id/created_at/updated_at 由 bridge 层生成，与 create_starmap_node 在
    // bridge 层生成 `n_{uuid}` 的模式一致；Core 的 add_starmap_link 直接使用传入
    // 的 link_id（重复则报 Duplicate），不会内部生成新 id。
    let now = now_ms();
    let link = StarMapLinkDto {
        link_id: format!("lk_{}", uuid::Uuid::new_v4()),
        source: input.source,
        target: input.target,
        label: input.label,
        created_at: now,
        updated_at: now,
    };
    envelope(api.add_starmap_link(starmap_id, link))
}

pub fn update_starmap_link(
    api: &WriterCoreApi,
    starmap_id: &str,
    link_id: &str,
    patch_json: &str,
) -> String {
    // 平台端用扁平的 label + clear_label 表达 Option<Option<String>>，
    // 经 StarMapLinkPatchInputDto -> StarMapLinkPatchDto 转换后再交给 Core。
    let mut value: serde_json::Value = match serde_json::from_str(patch_json) {
        Ok(value) => value,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let expected_revision = take_expected_revision(&mut value);
    let input: StarMapLinkPatchInputDto = match serde_json::from_value(value) {
        Ok(i) => i,
        Err(e) => return envelope_err_str(&format!("Invalid patch JSON: {}", e)),
    };
    let patch: StarMapLinkPatchDto = input.into();
    envelope(api.update_starmap_link_expected(starmap_id, link_id, patch, expected_revision))
}

pub fn delete_starmap_link(
    api: &WriterCoreApi,
    starmap_id: &str,
    link_id: &str,
    expected_revision: Option<u64>,
) -> String {
    envelope(api.delete_starmap_link_expected(starmap_id, link_id, expected_revision))
}

pub fn list_starmap_links(api: &WriterCoreApi, starmap_id: &str) -> String {
    envelope(api.list_starmap_links(starmap_id))
}

/// 列出根星图，envelope 格式。
pub fn list_root_starmaps_json(api: &WriterCoreApi) -> String {
    envelope(api.list_root_starmaps())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #1072：Core 的 `*_json` API 返回已序列化文本，桥接层必须把它还原
    /// 成对象/数组再放进 `data`，否则 QML 与素材库模型读字段全部落空。
    #[test]
    fn envelope_json_unwraps_pre_serialized_payload() {
        let object = envelope_json(Ok(
            "{\"scope\":{\"kind\":\"global\"},\"entries\":[],\"folders\":[]}".to_string(),
        ));
        let value: serde_json::Value = serde_json::from_str(&object).expect("envelope 是 JSON");
        assert_eq!(value["success"], serde_json::Value::Bool(true));
        assert!(value["data"].is_object(), "data 必须是对象: {value}");
        assert!(value["data"]["folders"].is_array());
        assert!(value["data"]["entries"].is_array());

        let array = envelope_json(Ok("[]".to_string()));
        let value: serde_json::Value = serde_json::from_str(&array).expect("envelope 是 JSON");
        assert!(value["data"].is_array(), "data 必须是数组: {value}");
    }

    /// 文本本身不是合法 JSON 时不能把原文当 data 传下去。
    #[test]
    fn envelope_json_reports_parse_failure_as_error() {
        let broken = envelope_json(Ok("{not json".to_string()));
        let value: serde_json::Value = serde_json::from_str(&broken).expect("envelope 是 JSON");
        assert_eq!(value["success"], serde_json::Value::Bool(false));
        assert!(value.get("data").is_none() || value["data"].is_null());
    }
}
