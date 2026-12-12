//! 星图统计与证明查询。

use super::*;

impl StatsApi {
    pub fn get_starmap_stats(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
        metas: &[crate::writing_stats::projection::StarMapStatsMeta],
    ) -> Result<crate::writing_stats::projection::StarMapStatsAgg> {
        self.ensure_migrated()?;
        let events = self
            .contribution_store
            .load_events_range(start_date, end_date)?;
        self.starmap_stats_from_history(
            start_date,
            end_date,
            project_id,
            current_texts,
            metas,
            &events,
        )
    }

    /// The projection also accepts complete history: it applies the same business-date bounds.
    pub(crate) fn starmap_stats_from_history(
        &self,
        start_date: &str,
        end_date: &str,
        project_id: Option<&str>,
        current_texts: &[CurrentTextSnapshot],
        metas: &[crate::writing_stats::projection::StarMapStatsMeta],
        events: &[ContributionEvent],
    ) -> Result<crate::writing_stats::projection::StarMapStatsAgg> {
        let segments = self.store.load_segments_range(start_date, end_date)?;
        Ok(crate::writing_stats::projection::project_starmap_stats(
            events,
            &segments,
            current_texts,
            metas,
            start_date,
            end_date,
            project_id,
        ))
    }

    pub fn replay_starmap_creation_history_json(
        &self,
        request: &crate::writing_stats::starmap_creation_history::CreationHistoryRequest,
    ) -> Result<String> {
        let generation = self.contribution_store.storage_fingerprint();
        let mut cache = self
            .starmap_creation_history
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !cache
            .as_ref()
            .is_some_and(|(cached, id, _)| *cached == generation && id == &request.starmap_id)
        {
            *cache = Some((
                generation,
                request.starmap_id.clone(),
                crate::writing_stats::starmap_creation_history::CreationHistory::open(
                    &self.contribution_store,
                    &request.starmap_id,
                )?,
            ));
        }
        let (_, _, session) = cache
            .as_mut()
            .ok_or_else(|| crate::error::Error::Other("missing creation history session".into()))?;
        Ok(serde_json::to_string(&session.frame(request)?)?)
    }

    pub fn replay_starmap_proof(
        &self,
        request: &crate::writing_stats::starmap_replay::StarMapReplayRequest,
    ) -> Result<crate::writing_stats::starmap_replay::StarMapReplayFrame> {
        // 同步直接落盘不会经过本地追加，不能用 generation 文件判断失效。
        let generation = self.contribution_store.storage_fingerprint();
        let key = format!("{}|{}", request.starmap_id, request.device_id);
        let session = {
            let mut cache = self
                .starmap_replay_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match cache.get(&key) {
                Some((cached, session)) if *cached == generation => session.clone(),
                _ => {
                    let session = std::sync::Arc::new(std::sync::Mutex::new(
                        crate::writing_stats::starmap_replay::StarMapReplaySession::open(
                            &self.contribution_store,
                            request,
                        )?,
                    ));
                    cache.insert(key, (generation, session.clone()));
                    session
                }
            }
        };
        let mut session = session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(session.frame_at(request))
    }

    pub fn export_starmap_proof(
        &self,
        starmap_id: &str,
        device_id: &str,
    ) -> Result<crate::writing_stats::starmap_replay::StarMapProofExportPackage> {
        crate::writing_stats::starmap_replay::export_starmap_proof(
            &self.contribution_store,
            starmap_id,
            device_id,
        )
    }

    pub fn list_starmap_proof_checkpoints(
        &self,
        device_id: &str,
        starmap_id: &str,
    ) -> Result<Vec<crate::writing_stats::starmap_checkpoint::StarMapProofCheckpoint>> {
        crate::writing_stats::starmap_checkpoint::load_starmap_checkpoints(
            self.contribution_store.app_data_root(),
            device_id,
            starmap_id,
        )
    }
}
