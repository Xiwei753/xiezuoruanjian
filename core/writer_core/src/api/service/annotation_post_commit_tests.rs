//! Fault-injection check for the already-durable body / annotation bookkeeping boundary.
use super::{PreparedAnnotationEditSave, WriterCoreApi};
use std::panic::catch_unwind;

#[test]
fn chapter_receipt_survives_annotation_bookkeeping_failure_after_disk_commit() {
    let root = tempfile::tempdir().unwrap();
    let projects = root.path().join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    let api = WriterCoreApi::new(root.path(), &projects);
    let project = api.create_project("synthetic").unwrap();
    let volume = api.create_volume(&project.id, "volume").unwrap();
    let chapter = api
        .create_chapter(&project.id, &volume.id, "chapter")
        .unwrap();
    let text = "保存后退出，重开仍在";
    let (committed, changes) = api
        .core_write()
        .save_chapter_verified_with_changes(&project.id, &volume.id, &chapter.id, text)
        .unwrap();

    let pending = PreparedAnnotationEditSave {
        baseline_id: Some("test-baseline".to_owned()),
        prepared: crate::annotations::PreparedTextAnchorChanges {
            files: vec![],
            committed_anchors: vec![],
        },
        text_revision: 1,
        chapter_text_hash: String::new(),
        pending_bindings: vec![],
        pending_links: vec![],
    };
    // 在真实正文提交完成后注入标注会话故障，不改变正文事务。
    let annotation_baselines = &api.annotation_edit_baselines;
    assert!(catch_unwind(|| {
        let _guard = annotation_baselines.lock().unwrap();
        panic!("fixture: annotation bookkeeping failed");
    })
    .is_err());
    let (receipt, _) = api.finalize_chapter_content_save(
        &project.id,
        &volume.id,
        &chapter.id,
        text,
        false,
        Some(pending),
        &changes,
        committed,
    );
    assert_eq!(receipt.content_len, u32::try_from(text.len()).unwrap());
    assert!(!receipt.transaction_id.is_empty());

    drop(api);
    let reopened = WriterCoreApi::new(root.path(), &projects);
    assert_eq!(
        reopened
            .open_chapter(&project.id, &volume.id, &chapter.id)
            .unwrap()
            .content,
        text
    );
}
