//! ACP 会话的模型配置：`configOptions` 解析与模型目录发布。
//!
//! 从 `acp.rs` 按职责拆分：本模块只处理 `model`/`effort`/`mode` 三个官方
//! 配置项的解析、当前值确认与可选模型投影，轮次状态机与协议流程留在父文件。

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::super::events::{json_text, AgentEvent, AgentModelInfo, EventSink, RuntimeEvent};

/// 当前 ACP 会话真实声明的模型配置项。`allowed` 只来自 `session/new`、
/// `session/load` 或 `config_option_update`，不能用独立的 `opencode models`
/// 目录推断某个模型一定能在本会话请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AcpModelConfig {
    pub(super) config_id: String,
    current: Option<String>,
    pub(super) allowed: HashSet<String>,
}

impl AcpModelConfig {
    fn from_option(option: &Value) -> Option<Self> {
        let config_id = option.get("id").and_then(Value::as_str)?.to_string();
        let allowed = flatten_select_options(option)
            .into_iter()
            .filter_map(option_value_id)
            .collect::<HashSet<_>>();
        Some(Self {
            config_id,
            current: option_current_value(option),
            allowed,
        })
    }
}

/// OpenCode v2 在 `session/new` / `session/load` 和 `config_option_update`
/// 中同时声明 model、effort、mode 三个官方配置项。模型与其他配置只在
/// 同一个会话快照中消费，不能把模型名的后缀猜成另一家的模型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AcpSessionConfig {
    pub(super) model: Option<AcpModelConfig>,
    effort: Option<AcpModelConfig>,
    mode: Option<AcpModelConfig>,
}

impl AcpSessionConfig {
    pub(super) fn from_options(value: &Value) -> Option<Self> {
        let model = model_option(value).and_then(AcpModelConfig::from_option);
        let effort = effort_option(value).and_then(AcpModelConfig::from_option);
        let mode = mode_option(value).and_then(AcpModelConfig::from_option);
        (model.is_some() || effort.is_some() || mode.is_some()).then_some(Self {
            model,
            effort,
            mode,
        })
    }

    pub(super) fn detail(&self) -> String {
        fn describe(name: &str, config: &Option<AcpModelConfig>) -> String {
            match config {
                Some(config) => format!(
                    "{name}(configId={} 当前值={} 可选值={})",
                    config.config_id,
                    config.current.as_deref().unwrap_or("<未声明>"),
                    config.allowed.len()
                ),
                None => format!("{name}(未声明)"),
            }
        }
        format!(
            "{}，{}，{}",
            describe("model", &self.model),
            describe("effort", &self.effort),
            describe("mode", &self.mode)
        )
    }
}

fn is_config_option(option: &Value, ids: &[&str], categories: &[&str]) -> bool {
    let id = option.get("id").and_then(Value::as_str).unwrap_or_default();
    let category = option
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or_default();
    ids.iter()
        .any(|candidate| id.eq_ignore_ascii_case(candidate))
        || categories
            .iter()
            .any(|candidate| category.eq_ignore_ascii_case(candidate))
}

fn find_config_option<'a>(
    value: &'a Value,
    ids: &[&str],
    categories: &[&str],
) -> Option<&'a Value> {
    if let Some(options) = value.as_array() {
        return options
            .iter()
            .find(|option| is_config_option(option, ids, categories));
    }
    if let Some(options) = value.get("configOptions").and_then(Value::as_array) {
        return options
            .iter()
            .find(|option| is_config_option(option, ids, categories));
    }
    if let Some(option) = value.get("configOption") {
        if is_config_option(option, ids, categories) {
            return Some(option);
        }
    }
    is_config_option(value, ids, categories).then_some(value)
}

pub(super) fn model_option(value: &Value) -> Option<&Value> {
    find_config_option(value, &["model", "models"], &["model"])
}

fn effort_option(value: &Value) -> Option<&Value> {
    find_config_option(value, &["effort"], &["thought_level"])
}

fn mode_option(value: &Value) -> Option<&Value> {
    find_config_option(value, &["mode"], &["mode"])
}

pub(super) fn redact_session_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 8 {
        return format!("<已脱敏 {} 字符>", chars.len());
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars.iter().skip(chars.len().saturating_sub(4)).collect();
    format!("{head}…{tail}")
}

