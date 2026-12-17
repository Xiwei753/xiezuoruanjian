//! URL 解析与凭证脱敏 — 同步模块的 URL 处理工具。
//!
//! 核心职责：
//! - 从嵌入凭证的 URL（`https://user:token@host/path`）中提取并剥离 userinfo
//! - 检测传输方式（HTTPS token vs SSH deploy key）
//! - 日志和错误消息中的凭证脱敏（`mask_token_in_url` / `redact_secrets_from_message`）
//!
//! 安全约束：脱敏函数必须保证 token 不出现在日志、错误消息和 UI 展示中。
//! `redact_secrets_from_message` 是当前主链，`mask_token` 是遗留别名。

/// URL 解析结果 — 剥离 userinfo 后的 URL 和提取的凭证。
pub struct ParsedRemoteUrl {
    pub sanitized_url: String,
    pub extracted_username: Option<String>,
    pub extracted_token: Option<String>,
}

/// 从嵌入凭证的 URL 中剥离 userinfo，返回脱敏 URL 和提取的 username/token。
///
/// 输入格式：`https://user:token@github.com/owner/repo.git`
/// 输出：`sanitized_url = "https://github.com/owner/repo.git"`, `extracted_username = Some("user")`, `extracted_token = Some("token")`
/// 无 userinfo 的 URL 原样返回。
pub fn sanitize_remote_url(url: &str) -> ParsedRemoteUrl {
    let Some((scheme, rest)) = url.split_once("://") else {
        return ParsedRemoteUrl {
            sanitized_url: url.to_string(),
            extracted_username: None,
            extracted_token: None,
        };
    };
    // userinfo 只存在于 authority；路径里的 '@' 不是凭证分隔符。
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some(at_pos) = authority.rfind('@') else {
        return ParsedRemoteUrl {
            sanitized_url: url.to_string(),
            extracted_username: None,
            extracted_token: None,
        };
    };
    let userinfo = &authority[..at_pos];
    let host = &authority[at_pos + 1..];
    let sanitized = format!("{scheme}://{host}{}", &rest[authority_end..]);
    let (username, token) = match userinfo.split_once(':') {
        Some((username, token)) => (Some(percent_decode(username)), Some(percent_decode(token))),
        None => (Some(percent_decode(userinfo)), None),
    };
    ParsedRemoteUrl {
        sanitized_url: sanitized,
        extracted_username: username,
        extracted_token: token,
    }
}

