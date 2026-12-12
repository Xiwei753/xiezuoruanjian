//! 贡献来源与星图统计 API。
//!
//! 从 [`super`] 拆出：贡献来源/保留内容的查询与星图统计、星图证明回放，
//! 以及它们到 `crate::api::types` DTO 的转换函数。

use super::*;

impl WriterCoreApi {
    /// 贡献来源统计：历史操作量与当前保留内容来源一次查询返回。
    ///
    /// 统计读取先取得跨进程工作区写锁；`WorkspaceWriteLock::acquire()` 在同一
    /// 锁内完成贡献事务恢复，避免只读查询回滚另一进程正在执行的事务。恢复失败
    /// 会把 Core 错误直接传回调用方。
    #[allow(clippy::too_many_arguments)]
    pub fn get_contribution_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        actor: Option<&str>,
        object_type: Option<&str>,
        device_id: Option<&str>,
    ) -> ApiResult<crate::api::types::ContributionStatsDto> {
        self.contribution_stats(
            start_date,
            end_date,
            project_id,
            actor,
            object_type,
            device_id,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn contribution_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        actor: Option<&str>,
        object_type: Option<&str>,
        device_id: Option<&str>,
        history: Option<&[crate::writing_stats::ContributionEvent]>,
    ) -> ApiResult<crate::api::types::ContributionStatsDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let current_texts = if object_type.is_none_or(|value| value == "starmap_node") {
            self.collect_current_starmap_asset_texts(project_id)?
        } else {
            Vec::new()
        };
        let (aggregate, history_scope) = {
            let core = self.core_read();
            let stats = core.get_stats_api();
            let aggregate = match history {
                Some(events) => stats.contribution_stats_from_history(
                    start_date,
                    end_date,
                    project_id,
                    actor,
                    object_type,
                    device_id,
                    &current_texts,
                    events,
                )?,
                None => stats.get_contribution_stats(
                    start_date,
                    end_date,
                    project_id,
                    actor,
                    object_type,
                    device_id,
                    &current_texts,
                )?,
            };
            (aggregate, stats.history_scope())
        };
        Ok(contribution_stats_dto(
            &aggregate,
            start_date,
            end_date,
            project_id,
            history_scope,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_contribution_stats_json(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        actor: Option<&str>,
        object_type: Option<&str>,
        device_id: Option<&str>,
    ) -> ApiResult<String> {
        let stats = self.get_contribution_stats(
            start_date,
            end_date,
            project_id,
            actor,
            object_type,
            device_id,
        )?;
        Self::json_string(&stats)
    }

    /// 星图统计：与正文分开查询，但可进入统一全局汇总。
    pub fn get_starmap_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
    ) -> ApiResult<crate::api::types::StarMapStatsSummaryDto> {
        self.starmap_stats(start_date, end_date, project_id, None)
    }

    pub(super) fn starmap_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        history: Option<&[crate::writing_stats::ContributionEvent]>,
    ) -> ApiResult<crate::api::types::StarMapStatsSummaryDto> {
        let _workspace_write_lock =
            crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let metas: Vec<crate::writing_stats::projection::StarMapStatsMeta> = self
            .list_starmaps()?
            .into_iter()
            .map(|meta| crate::writing_stats::projection::StarMapStatsMeta {
                starmap_id: meta.starmap_id,
                project_id: meta.project_id,
                title: meta.title,
            })
            .collect();
        let current_texts = self.collect_current_starmap_texts(project_id)?;
        let (aggregate, history_scope) = {
            let core = self.core_read();
            let stats = core.get_stats_api();
            let aggregate = match history {
                Some(events) => stats.starmap_stats_from_history(
                    start_date,
                    end_date,
                    project_id,
                    &current_texts,
                    &metas,
                    events,
                )?,
                None => stats.get_starmap_stats(
                    start_date,
                    end_date,
                    project_id,
                    &current_texts,
                    &metas,
                )?,
            };
            (aggregate, stats.history_scope())
        };
        Ok(starmap_stats_dto(
            &aggregate,
            start_date,
            end_date,
            project_id,
            history_scope,
        ))
    }

    pub fn get_starmap_stats_json(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
    ) -> ApiResult<String> {
        Self::json_string(&self.get_starmap_stats(start_date, end_date, project_id)?)
    }

    pub fn replay_starmap_proof_json(&self, request_json: &str) -> ApiResult<String> {
        // The desktop creation record requests a read-only mixed timeline.
        // Calls without this explicit discriminator keep the existing proof contract.
        let value: serde_json::Value = serde_json::from_str(request_json)?;
        if value
            .get("creationHistory")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            let request = serde_json::from_value(value)?;
            return Ok(self
                .core_read()
                .get_stats_api()
                .replay_starmap_creation_history_json(&request)?);
        }
        let request: crate::writing_stats::starmap_replay::StarMapReplayRequest =
            serde_json::from_str(request_json).map_err(|error| {
                crate::api::error::WriterError::Other(format!(
                    "invalid starmap replay request: {error}"
                ))
            })?;
        let frame = self
            .core_read()
            .get_stats_api()
            .replay_starmap_proof(&request)?;
        Self::json_string(&frame)
    }

    pub fn export_starmap_proof_json(
        &self,
        starmap_id: &str,
        device_id: &str,
    ) -> ApiResult<String> {
        let package = self
            .core_read()
            .get_stats_api()
            .export_starmap_proof(starmap_id, device_id)?;
        Self::json_string(&package)
    }

    pub fn list_starmap_proof_checkpoints_json(
        &self,
        device_id: &str,
        starmap_id: &str,
    ) -> ApiResult<String> {
        let checkpoints = self
            .core_read()
            .get_stats_api()
            .list_starmap_proof_checkpoints(device_id, starmap_id)?;
        Self::json_string(&checkpoints)
    }
}

