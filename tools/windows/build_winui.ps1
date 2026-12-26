# 构建 WinUI 3 客户端（Sujian.App）：先构建共享 Rust Core，再 dotnet build。
# 仅在 Windows + .NET 8 SDK + Rust x86_64-pc-windows-msvc 上运行。
param(
    [ValidateSet("Debug", "Release")]
    [string]$Configuration = "Release",
    [switch]$SkipNative
)

$ErrorActionPreference = "Stop"

if ($env:OS -ne "Windows_NT") {
    throw "此脚本只能在 Windows 上执行（当前系统: $env:OS）。"
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path

if (-not $SkipNative) {
    & (Join-Path $PSScriptRoot "build_native.ps1")
    if ($LASTEXITCODE -ne 0) {
        throw "构建共享 Rust Core 失败（退出码 $LASTEXITCODE）。"
    }
}

if (-not (Get-Command dotnet -ErrorAction SilentlyContinue)) {
    throw "未找到 dotnet，请安装 .NET 8 SDK。"
}

$project = Join-Path $repoRoot "apps/windows/winui/Sujian.App/Sujian.App.csproj"
Push-Location $repoRoot
try {
    & dotnet build $project -c $Configuration -p:Platform=x64
    if ($LASTEXITCODE -ne 0) {
        throw "dotnet build 失败（退出码 $LASTEXITCODE）。"
    }
}
finally {
    Pop-Location
}
