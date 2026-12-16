$ErrorActionPreference = "Stop"

$AppDir = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $AppDir "dist"
$Installer = Join-Path $DistDir "sujian-windows-qt-x64-setup.exe"
$DeployedExe = Join-Path $DistDir "release/sujian-windows-qt.exe"
if (-not (Test-Path -LiteralPath $DeployedExe -PathType Leaf)) {
    throw "Build and deploy Windows Qt before packaging: $DeployedExe"
}

$VersionMatch = Select-String -LiteralPath (Join-Path $AppDir "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"\s*$' | Select-Object -First 1
if (-not $VersionMatch) { throw "Windows Qt package version is missing from Cargo.toml" }
$AppVersion = $VersionMatch.Matches[0].Groups[1].Value

$Command = Get-Command ISCC.exe -CommandType Application -ErrorAction SilentlyContinue
$Compiler = if ($Command) {
    $Command.Source
} else {
    Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6/ISCC.exe"
}
if (-not (Test-Path -LiteralPath $Compiler -PathType Leaf)) {
    throw "Inno Setup 6 compiler not found. Install Inno Setup or add ISCC.exe to PATH."
}

$Recipe = Join-Path $AppDir "installer/sujian.iss"
& $Compiler "/Qp" "/DAppVersion=$AppVersion" $Recipe
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed: exit code $LASTEXITCODE" }
if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) {
    throw "Windows installer missing: $Installer"
}
Write-Host "Windows Qt installer: $Installer"
