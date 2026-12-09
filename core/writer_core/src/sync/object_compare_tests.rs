use super::*;

fn present(hash: &str) -> ObjectSide {
    ObjectSide::Present(hash.to_string())
}

const ABSENT: ObjectSide = ObjectSide::Absent;
const DELETED: ObjectSide = ObjectSide::Deleted;

#[test]
fn identical_content_is_noop_even_without_base() {
    assert_eq!(
        compare_object(&ABSENT, &present("a"), &present("a")),
        ObjectVerdict::NoOp
    );
    assert_eq!(
        compare_object(&present("a"), &present("a"), &present("a")),
        ObjectVerdict::NoOp
    );
}

#[test]
fn single_side_change_is_propagated_without_clock() {
    assert_eq!(
        compare_object(&present("a"), &present("b"), &present("a")),
        ObjectVerdict::PublishUpsert
    );
    assert_eq!(
        compare_object(&present("a"), &present("a"), &present("b")),
        ObjectVerdict::ApplyRemoteUpsert
    );
}

#[test]
fn both_changed_differently_is_a_real_conflict() {
    assert_eq!(
        compare_object(&present("a"), &present("b"), &present("c")),
        ObjectVerdict::Conflict(ObjectConflictSide::BothChanged)
    );
}

#[test]
fn delete_versions_participate_in_comparison() {
    // 远端停在基线、本地删除 → 传播删除。
    assert_eq!(
        compare_object(&present("a"), &DELETED, &present("a")),
        ObjectVerdict::PublishDelete
    );
    // 本地停在基线、远端删除 → 本地删除。
    assert_eq!(
        compare_object(&present("a"), &present("a"), &DELETED),
        ObjectVerdict::ApplyRemoteDelete
    );
    // 双方都删除 → 确认删除。
    assert_eq!(
        compare_object(&present("a"), &DELETED, &DELETED),
        ObjectVerdict::ConfirmDelete
    );
    // 删除已是基线：本地重新写入且远端仍删除 → 本地复活，不是冲突。
    assert_eq!(
        compare_object(&DELETED, &present("b"), &DELETED),
        ObjectVerdict::PublishUpsert
    );
    // 删除已是基线：远端重新写入且本地仍删除 → 采用远端版本。
    assert_eq!(
        compare_object(&DELETED, &DELETED, &present("b")),
        ObjectVerdict::ApplyRemoteUpsert
    );
}

#[test]
fn unknown_base_local_object_is_uploaded_not_blocked_by_remote_delete() {
    // 从未同步过的本地对象：远端没有它的版本事实，缺失/删除记录都不能
    // 把用户新写的对象挡在本地。
    assert_eq!(
        compare_object(&ABSENT, &present("a"), &DELETED),
        ObjectVerdict::PublishUpsert
    );
    // 用户保留本地后基线变成 Deleted，下一轮不再冲突，改为上传本地版本。
    assert_eq!(
        compare_object(&DELETED, &present("a"), &DELETED),
        ObjectVerdict::PublishUpsert
    );
    // 用户保留本地删除后基线是远端版本，下一轮直接传播删除。
    assert_eq!(
        compare_object(&present("a"), &DELETED, &present("a")),
        ObjectVerdict::PublishDelete
    );
}

#[test]
fn absent_side_is_unparticipated_not_delete() {
    assert_eq!(
        compare_object(&present("a"), &present("b"), &ABSENT),
        ObjectVerdict::PublishUpsert
    );
    assert_eq!(
        compare_object(&present("a"), &present("a"), &ABSENT),
        ObjectVerdict::NoOp
    );
    // 远端没有索引（Absent）而本地删除了已确认对象：没有远端事实，不传播。
    assert_eq!(
        compare_object(&present("a"), &DELETED, &ABSENT),
        ObjectVerdict::Unparticipated
    );
    // 本地对象丢失、远端仍有内容：恢复远端版本。
    assert_eq!(
        compare_object(&present("a"), &ABSENT, &present("a")),
        ObjectVerdict::ApplyRemoteUpsert
    );
}
