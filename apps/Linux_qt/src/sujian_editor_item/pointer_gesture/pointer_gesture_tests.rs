use super::*;

fn now() -> Instant {
    Instant::now()
}

#[test]
fn idle_default_flags_false() {
    let s = PointerGestureState::default();
    assert!(!s.pointer_drag_selecting());
    assert!(!s.selection_gesture_active());
    assert!(!s.is_long_press_selecting());
    assert!(!s.is_selecting());
    assert_eq!(s.selection_anchor(), None);
}

#[test]
fn press_is_click_candidate_until_drag_or_long_press() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    assert!(!s.pointer_drag_selecting());
    assert!(!s.selection_gesture_active());
    assert!(!s.is_selecting());
}

#[test]
fn move_below_threshold_stays_pressed() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    let outcome = s.move_pos((11.0, 20.0));
    assert_eq!(outcome, MoveOutcome::StillPressed);
    assert!(!s.pointer_drag_selecting());
    assert!(!s.selection_gesture_active());
}

#[test]
fn move_above_threshold_enters_drag_selecting() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    let outcome = s.move_pos((20.0, 20.0));
    assert_eq!(outcome, MoveOutcome::StartedDragSelect { anchor: 5 });
    assert!(s.pointer_drag_selecting());
    assert!(s.selection_gesture_active());
    assert!(s.is_selecting());
    assert_eq!(s.selection_anchor(), Some(5));
}

#[test]
fn move_after_drag_select_continues() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    let _ = s.move_pos((20.0, 20.0));
    let outcome = s.move_pos((30.0, 20.0));
    assert_eq!(outcome, MoveOutcome::ContinueDragSelect { anchor: 5 });
    assert!(s.pointer_drag_selecting());
}

#[test]
fn activate_long_press_from_pressed() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 7, now());
    let activated = s.activate_long_press();
    assert!(activated);
    assert!(s.is_long_press_selecting());
    assert!(s.pointer_drag_selecting());
    assert!(s.selection_gesture_active());
    assert_eq!(s.selection_anchor(), Some(7));
}

#[test]
fn activate_long_press_from_idle_is_noop() {
    let mut s = PointerGestureState::default();
    let activated = s.activate_long_press();
    assert!(!activated);
    assert!(!s.is_long_press_selecting());
}

#[test]
fn activate_long_press_after_drag_select_is_noop() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 7, now());
    let _ = s.move_pos((20.0, 20.0));
    let activated = s.activate_long_press();
    assert!(!activated);
    assert!(!s.is_long_press_selecting());
}

#[test]
fn move_after_long_press_continues_long_press_select() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 7, now());
    let _ = s.activate_long_press();
    let outcome = s.move_pos((15.0, 25.0));
    assert_eq!(outcome, MoveOutcome::ContinueLongPressSelect { anchor: 7 });
    assert!(s.is_long_press_selecting());
}

#[test]
fn release_clears_everything() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    let _ = s.move_pos((20.0, 20.0));
    s.release();
    assert!(!s.pointer_drag_selecting());
    assert!(!s.selection_gesture_active());
    assert!(!s.is_selecting());
    assert_eq!(s.selection_anchor(), None);
}

#[test]
fn cancel_clears_everything() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    s.cancel();
    assert!(!s.pointer_drag_selecting());
    assert!(!s.selection_gesture_active());
    assert!(!s.is_selecting());
}

#[test]
fn press_resets_previous_gesture() {
    let mut s = PointerGestureState::default();
    s.press((10.0, 20.0), 5, now());
    let _ = s.move_pos((20.0, 20.0));
    assert!(s.pointer_drag_selecting());
    // 新 press 应清除上一轮手势。
    s.press((100.0, 100.0), 42, now());
    assert!(!s.pointer_drag_selecting());
    // selection_gesture_active 只在真正进入拖选/长按后为 true（见模块注释）；
    // 新 press 尚未 move 超过阈值，不是选择手势。
    assert!(!s.selection_gesture_active());
}
