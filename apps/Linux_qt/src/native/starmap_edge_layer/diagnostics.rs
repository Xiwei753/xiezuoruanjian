//! 星图连线图层的渲染诊断快照与统计 JSON。
//!
//! 从 `starmap_edge_layer.rs` 按职责拆分：本文件只负责计数、资源状态快照
//! 与 `render_statistics_json()`；图层属性、顶点构建和场景图更新仍在父模块。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub(super) static EDGE_GEOMETRY_UPDATES: AtomicU64 = AtomicU64::new(0);
pub(super) static EDGE_VERTEX_UPLOADS: AtomicU64 = AtomicU64::new(0);
pub(super) static EDGE_CAMERA_UPDATES: AtomicU64 = AtomicU64::new(0);

/// 最近一次同步/渲染状态。只记录数量、坐标与资源状态，不包含正文。
/// update_paint_node 在渲染线程写，诊断导出线程读取，用 Mutex 串行化。
#[derive(Clone, Default)]
pub(super) struct EdgeDiagnostics {
    pub(super) edge_render_count: usize,
    pub(super) normal_vertex_count: i32,
    pub(super) selected_vertex_count: i32,
    pub(super) normal_geometry_vertex_count: i32,
    pub(super) selected_geometry_vertex_count: i32,
    pub(super) normal_geometry_present: bool,
    pub(super) selected_geometry_present: bool,
    pub(super) normal_material_present: bool,
    pub(super) selected_material_present: bool,
    pub(super) viewport_x: f64,
    pub(super) viewport_y: f64,
    pub(super) stroke_half: f64,
    pub(super) zoom: f64,
    pub(super) normal_width_px: f64,
    pub(super) selected_width_px: f64,
    pub(super) translate_x: f64,
    pub(super) translate_y: f64,
    pub(super) normal_color: String,
    pub(super) normal_alpha: f64,
    pub(super) selected_alpha: f64,
    pub(super) reveal: f64,
    pub(super) sample_edge_id: String,
    pub(super) sample_start_x: f64,
    pub(super) sample_start_y: f64,
    pub(super) sample_end_x: f64,
    pub(super) sample_end_y: f64,
    pub(super) sample_start_screen_x: f64,
    pub(super) sample_start_screen_y: f64,
    pub(super) sample_end_screen_x: f64,
    pub(super) sample_end_screen_y: f64,
    pub(super) clip_width: f64,
    pub(super) clip_height: f64,
    pub(super) shader_resource_exists: bool,
}

pub(super) static EDGE_DIAGNOSTICS: Mutex<Option<EdgeDiagnostics>> = Mutex::new(None);

// build.rs 用 Qt Shader Tools 的 qsb -d 检查实际打包的二进制；工具不可用时
// 这些常量为 None，诊断不会把“未验证”写成“已就绪”。
const EDGE_VERTEX_QSB_SHADERS: Option<&str> = option_env!("SUJIAN_EDGE_VERTEX_QSB_SHADERS");
const EDGE_FRAGMENT_QSB_SHADERS: Option<&str> = option_env!("SUJIAN_EDGE_FRAGMENT_QSB_SHADERS");
const EDGE_VERTEX_QSB_STANDARD_GLSL: Option<&str> =
    option_env!("SUJIAN_EDGE_VERTEX_QSB_STANDARD_GLSL");
const EDGE_VERTEX_QSB_BATCHABLE_GLSL: Option<&str> =
    option_env!("SUJIAN_EDGE_VERTEX_QSB_BATCHABLE_GLSL");
const EDGE_FRAGMENT_QSB_STANDARD_GLSL: Option<&str> =
    option_env!("SUJIAN_EDGE_FRAGMENT_QSB_STANDARD_GLSL");
const EDGE_VERTEX_QSB_QTQUICK_READY: Option<&str> =
    option_env!("SUJIAN_EDGE_VERTEX_QSB_QTQUICK_READY");
const EDGE_FRAGMENT_QSB_QTQUICK_READY: Option<&str> =
    option_env!("SUJIAN_EDGE_FRAGMENT_QSB_QTQUICK_READY");

