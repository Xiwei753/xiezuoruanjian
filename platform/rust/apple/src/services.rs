//! Apple 平台服务解析与注册。
//!
//! 通过 `ctor` 在库加载时注册 `PlatformServicesResolver`，供 Core 的
//! `open_app_service_with_secure_storage` / `open_app_service_with_init`
//! 注入配置存储和同步 HTTP 传输工厂。安全存储由 Swift 侧通过
//! `SecureStorageProvider` callback 注入 Keychain 实现。

use std::sync::OnceLock;

use writer_platform_api::{
    register_platform_services_resolver, FileConfigStore, NetworkState, PlatformInit,
    PlatformServices, PlatformServicesResolver, SyncTransport, TransportError,
};

#[cfg(feature = "github-api")]
use super::transport::ReqwestSyncTransport;

struct ApplePlatformServicesResolver;

impl PlatformServicesResolver for ApplePlatformServicesResolver {
    fn resolve(&self, init: &PlatformInit, network_state: &NetworkState) -> PlatformServices {
        create_platform_services(init.clone(), network_state.clone())
    }
}

static APPLE_RESOLVER_REGISTERED: OnceLock<()> = OnceLock::new();

pub fn ensure_apple_resolver_registered() {
    APPLE_RESOLVER_REGISTERED.get_or_init(|| {
        register_platform_services_resolver(Box::new(ApplePlatformServicesResolver));
    });
}

#[::ctor::ctor]
fn auto_register_apple_resolver() {
    ensure_apple_resolver_registered();
}

/// 组装 Apple 平台的 `PlatformServices`。
///
/// - `ConfigStore`：Core 私有数据目录下的 `config/`
/// - `SecureStorage`：保持 `None`；Swift 侧 Keychain 实现经 UniFFI callback 注入
/// - `NetworkState`：由 Swift 侧传入的当前网络状态
/// - `SyncTransportFactory`：仅 `github-api` feature 启用时提供 HTTPS 传输
pub fn create_platform_services(
    platform_init: PlatformInit,
    network_state: NetworkState,
) -> PlatformServices {
    let config_dir = platform_init.app_data_dir.join("config");

    let config_store: Option<Box<dyn writer_platform_api::ConfigStore>> =
        Some(Box::new(FileConfigStore::new(config_dir)));

    #[cfg(feature = "github-api")]
    let sync_transport_factory: Option<writer_platform_api::SyncTransportFactory> = {
        let factory: writer_platform_api::SyncTransportFactory =
            std::sync::Arc::new(|| -> Result<Box<dyn SyncTransport>, TransportError> {
                ReqwestSyncTransport::new().map(|t| Box::new(t) as Box<dyn SyncTransport>)
            });
        Some(factory)
    };
    #[cfg(not(feature = "github-api"))]
    let sync_transport_factory: Option<writer_platform_api::SyncTransportFactory> = None;

    PlatformServices {
        init: platform_init,
        config_store,
        secure_storage: None,
        network_state: Some(network_state),
        sync_transport_factory,
    }
}
