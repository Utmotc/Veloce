param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?$')]
    [string]$Version = "0.9.1"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$ExtSrc = Join-Path $Root "extensions\browser"
$OutDir = Join-Path $Root "dist-release\store-packages"
$TmpRoot = Join-Path $Root "logs\ext-pack-tmp"

if (-not (Test-Path -LiteralPath $ExtSrc)) {
    throw "Missing browser extension source directory: $ExtSrc"
}

if (Test-Path -LiteralPath $TmpRoot) {
    Remove-Item -LiteralPath $TmpRoot -Recurse -Force
}
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
New-Item -ItemType Directory -Path $TmpRoot -Force | Out-Null

# 1. Edge / Chromium MV3 store package
$EdgeStage = Join-Path $TmpRoot "edge"
$EdgeZip = Join-Path $OutDir "veloce-connect-edge-v$Version.zip"
New-Item -ItemType Directory -Path $EdgeStage -Force | Out-Null
Copy-Item -Path (Join-Path $ExtSrc "*") -Destination $EdgeStage -Recurse -Force
if (Test-Path -LiteralPath $EdgeZip) { Remove-Item -LiteralPath $EdgeZip -Force }
Compress-Archive -Path (Join-Path $EdgeStage "*") -DestinationPath $EdgeZip -CompressionLevel Optimal -Force

# 2. Firefox AMO MV3 store package (transformed manifest with background.scripts + gecko id)
$FfStage = Join-Path $TmpRoot "firefox"
$FfZip = Join-Path $OutDir "veloce-connect-firefox-v$Version.zip"
New-Item -ItemType Directory -Path $FfStage -Force | Out-Null
Copy-Item -Path (Join-Path $ExtSrc "*") -Destination $FfStage -Recurse -Force

$ManifestPath = Join-Path $FfStage "manifest.json"
$Manifest = Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
$Manifest.background = [ordered]@{
    scripts = @("background.js")
    type    = "module"
}
$Manifest | Add-Member -NotePropertyName "browser_specific_settings" -NotePropertyValue ([ordered]@{
    gecko = [ordered]@{
        id                          = "veloce-connect@utmotc.github.io"
        strict_min_version          = "109.0"
        data_collection_permissions = [ordered]@{
            required = @("none")
        }
    }
}) -Force
$ManifestJson = $Manifest | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($ManifestPath, $ManifestJson, (New-Object System.Text.UTF8Encoding($false)))

if (Test-Path -LiteralPath $FfZip) { Remove-Item -LiteralPath $FfZip -Force }
Compress-Archive -Path (Join-Path $FfStage "*") -DestinationPath $FfZip -CompressionLevel Optimal -Force

Remove-Item -LiteralPath $TmpRoot -Recurse -Force

Write-Output "Edge store package ready: $EdgeZip"
Write-Output "Firefox store package ready: $FfZip"
