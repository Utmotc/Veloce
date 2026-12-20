param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?$')]
    [string]$Version = "0.10.3",
    [string]$TargetDir = "$env:LOCALAPPDATA\veloce-target\release"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $Root "dist-release"
$StageDir = Join-Path $OutDir "Veloce-$Version-win64-portable"
$ZipPath = Join-Path $OutDir "Veloce-$Version-win64-portable.zip"
$SumsPath = Join-Path $OutDir "SHA256SUMS.txt"

$DesktopExe = Join-Path $TargetDir "veloce-desktop.exe"
$CliExe = Join-Path $TargetDir "veloce-cli.exe"

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
# dist-release is build output: drop previous top-level artifacts so SHA256SUMS.txt,
# latest.json and the release upload only describe this version.
Get-ChildItem -LiteralPath $OutDir -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^Veloce[-_].*\.(exe|zip|minisig)$' } |
    Remove-Item -Force

if (-not (Test-Path $DesktopExe)) {
    throw "Missing release binary: $DesktopExe"
}

if (!(Test-Path -LiteralPath $CliExe)) { throw "Missing release binary: $CliExe" }
# A previously launched portable build may already contain user data.
if (Test-Path -LiteralPath $StageDir) {
    $StageDir = Join-Path $OutDir ("Veloce-$Version-win64-portable-" + (Get-Date -Format "yyyyMMdd-HHmmss"))
}
New-Item -ItemType Directory -Path $StageDir | Out-Null

Copy-Item $DesktopExe (Join-Path $StageDir "Veloce.exe") -Force
Copy-Item $CliExe (Join-Path $StageDir "veloce-cli.exe") -Force

# Portable marker ensures config, SQLite DB, Vault, and logs stay beside Veloce.exe
Set-Content -Path (Join-Path $StageDir "portable.flag") -Value "portable=true" -Encoding UTF8

$ExtSrc = Join-Path $Root "extensions"
if (Test-Path $ExtSrc) {
    Copy-Item $ExtSrc (Join-Path $StageDir "extensions") -Recurse -Force
}

Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal -Force
$NsisDir = Join-Path $TargetDir "bundle/nsis"
if (Test-Path -LiteralPath $NsisDir) {
    Get-ChildItem -LiteralPath $NsisDir -File -Filter "*_${Version}_*-setup.exe" | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $OutDir -Force
    }
}

$Sums = @()
Get-ChildItem -Path $OutDir -File | Where-Object { $_.Extension -in @(".zip", ".exe") } | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLower()
    $Sums += "$hash  $($_.Name)"
}
Set-Content -Path $SumsPath -Value ($Sums -join "`n") -Encoding UTF8

& python (Join-Path $Root "scripts\generate-latest-json.py") --version $Version --dist-dir $OutDir
if ($LASTEXITCODE -ne 0) {
    throw "Failed to generate latest.json"
}

Write-Output "Portable package ready: $ZipPath"
Write-Output "Checksums ready: $SumsPath"
