//! C header、NAPI 与 ArkTS 渲染。

use super::*;

pub(super) fn render_header(defs: &[FunctionDef]) -> String {
    let mut out = String::new();
    out.push_str("// 素笺 Core C ABI —— HarmonyOS 桥接声明。\n");
    out.push_str(&format!("// {GENERATED_BANNER}\n"));
    out.push_str("// 重新生成：\n");
    out.push_str("//   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .\n");
    out.push_str("//\n");
    out.push_str("// 所有权：返回 char* 的函数由 Core 分配，调用方必须用 writer_core_free_string 释放。\n");
    out.push_str("\n#ifndef WRITER_CORE_BRIDGE_H\n#define WRITER_CORE_BRIDGE_H\n\n");
    out.push_str("#include <cstdint>\n\n");
    out.push_str("#ifdef __cplusplus\nextern \"C\" {\n#endif\n");

    let mut ordered: Vec<&FunctionDef> = defs.iter().collect();
    ordered.sort_by(|a, b| {
        a.source_rank
            .cmp(&b.source_rank)
            .then_with(|| a.rust.cmp(&b.rust))
    });
    // 历史别名会让同一个 Rust 导出出现多次，header 里只声明一次。
    ordered.dedup_by(|a, b| a.rust == b.rust);

    let mut current_source = String::new();
    for item in ordered {
        if item.source != current_source {
            if !current_source.is_empty() {
                out.push('\n');
            }
            current_source = item.source.clone();
            let _ = writeln!(out, "// ── {current_source} ──");
        }
        if !item.docs.is_empty() {
            for line in &item.docs {
                if line.is_empty() {
                    out.push_str("//\n");
                } else if line.starts_with('#') {
                    // Rust doc 的 markdown 标题在 C 头里降成普通标签，避免满屏 `# Safety`。
                    let heading = line.trim_start_matches('#').trim();
                    let _ = writeln!(out, "// {}:", heading.trim_end_matches(':'));
                } else {
                    let _ = writeln!(out, "// {line}");
                }
            }
        }
        let _ = writeln!(out, "{};", c_declaration(item));
    }

    out.push_str("\n#ifdef __cplusplus\n}\n#endif\n\n#endif  // WRITER_CORE_BRIDGE_H\n");
    out
}