/// 按 RFC 3986 解码百分号转义；`+` 保留原义，非法/截断的 `%` 原样保留。
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let Some(byte) = high
                .zip(low)
                .and_then(|(high, low)| u8::try_from(high * 16 + low).ok())
            {
                decoded.push(byte);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// 根据远程 URL 的协议前缀检测传输方式。
///
/// `git@` 或 `ssh://` 开头返回 `SshDeployKey`，其余返回 `HttpsToken`。
///
/// `SyncProtocol` 已移到
/// `sync/provider/github/config.rs::GitHubTransport`，本函数返回 GitHub 特定枚举。
#[cfg(feature = "github-api")]
pub fn detect_transport(
    remote_url: &str,
) -> crate::sync::provider::github::config::GitHubTransport {
    use crate::sync::provider::github::config::GitHubTransport;
    let lower = remote_url.to_lowercase();
    if lower.starts_with("git@") || lower.starts_with("ssh://") {
        GitHubTransport::SshDeployKey
    } else {
        GitHubTransport::HttpsToken
    }
}

/// 判断是否为官方 `github.com` 的 HTTPS 仓库。
///
/// 只按 URL 主机精确匹配，避免把 `notgithub.com`、`github.com.example.org`
/// 或自托管 GitHub Enterprise 误判为官方 GitHub。
pub fn is_github_https_remote(remote_url: &str) -> bool {
    let sanitized = sanitize_remote_url(remote_url).sanitized_url;
    let Some((scheme, rest)) = sanitized.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    host.eq_ignore_ascii_case("github.com")
        && rest
            .split_once('/')
            .map(|(_, path)| !path.trim_matches('/').is_empty())
            .unwrap_or(false)
}

/// 将 URL 中的 userinfo 部分替换为 `***`，用于日志和 UI 展示。
///
/// `https://user:pass@host/path` → `https://***@host/path`
/// 无 userinfo 的 URL 原样返回。
pub fn mask_token_in_url(url: &str) -> String {
    let parsed = sanitize_remote_url(url);
    if parsed.sanitized_url != url {
        if let Some((scheme, rest)) = parsed.sanitized_url.split_once("://") {
            return format!("{scheme}://***@{rest}");
        }
        return format!("***@{}", parsed.sanitized_url);
    }
    // scp 风格 `user@host:path` 没有 scheme，仍要遮掉 userinfo。
    if !url.contains("://") {
        if let Some((_, rest)) = url.split_once('@') {
            return format!("***@{rest}");
        }
    }
    url.to_string()
}

/// Redact known secrets (token, password) from a diagnostic/error message.
/// This is a SAFE replacement for `mask_token` which was destroying the entire error.
/// Strategy:
/// 1. Redact URL userinfo (https://user:token@host/path -> https://***@host/path)
/// 2. If a known token string is provided, redact every occurrence of it.
/// 3. Does NOT touch ordinary error text, git return codes, or libgit2 messages.
// TODO(#597): 既有代码可读性技术债，待后续重构拆分
#[allow(
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::excessive_nesting,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
pub fn redact_secrets_from_message(
    msg: &str,
    known_token: Option<&str>,
    remote_url: Option<&str>,
) -> String {
    let mut result = msg.to_string();

    // 1. Always redact URL userinfo
    if let Some(url) = remote_url {
        if url.contains('@') {
            if let Some((prefix, _)) = url.split_once("://") {
                result = result.replace(url, &format!("{}://***@...", prefix));
            } else {
                result = result.replace(url, "***@...");
            }
        }
    } else {
        // Generic URL userinfo redaction if no specific URL given
        result = mask_token_in_url(&result);
    }

    // 2. Redact known token if provided
    if let Some(token) = known_token {
        // token 是调用方已知的本次凭证，长度不能作为“是否值得脱敏”的依据：
        // 旧实现要求至少 4 字节，1–3 个字符的凭证会原样留在错误日志里，和
        // “redact every occurrence”的约定相反；而 `len()` 是字节数，两个汉字
        // 的短密码反而会被当成“够长”。这里只跳过空 token——空串做替换会在
        // 每个字符之间插入掩码。短 token 可能顺带掩盖消息里相同的普通片段，
        // 这是可接受的代价：宁可多打码，也不能把凭证写进日志。
        if !token.is_empty() {
            result = result.replace(token, "***REDACTED***");
        }
    }

    // 3. Redact any remaining embedded URLs with userinfo
    // Pattern: https://something@...
    let mut found = true;
    while found {
        found = false;
        if let Some(start) = result.find("://") {
            let before = &result[..start];
            // Look backwards for start of scheme
            let scheme_start = before
                .rfind(|c: char| !c.is_alphanumeric() && c != '+' && c != '-' && c != '.')
                .map(|p| p + 1)
                .unwrap_or(0);
            let scheme = &result[scheme_start..start];
            if scheme == "http"
                || scheme == "https"
                || scheme == "ssh"
                || scheme == "git"
                || scheme == "socks5"
                || scheme == "socks5h"
            {
                let rest = &result[start + 3..];
                if let Some(at_pos) = rest.find('@') {
                    let before_at = &rest[..at_pos];
                    if before_at.contains(':') || before_at.contains('%') {
                        // Has userinfo (contains colon or percent-encoded chars)
                        let redacted = format!("{}://***@", scheme);
                        let after_at = &rest[at_pos + 1..];
                        // Find end (space, newline, comma, end-of-string)
                        let end = after_at
                            .find(|c: char| c.is_whitespace() || c == ',' || c == ')' || c == ']')
                            .unwrap_or(after_at.len());
                        let full = format!("{}://{}{}", scheme, before_at, &after_at[..end]);
                        let replacement = format!("{}***@{}", redacted, &after_at[..end]);
                        if let Some(pos) = result.find(&full) {
                            result.replace_range(pos..pos + full.len(), &replacement);
                            found = true;
                        }
                    }
                }
            }
        }
    }

    result
}

/// Legacy token masking function - now just an alias for redact_secrets_from_message
/// without known secrets. This prevents the old behavior of masking the entire error message.
pub fn mask_token(s: &str) -> String {
    redact_secrets_from_message(s, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_token_in_url() {
        assert_eq!(
            mask_token_in_url("https://user:pass@github.com/repo.git"),
            "https://***@github.com/repo.git"
        );
        assert_eq!(
            mask_token_in_url("user:pass@github.com/repo.git"),
            "***@github.com/repo.git"
        );
        assert_eq!(
            mask_token_in_url("git@github.com:user/repo.git"),
            "***@github.com:user/repo.git"
        );
        assert_eq!(
            mask_token_in_url("https://github.com/repo.git"),
            "https://github.com/repo.git"
        );
        assert_eq!(mask_token_in_url("Just some text"), "Just some text");
    }

    #[test]
    fn path_at_sign_is_not_userinfo() {
        let parsed = sanitize_remote_url("https://github.com/owner/a@b.git");
        assert_eq!(parsed.sanitized_url, "https://github.com/owner/a@b.git");
        assert!(parsed.extracted_username.is_none());
        assert!(parsed.extracted_token.is_none());
        // userinfo 里的 '@' 只按最后一个切分：用户名可含 '@'。
        let parsed = sanitize_remote_url("https://user%40mail:token@github.com/owner/repo");
        assert_eq!(parsed.sanitized_url, "https://github.com/owner/repo");
        assert_eq!(parsed.extracted_username.as_deref(), Some("user@mail"));
        assert_eq!(parsed.extracted_token.as_deref(), Some("token"));
    }

    #[test]
    fn short_known_tokens_are_still_redacted() {
        // 1–3 个字符的凭证同样会出现在 git 错误里，不能因为短就不脱敏。
        assert_eq!(
            redact_secrets_from_message(
                "fatal: authentication failed, bad credentials ab1",
                Some("ab1"),
                None,
            ),
            "fatal: authentication failed, bad credentials ***REDACTED***"
        );
        // 旧门槛按字节数判断，单个汉字的短密码反而漏掉；这里同样整段打码。
        assert_eq!(
            redact_secrets_from_message("密码错误：密", Some("密"), None),
            "***REDACTED***码错误：***REDACTED***"
        );
    }

    #[test]
    fn empty_known_token_does_not_rewrite_the_message() {
        // 空串做替换会在每个字符之间插入掩码，所以只跳过空 token。
        let message = "fatal: unable to access the remote";
        assert_eq!(
            redact_secrets_from_message(message, Some(""), None),
            message
        );
    }
}
