//! Harmony 线路契约基线（Issue #753 评论 5809590165）。
//!
//! 逐条调用 Harmony NAPI 实际用到的 `writer_core_*` 入口，把 envelope 里
//! `data` 的真实 JSON 形状（字段名、嵌套层级、类型）固化到
//! `tests/fixtures/harmony_wire_contract.json`。
//!
//! ArkTS `corebridge/codec/*WireDecoders.ets` 的 decoder 必须与该基线一致：
//! `tools/check_harmony_dto_contract.py` 用同一份基线校验 ArkTS 端字段名。
//! Core 改动序列化形状时本测试先失败，避免漂移再次流向 UI。
//!
//! 重新生成基线：
//! `WRITE_HARMONY_WIRE_CONTRACT=1 cargo test -p writer_core --features harmony-ffi --test harmony_wire_contract`

#![cfg(feature = "harmony-ffi")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::undocumented_unsafe_blocks
)]

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use writer_core::ffi;

/// 一个 JSON 节点的形状。数组只记录元素形状（多元素取并集）。
/// 标量类型带 `?` 后缀表示该字段可空/只在部分元素出现。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Node {
    Object { fields: BTreeMap<String, Node> },
    Array { element: Option<Box<Node>> },
    Scalar { ty: String },
    Optional { inner: Box<Node> },
    Mixed { variants: Vec<Node> },
}

fn shape_of(value: &Value) -> Node {
    match value {
        Value::Object(map) => {
            let mut fields = BTreeMap::new();
            for (k, v) in map {
                fields.insert(k.clone(), shape_of(v));
            }
            Node::Object { fields }
        }
        Value::Array(items) => {
            let mut merged: Option<Node> = None;
            for item in items {
                let next = shape_of(item);
                merged = Some(match merged {
                    None => next,
                    Some(prev) => merge(prev, next),
                });
            }
            Node::Array {
                element: merged.map(Box::new),
            }
        }
        Value::Null => Node::Scalar {
            ty: "null".to_string(),
        },
        Value::Bool(_) => Node::Scalar {
            ty: "boolean".to_string(),
        },
        Value::Number(_) => Node::Scalar {
            ty: "number".to_string(),
        },
        Value::String(_) => Node::Scalar {
            ty: "string".to_string(),
        },
    }
}

fn merge(a: Node, b: Node) -> Node {
    match (a, b) {
        (Node::Object { fields: f1 }, Node::Object { fields: f2 }) => {
            let mut merged_fields: BTreeMap<String, Node> = BTreeMap::new();
            for (k, v1) in f1 {
                let node = match f2.get(&k) {
                    // 两侧都有：按值合并，不降级成可选。
                    Some(v2) => merge(v1, v2.clone()),
                    // 这一侧缺席：该字段不是每条元素都有。
                    None => optional(v1),
                };
                merged_fields.insert(k, node);
            }
            for (k, v2) in f2 {
                merged_fields.entry(k).or_insert_with(|| optional(v2));
            }
            Node::Object {
                fields: merged_fields,
            }
        }
        (Node::Array { element: e1 }, Node::Array { element: e2 }) => Node::Array {
            element: match (e1, e2) {
                (Some(x), Some(y)) => Some(Box::new(merge(*x, *y))),
                (Some(x), None) => Some(x),
                (None, y) => y,
            },
        },
        (Node::Scalar { ty: t1 }, Node::Scalar { ty: t2 }) => {
            // 只在"是否一定出现"上有差别的同名标量合并成可选形式，
            // 否则三元素数组会叠出 mixed(number?, number?, number?)。
            let base1 = t1.trim_end_matches('?');
            let base2 = t2.trim_end_matches('?');
            if base1 == base2 {
                let optional_ty = t1.ends_with('?') || t2.ends_with('?');
                Node::Scalar {
                    ty: if optional_ty {
                        format!("{base1}?")
                    } else {
                        base1.to_string()
                    },
                }
            } else {
                let mut variants = Vec::new();
                push_variants(&mut variants, Node::Scalar { ty: t1 });
                push_variants(&mut variants, Node::Scalar { ty: t2 });
                Node::Mixed { variants }
            }
        }
        (a, b) => {
            let mut variants = Vec::new();
            push_variants(&mut variants, a);
            push_variants(&mut variants, b);
            Node::Mixed { variants }
        }
    }
}

