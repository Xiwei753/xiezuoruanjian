#![cfg(test)]

use std::collections::VecDeque;

use serde_json::json;
use writer_platform_api::{HttpRequest, HttpResponse, TransportError};

use super::*;
use crate::sync::provider::model::BatchMutation;

const API: &str = "https://api.github.com/repos/owner/repo";

#[derive(Default)]
struct FixtureTransport {
    responses: Mutex<VecDeque<Result<HttpResponse, TransportError>>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl SyncTransport for FixtureTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        self.requests.lock().unwrap().push(request);
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected additional HTTP request")
    }
}

fn response(status: u16, body: serde_json::Value) -> Result<HttpResponse, TransportError> {
    Ok(HttpResponse {
        status,
        headers: Vec::new(),
        body: serde_json::to_vec(&body).unwrap(),
    })
}

fn fixture(
    api: &str,
    responses: Vec<Result<HttpResponse, TransportError>>,
) -> (GitHubProvider, Arc<FixtureTransport>) {
    let transport = Arc::new(FixtureTransport {
        responses: Mutex::new(responses.into()),
        ..FixtureTransport::default()
    });
    let provider = GitHubProvider::new(
        GitHubRuntimeConfig {
            api_base_url: api.to_string(),
            token: "test-token".to_string(),
            branch: "main".to_string(),
            remote_url: "https://github.com/owner/repo.git".to_string(),
            username: "test-user".to_string(),
        },
        transport.clone(),
    );
    (provider, transport)
}

#[test]
fn sha256_target_preserves_complete_refs_blobs_and_publish_receipts() {
    let head = "a".repeat(64);
    let next = "b".repeat(64);
    let tree = "c".repeat(64);
    let new_tree = "d".repeat(64);
    let original_blob = "e".repeat(64);
    let (provider, transport) = fixture(
        API,
        vec![
            response(200, json!({"hash_algorithm": "sha256"})),
            response(200, json!({"object": {"sha": head}})),
            response(200, json!({"object": {"sha": head}})),
            response(
                200,
                json!({"tree": [{"path": "a", "type": "blob", "sha": original_blob}]}),
            ),
            response(200, json!({"content": "YQ==", "sha": original_blob})),
            response(200, json!({"object": {"sha": head}})),
            response(200, json!({"tree": {"sha": tree}})),
            response(201, json!({"sha": new_tree})),
            response(201, json!({"sha": next})),
            response(200, json!({"object": {"sha": next}})),
            response(200, json!({"object": {"sha": next}})),
        ],
    );
    assert_eq!(
        provider.probe_remote_revision().unwrap().as_deref(),
        Some(head.as_str())
    );
    assert_eq!(provider.git_object_format(), Some(GitObjectFormat::Sha256));
    assert_eq!(
        provider.remote_revision().unwrap().as_deref(),
        Some(head.as_str())
    );
    assert_eq!(
        provider.list("").unwrap()[0].version.as_str(),
        original_blob
    );
    let read = provider.read("a").unwrap().unwrap();
    assert_eq!(read.version.as_str(), original_blob);
    assert_eq!(read.content, b"a");

    let result = provider
        .commit_batch_at(
            Some(&RemoteVersion::new(&head)),
            &[
                BatchMutation::Put {
                    path: "a".into(),
                    content: b"b".to_vec(),
                },
                BatchMutation::ReuseVersion {
                    path: "b".into(),
                    version: RemoteVersion::new(&original_blob),
                },
            ],
            "sync test",
        )
        .unwrap();
    assert_eq!(result.revision.as_str(), next);
    // SHA-256 git blob OID of b"b": 写入内联 tree 后本地计算的回执版本。
    assert_eq!(
        result.path_versions["a"].as_str(),
        "a0bcd9a45d24c6a0e3748aa53f02e3a2c4cea32e0392feeb304a71a08a193e9b"
    );
    assert_eq!(result.path_versions["b"].as_str(), original_blob);
    assert_eq!(
        provider.probe_remote_revision().unwrap().as_deref(),
        Some(next.as_str())
    );
    assert_eq!(
        provider.remote_revision().unwrap().as_deref(),
        Some(head.as_str())
    );

    let requests = transport.requests.lock().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url == format!("{API}/hash-algorithm"))
            .count(),
        1
    );
    assert_eq!(
        requests[3].url,
        format!("{API}/git/trees/{head}?recursive=1")
    );
    assert_eq!(requests[4].url, format!("{API}/contents/a?ref={head}"));
    let payload = |suffix| -> serde_json::Value {
        let request = requests
            .iter()
            .find(|r| r.body.is_some() && r.url == format!("{API}{suffix}"))
            .unwrap();
        serde_json::from_slice(request.body.as_deref().unwrap()).unwrap()
    };
    assert_eq!(
        payload("/git/trees"),
        json!({
            "base_tree": tree,
            "tree": [
                {"path": "a", "mode": "100644", "type": "blob", "content": "b"},
                {"path": "b", "mode": "100644", "type": "blob", "sha": original_blob}
            ]
        })
    );
    assert_eq!(payload("/git/commits")["parents"], json!([head]));
    assert_eq!(
        payload("/git/refs/heads/main"),
        json!({"sha": next, "force": false})
    );
    assert!(transport.responses.lock().unwrap().is_empty());
}

