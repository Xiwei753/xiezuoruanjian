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

fn render_dto_file(plan: &Plan, file: &str) -> Result<String, String> {
    let items = plan.for_file(file);
    if items.is_empty() {
        return Ok(String::new());
    }

    let mut out = String::new();
    out.push_str(BLOCK_START);
    out.push('\n');
    out.push_str(&format!(
        "// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。\n\
         // 不要手改字段：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行\n\
         //   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .\n"
    ));

    let imports = collect_imports(plan, file, &items);
    for (target, names) in imports {
        writeln!(
            out,
            "import {{ {} }} from './{}'",
            names.into_iter().collect::<Vec<_>>().join(", "),
            target.trim_end_matches(".ets")
        )
        .expect("写入 String 不会失败");
    }
    if !out.ends_with("\n\n") && out.contains(" } from ") {
        out.push('\n');
    }

    for item in &items {
        if item.decoder == "manual" {
            continue;
        }
        out.push('\n');
        out.push_str(&render_type(item, plan)?);
        out.push('\n');
    }
    out.push_str(BLOCK_END);
    out.push('\n');
    Ok(out)
}

fn collect_imports(
    plan: &Plan,
    file: &str,
    items: &[&PlanType],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in items {
        let mut refs = BTreeSet::new();
        collect_refs(&item.schema, &mut refs);
        for name in refs {
            if let Some(target) = plan.by_rust(&name) {
                if target.file != file {
                    imports
                        .entry(target.file.clone())
                        .or_default()
                        .insert(target.arkts.clone());
                }
            }
        }
    }
    imports
}

fn render_type(item: &PlanType, plan: &Plan) -> Result<String, String> {
    if is_enum(&item.schema) {
        return render_enum(item, plan);
    }
    if is_tagged_enum(&item.schema) {
        return render_tagged_enum(item, plan);
    }
    if is_struct(&item.schema) {
        return render_struct(item, plan);
    }
    let text = ts_type(&item.schema, plan, &item.direction)?;
    Ok(format!(
        "export type {} = {}\n",
        item.arkts, text
    ))
}

fn enum_values(schema: &Value) -> Vec<String> {
    schema
        .get("enum")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn render_enum(item: &PlanType, _plan: &Plan) -> Result<String, String> {
    let values = enum_values(&item.schema);
    if values.is_empty() {
        return Ok(format!("export type {} = string\n", item.arkts));
    }
    // 编辑域现有调用点把枚举当运行时值（`EditorEditOutcome.Applied`），
    // 生成真正的 enum；其余域现以字面量 union 使用，保持 union 不动调用方。
    if item.file == "EditorDtos.ets" {
        let mut out = format!("export enum {} {{\n", item.arkts);
        for value in values {
            writeln!(out, "  {} = {},", pascal_ident(&value), literal(&value))
                .expect("写入 String 不会失败");
        }
        out.push_str("}\n");
        return Ok(out);
    }
    let union = values
        .iter()
        .map(|value| literal(value))
        .collect::<Vec<_>>()
        .join(" | ");
    Ok(format!("export type {} = {}\n", item.arkts, union))
}

fn pascal_ident(value: &str) -> String {
    let mut out = String::new();
    for part in value.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        "Empty".to_string()
    } else if out.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        format!("V{out}")
    } else {
        out
    }
}

fn decoder_name(arkts: &str) -> String {
    let base = arkts.strip_suffix("Dto").unwrap_or(arkts);
    // 历史函数名：StarMapStatsSummaryDto 的 decoder 叫 decodeStarMapStats。
    let base = match base {
        "StarMapStatsSummary" => "StarMapStats",
        // 历史函数名：AnnotationObjectLinkDto 的 decoder 叫 decodeAnnotationLink。
        "AnnotationObjectLink" => "AnnotationLink",
        other => other,
    };
    format!("decode{base}")
}

