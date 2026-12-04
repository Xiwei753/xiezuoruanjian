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

出现集合外的类型时生成器直接失败，要求开发者扩展映射或把该函数登记为
`custom`；不会把未知类型静默当成字符串。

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
登记为 `custom = true`，handler 体保留在 `napi_correction.cpp` / `napi_lifecycle.cpp`，
但注册项与 ArkTS 声明仍由生成器统一给出，不产生第二份函数清单。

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
