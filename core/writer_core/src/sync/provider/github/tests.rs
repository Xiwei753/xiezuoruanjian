use std::collections::VecDeque;
use std::sync::Mutex;

use writer_platform_api::{HttpRequest, HttpResponse, TransportError};

use super::*;

const TREE: &str = r#"{"truncated":false,"tree":[
    {"path":"groups/a/manifest","type":"blob","sha":"one"},
    {"path":"groups/ab/other","type":"blob","sha":"two"},
    {"path":"groups/b/data","type":"blob","sha":"three"},
    {"path":"groups/b","type":"tree","sha":"dir"}]}"#;

struct TreeTransport(Mutex<VecDeque<&'static str>>);

impl SyncTransport for TreeTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        assert!(request.url.contains("/git/trees/"));
        let body = self.0.lock().unwrap().pop_front()
            .ok_or_else(|| TransportError::new("test", "unexpected second request".into()))?;
        Ok(HttpResponse { status: 200, headers: Vec::new(), body: body.as_bytes().to_vec() })
    }
}

fn provider(responses: Vec<&'static str>) -> GitHubProvider {
    GitHubProvider::new(
        GitHubRuntimeConfig {
            api_base_url: "https://example.test/repos/synthetic/workspace".into(),
            token: String::new(), branch: "main".into(),
            remote_url: String::new(), username: String::new(),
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
