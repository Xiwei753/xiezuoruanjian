//! ArkTS DTO 文件与解码器渲染。

use super::*;

pub(super) fn render_dto_file(plan: &Plan, file: &str) -> Result<String, String> {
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

pub(super) fn collect_imports(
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

pub(super) fn render_type(item: &PlanType, plan: &Plan) -> Result<String, String> {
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

pub(super) fn enum_values(schema: &Value) -> Vec<String> {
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

pub(super) fn render_enum(item: &PlanType, _plan: &Plan) -> Result<String, String> {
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

pub(super) fn pascal_ident(value: &str) -> String {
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

pub(super) fn decoder_name(arkts: &str) -> String {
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

pub(super) fn required_set(schema: &Value) -> BTreeSet<String> {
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

pub(super) fn render_struct(item: &PlanType, plan: &Plan) -> Result<String, String> {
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

pub(super) fn render_tagged_enum(item: &PlanType, plan: &Plan) -> Result<String, String> {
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

pub(super) fn decoder_file_name(dto_file: &str) -> String {
    let stem = dto_file.strip_suffix(".ets").unwrap_or(dto_file);
    let stem = stem.strip_suffix("Dtos").unwrap_or(stem);
    format!("{stem}WireDecoders.ets")
}

pub(super) fn is_generated_decoder(item: &PlanType) -> bool {
    item.direction == "out" && item.decoder == "generated" && is_struct(&item.schema)
}

mod decoders;
use decoders::*;
pub use decoders::{apply, merge_block, render_decoders_for_file};
