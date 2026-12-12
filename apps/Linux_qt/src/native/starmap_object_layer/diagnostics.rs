//! 星图对象图层的渲染诊断快照与统计 JSON。
//!
//! 从 `starmap_object_layer.rs` 按职责拆分：本文件只负责计数、资源状态快照
//! 与 `render_statistics_json()`；对象矩形、图层属性和顶点构建仍在父模块与
//! `geometry.rs`。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub(super) static OBJECT_GEOMETRY_UPDATES: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_VERTEX_UPLOADS: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_STATIC_GEOMETRY_UPDATES: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_ACTIVE_GEOMETRY_UPDATES: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_STATIC_VERTEX_UPLOADS: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_ACTIVE_VERTEX_UPLOADS: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_CAMERA_UPDATES: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_TEXT_CREATED: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_TEXT_DESTROYED: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_ZOOM_FRAME_COUNT: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_ZOOM_FRAME_TOTAL_US: AtomicU64 = AtomicU64::new(0);
pub(super) static OBJECT_ZOOM_FRAME_MAX_US: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Default)]
pub(super) struct ObjectDiagnostics {
    pub(super) node_count: usize,
    pub(super) embed_count: usize,
    pub(super) node_normal_vertex_count: i32,
    pub(super) node_selected_vertex_count: i32,
    pub(super) embed_normal_vertex_count: i32,
    pub(super) embed_selected_vertex_count: i32,
    pub(super) node_normal_geometry_present: bool,
    pub(super) node_selected_geometry_present: bool,
    pub(super) embed_normal_geometry_present: bool,
    pub(super) embed_selected_geometry_present: bool,
    pub(super) active_vertex_count: i32,
    pub(super) active_kind: String,
    pub(super) active_id: String,
    pub(super) visible_text_count: i32,
    pub(super) anchor_x: f64,
    pub(super) anchor_y: f64,
    pub(super) zoom: f64,
    pub(super) translate_x: f64,
    pub(super) translate_y: f64,
    pub(super) reveal: f64,
    pub(super) corner_radius: f64,
    pub(super) sample_node_id: String,
    pub(super) sample_node_x: f64,
    pub(super) sample_node_y: f64,
    pub(super) sample_node_width: f64,
    pub(super) sample_node_height: f64,
    pub(super) shader_resource_exists: bool,
}

pub(super) static OBJECT_DIAGNOSTICS: Mutex<Option<ObjectDiagnostics>> = Mutex::new(None);

const OBJECT_VERTEX_QSB_SHADERS: Option<&str> = option_env!("SUJIAN_OBJECT_VERTEX_QSB_SHADERS");
const OBJECT_FRAGMENT_QSB_SHADERS: Option<&str> = option_env!("SUJIAN_OBJECT_FRAGMENT_QSB_SHADERS");
const OBJECT_VERTEX_QSB_STANDARD_GLSL: Option<&str> =
    option_env!("SUJIAN_OBJECT_VERTEX_QSB_STANDARD_GLSL");
const OBJECT_VERTEX_QSB_BATCHABLE_GLSL: Option<&str> =
    option_env!("SUJIAN_OBJECT_VERTEX_QSB_BATCHABLE_GLSL");
const OBJECT_FRAGMENT_QSB_STANDARD_GLSL: Option<&str> =
    option_env!("SUJIAN_OBJECT_FRAGMENT_QSB_STANDARD_GLSL");
const OBJECT_VERTEX_QSB_QTQUICK_READY: Option<&str> =
    option_env!("SUJIAN_OBJECT_VERTEX_QSB_QTQUICK_READY");
const OBJECT_FRAGMENT_QSB_QTQUICK_READY: Option<&str> =
    option_env!("SUJIAN_OBJECT_FRAGMENT_QSB_QTQUICK_READY");

fn split_metadata(value: Option<&str>, separator: char) -> Vec<&str> {
    value
        .unwrap_or_default()
        .split(separator)
        .filter(|item| !item.is_empty())
        .collect()
}

