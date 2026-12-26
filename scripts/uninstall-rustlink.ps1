# Per-user RustLink uninstaller (removes binaries & shortcuts; preserves user Downloads!).
$ErrorActionPreference = "Stop"

$InstallDir = Join-Path $env:LOCALAPPDATA "RustLink"
$DesktopLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "RustLink.lnk"
$StartLink = Join-Path ([Environment]::GetFolderPath("Programs")) "RustLink.lnk"

Get-Process rustlink-windows -ErrorAction SilentlyContinue | Stop-Process -Force
foreach ($p in @($DesktopLink, $StartLink)) {
    if (Test-Path $p) { Remove-Item -Force $p }
}
if (Test-Path $InstallDir) { Remove-Item -Recurse -Force $InstallDir }

Write-Host "RustLink removed. Your Downloads\RustLink files were preserved."
