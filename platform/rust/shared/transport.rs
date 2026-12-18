//! Linux、Windows 和 HarmonyOS 共用的同步 HTTP 传输实现。
//!
//! 基于 `reqwest` 阻塞客户端提供 `SyncTransport` 实现，仅在 `github-api`
//! feature 启用时编译。仅接受 `https://` 请求，避免凭据经明文 HTTP 发出。

#[cfg(feature = "github-api")]
use writer_platform_api::{HttpRequest, HttpResponse, SyncTransport, TransportError};

#[cfg(feature = "github-api")]
pub struct ReqwestSyncTransport {
    client: reqwest::blocking::Client,
}

#[cfg(feature = "github-api")]
impl ReqwestSyncTransport {
    pub fn new() -> Result<Self, TransportError> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("WriterApp/1.0")
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|_| TransportError::new("init", "Failed to build HTTP client".into()))?;
        Ok(Self { client })
    }
}

#[cfg(feature = "github-api")]
fn is_https_url(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

#[cfg(feature = "github-api")]
impl SyncTransport for ReqwestSyncTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        if !is_https_url(&request.url) {
            return Err(TransportError::new(
                "insecure_url",
                "Only https:// URLs are allowed".into(),
            ));
        }
        let mut req = match request.method.as_str() {
            "GET" => self.client.get(&request.url),
            "PUT" => self.client.put(&request.url),
            "DELETE" => self.client.delete(&request.url),
            "POST" => self.client.post(&request.url),
            "PATCH" => self.client.patch(&request.url),
            "HEAD" => self.client.head(&request.url),
            _ => {
                return Err(TransportError::new(
                    "invalid_method",
                    format!("Unsupported HTTP method: {}", request.method),
                ));
            }
        };

        for (key, value) in &request.headers {
            req = req.header(key.as_str(), value.as_str());
        }

        if let Some(body) = request.body {
            req = req.body(body);
        }

        let resp = req.send().map_err(classify_request_error)?;

        let status = resp.status().as_u16();
        let headers: Vec<(String, String)> = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
            .collect();
        let body = resp.bytes().map_err(|_| {
            TransportError::new("response_read", "Failed to read response body".into())
        })?;
        Ok(HttpResponse {
            status,
            headers,
            body: body.to_vec(),
        })
    }
}

#[cfg(feature = "github-api")]
fn classify_request_error(error: reqwest::Error) -> TransportError {
    use std::error::Error;

    let (category, detail) = if error.is_timeout() {
        ("timeout", "HTTP request timed out")
    } else if error.is_connect() {
        classify_connection_cause(error.source())
    } else {
        ("network", "HTTP request failed before response headers")
    };
    // 只传递固定故障类型。URL、代理地址、请求头与原始错误链不进入同步报告。
    TransportError::new(category, detail.to_owned())
}

#[cfg(feature = "github-api")]
fn classify_connection_cause(
    mut cause: Option<&(dyn std::error::Error + 'static)>,
) -> (&'static str, &'static str) {
    use std::io::ErrorKind;

    while let Some(error) = cause {
        // hyper-util 的连接器为解析器错误附加这一固定阶段标签。
        // 应先识别该层，再检查解析器内部的 I/O，避免把 DNS 服务器拒绝误判为 HTTPS 被拒。
        if error.to_string() == "dns error" {
            return ("dns_failed", "DNS lookup failed");
        }
        if let Some(io_error) = error.downcast_ref::<std::io::Error>() {
            let reason = match io_error.kind() {
                ErrorKind::ConnectionRefused => Some(("connect_refused", "Connection refused")),
                ErrorKind::ConnectionReset => Some(("connect_reset", "Connection reset")),
                ErrorKind::ConnectionAborted => Some(("connect_aborted", "Connection aborted")),
                ErrorKind::PermissionDenied => {
                    Some(("connect_permission_denied", "Connection denied by system"))
                }
                ErrorKind::NetworkUnreachable => {
                    Some(("network_unreachable", "Network unreachable"))
                }
                ErrorKind::HostUnreachable => Some(("host_unreachable", "Host unreachable")),
                ErrorKind::TimedOut => Some(("timeout", "Connection timed out")),
                _ => None,
            };
            if let Some(reason) = reason {
                return reason;
            }
        }
        cause = error.source();
    }
    ("connect_failed", "Connection could not be established")
}

#[cfg(feature = "github-api")]
pub fn create_sync_transport() -> Result<Box<dyn SyncTransport>, TransportError> {
    let transport = ReqwestSyncTransport::new()?;
    Ok(Box::new(transport))
}

#[cfg(all(test, feature = "github-api"))]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn transport_diagnostics_never_guess_dns_or_include_addresses() {
        let refused = Error::new(ErrorKind::ConnectionRefused, "private proxy address");
        assert_eq!(
            classify_connection_cause(Some(&refused)),
            ("connect_refused", "Connection refused")
        );
        let unknown = Error::other("private repository URL");
        assert_eq!(
            classify_connection_cause(Some(&unknown)),
            ("connect_failed", "Connection could not be established")
        );
    }

    #[test]
    fn transport_diagnostics_distinguish_dns_lookup_from_socket_failure() {
        use reqwest::dns::{Name, Resolve, Resolving};

        struct FailingResolver;
        impl Resolve for FailingResolver {
            fn resolve(&self, _: Name) -> Resolving {
                Box::pin(async {
                    Err(Error::new(ErrorKind::ConnectionRefused, "private resolver address").into())
                })
            }
        }

        let transport = ReqwestSyncTransport {
            client: reqwest::blocking::Client::builder()
                .no_proxy()
                .dns_resolver(std::sync::Arc::new(FailingResolver))
                .build()
                .unwrap(),
        };
        let err = transport
            .execute(HttpRequest {
                method: "GET".into(),
                url: "https://private-repo.example/".into(),
                headers: vec![],
                body: None,
            })
            .unwrap_err();
        assert_eq!(err.category, "dns_failed");
        assert_eq!(err.message, "DNS lookup failed");
    }

    #[test]
    fn transport_diagnostics_match_actual_refused_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let transport = ReqwestSyncTransport {
            client: reqwest::blocking::Client::builder()
                .no_proxy()
                .build()
                .unwrap(),
        };
        let err = transport
            .execute(HttpRequest {
                method: "GET".into(),
                url: format!("https://{addr}/private-repo"),
                headers: vec![("Authorization".into(), "test-token".into())],
                body: None,
            })
            .unwrap_err();
        assert_eq!(err.category, "connect_refused");
        assert_eq!(err.message, "Connection refused");
    }

    #[test]
    fn transport_accepts_only_https_urls() {
        assert!(is_https_url("https://github.com/owner/repo"));
        assert!(is_https_url("HTTPS://github.com/owner/repo"));
        assert!(!is_https_url("http://github.com/owner/repo"));
        assert!(!is_https_url("https:/github.com/owner/repo"));

        let transport = ReqwestSyncTransport::new().unwrap();
        let err = transport
            .execute(HttpRequest {
                method: "GET".into(),
                url: "ftp://example.invalid/repo".into(),
                headers: vec![],
                body: None,
            })
            .unwrap_err();
        assert_eq!(err.category, "insecure_url");
        assert_eq!(err.message, "Only https:// URLs are allowed");
    }
}
