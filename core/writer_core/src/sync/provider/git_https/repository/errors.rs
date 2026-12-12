//! git 错误分类与映射。

use super::*;

/// 是否进入 GitHub API 后备；证书、认证、HTTP 状态和本地 Git 错误保持独立。
pub(crate) fn map_git_error(err: git2::Error, operation: &'static str) -> ProviderError {
    let raw_message = err.message().to_string();
    let code = err.code();
    let class = err.class();
    let mapped = classify_git_error(operation, &raw_message, code, class);
    // 只记录错误码/类别/稳定原因码、错误文本提示和消息类型，
    // 不落 URL、Token、文件路径、证书内容或原始报文。
    log::warn!(
        "sync.git_error: operation={} git_error_code={:?} git_error_class={:?} reason_code={} tls_message_hint={} message_kind={}",
        operation,
        code,
        class,
        mapped.stable_code(),
        tls_message_hint(&raw_message),
        message_kind(&raw_message)
    );
    mapped
}

pub(crate) fn classify_git_error(
    operation: &str,
    raw_message: &str,
    code: ErrorCode,
    class: ErrorClass,
) -> ProviderError {
    let message = format!("{operation}: {raw_message}");

    // 证书校验失败可能被 libgit2 报成 `Certificate` code，也可能落在
    // `Http`/`Net`/`Ssl` 或泛型 class/code 中。必须在任何 class 和网络
    // 关键词判断之前识别，否则 `certificate verify failed during TLS
    // handshake` 这类文本会被 `handshake` 等泛关键词误判为网络不可达，
    // 从而错误触发 GitHub API 后备。
    if code == ErrorCode::Certificate {
        return classify_tls_verification_error(&message, raw_message).unwrap_or_else(|| {
            ProviderError::TlsCertificateInvalid {
                reason: format!("TLS certificate verification failed: {message}"),
            }
        });
    }
    if let Some(error) = classify_tls_verification_error(&message, raw_message) {
        return error;
    }

    // 明确的 HTTP 认证/权限/状态错误也先于连接不可达判断。`Http` class
    // 必然检查；其他 class 只有文本包含明确 HTTP 语义时才检查，避免把
    // 本地 Git 错误里的普通词或 OID 数字误当成 HTTP 状态。
    if class == ErrorClass::Http || has_explicit_http_status(raw_message) {
        let mapped = classify_http_error(&message, code);
        if !matches!(mapped, ProviderError::Other { .. }) {
            return mapped;
        }
    }

    match code {
        ErrorCode::Timeout | ErrorCode::Eof => {
            return ProviderError::Network { reason: message };
        }
        ErrorCode::Auth => {
            return ProviderError::AuthFailed { reason: message };
        }
        ErrorCode::NotFastForward => {
            return ProviderError::PreconditionFailed {
                path: operation.to_string(),
                reason: raw_message.to_string(),
            };
        }
        _ => {}
    }

    // libgit2 can return GIT_ERROR without setting git_error_last(). Match the
    // exact empty-diagnostic sentinel, only while opening a remote connection.
    if operation == "connect_auth"
        && code == ErrorCode::GenericError
        && class == ErrorClass::None
        && matches!(raw_message, "no error" | "an unknown git error occurred")
    {
        return ProviderError::ConnectWithoutDiagnostic;
    }

    // Issue #1011：网络操作在 TLS/套接字读写时被信号打断（EINTR）时，
    // libgit2/OpenSSL 可能没有对应错误码，只把错误归到 `Net`/`Ssl`/`Http`
    // class；真机日志里同一文本也可能落到 `Os`。此时在一个已经出错的会话上
    // 原样重放没有意义，也不能落进 `Other` 静默收尾；识别为 `Network`，让
    // 整轮同步重新建立 Provider 并重新读取远端。只接受明确的
    // `Interrupted system call`/`EINTR` 文本，且限定在网络操作，避免把证书、
    // 认证或本地 Git 读写中断误报为网络故障。`Os` 必须同时具备 SSL/TLS 与
    // socket/system-call failure 语义，普通本地文件 IO 仍走 `Other`。
    let interrupted_transport_class =
        matches!(class, ErrorClass::Net | ErrorClass::Ssl | ErrorClass::Http)
            || (class == ErrorClass::Os && is_ssl_syscall_failure(raw_message));
    if is_interruptible_network_operation(operation)
        && is_transport_interrupted(raw_message)
        && interrupted_transport_class
    {
        return ProviderError::Network {
            reason: format!("transport interrupted: {message}"),
        };
    }

    match class {
        // `ErrorClass::Net` 是 libgit2 对连接层的明确分类；证书和 HTTP
        // 失败已在上面优先排除，此处才允许直接进入 GitHub API 后备。
        ErrorClass::Net => ProviderError::Network { reason: message },
        // 未命中证书文本的 SSL/握手错误性质不明，不能凭 `handshake`、
        // `ssl connect error` 等泛关键词触发 REST 后备。只有明确出现
        // 连接拒绝/超时/重置/EOF 等传输失败时才归为 Network。
        //
        // 注意：libgit2 的 OpenSSL 封装会把 SSL_ERROR_NONE、ZERO_RETURN 及
        // 其它未单独分支的返回值统一写成 `SSL error: unknown error`；
        // `git2::Error` 不暴露 `SSL_get_error` 的具体分支，文本也无法反推出
        // 真实失败阶段，因此保持 Other，不能误报证书错误或网络不可达。
        ErrorClass::Ssl => {
            if is_network_transport_error(raw_message) {
                ProviderError::Network {
                    reason: format!("TLS transport error: {message}"),
                }
            } else {
                ProviderError::Other { reason: message }
            }
        }
        ErrorClass::Http => {
            // 状态码/认证错误已在上面返回；这里只处理无法识别状态码的
            // HTTP 错误，并且只有明确传输失败文本才转为 Network。
            if is_network_transport_error(raw_message) {
                ProviderError::Network { reason: message }
            } else {
                ProviderError::Other { reason: message }
            }
        }
        ErrorClass::Reference if code == ErrorCode::NotFound => ProviderError::NotFound {
            path: operation.to_string(),
        },
        _ => {
            if is_network_transport_error(raw_message) {
                ProviderError::Network { reason: message }
            } else {
                ProviderError::Other { reason: message }
            }
        }
    }
}

