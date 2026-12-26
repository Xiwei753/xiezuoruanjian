# 构建 WinUI 3 客户端使用的共享 Rust Core（sujian_core.dll），并复制到被忽略的
# apps/windows/winui/Generated/native/win-x64/，供 Sujian.Core 随应用输出携带。
# 仅在 Windows + Rust x86_64-pc-windows-msvc 工具链上运行。
$ErrorActionPreference = "Stop"

if ($env:OS -ne "Windows_NT") {
    throw "此脚本只能在 Windows 上执行（当前系统: $env:OS）。"
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$target = "x86_64-pc-windows-msvc"
$outDir = Join-Path $repoRoot "apps/windows/winui/Generated/native/win-x64"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "未找到 cargo，请安装 Rust 工具链。"
}
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    $installed = & rustup target list --installed
    if ($installed -notcontains $target) {
        throw "Rust target $target 未安装，请运行: rustup target add $target"
    }
}

Push-Location $repoRoot
try {
    & cargo build -p writer-platform-windows-winui --lib --release --target $target
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build 失败（退出码 $LASTEXITCODE）。"
    }
}
finally {
    Pop-Location
}

$dll = Join-Path $repoRoot "target/$target/release/sujian_core.dll"
if (-not (Test-Path $dll)) {
    throw "未生成 $dll"
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
Copy-Item -Force $dll (Join-Path $outDir "sujian_core.dll")
Write-Host "已生成: $(Join-Path $outDir 'sujian_core.dll')"