fn option_value_id(value: &Value) -> Option<String> {
    if let Some(value) = value.as_str() {
        return (!value.is_empty()).then(|| value.to_string());
    }
    for key in ["value", "id", "modelId"] {
        if let Some(value) = value.get(key).and_then(Value::as_str) {
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub(super) fn option_current_value(option: &Value) -> Option<String> {
    option
        .get("currentValue")
        .and_then(option_value_id)
        .or_else(|| option.get("current").and_then(option_value_id))
}

/// ACP v1 的 select 选项既可能是平铺 `[{value,...}]`，也可能是按供应商/
/// 类型分组的 `[{group,name,options:[{value,...}]}]`。两种结构必须用同一
/// 份展开结果生成 allowed 与展示列表，不能把 group ID 当成模型 ID。
fn flatten_select_options(option: &Value) -> Vec<&Value> {
    fn push_entry<'a>(entry: &'a Value, result: &mut Vec<&'a Value>) {
        if let Some(children) = entry.get("options").and_then(Value::as_array) {
            // 分组容器带 `group` 和/或没有自身 value/id；内层才是模型值。
            let is_group = entry.get("group").is_some()
                || (entry.get("value").is_none() && entry.get("id").is_none());
            if is_group {
                for child in children {
                    push_entry(child, result);
                }
                return;
            }
        }
        result.push(entry);
    }

    let mut result = Vec::new();
    if let Some(entries) = option
        .get("options")
        .or_else(|| option.get("values"))
        .and_then(Value::as_array)
    {
        for entry in entries {
            push_entry(entry, &mut result);
        }
    }
    result
}

fn split_model_id(value: &str) -> (String, String) {
    match value.find('/') {
        Some(slash) if slash > 0 && slash < value.len() - 1 => {
            (value[..slash].to_string(), value[slash + 1..].to_string())
        }
        _ => (String::new(), value.to_string()),
    }
}

fn models_from_option(
    option: &Value,
    fallback_provider_id: &str,
    fallback_provider_name: &str,
    current: Option<&str>,
) -> Vec<AgentModelInfo> {
    flatten_select_options(option)
        .into_iter()
        .filter_map(|entry| {
            let id = option_value_id(entry)?;
            let (provider_id, model_id) = split_model_id(&id);
            let provider_id = if provider_id.is_empty() {
                fallback_provider_id.to_string()
            } else {
                provider_id
            };
            let label = entry
                .get("name")
                .or_else(|| entry.get("displayName"))
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(|name| {
                    // OpenCode 的显示名常带 `provider/` 前缀；界面已经单独
                    // 展示供应商，这里去掉前缀避免“供应商 · 供应商/模型”。
                    name.strip_prefix(&format!("{provider_id}/"))
                        .unwrap_or(name)
                        .to_string()
                })
                .unwrap_or_else(|| model_id.clone());
            Some(AgentModelInfo {
                provider_id: provider_id.clone(),
                model_id: model_id.clone(),
                provider_name: if provider_id.is_empty() {
                    fallback_provider_name.to_string()
                } else {
                    provider_id
                },
                id: id.clone(),
                display_name: label,
                description: entry
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                is_default: current == Some(id.as_str()),
                capabilities: vec!["session-selectable".to_string()],
            })
        })
        .collect()
}

fn legacy_models_from_session(
    session: &Value,
    provider_id: &str,
    provider_name: &str,
    current: Option<&str>,
) -> Vec<AgentModelInfo> {
    session
        .get("models")
        .and_then(|models| models.get("availableModels"))
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|model| {
                    let id =
                        json_text(model, &["modelId"]).or_else(|| json_text(model, &["id"]))?;
                    let (split_provider, model_id) = split_model_id(&id);
                    Some(AgentModelInfo {
                        provider_id: if split_provider.is_empty() {
                            provider_id.to_string()
                        } else {
                            split_provider.clone()
                        },
                        model_id: model_id.clone(),
                        provider_name: if split_provider.is_empty() {
                            provider_name.to_string()
                        } else {
                            split_provider
                        },
                        id: id.clone(),
                        display_name: json_text(model, &["name"])
                            .or_else(|| json_text(model, &["displayName"]))
                            .unwrap_or(model_id),
                        description: json_text(model, &["description"]).unwrap_or_default(),
                        is_default: current == Some(id.as_str()),
                        capabilities: vec!["session-selectable".to_string()],
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 从 session/new、session/load 或 config_option_update 中读取 OpenCode
/// 官方模型配置，返回完整 `provider/model`（保留 `/variant` 后缀）。
pub(super) fn models_from_session(
    session: &Value,
    provider_id: &str,
    provider_name: &str,
) -> (Vec<AgentModelInfo>, Option<String>) {
    let current = model_option(session)
        .and_then(option_current_value)
        .or_else(|| json_text(session, &["models", "currentModelId"]));
    if let Some(option) = model_option(session) {
        let models = models_from_option(option, provider_id, provider_name, current.as_deref());
        if !models.is_empty() {
            return (models, current);
        }
    }
    let models =
        legacy_models_from_session(session, provider_id, provider_name, current.as_deref());
    (models, current)
}

pub(super) fn publish_model_options(
    options: &Value,
    provider_id: &str,
    provider_name: &str,
    emit: &EventSink,
    applied_model: &Arc<Mutex<Option<String>>>,
    session_config: &Arc<Mutex<Option<AcpSessionConfig>>>,
    model_update_generation: &Arc<AtomicU64>,
) {
    let model = model_option(options);
    let current = model.and_then(option_current_value);
    let models = model
        .map(|option| models_from_option(option, provider_id, provider_name, current.as_deref()))
        .unwrap_or_default();
    let config_value = AcpSessionConfig::from_options(options);
    let config_detail = config_value
        .as_ref()
        .map(AcpSessionConfig::detail)
        .unwrap_or_else(|| "未声明 model/effort/mode 配置项".to_string());
    if let Some(config) = config_value {
        if let Ok(mut guard) = session_config.lock() {
            *guard = Some(config);
        }
    }
    if let Some(current) = current {
        if let Ok(mut guard) = applied_model.lock() {
            *guard = Some(current.clone());
        }
        model_update_generation.fetch_add(1, Ordering::SeqCst);
        log::info!(
            "[agent] ACP config_option_update：当前模型={current}，会话可选模型 {} 个，{config_detail}",
            models.len()
        );
    } else {
        log::info!("[agent] ACP config_option_update：{config_detail}");
    }
    if !models.is_empty() {
        (emit)(RuntimeEvent::session(AgentEvent::ModelsAvailable {
            models,
        }));
    }
}
