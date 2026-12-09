use super::*;

#[cfg(test)]
mod replay_absence_tests {
    use super::WriterCoreApi;

    #[test]
    fn imported_chapter_replays_matching_original_typing_instead_of_download_chunk() {
        assert_imported_chapter_timeline("abcd", "missing-original", "");
    }

    #[test]
    fn chapter_replay_keeps_sync_return_to_an_earlier_version() {
        assert_imported_chapter_timeline("ab", "return-to-original", "phone-typing");
    }

    fn assert_imported_chapter_timeline(final_text: &str, final_event: &str, parent: &str) {
        use crate::editor::{
            transaction::{EditorChange, EditorCursor, EditorSelection},
            EditorTransactionCause, Utf8ByteOffset,
        };
        use crate::writing_stats::{proof, EventSource, Platform, WritingInputEvent};
        use serde_json::{json, Value};

        let sender = tempfile::tempdir().unwrap();
        let receiver = tempfile::tempdir().unwrap();
        let desktop = WriterCoreApi::new(sender.path(), sender.path().join("projects"));
        let mobile = WriterCoreApi::new(receiver.path(), receiver.path().join("projects"));
        let origin = crate::settings::ensure_device_info(sender.path(), "desktop", "desktop", None)
            .unwrap()
            .device_id;
        let current =
            crate::settings::ensure_device_info(receiver.path(), "phone", "harmony", None)
                .unwrap()
                .device_id;
        let time = chrono::Utc::now().timestamp_millis() - 10_000;
        let selection = |offset| {
            let cursor = EditorCursor::from_offset(Utf8ByteOffset::unchecked(offset));
            EditorSelection {
                anchor: cursor,
                head: cursor,
            }
        };
        for (i, (before, after, inserted)) in
            [("", "a", "a"), ("a", "ab", "b")].into_iter().enumerate()
        {
            let time = time + i as i64;
            let mut event = WritingInputEvent::with_identity(
                format!("typing-{i}"),
                time,
                &origin,
                Platform::Desktop,
                "desktop",
                "project",
                "volume",
                "chapter",
                EventSource::HumanTyped,
                1,
                0,
                0,
                0,
                0,
                "fixture",
            );
            event.proof = Some(proof::ProofEditPayload {
                format_version: proof::PROOF_FORMAT_VERSION,
                seq: 0,
                session_id: "typing-session".into(),
                baseline_id: String::new(),
                starts_new_chain: false,
                base_revision: i as u64,
                new_revision: i as u64 + 1,
                cause: EditorTransactionCause::Typing,
                changes: vec![EditorChange::Insert {
                    index: Utf8ByteOffset::unchecked(before.len()),
                    text: inserted.into(),
                }],
                old_selection: selection(before.len()),
                new_selection: selection(after.len()),
                before_content_hash: String::new(),
                after_content_hash: String::new(),
                before_text_sha256: proof::content_digest_of_text(before),
                after_text_sha256: proof::content_digest_of_text(after),
                prev_event_hash: String::new(),
                event_hash: String::new(),
                sync_source_device_id: String::new(),
                parent_event_id: String::new(),
            });
            assert!(desktop
                .core_write()
                .get_stats_api()
                .record_proof_event(event, Some(before))
                .unwrap());
        }

        let transfer_partition = |device: &str, from: &std::path::Path, to: &std::path::Path| {
            let folder = std::path::Path::new("stats/events").join(device);
            let original = from.join(&folder);
            let shared = to.join(&folder);
            for entry in walkdir::WalkDir::new(&original) {
                let entry = entry.unwrap();
                let destination = shared.join(entry.path().strip_prefix(&original).unwrap());
                if entry.file_type().is_dir() {
                    std::fs::create_dir_all(destination).unwrap();
                } else {
                    std::fs::copy(entry.path(), destination).unwrap();
                }
            }
        };
        transfer_partition(&origin, sender.path(), receiver.path());
        assert!(mobile
            .core_write()
            .record_sync_content_change_at(
                "project",
                "volume",
                "chapter",
                Some(""),
                Some("ab"),
                "initial-download",
                &origin,
                "",
                time + 2,
            )
            .unwrap());
        let frame = |device: &str, index: usize| -> Value {
            let request = json!({"chapterId":"chapter","deviceId":device,"targetIndex":index});
            serde_json::from_str(
                &mobile
                    .replay_chapter_proof_json(&request.to_string())
                    .unwrap(),
            )
            .unwrap()
        };
        let first = frame("", 1);
        assert_eq!(first["deviceId"].as_str(), Some(origin.as_str()));
        assert_eq!(first["totalEvents"], 2);
        assert_eq!(first["eventId"], "typing-0");
        assert_eq!(first["text"], "a");
        assert_eq!(first["valid"], true);
        assert_eq!(frame("", 2)["text"], "ab");
        assert_eq!(frame(&current, 1)["eventId"], "initial-download");
        assert_eq!(frame(&current, 1)["text"], "ab");

        let mut phone_edit = desktop
            .core_write()
            .get_stats_api()
            .store()
            .load_all_events()
            .unwrap()
            .into_iter()
            .find(|event| event.event_id == "typing-1")
            .unwrap();
        phone_edit.event_id = "phone-typing".into();
        phone_edit.device_id = current.clone();
        phone_edit.platform = Platform::Harmony;
        phone_edit.device_class = "phone".into();
        phone_edit.timestamp_ms = time + 3;
        let proof = phone_edit.proof.as_mut().unwrap();
        proof.seq = 0;
        proof.session_id = "phone-session".into();
        proof.baseline_id.clear();
        proof.starts_new_chain = false;
        proof.before_content_hash.clear();
        proof.after_content_hash.clear();
        proof.prev_event_hash.clear();
        proof.event_hash.clear();
        proof.base_revision = 2;
        proof.new_revision = 3;
        proof.before_text_sha256 = proof::content_digest_of_text("ab");
        proof.after_text_sha256 = proof::content_digest_of_text("abc");
        proof.old_selection = selection(2);
        proof.new_selection = selection(3);
        proof.changes = vec![EditorChange::Insert {
            index: Utf8ByteOffset::unchecked(2),
            text: "c".into(),
        }];
        assert!(mobile
            .core_write()
            .get_stats_api()
            .record_proof_event(phone_edit, Some("ab"))
            .unwrap());
        let step = frame("", 3);
        assert_eq!(step["totalEvents"], 3);
        assert_eq!(step["eventId"], "phone-typing");
        assert_eq!(step["eventDeviceId"].as_str(), Some(current.as_str()));
        assert_eq!(step["text"], "abc");
        assert_eq!(step["timelineDiscontinuity"], false);
        assert_eq!(
            frame("", 1)["eventDeviceId"].as_str(),
            Some(origin.as_str())
        );

        assert!(mobile
            .core_write()
            .record_sync_content_change_at(
                "project",
                "volume",
                "chapter",
                Some("abc"),
                Some(final_text),
                final_event,
                &origin,
                parent,
                time + 4,
            )
            .unwrap());
        assert_eq!(frame(&current, 3)["eventId"], final_event);
        let latest = frame("", 4);
        assert_eq!(latest["totalEvents"], 4);
        assert_eq!(latest["deviceId"].as_str(), Some(current.as_str()));
        assert_eq!(latest["eventId"], final_event);
        assert_eq!(latest["text"], final_text);
        assert_eq!(
            latest["source"],
            serde_json::to_value(EventSource::SyncRemote).unwrap()
        );
        assert_eq!(latest["historyComplete"], false);
        let opened: Value = serde_json::from_str(
            &mobile
                .replay_chapter_proof_json(r#"{"chapterId":"chapter"}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(opened, latest);

        transfer_partition(&current, receiver.path(), sender.path());
        for index in 0..=4 {
            let request = json!({"chapterId":"chapter","targetIndex":index});
            let from_desktop: Value = serde_json::from_str(
                &desktop
                    .replay_chapter_proof_json(&request.to_string())
                    .unwrap(),
            )
            .unwrap();
            let from_phone = frame("", index);
            for key in [
                "eventId",
                "eventDeviceId",
                "text",
                "position",
                "totalEvents",
            ] {
                assert_eq!(
                    from_desktop[key], from_phone[key],
                    "different view of {key} at {index}"
                );
            }
        }
    }

    #[test]
    fn replay_gap_seek_keeps_real_event_facts_and_index_precedence() {
        use crate::writing_stats::EventSource;
        use serde_json::{json, Value};

        let dir = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let first_time = 1_746_462_600_000_i64;
        let write = |before, after, event, time| {
            api.core_write()
                .record_sync_content_change_at(
                    "project",
                    "volume",
                    "gap-chapter",
                    Some(before),
                    Some(after),
                    event,
                    "remote-source",
                    "",
                    time,
                )
                .unwrap()
        };
        assert!(write(
            "Imported text",
            "Before the gap",
            "before-gap",
            first_time
        ));
        let device = crate::settings::load_device_info(dir.path())
            .unwrap()
            .device_id;
        let gap = {
            let core = api.core_write();
            let stats = core.get_stats_api();
            stats
                .seal_proof_continuity_gap(
                    "project",
                    "volume",
                    "gap-chapter",
                    "missing-txn",
                    "unrecoverable-event",
                    &["source".into(), "occurred_at_ms".into()],
                    "files_committed",
                    "New baseline",
                )
                .unwrap();
            stats
                .load_proof_continuity_gaps(&device, "gap-chapter")
                .unwrap()
                .remove(0)
        };
        let chapter_frame = |mut seek: Value| -> Value {
            seek["chapterId"] = json!("gap-chapter");
            serde_json::from_str(&api.replay_chapter_proof_json(&seek.to_string()).unwrap())
                .unwrap()
        };
        let latest = chapter_frame(json!({}));
        assert_eq!(latest["text"], "New baseline");
        assert_eq!(latest["eventId"], "");
        assert_eq!(latest["historyComplete"], false);
        assert_eq!(latest["position"], 1);
        assert_eq!(latest["totalEvents"], 1);
        assert_eq!(latest["timestampMs"], gap.recovered_at_ms);
        let old_edit = chapter_frame(json!({"targetIndex": 1}));
        assert_eq!(old_edit["text"], "Before the gap");
        assert_eq!(old_edit["eventId"], "before-gap");

        // An older event from a second device must not hide the recovered tail.
        // A later edit from that device must still be the final event.
        let other = tempfile::tempdir().unwrap();
        let other_api = WriterCoreApi::new(other.path(), other.path().join("projects"));
        let write_other = |before, after, event, time| {
            assert!(other_api
                .core_write()
                .record_sync_content_change_at(
                    "project",
                    "volume",
                    "gap-chapter",
                    Some(before),
                    Some(after),
                    event,
                    "another-source",
                    "",
                    time,
                )
                .unwrap());
        };
        write_other("", "An earlier copy", "earlier-other", first_time - 1_000);
        let other_id = crate::settings::load_device_info(other.path())
            .unwrap()
            .device_id;
        let partition = std::path::Path::new("stats/events").join(&other_id);
        let publish_other = || {
            let source = other.path().join(&partition);
            for entry in walkdir::WalkDir::new(&source) {
                let entry = entry.unwrap();
                let dest = dir
                    .path()
                    .join(&partition)
                    .join(entry.path().strip_prefix(&source).unwrap());
                if entry.file_type().is_dir() {
                    std::fs::create_dir_all(dest).unwrap();
                } else {
                    std::fs::copy(entry.path(), dest).unwrap();
                }
            }
            let reader = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
            let json = reader
                .replay_chapter_proof_json(r#"{"chapterId":"gap-chapter"}"#)
                .unwrap();
            serde_json::from_str::<Value>(&json).unwrap()
        };
        assert_ne!(other_id, device);
        let with_earlier = publish_other();
        assert_eq!(with_earlier["text"], "New baseline");
        assert_eq!(with_earlier["eventId"], "");
        assert_eq!(with_earlier["totalEvents"], 2);
        write_other(
            "An earlier copy",
            "Later device edit",
            "later-other",
            gap.recovered_at_ms + 500,
        );
        let with_later = publish_other();
        assert_eq!(with_later["text"], "Later device edit");
        assert_eq!(with_later["eventId"], "later-other");

        let after_time = gap.recovered_at_ms + 1_000;
        assert!(write(
            "New baseline",
            "After the gap",
            "after-gap",
            after_time
        ));

        let frame = |mut seek: Value| -> Value {
            seek["deviceId"] = json!(device);
            seek["chapterId"] = json!("gap-chapter");
            serde_json::from_str(&api.replay_chapter_proof_json(&seek.to_string()).unwrap())
                .unwrap()
        };
        let none = serde_json::to_value(EventSource::Unknown).unwrap();
        let synced = serde_json::to_value(EventSource::SyncRemote).unwrap();
        let imported = frame(json!({"targetIndex":0}));
        assert_eq!(imported["text"], "Imported text");
        assert_eq!(imported["eventId"], "");
        assert_eq!(imported["source"], none);
        let before = frame(json!({"targetIndex":1}));
        assert_eq!(before["text"], "Before the gap");
        assert_eq!(before["eventId"], "before-gap");
        assert_eq!(before["source"], synced);
        assert_eq!(before["timestampMs"], first_time);
        assert_eq!(before["historyComplete"], false);
        assert_eq!(before["valid"], true);

        let sealed = frame(json!({"targetSeq":gap.baseline_seq}));
        assert_eq!(sealed["text"], "New baseline");
        assert_eq!(sealed["eventId"], "");
        assert_eq!(sealed["source"], none);
        assert_eq!(sealed["timestampMs"], gap.recovered_at_ms);
        assert_eq!(sealed["selectionAnchor"], 0);
        assert_eq!(sealed["historyComplete"], false);
        assert_eq!(sealed["position"], 1);
        assert_eq!(
            sealed["continuityGaps"][0]["recovered_at_ms"],
            gap.recovered_at_ms
        );
        let sealed_time = frame(json!({"targetTimeMs":gap.recovered_at_ms}));
        assert_eq!(sealed_time, sealed);

        let after = frame(json!({"targetIndex":2}));
        assert_eq!(after["text"], "After the gap");
        assert_eq!(after["eventId"], "after-gap");
        assert_eq!(after["source"], synced);
        assert_eq!(after["timestampMs"], after_time);
        assert_eq!(after["historyComplete"], false);
        assert_eq!(after["valid"], true);
        assert_eq!(frame(json!({"targetTimeMs":after_time})), after);

        let indexed = frame(json!({"targetIndex":1,"targetSeq":gap.baseline_seq}));
        assert_eq!(indexed, before, "index selector must not cross a later gap");
    }

    #[test]
    fn chapter_checkpoint_seek_preserves_recorded_source_after_device_rename() {
        use crate::editor::{
            transaction::{EditorChange, EditorCursor, EditorSelection},
            EditorTransactionCause, Utf8ByteOffset,
        };
        use crate::writing_stats::{checkpoint, proof, EventSource, Platform, WritingInputEvent};
        use serde_json::{json, Value};

        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(a.path(), a.path().join("projects"));
        let other = WriterCoreApi::new(b.path(), b.path().join("projects"));
        let at_a = 1_746_462_600_000_i64;
        let at_b = at_a + 25_000;
        let device_a = crate::settings::ensure_device_info(a.path(), "", "", None)
            .unwrap()
            .device_id;
        let mut typed = WritingInputEvent::with_identity(
            "event-a".into(),
            at_a,
            &device_a,
            Platform::Desktop,
            "desktop",
            "project",
            "volume",
            "chapter",
            EventSource::HumanTyped,
            12,
            0,
            0,
            0,
            0,
            "test",
        );
        let selection = |anchor, head| EditorSelection {
            anchor: EditorCursor::from_offset(Utf8ByteOffset::unchecked(anchor)),
            head: EditorCursor::from_offset(Utf8ByteOffset::unchecked(head)),
        };
        typed.proof = Some(proof::ProofEditPayload {
            format_version: proof::PROOF_FORMAT_VERSION,
            seq: 0,
            session_id: "typed".into(),
            baseline_id: String::new(),
            starts_new_chain: false,
            base_revision: 0,
            new_revision: 1,
            cause: EditorTransactionCause::Typing,
            changes: vec![EditorChange::Insert {
                index: Utf8ByteOffset::unchecked(0),
                text: "Saved text A".into(),
            }],
            old_selection: selection(0, 0),
            new_selection: selection(3, 9),
            before_content_hash: String::new(),
            after_content_hash: String::new(),
            before_text_sha256: proof::content_digest_of_text(""),
            after_text_sha256: proof::content_digest_of_text("Saved text A"),
            prev_event_hash: String::new(),
            event_hash: String::new(),
            sync_source_device_id: String::new(),
            parent_event_id: String::new(),
        });
        assert!(api
            .core_write()
            .get_stats_api()
            .record_proof_event(typed, Some(""))
            .unwrap());
        assert!(other
            .core_write()
            .record_sync_content_change_at(
                "project",
                "volume",
                "chapter",
                Some(""),
                Some("Saved text B"),
                "event-b",
                "remote-author",
                "",
                at_b,
            )
            .unwrap());
        let device_b = crate::settings::load_device_info(b.path())
            .unwrap()
            .device_id;
        assert_ne!(device_a, device_b);
        let partition = std::path::Path::new("stats/events").join(&device_b);
        let source = b.path().join(&partition);
        for entry in walkdir::WalkDir::new(&source) {
            let entry = entry.unwrap();
            let destination = a
                .path()
                .join(&partition)
                .join(entry.path().strip_prefix(&source).unwrap());
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(destination).unwrap();
            } else {
                std::fs::copy(entry.path(), destination).unwrap();
            }
        }

        let frame = |reader: &WriterCoreApi, chapter, device: &str, index| -> Value {
            let request = json!({"chapterId":chapter,"deviceId":device,"targetIndex":index});
            serde_json::from_str(
                &reader
                    .replay_chapter_proof_json(&request.to_string())
                    .unwrap(),
            )
            .unwrap()
        };
        let plain_a = frame(&api, "chapter", &device_a, 1);
        let plain_b = frame(&api, "chapter", &device_b, 1);
        for (plain, device, time, id) in [
            (&plain_a, &device_a, at_a, "event-a"),
            (&plain_b, &device_b, at_b, "event-b"),
        ] {
            assert_eq!(plain["deviceId"].as_str(), Some(device.as_str()));
            assert_eq!(plain["timestampMs"], time);
            assert_eq!(plain["eventId"], id);
            assert_eq!(plain["valid"], true);
            assert!(plain.get("deviceAliases").is_none());
        }
        assert_eq!(plain_a["eventDeviceId"].as_str(), Some(device_a.as_str()));
        assert_eq!(plain_b["eventDeviceId"], "remote-author");
        api.register_proof_device_system_name("c204").unwrap();
        api.set_proof_device_alias("remote-author", "Pocket 2")
            .unwrap();
        let named_remote = frame(&api, "chapter", &device_b, 1);
        assert_eq!(named_remote["deviceAliases"]["remote-author"], "Pocket 2");
        assert_eq!(named_remote["deviceAliases"][&device_a], "c204");
        api.set_proof_device_alias("remote-author", "").unwrap();
        assert_eq!(plain_a["selectionAnchor"], 3);
        assert_eq!(plain_a["selectionHead"], 9);

        api.set_proof_device_alias(&device_a, "Old desk name")
            .unwrap();
        api.core_write()
            .record_chapter_checkpoint("project", "volume", "chapter", "Saved text A", "save")
            .unwrap();
        // This valid legacy checkpoint has a timestamp different from its matched event.
        let b_events = other
            .core_write()
            .get_stats_api()
            .store()
            .load_all_events()
            .unwrap();
        let b_proof = b_events
            .iter()
            .find(|event| event.event_id == "event-b")
            .unwrap()
            .proof
            .as_ref()
            .unwrap();
        let b_checkpoint = checkpoint::ProofCheckpoint::new(
            "chapter",
            &device_b,
            b_proof.seq,
            "old-save",
            at_b + 90_000,
            "Saved text B",
            &b_proof.after_content_hash,
            &b_proof.event_hash,
            "save",
        );
        checkpoint::append_checkpoint(a.path(), &b_checkpoint).unwrap();
        let baseline = checkpoint::ProofCheckpoint::new(
            "baseline-only",
            &device_b,
            0,
            "baseline",
            at_b,
            "Seed",
            &proof::content_hash_of_text("Seed"),
            "",
            "baseline",
        );
        checkpoint::append_checkpoint(a.path(), &baseline).unwrap();

        let api = WriterCoreApi::new(a.path(), a.path().join("projects"));
        let old_name_frame = frame(&api, "chapter", &device_a, 1);
        assert_eq!(
            old_name_frame["deviceAliases"],
            json!({(device_a.clone()): "Old desk name"})
        );
        api.set_proof_device_alias(&device_a, "New desk name")
            .unwrap();
        for (device, plain) in [(&device_a, &plain_a), (&device_b, &plain_b)] {
            let saved = frame(&api, "chapter", device, 1);
            assert!(saved["checkpointSeq"].as_u64().unwrap() > 0);
            assert_eq!(
                saved["deviceAliases"],
                json!({(device_a.clone()): "New desk name"})
            );
            for key in [
                "deviceId",
                "eventId",
                "source",
                "timestampMs",
                "selectionAnchor",
                "selectionHead",
                "text",
            ] {
                assert_eq!(saved[key], plain[key], "checkpoint changed {key}");
            }
        }
        // 游标来回拖动后仍应落在同一个快照和原始编辑事件上。
        let at_end = frame(&api, "chapter", "", usize::MAX);
        let at_start = frame(&api, "chapter", "", 0);
        assert_eq!(at_start["position"], 0);
        assert_eq!(at_start["eventId"], "");
        for _ in 0..3 {
            assert_eq!(frame(&api, "chapter", "", 2), at_end);
            assert_eq!(frame(&api, "chapter", "", 0), at_start);
        }
        let baseline_frame = frame(&api, "baseline-only", &device_b, 0);
        assert_eq!(baseline_frame["timestampMs"], at_b);
        assert_eq!(baseline_frame["eventId"], "");
        assert!(baseline_frame.get("deviceAliases").is_none());
    }

    #[test]
    fn replay_proof_absence_is_distinct_from_an_unknown_device() {
        let dir = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let project = api.create_project("临时作品").unwrap();
        let volume = api.create_volume(&project.id, "临时卷").unwrap();
        let chapter = api
            .create_chapter(&project.id, &volume.id, "空白章")
            .unwrap();
        let request = serde_json::json!({"chapterId": chapter.id});
        let response = api.replay_chapter_proof_json(&request.to_string()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&response).unwrap(),
            serde_json::json!({"noProofRecords":true})
        );
        assert!(api
            .replay_chapter_proof_json(
                &serde_json::json!({"chapterId": chapter.id, "deviceId": "unknown-device"})
                    .to_string()
            )
            .is_err());
    }

    #[test]
    fn replay_proof_absence_does_not_hide_corrupt_checkpoints() {
        let dir = tempfile::tempdir().unwrap();
        let api = WriterCoreApi::new(dir.path(), dir.path().join("projects"));
        let path =
            crate::writing_stats::checkpoint::checkpoint_path(dir.path(), "test-device", "empty");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "not a checkpoint\n").unwrap();
        assert!(api
            .replay_chapter_proof_json(r#"{"chapterId":"empty"}"#)
            .is_err());
    }
}

impl WriterCoreApi {
    /// Explicit display aliases; read from the workspace on each request so a
    /// downloaded rename/reset is visible without reopening proof playback.
    pub fn proof_device_aliases_json(&self) -> ApiResult<String> {
        Self::json_string(&crate::settings::proof_device_aliases::load(
            &self.app_data_root,
        )?)
    }

