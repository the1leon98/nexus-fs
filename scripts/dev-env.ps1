<#
.SYNOPSIS
Prepares a PowerShell session for NEXUS FS development.

.DESCRIPTION
Dot-source this script so the settings apply to the current session:

    . .\scripts\dev-env.ps1

The script points CARGO_TARGET_DIR to a directory outside the repository and
prints the versions of the tools used by the project. Missing tools are
reported, not installed.
#>

$repoRoot = Split-Path -Parent $PSScriptRoot
$devRoot = Join-Path -Path $env:LOCALAPPDATA -ChildPath 'NEXUS_dev'

# Build output must never land inside the working tree (or on a removable drive).
$env:CARGO_TARGET_DIR = Join-Path -Path $devRoot -ChildPath 'target'

if (-not (Test-Path -LiteralPath $env:CARGO_TARGET_DIR)) {
    New-Item -ItemType Directory -Path $env:CARGO_TARGET_DIR -Force | Out-Null
}

Write-Host 'NEXUS FS development environment'
Write-Host ("  repository:       {0}" -f $repoRoot)
Write-Host ("  CARGO_TARGET_DIR: {0}" -f $env:CARGO_TARGET_DIR)

if ($env:CARGO_TARGET_DIR.StartsWith($repoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    Write-Warning 'CARGO_TARGET_DIR is inside the repository. Build output must stay outside the working tree.'
}

$tools = [ordered]@{
    'rustc' = '--version'
    'cargo' = '--version'
    'node'  = '--version'
    'npm'   = '--version'
}

Write-Host 'Tool versions:'
foreach ($name in $tools.Keys) {
    $command = Get-Command -Name $name -ErrorAction SilentlyContinue
    if ($null -eq $command) {
        Write-Host ("  {0,-6} not found (see DEVELOPMENT.md)" -f $name)
        continue
    }

    $version = & $command.Source $tools[$name] 2>$null | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($version)) {
        Write-Host ("  {0,-6} error while reading the version" -f $name)
    }
    else {
        Write-Host ("  {0,-6} {1}" -f $name, $version)
    }
}

# Warn when the repository lives on removable media: builds are slow there and
# exFAT has neither journaling nor symlink support. Detection is best effort.
try {
    $drive = (Get-Item -LiteralPath $repoRoot).PSDrive
    if ($drive -and $drive.Name -match '^[A-Za-z]$') {
        $disk = Get-CimInstance -ClassName Win32_LogicalDisk -Filter ("DeviceID='{0}:'" -f $drive.Name) -ErrorAction Stop
        if ($disk.DriveType -eq 2) {
            Write-Warning 'The repository is on a removable drive. Build in a local working copy and keep target/ and node_modules off the removable drive.'
        }
    }
}
catch {
    # Drive type detection is optional; never block the session because of it.
}

Write-Host 'Done. Run "rustup show" to confirm the pinned toolchain.'
