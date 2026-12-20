$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $PSCommandPath
$logPath = Join-Path $scriptDir 'update-install.log'

function Write-UpdateLog {
    param([string]$Message)
    try {
        $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Message
        Add-Content -LiteralPath $logPath -Value $line -Encoding UTF8 -ErrorAction SilentlyContinue
    } catch { }
}

function Start-VeloceApp {
    param([string]$ExePath)
    if (-not $ExePath -or -not (Test-Path -LiteralPath $ExePath)) {
        Write-UpdateLog "Cannot launch Veloce, executable missing: $ExePath"
        return $false
    }
    try {
        Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path -Parent $ExePath) | Out-Null
        Write-UpdateLog "Launched Veloce: $ExePath"
        return $true
    } catch {
        Write-UpdateLog "Failed to launch Veloce: $($_.Exception.Message)"
        return $false
    }
}

$stage = $env:VELOCE_STAGE_DIR
$appDir = $env:VELOCE_APP_DIR
$exePath = $env:VELOCE_EXE_PATH
if (-not $exePath -and $appDir) { $exePath = Join-Path $appDir 'Veloce.exe' }
$targetVersion = [string]$env:VELOCE_TARGET_VERSION
Write-UpdateLog "Portable update start: stage=$stage appDir=$appDir targetVersion=$targetVersion pid=$env:VELOCE_PID"

$targetPid = 0
if ([int]::TryParse([string]$env:VELOCE_PID, [ref]$targetPid) -and $targetPid -gt 0) {
    $oldProcess = Get-Process -Id $targetPid -ErrorAction SilentlyContinue
    if ($null -ne $oldProcess) {
        $exited = $false
        try { $exited = $oldProcess.WaitForExit(15000) } catch { }
        if (-not $exited -or (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) {
            Write-UpdateLog "Old process still alive after 15s; forcing stop pid=$targetPid"
            try { Stop-Process -Id $targetPid -Force -ErrorAction Stop } catch { Write-UpdateLog "Force stop failed: $($_.Exception.Message)" }
            Start-Sleep -Milliseconds 800
        }
    }
    if (Get-Process -Id $targetPid -ErrorAction SilentlyContinue) {
        Write-UpdateLog 'Old process is still alive; aborting portable update and relaunching current version'
        Start-VeloceApp $exePath | Out-Null
        exit 1
    }
}

if (-not $stage -or -not (Test-Path -LiteralPath $stage) -or -not $appDir) {
    Write-UpdateLog "Portable update staging data is missing: stage=$stage appDir=$appDir"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

try {
    Get-ChildItem -LiteralPath $stage -Force | ForEach-Object {
        if ($_.Name -eq 'data' -or $_.Name -eq 'portable.flag') { return }
        $dest = Join-Path $appDir $_.Name
        if ($_.PSIsContainer) {
            if (Test-Path -LiteralPath $dest) { Remove-Item -LiteralPath $dest -Recurse -Force -ErrorAction Stop }
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Recurse -Force -ErrorAction Stop
        } else {
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Force -ErrorAction Stop
        }
    }
} catch {
    Write-UpdateLog "Portable file replacement failed: $($_.Exception.Message); relaunching current version"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

$actualVersion = ''
try { $actualVersion = [string](Get-Item -LiteralPath $exePath).VersionInfo.FileVersion } catch { }
$expectedCore = (($targetVersion -replace '^[vV]', '') -split '-')[0]
$versionOk = $true
if ($targetVersion) {
    try {
        $e = [version]$expectedCore
        $a = [version]$actualVersion
        $versionOk = ($e.Major -eq $a.Major -and $e.Minor -eq $a.Minor -and $e.Build -eq $a.Build)
    } catch {
        $versionOk = ($expectedCore -eq $actualVersion)
    }
}
if (-not $versionOk) {
    Write-UpdateLog "Portable version verification failed: expected=$targetVersion actual=$actualVersion; relaunching current executable"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

$launched = Start-VeloceApp $exePath
if (-not $launched) {
    Write-UpdateLog 'Portable update was copied but Veloce could not be relaunched; keeping staged files'
    exit 1
}

try { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue } catch { }
if ($env:VELOCE_ZIP_PATH) {
    try { Remove-Item -LiteralPath $env:VELOCE_ZIP_PATH -Force -ErrorAction SilentlyContinue } catch { }
}
Write-UpdateLog "Portable update completed successfully: version=$actualVersion"
exit 0