    pub fn set_proof_device_alias(&self, device_id: &str, alias: &str) -> ApiResult<()> {
        let _lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        if let Some(path) =
            crate::settings::proof_device_aliases::set(&self.app_data_root, device_id, alias)?
        {
            let change = crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(path);
            let _ = self.record_workspace_change_set_history(&change, "set_proof_device_alias");
        }
        Ok(())
    }

    /// Refresh the local device's display name without changing its ID or custom alias.
    pub fn register_proof_device_system_name(&self, name: &str) -> ApiResult<()> {
        let _lock = crate::storage::WorkspaceWriteLock::acquire(&self.app_data_root)?;
        let info = crate::settings::load_device_info(&self.app_data_root)?;
        if let Some(path) = crate::settings::proof_device_aliases::set_system_name(
            &self.app_data_root,
            &info.device_id,
            name,
        )? {
            let change = crate::storage::workspace_git::WorkspaceChangeSet::new().add_upsert(path);
            let _ = self
                .record_workspace_change_set_history(&change, "register_proof_device_system_name");
        }
        Ok(())
    }

    /// 按编辑事务上报写作统计。平台端透传编辑事实，source 分类由 Core 决定。
    ///
    /// `eventId` / `occurredAtMs` 由平台端为事务固定并原样重发；
    /// Core 按 `event_id` 幂等去重，重发不会重复计字。
    pub fn record_editor_change_stats(
        &self,
        input: crate::api::EditorChangeStatsInputDto,
    ) -> ApiResult<()> {
        self.core_write()
            .record_editor_transaction_stats(&input)
            .map_err(WriterError::from)
    }

