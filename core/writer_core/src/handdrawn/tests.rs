use std::fs;

use serde_json::{json, Value};
use tempfile::{tempdir, TempDir};

use super::{ColorRole, ResourceKind, ThemeError, ThemeStore};

const SAMPLE: &[u8] = include_bytes!("../../tests/fixtures/handdrawn/paired.sjart");
const MISSING_ID: &[u8] = include_bytes!("../../tests/fixtures/handdrawn/missing-id.sjart");

fn sample_value() -> Value {
    serde_json::from_slice(SAMPLE).unwrap()
}

fn import_fixture() -> (TempDir, ThemeStore) {
    let temp = tempdir().unwrap();
    let incoming = temp.path().join("incoming.sjart");
    fs::write(&incoming, SAMPLE).unwrap();
    let mut store = ThemeStore::open(temp.path().join("settings")).unwrap();
    assert_eq!(store.state(), super::ThemeState::default());
    assert_eq!(store.import(&incoming).unwrap().resources.len(), 2);
    fs::remove_file(incoming).unwrap();
    (temp, store)
}

#[test]
fn handmade_sample_renders_matching_final_frames_and_pen_up_gaps() {
    let (_temp, mut store) = import_fixture();
    store.set_animations_enabled(true).unwrap();
    let icon = store
        .state()
        .resources
        .into_iter()
        .find(|resource| resource.id == "icon.search")
        .unwrap();
    assert_eq!(icon.kind, ResourceKind::Icon);
    assert!(icon.animated);
    let full = store.frame("icon.search", None, false).unwrap();
    assert_eq!(
        full,
        store
            .frame("icon.search", Some(icon.duration_ms), false)
            .unwrap()
    );
    assert_eq!(
        full,
        store.frame("icon.search", Some(120_000.0), false).unwrap()
    );
    assert_eq!(
        full,
        store.frame("icon.search", Some(f32::NAN), false).unwrap()
    );
    assert_ne!(full.width, full.height);
    assert_eq!(full.strokes.len(), 3);
    assert_eq!(full.strokes[2].points.len(), 1);
    let raw = sample_value();
    let first = &raw["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "icon.search")
        .unwrap()["strokes"][0]["points"];
    #[allow(clippy::cast_possible_truncation)]
    let end = first.as_array().unwrap().last().unwrap()[2]
        .as_f64()
        .unwrap() as f32;
    let gap_frame = store.frame("icon.search", Some(end + 1.0), false).unwrap();
    assert_eq!(gap_frame.strokes, full.strokes[..1]);
    let static_icon = store.frame("icon.add", Some(0.0), false).unwrap();
    assert_eq!(static_icon, store.frame("icon.add", None, false).unwrap());
    assert_eq!(static_icon.color.role, ColorRole::Accent);
    assert_eq!(static_icon.duration_ms, 0.0);
    assert!(store.frame("icon.unavailable", None, false).is_none());
}

#[test]
fn interpolation_keeps_pressure_radius_and_waits_before_pen_down() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("interpolation.sjart");
    fs::write(
        &path,
        json!({
            "format": "sujian.handdrawn", "version": 1, "name": "Test",
            "resources": [{
                "id": "icon.search", "canvas": {"width": 40, "height": 20},
                "kind": "icon", "animated": true,
                "color": {"role": "fixed", "rgba": [8, 16, 24, 128]},
                "strokes": [{"points": [[10, 6, 25, 2], [20, 10, 75, 4]]}]
            }]
        })
        .to_string(),
    )
    .unwrap();
    let mut store = ThemeStore::open(temp.path()).unwrap();
    store.import(path).unwrap();
    store.set_animations_enabled(true).unwrap();
    assert!(store
        .frame("icon.search", Some(0.0), false)
        .unwrap()
        .strokes
        .is_empty());
    let at_start = store.frame("icon.search", Some(25.0), false).unwrap();
    assert_eq!(at_start.strokes[0].points, [[10.0, 6.0, 2.0]]);
    let mid = store.frame("icon.search", Some(50.0), false).unwrap();
    assert_eq!(mid.strokes[0].points, [[10.0, 6.0, 2.0], [15.0, 8.0, 3.0]]);
    assert_eq!(mid.color.rgba, Some([8, 16, 24, 128]));
}

