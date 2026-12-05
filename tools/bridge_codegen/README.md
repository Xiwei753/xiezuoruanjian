# 桥接生成器（Issue #1072）

素笺的 Rust C ABI 导出签名是跨端桥接的**唯一底层定义**。这个工具读取
`#[no_mangle] pub [unsafe] extern "C"` 的 `writer_core_*` 函数，一次性生成鸿蒙端
需要的四份派生产物；新增或修改 Core 对外接口时只改 Rust 导出与（必要时）
`overrides.toml` 里的例外登记，不再逐层复制函数原型、参数搬运、内存清理和注册。

## 输入

- `core/writer_core/src/ffi/*.rs`
- `platform/rust/harmony/src/*.rs`（`writer_core_init_harmony`、
  `writer_core_init_diagnostics` 等平台导出在这里）
- `overrides.toml`：只登记例外（异步线程、自定义 handler、历史 API 名称）

## 输出

| 文件 | 作用 |
| --- | --- |
| `apps/harmony/entry/src/main/cpp/corebridge/writer_core_bridge.h` | C 函数原型（含 Rust doc 注释） |
| `apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_methods.inc` | 普通函数的 NAPI handler：参数读取、UTF-8 副本、调用 C ABI、释放返回值 |
| `apps/harmony/entry/src/main/cpp/corebridge/napi/generated/napi_core_descriptors.inc` | `napi_property_descriptor` 注册表（普通 + 手写 handler） |
| `apps/harmony/entry/src/main/ets/corebridge/native/NativeCoreExports.generated.ets` | ArkTS 原生方法签名（`NativeCoreModule.getNativeModule()` 的返回类型） |

四份产物与 Rust 导出同源，函数名只由一份名称映射决定：

- `writer_core_foo_bar` → `nativeFooBar`；
- 末尾 `_json` 是传输细节，不进方法名；
- `[name_words]` 做整词改写（`starmap` → `StarMap`）；
- 历史 API 名称例外（如 `nativeInit`、`nativeSyncDryRun`、`nativeCorrection*`）
  写在 `[[functions]]` 的 `napi` 字段里。

## 类型映射

| Rust | C | ArkTS |
| --- | --- | --- |
| `*const c_char` | `const char*` | `string \| null` |
| `*mut c_char` | `char*`（所有权归调用方） | `string` |
| `bool` | `bool` | `boolean` |
| `i32` / `i64` / `u32` / `u64` | 对应定长整型 | `number` |
| `f64` | `double` | `number` |
| `()` | `void` | `void` |

出现集合外的类型时，先扩展 `parse_ty` 和相应输出映射。解析发生在读取函数覆盖策略之前，`custom` 只改变 handler 的实现方式。

参数读取统一走 `napi_args.h`：字符串复制成 `NapiStringArg` 持有的 UTF-8 副本
（`null`/`undefined` 按「没有这个值」传 `nullptr`，内嵌 `U+0000` 判为非法），
`u32`/`u64`/`i64` 只接受 JS 安全整数范围，失败统一返回 `INVALID_ARGUMENT`。

## 异步

`[[functions]]` 里 `async = true` 的函数生成两条路径：handler 在 JS 线程读完参数
（复制到 `NapiPack_*`），把 C ABI 调用排到 Node-API 线程池，返回 Promise。
执行/完成/释放逻辑在 `napi/napi_core_async.h` 里只维护一份：

- JSON 返回型 resolve `ResultEnvelope` 字符串（`null` → `NULL_RESULT` 信封）；
- `bool` 返回型 resolve `true` / reject。

需要自定义线程池或资源生命周期的函数（校对域 ONNX、rawfile 模型拷贝、诊断导出）
登记为 `custom = true`，handler 体保留在 `napi_correction.cpp` / `napi_lifecycle.cpp`；校对忽略清单与移除只需常规异步 JSON 桥接。注册项与 ArkTS 声明仍由生成器统一给出，不产生第二份函数清单。

## 用法

```bash
# 重新生成（构建脚本会自动执行）
cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .

# 只校验磁盘上的产物是否与当前 Rust 导出一致（CI / 本地守卫）
cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo . --check
```

生成产物**入库**：干净检出也能过静态守卫（`tools/check_harmony_native_bridge.py`
检查注册表与 ArkTS 声明一致、C header 是 Rust 导出的子集），并且不需要在
hvigor 之外额外准备工具链。`--check` 会报出未重新生成的过期文件；
[桥接一致性守卫](../../scripts/check_harmony_bridge_consistency.sh) 检查 ArkTS、注册表、C 头文件和 Rust 导出之间的引用。