    /// 构造一次编辑事务的原始证明事实并返回 JSON（Issue #1062 1.2）。
    ///
    /// 与 `record_editor_change_stats` 并行：统计/证明写入仍走各自管线，
    /// 这里只把「可回放的原始事件」交给平台持久化（Qt 的编辑事实/草稿 actor）。
    /// 正式保存时平台把它作为显式批次传回，Core 不再依赖全局 pending map。
    pub fn record_editor_proof_fact(
        &self,
        input: crate::api::EditorChangeStatsInputDto,
    ) -> ApiResult<String> {
        self.core_write()
            .record_editor_proof_fact(&input)
            .map_err(WriterError::from)
    }

    /// 从未提交草稿的原始证明批次 replay 出最终正文（Issue #1062 1.1）。
    ///
    /// 恢复流程先读当前已提交正文作为基线，再用这里的结果作为要保存的
    /// 草稿正文；批次与基线/摘要不一致时返回真实错误，草稿保留不删。
    pub fn replay_editor_proof_batch(
        &self,
        chapter_id: &str,
        baseline: &str,
        proof_batch_json: &str,
    ) -> ApiResult<String> {
        self.core_write()
            .replay_editor_proof_batch(chapter_id, baseline, proof_batch_json)
            .map_err(WriterError::from)
    }