#[test]
fn corrupt_replacements_keep_existing_package_and_disabled_state_survives_restart() {
    let (temp, mut store) = import_fixture();
    let incoming = temp.path().join("bad.sjart");
    let root = temp.path().join("settings");
    let old = store.state();
    let old_frame = store.frame("icon.search", None, false);
    assert!(store.set_enabled(false).unwrap().resources.len() == 2);
    for invalid in [MISSING_ID, &b"{malformed"[..]] {
        fs::write(&incoming, invalid).unwrap();
        assert!(store.import(&incoming).is_err());
    }
    let mut wrong_version = sample_value();
    wrong_version["version"] = json!(99);
    fs::write(&incoming, wrong_version.to_string()).unwrap();
    assert!(matches!(
        store.import(&incoming),
        Err(ThemeError::UnsupportedVersion(99))
    ));

    let mut reopened = ThemeStore::open(&root).unwrap();
    assert!(!reopened.state().enabled);
    assert_eq!(reopened.state().name, old.name);
    assert!(reopened.frame("icon.search", None, false).is_none());
    assert_eq!(reopened.frame("icon.search", None, true), old_frame);
    assert!(reopened.set_enabled(true).unwrap().enabled);
    assert_eq!(reopened.frame("icon.search", None, false), old_frame);
    assert_eq!(reopened.reset().unwrap(), super::ThemeState::default());
    assert_eq!(
        ThemeStore::open(&root).unwrap().state(),
        super::ThemeState::default()
    );
}

#[test]
fn rejects_bad_geometry_duplicate_ids_and_over_budget_files() {
    let (temp, mut store) = import_fixture();
    let path = temp.path().join("validation.sjart");
    let mut duplicate = sample_value();
    let first = duplicate["resources"][0].clone();
    duplicate["resources"].as_array_mut().unwrap().push(first);
    fs::write(&path, duplicate.to_string()).unwrap();
    assert!(matches!(
        store.import(&path),
        Err(ThemeError::Resource {
            reason: "duplicate semantic ID",
            ..
        })
    ));
    let mut outside = sample_value();
    outside["resources"][0]["strokes"][0]["points"][0][3] = json!(8192);
    fs::write(&path, outside.to_string()).unwrap();
    assert!(matches!(
        store.import(&path),
        Err(ThemeError::Resource {
            reason: "ink goes outside the canvas",
            ..
        })
    ));
    let file = fs::File::create(path.clone()).unwrap();
    file.set_len(8 * 1024 * 1024 + 1).unwrap();
    assert!(matches!(
        store.import(&path),
        Err(ThemeError::Invalid("theme file exceeds size limit"))
    ));
}

#[test]
fn live_motion_is_opt_in_persistent_and_independent_of_preview() {
    let (temp, mut store) = import_fixture();
    let root = temp.path().join("settings");
    let still = store.frame("icon.search", None, false).unwrap();
    assert!(!store.state().animations_enabled);
    assert_eq!(
        store.frame("icon.search", Some(0.0), false),
        Some(still.clone())
    );
    assert_ne!(
        store.frame("icon.search", Some(0.0), true),
        Some(still.clone())
    );

    assert!(
        store
            .set_animations_enabled(true)
            .unwrap()
            .animations_enabled
    );
    let mut reopened = ThemeStore::open(&root).unwrap();
    assert!(reopened.state().animations_enabled);
    assert_ne!(
        reopened.frame("icon.search", Some(0.0), false),
        Some(still.clone())
    );
    assert_eq!(
        reopened.frame("icon.search", Some(120_000.0), false),
        Some(still.clone())
    );

    reopened.set_animations_enabled(false).unwrap();
    assert_eq!(reopened.frame("icon.search", Some(0.0), false), Some(still));
    assert!(!ThemeStore::open(&root).unwrap().state().animations_enabled);
}

#[test]
fn rejects_time_reversal_across_strokes_without_replacing_the_theme() {
    let (temp, mut store) = import_fixture();
    let path = temp.path().join("backwards.sjart");
    let mut invalid = sample_value();
    let search = invalid["resources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|resource| resource["id"] == "icon.search")
        .unwrap();
    search["strokes"][2]["points"][0][2] = json!(0);
    let previous = store.state();
    fs::write(&path, invalid.to_string()).unwrap();
    assert!(matches!(
        store.import(&path),
        Err(ThemeError::Resource {
            reason: "invalid or unsequenced time",
            ..
        })
    ));
    assert_eq!(store.state(), previous);
}