#[test]
fn detects_sha1_or_sha256_even_when_no_ref_exists() {
    for (algorithm, format) in [
        ("sha1", GitObjectFormat::Sha1),
        ("sha256", GitObjectFormat::Sha256),
    ] {
        let (provider, _) = fixture(
            API,
            vec![
                response(200, json!({"hash_algorithm": algorithm})),
                response(404, json!({"message": "Not Found"})),
            ],
        );
        assert_eq!(provider.remote_revision().unwrap(), None);
        assert_eq!(provider.git_object_format(), Some(format));
    }
}

#[test]
fn missing_endpoint_uses_opaque_versions_only_when_repo_is_accessible() {
    let api = "https://ghe.example.com/api/v3/repos/owner/repo";
    let head = "a".repeat(40);
    let (legacy_provider, transport) = fixture(
        api,
        vec![
            response(404, json!({"message": "Not Found"})),
            response(200, json!({"id": 123})),
            response(200, json!({"object": {"sha": head}})),
            response(200, json!({"object": {"sha": head}})),
        ],
    );
    legacy_provider.probe_remote_revision().unwrap();
    assert_eq!(
        legacy_provider.remote_revision().unwrap().as_deref(),
        Some(head.as_str())
    );
    assert_eq!(legacy_provider.git_object_format(), None);
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].url, format!("{api}/hash-algorithm"));
    assert_eq!(requests[1].url, api);
    assert!(requests[0]
        .headers
        .iter()
        .any(|(key, value)| key == "Authorization" && value == "Bearer test-token"));
}

#[test]
fn format_probe_errors_are_reported_not_cached_as_legacy() {
    let (provider, transport) = fixture(
        API,
        vec![
            response(401, json!({"message": "Bad credentials"})),
            response(403, json!({"message": "Resource not accessible"})),
            Err(TransportError::new("network", "test timeout".to_string())),
            response(404, json!({"message": "Not Found"})),
            response(404, json!({"message": "Not Found"})),
            response(200, json!({"hash_algorithm": "sha512"})),
            response(200, json!({"hash_algorithm": "sha256"})),
            response(404, json!({"message": "Not Found"})),
        ],
    );
    assert!(matches!(
        provider.remote_revision(),
        Err(ProviderError::AuthFailed { .. })
    ));
    assert!(matches!(
        provider.remote_revision(),
        Err(ProviderError::PermissionDenied { .. })
    ));
    assert!(matches!(
        provider.remote_revision(),
        Err(ProviderError::Network { .. })
    ));
    assert!(matches!(
        provider.remote_revision(),
        Err(ProviderError::NotFound { .. })
    ));
    assert!(matches!(
        provider.remote_revision(),
        Err(ProviderError::Other { .. })
    ));
    assert_eq!(provider.git_object_format(), None);
    assert_eq!(provider.remote_revision().unwrap(), None);
    assert_eq!(provider.git_object_format(), Some(GitObjectFormat::Sha256));
    assert!(transport.responses.lock().unwrap().is_empty());
}

