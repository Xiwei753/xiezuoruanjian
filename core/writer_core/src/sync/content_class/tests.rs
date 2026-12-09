use super::*;

#[test]
fn classify_document_paths() {
    assert_eq!(
        classify_content_path("volumes/v1/chapters/c1/chapter.md"),
        ContentClass::UserTextDocument
    );
    assert_eq!(
        classify_content_path("note.md"),
        ContentClass::UserTextDocument
    );
    assert_eq!(
        classify_content_path("volumes/v1/outline.md"),
        ContentClass::UserTextDocument
    );
}

#[test]
fn classify_metadata_paths() {
    assert_eq!(
        classify_content_path("project.json"),
        ContentClass::Metadata
    );
    assert_eq!(
        classify_content_path("volumes/v1/volume.json"),
        ContentClass::Metadata
    );
}

#[test]
fn classify_local_only_paths() {
    assert_eq!(
        classify_content_path("backups/x.md"),
        ContentClass::LocalOnly
    );
    assert_eq!(
        classify_content_path("app-meta/sync/state.local.json"),
        ContentClass::LocalOnly
    );
}

// ── 作品级校对结果分类（Issue #1064）──

const CORRECTION_RECORD_KEY: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn classify_correction_result_paths() {
    let record = format!("correction/results/c1/{CORRECTION_RECORD_KEY}.json");
    assert_eq!(
        classify_content_path(&record),
        ContentClass::CorrectionResult
    );
    // 只有 correction/results/<chapter>/<key>.json 是结果对象。
    assert_eq!(
        classify_content_path("correction/results/c1/notes.txt"),
        ContentClass::GeneratedCache
    );
    assert_eq!(
        classify_content_path("correction/results/c1.json"),
        ContentClass::GeneratedCache
    );
    assert_eq!(
        classify_content_path("correction/other.json"),
        ContentClass::GeneratedCache
    );
    // 其他既有分类保持不变。
    assert_eq!(
        classify_content_path("project.json"),
        ContentClass::Metadata
    );
    assert_eq!(
        classify_content_path("backups/x.md"),
        ContentClass::LocalOnly
    );
}

// ── 星图路径分类测试（issue #902 第八轮复核）──

#[test]
fn classify_starmap_paths() {
    // 星图业务对象参与同步；画布本地索引不参与。
    assert_eq!(
        classify_content_path("starmaps/index.json"),
        ContentClass::StarMap
    );
    assert_eq!(
        classify_content_path("starmaps/sm_abc/graph.json"),
        ContentClass::LocalOnly
    );
    assert_eq!(
        classify_content_path("starmaps/sm_abc.meta.json"),
        ContentClass::StarMap
    );
    assert_eq!(
        classify_content_path("starmaps/sm_abc/nodes/00/node1.json"),
        ContentClass::StarMap
    );
    assert_eq!(
        classify_content_path("starmaps/sm_abc/recovery.json"),
        ContentClass::StarMap
    );
    // 非星图文件仍走原分类
    assert_eq!(
        classify_content_path("project.json"),
        ContentClass::Metadata
    );
    assert_eq!(
        classify_content_path("volumes/v1/chapters/c1/chapter.md"),
        ContentClass::UserTextDocument
    );
    // 根目录 starmap.json（不带 s 的目录前缀）仍走 Metadata
    assert_eq!(
        classify_content_path("starmap.json"),
        ContentClass::Metadata
    );
}
