//! 同步密钥 DTO：provider-neutral 密钥与同步密钥集合。

/// Provider 密钥 DTO — provider-neutral 强类型枚举。
#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderSecretsDto {
    #[serde(rename = "git_https")]
    GitHttps { secret: String },
    #[serde(rename = "github")]
    GitHub { token: String },
}

impl From<crate::sync::provider::ProviderSecrets> for ProviderSecretsDto {
    fn from(s: crate::sync::provider::ProviderSecrets) -> Self {
        match s {
            crate::sync::provider::ProviderSecrets::GitHttps { secret } => {
                ProviderSecretsDto::GitHttps { secret }
            }
            #[cfg(feature = "github-api")]
            crate::sync::provider::ProviderSecrets::GitHub { token } => {
                ProviderSecretsDto::GitHub { token }
            }
        }
    }
}

impl From<ProviderSecretsDto> for crate::sync::provider::ProviderSecrets {
    fn from(s: ProviderSecretsDto) -> Self {
        match s {
            ProviderSecretsDto::GitHttps { secret } => {
                crate::sync::provider::ProviderSecrets::GitHttps { secret }
            }
            #[cfg(feature = "github-api")]
            ProviderSecretsDto::GitHub { token } => {
                crate::sync::provider::ProviderSecrets::GitHub { token }
            }
            #[cfg(not(feature = "github-api"))]
            ProviderSecretsDto::GitHub { token } => {
                crate::sync::provider::ProviderSecrets::GitHttps { secret: token }
            }
        }
    }
}

#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncSecretsDto {
    pub provider_secrets: Option<ProviderSecretsDto>,
}

impl From<crate::sync::SyncSecrets> for SyncSecretsDto {
    fn from(s: crate::sync::SyncSecrets) -> Self {
        Self {
            provider_secrets: s.provider_secrets.map(Into::into),
        }
    }
}

impl From<SyncSecretsDto> for crate::sync::SyncSecrets {
    fn from(s: SyncSecretsDto) -> Self {
        crate::sync::SyncSecrets {
            provider_secrets: s.provider_secrets.map(Into::into),
        }
    }
}