    /// 按章节回放证明事件。`request_json` 为 `ProofReplayRequest` 的 camelCase
    /// JSON；返回目标时刻正文、选区、进度与链校验结果。播放器只渲染本结果，
    /// 不在平台端推演编辑规则。自动前进可额外传 `autoAdvance: true`。
    pub fn replay_chapter_proof_json(&self, request_json: &str) -> ApiResult<String> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            #[serde(flatten)]
            proof: crate::writing_stats::replay::ProofReplayRequest,
            #[serde(default)]
            auto_advance: bool,
        }
        let request: Request = serde_json::from_str(request_json).map_err(WriterError::from)?;
        let result = self
            .core_write()
            .get_stats_api()
            .replay_chapter_proof_frame(&request.proof, request.auto_advance);
        let value = match result {
            Ok(frame) => frame,
            Err(crate::Error::ProofReplayUnavailable { .. }) => {
                return Ok(r#"{"noProofRecords":true}"#.to_owned());
            }
            Err(error) => return Err(WriterError::from(error)),
        };
        // Alias data is presentation only: never enter the replay cache or the
        // exported proof package, and never make a valid replay unreadable.
        let aliases = crate::settings::proof_device_aliases::load_selected(
            &self.app_data_root,
            std::iter::once(value.device_id.as_str())
                .chain(std::iter::once(value.event_device_id.as_str()))
                .chain(
                    value
                        .branches
                        .iter()
                        .map(|branch| branch.device_id.as_str()),
                ),
        );
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Response {
            #[serde(flatten)]
            frame: crate::writing_stats::replay::ProofReplayFrame,
            #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
            device_aliases: std::collections::BTreeMap<String, String>,
        }
        Self::json_string(&Response {
            frame: value,
            device_aliases: aliases,
        })
    }

