#![cfg(test)]

use std::collections::VecDeque;

use serde_json::json;
use writer_platform_api::{HttpRequest, HttpResponse, TransportError};

use super::*;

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
    let new_blob = "f".repeat(64);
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
            response(201, json!({"sha": new_blob})),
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
    assert_eq!(result.path_versions["a"].as_str(), new_blob);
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
                {"path": "a", "mode": "100644", "type": "blob", "sha": new_blob},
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
fn branch_lookup_stays_live_and_truncated_tree_does_not_poison_cache() {
    let p = provider(vec![TREE, r#"{"truncated":true,"tree":[]}"#, TREE]);
    assert_eq!(p.list("groups/a").unwrap().len(), 1);
    p.freeze_revision("frozen");
    assert!(p.list("groups/a").is_err());
    assert_eq!(p.list("groups/b").unwrap().len(), 1);
    assert_eq!(p.list("").unwrap().len(), 3);
    assert_eq!(p.network_metrics().request_count, 3);
}