fn starmap_stats_dto(
    aggregate: &crate::writing_stats::projection::StarMapStatsAgg,
    start_date: &str,
    end_date: &str,
    project_id: Option<&str>,
    history_scope: String,
) -> crate::api::types::StarMapStatsSummaryDto {
    crate::api::types::StarMapStatsSummaryDto {
        range: crate::api::types::DateRangeDto {
            start_date: start_date.to_string(),
            end_date: end_date.to_string(),
        },
        project_id: project_id.map(str::to_string),
        total_records: u32::try_from(aggregate.records.len()).unwrap_or(u32::MAX),
        current_chars: aggregate.current_chars,
        inserted_chars: aggregate.inserted_chars,
        deleted_chars: aggregate.deleted_chars,
        modified_chars: aggregate.modified_chars,
        total_operations: aggregate.total_operations,
        human_operations: aggregate.human_operations,
        ai_operations: aggregate.ai_operations,
        active_seconds: aggregate.active_seconds,
        starmaps: aggregate
            .records
            .iter()
            .map(|record| crate::api::types::StarMapStatsRecordDto {
                starmap_id: record.starmap_id.clone(),
                project_id: record.project_id.clone(),
                title: record.title.clone(),
                current_chars: record.current_chars,
                inserted_chars: record.inserted_chars,
                deleted_chars: record.deleted_chars,
                modified_chars: record.modified_chars,
                node_operations: record.node_operations,
                edge_operations: record.edge_operations,
                embed_operations: record.embed_operations,
                link_operations: record.link_operations,
                total_operations: record.total_operations,
                human_operations: record.human_operations,
                ai_operations: record.ai_operations,
                active_seconds: record.active_seconds,
            })
            .collect(),
        history_scope,
    }
}

fn contribution_counts_dto(
    counts: &crate::writing_stats::projection::ContributionCounts,
) -> crate::api::types::ContributionCountsDto {
    crate::api::types::ContributionCountsDto {
        inserted_chars: counts.inserted_chars,
        deleted_chars: counts.deleted_chars,
        modified_chars: counts.modified_chars,
        operations: counts.operations,
        created_objects: counts.created_objects,
        updated_objects: counts.updated_objects,
        deleted_objects: counts.deleted_objects,
        linked_objects: counts.linked_objects,
        unlinked_objects: counts.unlinked_objects,
        ai_input_chars: counts.ai_input_chars,
        ai_output_chars: counts.ai_output_chars,
        ai_direction_operations: counts.ai_direction_operations,
    }
}

fn contribution_stats_dto(
    aggregate: &crate::writing_stats::projection::ContributionStatsAgg,
    start_date: &str,
    end_date: &str,
    project_id: Option<&str>,
    history_scope: String,
) -> crate::api::types::ContributionStatsDto {
    crate::api::types::ContributionStatsDto {
        range: crate::api::types::DateRangeDto {
            start_date: start_date.to_string(),
            end_date: end_date.to_string(),
        },
        project_id: project_id.map(str::to_string),
        total: contribution_counts_dto(&aggregate.total),
        actors: aggregate
            .actors
            .values()
            .map(|actor| crate::api::types::ContributionActorStatsDto {
                actor: actor.actor.clone(),
                counts: contribution_counts_dto(&actor.counts),
                retained_chars: actor.retained_chars,
            })
            .collect(),
        object_types: aggregate
            .object_types
            .values()
            .map(|object| crate::api::types::ContributionObjectTypeStatsDto {
                object_type: object.object_type.clone(),
                counts: contribution_counts_dto(&object.counts),
                retained_chars: object.retained_chars,
            })
            .collect(),
        days: aggregate
            .days
            .values()
            .map(|day| crate::api::types::ContributionDayStatsDto {
                date: day.date.clone(),
                counts: contribution_counts_dto(&day.counts),
            })
            .collect(),
        // 逐日 actor 明细与 `days` 同源；每个日期下按 actor 升序展开成数组，
        // 端侧可直接按 date 建索引，不自行把区间总量拆到某天。
        day_actors: {
            let mut day_actors = Vec::new();
            for (date, actors) in &aggregate.day_actors {
                for actor in actors.values() {
                    day_actors.push(crate::api::types::ContributionDayActorStatsDto {
                        date: date.clone(),
                        actor: actor.actor.clone(),
                        counts: contribution_counts_dto(&actor.counts),
                        entrypoints: actor
                            .entrypoints
                            .iter()
                            .map(|(entrypoint, operations)| {
                                crate::api::types::ContributionEntrypointStatsDto {
                                    entrypoint: entrypoint.clone(),
                                    operations: *operations,
                                }
                            })
                            .collect(),
                        trusted_operations: actor.trusted_operations,
                        slices: actor
                            .slices
                            .iter()
                            .map(
                                |(hour, counts)| crate::api::types::ContributionSliceStatsDto {
                                    hour: *hour,
                                    counts: contribution_counts_dto(counts),
                                },
                            )
                            .collect(),
                    });
                }
            }
            day_actors
        },
        devices: aggregate
            .devices
            .values()
            .map(|device| crate::api::types::ContributionDeviceStatsDto {
                device_id: device.device_id.clone(),
                counts: contribution_counts_dto(&device.counts),
            })
            .collect(),
        retained_total_chars: aggregate.retained_total_chars,
        history_scope,
    }
}
