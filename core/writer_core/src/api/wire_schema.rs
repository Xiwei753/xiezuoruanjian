//! Harmony 线路契约的 JSON Schema 导出（Issue #1077）。
//!
//! Rust 的 serde DTO 是跨端 JSON 线路的唯一数据结构。本模块只在宿主机
//! `wire-schema` feature 下编译，负责：
//!
//! 1. 登记鸿蒙 ArkTS 实际消费的线路根类型及其名称、所在 DTO 文件；
//! 2. 用 Schemars 分别导出序列化契约（`out`）与反序列化契约（`in`）；
//! 3. 输出给 `tools/bridge_codegen` 生成 ArkTS interface / decoder。
//!
//! 新增字段只改 Rust DTO；新增对外类型时在这里登记一次，再运行
//! `cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .`。
//!
//! 登记项字段：
//! - `rust`：`stringify!` 得到的 Rust 类型名，也是 `$defs` 的键；
//! - `arkts`：ArkTS 具名类型（保持现有导入路径不变）；
//! - `file`：生成到哪个 `corebridge/dto/*.ets`；
//! - `direction`：`out`（Core → 平台，按序列化契约）或 `in`（平台 → Core）；
//! - `decoder`：`generated`（生成逐字段 decoder）或 `custom`（保留手写业务适配）。

use schemars::generate::SchemaSettings;
use serde_json::{json, Map, Value};

/// 一条线路类型登记。
#[derive(Debug, Clone, Copy)]
pub struct WireTypeInfo {
    pub rust: &'static str,
    pub arkts: &'static str,
    pub file: &'static str,
    pub direction: &'static str,
    pub decoder: &'static str,
}

macro_rules! wire_types {
    ($( ($ty:ty, $arkts:literal, $file:literal, $direction:literal, $decoder:literal) ),* $(,)?) => {
        /// 全部登记类型。顺序固定，生成结果可复现。
        pub const WIRE_TYPES: &[WireTypeInfo] = &[
            $( WireTypeInfo {
                rust: stringify!($ty),
                arkts: $arkts,
                file: $file,
                direction: $direction,
                decoder: $decoder,
            } ),*
        ];

        /// 导出两套契约的 `$defs` 与类型登记。
        pub fn export_json() -> Result<String, String> {
            let mut out_generator = SchemaSettings::default().for_serialize().into_generator();
            let mut in_generator = SchemaSettings::default().into_generator();
            $(
                if $direction == "out" {
                    let _ = out_generator.subschema_for::<$ty>();
                }
                let _ = in_generator.subschema_for::<$ty>();
            )*

            let mut types = Vec::with_capacity(WIRE_TYPES.len());
            for info in WIRE_TYPES {
                types.push(json!({
                    "rust": info.rust,
                    "arkts": info.arkts,
                    "file": info.file,
                    "direction": info.direction,
                    "decoder": info.decoder,
                }));
            }

            let document = json!({
                "version": 1,
                "types": types,
                "contracts": {
                    "out": { "defs": out_generator.definitions() },
                    "in": { "defs": in_generator.definitions() },
                }
            });
            serde_json::to_string_pretty(&document).map_err(|err| err.to_string())
        }

        /// 只导出某套契约的 `$defs`，供测试或诊断工具使用。
        #[allow(dead_code)]
        pub fn export_contract_defs(direction: &str) -> Result<Map<String, Value>, String> {
            if direction == "out" {
                let mut generator = SchemaSettings::default().for_serialize().into_generator();
                $( if $direction == "out" { let _ = generator.subschema_for::<$ty>(); } )*
                Ok(generator.definitions().clone())
            } else {
                let mut generator = SchemaSettings::default().into_generator();
                $(
                    if $direction == "in" || $direction == "out" {
                        let _ = generator.subschema_for::<$ty>();
                    }
                )*
                Ok(generator.definitions().clone())
            }
        }
    };
}

