#![allow(clippy::doc_lazy_continuation)]
//! 章节重排/跨卷移动重建左树 model 后保持当前滚动位置，不跳回最顶上。

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

fn read_src(rel: &str) -> String {
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

#[test]
fn chapter_navigation_preserves_scroll_when_model_rebuilds() {
    let src = read_src("qml/WritingChapterNavigation.qml");
    assert!(
        src.contains("property string _treeScrollProjectId: \"\""),
        "左树必须记录滚动位置所属作品，避免跨作品误恢复"
    );
    assert!(
        src.contains("? treeListView.contentY : -1")
            && src.contains("var maxContentY = Math.max(0, treeListView.contentHeight - treeListView.height)")
            && src.contains("treeListView.contentY = Math.max(0, Math.min(preservedContentY, maxContentY))"),
        "树 model 重建后必须恢复原滚动位置并夹到有效范围"
    );
    assert!(
        src.contains("if (preservedContentY >= 0 && root.pendingRevealChapterId === \"\")"),
        "显式章节定位进行时不得用旧滚动位置覆盖定位结果"
    );
}
