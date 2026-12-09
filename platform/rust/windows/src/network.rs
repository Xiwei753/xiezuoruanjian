//! Windows 网络状态探测与缓存。
//!
//! 使用 Windows Network List Manager COM 接口获取真实联网状态和计费信息。
//! COM 生命周期通过 RAII guard 管理，查询失败时保留缓存值而非伪造状态。

use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Networking::NetworkListManager::{
    NLM_CONNECTION_COST_UNKNOWN, NLM_CONNECTION_COST_UNRESTRICTED,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};
use writer_platform_api::NetworkState;

static CACHED_NETWORK_STATE: OnceLock<Mutex<NetworkState>> = OnceLock::new();

fn get_or_init_cache() -> &'static Mutex<NetworkState> {
    CACHED_NETWORK_STATE.get_or_init(|| Mutex::new(NetworkState::default()))
}

pub(crate) fn cache_network_state(state: &NetworkState) {
    if let Ok(mut guard) = get_or_init_cache().lock() {
        *guard = state.clone();
    }
}

pub fn get_cached_network_state() -> NetworkState {
    CACHED_NETWORK_STATE
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn refresh_network_state() -> NetworkState {
    detect_network_state()
}

pub(crate) fn detect_network_state() -> NetworkState {
    let proxy_url = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("https_proxy"))
        .or_else(|_| std::env::var("HTTP_PROXY"))
        .or_else(|_| std::env::var("http_proxy"))
        .ok();

    let (proxy_host, proxy_port) = proxy_url
        .as_deref()
        .map(parse_proxy)
        .unwrap_or((None, None));

    match query_network_status() {
        Ok((is_connected, is_metered)) => {
            let state = NetworkState {
                is_connected,
                is_metered: is_metered.unwrap_or_else(|| get_cached_network_state().is_metered),
                proxy_host,
                proxy_port,
            };
            cache_network_state(&state);
            state
        }
        Err(_) => {
            let cached = get_cached_network_state();
            NetworkState {
                is_connected: cached.is_connected,
                is_metered: cached.is_metered,
                proxy_host,
                proxy_port,
            }
        }
    }
}

struct ComGuard;

impl ComGuard {
    fn initialize() -> windows::core::Result<Self> {
        match Self::initialize_with(COINIT_MULTITHREADED) {
            Err(err) if err.code() == RPC_E_CHANGED_MODE => {
                Self::initialize_with(COINIT_APARTMENTTHREADED)
            }
            result => result,
        }
    }

    fn initialize_with(model: COINIT) -> windows::core::Result<Self> {
        // SAFETY: None supplies the required null reserved pointer. A successful
        // call, including S_FALSE, is paired with Drop on this same thread.
        unsafe { CoInitializeEx(None, model) }.ok()?;
        Ok(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: the private guard remains on the calling thread, after its
        // COM interface locals are dropped. Construction records one successful init.
        unsafe { CoUninitialize() };
    }
}

fn query_network_status() -> Result<(bool, Option<bool>), ()> {
    use windows::core::Interface;
    use windows::Win32::Networking::NetworkListManager::{
        INetworkCostManager, INetworkListManager, NetworkListManager,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    let _com_guard = ComGuard::initialize().map_err(|_| ())?;

    // SAFETY: COM is initialized on this thread, the CLSID is static, and None
    // disables aggregation. The returned interface is dropped before the guard.
    let manager: INetworkListManager =
        unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL) }.map_err(|_| ())?;

    // SAFETY: the interface remains live on its COM thread for the whole call.
    let is_connected = unsafe { manager.IsConnectedToInternet() }
        .map(|v| v.as_bool())
        .map_err(|_| ())?;

    let is_metered = manager
        .cast::<INetworkCostManager>()
        .ok()
        .and_then(|cost_manager| {
            let mut cost_raw: u32 = 0;
            // SAFETY: cost_raw is writable until return; a null destination asks
            // NLM for the preferred machine-wide Internet connection.
            unsafe { cost_manager.GetCost(&mut cost_raw, std::ptr::null()) }.ok()?;
            metered_from_cost(cost_raw)
        });

    Ok((is_connected, is_metered))
}

fn metered_from_cost(cost: u32) -> Option<bool> {
    let unknown = NLM_CONNECTION_COST_UNKNOWN.0 as u32;
    let unrestricted = NLM_CONNECTION_COST_UNRESTRICTED.0 as u32;
    (cost != unknown).then_some(cost & unrestricted == 0)
}

fn parse_proxy(url_str: &str) -> (Option<String>, Option<u16>) {
    let parsed = match url::Url::parse(url_str) {
        Ok(u) => u,
        Err(_) => return (None, None),
    };

    let host = parsed.host_str().map(|h| h.to_string());
    let port = parsed.port();

    (host, port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Networking::NetworkListManager::{
        NLM_CONNECTION_COST_FIXED, NLM_CONNECTION_COST_VARIABLE,
    };

    #[test]
    fn distinguishes_unknown_from_metered_and_unmetered_cost() {
        assert_eq!(
            metered_from_cost(NLM_CONNECTION_COST_UNKNOWN.0 as u32),
            None
        );
        assert_eq!(
            metered_from_cost(NLM_CONNECTION_COST_UNRESTRICTED.0 as u32),
            Some(false),
        );
        assert_eq!(
            metered_from_cost(NLM_CONNECTION_COST_FIXED.0 as u32),
            Some(true)
        );
        assert_eq!(
            metered_from_cost(NLM_CONNECTION_COST_VARIABLE.0 as u32),
            Some(true)
        );
    }

    #[test]
    fn accepts_existing_sta_without_releasing_its_owner() {
        std::thread::spawn(|| {
            let owner = ComGuard::initialize_with(COINIT_APARTMENTTHREADED).unwrap();
            drop(ComGuard::initialize().unwrap());
            let result = ComGuard::initialize_with(COINIT_MULTITHREADED);
            assert_eq!(result.err().map(|err| err.code()), Some(RPC_E_CHANGED_MODE));
            drop(owner);
        })
        .join()
        .unwrap();
    }
}
