#!/bin/bash
# 一键生成 Apple 客户端依赖：Rust XCFramework/绑定 + Xcode 工程（XcodeGen）。
# 需要 macOS、Xcode 命令行工具、Rust targets 与 xcodegen（brew install xcodegen）。
set -euo pipefail

DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
WORKSPACE_ROOT="$( cd "$DIR/../.." && pwd )"

"$DIR/build_core.sh" "$@"

if ! command -v xcodegen >/dev/null 2>&1; then
    echo "错误: 未找到 xcodegen。请运行: brew install xcodegen" >&2
    exit 1
fi

echo "==> 生成 Sujian.xcodeproj"
cd "$WORKSPACE_ROOT/apps/apple"
xcodegen generate --spec project.yml
echo "完成：打开 apps/apple/Sujian.xcodeproj"
