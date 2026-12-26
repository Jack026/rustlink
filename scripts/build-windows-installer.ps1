# Builds a self-extracting per-user Windows installer executable using built-in Windows IExpress.
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist"
$Stage = Join-Path $Root "target\installer-stage"
$OutExe = Join-Path $Dist "rustlink-windows-installer.exe"

foreach ($req in @("rustlink-windows.exe", "rustlink-cli.exe")) {
    if (-not (Test-Path (Join-Path $Dist $req))) {
        throw "Missing required release binary: dist\$req"
    }
}

$Stage = Join-Path $Stage ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item (Join-Path $Dist "rustlink-windows.exe") $Stage -Force
Copy-Item (Join-Path $Dist "rustlink-cli.exe") $Stage -Force
Copy-Item (Join-Path $PSScriptRoot "install-rustlink.ps1") $Stage -Force
Copy-Item (Join-Path $PSScriptRoot "uninstall-rustlink.ps1") $Stage -Force

$SedPath = Join-Path $Stage "rustlink.sed"
$Sed = @"
[Version]
Class=IEXPRESS
SEDVersion=3
[Options]
PackagePurpose=InstallApp
ShowInstallProgramWindow=1
HideExtractAnimation=0
UseLongFileName=1
InsideCompressed=0
CAB_FixedSize=0
CAB_ResvCodeSigning=0
RebootMode=N
InstallPrompt=Install RustLink (per-user, no administrator rights required) to %LOCALAPPDATA%\RustLink?
DisplayLicense=
FinishMessage=RustLink installation complete.
TargetName=$OutExe
FriendlyName=RustLink Installer
AppLaunched=powershell.exe -NoProfile -ExecutionPolicy Bypass -File install-rustlink.ps1
PostInstallCmd=<None>
AdminQuietInstCmd=
UserQuietInstCmd=
SourceFiles=SourceFiles
[Strings]
FILE0="rustlink-windows.exe"
FILE1="rustlink-cli.exe"
FILE2="install-rustlink.ps1"
FILE3="uninstall-rustlink.ps1"
[SourceFiles]
SourceFiles0=$Stage
[SourceFiles0]
%FILE0%=
%FILE1%=
%FILE2%=
%FILE3%=
"@

Set-Content -Path $SedPath -Value $Sed -Encoding ASCII
$Proc = Start-Process -WindowStyle Hidden -FilePath "iexpress.exe" -ArgumentList "/N", "/Q", $SedPath -Wait -PassThru
if ($Proc.ExitCode -ne 0 -or -not (Test-Path $OutExe)) {
    throw "IExpress failed (exit code $($Proc.ExitCode))"
}
Write-Host "==> Built installer: $OutExe"