wire_types! {
    // ─── 标准信封 / 应用态（ResultEnvelope.ets） ───
    (crate::api::envelope::WireResultEnvelopeDto, "WireEnvelope", "ResultEnvelope.ets", "out", "custom"),
    (crate::api::envelope::ChangedEntityDto, "ChangedEntity", "ResultEnvelope.ets", "out", "generated"),
    (crate::api::types::RecentEditDto, "RecentEdit", "ResultEnvelope.ets", "out", "generated"),
    (crate::api::types::AppStateSummaryDto, "AppSummary", "ResultEnvelope.ets", "out", "generated"),
    (crate::api::types::ChapterLocationDto, "ChapterLocation", "ResultEnvelope.ets", "out", "generated"),
    (crate::api::types::VolumeLocationDto, "VolumeLocation", "ResultEnvelope.ets", "out", "generated"),

    // ─── 作品 / 卷 / 章节 / 统计（ProjectDtos.ets） ───
    (crate::api::types::ProjectDto, "Project", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ProjectSummaryDto, "ProjectSummary", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ProjectStatsDto, "ProjectStats", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ProjectWritingLifetimeStatsDto, "ProjectWritingLifetimeStats", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::VolumeDto, "Volume", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ChapterMetaDto, "ChapterMeta", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ChapterVersionDto, "ChapterVersion", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ChapterContentDto, "ChapterContent", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ChapterSaveReceiptDto, "ChapterSaveReceipt", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::ProjectWorkspaceSnapshotDto, "ProjectTree", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::VolumeWithChaptersDto, "VolumeTree", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::DateRangeDto, "DateRange", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsSummaryDto, "WritingStats", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::SpeedCurvePointDto, "SpeedCurvePoint", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::SpeedCurveSummaryDto, "SpeedCurve", "ProjectDtos.ets", "out", "generated"),
    (crate::api::types::WritingSessionPaceDto, "WritingSessionPace", "ProjectDtos.ets", "out", "generated"),
    (crate::api::chapter_api::MoveChapterOutcome, "MoveChapterOutcome", "ProjectDtos.ets", "out", "generated"),

    // ─── 统计 Explorer（StatsDtos.ets） ───
    (crate::api::types::WritingStatsLifetimeDto, "WritingStatsLifetime", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsPeriodCardDto, "WritingStatsPeriodCard", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsRecordDto, "WritingStatsRecord", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsRecordsDto, "WritingStatsRecords", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsTrendPointDto, "WritingStatsTrendPoint", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsTrendDto, "WritingStatsTrend", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsSelectedPeriodDto, "WritingStatsSelectedPeriod", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionCountsDto, "ContributionCounts", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionActorStatsDto, "ContributionActorStats", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionObjectTypeStatsDto, "ContributionObjectTypeStats", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionDayStatsDto, "ContributionDayStats", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionDeviceStatsDto, "ContributionDeviceStats", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::ContributionStatsDto, "ContributionStats", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsExplorerDto, "WritingStatsExplorer", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::StarMapStatsRecordDto, "StarMapStatsRecord", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::StarMapStatsSummaryDto, "StarMapStatsSummary", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsHeatmapDayDto, "WritingStatsHeatmapDay", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingStatsHeatmapDto, "WritingStatsHeatmap", "StatsDtos.ets", "out", "generated"),
    (crate::api::types::WritingActivitySegmentInputDto, "WritingActivitySegmentInput", "StatsDtos.ets", "in", "none"),

    // ─── 星图（StarMapDtos.ets） ───
    (crate::api::types::StarMapNodeContentDto, "StarMapNodeContent", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapAnchorTargetDto, "StarMapAnchorTarget", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapAnchorDto, "StarMapAnchor", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapPathSegmentDto, "StarMapPathSegment", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapResolvedPathDto, "StarMapResolvedPath", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapTargetDetailDto, "StarMapTargetDetail", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapTargetPathDto, "StarMapTargetPath", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapPointDto, "StarMapPoint", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapNodeStyleDto, "StarMapNodeStyle", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapPortalDto, "StarMapPortal", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapProvenanceDto, "StarMapProvenance", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapNodeDto, "StarMapNode", "StarMapDtos.ets", "out", "custom"),
    (crate::api::types::StarMapEdgeDto, "StarMapEdge", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapEmbedDto, "StarMapEmbed", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapLinkDto, "StarMapLink", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapGraphDto, "StarMapGraph", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapMetaDto, "StarMapMeta", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::CreateStarMapChildEmbedResultDto, "CreateStarmapChildEmbedResult", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::CrossLayerConnectionPlanDto, "StarMapCrossLayerConnectionPlan", "StarMapDtos.ets", "out", "generated"),
    (crate::starmap::edge_routing::Point, "StarMapEdgeRoutingPoint", "StarMapDtos.ets", "out", "generated"),
    (crate::starmap::edge_routing::Shape, "StarMapEdgeRoutingShape", "StarMapDtos.ets", "in", "none"),
    (crate::starmap::edge_routing::Anchor, "StarMapEdgeRoutingAnchor", "StarMapDtos.ets", "in", "none"),
    (crate::starmap::edge_routing::Edge, "StarMapEdgeRoutingEdge", "StarMapDtos.ets", "in", "none"),
    (crate::starmap::edge_routing::RouteInput, "StarMapEdgeRoutingInput", "StarMapDtos.ets", "in", "none"),
    (crate::starmap::edge_routing::Route, "StarMapEdgeRoute", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapEdgePatchDto, "StarMapEdgePatch", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapEdgePatchInputDto, "StarMapEdgePatchInput", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapEmbedPatchDto, "StarMapEmbedPatch", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapEmbedPatchInputDto, "StarMapEmbedPatchInput", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapLinkPatchDto, "StarMapLinkPatch", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapLinkPatchInputDto, "StarMapLinkPatchInput", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapNodePatchInputDto, "StarMapNodePatchInput", "StarMapDtos.ets", "in", "none"),
    (crate::api::types::StarMapNodeKindDto, "NodeType", "StarMapDtos.ets", "out", "none"),
    (crate::api::types::StarMapAnchorRoleDto, "AnchorRole", "StarMapDtos.ets", "out", "none"),
    (crate::api::types::StarMapSourceKindDto, "SourceKind", "StarMapDtos.ets", "out", "none"),
    (crate::api::types::StarMapReviewStatusDto, "ReviewStatus", "StarMapDtos.ets", "out", "none"),
    (crate::api::types::StarMapEdgeKindDto, "EdgeKind", "StarMapDtos.ets", "out", "none"),
    (crate::starmap::types::StarMapAssetRef, "StarMapAssetRef", "StarMapDtos.ets", "out", "generated"),
    (crate::starmap::types::StarMapAssetScope, "StarMapAssetScope", "StarMapDtos.ets", "out", "custom"),
    (crate::starmap::types::StarMapLibraryEntry, "StarMapLibraryEntry", "StarMapDtos.ets", "out", "generated"),
    (crate::starmap::types::StarMapLibraryFolder, "StarMapLibraryFolder", "StarMapDtos.ets", "out", "generated"),
    (crate::starmap::types::StarMapAssetReference, "StarMapAssetReference", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapLibraryEntryViewDto, "StarMapLibraryEntryView", "StarMapDtos.ets", "out", "generated"),
    (crate::api::types::StarMapLibraryViewDto, "StarMapLibraryView", "StarMapDtos.ets", "out", "generated"),
    (crate::writing_stats::starmap_proof::StarMapProofTrajectorySample, "StarMapNodeTrajectorySample", "StarMapDtos.ets", "out", "generated"),

    // ─── 同步（SyncDtos.ets） ───
    (crate::api::types::ProviderConfigDto, "ProviderConfig", "SyncDtos.ets", "out", "custom"),
    (crate::sync::cancellation_token::SyncPhaseProgressDto, "SyncPhaseProgress", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncConfigDto, "SyncConfig", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::ProviderSecretsDto, "ProviderSecrets", "SyncDtos.ets", "out", "custom"),
    (crate::api::types::SyncSecretsDto, "SyncSecrets", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncStateDto, "SyncState", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncConflictDto, "SyncConflict", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncConflictPreviewDto, "SyncConflictPreview", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncDiagnosticsResultDto, "SyncDiagnosticsResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::AllSyncConflictEntryDto, "AllSyncConflictEntry", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncPlanDto, "SyncPlan", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncResultDto, "SyncResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::TargetSyncResultDto, "FullSyncTargetResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::TargetSyncPlanDto, "FullSyncTargetPlan", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncResultDto, "FullSyncResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncDryRunResultDto, "FullSyncDryRunResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncDiagnosticsResultDto, "FullSyncDiagnosticsResult", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncStateDto, "FullSyncState", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncReportDto, "FullSyncReport", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::FullSyncReportFailureDto, "FullSyncReportFailure", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncCapabilityDto, "SyncCapability", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncOperationCountsDto, "SyncOperationCounts", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncCurrentTargetDto, "SyncCurrentTarget", "SyncDtos.ets", "out", "generated"),
    (crate::api::types::SyncOperationStateDto, "SyncOperationState", "SyncDtos.ets", "out", "generated"),

    // ─── 设置 / 主题（SettingsDtos.ets） ───
    (crate::api::types::LocalSettingsDto, "LocalSettings", "SettingsDtos.ets", "out", "generated"),
    (crate::api::types::SyncableSettingsDto, "SyncableSettings", "SettingsDtos.ets", "out", "generated"),
    (crate::api::types::ThemeColorSchemeDto, "ThemeColorSchemeDto", "SettingsDtos.ets", "out", "generated"),
    (crate::api::types::BuiltinThemeDto, "BuiltinThemeDto", "SettingsDtos.ets", "out", "generated"),
    (crate::api::types::DeviceInfoDto, "DeviceInfo", "SettingsDtos.ets", "out", "generated"),

    // ─── 搜索（SearchDtos.ets） ───
    (crate::search::SearchScope, "SearchScope", "SearchDtos.ets", "out", "none"),
    (crate::search::SearchField, "SearchField", "SearchDtos.ets", "out", "none"),
    (crate::search::SearchOriginScreen, "SearchOriginScreen", "SearchDtos.ets", "out", "none"),
    (crate::search::SearchContext, "SearchContext", "SearchDtos.ets", "in", "none"),
    (crate::search::SearchTarget, "SearchTarget", "SearchDtos.ets", "out", "generated"),
    (crate::search::SearchResult, "SearchResult", "SearchDtos.ets", "out", "generated"),
    (crate::search::SearchResultPage, "SearchResultPage", "SearchDtos.ets", "out", "generated"),

    // ─── 标注（AnnotationDtos.ets） ───
    (crate::api::types::AnnotationObjectKindDto, "AnnotationObjectKind", "AnnotationDtos.ets", "out", "none"),
    (crate::api::types::AnnotationObjectRefDto, "AnnotationObjectRefDto", "AnnotationDtos.ets", "out", "manual"),
    (crate::api::types::AnnotationTargetDto, "AnnotationTargetDto", "AnnotationDtos.ets", "out", "custom"),
    (crate::api::types::AnnotationTagDto, "AnnotationTagDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationTagBindingDto, "AnnotationTagBindingDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationTextAnchorDto, "AnnotationTextAnchorDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationNamedEntryDto, "AnnotationNamedEntryDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationLinkOriginDto, "AnnotationLinkOrigin", "AnnotationDtos.ets", "out", "none"),
    (crate::api::types::AnnotationObjectLinkDto, "AnnotationObjectLinkDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationLinkResolutionStateDto, "AnnotationLinkResolutionState", "AnnotationDtos.ets", "out", "none"),
    (crate::api::types::AnnotationLinkResolutionDto, "AnnotationLinkResolutionDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationAutoMatchDto, "AnnotationAutoMatchDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::ChapterAnnotationsDto, "ChapterAnnotationsDto", "AnnotationDtos.ets", "out", "generated"),
    (crate::api::types::AnnotationEditDto, "AnnotationEditDto", "AnnotationDtos.ets", "out", "generated"),

    // ─── 编辑器（EditorDtos.ets） ───
    (crate::api::types::EditorTransactionCauseDto, "EditorTransactionCause", "EditorDtos.ets", "out", "none"),
    (crate::api::types::EditorChangeKindDto, "EditorChangeKind", "EditorDtos.ets", "out", "none"),
    (crate::api::types::EditorChangeDto, "EditorChange", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::EditorChangeStatsInputDto, "EditorChangeStatsInput", "EditorDtos.ets", "in", "none"),
    (crate::api::types::EditorEditOutcomeDto, "EditorEditOutcome", "EditorDtos.ets", "out", "none"),
    (crate::api::types::EditorOperationKindDto, "EditorOperationKind", "EditorDtos.ets", "out", "none"),
    (crate::api::types::OffsetMapKindDto, "OffsetMapKind", "EditorDtos.ets", "out", "none"),
    (crate::api::types::OffsetMapEntryDto, "OffsetMapEntry", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::OffsetMapDto, "OffsetMap", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::DisplayPatchDto, "DisplayPatch", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::CompositionSessionDto, "CompositionSession", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::EditorCompositionStateDto, "EditorCompositionState", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::EditorContentDeltaDto, "EditorContentDelta", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::EditorEditResultDto, "EditorEditResult", "EditorDtos.ets", "out", "generated"),
    (crate::api::types::EditorSessionSnapshotDto, "EditorSessionSnapshot", "EditorDtos.ets", "out", "generated"),

    // ─── 编辑冲突材料（EditorConflictDtos.ets） ───
    (crate::api::types::EditorConflictMaterialRequestDto, "EditorConflictMaterialWireRequest", "EditorConflictDtos.ets", "in", "none"),
    (crate::api::types::EditorConflictMaterialReceiptDto, "EditorConflictMaterialReceipt", "EditorConflictDtos.ets", "out", "generated"),
}
