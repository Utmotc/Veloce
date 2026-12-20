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

function Stop-VeloceAt {
    param([string]$ExePath)
    if (-not $ExePath) { return }
    $killed = 0
    try {
        Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
            Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $ExePath) } |
            ForEach-Object {
                try {
                    Stop-Process -Id $_.ProcessId -Force -ErrorAction Stop
                    $killed += 1
                    Write-UpdateLog "Stopped conflicting Veloce process pid=$($_.ProcessId)"
                } catch {
                    Write-UpdateLog "Failed to stop conflicting process pid=$($_.ProcessId): $($_.Exception.Message)"
                }
            }
    } catch {
        Write-UpdateLog "Process scan failed: $($_.Exception.Message)"
    }
    if ($killed -gt 0) { Start-Sleep -Milliseconds 1200 }
}

function Test-VersionMatch {
    param([string]$Expected, [string]$Actual)
    $expectedCore = (($Expected -replace '^[vV]', '') -split '-')[0]
    try {
        $e = [version]$expectedCore
        $a = [version]$Actual
        return ($e.Major -eq $a.Major -and $e.Minor -eq $a.Minor -and $e.Build -eq $a.Build)
    } catch {
        return ($expectedCore -eq $Actual)
    }
}

$installer = $env:VELOCE_INSTALLER
$appDir = $env:VELOCE_APP_DIR
$exePath = $env:VELOCE_EXE_PATH
if (-not $exePath -and $appDir) { $exePath = Join-Path $appDir 'veloce-desktop.exe' }
$targetVersion = [string]$env:VELOCE_TARGET_VERSION
Write-UpdateLog "NSIS update start: installer=$installer appDir=$appDir targetVersion=$targetVersion pid=$env:VELOCE_PID"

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
        Write-UpdateLog 'Old process is still alive; aborting update and relaunching current version'
        Start-VeloceApp $exePath | Out-Null
        exit 1
    }
}

if (-not $installer -or -not (Test-Path -LiteralPath $installer)) {
    Write-UpdateLog "Update installer is missing: $installer; relaunching current version"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}
if (-not $appDir) {
    Write-UpdateLog 'Install directory is unknown; aborting update'
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

# The old process has exited, but a user may have just clicked the shortcut again.
# Make sure no other instance from the install path still maps the executable before
# handing it to the installer.
Stop-VeloceAt $exePath

# Do NOT use Start-Process -Wait here: in Windows PowerShell it also waits for the
# relaunched Veloce process tree, leaving this script alive forever. Use a .NET
# Process handle so we wait only for the installer and can inspect its exit code.
$argLine = "/S /UPDATE /D=$appDir"
$installerExit = -1

# Retry once: if the user manually opened the old executable while the installer was
# running, NSIS can abort because the file is in use. Kill that conflicting process and
# retry so the update still lands instead of silently staying on the old version.
for ($attempt = 1; $attempt -le 2; $attempt++) {
    Write-UpdateLog "Launching NSIS installer (attempt $attempt): $argLine"
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $installer
        $psi.Arguments = $argLine
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
        $psi.WorkingDirectory = Split-Path -Parent $installer
        $installerProcess = [System.Diagnostics.Process]::Start($psi)
        if (-not $installerProcess.WaitForExit(180000)) {
            Write-UpdateLog 'Installer did not finish within 180s; terminating it'
            try { $installerProcess.Kill() } catch { }
            $installerExit = -2
        } else {
            $installerExit = $installerProcess.ExitCode
            Write-UpdateLog "Installer exited with code $installerExit"
        }
    } catch {
        Write-UpdateLog "Failed to launch installer: $($_.Exception.Message)"
        $installerExit = -3
    }
    if ($installerExit -eq 0) { break }
    if ($attempt -eq 1) {
        Write-UpdateLog 'Installer failed; clearing conflicting Veloce processes and retrying once'
        Stop-VeloceAt $exePath
        Start-Sleep -Milliseconds 1000
    }
}

if ($installerExit -ne 0) {
    Write-UpdateLog "Update installer failed (exitCode=$installerExit); keeping package and relaunching existing app"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

Start-Sleep -Milliseconds 400
if (-not (Test-Path -LiteralPath $exePath)) {
    Write-UpdateLog "Installed executable is missing after update: $exePath"
    exit 1
}

$actualVersion = ''
try { $actualVersion = [string](Get-Item -LiteralPath $exePath).VersionInfo.FileVersion } catch {
    Write-UpdateLog "Failed to read installed version: $($_.Exception.Message)"
}
Write-UpdateLog "Installed executable version: $actualVersion"
if ($targetVersion -and -not (Test-VersionMatch -Expected $targetVersion -Actual $actualVersion)) {
    Write-UpdateLog "Version verification failed: expected=$targetVersion actual=$actualVersion; relaunching current executable"
    Start-VeloceApp $exePath | Out-Null
    exit 1
}

$launched = Start-VeloceApp $exePath
if (-not $launched) {
    Write-UpdateLog 'Update was installed but Veloce could not be relaunched; keeping installer for inspection'
    exit 1
}

try { Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue } catch { }
try {
    Get-ChildItem -LiteralPath $scriptDir -Filter 'Veloce-*-update.exe' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -ne $installer } |
        Remove-Item -Force -ErrorAction SilentlyContinue
} catch { }
Write-UpdateLog "Update completed successfully: version=$actualVersion"
exit 0