const TREE: &str = r#"{"truncated":false,"tree":[
    {"path":"groups/a/manifest","type":"blob","sha":"one"},
    {"path":"groups/ab/other","type":"blob","sha":"two"},
    {"path":"groups/b/data","type":"blob","sha":"three"},
    {"path":"groups/b","type":"tree","sha":"dir"}]}"#;

struct TreeTransport(Mutex<VecDeque<&'static str>>);

impl SyncTransport for TreeTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        assert!(request.url.contains("/git/trees/"));
        let body = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| TransportError::new("test", "unexpected second request".into()))?;
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        })
    }
}

fn provider(responses: Vec<&'static str>) -> GitHubProvider {
    GitHubProvider::new(
        GitHubRuntimeConfig {
            api_base_url: "https://example.test/repos/synthetic/workspace".into(),
            token: String::new(),
            branch: "main".into(),
            remote_url: String::new(),
            username: String::new(),
        },
        Arc::new(TreeTransport(Mutex::new(responses.into()))),
    )
}

#[test]
fn all_target_prefixes_share_one_frozen_tree_request() {
    let p = provider(vec![TREE]);
    p.freeze_revision("frozen");
    assert_eq!(p.list("groups/a").unwrap()[0].path, "manifest");
    assert_eq!(p.list("groups/b").unwrap()[0].path, "data");
    assert!(p.list("nonexistent").unwrap().is_empty());
    assert_eq!(p.list("").unwrap().len(), 3);
    assert_eq!(p.network_metrics().request_count, 1);
}

#[test]
fn http_elapsed_accounts_for_failures_but_not_cached_reads() {
    let p = provider(vec![TREE]);
    p.set_operation_id(Some("first"));
    assert_eq!(p.network_metrics().http_execute_us, None);
    p.freeze_revision("frozen");
    assert_eq!(p.list("groups/a").unwrap().len(), 1);
    let after_network = p.network_metrics();
    assert!(after_network.http_execute_us.is_some());
    assert_eq!(after_network.request_count, 1);

    assert_eq!(p.list("groups/b").unwrap().len(), 1);
    assert_eq!(p.network_metrics(), after_network);

    p.set_operation_id(Some("second"));
    assert_eq!(p.network_metrics().http_execute_us, None);
    assert_eq!(p.network_metrics().request_count, 0);
    let p = provider(Vec::new());
    assert!(p.list("").is_err());
    assert!(p.network_metrics().http_execute_us.is_some());
    assert_eq!(p.network_metrics().request_count, 1);
}

