//! 素笺跨端桥接生成器（Issue #1072）。
//!
//! 输入是 `core/writer_core/src/ffi/*.rs` 与 `platform/rust/harmony/src/*.rs` 中
//! `#[no_mangle] pub [unsafe] extern "C"` 的 `writer_core_*` 导出签名 —— 唯一底层定义。
//! 输出四份派生产物，全部由同一份签名与同一份名称映射生成：
//!
//! 1. `apps/harmony/entry/src/main/cpp/corebridge/writer_core_bridge.h`
//!    C 声明（不再手工维护原型）。
//! 2. `apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_methods.inc`
//!    普通函数的 NAPI handler：参数读取、UTF-8 副本、调用 C ABI、释放返回值。
//! 3. `apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_descriptors.inc`
//!    `napi_property_descriptor` 注册表，函数名与 2、4 保持一致。
//! 4. `apps/harmony/entry/src/main/ets/corebridge/native/NativeCoreExports.generated.ets`
//!    ArkTS 原生方法签名（JSON 返回为 `string`，异步为 `Promise<...>`）。
//!
//! 特殊函数（自定义 NAPI 生命周期、异步线程、资源回调、历史 API 名称例外）登记在
//! `overrides.toml` 中，只登记例外，不登记第二份全量函数清单。
//!
//! 用法：
//!   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
//!   cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo . --check
//!
//! `--check` 只比较磁盘上的生成产物是否与当前 Rust 导出一致（CI/构建守卫用），
//! 不写文件。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use quote::ToTokens;
use serde::Deserialize;

mod arkts_wire;
mod wire_schema;

// ---------------------------------------------------------------------------
// 类型模型
// ---------------------------------------------------------------------------

/// C ABI 上实际出现过的参数/返回类型。
///
/// 只覆盖仓库当前的导出集合（`char*`、`int32_t`、`int64_t`、`uint32_t`、
/// `uint64_t`、`bool`、`double`、`void`）。出现集合外的类型时生成器直接报错，
/// 由开发者决定扩展映射或把该函数登记为 custom —— 不会静默当成字符串处理。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RustTy {
    /// `*const c_char`
    CStr,
    /// `*mut c_char`（返回值，所有权归调用方）
    MutCStr,
    Bool,
    I32,
    I64,
    U32,
    U64,
    F64,
    Unit,
}

impl RustTy {
    fn c_type(self) -> &'static str {
        match self {
            RustTy::CStr => "const char*",
            RustTy::MutCStr => "char*",
            RustTy::Bool => "bool",
            RustTy::I32 => "int32_t",
            RustTy::I64 => "int64_t",
            RustTy::U32 => "uint32_t",
            RustTy::U64 => "uint64_t",
            RustTy::F64 => "double",
            RustTy::Unit => "void",
        }
    }

    /// ArkTS 侧参数/返回值类型。
    ///
    /// 字符串在 NAPI 层接受 `null`/`undefined` 并转成 `nullptr`（Core 侧按
    /// 「没有这个值」处理），因此 ArkTS 类型是 `string | null`。
    fn arks_type(self) -> &'static str {
        match self {
            RustTy::CStr => "string | null",
            RustTy::MutCStr => "string",
            RustTy::Bool => "boolean",
            RustTy::I32 | RustTy::I64 | RustTy::U32 | RustTy::U64 | RustTy::F64 => "number",
            RustTy::Unit => "void",
        }
    }

    fn is_json_return(self) -> bool {
        matches!(self, RustTy::MutCStr)
    }
}

// ---------------------------------------------------------------------------
// 解析结果
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Param {
    /// Rust 参数名（snake_case），用于派生的 C++ 变量名与 ArkTS 参数名。
    name: String,
    ty: RustTy,
}

#[derive(Clone, Debug)]
struct FunctionDef {
    rust: String,
    params: Vec<Param>,
    ret: RustTy,
    docs: Vec<String>,
    /// 相对仓库根的源文件路径，用于生成分组注释。
    source: String,
    /// 源文件在解析顺序中的位置：header 按来源分组输出，保持领域可读性。
    source_rank: usize,
}

