#include <cstdint>
#include <cstring>

#include <napi/native_api.h>
#include <hilog/log.h>

#include "writer_core_bridge.h"

// ── Harmony NAPI 绑定入口 ──
//
// 架构：NAPI handler → writer_core_bridge.h（C 声明）→ Rust core（实现）
//
// 函数原型、普通 handler、注册表与 ArkTS 声明都由 tools/bridge_codegen 从
// Rust C ABI 导出签名生成（Issue #1072）；本文件只保留：
//   1. 所有 handler 共用的返回值封装与日志域；
//   2. 生命周期/诊断/HiLog 的手写 handler（napi_lifecycle.cpp）；
//   3. 中文校对域的手写 handler（napi_correction.cpp，ONNX 线程池 + rawfile）；
//   4. 模块注册（Init）。
//
// 内存所有权规则：
// - Core 通过 writer_core_* 函数返回的 char* 由 Core 分配，
//   调用方必须通过 writer_core_free_string 释放。
// - ReturnJsonString 在将 char* 复制到 NAPI string 后立即释放，
//   保证无内存泄漏。
// - 入参字符串由 napi_args.h 的 napi_arg_get_string 以 new[] 复制为
//   NUL 结尾副本，由 NapiStringArg 在作用域结束时释放。

#undef LOG_DOMAIN
#undef LOG_TAG
#define LOG_DOMAIN 0xFF00
#define LOG_TAG "WriterCoreNapi"

// ── 共享 NAPI 参数读取 / 非法参数返回 ──
#include "napi_args.h"

// ── 共享异步投递（Node-API async work）──
#include "napi_core_async.h"

// ── Inline utility helpers (shared across domains) ──

// 字符串创建统一失败语义：napi_create_string_utf8 失败（通常为 OOM / env 关闭）
// 时抛出 JS 异常并返回 nullptr，由 ArkTS 调用方（如 NativeEditorSessionBridge）
// 的 try/catch 转成 NATIVE_ERROR；不自造未定义值冒充结果。
static napi_value ThrowNapiStringError(napi_env env, const char* detail) {
    napi_throw_error(env, "E_NAPI_STRING", detail);
    return nullptr;
}

// ReturnJsonString: Bridge helper — wraps a core-allocated JSON char* into a NAPI string.
//   Takes ownership of `json`: calls writer_core_free_string after copying to NAPI value.
//   Returns a minimal error envelope if json is null.
//
//   SAFETY: json 的所有权在调用时转移给本函数，且只释放一次。无论
//   napi_create_string_utf8 是否成功，json 都会被 writer_core_free_string 释放；
//   失败时返回 nullptr（已抛 E_NAPI_STRING），不会泄漏也不会重复释放。
//   NULL_RESULT 分支是静态字面量，不涉及 Core 所有权。
static napi_value ReturnJsonString(napi_env env, char* json) {
    if (json == nullptr) {
        napi_value empty;
        if (napi_create_string_utf8(env, "{\"success\":false,\"errorCode\":\"NULL_RESULT\"}",
                                    NAPI_AUTO_LENGTH, &empty) != napi_ok) {
            return ThrowNapiStringError(env, "Failed to create NULL_RESULT JSON string");
        }
        return empty;
    }
    napi_value result;
    napi_status create_status = napi_create_string_utf8(env, json, strlen(json), &result);
    writer_core_free_string(json);
    if (create_status != napi_ok) {
        return ThrowNapiStringError(env, "Failed to create Core JSON string");
    }
    return result;
}

// ── 手写 handler：生命周期 / 诊断 / HiLog ──
#include "napi_lifecycle.cpp"

// ── 手写 handler：中文校对（ONNX 线程池 + rawfile 模型资源）──
#include "napi_correction.cpp"

// ── 生成 handler：普通函数的参数搬运与 C ABI 调用 ──
#include "generated/napi_core_methods.inc"

// ── 生成注册表：普通 + 手写 handler 统一注册，函数名与 ArkTS 声明同源 ──
#include "generated/napi_core_descriptors.inc"

// ── 模块注册 ──
// Init: 注册 HiLog 采集回调、ONNX Runtime 路径，然后把生成的手写/自动 handler
//   一次性注册到 exports。描述符数组是静态常量，在模块生命周期内一直有效。
static napi_value Init(napi_env env, napi_value exports) {
    OH_LOG_INFO(LOG_APP, "NAPI writer_core Init: starting module registration");
    RegisterHilogCallback();
    ConfigureOnnxRuntimePath();

    napi_status status = napi_define_properties(env, exports, kNapiCoreDescriptorCount,
                                                kNapiCoreDescriptors);
    if (status != napi_ok) {
        OH_LOG_ERROR(LOG_APP, "NAPI writer_core Init: napi_define_properties failed (%{public}d)",
                     static_cast<int>(status));
    }
    return exports;
}

EXTERN_C_START
static napi_module g_module = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "writer_core",
    .nm_priv = nullptr,
    .reserved = {0},
};

__attribute__((constructor)) void RegisterModule(void) {
    napi_module_register(&g_module);
}
EXTERN_C_END