#[test]
fn branch_lookup_stays_live_and_truncated_tree_does_not_poison_cache() {
    let p = provider(vec![TREE, r#"{"truncated":true,"tree":[]}"#, TREE]);
    assert_eq!(p.list("groups/a").unwrap().len(), 1);
    p.freeze_revision("frozen");
    assert!(p.list("groups/a").is_err());
    assert_eq!(p.list("groups/b").unwrap().len(), 1);
    assert_eq!(p.list("").unwrap().len(), 3);
    assert_eq!(p.network_metrics().request_count, 3);
}

fn manifest_response(content: &[u8], oid: &str) -> Result<HttpResponse, TransportError> {
    use base64::Engine as _;
    response(
        200,
        json!({"content": base64::engine::general_purpose::STANDARD.encode(content), "sha": oid}),
    )
}

#[test]
fn manifest_root_cache_rereads_existing_and_missing_entries_after_rollback() {
    const ADDED: &str = "added/app-meta/sync/manifest/root.json";
    const REMOVED: &str = "removed/app-meta/sync/manifest/root.json";
    let storage = tempfile::tempdir().unwrap();
    let newer = "b".repeat(40);
    let older = "a".repeat(40);
    let newer_oid = "c".repeat(40);
    let older_oid = "d".repeat(40);

    let (provider, _) = fixture(
        API,
        vec![
            manifest_response(b"newly added root", &newer_oid),
            response(404, json!({})),
        ],
    );
    let provider = provider.with_manifest_cache(storage.path());
    provider.freeze_revision(&newer);
    assert!(provider.read(ADDED).unwrap().is_some());
    assert!(provider.read(REMOVED).unwrap().is_none());
    drop(provider);

    let (provider, transport) = fixture(
        API,
        vec![
            response(
                200,
                json!({"status": "behind", "merge_base_commit": {"sha": older}, "files": []}),
            ),
            response(404, json!({})),
            manifest_response(b"restored root", &older_oid),
        ],
    );
    let provider = provider.with_manifest_cache(storage.path());
    provider.freeze_revision(&older);
    assert!(provider.read(ADDED).unwrap().is_none());
    assert_eq!(
        provider.read(REMOVED).unwrap().unwrap().content,
        b"restored root"
    );

    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].url, format!("{API}/compare/{newer}...{older}"));
    assert_eq!(
        requests[1].url,
        format!("{API}/contents/{ADDED}?ref={older}")
    );
    assert_eq!(
        requests[2].url,
        format!("{API}/contents/{REMOVED}?ref={older}")
    );
}

#[test]
fn manifest_root_cache_keeps_unchanged_root_on_fast_forward() {
    const ROOT: &str = "workspace/app-meta/sync/manifest/root.json";
    let storage = tempfile::tempdir().unwrap();
    let older = "a".repeat(40);
    let newer = "b".repeat(40);
    let oid = "c".repeat(40);
    let (provider, _) = fixture(API, vec![manifest_response(b"unchanged root", &oid)]);
    let provider = provider.with_manifest_cache(storage.path());
    provider.freeze_revision(&older);
    assert!(provider.read(ROOT).unwrap().is_some());
    drop(provider);

    let (provider, transport) = fixture(
        API,
        vec![response(
            200,
            json!({
                "status": "ahead",
                "merge_base_commit": {"sha": older},
                "files": [{"filename": "unrelated.txt"}],
            }),
        )],
    );
    let provider = provider.with_manifest_cache(storage.path());
    provider.freeze_revision(&newer);
    assert_eq!(
        provider.read(ROOT).unwrap().unwrap().content,
        b"unchanged root"
    );
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, format!("{API}/compare/{older}...{newer}"));
}

#[test]
fn manifest_root_cache_ignores_legacy_index_for_the_same_revision() {
    const ROOT: &str = "workspace/app-meta/sync/manifest/root.json";
    let storage = tempfile::tempdir().unwrap();
    let revision = "a".repeat(40);
    let oid = "c".repeat(40);
    let (provider, transport) = fixture(API, vec![manifest_response(b"actual root", &oid)]);
    let provider = provider.with_manifest_cache(storage.path());
    let dir = provider.manifest_cache.as_ref().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    let legacy = ManifestRootCache {
        revision: revision.clone(),
        roots: BTreeMap::from([(ROOT.to_string(), None)]),
    };
    std::fs::write(
        dir.join("roots.local.json"),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();

    provider.freeze_revision(&revision);
    assert_eq!(
        provider.read(ROOT).unwrap().unwrap().content,
        b"actual root"
    );
    let requests = transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        format!("{API}/contents/{ROOT}?ref={revision}")
    );
}