/// 按 OpenSSL/libgit2 的错误文本区分 CA 信任源缺失与证书链/主机名校验失败。
///
/// 返回 `None` 表示文本没有明确证书校验语义，留给后续 class/code 判断。
fn classify_tls_verification_error(message: &str, raw_message: &str) -> Option<ProviderError> {
    if is_ca_trust_error(raw_message) {
        return Some(ProviderError::TlsCaUnavailable {
            reason: format!("TLS CA trust unavailable: {message}"),
        });
    }
    if is_tls_certificate_error(raw_message) {
        return Some(ProviderError::TlsCertificateInvalid {
            reason: format!("TLS certificate verification failed: {message}"),
        });
    }
    None
}

/// 明确的 HTTP 状态/错误语义。用于让非 `Http` class 的 HTTP 错误也能先于
/// 连接不可达判断，同时避免仅凭普通词或 OID 中的数字误判。
fn has_explicit_http_status(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    if lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("proxy authentication")
        || lower.contains("proxy authorization")
        || lower.contains("internal server error")
        || lower.contains("bad gateway")
        || lower.contains("service unavailable")
        || lower.contains("gateway timeout")
    {
        return true;
    }
    let has_status_code = ["401", "403", "404", "407", "500", "502", "503", "504"]
        .iter()
        .any(|status| lower.contains(status));
    has_status_code && (lower.contains("http") || lower.contains("status"))
}

/// 明确属于连接层不可达的错误文本。只用于分类，不写入诊断日志。
///
/// 不包含 `handshake`、`ssl connect error` 或单独 `proxy` 等性质不明的
/// 关键词；这类错误保持 `Other`，由诊断继续观察，不能驱动 REST 后备。
fn is_network_transport_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    const NEEDLES: &[&str] = &[
        "could not resolve host",
        "could not resolve",
        "failed to resolve",
        "temporary failure in name resolution",
        "name or service not known",
        "nodename nor servname",
        "no such host",
        "connection refused",
        "connection reset",
        "connection timed out",
        "connection was reset",
        "failed to connect",
        "couldn't connect",
        "could not connect",
        "unable to connect",
        "network is unreachable",
        "no route to host",
        "host is unreachable",
        "operation timed out",
        "timed out",
        "timeout",
        "proxy connection failed",
        "failed to connect to proxy",
        "could not connect to proxy",
        "unable to connect to proxy",
        "proxy connect error",
        "tunnel connection failed",
        "early eof",
        "unexpected eof",
        "end of file",
        "broken pipe",
        "connection closed",
        "recv failure",
        "send failure",
    ];
    NEEDLES.iter().any(|needle| lower.contains(needle))
}