pub(super) fn c_declaration(def: &FunctionDef) -> String {
    let params = if def.params.is_empty() {
        "void".to_string()
    } else {
        def.params
            .iter()
            .map(|param| format!("{} {}", param.ty.c_type(), param.name))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("{} {}({})", def.ret.c_type(), def.rust, params)
}

// ---------------------------------------------------------------------------
// 生成：NAPI handler
// ---------------------------------------------------------------------------

pub(super) fn render_napi_methods(planned: &[Planned]) -> String {
    let mut out = String::new();
    out.push_str(&format!("// {GENERATED_BANNER}\n"));
    out.push_str("//\n");
    out.push_str("// 由 napi_init.cpp 在 ReturnJsonString / napi_arg_* / NapiCoreAsync* 之后 include。\n");
    out.push_str("// 普通函数在这里完成参数搬运，特殊函数（自定义线程/资源/回调）的 handler\n");
    out.push_str("// 仍由 napi_init.cpp、napi_correction.cpp 手写，注册表统一引用它们。\n");

    for item in planned {
        if item.custom.is_some() {
            continue;
        }
        out.push('\n');
        match item.mode {
            Mode::Sync => out.push_str(&render_sync_handler(item)),
            Mode::Async => out.push_str(&render_async_handler(item)),
        }
    }
    out
}

pub(super) fn render_sync_handler(item: &Planned) -> String {
    let def = &item.def;
    let handler = format!("Napi_{}", item.napi);
    let mut out = String::new();

    let _ = writeln!(
        out,
        "// {} ← {}（同步）",
        item.napi, def.rust
    );
    let _ = writeln!(
        out,
        "static napi_value {handler}(napi_env env, napi_callback_info info) {{"
    );

    if def.params.is_empty() {
        let _ = writeln!(out, "    (void)info;");
        let call = format!("{}()", def.rust);
        emit_sync_return(&mut out, def.ret, &call);
        out.push_str("}\n");
        return out;
    }

    let count = def.params.len();
    let _ = writeln!(out, "    napi_value argv[{count}] = {{nullptr}};");
    let _ = writeln!(out, "    size_t argc = {count};");
    let _ = writeln!(
        out,
        "    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {{"
    );
    let _ = writeln!(out, "        return {};", invalid_arg_exit(def.ret));
    out.push_str("    }\n");
    out.push_str(&render_arg_reads(def));
    out.push('\n');
    let call = format!("{}({})", def.rust, call_args(def));
    emit_sync_return(&mut out, def.ret, &call);
    out.push_str("}\n");
    out
}

pub(super) fn render_async_handler(item: &Planned) -> String {
    let def = &item.def;
    let handler = format!("Napi_{}", item.napi);
    let pack_ty = format!("NapiPack_{}", item.napi);
    let call_fn = format!("NapiCall_{}", item.napi);
    let mut out = String::new();

    let _ = writeln!(
        out,
        "// {} ← {}（Node-API async work：参数在 JS 线程读入，C ABI 在线程池执行）",
        item.napi, def.rust
    );
    out.push_str("namespace {\n");
    let _ = writeln!(out, "struct {pack_ty} {{");
    for (index, param) in def.params.iter().enumerate() {
        let field = format!("arg{index}");
        let field_ty = match param.ty {
            RustTy::CStr => "NapiStringArg".to_string(),
            RustTy::Bool => "bool".to_string(),
            RustTy::I32 => "int32_t".to_string(),
            RustTy::I64 => "int64_t".to_string(),
            RustTy::U32 => "uint32_t".to_string(),
            RustTy::U64 => "uint64_t".to_string(),
            RustTy::F64 => "double".to_string(),
            other => die(&format!("{}: 参数类型 {other:?} 不支持异步绑定", def.rust)),
        };
        let _ = writeln!(out, "    {field_ty} {field};");
    }
    out.push_str("};\n}  // namespace\n");

    let result_ty = if def.ret == RustTy::Bool { "bool" } else { "char*" };
    let _ = writeln!(out, "static {result_ty} {call_fn}(void* pack) {{");
    let _ = writeln!(out, "    auto* args = static_cast<{pack_ty}*>(pack);");
    let call = format!("{}({})", def.rust, pack_call_args(def));
    let _ = writeln!(out, "    return {call};");
    out.push_str("}\n");

    let _ = writeln!(out, "static napi_value {handler}(napi_env env, napi_callback_info info) {{");

    let count = def.params.len().max(1);
    let _ = writeln!(out, "    napi_value argv[{count}] = {{nullptr}};");
    let _ = writeln!(out, "    size_t argc = {count};");
    let _ = writeln!(
        out,
        "    if (napi_get_cb_info(env, info, &argc, argv, nullptr, nullptr) != napi_ok) {{"
    );
    let _ = writeln!(out, "        return {};", invalid_arg_exit(def.ret));
    out.push_str("    }\n");
    let _ = writeln!(out, "    auto* pack = new (std::nothrow) {pack_ty}();");
    let _ = writeln!(out, "    if (pack == nullptr) {{");
    let _ = writeln!(out, "        return {};", invalid_arg_exit(def.ret));
    out.push_str("    }\n");
    if def.params.is_empty() {
        let _ = writeln!(out, "    (void)argc;");
    } else {
        out.push_str(&render_pack_arg_reads(def));
    }
    let submit = if def.ret == RustTy::Bool {
        "NapiCoreAsyncSubmitBool"
    } else {
        "NapiCoreAsyncSubmitJson"
    };
    let _ = writeln!(
        out,
        "    return {submit}(env, \"{}\", pack, {call_fn}, NapiCoreDeletePack<{pack_ty}>);",
        item.napi
    );
    out.push_str("}\n");
    out
}

/// 参数读取：字符串用 RAII 副本，标量按 JS 安全整数/浮点规则校验。
pub(super) fn render_arg_reads(def: &FunctionDef) -> String {
    let mut out = String::new();
    let mut checks: Vec<String> = Vec::new();

    for (index, param) in def.params.iter().enumerate() {
        let var = format!("arg{index}");
        match param.ty {
            RustTy::CStr => {
                let _ = writeln!(out, "    NapiStringArg {var};");
                checks.push(format!("!napi_arg_get_string(env, argv[{index}], {var}.out())"));
            }
            RustTy::Bool => {
                let _ = writeln!(out, "    bool {var} = false;");
                checks.push(format!("!napi_arg_get_bool(env, argv[{index}], &{var})"));
            }
            RustTy::I32 => {
                let _ = writeln!(out, "    int32_t {var} = 0;");
                checks.push(format!("!napi_arg_get_i32(env, argv[{index}], &{var})"));
            }
            RustTy::I64 => {
                let _ = writeln!(out, "    int64_t {var} = 0;");
                checks.push(format!("!napi_arg_get_i64(env, argv[{index}], &{var})"));
            }
            RustTy::U32 => {
                let _ = writeln!(out, "    uint32_t {var} = 0;");
                checks.push(format!("!napi_arg_get_u32(env, argv[{index}], &{var})"));
            }
            RustTy::U64 => {
                let _ = writeln!(out, "    uint64_t {var} = 0;");
                checks.push(format!("!napi_arg_get_u64(env, argv[{index}], &{var})"));
            }
            RustTy::F64 => {
                let _ = writeln!(out, "    double {var} = 0.0;");
                checks.push(format!("!napi_arg_get_f64(env, argv[{index}], &{var})"));
            }
            other => die(&format!("{}: 参数类型 {other:?} 不支持", def.rust)),
        }
    }

    out.push_str(&render_condition_checks(&checks, invalid_arg_exit(def.ret), None));
    out
}

pub(super) fn render_pack_arg_reads(def: &FunctionDef) -> String {
    let mut out = String::new();
    let mut checks: Vec<String> = Vec::new();

    for (index, param) in def.params.iter().enumerate() {
        let target = format!("pack->arg{index}");
        match param.ty {
            RustTy::CStr => {
                checks.push(format!("!napi_arg_get_string(env, argv[{index}], {target}.out())"));
            }
            RustTy::Bool => {
                checks.push(format!("!napi_arg_get_bool(env, argv[{index}], &{target})"));
            }
            RustTy::I32 => {
                checks.push(format!("!napi_arg_get_i32(env, argv[{index}], &{target})"));
            }
            RustTy::I64 => {
                checks.push(format!("!napi_arg_get_i64(env, argv[{index}], &{target})"));
            }
            RustTy::U32 => {
                checks.push(format!("!napi_arg_get_u32(env, argv[{index}], &{target})"));
            }
            RustTy::U64 => {
                checks.push(format!("!napi_arg_get_u64(env, argv[{index}], &{target})"));
            }
            RustTy::F64 => {
                checks.push(format!("!napi_arg_get_f64(env, argv[{index}], &{target})"));
            }
            other => die(&format!("{}: 参数类型 {other:?} 不支持异步绑定", def.rust)),
        }
    }

    out.push_str(&render_condition_checks(
        &checks,
        invalid_arg_exit(def.ret),
        Some("        delete pack;\n"),
    ));
    out
}

/// 把若干 `!napi_arg_*` 断言拼成单条 if 条件：`||` 收在行尾，只有一条时保持单行。
pub(super) fn render_condition_checks(checks: &[String], invalid_exit: &str, prelude: Option<&str>) -> String {
    let mut out = String::new();
    if checks.is_empty() {
        return out;
    }
    for (index, check) in checks.iter().enumerate() {
        let last = index + 1 == checks.len();
        let prefix = if index == 0 { "    if (" } else { "        || " };
        let suffix = if last { ") {" } else { "" };
        let _ = writeln!(out, "{prefix}{check}{suffix}");
    }
    if let Some(prelude) = prelude {
        out.push_str(prelude);
    }
    let _ = writeln!(out, "        return {invalid_exit};");
    out.push_str("    }\n");
    out
}

pub(super) fn call_args(def: &FunctionDef) -> String {
    (0..def.params.len())
        .map(|index| match def.params[index].ty {
            RustTy::CStr => format!("arg{index}.get()"),
            _ => format!("arg{index}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn pack_call_args(def: &FunctionDef) -> String {
    (0..def.params.len())
        .map(|index| match def.params[index].ty {
            RustTy::CStr => format!("args->arg{index}.get()"),
            _ => format!("args->arg{index}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn invalid_arg_exit(ret: RustTy) -> &'static str {
    if ret.is_json_return() {
        "napi_arg_invalid_result(env)"
    } else {
        "napi_arg_throw_invalid(env, \"Invalid native argument\")"
    }
}

pub(super) fn emit_sync_return(out: &mut String, ret: RustTy, call: &str) {
    match ret {
        RustTy::MutCStr => {
            let _ = writeln!(out, "    return ReturnJsonString(env, {call});");
        }
        RustTy::I32 => {
            let _ = writeln!(out, "    napi_value result = nullptr;");
            let _ = writeln!(
                out,
                "    if (napi_create_int32(env, {call}, &result) != napi_ok) {{"
            );
            let _ = writeln!(
                out,
                "        napi_throw_error(env, \"E_NAPI_NUMBER\", \"Failed to create int32 result\");"
            );
            let _ = writeln!(out, "        return nullptr;");
            out.push_str("    }\n");
            out.push_str("    return result;\n");
        }
        RustTy::Bool => {
            let _ = writeln!(out, "    napi_value result = nullptr;");
            let _ = writeln!(out, "    if (napi_get_boolean(env, {call}, &result) != napi_ok) {{");
            let _ = writeln!(
                out,
                "        napi_throw_error(env, \"E_NAPI_BOOLEAN\", \"Failed to create boolean result\");"
            );
            let _ = writeln!(out, "        return nullptr;");
            out.push_str("    }\n");
            out.push_str("    return result;\n");
        }
        RustTy::Unit => {
            let _ = writeln!(out, "    {call};");
            out.push_str("    napi_value result = nullptr;\n");
            out.push_str("    napi_get_undefined(env, &result);\n");
            out.push_str("    return result;\n");
        }
        other => die(&format!("返回值类型 {other:?} 还不是合法的 C ABI 返回类型")),
    }
}

// ---------------------------------------------------------------------------
// 生成：NAPI 注册表
// ---------------------------------------------------------------------------

pub(super) fn render_napi_descriptors(planned: &[Planned], cxx_only: &[PlannedCxxOnly]) -> String {
    let mut rows: Vec<(String, String)> = Vec::new();
    for item in planned {
        let handler = match &item.custom {
            Some(handler) => handler.clone(),
            None => format!("Napi_{}", item.napi),
        };
        rows.push((item.napi.clone(), handler));
    }
    for item in cxx_only {
        rows.push((item.napi.clone(), item.handler.clone()));
    }
    rows.sort();

    let mut out = String::new();
    out.push_str(&format!("// {GENERATED_BANNER}\n"));
    out.push_str("//\n");
    out.push_str("// 注册表与 handler / ArkTS 声明同源；custom 条目的 handler 由手写 C++ 提供。\n");
    out.push_str("static const napi_property_descriptor kNapiCoreDescriptors[] = {\n");
    for (napi, handler) in rows {
        let _ = writeln!(
            out,
            "    {{\"{napi}\", nullptr, {handler}, nullptr, nullptr, nullptr, napi_default, nullptr}},"
        );
    }
    out.push_str("};\n");
    out.push_str(
        "static const size_t kNapiCoreDescriptorCount =\n    sizeof(kNapiCoreDescriptors) / sizeof(kNapiCoreDescriptors[0]);\n",
    );
    out
}

// ---------------------------------------------------------------------------
// 生成：ArkTS 原生声明
// ---------------------------------------------------------------------------

pub(super) fn render_arkts(planned: &[Planned], cxx_only: &[PlannedCxxOnly]) -> String {
    let mut rows: Vec<(String, String)> = Vec::new();
    for item in planned {
        rows.push((item.napi.clone(), arks_signature(&item.napi, &item.def, item.mode)));
    }
    for item in cxx_only {
        let params = item
            .params
            .iter()
            .map(|(name, ty)| format!("{}: {}", snake_to_camel(name), ty))
            .collect::<Vec<_>>()
            .join(", ");
        let returns = if item.is_async {
            format!("Promise<{}>", item.returns)
        } else {
            item.returns.clone()
        };
        rows.push((item.napi.clone(), format!("  {}({}): {}", item.napi, params, returns)));
    }
    rows.sort();

    let mut out = String::new();
    out.push_str("/**\n");
    out.push_str(" * 素笺 Core 原生模块（libwriter_core.so）的 ArkTS 声明。\n");
    out.push_str(" *\n");
    out.push_str(&format!(" * {GENERATED_BANNER}\n"));
    out.push_str(" *\n");
    out.push_str(" * 重新生成：\n");
    out.push_str(" *   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .\n");
    out.push_str(" *\n");
    out.push_str(" * 返回 JSON 的方法给的是 `ResultEnvelope` 字符串，字段解码仍在各领域 bridge\n");
    out.push_str(" * （领域 WireDecoders）里完成；异步方法在 Node-API 线程池执行，返回 Promise。\n");
    out.push_str(" */\n");
    out.push_str("export interface NativeCoreExports {\n");
    for (_, signature) in rows {
        out.push_str(&signature);
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

pub(super) fn arks_signature(napi: &str, def: &FunctionDef, mode: Mode) -> String {
    let params = def
        .params
        .iter()
        .map(|param| format!("{}: {}", snake_to_camel(&param.name), param.ty.arks_type()))
        .collect::<Vec<_>>()
        .join(", ");
    let base = match def.ret {
        RustTy::MutCStr | RustTy::Bool | RustTy::I32 => def.ret.arks_type(),
        RustTy::Unit => "void",
        other => die(&format!("{napi}: 返回值类型 {other:?} 无法生成 ArkTS 声明")),
    };
    let returns = if mode == Mode::Async {
        format!("Promise<{base}>")
    } else {
        base.to_string()
    };
    format!("  {napi}({params}): {returns}")
}

// ---------------------------------------------------------------------------
// 渲染 + 输出
// ---------------------------------------------------------------------------

pub(super) fn render_all(
    repo: &Path,
    planned: &[Planned],
    cxx_only: &[PlannedCxxOnly],
    header_only: &[FunctionDef],
    _overrides: &Overrides,
) -> Vec<(PathBuf, String)> {
    let mut header_defs: Vec<FunctionDef> = planned.iter().map(|item| item.def.clone()).collect();
    header_defs.extend(header_only.iter().cloned());
    vec![
        (
            repo.join("apps/harmony/entry/src/main/cpp/corebridge/writer_core_bridge.h"),
            render_header(&header_defs),
        ),
        (
            repo.join(
                "apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_methods.inc",
            ),
            render_napi_methods(planned),
        ),
        (
            repo.join(
                "apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_descriptors.inc",
            ),
            render_napi_descriptors(planned, cxx_only),
        ),
        (
            repo.join("apps/harmony/entry/src/main/ets/corebridge/native/NativeCoreExports.generated.ets"),
            render_arkts(planned, cxx_only),
        ),
    ]
}
