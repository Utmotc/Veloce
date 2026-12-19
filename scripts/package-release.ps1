param(
    [string]$Version = "0.1.0",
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

if (-not (Test-Path $DesktopExe)) {
    throw "Missing release binary: $DesktopExe"
}

if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item $DesktopExe (Join-Path $StageDir "Veloce.exe") -Force
if (Test-Path $CliExe) {
    Copy-Item $CliExe (Join-Path $StageDir "veloce-cli.exe") -Force
}

# Portable marker ensures config, SQLite DB, Vault, and logs stay beside Veloce.exe
Set-Content -Path (Join-Path $StageDir "portable.flag") -Value "portable=true" -Encoding UTF8

$ExtSrc = Join-Path $Root "extensions"
if (Test-Path $ExtSrc) {
    Copy-Item $ExtSrc (Join-Path $StageDir "extensions") -Recurse -Force
}

if (Test-Path $ZipPath) {
    Remove-Item -Force $ZipPath
}
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal

$Sums = @()
Get-ChildItem -Path $OutDir -File | Where-Object { $_.Extension -in @(".zip", ".exe") } | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLower()
    $Sums += "$hash  $($_.Name)"
}
Set-Content -Path $SumsPath -Value ($Sums -join "`n") -Encoding UTF8

Write-Output "Portable package ready: $ZipPath"
Write-Output "Checksums ready: $SumsPath"