// ---------------------------------------------------------------------------
// overrides.toml
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields)]
struct Overrides {
    /// 词级名称映射：snake_case 词 → ArkTS/NAPI 名称片段。
    #[serde(default)]
    name_words: BTreeMap<String, String>,
    /// 不暴露给 ArkTS 的 Rust 导出（内部入口、所有权辅助、平台专用）。
    #[serde(default)]
    exclude: Vec<String>,
    /// 需要特殊处理的函数：自定义 handler、异步线程、历史 API 名称例外。
    #[serde(default)]
    functions: Vec<FnOverride>,
    /// 只有 C++ 实现、没有 Rust 导出的 native 方法（HiLog 采集、rawfile 模型拷贝等）。
    #[serde(default)]
    cxx_only: Vec<CxxOnly>,
    /// 同一个 Rust 导出在 ArkTS 侧的历史别名（保持既有方法名契约）。
    #[serde(default)]
    aliases: Vec<Alias>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct FnOverride {
    rust: String,
    /// 历史 API 名称例外；缺省用机械映射。
    #[serde(default)]
    napi: Option<String>,
    /// handler 由手写 C++ 提供（napi_init.cpp / napi_correction.cpp）。
    #[serde(default)]
    custom: bool,
    /// 手写 handler 的函数名；`custom = true` 时必填。
    #[serde(default)]
    handler: Option<String>,
    /// 走 Node-API async work（线程池），返回 Promise。
    #[serde(default, rename = "async")]
    is_async: bool,
}

/// 一个 Rust 导出对应多个 ArkTS 方法名时的别名登记。
///
/// 典型例子：`nativeClearChapterVersioned` 历史上就是把带 `clear: true` 的
/// payload 交给 `writer_core_save_chapter_versioned_json`（Core 在同一个入口里
/// 分支处理），因此 ArkTS 方法名要保留，Rust 入口不重复实现。
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Alias {
    rust: String,
    napi: String,
    #[serde(default, rename = "async")]
    is_async: bool,
    /// 别名需要独立的手写 handler 时才填。
    #[serde(default)]
    handler: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CxxOnly {
    napi: String,
    handler: String,
    #[serde(default)]
    params: Vec<CxxParam>,
    /// ArkTS 返回类型；缺省 `string`。
    #[serde(default)]
    returns: Option<String>,
    #[serde(default, rename = "async")]
    is_async: bool,
}

#[derive(Deserialize, Debug)]
struct CxxParam {
    name: String,
    ty: String,
}

// ---------------------------------------------------------------------------
// 规划结果（解析 + overrides 合成）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Sync,
    Async,
}

#[derive(Debug)]
struct Planned {
    def: FunctionDef,
    napi: String,
    mode: Mode,
    /// `Some(handler)` 表示 handler 由手写 C++ 提供。
    custom: Option<String>,
}

#[derive(Debug)]
struct PlannedCxxOnly {
    napi: String,
    handler: String,
    params: Vec<(String, String)>,
    returns: String,
    is_async: bool,
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------

fn main() {
    let mut repo = PathBuf::from(".");
    let mut check_only = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--repo" => match args.next() {
                Some(value) => repo = PathBuf::from(value),
                None => die("--repo 需要一个路径参数"),
            },
            "--check" => check_only = true,
            "--help" | "-h" => {
                println!(
                    "usage: bridge_codegen [--repo <repo-root>] [--check]\n\
                     \n\
                     以 Rust C ABI 导出签名为唯一来源，生成鸿蒙 C header / NAPI / ArkTS 声明。\n\
                     --check 只校验磁盘产物是否与当前导出一致，不写文件。"
                );
                return;
            }
            other => die(&format!("未知参数: {other}")),
        }
    }

    let repo = repo.canonicalize().unwrap_or_else(|e| die(&format!("仓库根目录无效: {e}")));
    let overrides_path = repo.join("tools/bridge_codegen/overrides.toml");
    let overrides = load_overrides(&overrides_path);

    let mut defs = Vec::new();
    for dir in ["core/writer_core/src/ffi", "platform/rust/harmony/src"] {
        defs.extend(parse_dir(&repo, dir));
    }
    if defs.is_empty() {
        die("没有找到任何 writer_core_* 的 C ABI 导出，检查 --repo 是否指向素笺仓库根目录");
    }

    let (planned, cxx_only, header_only) = plan(defs, &overrides);
    let outputs = render_all(&repo, &planned, &cxx_only, &header_only, &overrides);

    if check_only {
        let mut stale = Vec::new();
        for (path, content) in &outputs {
            match std::fs::read_to_string(path) {
                Ok(existing) if normalize(&existing) == normalize(content) => {}
                Ok(_) => stale.push(format!("  {} 已过期", rel(&repo, path))),
                Err(_) => stale.push(format!("  {} 缺失", rel(&repo, path))),
            }
        }
        if !stale.is_empty() {
            eprintln!("bridge_codegen: 生成产物与 Rust 导出不一致，运行下面的命令重新生成：");
            eprintln!("  cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .");
            for line in stale {
                eprintln!("{line}");
            }
            std::process::exit(1);
        }
    } else {
        for (path, content) in &outputs {
            if let Some(parent) = path.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    die(&format!("创建目录失败 {}: {e}", parent.display()));
                }
            }
            if let Err(e) = std::fs::write(path, content) {
                die(&format!("写入失败 {}: {e}", path.display()));
            }
        }
    }

    // Issue #1077：ArkTS DTO / decoder 由 Rust serde DTO 的 Schema 生成。
    let schema = match wire_schema::load(&repo) {
        Ok(schema) => schema,
        Err(error) => die(&format!("读取 Rust wire schema 失败: {error}")),
    };
    let generated = match arkts_wire::generate(&repo, &schema) {
        Ok(generated) => generated,
        Err(error) => die(&format!("生成 ArkTS 线路类型失败: {error}")),
    };
    if let Err(error) = arkts_wire::apply(&repo, &generated, check_only) {
        die(&error);
    }

    if check_only {
        println!(
            "bridge_codegen: 生成产物与 Rust 导出一致（{} 个桥接文件 + {} 个 ArkTS 生成文件）",
            outputs.len(),
            generated.files.len()
        );
        return;
    }
    println!(
        "bridge_codegen: 已生成 {} 个文件（{} 个 native 方法）",
        outputs.len() + generated.files.len(),
        planned.len() + cxx_only.len()
    );
}

