#Requires -Version 7.0
<#
.SYNOPSIS
    Runs the end-to-end flows of the built desktop application over WebView2 CDP.

.DESCRIPTION
    Starts `nexusd.exe` and `nexus-desktop.exe` from the release build with an isolated
    `NEXUS_DATA_DIR`, a temporary storage area and a temporary WebView2 profile. The WebView2
    remote debugging port is opened only through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` for the
    application process started by this script. The Node runner in `apps/desktop/e2e/app/`
    exercises the real UI, host and service: open the storage area, search, rename with undo,
    recycle bin, agent approval over `nexus-mcp` and a local AI chat against a mock HTTP server.

    The Windows folder dialog is not automated; the storage area is prepared on disk. Both
    processes and all temporary files (including a deleted file restored from the Windows
    Recycle Bin) are cleaned up before the script ends. This script is not part of `check.ps1`.

.PARAMETER AppDir
    Folder containing `nexus-desktop.exe`, `nexusd.exe` and `nexus-mcp.exe`. Defaults to
    `$env:NEXUS_E2E_APP_DIR` or `%LOCALAPPDATA%\NEXUS_dev\target\release` (the output of
    `scripts/build-installer.ps1`). The folder must be outside the repository.

.PARAMETER WorkDirectory
    Optional empty directory for the temporary data folder, storage area and WebView2 profile.
    Defaults to a new folder under the system temp directory. The directory is removed at the end.

.PARAMETER DebugPort
    Optional loopback port for WebView2 remote debugging. Defaults to a free port.

.EXAMPLE
    pwsh -NoProfile -File scripts/e2e-app.ps1
#>
[CmdletBinding()]
param(
    [string]$AppDir,
    [string]$WorkDirectory,
    [int]$DebugPort = 0
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$nodeScript = Join-Path $root 'apps\desktop\e2e\app\real-app.mjs'

function Resolve-FullPath([string]$PathValue) {
    return [System.IO.Path]::GetFullPath($PathValue).TrimEnd('\', '/')
}

function Test-IsUnder([string]$Child, [string]$Parent) {
    $childFull = Resolve-FullPath $Child
    $parentFull = Resolve-FullPath $Parent
    return $childFull.Equals($parentFull, [System.StringComparison]::OrdinalIgnoreCase) -or
        $childFull.StartsWith($parentFull + '\', [System.StringComparison]::OrdinalIgnoreCase)
}

function Get-DescendantProcessIds([int]$RootId) {
    $snapshot = @(Get-CimInstance Win32_Process)
    $ids = [System.Collections.Generic.List[int]]::new()
    $queue = [System.Collections.Generic.Queue[int]]::new()
    $queue.Enqueue($RootId)
    while ($queue.Count -gt 0) {
        $parent = $queue.Dequeue()
        foreach ($child in $snapshot) {
            if ([int]$child.ParentProcessId -eq $parent) {
                $childId = [int]$child.ProcessId
                $ids.Add($childId)
                $queue.Enqueue($childId)
            }
        }
    }
    return $ids
}

function Stop-ProcessTree([int]$RootId) {
    for ($round = 0; $round -lt 4; $round++) {
        $rootAlive = $null -ne (Get-Process -Id $RootId -ErrorAction SilentlyContinue)
        $descendants = @(Get-DescendantProcessIds $RootId)
        if (-not $rootAlive -and $descendants.Count -eq 0) {
            return
        }
        foreach ($processId in $descendants) {
            Stop-Process -Id $processId -Force -ErrorAction SilentlyContinue
        }
        if ($rootAlive) {
            Stop-Process -Id $RootId -Force -ErrorAction SilentlyContinue
        }
        Start-Sleep -Milliseconds 300
    }
    $remaining = @()
    if ($null -ne (Get-Process -Id $RootId -ErrorAction SilentlyContinue)) {
        $remaining += $RootId
    }
    $remaining += @(Get-DescendantProcessIds $RootId)
    if ($remaining.Count -gt 0) {
        throw ("Test processes are still running: {0}" -f ($remaining -join ', '))
    }
}

function Clear-RecycleBinItems([string]$AreaPath) {
    $shell = New-Object -ComObject Shell.Application
    $bin = $shell.Namespace(10)
    if ($null -eq $bin) {
        return
    }
    $areaFull = Resolve-FullPath $AreaPath
    # Not named $matches: that is the automatic variable written by -match below.
    $ownItems = @()
    foreach ($item in $bin.Items()) {
        try {
            $from = [string]$item.ExtendedProperty('System.Recycle.DeletedFrom')
            if ($from.Length -gt 0 -and
                (Resolve-FullPath $from).Equals($areaFull, [System.StringComparison]::OrdinalIgnoreCase)) {
                $ownItems += $item
            }
        }
        catch {
            # Entries without recycle metadata are not ours.
        }
    }
    foreach ($item in $ownItems) {
        $restored = $false
        try {
            $verb = @($item.Verbs()) |
                Where-Object { (($_.Name -replace '&', '') -match '^(Restore|Wiederherstellen)$') } |
                Select-Object -First 1
            if ($null -ne $verb) {
                $verb.DoIt()
                Start-Sleep -Milliseconds 500
                $restored = -not (Test-Path -LiteralPath ([string]$item.Path))
            }
        }
        catch {
            $restored = $false
        }
        if (-not $restored) {
            # Fallback: remove only the data and metadata pair of this test file.
            try {
                $recycledPath = [string]$item.Path
                $parent = Split-Path -Parent $recycledPath
                $leaf = Split-Path -Leaf $recycledPath
                if ($leaf -match '^\$R(.+)$') {
                    $metadataPath = Join-Path $parent ('$I' + $Matches[1])
                    Remove-Item -LiteralPath $recycledPath -Force -ErrorAction SilentlyContinue
                    Remove-Item -LiteralPath $metadataPath -Force -ErrorAction SilentlyContinue
                }
            }
            catch {
                # The final work directory check reports leftovers.
            }
        }
    }
}

if ([string]::IsNullOrWhiteSpace($AppDir)) {
    if (-not [string]::IsNullOrWhiteSpace($env:NEXUS_E2E_APP_DIR)) {
        $AppDir = $env:NEXUS_E2E_APP_DIR
    }
    elseif (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        $AppDir = Join-Path $env:LOCALAPPDATA 'NEXUS_dev\target\release'
    }
    else {
        throw 'Pass -AppDir or set NEXUS_E2E_APP_DIR to the folder with the built programs.'
    }
}
$AppDir = Resolve-FullPath $AppDir
if (Test-IsUnder $AppDir $root) {
    throw ("AppDir must be outside the repository: {0}" -f $AppDir)
}
foreach ($name in @('nexus-desktop.exe', 'nexusd.exe', 'nexus-mcp.exe')) {
    $binary = Join-Path $AppDir $name
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
        throw ("{0} is missing in {1}. Run scripts/build-installer.ps1 first." -f $name, $AppDir)
    }
}

$node = Get-Command -Name 'node' -ErrorAction SilentlyContinue
if ($null -eq $node) {
    throw 'node was not found on PATH.'
}
if (-not (Test-Path -LiteralPath $nodeScript -PathType Leaf)) {
    throw ("The Node runner is missing: {0}" -f $nodeScript)
}
$pwshPath = (Get-Process -Id $PID).Path

if ([string]::IsNullOrWhiteSpace($WorkDirectory)) {
    $WorkDirectory = Join-Path ([System.IO.Path]::GetTempPath()) ('nexus-e2e-' + [guid]::NewGuid().ToString('N'))
}
$workFull = Resolve-FullPath $WorkDirectory
if (Test-IsUnder $workFull $root) {
    throw ("WorkDirectory must be outside the repository: {0}" -f $workFull)
}
if (Test-Path -LiteralPath $workFull) {
    $existing = @(Get-ChildItem -LiteralPath $workFull -Force -ErrorAction SilentlyContinue)
    if ($existing.Count -gt 0) {
        throw ("WorkDirectory must be empty or not exist yet: {0}" -f $workFull)
    }
}
else {
    New-Item -ItemType Directory -Path $workFull -Force | Out-Null
}

if ($DebugPort -eq 0) {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $DebugPort = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    $listener.Stop()
}

$dataDir = Join-Path $workFull 'data'
$areaDir = Join-Path $workFull 'area'
$webviewDir = Join-Path $workFull 'webview'
New-Item -ItemType Directory -Path $dataDir, $areaDir, $webviewDir -Force | Out-Null

Set-Content -LiteralPath (Join-Path $areaDir 'notes.txt') -Value 'hello from the NEXUS end-to-end test' -NoNewline -Encoding utf8
Set-Content -LiteralPath (Join-Path $areaDir 'rename-me.txt') -Value 'rename target' -NoNewline -Encoding utf8
Set-Content -LiteralPath (Join-Path $areaDir 'trash-me.txt') -Value 'delete to recycle bin' -NoNewline -Encoding utf8

$previousDataDir = $env:NEXUS_DATA_DIR
$previousBrowserArguments = $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
$previousUserDataFolder = $env:WEBVIEW2_USER_DATA_FOLDER
$daemon = $null
$app = $null
$failed = $false

try {
    $existingPipes = @()
    $existingPipes = @(Get-ChildItem -LiteralPath '\\.\pipe\' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -like 'nexus-v1-*' } |
        Select-Object -ExpandProperty Name)

    $env:NEXUS_DATA_DIR = $dataDir
    $env:WEBVIEW2_USER_DATA_FOLDER = $webviewDir
    $daemonErrorLog = Join-Path $workFull 'nexusd.err.log'
    $daemonOutputLog = Join-Path $workFull 'nexusd.out.log'
    $daemon = Start-Process -FilePath (Join-Path $AppDir 'nexusd.exe') `
        -ArgumentList @('--idle-seconds', '300') `
        -RedirectStandardError $daemonErrorLog `
        -RedirectStandardOutput $daemonOutputLog `
        -WindowStyle Hidden `
        -PassThru

    $deadline = (Get-Date).AddSeconds(30)
    $pipeReady = $false
    while ((Get-Date) -lt $deadline) {
        if ($daemon.HasExited) {
            $detail = if (Test-Path -LiteralPath $daemonErrorLog) { (Get-Content -LiteralPath $daemonErrorLog -Raw) } else { '' }
            throw ("nexusd.exe exited during startup (exit code {0}): {1}" -f $daemon.ExitCode, $detail)
        }
        $currentPipes = @(Get-ChildItem -LiteralPath '\\.\pipe\' -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like 'nexus-v1-*' } |
            Select-Object -ExpandProperty Name)
        $newPipes = @($currentPipes | Where-Object { $existingPipes -notcontains $_ })
        if ($newPipes.Count -gt 0) {
            $pipeReady = $true
            break
        }
        Start-Sleep -Milliseconds 150
    }
    if (-not $pipeReady) {
        throw 'nexusd.exe did not create its named pipe in time.'
    }

    # The remote debugging port is opened only for this process through the environment variable.
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$DebugPort"
    $app = Start-Process -FilePath (Join-Path $AppDir 'nexus-desktop.exe') -PassThru

    $deadline = (Get-Date).AddSeconds(60)
    $cdpReady = $false
    while ((Get-Date) -lt $deadline) {
        if ($app.HasExited) {
            throw ("nexus-desktop.exe exited during startup (exit code {0})." -f $app.ExitCode)
        }
        try {
            $version = Invoke-RestMethod -Uri ("http://127.0.0.1:{0}/json/version" -f $DebugPort) -TimeoutSec 2
            if ($null -ne $version.webSocketDebuggerUrl) {
                $cdpReady = $true
                break
            }
        }
        catch {
            # The WebView2 debugging endpoint is not up yet.
        }
        Start-Sleep -Milliseconds 250
    }
    if (-not $cdpReady) {
        throw ("The WebView2 debugging endpoint on port {0} did not open in time." -f $DebugPort)
    }

    Write-Host ("[e2e] app dir: {0}" -f $AppDir)
    Write-Host ("[e2e] work dir: {0}" -f $workFull)
    Write-Host ("[e2e] debug port: {0} (environment of the test process only)" -f $DebugPort)

    & $node.Source $nodeScript `
        --cdp ("http://127.0.0.1:{0}" -f $DebugPort) `
        --area $areaDir `
        --data-dir $dataDir `
        --mcp (Join-Path $AppDir 'nexus-mcp.exe') `
        --pwsh $pwshPath
    if ($LASTEXITCODE -ne 0) {
        throw ("The end-to-end flows failed with exit code {0}." -f $LASTEXITCODE)
    }
}
catch {
    $failed = $true
    Write-Host ("[e2e] error: {0}" -f $_.Exception.Message)
}
finally {
    if ($null -ne $app) {
        try {
            Stop-ProcessTree $app.Id
        }
        catch {
            $failed = $true
            Write-Host ("[e2e] cleanup error (app): {0}" -f $_.Exception.Message)
        }
    }
    if ($null -ne $daemon) {
        try {
            Stop-ProcessTree $daemon.Id
        }
        catch {
            $failed = $true
            Write-Host ("[e2e] cleanup error (daemon): {0}" -f $_.Exception.Message)
        }
    }

    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $previousBrowserArguments
    $env:WEBVIEW2_USER_DATA_FOLDER = $previousUserDataFolder
    $env:NEXUS_DATA_DIR = $previousDataDir

    try {
        Clear-RecycleBinItems $areaDir
    }
    catch {
        $failed = $true
        Write-Host ("[e2e] cleanup error (recycle bin): {0}" -f $_.Exception.Message)
    }

    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        if (-not (Test-Path -LiteralPath $workFull)) {
            break
        }
        Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $workFull) {
            Start-Sleep -Milliseconds 250
        }
    }
    if (Test-Path -LiteralPath $workFull) {
        $failed = $true
        Write-Host ("[e2e] cleanup error: work directory was not removed: {0}" -f $workFull)
    }

    $listening = @(Get-NetTCPConnection -LocalPort $DebugPort -State Listen -ErrorAction SilentlyContinue)
    if ($listening.Count -gt 0) {
        $failed = $true
        Write-Host ("[e2e] cleanup error: port {0} is still listening." -f $DebugPort)
    }

    if (-not $failed) {
        Write-Host '[e2e] cleanup verified: no test processes, no work directory, debug port closed'
    }
}

if ($failed) {
    exit 1
}
Write-Host '[e2e] passed' -ForegroundColor Green