本 crate 用 `[workspace]` 自我隔离，不进仓库 Cargo workspace：生成器的依赖
（`syn`/`serde`/`toml`）不进入主干 `Cargo.lock`，也不影响各端构建。


## 线路 DTO 与 decoder（Issue #1077）

除 C ABI 派生产物外，生成器还从 Rust serde DTO 的 JSON Schema 生成 ArkTS
线路类型和逐字段 decoder。Rust DTO 是唯一数据结构：

- `core/writer_core` 的 `wire-schema` feature 引入 Schemars；跨端 DTO 用
  `#[cfg_attr(feature = "wire-schema", derive(schemars::JsonSchema))]` 导出契约。
- `core/writer_core/src/api/wire_schema.rs` 登记 ArkTS 名称、目标 DTO 文件、
  方向和 decoder 形态（`generated` / `custom` / `manual` / `none`）。
- `core/writer_core/src/bin/export_wire_schema.rs` 由生成器自动调用，输出
  序列化契约（`out`）与反序列化契约（`in`）两套 `$defs`。
- `tools/bridge_codegen/src/wire_schema.rs` 读取 Schema，
  `src/arkts_wire.rs` 生成：

| 产物 | 内容 |
| --- | --- |
| `apps/harmony/entry/src/main/ets/corebridge/dto/*.ets` 的 `<wire-generated>` 块 | 具名 `interface` / 字面量 union / 编辑域 `enum` |
| `apps/harmony/entry/src/main/ets/corebridge/codec/*WireDecoders.ets` 的生成块 | `decodeXxx(data: Object)` 逐字段 decoder；按 DTO 域一文件，避免单文件过大 |

映射规则：序列化契约里未标 `skip_serializing_if` 的 `Option<T>` 必填且可为
`null`；标了 skip 的字段可选。生成块只替换 `<wire-generated>` 标记之间的内容，
块外的手写区保留平台语义（旧字段兼容、错误码、UI 输入类型等）。生成器按 `file`
字段把 decoder 分到对应领域文件（`ProjectWireDecoders.ets`、`StarMapWireDecoders.ets` 等），
跨文件调用的 decoder 由生成器补 import；手写适配只留在确实需要兼容逻辑的领域文件末尾，
`wire_schema.rs` 用 `decoder = "custom"` 保留手写 decoder，或用 `"manual"` 同时保留手写 DTO 与 decoder（供同域和跨域引用）。手写 import 放在生成块前。新增领域时
沿用同一规则：一个 DTO 文件对应一个 decoder 文件，单文件超过约 1000 行应拆分。

`WireDecodeSupport.ets` 是共享解码基础模块：`req*`/`null*`/`opt*` 三种线路语义、
数组、字典、字段路径错误只实现一份；`decodeArray`/`decodeOptional` 供既有调用点
继续使用。

新增字段只改 Rust DTO；新增对外线路类型时在 `api/wire_schema.rs` 登记一次，然后：

```bash
cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo .
# CI / 本地守卫：检查桥接产物与 ArkTS 生成块是否过期
cargo run --manifest-path tools/bridge_codegen/Cargo.toml -- --repo . --check
```

生成器在 `--check` 与生成模式下都会调用 `cargo run -p writer_core --features
wire-schema --bin export_wire_schema` 获取当前契约；可用环境变量
`SUJIAN_WIRE_SCHEMA=<path>` 指向已导出的 JSON 以跳过重复编译。

## 修改生成逻辑

[main.rs](src/main.rs) 中的 `parse_dir` 按文件名读取两个输入目录顶层的 Rust 源文件，跳过测试文件，用 syn 解析顶层 C ABI 函数。随后 `plan` 将定义与[例外表](overrides.toml)合并，`render_all` 将同一结果交给头文件、handler、描述符和 ArkTS 四个 renderer。

- 给已有 ABI 增加异步包装或保留历史名称，改 `[[functions]]`；同一 ABI 需要额外的 ArkTS 调用签名时看 `[[aliases]]`。
- 完全由 C++ 实现的 HiLog 或 rawfile 资源接口使用 `[[cxx_only]]`。需要在原生代码里调用、无需生成普通 NAPI 入口的符号见排除清单及相应头文件输出规则。
- 变更类型时同时审查参数读取、返回值释放和异步参数副本。调用方入口见[鸿蒙 corebridge](../../apps/harmony/entry/src/main/ets/corebridge/README.md)。实际直接使用的 syn 为 2.0.119，toml 为 0.8.23，版本由[生成器自己的锁文件](Cargo.lock)决定。[syn::parse_file](https://docs.rs/syn/2.0.119/syn/fn.parse_file.html)