fn die(message: &str) -> ! {
    eprintln!("bridge_codegen: {message}");
    std::process::exit(1);
}

fn rel(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo).unwrap_or(path).display().to_string()
}

/// 比较前统一换行符，避免 Windows 检出（CRLF）被判成过期。
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn load_overrides(path: &Path) -> Overrides {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| die(&format!("读取 {} 失败: {e}", path.display())));
    toml::from_str(&text).unwrap_or_else(|e| die(&format!("解析 {} 失败: {e}", path.display())))
}

// ---------------------------------------------------------------------------
// Rust 源码解析
// ---------------------------------------------------------------------------

fn parse_dir(repo: &Path, rel_dir: &str) -> Vec<FunctionDef> {
    let dir = repo.join(rel_dir);
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .map(|entry| entry.unwrap_or_else(|e| die(&format!("读取 {} 的目录项失败: {e}", dir.display()))))
            .map(|entry| entry.path())
            .filter(|path| path.extension().map(|ext| ext == "rs").unwrap_or(false))
            .collect(),
        Err(e) => die(&format!("读取目录 {} 失败: {e}", dir.display())),
    };
    files.sort();

    let mut defs = Vec::new();
    for (rank, file) in files.into_iter().enumerate() {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        // 测试模块（`*_tests.rs`）不导出 C ABI，跳过以免把测试辅助当成桥接入口。
        if name.ends_with("_tests.rs") || name == "tests.rs" {
            continue;
        }
        let source = std::fs::read_to_string(&file)
            .unwrap_or_else(|e| die(&format!("读取 {} 失败: {e}", file.display())));
        let parsed = syn::parse_file(&source)
            .unwrap_or_else(|e| die(&format!("解析 {} 失败: {e}", file.display())));
        let source_rel = format!("{rel_dir}/{name}");

        for item in parsed.items {
            let syn::Item::Fn(item_fn) = item else {
                continue;
            };
            if !has_no_mangle(&item_fn.attrs) {
                continue;
            }
            let Some(abi) = item_fn.sig.abi.as_ref() else {
                continue;
            };
            if abi.name.as_ref().map(|n| n.value()) != Some("C".to_string()) {
                continue;
            }
            let rust = item_fn.sig.ident.to_string();
            if !rust.starts_with("writer_core_") {
                continue;
            }

            let mut params = Vec::new();
            for input in &item_fn.sig.inputs {
                let syn::FnArg::Typed(pat_type) = input else {
                    die(&format!(
                        "{source_rel}:{rust} 使用了 self 参数，不是合法的 C ABI 导出"
                    ));
                };
                let syn::Pat::Ident(pat) = &*pat_type.pat else {
                    die(&format!("{source_rel}:{rust} 的参数缺少标识符"));
                };
                params.push(Param {
                    name: pat.ident.to_string(),
                    ty: parse_ty(&pat_type.ty, &source_rel, &rust),
                });
            }

            let ret = match &item_fn.sig.output {
                syn::ReturnType::Default => RustTy::Unit,
                syn::ReturnType::Type(_, ty) => parse_ty(ty, &source_rel, &rust),
            };

            defs.push(FunctionDef {
                rust,
                params,
                ret,
                docs: doc_lines(&item_fn.attrs),
                source: source_rel.clone(),
                source_rank: rank,
            });
        }
    }
    defs
}

