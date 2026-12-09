#!/usr/bin/env python3
"""Check QML required bindings and parser errors using Qt's diagnostic JSON."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

CANDIDATES = (
    "qmllint-qt6", "qmllint6", "/usr/lib64/qt6/bin/qmllint",
    "/usr/lib/qt6/bin/qmllint", "/run/host/usr/lib64/qt6/bin/qmllint",
    "/run/host/usr/bin/qmllint-qt6", "/app/usr/lib64/qt6/bin/qmllint", "qmllint",
)


def find_qmllint():
    explicit = os.environ.get("QMLLINT")
    for candidate in (explicit,) if explicit else CANDIDATES:
        command = shutil.which(candidate)
        if command is None:
            continue
        result = subprocess.run([command, "--help"], capture_output=True, text=True, timeout=10)
        if result.returncode == 0 and all(
            option in result.stdout for option in ("--required", "--json", "--ignore-settings")
        ):
            return command
    raise RuntimeError("需要支持 --required 和 --json 的 Qt 6 qmllint；可通过 QMLLINT 指定。")


def check_required(qmllint, directory, imports=()):
    paths = sorted(directory.rglob("*.qml"))
    if not paths:
        raise RuntimeError(f"没有 QML 文件：{directory}")
    command = [qmllint, "--ignore-settings", "--required=warning", "-I", str(directory)]
    for path in imports:
        command.extend(["-I", str(path)])
    with tempfile.TemporaryDirectory() as tmp:
        output = Path(tmp) / "qml-diagnostics.json"
        result = subprocess.run(
            [*command, "--json", str(output), *map(str, paths)],
            capture_output=True, text=True, timeout=180,
        )
        if not output.is_file():
            raise RuntimeError(f"qmllint 没有产生诊断：{result.stderr.strip() or result.stdout.strip()}")
        records = json.loads(output.read_text(encoding="utf-8"))["files"]
    expected = {path.resolve() for path in paths}
    actual = {Path(record["filename"]).resolve() for record in records}
    if actual != expected:
        raise RuntimeError("qmllint 未报告全部 QML 文件，无法确认检查结果。")
    failures = []
    import_warnings = 0
    for record in records:
        for warning in record["warnings"]:
            category = warning["id"]
            if category == "required" or warning["type"] in {"error", "critical", "fatal"}:
                failures.append(
                    f'{record["filename"]}:{warning.get("line", 0)}: '
                    f'[{category}] {warning["message"]}'
                )
            elif category == "import":
                import_warnings += 1
    if result.returncode and not failures:
        raise RuntimeError(
            f"qmllint 异常退出（{result.returncode}）：{result.stderr.strip() or result.stdout.strip()}"
        )
    return len(paths), failures, import_warnings


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    imports = [path for path in os.environ.get("QMLLINT_IMPORT_PATH", "").split(os.pathsep) if path]
    try:
        count, failures, import_warnings = check_required(find_qmllint(), args.directory, imports)
    except (OSError, ValueError, KeyError, RuntimeError, subprocess.TimeoutExpired) as error:
        print(f"   FAIL: {error}")
        return 1
    if import_warnings:
        print(f"   WARN: {import_warnings} 条导入诊断；未解析的外部组件仍需完整构建验证。")
    if failures:
        print("   FAIL: qmllint 报出语法错误或缺少 required 绑定：")
        print("\n".join(failures))
        return 1
    print(f"   PASS ({count} 个 QML 文件未报告语法错误或缺少已解析的 required 绑定)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
