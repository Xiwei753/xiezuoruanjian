#![allow(clippy::doc_lazy_continuation)]
#![allow(dead_code)] // 集成测试常量按用例裁剪后可能未用。
//! The Qt sync worker opens a different Core instance from the settings page.
//! The saved profile is then passed by value to diagnostics, preview or sync.
#![allow(clippy::unwrap_used)]

use tempfile::tempdir;
use writer_core::api::types::{ProviderConfigDto, ProviderSecretsDto};
use writer_core::api::WriterCoreApi;

#[test]
fn sync_run_keeps_its_endpoint_and_credential_after_another_instance_saves() {
    let dir = tempdir().unwrap();
    let data_root = dir.path().to_string_lossy().to_string();
    let projects_root = dir.path().join("projects").to_string_lossy().to_string();
    let settings = WriterCoreApi::new(data_root.clone(), projects_root.clone());
    let worker = WriterCoreApi::new(data_root, projects_root);

    let endpoint = |host| ProviderConfigDto::GitHttps {
        remote_url: format!("https://{host}/fixture.git"),
        branch: "main".to_string(),
        username: String::new(),
    };
    let credential = |secret: &str| ProviderSecretsDto::GitHttps {
        secret: secret.to_string(),
    };
    settings
        .update_sync_profile(
            |config| {
                config.enabled = true;
                config.active_provider = "git_https".to_string();
                config.provider_config = Some(endpoint("old.example.test"));
            },
            Some("old-fixture-credential".to_string()),
        )
        .unwrap();
    let mut in_flight = worker.load_sync_run_profile().unwrap();
    in_flight.set_network_permissions(true, true);

    settings
        .update_sync_profile(
            |config| config.provider_config = Some(endpoint("new.example.test")),
            Some("new-fixture-credential".to_string()),
        )
        .unwrap();

    let (first, first_secrets) = in_flight.into_settings();
    assert_eq!(first.provider_config, Some(endpoint("old.example.test")));
    assert_eq!(
        first_secrets.provider_secrets,
        Some(credential("old-fixture-credential"))
    );
    assert!(first.has_network_permission && first.has_network_state_permission);

    let (next, next_secrets) = worker.load_sync_run_profile().unwrap().into_settings();
    assert_eq!(next.provider_config, Some(endpoint("new.example.test")));
    assert_eq!(
        next_secrets.provider_secrets,
        Some(credential("new-fixture-credential"))
    );
}