fn has_no_mangle(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if attr.path().is_ident("no_mangle") {
            return true;
        }
        // Rust 2024 的 `#[unsafe(no_mangle)]` 写法：路径是 `unsafe`，token 里带 no_mangle。
        attr.path().is_ident("unsafe") && attr.meta.to_token_stream().to_string().contains("no_mangle")
    })
}

fn doc_lines(attrs: &[syn::Attribute]) -> Vec<String> {
    let mut lines = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        let syn::Meta::NameValue(nv) = &attr.meta else {
            continue;
        };
        let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) = &nv.value else {
            continue;
        };
        let value = text.value();
        lines.push(value.trim().to_string());
    }
    // 去掉尾部空行，保持生成的 header 稳定。
    while lines.last().map(|line| line.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    lines
}

fn parse_ty(ty: &syn::Type, source: &str, function: &str) -> RustTy {
    if let syn::Type::Ptr(ptr) = ty {
        let elem = match &*ptr.elem {
            syn::Type::Path(path) => path.path.get_ident().map(|ident| ident.to_string()),
            _ => None,
        };
        return match (ptr.const_token.is_some(), ptr.mutability.is_some(), elem.as_deref()) {
            (true, false, Some("c_char")) => RustTy::CStr,
            (false, true, Some("c_char")) => RustTy::MutCStr,
            _ => die(&format!(
                "{source}:{function} 的指针类型不受生成器支持，请扩展类型映射"
            )),
        };
    }
    if let syn::Type::Path(path) = ty {
        if let Some(ident) = path.path.get_ident() {
            return match ident.to_string().as_str() {
                "bool" => RustTy::Bool,
                "i32" => RustTy::I32,
                "i64" => RustTy::I64,
                "u32" => RustTy::U32,
                "u64" => RustTy::U64,
                "f64" => RustTy::F64,
                other => die(&format!(
                    "{source}:{function} 的类型 `{other}` 不在生成器支持集合内，请扩展类型映射"
                )),
            };
        }
    }
    if let syn::Type::Tuple(tuple) = ty {
        if tuple.elems.is_empty() {
            return RustTy::Unit;
        }
    }
    die(&format!(
        "{source}:{function} 的类型不受生成器支持，请扩展类型映射"
    ))
}

// ---------------------------------------------------------------------------
// 规划：解析结果 + overrides → 待生成清单
// ---------------------------------------------------------------------------