    /// 导出章节证明包。包内包含历史正文，平台 UI 必须先明确提示用户。
    pub fn export_chapter_proof_json(
        &self,
        chapter_id: &str,
        device_id: &str,
    ) -> ApiResult<String> {
        let value = self
            .core_write()
            .export_chapter_proof(chapter_id, device_id)
            .map_err(WriterError::from)?;
        Self::json_string(&value)
    }

    /// 列出某设备/章节的完整正文检查点。
    pub fn list_proof_checkpoints_json(
        &self,
        device_id: &str,
        chapter_id: &str,
    ) -> ApiResult<String> {
        let value = self
            .core_write()
            .list_proof_checkpoints(device_id, chapter_id)
            .map_err(WriterError::from)?;
        Self::json_string(&value)
    }

    /// 上报一段平台已测量的前台写作计时切片。
    ///
    /// 平台端固定 `eventId` 并原样重发；Core 负责设备身份、本地日期切分和
    /// 幂等持久化，重发不会重复计时。
    pub fn record_writing_activity_segment(
        &self,
        input: crate::api::WritingActivitySegmentInputDto,
    ) -> ApiResult<()> {
        self.core_write()
            .record_writing_activity_segment(input)
            .map_err(WriterError::from)
    }

    /// 「今天」的写作汇总。日历日由 Core 本地时区口径决定，平台端不传日期。
    pub fn get_today_writing_stats_summary(
        &self,
    ) -> ApiResult<crate::api::types::WritingStatsSummaryDto> {
        let value = self
            .core_write()
            .get_today_writing_stats_summary()
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    /// 今日写作进度按作品汇总，与全局汇总使用同一日历口径。
    pub fn get_today_project_writing_stats_summary(
        &self,
        project_id: &str,
    ) -> ApiResult<serde_json::Value> {
        self.core_write()
            .get_stats_api()
            .get_today_stats_summary_for_project(Some(project_id))
            .map_err(Into::into)
    }

    pub fn get_today_project_writing_stats_summary_json(
        &self,
        project_id: &str,
    ) -> ApiResult<String> {
        Self::json_string(&self.get_today_project_writing_stats_summary(project_id)?)
    }

    /// 「当前写作速度」：以调用时刻为终点，回看 `window_seconds` 秒的纯输入速度。
    #[allow(clippy::cast_possible_truncation)]
    pub fn get_current_writing_speed(
        &self,
        window_seconds: u32,
    ) -> ApiResult<crate::api::types::CurrentWritingSpeedDto> {
        let speed = self
            .core_write()
            .get_current_writing_speed(window_seconds)
            .map_err(Into::<WriterError>::into)?;
        Ok(crate::api::types::CurrentWritingSpeedDto {
            window_seconds: speed.window_seconds,
            sampled_at_ms: speed.sampled_at_ms,
            chars_typed: speed.chars_typed,
            chars_per_minute: speed.chars_per_minute as f32,
        })
    }

    pub fn get_writing_session_pace_json(&self, launched_at_ms: i64) -> ApiResult<String> {
        let pace = self
            .core_write()
            .get_stats_api()
            .get_session_pace_at(launched_at_ms, chrono::Utc::now().timestamp_millis())
            .map_err(Into::<WriterError>::into)?;
        Self::json_string(&pace)
    }

    pub fn checkpoint_writing_session_pace(&self, launched_at_ms: i64) -> ApiResult<()> {
        self.core_write()
            .get_stats_api()
            .checkpoint_elapsed_pace(launched_at_ms, chrono::Utc::now().timestamp_millis())
            .map_err(Into::<WriterError>::into)
    }

    pub(crate) fn sample_and_checkpoint_writing_session_pace(
        &self,
        launched_at_ms: i64,
    ) -> ApiResult<crate::api::types::WritingSessionPaceDto> {
        self.core_write()
            .get_stats_api()
            .sample_and_checkpoint_elapsed_pace(
                launched_at_ms,
                chrono::Utc::now().timestamp_millis(),
            )
            .map_err(Into::<WriterError>::into)
    }

    pub fn calculate_word_count(&self, text: &str) -> u32 {
        self.core_write().calculate_word_count(text)
    }

    pub fn get_writing_stats_summary(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::WritingStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_summary(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_project(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::ProjectStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_project(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_chapter(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::ChapterStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_chapter(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_by_device(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> ApiResult<crate::api::types::DeviceStatsSummaryDto> {
        let value = self
            .core_write()
            .get_writing_stats_by_device(start_date, end_date)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_speed_curve(
        &self,
        start_date: &str,
        end_date: &str,
        bucket_minutes: u32,
    ) -> ApiResult<crate::api::types::SpeedCurveSummaryDto> {
        let value = self
            .core_write()
            .get_writing_speed_curve(start_date, end_date, bucket_minutes)
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    /// 单作品写作档案（#934）：开写日期、累计人工码字、单日最高纪录。
    pub fn get_project_writing_lifetime_stats(
        &self,
        project_id: &str,
    ) -> ApiResult<crate::api::types::ProjectWritingLifetimeStatsDto> {
        let stats = self
            .core_write()
            .get_project_writing_lifetime_stats(project_id)
            .map_err(Into::<WriterError>::into)?;
        Ok(crate::api::types::ProjectWritingLifetimeStatsDto {
            project_id: stats.project_id,
            created_at: stats.created_at,
            first_written_at: stats
                .first_written_at_ms
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|dt| dt.to_rfc3339()),
            current_word_count: stats.current_word_count,
            total_human_typed_chars: stats.total_human_typed_chars,
            best_writing_day: stats.best_writing_day,
            best_writing_day_chars: stats.best_writing_day_chars,
            writing_days: stats.writing_days,
            history_scope: stats.history_scope,
        })
    }

    /// 统计面板一次性快照（#935）：一次读取，今日 / 本周 / 本月 + 本周排行 + 曲线。
    pub fn get_writing_stats_dashboard(
        &self,
    ) -> ApiResult<crate::api::types::WritingStatsDashboardDto> {
        let value = self
            .core_write()
            .get_writing_stats_dashboard()
            .map_err(Into::<WriterError>::into)?;
        serde_json::from_value(value).map_err(Into::into)
    }

    pub fn get_writing_stats_dashboard_json(&self) -> ApiResult<String> {
        let value = self.get_writing_stats_dashboard()?;
        Self::json_string(&value)
    }

    /// 统计页 Explorer 一次性快照（#944）：生涯摘要 + 四张时段卡 + 选中时段详情。
    ///
    /// `preset` 取 `"last7Days"` / `"last30Days"` / `"last6Months"` /
    /// `"lifetime"` / `"custom"`；`custom_start` / `custom_end` 是可选的自选
    /// 闭区间（同给同给，`custom` 必给）。参数非法返回错误，不做静默兜底。
    pub fn get_writing_stats_explorer(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> ApiResult<crate::api::types::WritingStatsExplorerDto> {
        self.writing_stats_explorer(preset, custom_start, custom_end, false)
    }

    pub(crate) fn writing_stats_explorer(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
        elapsed_pace: bool,
    ) -> ApiResult<crate::api::types::WritingStatsExplorerDto> {
        let (mut snapshot, history) = self
            .core_read()
            .get_stats_api()
            .get_explorer_snapshot_with_history(preset, custom_start, custom_end, elapsed_pace)
            .map_err(Into::<WriterError>::into)?;
        let range = &snapshot.selected.range;
        snapshot.contributions = Some(self.contribution_stats(
            &range.start_date,
            &range.end_date,
            None,
            None,
            None,
            None,
            Some(&history),
        )?);
        snapshot.star_map =
            Some(self.starmap_stats(&range.start_date, &range.end_date, None, Some(&history))?);
        Ok(snapshot)
    }

    pub fn get_elapsed_writing_stats_explorer_json(
        &self,
        preset: &str,
        custom_start: Option<&str>,
        custom_end: Option<&str>,
    ) -> ApiResult<String> {
        let snapshot = self.writing_stats_explorer(preset, custom_start, custom_end, true)?;
        Self::json_string(&snapshot)
    }

    /// 每日码字日历（#956）：指定公历年的逐日人工输入真值。
    ///
    /// 与 Explorer 同源：本机分区与已同步设备分区按 `event_id` 去重后的
    /// 全部已到达事件。非法年份返回结构化错误，不造零数据。
    pub fn get_writing_stats_heatmap(
        &self,
        year: i32,
    ) -> ApiResult<crate::api::types::WritingStatsHeatmapDto> {
        self.core_read()
            .get_writing_stats_heatmap(year)
            .map_err(Into::<WriterError>::into)
    }

    pub fn get_writing_stats_heatmap_json(&self, year: i32) -> ApiResult<String> {
        let snapshot = self.get_writing_stats_heatmap(year)?;
        Self::json_string(&snapshot)
    }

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
    fn contribution_stats(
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

    fn starmap_stats(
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
        total_records: aggregate.records.len() as u32,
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
