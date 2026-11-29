#!/usr/bin/env python3
"""
CXX-Qt 迁移面静态守卫（Issue #1072）。

迁移到 CXX-Qt 的 QObject 有两个容易漏、且都只在运行期暴露的坑：

1. 方法写进了 `impl qobject::X { ... }`，但忘了在 bridge 的
   `extern "RustQt"` 里写 `#[qinvokable]` 声明。Rust 照常编译（那就是个普通
   关联方法），QML 调用才报 “is not a function”。
2. 迁移文件没登记进 `build.rs` 的 `CxxQtBuilder::files([...])`。Rust 照常
   编译，链接期才报 undefined symbol。

本脚本只读源码，不需要先构建。检查项：

- 检查 1：QML 里通过 `<xxx>BackendRef.<name>` / `<xxx>Backend.<name>` 调用的
  成员，如果该后端已迁到 CXX-Qt，就必须同时出现在 bridge 声明与 impl 里；
  「impl 有、bridge 没有」正是第 1 类坑，直接报错。
- 检查 2：含 `#[cxx_qt::bridge]` 的源文件必须同时出现在 Linux 与 Windows 的
  `CxxQtBuilder::files([...])` 清单里。

用法：
    python3 tools/check_qt_cxxqt_surface.py [--repo-root .]

退出码：0 全部通过；1 有违规。
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

BRIDGE_MARKER = "#[cxx_qt::bridge]"
BRIDGE_MOD = re.compile(r"^pub mod qobject\s*\{", re.M)
QATTR_DECL = re.compile(r"#\[q(?:invokable|signal)\]\s*\n\s*fn\s+(\w+)\s*\(", re.M)
# `#[qproperty(ty, name, READ = ..., NOTIFY = ..., cxx_name = "...")]`：QML 可见名
# 优先取 cxx_name，否则取第二个位置参数。
QPROP_DECL = re.compile(r"#\[qproperty\(([^)]*)\)\]", re.S)
IMPL_HEAD = re.compile(r"^impl\s+qobject::(\w+)\s*\{", re.M)
QSIG_DECL = re.compile(r"#\[qsignal\][^\n]*\n\s*fn\s+(\w+)\s*\(", re.M)


def matching_brace(text: str, open_index: int) -> int:
    """返回与 text[open_index] == '{' 匹配的 '}' 的下标。"""
    depth = 0
    for index in range(open_index, len(text)):
        char = text[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return index
    raise ValueError("unbalanced braces")


def property_names(text: str) -> set[str]:
    """bridge 里所有 qproperty 的 QML 可见名（cxx_name 优先）。"""
    names: set[str] = set()
    for match in QPROP_DECL.finditer(text):
        args = [part.strip() for part in match.group(1).split(",")]
        cxx_name = re.search(r'cxx_name\s*=\s*"([^"]+)"', match.group(1))
        if cxx_name:
            names.add(cxx_name.group(1))
        elif len(args) >= 2 and re.fullmatch(r"\w+", args[1]):
            names.add(args[1])
    return names


def parse_bridge(path: Path) -> tuple[str, set[str], set[str]]:
    """返回 (QObject 类型名, bridge 声明集合, impl 实现集合)。"""
    text = path.read_text(encoding="utf-8")
    declared = {m.group(1) for m in QATTR_DECL.finditer(text)} | property_names(text)

    impl_methods: set[str] = set()
    type_name = ""
    for head in IMPL_HEAD.finditer(text):
        type_name = head.group(1)
        body_start = text.index("{", head.start())
        body_end = matching_brace(text, body_start)
        body = text[body_start + 1 : body_end]
        impl_methods |= {m.group(1) for m in re.finditer(r"^\s{4}fn\s+(\w+)\s*[(<]", body, re.M)}
    return type_name, declared, impl_methods


def strip_rust_comments(text: str) -> str:
    """去掉 Rust 的 // 与 /* */ 注释：注释里提到旧绑定不算回退。"""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def strip_qml_comments(text: str) -> str:
    """去掉 // 行注释与 /* */ 块注释：注释里举例写的 `xxxBackend.foo` 不是调用点。"""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def lower_camel(name: str) -> str:
    return name[:1].lower() + name[1:] if name else name


def qml_members(root: Path) -> dict[str, dict[str, set[str]]]:
    """{QObject 小驼峰名: {成员名: {qml 文件}}}"""
    usage: dict[str, dict[str, set[str]]] = {}
    for qml in (root / "apps/Linux_qt/qml").rglob("*.qml"):
        text = strip_qml_comments(qml.read_text(encoding="utf-8"))
        # 引用名形如 `starmapBackendRef` / `starmapBackend`，都归到小驼峰后端名
        for match in re.finditer(r"\b([a-z]\w*?)(?i:Backend)(Ref)?\s*\.\s*(\w+)", text):
            base = lower_camel(match.group(1)) + "Backend"
            usage.setdefault(base, {}).setdefault(match.group(3), set()).add(qml.name)
    return usage


def signal_names(text: str) -> set[str]:
    """bridge 里所有 QML 能监听的信号名（qsignal 取 cxx_name，qproperty 取 NOTIFY）。"""
    names: set[str] = set()
    for match in QSIG_DECL.finditer(text):
        cxx_name = re.search(r'cxx_name\s*=\s*"([^"]+)"', match.group(0))
        names.add(cxx_name.group(1) if cxx_name else match.group(1))
    for match in QPROP_DECL.finditer(text):
        args = match.group(1)
        cxx = re.search(r'cxx_name\s*=\s*"([^"]+)"', args)
        notify = re.search(r'NOTIFY\s*=\s*(\w+)', args)
        if notify:
            names.add(notify.group(1))
        else:
            parts = [p.strip() for p in args.split(",")]
            prop = cxx.group(1) if cxx else (parts[1] if len(parts) > 1 else "")
            if prop:
                names.add(f"{prop}Changed")
    return names