#[test]
fn warm_manifest_cache_skips_150_unchanged_objects_and_fetches_only_the_changed_one() {
    let storage = tempfile::tempdir().unwrap();

    for (format, algorithm, head_len) in [
        (GitObjectFormat::Sha1, "sha1", 40),
        (GitObjectFormat::Sha256, "sha256", 64),
    ] {
        let paths: Vec<_> = (0..151)
            .map(|i| format!("projects/p{i}/app-meta/sync/manifest/root.json"))
            .collect();
        let absent = "projects/deleted/app-meta/sync/manifest/root.json";
        let mk_round = |new: bool| {
            let head = if new { "b" } else { "a" }.repeat(head_len);
            let mut tree = Vec::new();
            let mut reads = Vec::new();
            for (i, path) in paths.iter().enumerate() {
                let changed = new && i == 150;
                let body = format!(r#"{{"synthetic_group":{i},"modified":{changed}}}"#);
                let oid = git_blob_oid(body.as_bytes(), format).unwrap();
                tree.push(json!({"path": path, "type": "blob", "sha": oid}));
                if !new || changed {
                    reads.push(manifest_response(body.as_bytes(), &oid));
                }
            }
            let mut replies = vec![
                response(200, json!({"hash_algorithm":algorithm})),
                response(200, json!({"object":{"sha":head}})),
                response(200, json!({"truncated":false,"tree":tree})),
            ];
            replies.extend(reads);
            let (provider, transport) = fixture(API, replies);
            (provider.with_manifest_cache(storage.path()), transport)
        };

        let (cold, _) = mk_round(false);
        cold.remote_revision().unwrap();
        assert_eq!(cold.list("projects").unwrap().len(), 151);
        for path in &paths {
            assert!(cold.read(path).unwrap().is_some());
        }
        assert_eq!(cold.network_metrics().request_count, 154);
        let old_version = cold.read(paths.last().unwrap()).unwrap().unwrap().version;
        let dir = cold.manifest_cache.clone().unwrap();
        assert!(dir.join(old_version.as_str()).exists());
        assert!(cold.read(absent).unwrap().is_none());
        assert_eq!(cold.network_metrics().request_count, 154);
        drop(cold);

        let (warm, transport) = mk_round(true);
        warm.remote_revision().unwrap();
        warm.list("projects").unwrap();
        for path in &paths {
            let bytes = warm.read(path).unwrap().unwrap().content;
            let manifest: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(manifest["modified"], path == paths.last().unwrap());
        }
        assert!(warm.read(absent).unwrap().is_none());
        assert!(!dir.join(old_version.as_str()).exists());
        assert_eq!(warm.network_metrics().request_count, 4);
        assert_eq!(
            transport
                .requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.url.contains("/contents/"))
                .count(),
            1
        );
    }
}

#[test]
fn damaged_cached_manifest_uses_the_network_and_non_manifest_objects_are_not_cached() {
    let storage = tempfile::tempdir().unwrap();
    let manifest = "projects/p/app-meta/sync/manifest/root.json";
    let chapter = "projects/p/volumes/v/chapters/chapter.md";
    let bytes = b"synthetic";
    let oid = git_blob_oid(bytes, GitObjectFormat::Sha1).unwrap();
    let (p, _) = fixture(
        API,
        vec![
            response(200, json!({"hash_algorithm":"sha1"})),
            response(200, json!({"object":{"sha":"a".repeat(40)}})),
            response(
                200,
                json!({"truncated":false,"tree":[
                    {"path":manifest,"type":"blob","sha":oid},
                    {"path":chapter,"type":"blob","sha":oid}
                ]}),
            ),
            manifest_response(bytes, &oid),
            manifest_response(bytes, &oid),
        ],
    );
    let p = p.with_manifest_cache(storage.path());
    let dir = p.manifest_cache.as_ref().unwrap();
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(&oid), b"corrupted").unwrap();
    p.remote_revision().unwrap();
    p.list("projects").unwrap();
    assert_eq!(p.read(manifest).unwrap().unwrap().content, bytes);
    assert_eq!(p.read(manifest).unwrap().unwrap().content, bytes);
    assert_eq!(p.read(chapter).unwrap().unwrap().content, bytes);
    assert_eq!(p.network_metrics().request_count, 5);
}