fn push_variants(out: &mut Vec<Node>, node: Node) {
    match node {
        Node::Mixed { variants } => {
            for v in variants {
                push_variants(out, v);
            }
        }
        other => out.push(other),
    }
}

fn optional(node: Node) -> Node {
    match node {
        Node::Scalar { mut ty } => {
            if ty != "null" && !ty.ends_with('?') {
                ty.push('?');
            }
            Node::Scalar { ty }
        }
        Node::Mixed { variants } => Node::Mixed {
            variants: variants.into_iter().map(optional).collect(),
        },
        other => Node::Optional {
            inner: Box::new(other),
        },
    }
}

type Baseline = BTreeMap<String, Node>;

fn render(node: &Node) -> String {
    serde_json::to_string(node).unwrap_or_default()
}

fn take_string(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: ptr 由本测试刚从 writer_core_* 取回，非空且指向 NUL 结尾 UTF-8。
    let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().to_string();
    // SAFETY: ptr 来自 writer_core_* 返回值，按 FFI 契约由调用方释放一次。
    unsafe { ffi::writer_core_free_string(ptr) };
    s
}

fn cstr(s: &str) -> CString {
    CString::new(s.to_string()).expect("测试入参不含内嵌 NUL")
}

/// 记录一次调用的 `data` 形状，并要求该调用成功（失败说明契约本身不成立）。
fn note(out: &mut Baseline, endpoint: &str, json: &str) -> Value {
    let parsed: Value = serde_json::from_str(json)
        .unwrap_or_else(|e| panic!("{endpoint} 返回非法 JSON: {e}; raw={json}"));
    let ok = parsed
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    assert!(
        ok,
        "{endpoint} 期望成功，实际返回: {json}\n\
         （若是 Core 契约本身变了，重新生成基线并同步 ArkTS decoder）"
    );
    out.insert(endpoint.to_string(), shape_of(&parsed["data"]));
    if std::env::var("HARMONY_WIRE_DEBUG").is_ok() {
        eprintln!("[{endpoint}] {}", parsed["data"]);
    }
    parsed
}

/// 只记录调用是否成功，不固化形状（用于入参形态由平台决定的端点）。
fn note_ok(out: &mut Baseline, endpoint: &str, json: &str) -> Value {
    let parsed: Value = serde_json::from_str(json)
        .unwrap_or_else(|e| panic!("{endpoint} 返回非法 JSON: {e}; raw={json}"));
    if parsed.get("success").and_then(Value::as_bool) == Some(true) {
        out.insert(endpoint.to_string(), shape_of(&parsed["data"]));
        if std::env::var("HARMONY_WIRE_DEBUG").is_ok() {
            eprintln!("[{endpoint}] {}", parsed["data"]);
        }
    } else if std::env::var("HARMONY_WIRE_DEBUG").is_ok() {
        eprintln!("[{endpoint}] SKIPPED {json}");
    }
    parsed
}

fn init_core() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = cstr(&dir.path().to_string_lossy());
    // SAFETY: path 是本测试持有的合法 NUL 结尾 UTF-8 路径。
    let code = unsafe { ffi::writer_core_init(path.as_ptr()) };
    assert_eq!(code, 0, "writer_core_init 失败: {code}");
    dir
}

fn call0(f: unsafe extern "C" fn() -> *mut c_char) -> String {
    // SAFETY: 无入参的只读 FFI 入口；返回值立即复制并释放。
    take_string(unsafe { f() })
}

