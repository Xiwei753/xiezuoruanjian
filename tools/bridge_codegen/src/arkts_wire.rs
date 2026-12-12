//! Issue #1077：由 Rust 序列化契约生成 ArkTS DTO 与逐字段 decoder。
//!
//! 输入是 `tools/bridge_codegen/src/wire_schema.rs` 读到的 JSON Schema
//! （`core/writer_core` 的 `wire-schema` feature 导出），输出写进现有
//! `corebridge/dto/*.ets` 的生成块与 `codec/*WireDecoders.ets` 的生成块。
//!
//! 生成器只表达 schema 能推导的事实：
//! - `required` 决定字段必填/可选；序列化契约里 `skip_serializing_if` 的字段
//!   可选，未标 skip 的 `Option<T>` 必填且可为 null；
//! - 数组、字典、标量、nullable、字符串枚举、internally tagged enum；
//! - 嵌套 `$defs` 按 `$ref` 解析，不确定的结构直接报错而不是生成 `any`。
//!
//! 手写业务适配（旧字段兼容、null→空串、tagged enum 分支校验）通过
//! `wire_schema.rs` 的 `decoder = "custom"` 保留在 DTO/decoder 文件的手写区。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::wire_schema::{WireSchema, WireTypeEntry};

const BLOCK_START: &str = "// <wire-generated>";
const BLOCK_END: &str = "// </wire-generated>";
const DTO_DIR: &str = "apps/harmony/entry/src/main/ets/corebridge/dto";
const DECODER_DIR: &str = "apps/harmony/entry/src/main/ets/corebridge/codec";

#[derive(Clone, Debug)]
pub struct PlanType {
    pub rust: String,
    pub arkts: String,
    pub file: String,
    pub direction: String,
    pub decoder: String,
    pub schema: Value,
}

pub struct Plan {
    pub types: BTreeMap<String, PlanType>,
}

impl Plan {
    pub fn for_file(&self, file: &str) -> Vec<&PlanType> {
        let mut items: Vec<&PlanType> = self
            .types
            .values()
            .filter(|item| item.file == file)
            .collect();
        items.sort_by(|a, b| a.arkts.cmp(&b.arkts));
        items
    }

    fn by_rust(&self, rust: &str) -> Option<&PlanType> {
        self.types.get(rust)
    }
}

/// 生成结果：每个文件一段生成块（不直接覆盖手写区）。
pub struct Generated {
    pub files: Vec<(PathBuf, String)>,
}

pub fn generate(repo: &Path, schema: &WireSchema) -> Result<Generated, String> {
    let plan = build_plan(schema)?;
    let mut files = Vec::new();

    let dto_files: BTreeSet<String> = plan.types.values().map(|t| t.file.clone()).collect();
    for file in dto_files {
        let path = repo.join(DTO_DIR).join(&file);
        let block = render_dto_file(&plan, &file)?;
        files.push((path, block));
    }

    let decoder_files: BTreeSet<String> = plan
        .types
        .values()
        .filter(|item| is_generated_decoder(item))
        .map(|item| item.file.clone())
        .collect();
    for file in decoder_files {
        let path = repo.join(DECODER_DIR).join(decoder_file_name(&file));
        let block = render_decoders_for_file(&plan, &file)?;
        files.push((path, block));
    }

    Ok(Generated { files })
}

// ---------------------------------------------------------------------------
// 计划：名称、文件归属与 schema 解析
// ---------------------------------------------------------------------------

fn short_name(rust: &str) -> &str {
    rust.rsplit("::").next().unwrap_or(rust)
}

fn default_arkts(rust: &str) -> String {
    let short = short_name(rust);
    short.strip_suffix("Dto").unwrap_or(short).to_string()
}

