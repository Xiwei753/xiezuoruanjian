#!/usr/bin/env python3
"""
Harmony Native Bridge 一致性静态守卫脚本。

检查 Harmony native 桥接的完整性，确保不会落回 mock、
NAPI 注册与 ArkTS 调用一致、C header 与 Rust FFI 导出一致等。
"""

import argparse
import os
import re
import sys
from pathlib import Path
from typing import List, Tuple


# ---------------------------------------------------------------------------
# 工具函数
# ---------------------------------------------------------------------------

def read_file(path: str) -> str:
    """读取文件内容，不存在则返回 None。"""
    p = Path(path)
    if not p.is_file():
        return None
    return p.read_text(encoding="utf-8", errors="replace")


def result_line(name: str, passed: bool, detail: str = "") -> str:
    status = "PASS" if passed else "FAIL"
    line = f"  [{status}] {name}"
    if detail:
        line += f" — {detail}"
    return line


# ---------------------------------------------------------------------------
# 检查 1: NativeWriterCoreBridge.ets 不能落回 mock
# ---------------------------------------------------------------------------

def check_native_bridge_no_mock(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []

    # 1a: 扫描所有 Native*Bridge.ets 文件，检查不能有 MockWriterCoreBridge 的 import 或使用
    # #629 迁移后：NativeWriterCoreBridge 在 corebridge/ 根，其余 Native*Bridge 与
    # NativeCoreModule 在 corebridge/native/。NativeWorkspaceBridge 已随 Workspace
    # 拆成 Project 而移除。
    bridge_files = [
        "NativeWriterCoreBridge.ets",
        "NativeCoreModule.ets",
        "NativeProjectBridge.ets",
        "NativeChapterBridge.ets",
        "NativeSettingsBridge.ets",
        "NativeSyncBridge.ets",
        "NativeStatsBridge.ets",
        "NativeStarMapBridge.ets",
    ]
    ets_corebridge_root = "entry/src/main/ets/corebridge"
    ets_corebridge_native = "entry/src/main/ets/corebridge/native"
    all_bridge_content = ""
    for bf in bridge_files:
        if bf == "NativeWriterCoreBridge.ets":
            fpath = os.path.join(harmony_root, ets_corebridge_root, bf)
        else:
            fpath = os.path.join(harmony_root, ets_corebridge_native, bf)
        c = read_file(fpath)
        if c is not None:
            all_bridge_content += c + "\n"
    if not all_bridge_content.strip():
        results.append((False, "No Native*Bridge.ets files found"))
        return results

    has_mock_import = bool(re.search(r"import\s+.*MockWriterCoreBridge", all_bridge_content))
    has_mock_usage = bool(re.search(r"\bMockWriterCoreBridge\b", all_bridge_content))
    mock_ok = not has_mock_import and not has_mock_usage
    detail = ""
    if has_mock_import:
        detail += "发现 MockWriterCoreBridge import; "
    if has_mock_usage:
        detail += "发现 MockWriterCoreBridge 使用; "
    results.append((mock_ok, f"Native*Bridge.ets 不含 MockWriterCoreBridge — {detail.strip(' ;')}"))

    # 1b: initialize() 失败时不能降级到 mock
    # 只检查 NativeWriterCoreBridge.ets 中的 initialize 方法
    main_bridge_path = os.path.join(harmony_root, "entry/src/main/ets/corebridge/NativeWriterCoreBridge.ets")
    main_bridge_content = read_file(main_bridge_path)
    if main_bridge_content is None:
        results.append((False, f"文件不存在: {main_bridge_path}"))
        return results

    init_match = re.search(
        r"(?:async\s+)?initialize\s*\([^)]*\)\s*(?::\s*[^{]+?)?\{",
        main_bridge_content,
    )
    degrade_ok = True
    degrade_detail = ""
    if init_match:
        start = init_match.end() - 1
        depth = 0
        end = start
        for i in range(start, len(main_bridge_content)):
            if main_bridge_content[i] == "{":
                depth += 1
            elif main_bridge_content[i] == "}":
                depth -= 1
                if depth == 0:
                    end = i + 1
                    break
        init_body = main_bridge_content[start:end]

        init_body_no_comments = re.sub(r"//.*$", "", init_body, flags=re.MULTILINE)
        init_body_no_comments = re.sub(r"/\*.*?\*/", "", init_body_no_comments, flags=re.DOTALL)

        if re.search(r"[Mm]ock", init_body_no_comments):
            degrade_ok = False
            degrade_detail = "initialize() 方法体中包含 mock 降级逻辑"
        if re.search(r"fallback.*mock|mock.*fallback", init_body_no_comments, re.IGNORECASE):
            degrade_ok = False
            degrade_detail = "initialize() 方法体中包含 fallback 到 mock 的逻辑"
        if degrade_ok and not degrade_detail:
            degrade_detail = "initialize() 不含 mock 降级"
    else:
        degrade_ok = False
        degrade_detail = "未找到 initialize() 方法定义"

    results.append((degrade_ok, f"NativeWriterCoreBridge.ets initialize() 不降级到 mock — {degrade_detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 2: AppContext 装配 NativeWriterCoreBridge 且无 mock 切换
# ---------------------------------------------------------------------------

def check_app_context_native_default(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []
    # #629 迁移后：AppContext 从 common/ 移到 app/，不再有 environment:'native' 字段，
    # 而是在构造时直接 this.bridge = NativeWriterCoreBridge.getInstance()。
    fpath = os.path.join(harmony_root, "entry/src/main/ets/app/AppContext.ets")
    content = read_file(fpath)

    if content is None:
        results.append((False, f"文件不存在: {fpath}"))
        return results

    # 2a: 必须导入 NativeWriterCoreBridge 并在构造中装配 getInstance()
    has_import = bool(re.search(r"import\s+.*NativeWriterCoreBridge", content))
    has_assemble = bool(re.search(r"NativeWriterCoreBridge\s*\.\s*getInstance\s*\(\s*\)", content))
    assemble_ok = has_import and has_assemble
    detail_parts = []
    if not has_import:
        detail_parts.append("未找到 NativeWriterCoreBridge import")
    if not has_assemble:
        detail_parts.append("未找到 NativeWriterCoreBridge.getInstance() 装配")
    detail = "; ".join(detail_parts) if detail_parts else "import 与 getInstance() 装配均存在"
    results.append((assemble_ok, f"AppContext.ets 装配 NativeWriterCoreBridge — {detail}"))

    # 2b: 不能含 mock/native 运行时切换或 mock 桥接
    has_mock_ref = bool(re.search(r"\bMockWriterCoreBridge\b", content))
    has_smoke_test = bool(re.search(r"nativeSmokeTest", content))
    has_env_mock = bool(re.search(r"environment\s*===?\s*['\"]mock['\"]", content))
    has_use_mock = bool(re.search(r"\buseMock\b", content))
    no_switch_ok = not (has_mock_ref or has_smoke_test or has_env_mock or has_use_mock)
    bad = []
    if has_mock_ref:
        bad.append("MockWriterCoreBridge")
    if has_smoke_test:
        bad.append("nativeSmokeTest")
    if has_env_mock:
        bad.append("environment === 'mock'")
    if has_use_mock:
        bad.append("useMock")
    detail = "无 mock 切换" if no_switch_ok else f"发现禁止项: {bad}"
    results.append((no_switch_ok, f"AppContext.ets 不含 mock/native 运行时切换 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 3: EntryAbility 必须 setAbilityContext
# ---------------------------------------------------------------------------

def check_entry_ability_set_context(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []
    fpath = os.path.join(harmony_root, "entry/src/main/ets/entryability/EntryAbility.ets")
    content = read_file(fpath)

    if content is None:
        results.append((False, f"文件不存在: {fpath}"))
        return results

    on_create_match = re.search(
        r"(?:async\s+)?onCreate\s*\([^)]*\)\s*(?::\s*[^{]+?)?\{",
        content,
    )
    if on_create_match is None:
        results.append((False, "EntryAbility.ets 未找到 onCreate() 方法"))
        return results

    start = on_create_match.end() - 1
    depth = 0
    end = start
    for i in range(start, len(content)):
        if content[i] == "{":
            depth += 1
        elif content[i] == "}":
            depth -= 1
            if depth == 0:
                end = i + 1
                break
    body = content[start:end]

    has_set = bool(re.search(r"getAppContext\(\)\s*\.?\s*setAbilityContext\s*\(", body))
    results.append((
        has_set,
        f"EntryAbility.ets onCreate() 调用 getAppContext().setAbilityContext() — {'存在' if has_set else '未找到'}",
    ))

    return results


# ---------------------------------------------------------------------------
# 检查 4: Index 只做 Navigation 宿主
# ---------------------------------------------------------------------------

def check_index_native_init(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []
    # #629 后 Index.ets 简化为只渲染 AppNavigation，不再有 initAndLoad/nativeBridge。
    # 初始化在 AppContext 构造 + EntryAbility.onCreate。
    fpath = os.path.join(harmony_root, "entry/src/main/ets/pages/Index.ets")
    content = read_file(fpath)

    if content is None:
        results.append((False, f"文件不存在: {fpath}"))
        return results

    # 4a: 必须导入 AppNavigation 并在 build() 中渲染 AppNavigation()
    has_nav_import = bool(re.search(r"import\s+.*AppNavigation", content))
    has_nav_render = bool(re.search(r"AppNavigation\s*\(\s*\)", content))
    nav_ok = has_nav_import and has_nav_render
    detail_parts = []
    if not has_nav_import:
        detail_parts.append("未找到 AppNavigation import")
    if not has_nav_render:
        detail_parts.append("未找到 AppNavigation() 渲染")
    detail = "; ".join(detail_parts) if detail_parts else "import 与渲染均存在"
    results.append((nav_ok, f"Index.ets 渲染 AppNavigation — {detail}"))

    # 4b: 不应堆业务逻辑：不含 initAndLoad/nativeBridge/MockWriterCoreBridge/mock 降级
    has_init_and_load = bool(re.search(r"\binitAndLoad\b", content))
    has_native_bridge = bool(re.search(r"\bnativeBridge\b", content))
    has_mock_ref = bool(re.search(r"\bMockWriterCoreBridge\b", content))
    has_mock_degrade = bool(re.search(r"[Mm]ock", content))
    clean_ok = not (has_init_and_load or has_native_bridge or has_mock_ref or has_mock_degrade)
    bad = []
    if has_init_and_load:
        bad.append("initAndLoad")
    if has_native_bridge:
        bad.append("nativeBridge")
    if has_mock_ref:
        bad.append("MockWriterCoreBridge")
    if has_mock_degrade:
        bad.append("mock")
    detail = "无业务逻辑残留" if clean_ok else f"发现禁止项: {bad}"
    results.append((clean_ok, f"Index.ets 不堆业务逻辑 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 5: CMakeLists.txt 必须检查 prebuilt SO
# ---------------------------------------------------------------------------

def check_cmake_prebuilt_so(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []
    fpath = os.path.join(harmony_root, "entry/src/main/cpp/CMakeLists.txt")
    content = read_file(fpath)

    if content is None:
        results.append((False, f"文件不存在: {fpath}"))
        return results

    has_fatal = bool(re.search(r"FATAL_ERROR", content))
    has_so_check = bool(re.search(r"libwriter_core_ffi\.so", content))

    ok = has_fatal and has_so_check
    detail_parts = []
    if not has_fatal:
        detail_parts.append("未找到 FATAL_ERROR")
    if not has_so_check:
        detail_parts.append("未找到 libwriter_core_ffi.so 检查")
    detail = "; ".join(detail_parts) if detail_parts else "存在 FATAL_ERROR 和 libwriter_core_ffi.so 检查"

    results.append((ok, f"CMakeLists.txt 包含 FATAL_ERROR + libwriter_core_ffi.so 检查 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 6: napi_init.cpp 注册函数名 vs NativeWriterCoreBridge.ets 调用名
# ---------------------------------------------------------------------------

def check_napi_vs_arkts(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []

    # 6a: 提取所有 napi_*.cpp 中注册的函数名
    # #629 迁移后：napi_*.cpp 从 cpp/ 移到 cpp/corebridge/napi/。
    # Issue #958：补上 napi_correction.cpp，否则校对域函数完全不在守卫内。
    # Issue #1072 之后：普通函数的 handler 与注册表由 tools/bridge_codegen 生成，
    # 手写文件只剩生命周期/诊断（napi_lifecycle.cpp）与中文校对（napi_correction.cpp）。
    # 注册名可能出现在生成文件或手写文件里，两处都要扫描。
    napi_files = [
        "napi_init.cpp",
        "napi_lifecycle.cpp",
        "napi_correction.cpp",
        "generated/napi_core_methods.inc",
        "generated/napi_core_descriptors.inc",
    ]
    cpp_napi_dir = "entry/src/main/cpp/corebridge/napi"
    napi_content = ""
    for nf in napi_files:
        fpath = os.path.join(harmony_root, cpp_napi_dir, nf)
        content = read_file(fpath)
        if content is not None:
            napi_content += content + "\n"
    if not napi_content.strip():
        results.append((False, "No napi_*.cpp files found"))
        return results

    napi_funcs = set()
    for m in re.finditer(r"\"(native\w+)\"", napi_content):
        napi_funcs.add(m.group(1))

    for m in re.finditer(r"napi_set_property_name\s*\([^,]+,\s*\"(\w+)\"", napi_content):
        napi_funcs.add(m.group(1))

    # 6b: 提取所有 Native*Bridge.ets 中调用的函数名
    # #629 迁移后：NativeWriterCoreBridge 在 corebridge/ 根，其余 Native*Bridge 与
    # NativeCoreModule 在 corebridge/native/，NativeEditorSessionBridge 在
    # feature/editor/interop/。NativeWorkspaceBridge 已移除。
    bridge_locations = [
        ("NativeWriterCoreBridge.ets", "entry/src/main/ets/corebridge"),
        ("NativeCoreModule.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeProjectBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeChapterBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeSettingsBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeSyncBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeStatsBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeStarMapBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeDiagnosticsBridge.ets", "entry/src/main/ets/corebridge/native"),
        ("NativeEditorSessionBridge.ets", "entry/src/main/ets/feature/editor/interop"),
        # Issue #958：校对域的 ArkTS 调用也必须与 NAPI 注册名对齐。
        ("NativeCorrectionBridge.ets", "entry/src/main/ets/feature/editor/correction"),
    ]
    bridge_content = ""
    for bf, subdir in bridge_locations:
        fpath = os.path.join(harmony_root, subdir, bf)
        c = read_file(fpath)
        if c is not None:
            bridge_content += c + "\n"
    if not bridge_content.strip():
        results.append((False, "No Native*Bridge.ets files found"))
        return results

    arkts_funcs = set()
    for m in re.finditer(
        r"(?:getNativeModule|nativeModule)\s*\(\s*\)\s*\.\s*(native\w+)\s*\(",
        bridge_content,
    ):
        arkts_funcs.add(m.group(1))

    for m in re.finditer(r"this\.nativeModule\.\s*(native\w+)\s*\(", bridge_content):
        arkts_funcs.add(m.group(1))

    # 6c: 比对
    missing_in_napi = arkts_funcs - napi_funcs
    ok = len(missing_in_napi) == 0
    if ok:
        detail = f"NAPI 注册 {len(napi_funcs)} 个函数, ArkTS 调用 {len(arkts_funcs)} 个函数, 全部覆盖"
    else:
        detail = f"NAPI 注册 {len(napi_funcs)} 个函数, ArkTS 调用 {len(arkts_funcs)} 个函数; NAPI 缺失: {sorted(missing_in_napi)}"

    results.append((ok, f"napi_init.cpp 注册函数覆盖 ArkTS 调用 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 7: writer_core_bridge.h 声明 vs Rust ffi/mod.rs 导出
# ---------------------------------------------------------------------------

def check_c_header_vs_rust_ffi(harmony_root: str, core_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []

    # 7a: 提取 writer_core_bridge.h 中的函数声明
    # #629 迁移后：header 从 cpp/ 移到 cpp/corebridge/writer_core_bridge.h。
    header_path = os.path.join(harmony_root, "entry/src/main/cpp/corebridge/writer_core_bridge.h")
    header_content = read_file(header_path)
    if header_content is None:
        results.append((False, f"文件不存在: {header_path}"))
        return results

    header_funcs = set()
    for m in re.finditer(r"\b(writer_core_\w+)\s*\(", header_content):
        header_funcs.add(m.group(1))

    # 7b: 提取 Rust ffi 目录下所有 .rs 文件中的导出函数
    # 兼容 core_root=core (ffi 在 core/writer_core/src/ffi) 与 core_root=core/writer_core 两种调用。
    ffi_dir = os.path.join(core_root, "src/ffi")
    if not os.path.isdir(ffi_dir):
        writer_core_ffi = os.path.join(core_root, "writer_core/src/ffi")
        if os.path.isdir(writer_core_ffi):
            ffi_dir = writer_core_ffi

    # Issue #670 评论 5652500781：writer_core_init_diagnostics 等 Harmony 平台专用
    # C-ABI 入口定义在 writer-platform-harmony cdylib (platform/rust/harmony/src/)，
    # 不在 core/writer_core/src/ffi。检查必须同时扫描平台 FFI 导出，否则会把
    # 实际存在的符号误报为 "C header 有但 Rust 缺失"。
    repo_root = os.path.dirname(os.path.dirname(harmony_root))
    platform_harmony_dir = os.path.join(repo_root, "platform/rust/harmony/src")

    rust_funcs = set()
    # 提取 #[no_mangle] ... pub [unsafe] extern "C" fn writer_core_XXX。
    # `unsafe` 不是 C 导出的必要条件：`#[no_mangle] pub extern "C" fn` 同样是合法导出，
    # 仓库两种写法并存（如 writer_core_get_correction_resource_status）。把 unsafe
    # 当硬条件会把真实存在的导出误报成“C header 有但 Rust 缺失”。
    # 分步匹配以避免嵌套量词导致的指数回溯 (CodeQL py/redos)：
    # 旧的单正则 `#[no_mangle]\s*(?:(?:#\[[^\]]*\]|//[^\n]*\n\s*)\s*)*pub\s+...`
    # 中 `(?:(?:...)\s*)*` 是嵌套量词，在 `#[no_mangle]//\n` 后跟多个 ` //\n`
    # 重复时可能触发指数回溯。
    # 第一步定位 #[no_mangle]；第二步顺序跳过空白/属性宏 #[...]/行注释 //...\n；
    # 第三步匹配 pub [unsafe] extern "C" fn writer_core_XXX。三个正则均无嵌套量词。
    no_mangle_re = re.compile(r"#\[no_mangle\]")
    skip_re = re.compile(r"\s+|#\[[^\]]*\]|//[^\n]*\n")
    export_re = re.compile(r'pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(writer_core_\w+)')

    scan_dirs = []
    if os.path.isdir(ffi_dir):
        scan_dirs.append(ffi_dir)
    else:
        results.append((False, f"Rust ffi 目录不存在: {ffi_dir}"))
        return results
    if os.path.isdir(platform_harmony_dir):
        scan_dirs.append(platform_harmony_dir)

    for scan_dir in scan_dirs:
        for rs_file in Path(scan_dir).rglob("*.rs"):
            rs_content = rs_file.read_text(encoding="utf-8", errors="replace")
            for nm in no_mangle_re.finditer(rs_content):
                pos = nm.end()
                # 顺序跳过连续的空白/属性宏/行注释（每个子模式独立，无嵌套量词）
                while True:
                    sm = skip_re.match(rs_content, pos)
                    if sm is None:
                        break
                    pos = sm.end()
                em = export_re.match(rs_content, pos)
                if em is not None:
                    rust_funcs.add(em.group(1))

    # 7c: 比对
    in_header_not_in_rust = header_funcs - rust_funcs
    in_rust_not_in_header = rust_funcs - header_funcs

    ok = len(in_header_not_in_rust) == 0
    if ok:
        detail = f"C header 声明 {len(header_funcs)} 个函数, Rust FFI 导出 {len(rust_funcs)} 个函数, C header 是 Rust 子集"
    else:
        detail = f"C header 有但 Rust 缺失: {sorted(in_header_not_in_rust)}"

    results.append((ok, f"writer_core_bridge.h 声明是 Rust FFI 导出的子集 — {detail}"))

    if in_rust_not_in_header:
        results.append((
            True,
            f"Rust FFI 有但 C header 缺失（可能 Desktop 专用）: {sorted(in_rust_not_in_header)}",
        ))

    return results


# ---------------------------------------------------------------------------
# 检查 10: ArkTS 声明 vs 生成注册表（同一份生成结果的两个视图）
# ---------------------------------------------------------------------------

def check_generated_declarations_vs_registry(harmony_root: str) -> List[Tuple[bool, str]]:
    """比较 NativeCoreExports.generated.ets 与 napi_core_descriptors.inc。

    两者都由 tools/bridge_codegen 生成：注册表决定运行时可调用的方法名，
    ArkTS 声明决定编译期可调用的方法名。任何一边手工改动都会让两边漂移，
    因此这里要求集合完全相等（不是包含关系）。
    """
    results: List[Tuple[bool, str]] = []
    descriptors_path = os.path.join(
        harmony_root, "entry/src/main/cpp/corebridge/napi/generated/napi_core_descriptors.inc")
    declarations_path = os.path.join(
        harmony_root, "entry/src/main/ets/corebridge/native/NativeCoreExports.generated.ets")

    descriptors = read_file(descriptors_path)
    declarations = read_file(declarations_path)
    if descriptors is None:
        results.append((False, f"文件不存在: {descriptors_path}"))
        return results
    if declarations is None:
        results.append((False, f"文件不存在: {declarations_path}"))
        return results

    registered = set(re.findall(r'\{"(native\w+)"', descriptors))
    declared = set(re.findall(r"^\s+(native\w+)\s*\(", declarations, re.MULTILINE))

    ok = registered == declared
    if ok:
        detail = f"注册表与 ArkTS 声明各 {len(registered)} 个方法，完全一致"
    else:
        detail = ("注册表有但声明缺失: {missing}; 声明有但注册表缺失: {extra}").format(
            missing=sorted(registered - declared), extra=sorted(declared - registered))
    results.append((ok, f"生成注册表与生成的 ArkTS 声明一致 — {detail}"))
    return results


# ---------------------------------------------------------------------------
# 检查 8: README 不能写未接入 Rust Core / mock-only
# ---------------------------------------------------------------------------

def check_readme_no_mock_claims(harmony_root: str) -> List[Tuple[bool, str]]:
    results: List[Tuple[bool, str]] = []
    fpath = os.path.join(harmony_root, "README.md")
    content = read_file(fpath)

    if content is None:
        results.append((True, "README.md 不存在，跳过检查"))
        return results

    forbidden_patterns = [
        (r"未接入\s*Rust\s*Core", "未接入 Rust Core"),
        (r"mock-only", "mock-only"),
        (r"Native\s*空壳[，,]?\s*待实现", "Native 空壳，待实现"),
        (r"真实桥接待开始", "真实桥接待开始"),
        (r"当前所有页面和桥接均使用\s*mock\s*数据", "当前所有页面和桥接均使用 mock 数据"),
    ]

    found = []
    for pattern, label in forbidden_patterns:
        if re.search(pattern, content):
            found.append(label)

    ok = len(found) == 0
    detail = "无禁止用语" if ok else f"发现禁止用语: {found}"
    results.append((ok, f"README.md 不含 mock/未接入 声明 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 检查 9: ArkTS 相对 import 路径可解析
# ---------------------------------------------------------------------------

def check_arkts_relative_imports_resolvable(harmony_root: str) -> List[Tuple[bool, str]]:
    """遍历所有 .ets 文件，检查相对 import 路径能解析到实际存在的文件/目录。

    防止 #629 之类的 import 层级回归（如 ../../ 误写成 ../../../）。
    跳过 @ohos.* / @kit.* 等非相对路径。
    """
    results: List[Tuple[bool, str]] = []
    ets_root = os.path.join(harmony_root, "entry/src/main/ets")
    if not os.path.isdir(ets_root):
        results.append((False, f"ets 目录不存在: {ets_root}"))
        return results

    import_re = re.compile(r"""import\s+.*\s+from\s+['"]([^'"]+)['"]""")
    unresolved: List[Tuple[str, int, str]] = []
    total_imports = 0
    checked_files = 0

    for dirpath, _dirnames, filenames in os.walk(ets_root):
        for fname in filenames:
            if not fname.endswith(".ets"):
                continue
            fpath = os.path.join(dirpath, fname)
            content = read_file(fpath)
            if content is None:
                continue
            checked_files += 1
            file_dir = os.path.dirname(fpath)
            for line_no, line in enumerate(content.splitlines(), start=1):
                m = import_re.search(line)
                if m is None:
                    continue
                relpath = m.group(1)
                if not relpath.startswith("."):
                    continue
                resolved = os.path.normpath(os.path.join(file_dir, relpath))
                # Issue #1007：entry/hvigorfile.ts 在 CompileArkTS 前生成
                # generated/BuildRevision.ets；该文件不入库，干净检出时静态检查
                # 不能要求它已存在。
                if resolved.startswith(os.path.join(ets_root, "generated") + os.sep):
                    continue
                total_imports += 1
                if (os.path.exists(resolved)
                        or os.path.exists(resolved + ".ets")
                        or os.path.exists(resolved + ".ts")):
                    continue
                rel_fpath = os.path.relpath(fpath, harmony_root)
                unresolved.append((rel_fpath, line_no, relpath))

    ok = len(unresolved) == 0
    if ok:
        detail = (f"扫描 {checked_files} 个 .ets 文件, "
                  f"{total_imports} 个相对 import, 全部可解析")
    else:
        head = "; ".join(f"{f}:{ln} '{rp}'"
                         for f, ln, rp in unresolved[:10])
        suffix = f"; ... 共 {len(unresolved)} 个" if len(unresolved) > 10 else ""
        detail = (f"扫描 {checked_files} 个 .ets 文件, "
                  f"{total_imports} 个相对 import; "
                  f"{len(unresolved)} 个无法解析: {head}{suffix}")

    results.append((ok, f"ArkTS 相对 import 路径可解析 — {detail}"))

    return results


# ---------------------------------------------------------------------------
# 主函数
# ---------------------------------------------------------------------------

def main():
    parser = argparse.ArgumentParser(
        description="Harmony Native Bridge 一致性静态守卫"
    )
    parser.add_argument(
        "--harmony-root",
        default="apps/harmony",
        help="Harmony 应用根目录（默认: apps/harmony）",
    )
    parser.add_argument(
        "--core-root",
        default="core/writer_core",
        help="Rust writer_core 根目录（默认: core/writer_core）",
    )
    args = parser.parse_args()

    harmony_root = os.path.normpath(args.harmony_root)
    core_root = os.path.normpath(args.core_root)

    print("=" * 60)
    print("Harmony Native Bridge 一致性检查")
    print("=" * 60)
    print(f"  harmony-root: {harmony_root}")
    print(f"  core-root:    {core_root}")
    print()

    all_results: List[Tuple[bool, str]] = []

    checks = [
        ("1. NativeWriterCoreBridge.ets 不落回 mock", check_native_bridge_no_mock, harmony_root),
        ("2. AppContext 装配 NativeWriterCoreBridge 且无 mock 切换", check_app_context_native_default, harmony_root),
        ("3. EntryAbility 必须 setAbilityContext", check_entry_ability_set_context, harmony_root),
        ("4. Index 只做 Navigation 宿主", check_index_native_init, harmony_root),
        ("5. CMakeLists.txt 必须检查 prebuilt SO", check_cmake_prebuilt_so, harmony_root),
        ("6. NAPI 注册 vs ArkTS 调用", check_napi_vs_arkts, harmony_root),
        ("7. C header vs Rust FFI", lambda hr: check_c_header_vs_rust_ffi(hr, core_root), harmony_root),
        ("8. README 不含 mock 声明", check_readme_no_mock_claims, harmony_root),
        ("9. ArkTS 相对 import 路径可解析", check_arkts_relative_imports_resolvable, harmony_root),
        ("10. 生成注册表 vs 生成的 ArkTS 声明", check_generated_declarations_vs_registry, harmony_root),
    ]

    for title, check_fn, root in checks:
        print(f"[检查] {title}")
        try:
            results = check_fn(root)
        except Exception as e:
            results = [(False, f"检查异常: {e}")]
        for passed, detail in results:
            print(result_line("", passed, detail))
            all_results.append((passed, detail))
        print()

    failures = sum(1 for passed, _ in all_results if not passed)
    print("=" * 60)
    if failures == 0:
        print("ALL PASS")
    else:
        print(f"{failures} FAILURES")
    print("=" * 60)

    sys.exit(1 if failures > 0 else 0)


if __name__ == "__main__":
    main()
