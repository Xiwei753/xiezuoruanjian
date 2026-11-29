// ── 共享 Node-API async work 封装 ──
//
// 自动生成的异步 handler（overrides.toml 里 `async = true` 的函数）与手写的
// 异步 handler 都走这里，线程与所有权规则只维护一份：
//
//   JS 线程：读取并复制参数到 pack（handler 负责），创建 promise + async work，
//            队列化后立刻返回 Promise；
//   execute：只在工作线程调用 Rust C ABI，绝不触碰 napi_env / napi_value；
//   complete：回到 ArkTS 线程把结果转成 NAPI 值，resolve / reject 一次，
//            然后释放 Rust 返回的字符串、async work 与 pack。
//
// 结果契约：
// - JSON 模式：Rust 返回 ResultEnvelope 字符串 → resolve 该字符串；
//   返回 null 时 resolve `{"success":false,"errorCode":"NULL_RESULT"}`，
//   不让 Promise 永远悬着。
// - bool 模式：Rust 返回 true → resolve true；false → reject，
//   调用方必须能区分「这条写成功了」和「这条没写进去」。
//
// custom 函数（校对域的 ONNX 线程池、rawfile 资源拷贝）有自己的资源生命周期，
// 继续使用各自的 async work；但队列化/完成/释放的通用路径与这里一致。

#ifndef CORE_BRIDGE_NAPI_CORE_ASYNC_H
#define CORE_BRIDGE_NAPI_CORE_ASYNC_H

#include <cstdio>
#include <cstring>
#include <new>

#include <napi/native_api.h>

#include "napi_args.h"

using NapiCoreCallJson = char* (*)(void* pack);
using NapiCoreCallBool = bool (*)(void* pack);
using NapiCorePackDeleter = void (*)(void* pack);

// 生成器为每个异步函数生成的 pack 释放器：`NapiCoreDeletePack<NapiPack_xxx>`。
template <typename Pack>
static void NapiCoreDeletePack(void* raw) {
    delete static_cast<Pack*>(raw);
}

struct NapiCoreAsyncWork {
    napi_async_work work = nullptr;
    napi_deferred deferred = nullptr;
    void* pack = nullptr;
    const char* name = nullptr;
    // 二选一：JSON 结果或 bool 结果。
    NapiCoreCallJson call_json = nullptr;
    NapiCoreCallBool call_bool = nullptr;
    NapiCorePackDeleter delete_pack = nullptr;
    char* result_json = nullptr;
    bool result_bool = false;
};

// 在 JS 线程 resolve 一个静态 JSON 信封（不涉及 Core 所有权）。
static void NapiCoreResolveEnvelope(napi_env env, napi_deferred deferred,
                                    const char* code, const char* message) {
    char envelope[256];
    int written = snprintf(envelope, sizeof(envelope),
                           "{\"success\":false,\"errorCode\":\"%s\",\"userMessage\":\"%s\"}",
                           code, message);
    napi_value result = nullptr;
    size_t length = written > 0
        ? (static_cast<size_t>(written) < sizeof(envelope) ? static_cast<size_t>(written)
                                                          : sizeof(envelope) - 1)
        : 0;
    if (napi_create_string_utf8(env, envelope, length, &result) != napi_ok || result == nullptr) {
        napi_get_undefined(env, &result);
    }
    napi_resolve_deferred(env, deferred, result);
}

// 在 JS 线程 reject（错误值是字符串，与既有异步 handler 的可观察行为一致）。
static void NapiCoreRejectWith(napi_env env, napi_deferred deferred, const char* message) {
    napi_value error = nullptr;
    if (napi_create_string_utf8(env, message, NAPI_AUTO_LENGTH, &error) != napi_ok
        || error == nullptr) {
        napi_get_undefined(env, &error);
    }
    napi_reject_deferred(env, deferred, error);
}

static void NapiCoreAsyncExecute(napi_env env, void* data) {
    (void)env;
    auto* work = static_cast<NapiCoreAsyncWork*>(data);
    if (work->call_json != nullptr) {
        work->result_json = work->call_json(work->pack);
    } else if (work->call_bool != nullptr) {
        work->result_bool = work->call_bool(work->pack);
    }
}