def qml_signal_handlers(text: str) -> dict[str, set[str]]:
    """{backend 引用名: {Connections 里监听的 handler 名}}"""
    handlers: dict[str, set[str]] = {}
    for match in re.finditer(r"Connections\s*\{", text):
        start = match.end() - 1
        depth = 0
        end = start
        for index in range(start, len(text)):
            if text[index] == "{":
                depth += 1
            elif text[index] == "}":
                depth -= 1
                if depth == 0:
                    end = index
                    break
        block = text[start:end]
        target = re.search(r"target\s*:\s*([\w.]+)", block)
        if not target:
            continue
        ref = target.group(1).split(".")[-1]
        # 引用名可能是 `starmapBackendRef`（页内注入）或 `starmapBackend`（上下文属性）
        if ref.endswith("Ref") and len(ref) > 3:
            ref = ref[:-3]
        for handler in re.finditer(r"function\s+on([A-Z]\w*)\s*\(", block):
            name = handler.group(1)
            handlers.setdefault(ref, set()).add(name[:1].lower() + name[1:])
    return handlers


# Issue #1072 评论 D11：桥接文件清单只维护一份，两个 build.rs 都读它。
BRIDGE_MANIFEST = "apps/Linux_qt/cxxqt_bridge_files.txt"


def manifest_entries(root: Path) -> list[str]:
    path = root / BRIDGE_MANIFEST
    if not path.is_file():
        return []
    return [
        line.strip()
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.strip().startswith("#")
    ]


def parse_cxxqt_files(build_rs: Path, root: Path, prefix: str = "") -> set[str]:
    if not build_rs.is_file():
        return set()
    text = build_rs.read_text(encoding="utf-8")
    if "cxxqt_bridge_files.txt" in text:
        return {Path(prefix + entry).name for entry in manifest_entries(root)}
    start = text.find(".files([")
    if start < 0:
        return set()
    end = text.find("])", start)
    if end < 0:
        return set()
    return {
        Path(m.group(1)).name
        for m in re.finditer(r'"([^"]+\.rs)"', text[start : end])
    }


def check(root: Path) -> list[str]:
    problems: list[str] = []
    all_handlers: dict[str, set[str]] = {}
    for qml in (root / "apps/Linux_qt/qml").rglob("*.qml"):
        for ref, names in qml_signal_handlers(strip_qml_comments(qml.read_text(encoding="utf-8"))).items():
            all_handlers.setdefault(ref, set()).update(names)
    bridges: dict[str, Path] = {}
    for path in sorted((root / "apps/Linux_qt").glob("src/**/*.rs")):
        if BRIDGE_MARKER not in path.read_text(encoding="utf-8"):
            continue
        type_name, declared, implemented = parse_bridge(path)
        if type_name:
            bridges[lower_camel(type_name)] = path

        qml_used = qml_members(root).get(lower_camel(type_name), {})

        handlers = all_handlers.get(lower_camel(type_name), set())
        signals = signal_names(path.read_text(encoding="utf-8"))
        for handler in sorted(handlers):
            if handler not in signals:
                problems.append(
                    f"{path.relative_to(root)}: QML Connections 里监听的 {handler} "
                    f"没有对应信号（{type_name} 的信号：{', '.join(sorted(signals)) or '无'}）"
                )

        for member, files in sorted(qml_used.items()):
            if member in implemented and member not in declared:
                problems.append(
                    f"{path.relative_to(root)}: QML 调用的 {member} 只在 impl 里实现，"
                    f"bridge 缺少 #[qinvokable] 声明（调用点：{', '.join(sorted(files))}）"
                )
            elif member not in implemented and member not in declared:
                problems.append(
                    f"{path.relative_to(root)}: QML 调用的 {member} 在 "
                    f"{type_name} 上不存在（调用点：{', '.join(sorted(files))}）"
                )

    # 检查 3：已迁到 CXX-Qt 的文件不得再出现旧绑定（防止回退）。
    legacy_markers = [
        "qt_base_class!",
        "qt_property!",
        "qt_signal!",
        "qt_method!",
        "QPointer",
        "queued_callback",
    ]
    for path in bridges.values():
        text = strip_rust_comments(path.read_text(encoding="utf-8"))
        leftovers = [marker for marker in legacy_markers if marker in text]
        if leftovers:
            problems.append(
                f"{path.relative_to(root)}: 已迁 CXX-Qt 的文件仍含旧绑定 {leftovers}"
            )

    linux_files = parse_cxxqt_files(root / "apps/Linux_qt/build.rs", root, "src/")
    windows_files = parse_cxxqt_files(root / "apps/windows/qt/build.rs", root, "src/shared/")
    for path in bridges.values():
        if path.name not in linux_files:
            problems.append(f"apps/Linux_qt/build.rs: CxxQtBuilder::files 缺少 {path.name}")
        if path.name not in windows_files:
            problems.append(f"apps/windows/qt/build.rs: CxxQtBuilder::files 缺少 {path.name}")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description="CXX-Qt 迁移面静态守卫")
    parser.add_argument("--repo-root", default=".", help="仓库根目录（默认当前目录）")
    args = parser.parse_args()

    root = Path(args.repo_root).resolve()
    problems = check(root)
    if problems:
        print(f"CXX-Qt 迁移面检查失败（{len(problems)} 项）：")
        for item in problems:
            print(f"  - {item}")
        return 1
    print("CXX-Qt 迁移面检查通过：QML 调用面与 bridge 一致，Linux/Windows 构建清单齐全。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