/// 诊断用渲染统计：只含计数与实际资源状态，不含星图正文。
pub fn render_statistics_json() -> String {
    let snapshot = OBJECT_DIAGNOSTICS
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default();
    let vertex_shaders = split_metadata(OBJECT_VERTEX_QSB_SHADERS, ';');
    let fragment_shaders = split_metadata(OBJECT_FRAGMENT_QSB_SHADERS, ';');
    let vertex_standard = split_metadata(OBJECT_VERTEX_QSB_STANDARD_GLSL, ',');
    let vertex_batchable = split_metadata(OBJECT_VERTEX_QSB_BATCHABLE_GLSL, ',');
    let fragment_standard = split_metadata(OBJECT_FRAGMENT_QSB_STANDARD_GLSL, ',');
    let opengl_ready = OBJECT_VERTEX_QSB_QTQUICK_READY == Some("1")
        && OBJECT_FRAGMENT_QSB_QTQUICK_READY == Some("1");
    let zoom_frame_count = OBJECT_ZOOM_FRAME_COUNT.load(Ordering::Relaxed);
    let zoom_frame_total_ms = OBJECT_ZOOM_FRAME_TOTAL_US.load(Ordering::Relaxed) as f64 / 1000.0;
    let zoom_frame_max_ms = OBJECT_ZOOM_FRAME_MAX_US.load(Ordering::Relaxed) as f64 / 1000.0;
    let zoom_frame_average_ms = if zoom_frame_count == 0 {
        0.0
    } else {
        zoom_frame_total_ms / zoom_frame_count as f64
    };
    serde_json::json!({
        "objectGeometryUpdates": OBJECT_GEOMETRY_UPDATES.load(Ordering::Relaxed),
        "objectVertexUploads": OBJECT_VERTEX_UPLOADS.load(Ordering::Relaxed),
        "objectStaticGeometryUpdates": OBJECT_STATIC_GEOMETRY_UPDATES.load(Ordering::Relaxed),
        "objectActiveGeometryUpdates": OBJECT_ACTIVE_GEOMETRY_UPDATES.load(Ordering::Relaxed),
        "objectStaticVertexUploads": OBJECT_STATIC_VERTEX_UPLOADS.load(Ordering::Relaxed),
        "objectActiveVertexUploads": OBJECT_ACTIVE_VERTEX_UPLOADS.load(Ordering::Relaxed),
        "objectCameraUpdates": OBJECT_CAMERA_UPDATES.load(Ordering::Relaxed),
        "objectTextCreated": OBJECT_TEXT_CREATED.load(Ordering::Relaxed),
        "objectTextDestroyed": OBJECT_TEXT_DESTROYED.load(Ordering::Relaxed),
        "objectZoomFrameCount": zoom_frame_count,
        "objectZoomFrameTotalMs": zoom_frame_total_ms,
        "objectZoomFrameMaxMs": zoom_frame_max_ms,
        "objectZoomFrameAverageMs": zoom_frame_average_ms,
        "objectNodeCount": snapshot.node_count,
        "objectEmbedCount": snapshot.embed_count,
        "nodeNormalVertexCount": snapshot.node_normal_vertex_count,
        "nodeSelectedVertexCount": snapshot.node_selected_vertex_count,
        "embedNormalVertexCount": snapshot.embed_normal_vertex_count,
        "embedSelectedVertexCount": snapshot.embed_selected_vertex_count,
        "nodeNormalGeometryPresent": snapshot.node_normal_geometry_present,
        "nodeSelectedGeometryPresent": snapshot.node_selected_geometry_present,
        "embedNormalGeometryPresent": snapshot.embed_normal_geometry_present,
        "embedSelectedGeometryPresent": snapshot.embed_selected_geometry_present,
        "activeVertexCount": snapshot.active_vertex_count,
        "activeObjectKind": snapshot.active_kind,
        "activeObjectId": snapshot.active_id,
        "visibleTextInstanceCount": snapshot.visible_text_count,
        "shaderResourceExists": snapshot.shader_resource_exists,
        "shaderBuildToolValidated": !vertex_shaders.is_empty()
            && !fragment_shaders.is_empty(),
        "shaderVertexBuildShaders": vertex_shaders,
        "shaderFragmentBuildShaders": fragment_shaders,
        "shaderVertexStandardGlslVariants": vertex_standard,
        "shaderVertexBatchableGlslVariants": vertex_batchable,
        "shaderFragmentStandardGlslVariants": fragment_standard,
        "shaderQtQuickVariantsReady": opengl_ready,
        "shaderPipelineVerified": false,
        "anchor": [snapshot.anchor_x, snapshot.anchor_y],
        "zoom": snapshot.zoom,
        "cameraTranslation": [snapshot.translate_x, snapshot.translate_y],
        "reveal": snapshot.reveal,
        "cornerRadius": snapshot.corner_radius,
        "sampleNode": {
            "id": snapshot.sample_node_id,
            "x": snapshot.sample_node_x,
            "y": snapshot.sample_node_y,
            "width": snapshot.sample_node_width,
            "height": snapshot.sample_node_height,
        },
    })
    .to_string()
}