fn call1(f: unsafe extern "C" fn(*const c_char) -> *mut c_char, arg: &CString) -> String {
    // SAFETY: arg 是本测试持有的合法 C 串。
    take_string(unsafe { f(arg.as_ptr()) })
}

fn call2(
    f: unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char,
    a: &CString,
    b: &CString,
) -> String {
    // SAFETY: a/b 都是本测试持有的合法 C 串。
    take_string(unsafe { f(a.as_ptr(), b.as_ptr()) })
}

fn call3(
    f: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> *mut c_char,
    a: &CString,
    b: &CString,
    c: &CString,
) -> String {
    // SAFETY: 三个指针都是本测试持有的合法 C 串。
    take_string(unsafe { f(a.as_ptr(), b.as_ptr(), c.as_ptr()) })
}

fn assert_starmap_object_probe(starmap_id: &CString) {
    use ffi::starmap_ops as starmap;

    let node = cstr(
        r#"{"id":"da23f211-be09-4908-a4e3-606a8a27675d","title":"定位测试",
            "kind":"Note","payload":null,"position":{"x":0.0,"y":0.0},
            "createdAt":1,"updatedAt":1}"#,
    );
    // SAFETY: both C strings remain live through the call.
    let added: Value = serde_json::from_str(&take_string(unsafe {
        starmap::writer_core_add_starmap_node(starmap_id.as_ptr(), node.as_ptr(), 0.0, 0.0)
    }))
    .expect("parse added node envelope");
    assert_eq!(added["success"], true, "{added}");
    let object = cstr(&str_at(&added, "id"));
    let probe = |kind: &str, id: &CString| -> Value {
        serde_json::from_str(&call3(
            starmap::writer_core_starmap_object_exists,
            starmap_id,
            &cstr(kind),
            id,
        ))
        .expect("parse object probe envelope")
    };
    assert_eq!(probe("node", &object)["data"], true);
    assert_eq!(probe("node", &cstr("no-such-object"))["data"], false);
    for kind in ["edge", "embed", "link"] {
        assert_eq!(probe(kind, &object)["data"], false);
    }
    assert_eq!(probe("unknown", &object)["success"], false);
}