static void NapiCoreAsyncComplete(napi_env env, napi_status status, void* data) {
    auto* work = static_cast<NapiCoreAsyncWork*>(data);
    const char* name = work->name != nullptr ? work->name : "native";

    if (status != napi_ok) {
        char message[192];
        snprintf(message, sizeof(message), "%s async work aborted", name);
        NapiCoreRejectWith(env, work->deferred, message);
    } else if (work->call_json != nullptr) {
        if (work->result_json == nullptr) {
            NapiCoreResolveEnvelope(env, work->deferred, "NULL_RESULT",
                                    "Native operation returned no result");
        } else {
            napi_value result = nullptr;
            if (napi_create_string_utf8(env, work->result_json,
                                        strlen(work->result_json), &result) != napi_ok
                || result == nullptr) {
                NapiCoreResolveEnvelope(env, work->deferred, "NATIVE_STRING_FAILED",
                                        "Failed to create native result string");
            } else {
                napi_resolve_deferred(env, work->deferred, result);
            }
        }
    } else if (work->result_bool) {
        napi_value result = nullptr;
        if (napi_get_boolean(env, true, &result) != napi_ok || result == nullptr) {
            NapiCoreResolveEnvelope(env, work->deferred, "NATIVE_BOOLEAN_FAILED",
                                    "Failed to create native boolean result");
        } else {
            napi_resolve_deferred(env, work->deferred, result);
        }
    } else {
        char message[192];
        snprintf(message, sizeof(message), "%s failed", name);
        NapiCoreRejectWith(env, work->deferred, message);
    }

    // Rust 分配的字符串由 complete 独占并只释放一次。
    if (work->result_json != nullptr) {
        writer_core_free_string(work->result_json);
        work->result_json = nullptr;
    }
    if (work->work != nullptr) {
        napi_delete_async_work(env, work->work);
        work->work = nullptr;
    }
    if (work->delete_pack != nullptr && work->pack != nullptr) {
        work->delete_pack(work->pack);
        work->pack = nullptr;
    }
    delete work;
}

// 创建 promise + async work 并排队。失败路径统一释放 pack 并落地 Promise，
// 返回的 Promise 一定会 resolve/reject 一次。
static napi_value NapiCoreAsyncSubmit(napi_env env, NapiCoreAsyncWork* work) {
    napi_deferred deferred = nullptr;
    napi_value promise = nullptr;
    if (napi_create_promise(env, &deferred, &promise) != napi_ok) {
        if (work->delete_pack != nullptr && work->pack != nullptr) {
            work->delete_pack(work->pack);
        }
        delete work;
        return nullptr;
    }
    work->deferred = deferred;

    napi_value resource_name = nullptr;
    const char* name = work->name != nullptr ? work->name : "native";
    if (napi_create_string_utf8(env, name, NAPI_AUTO_LENGTH, &resource_name) != napi_ok) {
        NapiCoreResolveEnvelope(env, deferred, "ASYNC_CREATE_FAILED",
                                "Failed to create async work name");
        if (work->delete_pack != nullptr && work->pack != nullptr) {
            work->delete_pack(work->pack);
        }
        delete work;
        return promise;
    }

    if (napi_create_async_work(env, nullptr, resource_name, NapiCoreAsyncExecute,
                               NapiCoreAsyncComplete, work, &work->work) != napi_ok) {
        NapiCoreResolveEnvelope(env, deferred, "ASYNC_CREATE_FAILED",
                                "Failed to create async work");
        if (work->delete_pack != nullptr && work->pack != nullptr) {
            work->delete_pack(work->pack);
        }
        delete work;
        return promise;
    }

    if (napi_queue_async_work(env, work->work) != napi_ok) {
        NapiCoreResolveEnvelope(env, deferred, "ASYNC_QUEUE_FAILED",
                                "Failed to queue async work");
        napi_delete_async_work(env, work->work);
        if (work->delete_pack != nullptr && work->pack != nullptr) {
            work->delete_pack(work->pack);
        }
        delete work;
    }
    return promise;
}

// JSON 结果投递：Rust 返回 ResultEnvelope 字符串（或 null）。
static napi_value NapiCoreAsyncSubmitJson(napi_env env, const char* name, void* pack,
                                          NapiCoreCallJson call,
                                          NapiCorePackDeleter delete_pack) {
    auto* work = new (std::nothrow) NapiCoreAsyncWork();
    if (work == nullptr) {
        if (delete_pack != nullptr && pack != nullptr) {
            delete_pack(pack);
        }
        return napi_arg_invalid_result(env);
    }
    work->name = name;
    work->pack = pack;
    work->call_json = call;
    work->delete_pack = delete_pack;
    return NapiCoreAsyncSubmit(env, work);
}

// bool 结果投递：true → resolve，false → reject。
static napi_value NapiCoreAsyncSubmitBool(napi_env env, const char* name, void* pack,
                                          NapiCoreCallBool call,
                                          NapiCorePackDeleter delete_pack) {
    auto* work = new (std::nothrow) NapiCoreAsyncWork();
    if (work == nullptr) {
        if (delete_pack != nullptr && pack != nullptr) {
            delete_pack(pack);
        }
        return napi_arg_throw_invalid(env, "Failed to allocate async work");
    }
    work->name = name;
    work->pack = pack;
    work->call_bool = call;
    work->delete_pack = delete_pack;
    return NapiCoreAsyncSubmit(env, work);
}

#endif  // CORE_BRIDGE_NAPI_CORE_ASYNC_H
