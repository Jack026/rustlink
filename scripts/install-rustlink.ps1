# Per-user RustLink installer (zero administrator privileges required).
$ErrorActionPreference = "Stop"

$SourceDir = $PSScriptRoot
$InstallDir = Join-Path $env:LOCALAPPDATA "RustLink"

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item (Join-Path $SourceDir "rustlink-windows.exe") (Join-Path $InstallDir "rustlink-windows.exe") -Force
Copy-Item (Join-Path $SourceDir "rustlink-cli.exe") (Join-Path $InstallDir "rustlink-cli.exe") -Force
if (Test-Path (Join-Path $SourceDir "uninstall-rustlink.ps1")) {
    Copy-Item (Join-Path $SourceDir "uninstall-rustlink.ps1") (Join-Path $InstallDir "uninstall-rustlink.ps1") -Force
}

$Wsh = New-Object -ComObject WScript.Shell
$Desktop = [Environment]::GetFolderPath("Desktop")
$StartMenu = [Environment]::GetFolderPath("Programs")

foreach ($LinkPath in @(
    (Join-Path $Desktop "RustLink.lnk"),
    (Join-Path $StartMenu "RustLink.lnk")
)) {
    $Lnk = $Wsh.CreateShortcut($LinkPath)
    $Lnk.TargetPath = Join-Path $InstallDir "rustlink-windows.exe"
    $Lnk.WorkingDirectory = $InstallDir
    $Lnk.Description = "RustLink — Ultra-Fast Offline Cross-Platform Sharing"
    $Lnk.Save()
}

Write-Host "RustLink installed cleanly to $InstallDir (no admin rights used)."
Write-Host "Launching RustLink..."
Start-Process (Join-Path $InstallDir "rustlink-windows.exe")