/// 会经过 TLS/长连接传输的 Git 操作。只有这些操作中的 EINTR 才表示
/// 传输被系统调用中断；本地 Git 读写被信号打断不属于可切换网络的故障。
fn is_interruptible_network_operation(operation: &str) -> bool {
    matches!(operation, "connect_auth" | "list" | "fetch" | "push")
}

/// 明确的系统调用被信号中断语义。只匹配 EINTR 文本，不把泛 SSL/握手
/// 错误都当成传输中断。
fn is_transport_interrupted(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("interrupted system call")
        || lower.contains("syscall failure: interrupted")
        || lower.contains("eintr")
}

/// `ErrorClass::Os` 下的 EINTR 只有同时具备 SSL/TLS 与 socket/system-call
/// failure 语义时才属于可切换的传输中断；普通本地文件 IO 的 `Os` 错误仍按
/// `Other` 处理。
fn is_ssl_syscall_failure(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    let has_tls = lower.contains("ssl") || lower.contains("tls");
    let has_syscall = lower.contains("syscall failure")
        || lower.contains("system call")
        || lower.contains("socket");
    has_tls && has_syscall
}

/// 脱敏诊断用的消息类型；不记录原始文本。
pub(crate) fn message_kind(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if is_ca_trust_error(&lower) {
        return "tls_ca";
    }
    if is_tls_certificate_error(message) || lower.contains("certificate") {
        return "tls_certificate";
    }
    if is_transport_interrupted(message) {
        return "transport_interrupted";
    }
    if lower.contains("handshake") || lower.contains("ssl connect error") {
        return "tls_handshake";
    }
    if lower.contains("could not resolve")
        || lower.contains("failed to resolve")
        || lower.contains("name resolution")
        || lower.contains("name or service not known")
        || lower.contains("no such host")
    {
        return "dns";
    }
    if lower.contains("connection refused") {
        return "connect_refused";
    }
    if lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("connection closed")
        || lower.contains("recv failure")
        || lower.contains("send failure")
    {
        return "connect_reset";
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return "timeout";
    }
    if lower.contains("proxy authentication") || lower.contains("proxy authorization") {
        return "auth";
    }
    if lower.contains("proxy") || lower.contains("tunnel") {
        return "proxy";
    }
    if lower.contains("eof") || lower.contains("end of file") {
        return "eof";
    }
    if lower.contains("401")
        || lower.contains("407")
        || lower.contains("unauthorized")
        || lower.contains("authentication")
        || lower.contains("credentials")
    {
        return "auth";
    }
    if lower.contains("403") || lower.contains("forbidden") {
        return "http_forbidden";
    }
    if lower.contains("404") || lower.contains("not found") {
        return "http_not_found";
    }
    if lower.contains("500")
        || lower.contains("502")
        || lower.contains("503")
        || lower.contains("504")
        || lower.contains("server error")
        || lower.contains("bad gateway")
        || lower.contains("service unavailable")
        || lower.contains("gateway timeout")
    {
        return "http_server";
    }
    "unknown"
}

