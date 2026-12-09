use super::*;

fn edit(clock: &mut WritingSessionClock, mono: i64, wall: i64) -> Vec<WritingActivitySegment> {
    clock.on_first_human_edit(
        mono,
        wall,
        "project",
        "volume",
        "chapter",
        "device",
        Platform::Desktop,
        "desktop",
    )
}

fn segments(clock: &mut WritingSessionClock, mono: i64) -> Vec<WritingActivitySegment> {
    clock.on_heartbeat(mono, "device", Platform::Desktop, "desktop")
}

#[test]
fn clock_counts_thinking_and_flushes_every_interval() {
    let mut clock = WritingSessionClock::new();
    assert!(edit(&mut clock, 1_000, 1_000).is_empty());
    // 30 秒纯思考，没有输入，心跳仍然计入。
    let flushed = segments(&mut clock, 31_000);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].duration_ms, 30_000);
    assert_eq!(flushed[0].pause_reason, PAUSE_REASON_HEARTBEAT);
}

#[test]
fn clock_pause_and_resume_never_backfills() {
    let mut clock = WritingSessionClock::new();
    edit(&mut clock, 0, 10_000);
    let paused = clock.on_pause(
        10_000,
        PAUSE_REASON_BACKGROUND,
        "device",
        Platform::Desktop,
        "desktop",
    );
    assert_eq!(paused[0].duration_ms, 10_000);
    // 离开 10 分钟后回到前台：不产生时长。
    clock.on_resume();
    assert!(segments(&mut clock, 610_000).is_empty());
    // 下一次输入才开新切片。
    edit(&mut clock, 620_000, 630_000);
    let flushed = segments(&mut clock, 650_000);
    assert_eq!(flushed[0].duration_ms, 30_000);
}

#[test]
fn clock_repeated_pause_and_close_do_not_double_count() {
    let mut clock = WritingSessionClock::new();
    edit(&mut clock, 0, 10_000);
    let first = clock.on_pause(
        5_000,
        PAUSE_REASON_BACKGROUND,
        "device",
        Platform::Desktop,
        "desktop",
    );
    assert_eq!(first.len(), 1);
    assert!(clock
        .on_pause(
            6_000,
            PAUSE_REASON_BACKGROUND,
            "device",
            Platform::Desktop,
            "desktop"
        )
        .is_empty());
    assert!(clock
        .on_close(7_000, "device", Platform::Desktop, "desktop")
        .is_empty());
}

#[test]
fn clock_close_ends_session_without_backfilling_on_reopen() {
    let mut clock = WritingSessionClock::new();
    edit(&mut clock, 0, 10_000);
    let closed = clock.on_close(5_000, "device", Platform::Desktop, "desktop");
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].duration_ms, 5_000);
    assert_eq!(clock.state(), WritingSessionState::Idle);
    // 5 分钟后重新打开正文：第一次输入开启全新会话，不能补算离开时间。
    assert!(edit(&mut clock, 305_000, 315_000).is_empty());
    let flushed = segments(&mut clock, 335_000);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].duration_ms, 30_000);
    assert_ne!(flushed[0].session_id, closed[0].session_id);
}

#[test]
fn segment_split_by_local_date_moves_each_slice_start() {
    let base = 1_700_000_000_000;
    let midnight = next_local_midnight_ms(base).unwrap().unwrap();
    let start = midnight - 60_000;
    let end = midnight + 60_000;
    let segment = WritingActivitySegment::new(
        "segment-midnight".to_string(),
        "device",
        Platform::Desktop,
        "desktop",
        "project",
        "volume",
        "chapter",
        "session",
        start,
        end,
        PAUSE_REASON_CLOSE,
    )
    .unwrap();
    let slices = segment.split_by_local_date().unwrap();
    assert_eq!(slices.len(), 2);
    assert_eq!(slices[0].start_at_ms, start);
    assert_eq!(slices[0].end_at_ms, midnight);
    assert_eq!(slices[1].start_at_ms, midnight);
    assert_eq!(slices[1].end_at_ms, end);
    assert_eq!(
        slices.iter().map(|slice| slice.duration_ms).sum::<u64>(),
        120_000
    );
    assert_ne!(slices[0].local_date, slices[1].local_date);
}

#[test]
fn segment_split_by_local_date_uses_stable_ids() {
    let single = WritingActivitySegment::new(
        "segment-2".to_string(),
        "device",
        Platform::Desktop,
        "desktop",
        "project",
        "volume",
        "chapter",
        "session",
        1_700_000_000_000,
        1_700_000_060_000,
        PAUSE_REASON_CLOSE,
    )
    .unwrap();
    let slices = single.split_by_local_date().unwrap();
    assert_eq!(slices.len(), 1);
    assert!(slices[0].event_id.starts_with("segment-2@"));
    // 超过一天说明平台时钟错误，创建阶段就必须拒绝。
    assert!(WritingActivitySegment::new(
        "segment-1".to_string(),
        "device",
        Platform::Desktop,
        "desktop",
        "project",
        "volume",
        "chapter",
        "session",
        1_700_000_000_000,
        1_700_000_000_000 + 26 * 60 * 60 * 1000,
        PAUSE_REASON_CLOSE,
    )
    .is_err());
}