fn plan(
    defs: Vec<FunctionDef>,
    overrides: &Overrides,
) -> (Vec<Planned>, Vec<PlannedCxxOnly>, Vec<FunctionDef>) {
    let excluded: BTreeSet<&str> = overrides.exclude.iter().map(String::as_str).collect();
    let mut by_rust: BTreeMap<String, FnOverride> = BTreeMap::new();
    for item in &overrides.functions {
        by_rust.insert(item.rust.clone(), FnOverride {
            rust: item.rust.clone(),
            napi: item.napi.clone(),
            custom: item.custom,
            handler: item.handler.clone(),
            is_async: item.is_async,
        });
    }

    let index: BTreeMap<String, FunctionDef> =
        defs.iter().map(|def| (def.rust.clone(), def.clone())).collect();

    let mut planned = Vec::new();
    let mut header_only = Vec::new();
    let mut seen_napi: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_rust: BTreeSet<String> = BTreeSet::new();

    for def in defs {
        if excluded.contains(def.rust.as_str()) {
            // 不生成 NAPI 方法，但 C ABI 本身仍要出现在 header 里：
            // 其中所有权辅助（如 writer_core_free_string）由生成的 handler 直接调用。
            header_only.push(def);
            continue;
        }
        if !seen_rust.insert(def.rust.clone()) {
            die(&format!("Rust 导出 {} 被重复解析（两个源文件都定义了它）", def.rust));
        }
        let entry = by_rust.get(&def.rust);
        let napi = entry
            .and_then(|item| item.napi.clone())
            .unwrap_or_else(|| default_napi_name(&def.rust, &overrides.name_words));
        if let Some(previous) = seen_napi.insert(napi.clone(), def.rust.clone()) {
            die(&format!(
                "native 方法名冲突：{} 同时来自 {} 与 {}，请在 overrides.toml 里改名",
                napi, previous, def.rust
            ));
        }
        let custom = entry.and_then(|item| {
            if item.custom {
                Some(item.handler.clone().unwrap_or_else(|| die(&format!(
                    "overrides.toml: {} 标记 custom = true 但没有 handler",
                    item.rust
                ))))
            } else {
                None
            }
        });
        // async 与 custom 是两个正交属性：校对域既有手写 handler，又在
        // napi_correction.cpp 的线程池里执行并返回 Promise。
        let mode = if entry.map(|item| item.is_async).unwrap_or(false) {
            Mode::Async
        } else {
            Mode::Sync
        };
        planned.push(Planned { def, napi, mode, custom });
    }

    for item in &overrides.functions {
        if !seen_rust.contains(&item.rust) && !excluded.contains(item.rust.as_str()) {
            die(&format!(
                "overrides.toml: {} 在 Rust 导出里不存在（改名或删除该条）",
                item.rust
            ));
        }
    }

    // 历史别名：同一 Rust 入口，额外生成一个方法名（handler 可复用生成结果）。
    for alias in &overrides.aliases {
        let Some(def) = index.get(&alias.rust) else {
            die(&format!(
                "overrides.toml: 别名的 {} 在 Rust 导出里不存在",
                alias.rust
            ));
        };
        if excluded.contains(alias.rust.as_str()) {
            die(&format!(
                "overrides.toml: 别名的 {} 同时出现在 exclude 里",
                alias.rust
            ));
        }
        if let Some(previous) = seen_napi.insert(alias.napi.clone(), alias.rust.clone()) {
            die(&format!(
                "native 方法名冲突：别名 {} 与 {} 重名",
                alias.napi, previous
            ));
        }
        let mode = if alias.is_async { Mode::Async } else { Mode::Sync };
        planned.push(Planned {
            def: def.clone(),
            napi: alias.napi.clone(),
            mode,
            custom: alias.handler.clone(),
        });
    }

    planned.sort_by(|a, b| a.napi.cmp(&b.napi));

    let mut cxx_only = Vec::new();
    for item in &overrides.cxx_only {
        if seen_napi.contains_key(&item.napi) {
            die(&format!("overrides.toml: cxx_only 的 {} 与 Rust 导出的方法同名", item.napi));
        }
        seen_napi.insert(item.napi.clone(), "<cxx_only>".to_string());
        cxx_only.push(PlannedCxxOnly {
            napi: item.napi.clone(),
            handler: item.handler.clone(),
            params: item.params.iter().map(|p| (p.name.clone(), p.ty.clone())).collect(),
            returns: item.returns.clone().unwrap_or_else(|| "string".to_string()),
            is_async: item.is_async,
        });
    }
    cxx_only.sort_by(|a, b| a.napi.cmp(&b.napi));
    header_only.sort_by(|a, b| {
        a.source_rank
            .cmp(&b.source_rank)
            .then_with(|| a.rust.cmp(&b.rust))
    });

    (planned, cxx_only, header_only)
}

