# build_harmony.ps1 - Windows build script for HarmonyOS FFI library
#
# Cross-compiles Rust writer_core FFI .so using DevEco Studio's OHOS NDK.
# Output: apps/harmony/entry/src/main/prebuilt/arm64-v8a/libwriter_core_ffi.so
#
# Prerequisites:
#   - Rust toolchain + rustup target add aarch64-unknown-linux-ohos
#   - DevEco Studio NEXT (includes OHOS NDK)
#
# 注：OHOS NDK / aarch64-unknown-linux-ohos / SDK 目录命名 openharmony/native
# 都是工具链命名事实，不代表产品兼容 OpenHarmony。本客户端只做 HarmonyOS。
#
# Usage:
#   .\tools\build_harmony.ps1

$ErrorActionPreference = "Stop"

$WorkspaceRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$PrebuiltDir = Join-Path $WorkspaceRoot "apps\harmony\entry\src\main\prebuilt\arm64-v8a"

Write-Host "=== Sujian HarmonyOS FFI Build (Windows) ===" -ForegroundColor Cyan
Write-Host ""

# Issue #1072: Rust C ABI 导出签名是唯一来源，C header / 普通 NAPI handler /
# 注册表 / ArkTS 声明由 tools/bridge_codegen 生成并在编译前重跑，
# 避免手抄的三份声明与 Rust 接口漂移。
Write-Host "Generating Harmony bridge declarations (tools/bridge_codegen)..."
cargo run --quiet `
    --manifest-path (Join-Path $WorkspaceRoot "tools\bridge_codegen\Cargo.toml") `
    --target-dir (Join-Path $WorkspaceRoot "target\bridge_codegen") `
    -- --repo $WorkspaceRoot
if ($LASTEXITCODE -ne 0) {
    throw "bridge_codegen failed with exit code $LASTEXITCODE"
}
Write-Host ""

# Find OHOS NDK
$NdkHome = $env:OHOS_NDK_HOME
if (-not $NdkHome) {
    $DevEcoSdkPaths = @(
        "${env:LOCALAPPDATA}\Huawei\Sdk\openharmony\native",
        "C:\Users\$env:USERNAME\ruanjian\DevEco Studio\sdk\default\openharmony\native",
        "C:\Users\$env:USERNAME\devecosdk\openharmony\native"
    )
    foreach ($p in $DevEcoSdkPaths) {
        if (Test-Path (Join-Path $p "llvm\bin\clang.exe")) {
            $NdkHome = $p
            break
        }
    }
}

# If NDK path has spaces, create a junction to avoid RUSTFLAGS parsing issues
if ($NdkHome -and $NdkHome -match " ") {
    $JunctionPath = "C:\Users\$env:USERNAME\devecosdk\openharmony\native"
    if (Test-Path $JunctionPath) {
        $NdkHome = $JunctionPath
    } else {
        Write-Host "WARNING: NDK path contains spaces which may cause build issues" -ForegroundColor Yellow
        Write-Host "Create a junction: New-Item -ItemType Junction -Path 'C:\Users\$env:USERNAME\devecosdk' -Target '<DevEco SDK path>'"
    }
}

if (-not $NdkHome -or -not (Test-Path (Join-Path $NdkHome "llvm\bin\clang.exe"))) {
    Write-Host "ERROR: OHOS NDK not found" -ForegroundColor Red
    Write-Host ""
    Write-Host "Set environment variable:"
    Write-Host "  `$env:OHOS_NDK_HOME = 'C:\path\to\Sdk\openharmony\native'"
    Write-Host ""
    Write-Host "Or install OHOS NDK via DevEco Studio"
    exit 1
}

Write-Host "OHOS NDK: $NdkHome" -ForegroundColor Green

# Check Rust target
$targetInstalled = rustup target list | Select-String "aarch64-unknown-linux-ohos \(installed\)"
if (-not $targetInstalled) {
    Write-Host "ERROR: aarch64-unknown-linux-ohos target not installed" -ForegroundColor Red
    Write-Host "Run: rustup target add aarch64-unknown-linux-ohos"
    exit 1
}

