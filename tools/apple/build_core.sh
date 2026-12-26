#!/bin/bash
# 构建 Apple（macOS / iOS / iPadOS）共享 Rust Core 静态库、UniFFI Swift 绑定与 XCFramework。
# 仅在 macOS 主机上运行（需要 xcodebuild / lipo 与 Apple Rust targets）。
set -euo pipefail

DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
WORKSPACE_ROOT="$( cd "$DIR/../.." && pwd )"

USE_AI="false"
usage() {
    echo "用法: $0 [--ai]"
    echo "  --ai   启用 writer_uniffi/ai feature（与 Android AI 变体对齐）"
    exit 1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --ai) USE_AI="true"; shift ;;
        *) echo "未知参数: $1" >&2; usage ;;
    esac
done

if [ "$(uname -s)" != "Darwin" ]; then
    echo "错误: Apple 构建只能在 macOS 上执行（当前: $(uname -s)）。" >&2
    exit 1
fi

export PATH="$HOME/.cargo/bin:$PATH"
for tool in cargo xcodebuild lipo; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "错误: 未找到 ${tool}。" >&2
        exit 1
    fi
done

TARGETS="aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios"
if command -v rustup >/dev/null 2>&1; then
    for target in $TARGETS; do
        if ! rustup target list --installed 2>/dev/null | grep -qx "$target"; then
            echo "错误: Rust target $target 未安装。请运行:" >&2
            echo "  rustup target add $TARGETS" >&2
            exit 1
        fi
    done
fi

echo "==> 编译 Apple Rust Core（ai=${USE_AI}）"
build_apple_core() {
    local target="$1"
    if [ -n "$target" ]; then
        echo "    target: $target"
        case "$target" in
            *-apple-ios|*-apple-ios-sim)
                export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"
                ;;
            *)
                export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
                ;;
        esac
        if [ "$USE_AI" = "true" ]; then
            (cd "$WORKSPACE_ROOT" && cargo build -p writer-platform-apple --lib --release --target "$target" --features ai)
        else
            (cd "$WORKSPACE_ROOT" && cargo build -p writer-platform-apple --lib --release --target "$target")
        fi
    else
        echo "    host metadata library"
        export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
        if [ "$USE_AI" = "true" ]; then
            (cd "$WORKSPACE_ROOT" && cargo rustc -p writer-platform-apple --lib --release --features ai -- --crate-type cdylib)
        else
            (cd "$WORKSPACE_ROOT" && cargo rustc -p writer-platform-apple --lib --release -- --crate-type cdylib)
        fi
    fi
}

for target in $TARGETS; do
    build_apple_core "$target"
done
build_apple_core ""

BUILD_DIR="$WORKSPACE_ROOT/target/apple"
mkdir -p "$BUILD_DIR/macos" "$BUILD_DIR/ios-device" "$BUILD_DIR/ios-sim"

MACOS_ARM64="$WORKSPACE_ROOT/target/aarch64-apple-darwin/release/libuniffi_writer_core.a"
MACOS_X86_64="$WORKSPACE_ROOT/target/x86_64-apple-darwin/release/libuniffi_writer_core.a"
IOS_DEVICE="$WORKSPACE_ROOT/target/aarch64-apple-ios/release/libuniffi_writer_core.a"
IOS_SIM_ARM64="$WORKSPACE_ROOT/target/aarch64-apple-ios-sim/release/libuniffi_writer_core.a"
IOS_SIM_X86_64="$WORKSPACE_ROOT/target/x86_64-apple-ios/release/libuniffi_writer_core.a"
for archive in "$MACOS_ARM64" "$MACOS_X86_64" "$IOS_DEVICE" "$IOS_SIM_ARM64" "$IOS_SIM_X86_64"; do
    if [ ! -f "$archive" ]; then
        echo "错误: 未生成静态库 $archive" >&2
        exit 1
    fi
done

lipo -create "$MACOS_ARM64" "$MACOS_X86_64" -output "$BUILD_DIR/macos/libuniffi_writer_core.a"
cp "$IOS_DEVICE" "$BUILD_DIR/ios-device/libuniffi_writer_core.a"
lipo -create "$IOS_SIM_ARM64" "$IOS_SIM_X86_64" -output "$BUILD_DIR/ios-sim/libuniffi_writer_core.a"

APPLE_OUT="$WORKSPACE_ROOT/apps/apple/Generated/WriterCore"
BINDINGS_DIR="$APPLE_OUT/Bindings"
XCFRAMEWORK="$APPLE_OUT/WriterCore.xcframework"
rm -rf "$BINDINGS_DIR" "$XCFRAMEWORK"
mkdir -p "$BINDINGS_DIR"

echo "==> 生成 UniFFI Swift 绑定"
HOST_LIB="$WORKSPACE_ROOT/target/release/libuniffi_writer_core.dylib"
if [ ! -f "$HOST_LIB" ]; then
    # cargo rustc 额外的 --crate-type cdylib 产物由 rustc 写入 deps 并使用哈希文件名。
    HOST_LIB="$(find "$WORKSPACE_ROOT/target/release/deps" -maxdepth 1 -type f -name 'libuniffi_writer_core-*.dylib' -print 2>/dev/null | head -n 1)"
fi
if [ -z "$HOST_LIB" ] || [ ! -f "$HOST_LIB" ]; then
    echo "错误: 未生成宿主元数据库 $HOST_LIB" >&2
    find "$WORKSPACE_ROOT/target/release" -maxdepth 2 -name 'libuniffi_writer_core*' -print >&2 || true
    exit 1
fi
(
    cd "$WORKSPACE_ROOT"
    cargo run -p writer_uniffi --bin uniffi-bindgen-swift -- \
        "$HOST_LIB" "$BINDINGS_DIR" \
        --swift-sources --headers --modulemap \
        --module-name writer_coreFFI \
        --modulemap-filename module.modulemap
)

if [ ! -f "$BINDINGS_DIR/writer_core.swift" ] || [ ! -f "$BINDINGS_DIR/writer_coreFFI.h" ] || [ ! -f "$BINDINGS_DIR/module.modulemap" ]; then
    echo "错误: Swift 绑定生成不完整（${BINDINGS_DIR}）" >&2
    exit 1
fi

echo "==> 组装 WriterCore.xcframework"
xcodebuild -create-xcframework \
    -library "$BUILD_DIR/macos/libuniffi_writer_core.a" \
    -library "$BUILD_DIR/ios-device/libuniffi_writer_core.a" \
    -library "$BUILD_DIR/ios-sim/libuniffi_writer_core.a" \
    -output "$XCFRAMEWORK"

echo "Apple Rust Core 构建完成："
echo "  绑定: $BINDINGS_DIR"
echo "  XCFramework: $XCFRAMEWORK"