/// 从 OpenSSL/libgit2 的既有错误文本提取稳定的诊断提示。
///
/// 注意：这只是对 `git2::Error::message()` 的文本归类，不是 OpenSSL 的真实
/// 验证结果；libgit2 的 `SSL error: unknown error` 无法从文本逆推出
/// `SSL_get_error` 的具体分支。这里只返回固定枚举字符串，原始错误文本、
/// 证书主题/签发者、URL 和路径都不进入日志。`openssl_error_unknown`
/// 仅表示文本里出现 SSL/TLS 字样，不能据此推断网络不可达或证书失败。
fn tls_message_hint(message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    if lower.contains("unable to get local issuer") {
        "x509_unable_to_get_issuer_cert_locally"
    } else if lower.contains("unable to get issuer certificate") {
        "x509_unable_to_get_issuer_cert"
    } else if lower.contains("unable to verify the first certificate") {
        "x509_unable_to_verify_first_cert"
    } else if lower.contains("unknown ca") {
        "x509_unknown_ca"
    } else if lower.contains("no ca certificate") {
        "x509_no_ca_certificate"
    } else if lower.contains("self signed") || lower.contains("self-signed") {
        "x509_self_signed_certificate"
    } else if lower.contains("hostname mismatch")
        || lower.contains("hostname does not match")
        || lower.contains("does not match certificate")
        || lower.contains("certificate subject name")
    {
        "x509_hostname_mismatch"
    } else if lower.contains("certificate has expired") {
        "x509_certificate_expired"
    } else if lower.contains("certificate is not yet valid") {
        "x509_certificate_not_yet_valid"
    } else if lower.contains("certificate revoked") {
        "x509_certificate_revoked"
    } else if lower.contains("unsupported certificate purpose") {
        "x509_unsupported_certificate_purpose"
    } else if lower.contains("certificate chain")
        || lower.contains("peer certificate cannot be authenticated")
        || lower.contains("invalid certificate")
    {
        "x509_certificate_chain_invalid"
    } else if lower.contains("certificate verify")
        || lower.contains("certificate verification")
        || lower.contains("cert verify")
        || lower.contains("ssl verify")
    {
        "x509_certificate_verify_failed"
    } else if lower.contains("ssl") || lower.contains("tls") || lower.contains("handshake") {
        "openssl_error_unknown"
    } else {
        "none"
    }
}

/// OpenSSL 的“找不到签发者/系统根”文本表示 CA 信任源不可用，而不是
/// 服务端证书本身过期或主机名不匹配。两者都要保留真实原因，但不能混报。
fn is_ca_trust_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("unable to get local issuer")
        || lower.contains("unable to get issuer certificate")
        || lower.contains("unable to verify the first certificate")
        || lower.contains("unknown ca")
        || lower.contains("no ca certificate")
        || lower.contains("ca certificate")
}

/// 明确的证书链/主机名/有效期校验失败文本。
fn is_tls_certificate_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("certificate verify")
        || lower.contains("certificate verification")
        || lower.contains("cert verify")
        || lower.contains("ssl verify")
        || lower.contains("self signed")
        || lower.contains("self-signed")
        || lower.contains("hostname mismatch")
        || lower.contains("hostname does not match")
        || lower.contains("does not match certificate")
        || lower.contains("certificate subject name")
        || lower.contains("certificate has expired")
        || lower.contains("certificate is not yet valid")
        || lower.contains("certificate chain")
        || lower.contains("peer certificate cannot be authenticated")
        || lower.contains("certificate revoked")
        || lower.contains("unsupported certificate purpose")
        || lower.contains("invalid certificate")
}

fn classify_http_error(message: &str, code: ErrorCode) -> ProviderError {
    let lower = message.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("407")
        || lower.contains("unauthorized")
        || lower.contains("proxy authentication")
        || lower.contains("proxy authorization")
        || lower.contains("authentication")
        || lower.contains("credentials")
        || code == ErrorCode::Auth
    {
        return ProviderError::AuthFailed {
            reason: message.to_string(),
        };
    }
    if lower.contains("403") || lower.contains("forbidden") {
        return ProviderError::PermissionDenied {
            reason: message.to_string(),
        };
    }
    if lower.contains("404") || lower.contains("not found") {
        return ProviderError::NotFound {
            path: message.to_string(),
        };
    }
    if lower.contains("500")
        || lower.contains("502")
        || lower.contains("503")
        || lower.contains("504")
        || lower.contains("internal server error")
        || lower.contains("bad gateway")
        || lower.contains("service unavailable")
        || lower.contains("gateway timeout")
    {
        return ProviderError::TemporaryUnavailable {
            reason: message.to_string(),
        };
    }
    ProviderError::Other {
        reason: message.to_string(),
    }
}

