//! ArkTS 解码器与生成块合并。

use super::*;

pub fn render_decoders_for_file(plan: &Plan, file: &str) -> Result<String, String> {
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
pub(super) fn collect_called_decoders(text: &str, out: &mut BTreeSet<String>) {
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

pub(super) fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub(super) fn collect_type_refs(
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
pub(super) fn decoder_function_file(plan: &Plan, name: &str) -> Option<String> {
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

pub(super) fn collect_enum_refs(schema: &Value, plan: &Plan, out: &mut BTreeSet<String>) {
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

pub(super) fn render_enum_predicate(item: &PlanType) -> Result<String, String> {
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

pub(super) fn render_decoder(item: &PlanType, plan: &Plan) -> Result<String, String> {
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

pub(super) fn emit_field(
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
pub(super) fn emit_object_value(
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
pub(super) fn emit_enum_value(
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
pub(super) fn emit_array_value(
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

pub(super) fn emit_array_item(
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

pub(super) fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

pub(super) fn display(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo).unwrap_or(path).display().to_string()
}
