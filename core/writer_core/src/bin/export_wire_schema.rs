//! Issue #1077：把 Harmony 线路契约导出为 JSON Schema，供 tools/bridge_codegen
//! 生成 ArkTS DTO 与 decoder。只在 `wire-schema` feature 下构建。
//!
//! 用法（由生成器自动调用）：
//! `cargo run -p writer_core --features wire-schema --bin export_wire_schema`

fn main() {
    match writer_core::api::wire_schema::export_json() {
        Ok(document) => println!("{document}"),
        Err(error) => {
            eprintln!("export_wire_schema: {error}");
            std::process::exit(1);
        }
    }
}
