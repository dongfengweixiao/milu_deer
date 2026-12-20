<#
.SYNOPSIS
  Registers or unregisters the Milu Deer Sparse Package (.msix) locally for development
  using Add-AppxPackage -ExternalLocation (requires Windows Developer Mode or a trusted cert).

.EXAMPLE
  # Register local dev build:
  .\register-dev-sparse-package.ps1 -ExternalLocation "C:\path\to\app_dir" -MsixPath "C:\path\to\milu_deer_sparse.msix"

  # Unregister:
  .\register-dev-sparse-package.ps1 -Unregister
#>
[CmdletBinding()]
param(
    [string]$ExternalLocation = "",
    [string]$MsixPath = "",
    [switch]$Unregister
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$PackageName = "io.github.dongfengweixiao.MiluDeer"

if ($Unregister) {
    $existing = Get-AppxPackage -Name $PackageName -ErrorAction SilentlyContinue
    if ($existing) {
        Write-Host "Removing Sparse Package $($existing.PackageFullName)..." -ForegroundColor Cyan
        Remove-AppxPackage -Package $existing.PackageFullName
        Write-Host "Unregistered successfully." -ForegroundColor Green
    } else {
        Write-Host "Package '$PackageName' is not currently registered." -ForegroundColor Yellow
    }
    exit 0
}

if ([string]::IsNullOrWhiteSpace($ExternalLocation) -or [string]::IsNullOrWhiteSpace($MsixPath)) {
    throw "请提供 -ExternalLocation <程序所在目录> 与 -MsixPath <milu_deer_sparse.msix 路径>。"
}

$ResolvedExt = (Resolve-Path $ExternalLocation).Path
$ResolvedMsix = (Resolve-Path $MsixPath).Path

Write-Host "Registering Sparse Package '$ResolvedMsix' with ExternalLocation '$ResolvedExt'..." -ForegroundColor Cyan
Add-AppxPackage -Path $ResolvedMsix -ExternalLocation $ResolvedExt
Write-Host "Registered successfully! Restart Explorer or reopen a folder window to inspect the context menu & Status column." -ForegroundColor Green
