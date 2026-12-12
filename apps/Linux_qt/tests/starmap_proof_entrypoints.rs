#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
#![allow(clippy::unwrap_used, clippy::expect_used)] // 集成测试夹具。
#[test]
fn both_star_map_shelves_pass_the_backend_to_creation_history() {
    let page = include_str!("../qml/StarMapPage.qml");
    assert!(page.contains("required property var starmapBackendRef"));
    let (_, replay) = page
        .split_once("StarMapProofReplayDialog {")
        .expect("the shelf must have a creation-history dialog");
    assert!(replay.contains("starmapBackendRef: root.starmapBackendRef"));

    for (name, qml) in [
        ("writing sidebar", include_str!("../qml/RightDrawer.qml")),
        ("main hub", include_str!("../qml/CreativeHub.qml")),
    ] {
        let (_, shelf) = qml
            .split_once("StarMapPage {")
            .expect("each entrypoint must instantiate the star-map shelf");
        // Each caller's nested open handler starts with the next opening brace.
        // Don't accidentally match the binding on a subsequent component.
        let properties = shelf.split('{').next().unwrap_or_default();
        assert!(
            properties.contains("starmapBackendRef: root.starmapBackendRef"),
            "{name}: playback must use the same backend as the host"
        );
    }
}
