#!/usr/bin/env python3
"""
check_i18n.py — QML i18n 完整性检查脚本

检查内容：
1. QML 中文文本必须被 qsTr() 包裹
2. zh_CN.ts 不含 unfinished/vanished 长期漏项
3. qsTr 中的中文文本必须在 zh_CN.ts 中有对应条目
4. lupdate 可用时，临时 ts 与仓库 ts 的 source 差异对比

返回码：0=通过，1=有错误
输出格式：PASS: ... / FAIL: ...，便于 CI 阅读
"""

import ast
import os
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

# ── 路径配置 ──────────────────────────────────────────────
SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.dirname(SCRIPT_DIR)
QML_DIR = os.path.join(REPO_ROOT, "apps", "Linux_qt", "qml")
TS_FILE = os.path.join(REPO_ROOT, "apps", "Linux_qt", "i18n", "zh_CN.ts")

# ── 正则 ─────────────────────────────────────────────────
# 中文字符范围（CJK Unified Ideographs）
RE_CHINESE = re.compile(r"[\u4e00-\u9fff]")
# The first literal may contain escaped quotes, or use either quote style.
RE_QSTR = re.compile(
    r"""(?<![\w$.])(?:qsTr|QT_TR_NOOP)\s*\(\s*(["'])((?:\\[\s\S]|(?!\1)[^\\\r\n])*)\1(?=\s*[,)])"""
)
# Match whole literals before looking for comments, so URLs and comment-like
# text inside a string remain code. Match translations ahead of plain literals.
RE_QML_TOKEN = re.compile(
    RE_QSTR.pattern
    + r"""|(?P<comment>(?<!\\)//[^\r\n]*|/\*[\s\S]*?\*/)|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[\s\S]|[^'\\])*'|`(?:\\[\s\S]|[^`\\])*`"""
)
# 调试输出行（console.log / debugLog / logger / log_）
RE_DEBUG = re.compile(r"(console\.log|debugLog|logger|log_)\s*\(")

# ── verbose ──────────────────────────────────────────────
VERBOSE = "--verbose" in sys.argv


def verbose(msg: str) -> None:
    if VERBOSE:
        print(msg)


def collect_qml_files(qml_dir: str) -> list[str]:
    """递归收集 qml_dir 下所有 .qml 文件"""
    result = []
    for root, _dirs, files in os.walk(qml_dir):
        for f in files:
            if f.endswith(".qml"):
                result.append(os.path.join(root, f))
    return sorted(result)


# ─────────────────────────────────────────────────────────
# 检查 1：QML 中文文本必须被 qsTr() 包裹
# ─────────────────────────────────────────────────────────
def check_chinese_in_qstr(qml_files: list[str]) -> list[str]:
    """返回错误列表，每项格式：文件:行号: 内容"""
    errors = []
    for filepath in qml_files:
        rel = os.path.relpath(filepath, REPO_ROOT)
        with open(filepath, encoding="utf-8") as fh:
            content = fh.read()

        def mask(match: re.Match) -> str:
            text = match.group()
            if match.group(1) or match.group("comment"):
                return re.sub(r"[^\r\n]", " ", text)
            return text

        remaining = RE_QML_TOKEN.sub(mask, content).splitlines()
        for lineno, (line, original) in enumerate(zip(remaining, content.splitlines()), 1):
            if RE_CHINESE.search(line) and not RE_DEBUG.search(line):
                errors.append(f"{rel}:{lineno}: {original.rstrip()}")
    return errors


# ─────────────────────────────────────────────────────────
# 检查 2：zh_CN.ts 不含 unfinished/vanished 条目
# ─────────────────────────────────────────────────────────
def check_ts_unfinished_vanished(ts_path: str) -> list[str]:
    """返回错误列表"""
    errors = []
    if not os.path.isfile(ts_path):
        errors.append(f"TS 文件不存在: {ts_path}")
        return errors

    tree = ET.parse(ts_path)
    root = tree.getroot()
    for context in root.findall("context"):
        ctx_name = context.findtext("name", "")
        for message in context.findall("message"):
            source = message.findtext("source", "")
            translation = message.find("translation")
            if translation is not None:
                ttype = translation.get("type", "")
                if ttype in ("unfinished", "vanished"):
                    errors.append(
                        f"[{ctx_name}] source=\"{source}\" → type=\"{ttype}\""
                    )
    return errors


# ─────────────────────────────────────────────────────────
# 检查 3：qsTr 中的中文文本必须在 zh_CN.ts 中有对应条目
# ─────────────────────────────────────────────────────────
def collect_qstr_sources_from_qml(qml_files: list[str]) -> set[str]:
    """从所有 QML 文件中提取 qsTr("...") 的文本"""
    sources = set()
    for filepath in qml_files:
        with open(filepath, encoding="utf-8") as fh:
            content = fh.read()
            for match in RE_QML_TOKEN.finditer(content):
                quote, body = match.group(1, 2)
                if quote and RE_CHINESE.search(body):
                    # Compare decoded values, as stored by Qt in the TS XML.
                    try:
                        sources.add(ast.literal_eval(quote + body + quote))
                    except (SyntaxError, ValueError):
                        sources.add(body)
    return sources


def collect_sources_from_ts(ts_path: str) -> set[str]:
    """从 zh_CN.ts 中提取所有 <source> 标签文本"""
    sources = set()
    if not os.path.isfile(ts_path):
        return sources
    tree = ET.parse(ts_path)
    root = tree.getroot()
    for context in root.findall("context"):
        for message in context.findall("message"):
            source = message.findtext("source", "")
            if source:
                sources.add(source)
    return sources