fn build_plan(schema: &WireSchema) -> Result<Plan, String> {
    let mut registry: BTreeMap<String, WireTypeEntry> = BTreeMap::new();
    for entry in &schema.types {
        registry
            .entry(short_name(&entry.rust).to_string())
            .or_insert_with(|| entry.clone());
    }

    let mut types: BTreeMap<String, PlanType> = BTreeMap::new();
    let mut queue: Vec<(String, String, String)> = Vec::new();

    for entry in &schema.types {
        let rust = short_name(&entry.rust).to_string();
        if types.contains_key(&rust) {
            continue;
        }
        let value = schema
            .schema_for(&entry.direction, &rust)
            .ok_or_else(|| {
                format!(
                    "wire schema 缺少 {}（方向 {}）；检查 wire_schema.rs 注册与 derive",
                    entry.rust, entry.direction
                )
            })?
            .clone();
        types.insert(
            rust.clone(),
            PlanType {
                rust: rust.clone(),
                arkts: entry.arkts.clone(),
                file: entry.file.clone(),
                direction: entry.direction.clone(),
                decoder: entry.decoder.clone(),
                schema: value,
            },
        );
        queue.push((rust, entry.file.clone(), entry.direction.clone()));
    }

    // 递归收集嵌套类型：沿用首个引用它的文件与方向；未登记的类型按 Rust 名去掉 Dto。
    let mut seen = 0usize;
    while let Some((rust, file, direction)) = queue.pop() {
        seen += 1;
        if seen > 10_000 {
            return Err("wire schema 引用遍历超过上限，可能存在环或错误引用".to_string());
        }
        let value = match types.get(&rust) {
            Some(item) => item.schema.clone(),
            None => continue,
        };
        let mut refs = BTreeSet::new();
        collect_refs(&value, &mut refs);
        for name in refs {
            if types.contains_key(&name) {
                continue;
            }
            let nested = schema.schema_for(&direction, &name).ok_or_else(|| {
                format!("wire schema 的 $ref {name} 在 {direction} 契约里没有定义")
            })?;
            types.insert(
                name.clone(),
                PlanType {
                    rust: name.clone(),
                    arkts: default_arkts(&name),
                    file: file.clone(),
                    direction: direction.clone(),
                    decoder: if is_struct(nested) || is_enum(nested) || is_tagged_enum(nested) {
                        "generated".to_string()
                    } else {
                        "none".to_string()
                    },
                    schema: nested.clone(),
                },
            );
            queue.push((name, file.clone(), direction.clone()));
        }
    }

    // 名称冲突会让 import/接口无法区分，必须提前报错。
    let mut by_arkts: BTreeMap<String, String> = BTreeMap::new();
    for item in types.values() {
        if let Some(prev) = by_arkts.insert(item.arkts.clone(), item.rust.clone()) {
            return Err(format!(
                "ArkTS 类型名冲突：{} 同时对应 {} 与 {}",
                item.arkts, prev, item.rust
            ));
        }
    }

    Ok(Plan { types })
}

fn collect_refs(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "$ref" {
                    if let Some(reference) = child.as_str() {
                        out.insert(reference.rsplit('/').next().unwrap_or(reference).to_string());
                    }
                } else {
                    collect_refs(child, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_refs(item, out);
            }
        }
        _ => {}
    }
}

fn ref_name(schema: &Value) -> Option<&str> {
    schema
        .get("$ref")
        .and_then(Value::as_str)
        .map(|reference| reference.rsplit('/').next().unwrap_or(reference))
}

fn is_struct(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("object") && schema.get("properties").is_some()
}

fn is_enum(schema: &Value) -> bool {
    schema.get("type").and_then(Value::as_str) == Some("string") && schema.get("enum").is_some()
}

fn is_tagged_enum(schema: &Value) -> bool {
    let Some(variants) = schema.get("oneOf").and_then(Value::as_array) else {
        return false;
    };
    if variants.len() < 2 {
        return false;
    }
    let mut discriminator: Option<String> = None;
    for variant in variants {
        let Some(props) = variant.get("properties").and_then(Value::as_object) else {
            return false;
        };
        let Some((name, _)) = props
            .iter()
            .find(|(_, value)| value.get("const").is_some())
        else {
            return false;
        };
        match &discriminator {
            None => discriminator = Some(name.clone()),
            Some(existing) if existing != name => return false,
            _ => {}
        }
    }
    true
}

// ---------------------------------------------------------------------------
// 类型文本
// ---------------------------------------------------------------------------

