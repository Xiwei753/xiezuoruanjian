//! 写作统计 API 门面。
//!
//! 本模块按职责拆成三个子模块，方法仍挂在 `WriterCoreApi` 上，公开路径不变：
//! - [`editor_facts`]：编辑事务上报、写作证明事实与回放；
//! - [`stats_query`]：今日/区间汇总、速度、面板、Explorer 与热度日历；
//! - [`contribution_starmap`]：贡献来源与星图统计及其 DTO 转换。

use super::*;

mod contribution_starmap;
mod editor_facts;
mod stats_query;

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
            let time = time + i64::try_from(i).unwrap_or(i64::MAX);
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