fn str_at(env: &Value, pointer: &str) -> String {
    let mut cur = &env["data"];
    for seg in pointer.split('.') {
        cur = &cur[seg];
    }
    match cur {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn num_at(env: &Value, pointer: &str) -> u64 {
    let mut cur = &env["data"];
    for seg in pointer.split('.') {
        cur = &cur[seg];
    }
    cur.as_u64()
        .unwrap_or_else(|| panic!("{pointer} 不是无符号整数: {cur}"))
}

/// 部分 C ABI 直接返回标量（会话 id、revision、grapheme 边界），没有对象壳。
fn scalar_u64(env: &Value, endpoint: &str) -> u64 {
    env["data"]
        .as_u64()
        .unwrap_or_else(|| panic!("{endpoint} 不是无符号整数标量: {}", env["data"]))
}

/// composition 身份字段同时出现在 `compositionSession` 与 `composition` 两处，
/// 按 Core 实际发出的那个键取值。
fn first_num(env: &Value, pointers: &[&str]) -> u64 {
    for pointer in pointers {
        let mut cur = &env["data"];
        for seg in pointer.split('.') {
            cur = &cur[seg];
        }
        if let Some(n) = cur.as_u64() {
            return n;
        }
    }
    panic!("{pointers:?} 中没有无符号整数字段: {}", env["data"]);
}

fn ids_of(env: &Value) -> Vec<String> {
    env["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 数值按 f64 比较（Core 侧 f64 字段会序列化成 `260.0`），其余按值比较。
fn assert_field(data: &Value, field: &str, expected: &str) {
    let got = data.get(field).cloned().unwrap_or(Value::Null);
    let want: Value = serde_json::from_str(expected).expect("测试期望值合法");
    let same = match (&got, &want) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (x, y) => x == y,
    };
    assert!(
        same,
        "save→load 后 {field} 不一致: got={got} want={want}\n完整 data = {data}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn harmony_wire_contract_matches_fixture() {
    let _dir = init_core();
    let mut out: Baseline = Baseline::new();

    // ── settings ──
    use ffi::settings_ops as settings;
    let _ = note(
        &mut out,
        "loadLocalSettings",
        &call0(settings::writer_core_load_local_settings),
    );
    let patch = cstr(
        r#"{"editorFontSize":17.5,"editorLineSpacingMultiplier":1.75,"autoSaveEnabled":false,
            "autoSaveDelayMs":1500,"autoIndentEnabled":true,"autoIndentWidth":2,
            "editorCoordinatedTextCursorAnimationEnabled":true,
            "diagnosticsEnabled":true,"diagnosticsVerbose":false,"appearanceMode":"dark"}"#,
    );
    let _ = note(
        &mut out,
        "saveLocalSettings",
        &call1(settings::writer_core_save_local_settings, &patch),
    );
    let loaded = note(
        &mut out,
        "loadLocalSettingsAfterPatch",
        &call0(settings::writer_core_load_local_settings),
    );
    // 评论 1/2：写入的 camelCase 字段必须原样读回，Core 只有一张字段表。
    let data = &loaded["data"];
    for (field, expected) in [
        ("editorFontSize", "17.5"),
        ("editorLineSpacingMultiplier", "1.75"),
        ("autoSaveEnabled", "false"),
        ("autoSaveDelayMs", "1500"),
        ("autoIndentEnabled", "true"),
        ("autoIndentWidth", "2"),
        ("editorCoordinatedTextCursorAnimationEnabled", "true"),
        ("diagnosticsEnabled", "true"),
        ("diagnosticsVerbose", "false"),
        ("appearanceMode", "\"dark\""),
    ] {
        assert_field(data, field, expected);
    }

    let _ = note(
        &mut out,
        "loadSyncableSettings",
        &call0(settings::writer_core_load_syncable_settings),
    );
    let syncable_patch =
        cstr(r#"{"fontSize":18,"themeMode":"dark","monetColor":"custom","themePaletteJson":"{}"}"#);
    let _ = note(
        &mut out,
        "saveSyncableSettings",
        &call1(
            settings::writer_core_save_syncable_settings,
            &syncable_patch,
        ),
    );
    let _ = note(
        &mut out,
        "listBuiltinThemes",
        &call0(settings::writer_core_list_builtin_themes),
    );

    // ── project / volume / chapter ──
    use ffi::project_ops as project;
    let name = cstr("测试作品");
    let created_project = note(
        &mut out,
        "createProject",
        &call1(project::writer_core_create_project, &name),
    );
    let project_id = str_at(&created_project, "id");
    let project_c = cstr(&project_id);

    let volume_c = cstr("第一卷");
    let created_volume = note(
        &mut out,
        "createVolume",
        &call2(project::writer_core_create_volume, &project_c, &volume_c),
    );
    let volume_id = str_at(&created_volume, "id");
    let volume_c = cstr(&volume_id);

    let chapter_c = cstr("第一章");
    let created_chapter = note(
        &mut out,
        "createChapter",
        &call3(
            project::writer_core_create_chapter,
            &project_c,
            &volume_c,
            &chapter_c,
        ),
    );
    let chapter_id = str_at(&created_chapter, "id");
    let chapter_c = cstr(&chapter_id);

    let _ = note(
        &mut out,
        "listProjects",
        &call0(project::writer_core_list_projects),
    );
    let _ = note(
        &mut out,
        "getProjectTree",
        &call1(project::writer_core_get_project_tree, &project_c),
    );
    let volumes_env = note(
        &mut out,
        "listVolumes",
        &call1(project::writer_core_list_volumes, &project_c),
    );
    let chapters_env = note(
        &mut out,
        "listChapters",
        &call2(project::writer_core_list_chapters, &project_c, &volume_c),
    );
    let _ = note(
        &mut out,
        "getProjectStats",
        &call1(project::writer_core_get_project_stats, &project_c),
    );
    let body = cstr("你好 world");
    let _ = note(
        &mut out,
        "saveChapter",
        // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            project::writer_core_save_chapter(
                project_c.as_ptr(),
                volume_c.as_ptr(),
                chapter_c.as_ptr(),
                body.as_ptr(),
            )
        }),
    );
    let opened = note(
        &mut out,
        "openChapter",
        &call3(
            project::writer_core_open_chapter,
            &project_c,
            &volume_c,
            &chapter_c,
        ),
    );
    // 评论 4：open_chapter 必须是 { meta, content }，不再是扁平结构。
    assert!(
        opened["data"].get("meta").is_some(),
        "openChapter 缺少 meta 包裹"
    );
    assert_eq!(str_at(&opened, "content"), "你好 world");
    let _ = note(
        &mut out,
        "renameProject",
        &call2(
            project::writer_core_rename_project,
            &project_c,
            &cstr("改名作品"),
        ),
    );
    let _ = note(
        &mut out,
        "renameVolume",
        &call3(
            project::writer_core_rename_volume,
            &project_c,
            &volume_c,
            &cstr("改名卷"),
        ),
    );
    let _ = note(
        &mut out,
        "renameChapter",
        // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            project::writer_core_rename_chapter(
                project_c.as_ptr(),
                volume_c.as_ptr(),
                chapter_c.as_ptr(),
                cstr("改名章").as_ptr(),
            )
        }),
    );
    let all_volume_ids =
        cstr(&serde_json::to_string(&ids_of(&volumes_env)).expect("序列化卷 id 列表"));
    let _ = note(
        &mut out,
        "reorderVolumes",
        &call2(
            project::writer_core_reorder_volumes,
            &project_c,
            &all_volume_ids,
        ),
    );
    let all_chapter_ids =
        cstr(&serde_json::to_string(&ids_of(&chapters_env)).expect("序列化章节 id 列表"));
    let _ = note(
        &mut out,
        "reorderChapters",
        &call3(
            project::writer_core_reorder_chapters,
            &project_c,
            &volume_c,
            &all_chapter_ids,
        ),
    );
    let _ = note(
        &mut out,
        "resolveChapterLocation",
        &call1(
            ffi::app_state_ops::writer_core_resolve_chapter_location,
            &chapter_c,
        ),
    );
    let _ = note(
        &mut out,
        "resolveVolumeLocation",
        &call1(
            ffi::app_state_ops::writer_core_resolve_volume_location,
            &volume_c,
        ),
    );
    let _ = note(
        &mut out,
        "clearChapter",
        &call3(
            project::writer_core_clear_chapter,
            &project_c,
            &volume_c,
            &chapter_c,
        ),
    );

    // ── app state ──
    use ffi::app_state_ops as app_state;
    let _ = note(
        &mut out,
        "getAppState",
        &call0(app_state::writer_core_get_app_state),
    );
    let _ = note(
        &mut out,
        "getRecentEdits",
        &call0(app_state::writer_core_get_recent_edits),
    );

    // ── writing stats ──
    use ffi::writing_stats_ops as stats;
    let event = cstr(&format!(
        r#"{{"platform":"harmony","projectId":"{project_id}","volumeId":"{volume_id}","chapterId":"{chapter_id}","cause":"Typing","insertedChars":5,"deletedChars":0}}"#
    ));
    // SAFETY: event 为测试持有的合法 NUL 结尾 C 字符串。
    let ok = unsafe { stats::writer_core_record_editor_change_stats(event.as_ptr()) };
    assert!(ok, "recordEditorChangeStats 实际 FFI 调用失败");
    let _ = note(
        &mut out,
        "recordEditorChangeStats",
        &serde_json::json!({ "success": ok, "data": ok }).to_string(),
    );
    let _ = note(
        &mut out,
        "getWritingStats",
        &call0(stats::writer_core_get_writing_stats),
    );

    // ── starmap ──
    use ffi::starmap_ops as starmap;
    let created_starmap = note(
        &mut out,
        "createStarMap",
        &call2(
            starmap::writer_core_create_starmap,
            &cstr("人物图"),
            &cstr("描述"),
        ),
    );
    let starmap_id = str_at(&created_starmap, "starmapId");
    let starmap_c = cstr(&starmap_id);
    let _ = note(
        &mut out,
        "listStarMaps",
        &call0(starmap::writer_core_list_starmaps),
    );
    let _ = note(
        &mut out,
        "listStarMapsForProject",
        &call1(starmap::writer_core_list_starmaps_for_project, &project_c),
    );
    let _ = note(
        &mut out,
        "getStarMap",
        &call1(starmap::writer_core_get_starmap, &starmap_c),
    );
    let _ = note(
        &mut out,
        "getStarMapGraph",
        &call1(starmap::writer_core_get_starmap_graph, &starmap_c),
    );
    let _ = note(
        &mut out,
        "renameStarMap",
        &call2(
            starmap::writer_core_rename_starmap,
            &starmap_c,
            &cstr("人物图2"),
        ),
    );

    // ── sync ──
    use ffi::sync_ops as sync;
    let _ = note(
        &mut out,
        "loadSyncConfig",
        &call0(sync::writer_core_load_sync_config),
    );
    let _ = note(
        &mut out,
        "saveSyncConfig",
        &call1(
            sync::writer_core_save_sync_config,
            &cstr(
                r#"{"enabled":true,"autoSync":false,"syncIntervalSeconds":600,"activeProvider":"github"}"#,
            ),
        ),
    );
    // patch 之后再整份回写，字段必须原样读回。
    let sync_config = note(
        &mut out,
        "loadSyncConfigAfterPatch",
        &call0(sync::writer_core_load_sync_config),
    );
    assert_eq!(sync_config["data"]["enabled"], Value::Bool(true));
    assert_eq!(sync_config["data"]["syncIntervalSeconds"], Value::from(600));
    assert_eq!(sync_config["data"]["activeProvider"], Value::from("github"));

    // The same ABI can save the whole settings draft and credential together.
    // Use synthetic origins and restore the original config before any sync.
    let original = &sync_config["data"];
    let mut config = original.clone();
    config["activeProvider"] = Value::from("git_https");
    config["providerConfig"] = serde_json::json!({
        "type": "git_https",
        "remote_url": "https://first.example.invalid/fixture",
        "branch": "main",
        "username": ""
    });
    let save_profile = |config: &Value, credential: Option<&str>| {
        let request = serde_json::json!({ "config": config, "credentialUpdate": credential });
        let result = call1(
            sync::writer_core_save_sync_config,
            &cstr(&request.to_string()),
        );
        serde_json::from_str::<Value>(&result).expect("sync profile envelope")
    };
    let saved = save_profile(&config, Some("fixture-secret"));
    assert_eq!(saved["data"], Value::Bool(true));
    config["providerConfig"]["remote_url"] = Value::from("https://second.example.invalid/fixture");
    let blocked = save_profile(&config, None);
    assert_eq!(
        blocked["errorCode"],
        "SYNC_CREDENTIAL_REQUIRED_FOR_NEW_ORIGIN"
    );
    let retained: Value = serde_json::from_str(&call0(sync::writer_core_load_sync_config)).unwrap();
    assert_eq!(
        retained["data"]["providerConfig"]["remote_url"],
        "https://first.example.invalid/fixture"
    );
    assert_eq!(save_profile(&config, Some(""))["data"], Value::Bool(true));
    let secrets: Value = serde_json::from_str(&call0(sync::writer_core_load_sync_secrets)).unwrap();
    assert_eq!(secrets["data"]["providerSecrets"], Value::Null);
    assert_eq!(save_profile(original, None)["data"], Value::Bool(true));

    let app_sync_state = note(
        &mut out,
        "loadAppSyncState",
        &call0(sync::writer_core_load_app_sync_state),
    );
    // 平台端回写的是 load 得到的同一个 DTO —— 必须能原样往返。
    let _ = note(
        &mut out,
        "saveAppSyncState",
        &call1(
            sync::writer_core_save_app_sync_state,
            &cstr(&app_sync_state["data"].to_string()),
        ),
    );
    // 同步需要平台网络能力，纯 Rust 测试环境里可能直接失败：形状能记就记，
    // 未落地部分由 tools/check_harmony_dto_contract.py 按 Core DTO 静态校验。
    let _ = note_ok(
        &mut out,
        "fullSyncDryRun",
        &call0(sync::writer_core_full_sync_dry_run),
    );
    let _ = note_ok(
        &mut out,
        "fullSyncDiagnostics",
        &call0(sync::writer_core_full_sync_diagnostics),
    );
    let _ = note(
        &mut out,
        "loadDeviceInfo",
        &call0(sync::writer_core_load_device_info),
    );
    let _ = note(
        &mut out,
        "ensureDeviceInfo",
        &call2(
            sync::writer_core_ensure_device_info,
            &cstr("harmony"),
            &cstr("phone"),
        ),
    );

    // ── editor session ──
    use ffi::editor_session_ops as session;
    let target = cstr(&format!("{project_id}/{volume_id}/{chapter_id}"));
    let created_session = note(
        &mut out,
        "editorSessionCreate",
        // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_create(target.as_ptr(), cstr("abc").as_ptr(), 3)
        }),
    );
    let sid = scalar_u64(&created_session, "editorSessionCreate");
    let snapshot = note(
        &mut out,
        "editorSessionSnapshot",
        // SAFETY: sid 是刚创建的合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe { session::writer_core_editor_session_snapshot(sid) }),
    );
    // 期望 revision 必须逐条接力：传 u64::MAX 会被 Core 判成 staleRevision，
    // 基线就会固化成 stale fallback 而不是真实的编辑结果形状。
    let mut revision = num_at(&snapshot, "revision");
    revision = num_at(
        &note(
            &mut out,
            "editorSessionInsert",
            // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
            &take_string(unsafe {
                session::writer_core_editor_session_insert(
                    sid,
                    3,
                    cstr("x").as_ptr(),
                    cstr("Typing").as_ptr(),
                    revision,
                )
            }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionDelete",
            // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
            &take_string(unsafe {
                session::writer_core_editor_session_delete(
                    sid,
                    3,
                    4,
                    cstr("Delete").as_ptr(),
                    revision,
                )
            }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionReplace",
            // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
            &take_string(unsafe {
                session::writer_core_editor_session_replace(
                    sid,
                    0,
                    3,
                    cstr("yz").as_ptr(),
                    cstr("abc").as_ptr(),
                    cstr("Paste").as_ptr(),
                    revision,
                )
            }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionSetSelection",
            // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
            &take_string(unsafe {
                session::writer_core_editor_session_set_selection(sid, 1, 2, revision)
            }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionDeleteSurrounding",
            // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
            &take_string(unsafe {
                session::writer_core_editor_session_delete_surrounding(
                    sid,
                    0,
                    1,
                    2,
                    2,
                    cstr("Delete").as_ptr(),
                    revision,
                )
            }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionUndo",
            // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
            &take_string(unsafe { session::writer_core_editor_session_undo(sid, revision) }),
        ),
        "newRevision",
    );
    revision = num_at(
        &note(
            &mut out,
            "editorSessionRedo",
            // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
            &take_string(unsafe { session::writer_core_editor_session_redo(sid, revision) }),
        ),
        "newRevision",
    );
    let _ = note(
        &mut out,
        "editorSessionPreviousGraphemeBoundary",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_previous_grapheme_boundary(sid, 2)
        }),
    );
    let _ = note(
        &mut out,
        "editorSessionNextGraphemeBoundary",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe { session::writer_core_editor_session_next_grapheme_boundary(sid, 2) }),
    );
    let composed = note(
        &mut out,
        "editorSessionBeginComposition",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_begin_composition(sid, 0, 0, revision)
        }),
    );
    let cid = first_num(
        &composed,
        &["compositionSession.sessionId", "composition.sessionId"],
    );
    let cbase = first_num(
        &composed,
        &[
            "compositionSession.baseRevision",
            "composition.baseRevision",
        ],
    );
    let mut cgen = first_num(
        &composed,
        &["compositionSession.generation", "composition.generation"],
    );
    revision = num_at(&composed, "newRevision");
    let updated = note(
        &mut out,
        "editorSessionUpdateComposition",
        // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_update_composition(
                sid,
                cid,
                cgen,
                cstr("你好").as_ptr(),
                2,
                revision,
            )
        }),
    );
    // update 会推进 composition generation，后续调用必须用最新的。
    cgen = first_num(
        &updated,
        &["composition.generation", "compositionSession.generation"],
    );
    let _ = note(
        &mut out,
        "editorSessionCompositionMoveGraphemeRight",
        // SAFETY: sid/cid/cgen 是合法会话/composition 参数，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_composition_move_grapheme_right(
                sid, cid, cgen, revision,
            )
        }),
    );
    let _ = note(
        &mut out,
        "editorSessionCompositionMoveGraphemeLeft",
        // SAFETY: sid/cid/cgen 是合法会话/composition 参数，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_composition_move_grapheme_left(
                sid, cid, cgen, revision,
            )
        }),
    );
    let _ = note(
        &mut out,
        "editorSessionCommitText",
        // SAFETY: 测试持有的合法 C 串指针，返回值由 take_string 立即复制并释放。
        &take_string(unsafe {
            session::writer_core_editor_session_commit_text(
                sid,
                0,
                0,
                cstr("你好").as_ptr(),
                6,
                6,
                cid,
                cbase,
                cgen,
                cstr("ImeComposition").as_ptr(),
                revision,
            )
        }),
    );
    let _ = note(
        &mut out,
        "editorSessionGetText",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe { session::writer_core_editor_session_get_text(sid) }),
    );
    let _ = note(
        &mut out,
        "editorSessionGetRevision",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe { session::writer_core_editor_session_get_revision(sid) }),
    );
    let _ = note(
        &mut out,
        "editorSessionClose",
        // SAFETY: sid 是合法会话 id，返回值由 take_string 立即复制并释放。
        &take_string(unsafe { session::writer_core_editor_session_close(sid) }),
    );

    assert_starmap_object_probe(&starmap_c);

    // ── 基线比对 ──
    const FIXTURE: &str = include_str!("fixtures/harmony_wire_contract.json");
    let rendered = serde_json::to_string_pretty(&out).expect("序列化基线") + "\n";
    if std::env::var("WRITE_HARMONY_WIRE_CONTRACT").is_ok() {
        std::fs::write(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/harmony_wire_contract.json"
            ),
            &rendered,
        )
        .expect("写基线失败");
        return;
    }
    let expected: Baseline = serde_json::from_str(FIXTURE).expect("基线 JSON 解析失败");
    let mut diff: Vec<String> = Vec::new();
    for (endpoint, node) in &out {
        match expected.get(endpoint) {
            None => diff.push(format!("  + {endpoint}: {}", render(node))),
            Some(e) if e != node => diff.push(format!(
                "  ~ {endpoint}\n      got     = {}\n      fixture = {}",
                render(node),
                render(e)
            )),
            Some(_) => {}
        }
    }
    for endpoint in expected.keys() {
        if !out.contains_key(endpoint) {
            diff.push(format!("  - {endpoint} 已从 Core 输出消失"));
        }
    }
    assert!(
        diff.is_empty(),
        "Harmony 线路契约基线不一致（重新生成见文件头注释）:\n{}",
        diff.join("\n")
    );
}