fn nullable_of(schema: &Value) -> (Value, bool) {
    match schema {
        Value::Bool(_) => (schema.clone(), false),
        Value::Object(map) => {
            if let Some(types) = map.get("type").and_then(Value::as_array) {
                let has_null = types.iter().any(|value| value.as_str() == Some("null"));
                let rest: Vec<Value> = types
                    .iter()
                    .filter(|value| value.as_str() != Some("null"))
                    .cloned()
                    .collect();
                if has_null {
                    if rest.len() == 1 {
                        let mut next = map.clone();
                        next.insert("type".to_string(), rest[0].clone());
                        return (Value::Object(next), true);
                    }
                    let mut next = map.clone();
                    next.insert("type".to_string(), Value::Array(rest));
                    return (Value::Object(next), true);
                }
            }
            for key in ["anyOf", "oneOf"] {
                if let Some(variants) = map.get(key).and_then(Value::as_array) {
                    let non_null: Vec<Value> = variants
                        .iter()
                        .filter(|value| value.get("type").and_then(Value::as_str) != Some("null"))
                        .cloned()
                        .collect();
                    if non_null.len() == 1 && non_null.len() != variants.len() {
                        let (inner, _) = nullable_of(&non_null[0]);
                        return (inner, true);
                    }
                }
            }
            (schema.clone(), false)
        }
        _ => (schema.clone(), false),
    }
}

fn ts_type(schema: &Value, plan: &Plan, direction: &str) -> Result<String, String> {
    let (schema, nullable) = nullable_of(schema);
    let mut text = ts_type_inner(&schema, plan, direction)?;
    if nullable {
        write!(text, " | null").expect("写入 String 不会失败");
    }
    Ok(text)
}

fn ts_type_inner(schema: &Value, plan: &Plan, direction: &str) -> Result<String, String> {
    if schema == &Value::Bool(true) || schema.as_object().is_some_and(Map::is_empty) {
        return Ok("Object".to_string());
    }
    if let Some(name) = ref_name(schema) {
        return plan
            .by_rust(name)
            .map(|item| item.arkts.clone())
            .ok_or_else(|| format!("$ref {name} 未进入生成计划"));
    }
    if let Some(kind) = schema.get("type").and_then(Value::as_str) {
        return match kind {
            "string" => {
                if let Some(constant) = schema.get("const").and_then(Value::as_str) {
                    return Ok(literal(constant));
                }
                if let Some(values) = schema.get("enum").and_then(Value::as_array) {
                    let parts: Vec<String> = values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(literal)
                        .collect();
                    if parts.is_empty() {
                        Ok("string".to_string())
                    } else {
                        Ok(parts.join(" | "))
                    }
                } else {
                    Ok("string".to_string())
                }
            }
            "integer" | "number" => Ok("number".to_string()),
            "boolean" => Ok("boolean".to_string()),
            "null" => Ok("null".to_string()),
            "array" => {
                let item = schema
                    .get("items")
                    .or_else(|| {
                        schema
                            .get("prefixItems")
                            .and_then(Value::as_array)
                            .and_then(|items| items.first())
                    })
                    .ok_or_else(|| "数组 schema 缺少 items/prefixItems".to_string())?;
                Ok(format!("{}[]", ts_type(item, plan, direction)?))
            }
            "object" => {
                if let Some(extra) = schema.get("additionalProperties") {
                    if extra != &Value::Bool(false) {
                        return Ok(format!(
                            "Record<string, {}>",
                            ts_type(extra, plan, direction)?
                        ));
                    }
                }
                Ok("Object".to_string())
            }
            other => Err(format!("未支持的 schema type: {other}")),
        };
    }

    for key in ["anyOf", "oneOf"] {
        if let Some(variants) = schema.get(key).and_then(Value::as_array) {
            let mut parts = Vec::new();
            for variant in variants {
                let text = ts_type(variant, plan, direction)?;
                if !parts.contains(&text) {
                    parts.push(text);
                }
            }
            if parts.len() == 1 {
                return Ok(parts.remove(0));
            }
            return Ok(parts.join(" | "));
        }
    }

    Ok("Object".to_string())
}

fn literal(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn strip_null(text: &str) -> String {
    text.strip_suffix(" | null").unwrap_or(text).to_string()
}

// ---------------------------------------------------------------------------
// DTO 文件
// ---------------------------------------------------------------------------

mod render;
pub use render::*;
