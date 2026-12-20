<#
.SYNOPSIS
  Builds (and optionally signs) the Milu Deer Windows Sparse Package (.msix) and
  stages milu_deer_shell_ext.dll alongside icons for Tier 2 Explorer integration.

.DESCRIPTION
  This script is intended for local developer testing or CI release pipelines (e.g.
  SignPath Foundation). It is NOT invoked automatically by `cargo test` or `nsh test`.

.PARAMETER Publisher
  Subject Distinguished Name matching your code-signing certificate
  (e.g. "CN=MiluDeerDev" for local self-signed dev cert, or your SignPath/Store DN).

.PARAMETER OutputDir
  Directory where the staged external content (milu_deer_shell_ext.dll + icons/)
  and milu_deer_sparse.msix will be written.

.PARAMETER PfxPath
  Optional path to a .pfx code-signing certificate for signtool.exe.

.PARAMETER PfxPassword
  Optional password for the .pfx file.
#>
[CmdletBinding()]
param(
    [string]$Publisher = "CN=MiluDeerDev",
    [string]$OutputDir = "",
    [string]$PfxPath = "",
    [string]$PfxPassword = "",
    [switch]$SkipCargoBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = Join-Path $RepoRoot "target\windows-explorer-stage"
}

function Find-WindowsSdkTool([string]$ToolName) {
    $cmd = Get-Command $ToolName -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kitsRoot = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    if (Test-Path $kitsRoot) {
        $found = Get-ChildItem -Path $kitsRoot -Filter $ToolName -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "\\x64\\" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    throw "未找到 Windows SDK 工具 '$ToolName'。请安装 Windows 10/11 SDK 并确保 '$ToolName' 在 PATH 中。"
}

if (-not $SkipCargoBuild) {
    Write-Host "[1/4] Building milu_deer_shell_ext.dll (release)..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    try {
        cargo build --release -p milu-deer-shell-ext
    } finally {
        Pop-Location
    }
}

$DllPath = Join-Path $RepoRoot "target\release\milu_deer_shell_ext.dll"
if (-not (Test-Path $DllPath)) {
    throw "未找到编译产物: $DllPath"
}

Write-Host "[2/4] Staging Sparse Package manifest & assets into $OutputDir..." -ForegroundColor Cyan
$PkgWorkDir = Join-Path $OutputDir "sparse_pkg_work"
$AssetsDir = Join-Path $PkgWorkDir "Assets"
$IconsDir = Join-Path $OutputDir "icons"
New-Item -ItemType Directory -Force -Path $PkgWorkDir, $AssetsDir, $IconsDir | Out-Null

# Copy manifest with configured Publisher
$ManifestSrc = Join-Path $RepoRoot "integrations\windows\sparse_package\AppxManifest.xml"
$ManifestDst = Join-Path $PkgWorkDir "AppxManifest.xml"
$ManifestXml = Get-Content -Raw -Encoding UTF8 $ManifestSrc
$ManifestXml = $ManifestXml -replace 'Publisher="[^"]*"', "Publisher=`"$Publisher`""
Set-Content -Path $ManifestDst -Value $ManifestXml -Encoding UTF8

# Copy PNG logos from repository assets
$AppPng = Join-Path $RepoRoot "assets\milu_deer_icon.png"
if (Test-Path $AppPng) {
    Copy-Item $AppPng (Join-Path $AssetsDir "StoreLogo.png") -Force
    Copy-Item $AppPng (Join-Path $AssetsDir "Square150x150Logo.png") -Force
    Copy-Item $AppPng (Join-Path $AssetsDir "Square44x44Logo.png") -Force
}

# Copy COM Shell Extension DLL
Copy-Item $DllPath (Join-Path $OutputDir "milu_deer_shell_ext.dll") -Force

# Copy pre-generated .ico files if present
$PrebuiltIcons = Join-Path $RepoRoot "integrations\windows\sparse_package\icons"
if (Test-Path $PrebuiltIcons) {
    Copy-Item (Join-Path $PrebuiltIcons "*.ico") $IconsDir -Force -ErrorAction SilentlyContinue
}

Write-Host "[3/4] Packing milu_deer_sparse.msix via MakeAppx.exe..." -ForegroundColor Cyan
$MakeAppx = Find-WindowsSdkTool "makeappx.exe"
$MsixOut = Join-Path $OutputDir "milu_deer_sparse.msix"
& $MakeAppx pack /d $PkgWorkDir /p $MsixOut /nv /o
if ($LASTEXITCODE -ne 0) {
    throw "makeappx.exe 打包失败 (exit code $LASTEXITCODE)"
}

if (-not [string]::IsNullOrWhiteSpace($PfxPath)) {
    Write-Host "[4/4] Signing milu_deer_sparse.msix via SignTool.exe..." -ForegroundColor Cyan
    $SignTool = Find-WindowsSdkTool "signtool.exe"
    $signArgs = @("sign", "/fd", "SHA256", "/f", $PfxPath)
    if (-not [string]::IsNullOrWhiteSpace($PfxPassword)) {
        $signArgs += @("/p", $PfxPassword)
    }
    $signArgs += $MsixOut
    & $SignTool @signArgs
    if ($LASTEXITCODE -ne 0) {
        throw "signtool.exe 签名失败 (exit code $LASTEXITCODE)"
    }
} else {
    Write-Host "[4/4] Skipped signing (pass -PfxPath to sign locally, or submit to SignPath Foundation in CI)." -ForegroundColor Yellow
}

Write-Host "Done! Sparse Package ready at: $MsixOut" -ForegroundColor Green