fn split_metadata(value: Option<&str>, separator: char) -> Vec<&str> {
    value
        .unwrap_or_default()
        .split(separator)
        .filter(|item| !item.is_empty())
        .collect()
}

/// 诊断用渲染统计：只含计数与实际资源状态，不含星图正文。
pub fn render_statistics_json() -> String {
    let snapshot = EDGE_DIAGNOSTICS
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_default();
    let vertex_shaders = split_metadata(EDGE_VERTEX_QSB_SHADERS, ';');
    let fragment_shaders = split_metadata(EDGE_FRAGMENT_QSB_SHADERS, ';');
    let vertex_standard = split_metadata(EDGE_VERTEX_QSB_STANDARD_GLSL, ',');
    let vertex_batchable = split_metadata(EDGE_VERTEX_QSB_BATCHABLE_GLSL, ',');
    let fragment_standard = split_metadata(EDGE_FRAGMENT_QSB_STANDARD_GLSL, ',');
    let opengl_ready =
        EDGE_VERTEX_QSB_QTQUICK_READY == Some("1") && EDGE_FRAGMENT_QSB_QTQUICK_READY == Some("1");
    serde_json::json!({
        "edgeLayerGeometryUpdates": EDGE_GEOMETRY_UPDATES.load(Ordering::Relaxed),
        "edgeLayerVertexUploads": EDGE_VERTEX_UPLOADS.load(Ordering::Relaxed),
        "edgeLayerCameraUpdates": EDGE_CAMERA_UPDATES.load(Ordering::Relaxed),
        "edgeRenderCount": snapshot.edge_render_count,
        "normalVertexCount": snapshot.normal_vertex_count,
        "selectedVertexCount": snapshot.selected_vertex_count,
        "normalGeometryVertexCount": snapshot.normal_geometry_vertex_count,
        "selectedGeometryVertexCount": snapshot.selected_geometry_vertex_count,
        "normalGeometryPresent": snapshot.normal_geometry_present,
        "selectedGeometryPresent": snapshot.selected_geometry_present,
        "normalMaterialPresent": snapshot.normal_material_present,
        "selectedMaterialPresent": snapshot.selected_material_present,
        "shaderResourceExists": snapshot.shader_resource_exists,
        "shaderBuildToolValidated": !vertex_shaders.is_empty()
            && !fragment_shaders.is_empty(),
        "shaderVertexBuildShaders": vertex_shaders,
        "shaderFragmentBuildShaders": fragment_shaders,
        "shaderVertexStandardGlslVariants": vertex_standard,
        "shaderVertexBatchableGlslVariants": vertex_batchable,
        "shaderFragmentStandardGlslVariants": fragment_standard,
        "shaderQtQuickVariantsReady": opengl_ready,
        // QSGMaterialShader 没有公开 API 查询 GPU 编译/绘制结果，不能伪报。
        "shaderPipelineVerified": false,
        "viewport": [snapshot.viewport_x, snapshot.viewport_y],
        "clipRect": [0.0, 0.0, snapshot.clip_width, snapshot.clip_height],
        "strokeHalf": snapshot.stroke_half,
        "zoom": snapshot.zoom,
        "normalWidthPx": snapshot.normal_width_px,
        "selectedWidthPx": snapshot.selected_width_px,
        "cameraTranslation": [snapshot.translate_x, snapshot.translate_y],
        "normalColor": snapshot.normal_color,
        "normalAlpha": snapshot.normal_alpha,
        "selectedAlpha": snapshot.selected_alpha,
        "reveal": snapshot.reveal,
        "sampleEdge": {
            "id": snapshot.sample_edge_id,
            "start": [snapshot.sample_start_x, snapshot.sample_start_y],
            "end": [snapshot.sample_end_x, snapshot.sample_end_y],
            "startScreen": [snapshot.sample_start_screen_x, snapshot.sample_start_screen_y],
            "endScreen": [snapshot.sample_end_screen_x, snapshot.sample_end_screen_y],
        },
    })
    .to_string()
}