#[test]
fn sync_stages_large_stats_file_from_raw_contents_at_the_pinned_head() {
    use crate::sync::types::{AppDataGroup, ManifestFileRecord, SyncManifest, SyncTarget};

    let live = tempfile::tempdir().unwrap();
    let staging = tempfile::tempdir().unwrap();
    let target = SyncTarget::app_data_group(AppDataGroup::StatsDevice("test-device".into()));
    let path = "stats/events/test-device/2026-12-09.events.jsonl";
    let bytes = b"{\"synthetic_fixture\":true}\n".repeat(50_000);
    assert!(bytes.len() > 1_048_576);
    let head = "a".repeat(40);
    let oid = git_blob_oid(&bytes, GitObjectFormat::Sha1).unwrap();
    let manifest = SyncManifest {
        files: vec![ManifestFileRecord {
            path: path.into(),
            content_hash: crate::sync::hash::content_md5(&bytes),
            updated_at_ms: 1,
            deleted_at_ms: None,
            device_id: "test-device".into(),
            op: "upsert".into(),
            schema_version: 1,
        }],
    };
    let manifest = serde_json::to_vec(&manifest).unwrap();
    let (provider, transport) = fixture(
        API,
        vec![
            response(200, json!({"hash_algorithm": "sha1"})),
            response(200, json!({"object": {"sha": head}})),
            response(404, json!({})),
            manifest_response(&manifest, "manifest"),
            response(
                200,
                json!({"type":"file","encoding":"none","content":"","size":bytes.len(),"sha":oid}),
            ),
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: bytes.clone(),
            }),
        ],
    );
    provider.remote_revision().unwrap();
    let result = crate::sync::staging::download::stage_remote_changes(
        &provider,
        &target,
        live.path(),
        staging.path(),
    )
    .unwrap();
    assert_eq!(result.downloaded, [path]);
    assert_eq!(std::fs::read(staging.path().join(path)).unwrap(), bytes);
    let requests = transport.requests.lock().unwrap();
    let expected = format!("{API}/contents/{}?ref={head}", target.remote_path(path));
    assert_eq!(requests[4].url, expected);
    assert_eq!(requests[5].url, expected);
    assert!(requests[4]
        .headers
        .iter()
        .any(|(k, v)| k == "Accept" && v == "application/vnd.github.object+json"));
    assert!(requests[5]
        .headers
        .iter()
        .any(|(k, v)| k == "Accept" && v == "application/vnd.github.raw+json"));
}

#[test]
fn incomplete_contents_never_looks_like_a_real_empty_file() {
    let (provider, _) = fixture(
        API,
        vec![
            response(
                200,
                json!({"type":"file","encoding":"base64","size":0,"content":""}),
            ),
            response(200, json!({"type":"file","encoding":"base64","size":7})),
            response(200, json!({"type":"file","encoding":"none","size":7})),
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: vec![],
            }),
        ],
    );
    assert!(provider
        .read("genuine-empty")
        .unwrap()
        .unwrap()
        .content
        .is_empty());
    assert!(provider.read("missing-content").is_err());
    assert!(provider.read("truncated-raw").is_err());
}

#[test]
fn unchanged_ref_can_pin_the_round_without_a_second_head_request() {
    let original = "a".repeat(40);
    let newer = "b".repeat(40);
    let (provider, transport) = fixture(
        API,
        vec![
            response(200, json!({"hash_algorithm": "sha1"})),
            response(200, json!({"object": {"sha": original}})),
            response(200, json!({"object": {"sha": newer}})),
        ],
    );
    let confirmed = provider.probe_remote_revision().unwrap().unwrap();
    assert_eq!(confirmed, original);
    assert!(provider.warm_snapshot_from_cache(&confirmed));
    assert_eq!(provider.remote_revision().unwrap(), Some(original.clone()));
    assert_eq!(transport.requests.lock().unwrap().len(), 2);
    assert_eq!(provider.probe_remote_revision().unwrap(), Some(newer));
    assert_eq!(provider.remote_revision().unwrap(), Some(original));
    assert_eq!(transport.requests.lock().unwrap().len(), 3);
}

