//! Durable StarMap position writes and post-release routing run off the Qt thread.

use std::pin::Pin;
use std::time::Instant;

use cxx_qt::{CxxQtType, Threading};
use serde_json::Value;

use super::{graph::patch_only_moves_position, qobject};
use crate::starmap_bridge;
use crate::starmap_view::scene_cache::{SceneCache, SceneMoveOverride};

const LEGACY_PORTAL_PREFIX: &str = "legacy-portal:";

impl qobject::StarMapBackend {
    pub(super) fn has_pending_scene_moves(&self) -> bool {
        !self.rust().pending_scene_moves.borrow().is_empty()
    }

    pub(super) fn request_scene_move(
        self: Pin<&mut Self>,
        scene_key: qobject::QString,
        request_id: u32,
        starmap_id: qobject::QString,
        kind: qobject::QString,
        visual_id: qobject::QString,
        patch_json: qobject::QString,
    ) -> bool {
        let key = String::from(&scene_key);
        let starmap_id = String::from(&starmap_id);
        let kind = String::from(&kind);
        let visual_id = String::from(&visual_id);
        let patch_json = String::from(&patch_json);
        if !matches!(kind.as_str(), "node" | "embed") || !patch_only_moves_position(&patch_json) {
            return false;
        }
        let Ok(Some((data_root, projects_root, layout))) =
            self.rust().with_app(|app| app.starmap_preview_context())
        else {
            return false;
        };
        let Some(mut snapshot) = self
            .rust()
            .scene_caches
            .borrow()
            .get(&key)
            .filter(|cache| cache.is_ready())
            .map(SceneCache::routing_snapshot)
        else {
            return false;
        };
        let base_generation = snapshot.generation;
        if !self
            .rust()
            .pending_scene_moves
            .borrow_mut()
            .insert(key.clone())
        {
            return false;
        }
        let worker_key = key.clone();
        let qt = self.qt_thread();
        let started = std::thread::Builder::new()
            .name("sujian-starmap-move".into())
            .spawn(move || {
                let start = Instant::now();
                let core = crate::backend::app_backend::with_layout_core_api(
                    &data_root,
                    &projects_root,
                    &layout,
                );
                let result_json = if kind == "node" {
                    starmap_bridge::update_starmap_node(&core, &starmap_id, &visual_id, &patch_json)
                } else if let Some(portal) = visual_id.strip_prefix(LEGACY_PORTAL_PREFIX) {
                    starmap_bridge::update_starmap_node(&core, &starmap_id, portal, &patch_json)
                } else {
                    starmap_bridge::update_starmap_embed(
                        &core,
                        &starmap_id,
                        &visual_id,
                        &patch_json,
                    )
                };
                let write_ms = start.elapsed().as_millis();
                let routed = saved_position(&result_json).and_then(|(x, y)| {
                    let movement = if kind == "node" {
                        SceneMoveOverride::Node {
                            id: visual_id,
                            x,
                            y,
                        }
                    } else {
                        SceneMoveOverride::Embed {
                            id: visual_id,
                            x,
                            y,
                        }
                    };
                    snapshot.apply_saved_move(movement);
                    match serde_json::to_string(&snapshot.edge_renders(None)) {
                        Ok(edges_json) => Some((snapshot, edges_json)),
                        Err(error) => {
                            log::warn!("cannot serialize saved StarMap move routes: {error}");
                            None
                        }
                    }
                });
                log::debug!(
                    "[starmap-perf] moveWriteMs={write_ms} moveRouteMs={}",
                    start.elapsed().as_millis().saturating_sub(write_ms)
                );
                if qt
                    .queue(move |mut obj| {
                        let edges_json = routed
                            .and_then(|(mut next, json)| {
                                let mut caches = obj.rust().scene_caches.borrow_mut();
                                let current = caches.get_mut(&worker_key)?;
                                if current.generation != base_generation {
                                    return None;
                                }
                                next.generation = obj.rust().bump_scene_generation();
                                *current = next;
                                Some(json)
                            })
                            .unwrap_or_default();
                        obj.rust()
                            .pending_scene_moves
                            .borrow_mut()
                            .remove(&worker_key);
                        obj.as_mut().starmap_scene_move_finished(
                            worker_key.into(),
                            request_id,
                            result_json.into(),
                            edges_json.into(),
                        );
                    })
                    .is_err()
                {
                    log::debug!("StarMap move receipt dropped: backend already destroyed");
                }
            });
        if let Err(error) = started {
            self.rust().pending_scene_moves.borrow_mut().remove(&key);
            log::error!("cannot start StarMap move job: {error}");
            return false;
        }
        true
    }
}

fn saved_position(result_json: &str) -> Option<(f32, f32)> {
    let result: Value = serde_json::from_str(result_json).ok()?;
    if result["success"] != true {
        return None;
    }
    let position = &result["data"]["position"];
    Some((
        position["x"].as_f64()? as f32,
        position["y"].as_f64()? as f32,
    ))
}