/// `writer_core_foo_bar` → `nativeFooBar`。
///
/// 规则（见 overrides.toml 头注释）：
/// - 去掉 `writer_core_` 前缀，按 `_` 切词；
/// - 末尾的 `_json` 是传输细节，不进方法名；
/// - 词级例外由 `[name_words]` 决定（如 `starmap` → `StarMap`）；
/// - 其余词首字母大写后直接拼接。
fn default_napi_name(rust: &str, words: &BTreeMap<String, String>) -> String {
    let base = rust.strip_prefix("writer_core_").unwrap_or(rust);
    let mut parts: Vec<&str> = base.split('_').filter(|part| !part.is_empty()).collect();
    if parts.last() == Some(&"json") {
        parts.pop();
    }
    let mut name = String::from("native");
    for part in parts {
        match words.get(part) {
            Some(mapped) => name.push_str(mapped),
            None => {
                let mut chars = part.chars();
                if let Some(first) = chars.next() {
                    name.extend(first.to_uppercase());
                    name.push_str(chars.as_str());
                }
            }
        }
    }
    name
}

fn snake_to_camel(ident: &str) -> String {
    let mut out = String::new();
    for (index, part) in ident.split('_').filter(|part| !part.is_empty()).enumerate() {
        if index == 0 {
            out.push_str(part);
        } else {
            let mut chars = part.chars();
            if let Some(first) = chars.next() {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 生成：C header
// ---------------------------------------------------------------------------

const GENERATED_BANNER: &str =
    "由 tools/bridge_codegen 从 Rust C ABI 导出签名生成；不要手工修改。";

fn render_header(defs: &[FunctionDef]) -> String {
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

fn c_declaration(def: &FunctionDef) -> String {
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

fn render_napi_methods(planned: &[Planned]) -> String {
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

fn render_sync_handler(item: &Planned) -> String {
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

fn render_async_handler(item: &Planned) -> String {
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
fn render_arg_reads(def: &FunctionDef) -> String {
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

fn render_pack_arg_reads(def: &FunctionDef) -> String {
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
fn render_condition_checks(checks: &[String], invalid_exit: &str, prelude: Option<&str>) -> String {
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

fn call_args(def: &FunctionDef) -> String {
    (0..def.params.len())
        .map(|index| match def.params[index].ty {
            RustTy::CStr => format!("arg{index}.get()"),
            _ => format!("arg{index}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn pack_call_args(def: &FunctionDef) -> String {
    (0..def.params.len())
        .map(|index| match def.params[index].ty {
            RustTy::CStr => format!("args->arg{index}.get()"),
            _ => format!("args->arg{index}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn invalid_arg_exit(ret: RustTy) -> &'static str {
    if ret.is_json_return() {
        "napi_arg_invalid_result(env)"
    } else {
        "napi_arg_throw_invalid(env, \"Invalid native argument\")"
    }
}

fn emit_sync_return(out: &mut String, ret: RustTy, call: &str) {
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

fn render_napi_descriptors(planned: &[Planned], cxx_only: &[PlannedCxxOnly]) -> String {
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

fn render_arkts(planned: &[Planned], cxx_only: &[PlannedCxxOnly]) -> String {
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
    out.push_str(" * （CoreWireDecoders）里完成；异步方法在 Node-API 线程池执行，返回 Promise。\n");
    out.push_str(" */\n");
    out.push_str("export interface NativeCoreExports {\n");
    for (_, signature) in rows {
        out.push_str(&signature);
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn arks_signature(napi: &str, def: &FunctionDef, mode: Mode) -> String {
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

fn render_all(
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
