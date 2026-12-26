# Build a signed debug APK for RustLink using Android SDK build-tools directly (no Gradle download overhead).
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:USERPROFILE\AppData\Local\Android\Sdk" }
$BuildTools = Join-Path $Sdk "build-tools\36.0.0"
$AndroidJar = Join-Path $Sdk "platforms\android-34\android.jar"
$Keystore = Join-Path $env:USERPROFILE ".android\debug.keystore"
$Proj = Join-Path $Root "apps\android\apk-project"
$Work = Join-Path $Proj "build"
$Dist = Join-Path $Root "dist"

$Aapt2 = Join-Path $BuildTools "aapt2.exe"
$D8 = Join-Path $BuildTools "d8.bat"
$ZipAlign = Join-Path $BuildTools "zipalign.exe"
$ApkSigner = Join-Path $BuildTools "apksigner.bat"
if (!$env:JAVA_HOME) {
    $jdk = Get-ChildItem "$env:ProgramFiles\Java" -Directory -Filter "jdk-*" -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
    if ($jdk) { $env:JAVA_HOME = $jdk.FullName }
}
$Javac = if ($env:JAVA_HOME) { Join-Path $env:JAVA_HOME "bin\javac.exe" } else { "javac" }

New-Item -ItemType Directory -Force -Path $Dist | Out-Null
$Work = Join-Path $Work ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force -Path "$Work\res-compiled", "$Work\gen", "$Work\classes", "$Work\dex" | Out-Null

Write-Host "==> 1. Compiling Android resources with aapt2"
& $Aapt2 compile --dir "$Proj\res" -o "$Work\res-compiled\res.zip"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 2. Linking APK resources & generating R.java"
& $Aapt2 link `
    -I $AndroidJar `
    --manifest "$Proj\AndroidManifest.xml" `
    --java "$Work\gen" `
    -o "$Work\rustlink-unsigned.apk" `
    "$Work\res-compiled\res.zip"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 3. Compiling Java sources (API 29+ compatible)"
$JavaSources = Get-ChildItem -Path "$Proj\src", "$Work\gen" -Recurse -Filter "*.java" | ForEach-Object { $_.FullName }
& $Javac -encoding UTF-8 --release 11 -classpath $AndroidJar -d "$Work\classes" $JavaSources
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 4. Dexing bytecode with d8"
$ClassFiles = Get-ChildItem -Path "$Work\classes" -Recurse -Filter "*.class" | ForEach-Object { $_.FullName }
& $D8 --min-api 29 --lib $AndroidJar --output "$Work\dex" $ClassFiles
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 5. Packaging classes.dex into APK"
Copy-Item "$Work\rustlink-unsigned.apk" "$Work\rustlink-unaligned.zip" -Force
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$Work\rustlink-unaligned.zip", [System.IO.Compression.ZipArchiveMode]::Update)
[System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, "$Work\dex\classes.dex", "classes.dex", [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
$zip.Dispose()
Move-Item "$Work\rustlink-unaligned.zip" "$Work\rustlink-unaligned.apk" -Force

Write-Host "==> 6. Aligning APK with zipalign"
& $ZipAlign -f 4 "$Work\rustlink-unaligned.apk" "$Work\rustlink-aligned.apk"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 7. Signing APK with debug keystore"
if (-not (Test-Path $Keystore)) {
    throw "Debug keystore not found at $Keystore"
}
$OutApk = Join-Path $Dist "rustlink-android.apk"
& $ApkSigner sign `
    --ks $Keystore `
    --ks-key-alias androiddebugkey `
    --ks-pass pass:android `
    --key-pass pass:android `
    --out $OutApk `
    "$Work\rustlink-aligned.apk"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> 8. Verifying APK signature"
& $ApkSigner verify --print-certs $OutApk
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "==> Built signed APK: $OutApk"