def check_qstr_in_ts(
    qml_sources: set[str], ts_sources: set[str]
) -> list[str]:
    """返回 qsTr 中有但 ts 中没有的文本列表"""
    missing = qml_sources - ts_sources
    return sorted(missing)


# ─────────────────────────────────────────────────────────
# 检查 4：lupdate 可用时，临时 ts 与仓库 ts 的 source 差异
# ─────────────────────────────────────────────────────────
def collect_message_keys_from_ts(ts_path: str) -> set[tuple[str, str, str, str]]:
    root = ET.parse(ts_path).getroot()
    return {
        (context.findtext("name", ""), message.findtext("source", ""),
         message.findtext("comment", ""), message.get("numerus", ""))
        for context in root.findall("context")
        for message in context.findall("message")
    }


def check_lupdate_ts_comparison(qml_dir: str, repo_ts_path: str) -> tuple[list[str], bool]:
    """Compare real Qt 6 extraction by context, text, disambiguation and plurality."""
    explicit = os.environ.get("LUPDATE")
    candidates = [explicit] if explicit else [
        "lupdate6", "lupdate-qt6", "/usr/lib/qt6/bin/lupdate",
        "/usr/lib64/qt6/bin/lupdate", "lupdate",
    ]
    lupdate_cmd = None
    for candidate in candidates:
        cmd = shutil.which(candidate)
        if cmd is None:
            continue
        try:
            version = subprocess.run([cmd, "-version"], capture_output=True, text=True, timeout=10)
        except (subprocess.TimeoutExpired, OSError):
            continue
        if version.returncode == 0 and re.search(r"\bversion\s+6\.", version.stdout + version.stderr):
            lupdate_cmd = cmd
            break
    if lupdate_cmd is None:
        return ([f"指定的 LUPDATE 不是可执行的 Qt 6 lupdate: {explicit}"], False) if explicit else ([], True)

    with tempfile.TemporaryDirectory() as tmpdir:
        tmp_ts_path = os.path.join(tmpdir, "zh_CN.ts")
        try:
            result = subprocess.run(
                [lupdate_cmd, qml_dir, "-ts", tmp_ts_path],
                capture_output=True, text=True, timeout=60,
            )
        except (subprocess.TimeoutExpired, OSError) as error:
            return ([f"Qt 6 lupdate 执行失败: {error}"], False)
        output = result.stdout + result.stderr
        if result.returncode != 0 or ": error:" in output or not os.path.isfile(tmp_ts_path):
            return ([f"Qt 6 lupdate 提取失败:\n{output.strip()}"], False)

        missing = collect_message_keys_from_ts(tmp_ts_path) - collect_message_keys_from_ts(repo_ts_path)
        return ([f"{context}: {source!r} {comment}" for context, source, comment, _ in sorted(missing)], False)


# ─────────────────────────────────────────────────────────
# 主流程
# ─────────────────────────────────────────────────────────
def main() -> int:
    has_error = False

    # 收集 QML 文件
    qml_files = collect_qml_files(QML_DIR)
    verbose(f"找到 {len(qml_files)} 个 QML 文件")

    # ── 检查 1 ──
    verbose("\n=== 检查 1: QML 中文文本必须被 qsTr() 包裹 ===")
    errs1 = check_chinese_in_qstr(qml_files)
    if errs1:
        has_error = True
        print(f"FAIL: 发现 {len(errs1)} 处中文文本未被 qsTr() 包裹")
        for e in errs1:
            print(f"  {e}")
    else:
        print("PASS: 所有 QML 中文文本均被 qsTr() 包裹")

    # ── 检查 2 ──
    verbose("\n=== 检查 2: zh_CN.ts 不含 unfinished/vanished 条目 ===")
    errs2 = check_ts_unfinished_vanished(TS_FILE)
    if errs2:
        has_error = True
        print(f"FAIL: zh_CN.ts 含 {len(errs2)} 个 unfinished/vanished 条目")
        for e in errs2:
            print(f"  {e}")
    else:
        print("PASS: zh_CN.ts 无 unfinished/vanished 条目")

    # ── 检查 3 ──
    verbose("\n=== 检查 3: qsTr 中文文本必须在 zh_CN.ts 中有对应条目 ===")
    qml_sources = collect_qstr_sources_from_qml(qml_files)
    ts_sources = collect_sources_from_ts(TS_FILE)
    verbose(f"  QML qsTr 中文文本: {len(qml_sources)} 条")
    verbose(f"  zh_CN.ts source 条目: {len(ts_sources)} 条")
    missing = check_qstr_in_ts(qml_sources, ts_sources)
    if missing:
        has_error = True
        print(f"FAIL: {len(missing)} 条 qsTr 中文文本不在 zh_CN.ts 中")
        for m in missing:
            print(f'  qsTr("{m}")')
    else:
        print("PASS: 所有 qsTr 中文文本均在 zh_CN.ts 中有对应条目")

    # ── 检查 4 ──
    verbose("\n=== 检查 4: lupdate 临时 ts 与仓库 ts 的 source 差异 ===")
    errs4, skipped4 = check_lupdate_ts_comparison(QML_DIR, TS_FILE)
    if skipped4:
        print("SKIP: 未找到 Qt 6 lupdate，仍执行上面的源码与翻译表检查")
    elif errs4:
        has_error = True
        print(f"FAIL: Qt 6 lupdate 对照失败（{len(errs4)} 项）")
        for e in errs4:
            print(f"  {e}")
    else:
        print("PASS: zh_CN.ts 包含 Qt 6 lupdate 提取的所有上下文条目")

    return 1 if has_error else 0


if __name__ == "__main__":
    sys.exit(main())