# Create prebuilt directory
if (-not (Test-Path $PrebuiltDir)) {
    New-Item -ItemType Directory -Path $PrebuiltDir -Force | Out-Null
}

# Clean old library
$oldSo = Join-Path $PrebuiltDir "libwriter_core_ffi.so"
if (Test-Path $oldSo) {
    Remove-Item $oldSo -Force
    Write-Host "Cleaned old FFI library"
}

# Configure linker environment variables
# Issue #750 评论 5805353840：与 tools/build_harmony.sh 对齐。
# linker 用 clang（不是 ld.lld），RUSTFLAGS 加 --target 和 SONAME，
# 构建改到 workspace root 用 -p writer-platform-harmony，产物 libwriter_platform_harmony.so。
$ClangPath = Join-Path $NdkHome "llvm\bin\clang.exe"
$ArPath = Join-Path $NdkHome "llvm\bin\llvm-ar.exe"
$ClangTarget = "aarch64-linux-ohos"

$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_LINKER = $ClangPath
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_AR = $ArPath
$env:CC_aarch64_unknown_linux_ohos = $ClangPath
$env:AR_aarch64_unknown_linux_ohos = $ArPath
$env:CXX_aarch64_unknown_linux_ohos = (Join-Path $NdkHome "llvm\bin\clang++.exe")

# Add sysroot and library search paths for OHOS system libs
# Use junction path (no spaces) so RUSTFLAGS don't need quoting
$SysrootDir = Join-Path $NdkHome "sysroot"
$SysrootLibDir = Join-Path $SysrootDir "usr\lib\aarch64-linux-ohos"
$LlvmLibDir = Join-Path $NdkHome "llvm\lib\aarch64-linux-ohos"
$env:CFLAGS_aarch64_unknown_linux_ohos = "--target=$ClangTarget --sysroot=$SysrootDir -D__MUSL__"
$env:CXXFLAGS_aarch64_unknown_linux_ohos = "--target=$ClangTarget --sysroot=$SysrootDir -D__MUSL__"
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS = "-C link-arg=--target=$ClangTarget -C link-arg=--sysroot=$SysrootDir -C link-arg=-L$SysrootLibDir -C link-arg=-L$LlvmLibDir -C link-arg=-Wl,-soname,libwriter_core_ffi.so"

Write-Host "Linker: $ClangPath"
Write-Host "CC: $ClangPath"
Write-Host "AR: $ArPath"
Write-Host ""

# Build
Write-Host "cargo build --release --target aarch64-unknown-linux-ohos -p writer-platform-harmony" -ForegroundColor Yellow
Write-Host ""

Push-Location $WorkspaceRoot
try {
    & cargo build --release --target aarch64-unknown-linux-ohos -p writer-platform-harmony
    if ($LASTEXITCODE -ne 0) {
        Write-Host "ERROR: Rust FFI build failed" -ForegroundColor Red
        exit 1
    }
} finally {
    Pop-Location
}

# Copy .so to prebuilt
$soSource = Join-Path $WorkspaceRoot "target\aarch64-unknown-linux-ohos\release\libwriter_platform_harmony.so"
if (-not (Test-Path $soSource)) {
    Write-Host "ERROR: Build artifact not found: $soSource" -ForegroundColor Red
    exit 1
}

Copy-Item $soSource $oldSo -Force

if (-not (Test-Path $oldSo)) {
    Write-Host "ERROR: Failed to copy libwriter_core_ffi.so" -ForegroundColor Red
    exit 1
}

$fileSize = (Get-Item $oldSo).Length / 1KB
Write-Host ""
Write-Host "=== Build Succeeded ===" -ForegroundColor Green
Write-Host "  FFI library: $oldSo"
Write-Host "  Size: $([math]::Round($fileSize, 1)) KB"
Write-Host ""
Write-Host "Next: Build HarmonyOS app in DevEco Studio"