fn required_set(schema: &Value) -> BTreeSet<String> {
    schema
        .get("required")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn render_struct(item: &PlanType, plan: &Plan) -> Result<String, String> {
    let props = item
        .schema
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{} 缺少 properties", item.arkts))?;
    let required = required_set(&item.schema);

    let mut out = format!("export interface {} {{\n", item.arkts);
    for (name, schema) in props {
        let optional = !required.contains(name);
        let mut text = ts_type(schema, plan, &item.direction)?;
        if optional && item.direction == "out" {
            text = strip_null(&text);
        }
        let mark = if optional { "?" } else { "" };
        writeln!(out, "  {name}{mark}: {text}").expect("写入 String 不会失败");
    }
    out.push_str("}\n");
    Ok(out)
}

fn render_tagged_enum(item: &PlanType, plan: &Plan) -> Result<String, String> {
    let variants = item
        .schema
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{} 缺少 oneOf", item.arkts))?;

    // 判别字段：每个变体都有的 const 属性。
    let mut discriminator = String::new();
    for variant in variants {
        let props = variant
            .get("properties")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{} 的变体缺少 properties", item.arkts))?;
        if let Some((name, _)) = props.iter().find(|(_, value)| value.get("const").is_some()) {
            discriminator = name.clone();
            break;
        }
    }
    if discriminator.is_empty() {
        return Err(format!("{} 找不到判别字段", item.arkts));
    }

    struct Agg {
        types: BTreeSet<String>,
        present: usize,
        required_in_all: bool,
    }
    let mut fields: BTreeMap<String, Agg> = BTreeMap::new();
    let mut discriminator_values: BTreeSet<String> = BTreeSet::new();
    let variant_count = variants.len();

    for variant in variants {
        let props = variant
            .get("properties")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{} 的变体缺少 properties", item.arkts))?;
        let required = required_set(variant);
        if let Some(value) = props
            .get(&discriminator)
            .and_then(|schema| schema.get("const"))
            .and_then(Value::as_str)
        {
            discriminator_values.insert(literal(value));
        }
        for (name, schema) in props {
            if name == &discriminator {
                continue;
            }
            let text = ts_type(schema, plan, &item.direction)?;
            let entry = fields.entry(name.clone()).or_insert(Agg {
                types: BTreeSet::new(),
                present: 0,
                required_in_all: true,
            });
            entry.types.insert(text);
            entry.present += 1;
            entry.required_in_all &= required.contains(name);
        }
    }

    let mut out = format!("export interface {} {{\n", item.arkts);
    writeln!(
        out,
        "  {discriminator}: {}",
        discriminator_values.into_iter().collect::<Vec<_>>().join(" | ")
    )
    .expect("写入 String 不会失败");
    for (name, agg) in fields {
        let text = agg.types.into_iter().collect::<Vec<_>>().join(" | ");
        if agg.present == variant_count && agg.required_in_all {
            writeln!(out, "  {name}: {text}").expect("写入 String 不会失败");
        } else {
            // 变体特有字段允许缺席或显式 null；运行时由 custom decoder 按 type 分支校验。
            writeln!(out, "  {name}?: {text} | null").expect("写入 String 不会失败");
        }
    }
    out.push_str("}\n");
    Ok(out)
}

// ---------------------------------------------------------------------------
// Decoder 文件
// ---------------------------------------------------------------------------

fn decoder_file_name(dto_file: &str) -> String {
    let stem = dto_file.strip_suffix(".ets").unwrap_or(dto_file);
    let stem = stem.strip_suffix("Dtos").unwrap_or(stem);
    format!("{stem}WireDecoders.ets")
}

fn is_generated_decoder(item: &PlanType) -> bool {
    item.direction == "out" && item.decoder == "generated" && is_struct(&item.schema)
}

fn render_decoders_for_file(plan: &Plan, file: &str) -> Result<String, String> {
    let mut items: Vec<&PlanType> = plan
        .types
        .values()
        .filter(|item| item.file == file && is_generated_decoder(item))
        .collect();
    items.sort_by(|a, b| a.arkts.cmp(&b.arkts));

    // 先生成函数体，再按实际调用收集跨文件的 decoder 依赖。
    let mut decoder_text = String::new();
    let mut called_decoders: BTreeSet<String> = BTreeSet::new();
    for item in &items {
        let text = render_decoder(item, plan)?;
        collect_called_decoders(&text, &mut called_decoders);
        decoder_text.push_str(&text);
        decoder_text.push('\n');
    }

    // 数组元素需要枚举校验函数；只收集本文件 decoder 用到的枚举。
    let mut used_enums: BTreeSet<String> = BTreeSet::new();
    for item in &items {
        collect_enum_refs(&item.schema, plan, &mut used_enums);
    }

    // 类型 import：本文件声明的类型 + schema 里 $ref 到的类型 + 枚举。
    let mut type_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in &items {
        type_imports
            .entry(item.file.clone())
            .or_default()
            .insert(item.arkts.clone());
        collect_type_refs(&item.schema, plan, &mut type_imports);
    }
    for name in &used_enums {
        if let Some(target) = plan.by_rust(name) {
            type_imports
                .entry(target.file.clone())
                .or_default()
                .insert(target.arkts.clone());
        }
    }

    // 函数 import：本文件 decoder 调用了其他文件生成的/手写的 decoder。
    let mut function_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for name in &called_decoders {
        let Some(target_file) = decoder_function_file(plan, name) else {
            continue;
        };
        if target_file != file {
            function_imports
                .entry(target_file)
                .or_default()
                .insert(name.clone());
        }
    }

    let mut out = String::new();
    out.push_str(BLOCK_START);
    out.push('\n');
    out.push_str(
        "// 本块由 tools/bridge_codegen 从 Rust serde DTO 的 Schemars 序列化契约生成。\n\
         // 不要手改 decoder：新增/修改字段只改 core/writer_core 的 Rust DTO，然后运行\n\
         //   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .\n",
    );
    writeln!(
        out,
        "import {{ DecodeResult, ok, err, reqStr, optStr, reqNum, optNum, reqBool, optBool, \
         nullStr, nullNum, nullObj, reqObj, optObj, reqArray, optArray, nullArray, reqStrArray, \
         optStrArray, nullStrArray, reqNumArray, optNumArray, nullNumArray, decodeNumberTuple }} \
         from './WireDecodeSupport'"
    )
    .expect("写入 String 不会失败");
    for (target_file, names) in type_imports {
        writeln!(
            out,
            "import {{ {} }} from '../dto/{}'",
            names.into_iter().collect::<Vec<_>>().join(", "),
            target_file.trim_end_matches(".ets")
        )
        .expect("写入 String 不会失败");
    }
    for (target_file, names) in function_imports {
        writeln!(
            out,
            "import {{ {} }} from './{}'",
            names.into_iter().collect::<Vec<_>>().join(", "),
            decoder_file_name(&target_file).trim_end_matches(".ets")
        )
        .expect("写入 String 不会失败");
    }
    out.push('\n');

    for name in &used_enums {
        if let Some(item) = plan.by_rust(name) {
            out.push_str(&render_enum_predicate(item)?);
            out.push('\n');
        }
    }

    out.push_str(&decoder_text);
    out.push_str(BLOCK_END);
    out.push('\n');
    Ok(out)
}

/// 收集生成文本里实际调用的 decoder 函数名（忽略共享 helper）。
fn collect_called_decoders(text: &str, out: &mut BTreeSet<String>) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 6 <= bytes.len() {
        if &text[i..i + 6] == "decode" && (i == 0 || !is_ident_byte(bytes[i - 1])) {
            let mut j = i + 6;
            while j < bytes.len() && is_ident_byte(bytes[j]) {
                j += 1;
            }
            let name = &text[i..j];
            if name != "decodeNumberTuple" {
                out.insert(name.to_string());
            }
            i = j;
        } else {
            i += 1;
        }
    }
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn collect_type_refs(
    schema: &Value,
    plan: &Plan,
    out: &mut BTreeMap<String, BTreeSet<String>>,
) {
    if let Some(name) = ref_name(schema) {
        if let Some(item) = plan.by_rust(name) {
            out.entry(item.file.clone())
                .or_default()
                .insert(item.arkts.clone());
            return;
        }
    }
    match schema {
        Value::Object(map) => {
            for (key, child) in map {
                if key != "$ref" {
                    collect_type_refs(child, plan, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_type_refs(item, plan, out);
            }
        }
        _ => {}
    }
}

/// decoder 函数名 -> 所属 DTO 文件；手写 decoder 也在这里登记。
fn decoder_function_file(plan: &Plan, name: &str) -> Option<String> {
    for item in plan.types.values() {
        if item.direction != "out" {
            continue;
        }
        if item.decoder == "generated" || item.decoder == "custom" {
            if decoder_name(&item.arkts) == name {
                return Some(item.file.clone());
            }
        }
    }
    match name {
        "decodeAnnotationObjectRef" => Some("AnnotationDtos.ets".to_string()),
        _ => None,
    }
}

fn collect_enum_refs(schema: &Value, plan: &Plan, out: &mut BTreeSet<String>) {
    match schema {
        Value::Object(map) => {
            if let Some(name) = ref_name(schema) {
                if let Some(item) = plan.by_rust(name) {
                    if is_enum(&item.schema) {
                        out.insert(name.to_string());
                    }
                }
            }
            for (key, child) in map {
                if key != "$ref" {
                    collect_enum_refs(child, plan, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_enum_refs(item, plan, out);
            }
        }
        _ => {}
    }
}

fn render_enum_predicate(item: &PlanType) -> Result<String, String> {
    let values = enum_values(&item.schema);
    let list = values
        .iter()
        .map(|value| literal(value))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        "function is{} (value: Object): boolean {{\n  if (typeof value !== 'string') {{ return false }}\n  const text: string = value\n  return [{}].includes(text)\n}}\n",
        item.arkts, list
    ))
}

fn render_decoder(item: &PlanType, plan: &Plan) -> Result<String, String> {
    let props = item
        .schema
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{} 缺少 properties", item.arkts))?;
    let required = required_set(&item.schema);

    let mut body = String::new();
    let mut assignments = Vec::new();
    // 字段 value 已被解码局部变量占用，例如 WritingStatsRecord.value。
    let output = if props.contains_key("value") {
        "__wireDecoded"
    } else {
        "value"
    };
    for (name, schema) in props {
        let optional = !required.contains(name);
        let expr = emit_field(item, plan, name, schema, optional, &mut body)?;
        assignments.push(format!("{name}: {expr}"));
    }

    let mut out = String::new();
    writeln!(
        out,
        "export function {}(data: Object): DecodeResult<{}> {{",
        decoder_name(&item.arkts), item.arkts
    )
    .expect("写入 String 不会失败");
    writeln!(
        out,
        "  if (typeof data !== 'object' || data === null || Array.isArray(data)) {{\n    return err<{}>('{}: expected object')\n  }}",
        item.arkts, item.arkts
    )
    .expect("写入 String 不会失败");
    out.push_str(&body);
    writeln!(
        out,
        "  const {output}: {} = {{ {} }}",
        item.arkts,
        assignments.join(", ")
    )
    .expect("写入 String 不会失败");
    writeln!(out, "  return ok<{}>({output})", item.arkts).expect("写入 String 不会失败");
    out.push_str("}\n");
    Ok(out)
}

fn emit_field(
    owner: &PlanType,
    plan: &Plan,
    name: &str,
    schema: &Value,
    optional: bool,
    body: &mut String,
) -> Result<String, String> {
    let (inner, nullable) = nullable_of(schema);
    // 序列化契约里 `skip_serializing_if` 的字段只可能缺席，不会是 null。
    let optional = optional;
    let nullable = nullable && !optional;
    let path = format!("{}.{}", owner.arkts, name);
    let raw_var = format!("{name}R");
    let value_var = name.to_string();
    let value_ty = if nullable {
        format!("{} | null", ts_type(&inner, plan, &owner.direction)?)
    } else if optional {
        format!("{} | undefined", ts_type(&inner, plan, &owner.direction)?)
    } else {
        ts_type(&inner, plan, &owner.direction)?
    };

    // 枚举（含 $ref 到枚举）：先取字符串，再按值集合校验。
    if let Some(reference) = ref_name(&inner) {
        if let Some(target) = plan.by_rust(reference) {
            if is_enum(&target.schema) {
                return emit_enum_value(
                    owner, target, name, &raw_var, &value_var, &path, optional, nullable, body,
                );
            }
            return emit_object_value(
                owner, target, name, &raw_var, &value_var, &path, optional, nullable, body,
            );
        }
        return Err(format!("$ref {reference} 未进入生成计划"));
    }
    if is_enum(&inner) {
        let pseudo = PlanType {
            rust: name.to_string(),
            arkts: format!("{}{}", owner.arkts, pascal_ident(name)),
            file: owner.file.clone(),
            direction: owner.direction.clone(),
            decoder: "none".to_string(),
            schema: inner.clone(),
        };
        return emit_enum_value(
            owner, &pseudo, name, &raw_var, &value_var, &path, optional, nullable, body,
        );
    }
    if inner.get("type").and_then(Value::as_str) == Some("array") {
        return emit_array_value(
            owner, plan, name, &inner, &raw_var, &value_var, &path, optional, nullable, body,
        );
    }

    let kind = inner.get("type").and_then(Value::as_str);
    let helper = match kind {
        Some("string") => "Str",
        Some("integer" | "number") => "Num",
        Some("boolean") => "Bool",
        _ => {
            // JSON Schema 的 `true` / 未知结构：保留原始 JSON 值，不伪造校验。
            let ty = ts_type(&inner, plan, &owner.direction)?;
            writeln!(
                body,
                "  const {value_var}: {ty} = (data as Record<string, Object>)['{name}'] as Object as {ty}"
            )
            .expect("写入 String 不会失败");
            return Ok(value_var);
        }
    };

    if optional {
        writeln!(
            body,
            "  const {raw_var} = opt{helper}(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  const {value_var}: {value_ty} = {raw_var}.value",
            owner.arkts
        )
        .expect("写入 String 不会失败");
    } else if nullable {
        writeln!(
            body,
            "  const {raw_var} = null{helper}(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  const {value_var}: {value_ty} = {raw_var}.value ?? null",
            owner.arkts
        )
        .expect("写入 String 不会失败");
    } else {
        writeln!(
            body,
            "  const {raw_var} = req{helper}(data, '{name}')\n  if (!{raw_var}.ok || {raw_var}.value === undefined) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'missing or wrong type'}}`) }}\n  const {value_var}: {value_ty} = {raw_var}.value",
            owner.arkts
        )
        .expect("写入 String 不会失败");
    }
    Ok(value_var)
}

#[allow(clippy::too_many_arguments)]
fn emit_object_value(
    owner: &PlanType,
    target: &PlanType,
    name: &str,
    raw_var: &str,
    value_var: &str,
    path: &str,
    optional: bool,
    nullable: bool,
    body: &mut String,
) -> Result<String, String> {
    let ty = target.arkts.clone();
    if optional {
        writeln!(
            body,
            "  const {raw_var} = optObj(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  let {value_var}: {ty} | undefined = undefined\n  if ({raw_var}.value !== undefined) {{\n    const {name}Decoded = {}({raw_var}.value)\n    if (!{name}Decoded.ok || {name}Decoded.value === undefined) {{ return err<{}>(`{path}: ${{{name}Decoded.error ?? 'decode failed'}}`) }}\n    {value_var} = {name}Decoded.value\n  }}",
            owner.arkts, decoder_name(&ty), owner.arkts
        )
        .expect("写入 String 不会失败");
    } else if nullable {
        writeln!(
            body,
            "  const {raw_var} = nullObj(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  let {value_var}: {ty} | null = null\n  if ({raw_var}.value !== null && {raw_var}.value !== undefined) {{\n    const {name}Decoded = {}({raw_var}.value)\n    if (!{name}Decoded.ok || {name}Decoded.value === undefined) {{ return err<{}>(`{path}: ${{{name}Decoded.error ?? 'decode failed'}}`) }}\n    {value_var} = {name}Decoded.value\n  }}",
            owner.arkts, decoder_name(&ty), owner.arkts
        )
        .expect("写入 String 不会失败");
    } else {
        writeln!(
            body,
            "  const {raw_var} = reqObj(data, '{name}')\n  if (!{raw_var}.ok || {raw_var}.value === undefined) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'missing object'}}`) }}\n  const {name}Decoded = {}({raw_var}.value)\n  if (!{name}Decoded.ok || {name}Decoded.value === undefined) {{ return err<{}>(`{path}: ${{{name}Decoded.error ?? 'decode failed'}}`) }}\n  const {value_var}: {ty} = {name}Decoded.value",
            owner.arkts, decoder_name(&ty), owner.arkts
        )
        .expect("写入 String 不会失败");
    }
    Ok(value_var.to_string())
}

#[allow(clippy::too_many_arguments)]
fn emit_enum_value(
    owner: &PlanType,
    target: &PlanType,
    name: &str,
    raw_var: &str,
    value_var: &str,
    path: &str,
    optional: bool,
    nullable: bool,
    body: &mut String,
) -> Result<String, String> {
    let ty = target.arkts.clone();
    if optional {
        writeln!(
            body,
            "  const {raw_var} = optStr(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  const {name}Raw: string | undefined = {raw_var}.value\n  if ({name}Raw !== undefined && !is{ty}({name}Raw)) {{ return err<{}>(`{path}: unknown enum value`) }}\n  const {value_var}: {ty} | undefined = {name}Raw === undefined ? undefined : {name}Raw as {ty}",
            owner.arkts, owner.arkts
        )
        .expect("写入 String 不会失败");
    } else if nullable {
        writeln!(
            body,
            "  const {raw_var} = nullStr(data, '{name}')\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}\n  let {value_var}: {ty} | null = null\n  if ({raw_var}.value !== null && {raw_var}.value !== undefined) {{\n    if (!is{ty}({raw_var}.value)) {{ return err<{}>(`{path}: unknown enum value`) }}\n    {value_var} = {raw_var}.value as {ty}\n  }}",
            owner.arkts, owner.arkts
        )
        .expect("写入 String 不会失败");
    } else {
        writeln!(
            body,
            "  const {raw_var} = reqStr(data, '{name}')\n  if (!{raw_var}.ok || {raw_var}.value === undefined) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'missing enum'}}`) }}\n  if (!is{ty}({raw_var}.value)) {{ return err<{}>(`{path}: unknown enum value`) }}\n  const {value_var}: {ty} = {raw_var}.value as {ty}",
            owner.arkts, owner.arkts
        )
        .expect("写入 String 不会失败");
    }
    Ok(value_var.to_string())
}

#[allow(clippy::too_many_arguments)]
fn emit_array_value(
    owner: &PlanType,
    plan: &Plan,
    name: &str,
    schema: &Value,
    raw_var: &str,
    value_var: &str,
    path: &str,
    optional: bool,
    nullable: bool,
    body: &mut String,
) -> Result<String, String> {
    let item_schema = schema
        .get("items")
        .or_else(|| {
            schema
                .get("prefixItems")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
        })
        .ok_or_else(|| format!("{path}: 数组缺少 items"))?;
    let item_ty = ts_type(item_schema, plan, &owner.direction)?;
    let base_ty = ts_type(schema, plan, &owner.direction)?;
    let value_ty = if nullable {
        format!("{base_ty} | null")
    } else if optional {
        format!("{base_ty} | undefined")
    } else {
        base_ty
    };

    let accessor = if optional {
        format!("optArray(data, '{name}')")
    } else if nullable {
        format!("nullArray(data, '{name}')")
    } else {
        format!("reqArray(data, '{name}')")
    };
    writeln!(
        body,
        "  const {raw_var} = {accessor}\n  if (!{raw_var}.ok) {{ return err<{}>(`{path}: ${{{raw_var}.error ?? 'invalid'}}`) }}",
        owner.arkts
    )
    .expect("写入 String 不会失败");

    if optional {
        writeln!(
            body,
            "  let {value_var}: {value_ty} = undefined\n  if ({raw_var}.value !== undefined) {{"
        )
        .expect("写入 String 不会失败");
    } else if nullable {
        writeln!(
            body,
            "  let {value_var}: {value_ty} = null\n  if ({raw_var}.value !== null && {raw_var}.value !== undefined) {{"
        )
        .expect("写入 String 不会失败");
    } else {
        writeln!(
            body,
            "  const {name}Src: Object[] = {raw_var}.value ?? []\n  const {value_var}: {value_ty} = []"
        )
        .expect("写入 String 不会失败");
        writeln!(body, "  {{").expect("写入 String 不会失败");
    }

    if optional || nullable {
        writeln!(
            body,
            "    const {name}Src: Object[] = {raw_var}.value as Object[]\n    const {name}Items: {item_ty}[] = []"
        )
        .expect("写入 String 不会失败");
    }

    let items_name = format!("{name}Items");
    let out_name = if optional || nullable { items_name.as_str() } else { value_var.as_ref() };
    writeln!(body, "    for (let i = 0; i < {name}Src.length; i++) {{").expect("写入 String 不会失败");
    writeln!(body, "      const item: Object = {name}Src[i]").expect("写入 String 不会失败");
    emit_array_item(owner, plan, item_schema, out_name, path, body)?;
    writeln!(body, "    }}").expect("写入 String 不会失败");

    if optional || nullable {
        writeln!(body, "    {value_var} = {name}Items").expect("写入 String 不会失败");
        writeln!(body, "  }}").expect("写入 String 不会失败");
    } else {
        // 非空数组：上面已把 items 直接声明为 value_var。
        writeln!(body, "  }}").expect("写入 String 不会失败");
    }
    Ok(value_var.to_string())
}

fn emit_array_item(
    owner: &PlanType,
    plan: &Plan,
    item_schema: &Value,
    out_var: &str,
    path: &str,
    body: &mut String,
) -> Result<(), String> {
    if let Some(reference) = ref_name(item_schema) {
        let target = plan
            .by_rust(reference)
            .ok_or_else(|| format!("$ref {reference} 未进入生成计划"))?;
        if is_enum(&target.schema) {
            let ty = target.arkts.clone();
            writeln!(
                body,
                "      if (!is{ty}(item)) {{ return err<{}>(`{path}: item ${{i}} is not {ty}`) }}\n      {out_var}.push(item as {ty})",
                owner.arkts
            )
            .expect("写入 String 不会失败");
            return Ok(());
        }
        writeln!(
            body,
            "      const itemR = {}(item)\n      if (!itemR.ok || itemR.value === undefined) {{ return err<{}>(`{path}: item ${{i}}: ${{itemR.error ?? 'decode failed'}}`) }}\n      {out_var}.push(itemR.value)",
            decoder_name(&target.arkts), owner.arkts
        )
        .expect("写入 String 不会失败");
        return Ok(());
    }
    if is_enum(item_schema) {
        let values = enum_values(item_schema);
        let list = values
            .iter()
            .map(|value| literal(value))
            .collect::<Vec<_>>()
            .join(", ");
        let ty = values
            .iter()
            .map(|value| literal(value))
            .collect::<Vec<_>>()
            .join(" | ");
        writeln!(
            body,
            "      if (typeof item !== 'string' || ![{list}].includes(item)) {{ return err<{}>(`{path}: item ${{i}} has unknown value`) }}\n      {out_var}.push(item as {ty})",
            owner.arkts
        )
        .expect("写入 String 不会失败");
        return Ok(());
    }
    match item_schema.get("type").and_then(Value::as_str) {
        Some("string") => writeln!(
            body,
            "      if (typeof item !== 'string') {{ return err<{}>(`{path}: item ${{i}} is not string`) }}\n      {out_var}.push(item as string)",
            owner.arkts
        )
        .expect("写入 String 不会失败"),
        Some("integer" | "number") => writeln!(
            body,
            "      if (typeof item !== 'number') {{ return err<{}>(`{path}: item ${{i}} is not number`) }}\n      {out_var}.push(item as number)",
            owner.arkts
        )
        .expect("写入 String 不会失败"),
        Some("array") => writeln!(
            body,
            "      const pair = decodeNumberTuple(item, `{path}[${{i}}]`)\n      if (!pair.ok || pair.value === undefined) {{ return err<{}>(`{path}: ${{pair.error ?? 'invalid tuple'}}`) }}\n      {out_var}.push(pair.value)",
            owner.arkts
        )
        .expect("写入 String 不会失败"),
        other => {
            return Err(format!("{path}: 不支持的数组元素 schema type {other:?}"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 写盘 / 校验
// ---------------------------------------------------------------------------

/// 把生成块合入已有文件：有 `<wire-generated>` 标记时只替换块，保留手写区。
pub fn merge_block(existing: &str, block: &str) -> Result<String, String> {
    let Some(start) = existing.find(BLOCK_START) else {
        return Ok(format!("{block}\n"));
    };
    let Some(end_rel) = existing[start..].find(BLOCK_END) else {
        return Err("已有生成文件的起始标记没有对应的结束标记".to_string());
    };
    let end = start + end_rel + BLOCK_END.len();
    let mut merged = String::new();
    merged.push_str(&existing[..start]);
    merged.push_str(block.trim_end_matches('\n'));
    merged.push_str(&existing[end..]);
    Ok(merged)
}

pub fn apply(repo: &Path, generated: &Generated, check_only: bool) -> Result<(), String> {
    let mut stale = Vec::new();
    for (path, block) in &generated.files {
        let existing = std::fs::read_to_string(path).unwrap_or_default();
        let merged = merge_block(&existing, block)?;
        if check_only {
            if normalize(&merged) != normalize(&existing) {
                stale.push(format!("  {} 已过期", display(repo, path)));
            }
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| format!("创建 {} 失败: {err}", parent.display()))?;
            }
            std::fs::write(path, merged)
                .map_err(|err| format!("写入 {} 失败: {err}", path.display()))?;
        }
    }
    if check_only && !stale.is_empty() {
        return Err(format!(
            "ArkTS DTO/decoder 生成产物已过期：\n{}",
            stale.join("\n")
        ));
    }
    Ok(())
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

fn display(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo).unwrap_or(path).display().to_string()
}
