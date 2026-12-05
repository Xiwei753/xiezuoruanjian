//! Issue #1077：读取 `wire-schema` 导出的 JSON Schema。
//!
//! 生成器不解析 Rust 源，也不依赖 writer_core 的构建特性；它调用仓库内的
//! 宿主机导出 bin，拿到两套契约的 `$defs` 与 ArkTS 登记表。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct WireTypeEntry {
    pub rust: String,
    pub arkts: String,
    pub file: String,
    pub direction: String,
    pub decoder: String,
}

#[derive(Debug, Clone)]
pub struct WireSchema {
    pub types: Vec<WireTypeEntry>,
    pub out_defs: BTreeMap<String, Value>,
    pub in_defs: BTreeMap<String, Value>,
}

impl WireSchema {
    pub fn defs_for(&self, direction: &str) -> &BTreeMap<String, Value> {
        if direction == "in" {
            &self.in_defs
        } else {
            &self.out_defs
        }
    }

    /// 按 rust 类型名（`$defs` 键）查找 schema；先查指定契约，再回退另一套。
    pub fn schema_for(&self, direction: &str, rust: &str) -> Option<&Value> {
        let primary = self.defs_for(direction);
        primary.get(rust).or_else(|| {
            let other = if direction == "in" {
                &self.out_defs
            } else {
                &self.in_defs
            };
            other.get(rust)
        })
    }
}

pub fn load(repo: &Path) -> Result<WireSchema, String> {
    let json = match std::env::var_os("SUJIAN_WIRE_SCHEMA") {
        Some(path) => {
            let path = PathBuf::from(path);
            std::fs::read_to_string(&path)
                .map_err(|err| format!("读取 {} 失败: {err}", path.display()))?
        }
        None => run_exporter(repo)?,
    };
    parse(&json)
}

fn run_exporter(repo: &Path) -> Result<String, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "run",
            "--quiet",
            "--package",
            "writer_core",
            "--features",
            "wire-schema",
            "--bin",
            "export_wire_schema",
        ])
        .current_dir(repo)
        .output()
        .map_err(|err| format!("启用 rust wire schema 导出器失败: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "rust wire schema 导出失败（exit {:?}）:\n{stderr}",
            output.status.code()
        ));
    }
    String::from_utf8(output.stdout).map_err(|err| format!("schema 导出不是 UTF-8: {err}"))
}

fn parse(json: &str) -> Result<WireSchema, String> {
    let root: Value = serde_json::from_str(json)
        .map_err(|err| format!("wire schema 不是合法 JSON: {err}"))?;
    let version = root
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| "wire schema 缺少 version".to_string())?;
    if version != 1 {
        return Err(format!("不支持的 wire schema version: {version}"));
    }

    let types = root
        .get("types")
        .and_then(Value::as_array)
        .ok_or_else(|| "wire schema 缺少 types".to_string())?
        .iter()
        .map(|entry| {
            let field = |name: &str| -> Result<String, String> {
                entry
                    .get(name)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| format!("wire schema type 缺少 {name}"))
            };
            Ok(WireTypeEntry {
                rust: field("rust")?,
                arkts: field("arkts")?,
                file: field("file")?,
                direction: field("direction")?,
                decoder: field("decoder")?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    let contracts = root
        .get("contracts")
        .and_then(Value::as_object)
        .ok_or_else(|| "wire schema 缺少 contracts".to_string())?;
    let defs = |name: &str| -> Result<BTreeMap<String, Value>, String> {
        let contract = contracts
            .get(name)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("wire schema 缺少 contracts.{name}"))?;
        let defs = contract
            .get("defs")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("contracts.{name} 缺少 defs"))?;
        Ok(defs
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    };

    Ok(WireSchema {
        types,
        out_defs: defs("out")?,
        in_defs: defs("in")?,
    })
}
