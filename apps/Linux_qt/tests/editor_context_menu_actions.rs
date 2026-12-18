#![allow(clippy::doc_lazy_continuation)]
//! 正文右键菜单只保留真实动作入口，不再出现打开标签的“查看引用”伪入口。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

fn linux_qt_root() -> PathBuf {
    PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
}

fn read_src(rel: &str) -> String {
    let path = linux_qt_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

fn strip_line_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| match line.find("//") {
            Some(idx) => &line[..idx],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn editor_context_menu_removes_reference_alias_for_tags() {
    let src = read_src("qml/EditorContextMenu.qml");
    let code = strip_line_comments(&src);
    assert!(
        !code.contains("查看引用"),
        "正文右键菜单不得再保留“查看引用”项（它实际只打开标签）"
    );
    assert!(
        code.contains("text: qsTr(\"标签\")"),
        "标签菜单项本身仍要保留"
    );
    assert_eq!(
        code.matches("onTriggered: editorContextMenu.openTags()").count(),
        1,
        "只有“标签”菜单项能打开标签面板"
    );
}