#[test]
fn complete_tree_is_reused_only_for_the_same_workspace_and_head() {
    let storage = tempfile::tempdir().unwrap();
    let separate = tempfile::tempdir().unwrap();
    let original = "a".repeat(40);
    let changed = "b".repeat(40);
    let tree = |file: &str| {
        response(
            200,
            json!({"truncated": false, "tree": [
                {"type": "blob", "path": file, "sha": "e".repeat(40)}
            ]}),
        )
    };
    let round = |root: &Path, head: &str, reply| {
        let mut replies = vec![
            response(200, json!({"hash_algorithm":"sha1"})),
            response(200, json!({"object":{"sha":head}})),
        ];
        replies.extend(reply);
        let (provider, _) = fixture(API, replies);
        let provider = provider.with_manifest_cache(root);
        assert_eq!(provider.remote_revision().unwrap().as_deref(), Some(head));
        provider
    };
    let first = round(storage.path(), &original, Some(tree("projects/p/a")));
    assert_eq!(first.list("projects/p").unwrap()[0].path, "a");
    assert_eq!(first.network_metrics().request_count, 3);
    drop(first);

    let reused = round(storage.path(), &original, None);
    assert_eq!(reused.list("projects/p").unwrap()[0].path, "a");
    assert_eq!(reused.network_metrics().request_count, 2);

    let new_head = round(storage.path(), &changed, Some(tree("projects/p/b")));
    assert_eq!(new_head.list("projects/p").unwrap()[0].path, "b");
    assert_eq!(new_head.network_metrics().request_count, 3);

    let other = round(separate.path(), &changed, Some(tree("projects/p/c")));
    assert_eq!(other.list("projects/p").unwrap()[0].path, "c");
    assert_eq!(other.network_metrics().request_count, 3);
}

#[test]
fn compare_truncation_falls_back_to_git_database_tree_diff() {
    let base = "a".repeat(64);
    let head = "b".repeat(64);
    let files: Vec<serde_json::Value> = (0..300)
        .map(|index| json!({"filename": format!("compare/{index}.json")}))
        .collect();
    let (provider, transport) = fixture(
        API,
        vec![
            response(200, json!({"hash_algorithm": "sha256"})),
            response(200, json!({
                "merge_base_commit": {"sha": base},
                "files": files
            })),
            response(200, json!({"tree": {"sha": "tree-base"}})),
            response(200, json!({"tree": {"sha": "tree-head"}})),
            response(200, json!({
                "tree": [
                    {"path": "keep", "type": "blob", "sha": "same"},
                    {"path": "changed", "type": "blob", "sha": "old"},
                    {"path": "deleted", "type": "blob", "sha": "gone"},
                    {"path": "dir", "type": "tree", "sha": "dir-old"}
                ],
                "truncated": false
            })),
            response(200, json!({
                "tree": [
                    {"path": "keep", "type": "blob", "sha": "same"},
                    {"path": "changed", "type": "blob", "sha": "new"},
                    {"path": "added", "type": "blob", "sha": "born"},
                    {"path": "dir", "type": "tree", "sha": "dir-new"}
                ],
                "truncated": false
            })),
            response(200, json!({
                "tree": [
                    {"path": "nested.json", "type": "blob", "sha": "nested-old"}
                ],
                "truncated": false
            })),
            response(200, json!({
                "tree": [
                    {"path": "nested.json", "type": "blob", "sha": "nested-new"}
                ],
                "truncated": false
            })),
        ],
    );
    provider.warm_snapshot_from_cache(&head);
    let changed = provider.changed_paths_since(&base).unwrap().unwrap();
    assert_eq!(
        changed,
        vec!["added", "changed", "deleted", "dir/nested.json"]
    );
    assert_eq!(transport.requests.lock().unwrap().len(), 8);
}
