#Requires -Version 7.0
<#
.SYNOPSIS
    Builds the NEXUS FS release programs, the per-user NSIS installer and its SHA-256 file.

.DESCRIPTION
    Builds `nexusd`, `nexus` (CLI) and `nexus-mcp` in release mode, stages them as Tauri
    external binaries next to `nexus-desktop.exe`, runs the Tauri NSIS bundle build, copies the
    installer into the output directory and writes a matching `.sha256` file.

    The output directory must be outside the repository. The default is
    %LOCALAPPDATA%\NEXUS_dev\installer. Staged binaries are removed again after the build.

.PARAMETER OutputDirectory
    Optional directory for the installer and its `.sha256` file. Must not be inside the
    repository.

.EXAMPLE
    pwsh -NoProfile -File scripts/build-installer.ps1
#>
[CmdletBinding()]
param(
    [string]$OutputDirectory
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot

# rustup installs its binaries into %USERPROFILE%\.cargo\bin, which is not always on PATH.
if ($null -eq (Get-Command -Name 'cargo' -ErrorAction SilentlyContinue)) {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $cargoBin = Join-Path $cargoHome 'bin'
    if (Test-Path -LiteralPath (Join-Path $cargoBin 'cargo.exe')) {
        $env:PATH = '{0}{1}{2}' -f $cargoBin, [System.IO.Path]::PathSeparator, $env:PATH
    }
}

# Dot-source so CARGO_TARGET_DIR stays outside the repository.
. (Join-Path $PSScriptRoot 'dev-env.ps1')

$npmCommand = 'npm'
$npm = Get-Command -Name 'npm.cmd' -ErrorAction SilentlyContinue
if ($null -eq $npm) {
    $npm = Get-Command -Name 'npm' -ErrorAction SilentlyContinue
}
if ($null -ne $npm) {
    $npmCommand = $npm.Source
}

function Invoke-Native {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [string[]]$Arguments = @()
    )

    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw ("'{0} {1}' failed with exit code {2}." -f $FilePath, ($Arguments -join ' '), $LASTEXITCODE)
    }
}

# A fresh Windows 11 has no Visual C++ runtime, so no program may need it (BUG-015).
# .cargo/config.toml links the runtime statically; this check keeps it that way.
function Assert-NoVisualCppRuntime {
    param([Parameter(Mandatory)][string]$Path)

    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($Path))
    if ($text -match '(?i)(vcruntime|msvcp)\d+(_\d+)?\.dll') {
        throw ("{0} needs {1}, which is missing on a fresh Windows 11." -f $Path, $Matches[0])
    }
}

function Resolve-HostTriple {
    $rustc = Get-Command -Name 'rustc' -ErrorAction SilentlyContinue
    if ($null -eq $rustc) {
        throw 'rustc was not found. See DEVELOPMENT.md for the pinned Rust toolchain.'
    }

    $details = & $rustc.Source -vV
    if ($LASTEXITCODE -ne 0) {
        throw 'rustc -vV failed.'
    }
    foreach ($line in $details) {
        if ($line -match '^host:\s*(\S+)$') {
            return $Matches[1]
        }
    }
    throw 'rustc -vV did not report a host target triple.'
}

if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        throw 'LOCALAPPDATA is not set; pass -OutputDirectory outside the repository.'
    }
    $OutputDirectory = Join-Path $env:LOCALAPPDATA 'NEXUS_dev\installer'
}

$rootFull = [System.IO.Path]::GetFullPath($root).TrimEnd('\', '/')
$outputFull = [System.IO.Path]::GetFullPath($OutputDirectory).TrimEnd('\', '/')
$separator = [System.IO.Path]::DirectorySeparatorChar
if ($outputFull.Equals($rootFull, [System.StringComparison]::OrdinalIgnoreCase) -or
    $outputFull.StartsWith($rootFull + $separator, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw ("The installer output directory must be outside the repository: {0}" -f $outputFull)
}
New-Item -ItemType Directory -Path $outputFull -Force | Out-Null

$targetDir = Join-Path $env:CARGO_TARGET_DIR 'release'
$stagingDir = Join-Path $root 'apps\desktop\src-tauri\binaries'
$staged = [System.Collections.Generic.List[string]]::new()

Push-Location -LiteralPath $root
try {
    $triple = Resolve-HostTriple

    # The installer contains the license texts of all bundled packages; they must be up to date.
    Invoke-Native -FilePath 'node' -Arguments @('scripts/third-party-notices.mjs', '--check')

    Invoke-Native -FilePath 'cargo' -Arguments @('build', '--release', '-p', 'nexusd', '-p', 'nexus-cli', '-p', 'nexus-mcp')

    New-Item -ItemType Directory -Path $stagingDir -Force | Out-Null
    $binaries = @(
        @{ Name = 'nexusd'; Source = 'nexusd.exe' },
        @{ Name = 'nexus'; Source = 'nexus.exe' },
        @{ Name = 'nexus-mcp'; Source = 'nexus-mcp.exe' }
    )
    foreach ($binary in $binaries) {
        $source = Join-Path $targetDir $binary.Source
        if (-not (Test-Path -LiteralPath $source)) {
            throw ("The release build did not produce {0}." -f $source)
        }
        Assert-NoVisualCppRuntime -Path $source
        $destination = Join-Path $stagingDir ('{0}-{1}.exe' -f $binary.Name, $triple)
        Copy-Item -LiteralPath $source -Destination $destination -Force
        $staged.Add($destination)
    }

    $installerConfig = Join-Path $root 'apps\desktop\src-tauri\tauri.installer.conf.json'
    Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'tauri', '--', 'build', '--bundles', 'nsis', '--config', $installerConfig)

    Assert-NoVisualCppRuntime -Path (Join-Path $targetDir 'nexus-desktop.exe')

    $bundleDir = Join-Path $targetDir 'bundle\nsis'
    if (-not (Test-Path -LiteralPath $bundleDir)) {
        throw ("Tauri did not create the NSIS bundle directory: {0}" -f $bundleDir)
    }
    $installers = @(Get-ChildItem -LiteralPath $bundleDir -File -Filter '*-setup.exe' | Sort-Object LastWriteTime -Descending)
    if ($installers.Count -eq 0) {
        throw ("Tauri did not produce an NSIS installer in {0}." -f $bundleDir)
    }
    $installer = $installers[0]
    $copiedInstaller = Join-Path $outputFull $installer.Name
    Copy-Item -LiteralPath $installer.FullName -Destination $copiedInstaller -Force

    $hash = (Get-FileHash -LiteralPath $copiedInstaller -Algorithm SHA256).Hash.ToLowerInvariant()
    $checksumPath = '{0}.sha256' -f $copiedInstaller
    [System.IO.File]::WriteAllText($checksumPath, ("{0} *{1}`n" -f $hash, $installer.Name), [System.Text.UTF8Encoding]::new($false))

    Write-Host ''
    Write-Host 'NEXUS FS installer build complete' -ForegroundColor Green
    Write-Host ("  Installer: {0} ({1:N0} bytes)" -f $copiedInstaller, (Get-Item -LiteralPath $copiedInstaller).Length)
    Write-Host ("  SHA-256:   {0}" -f $hash)
    Write-Host ("  Checksum:  {0}" -f $checksumPath)
}
finally {
    foreach ($file in $staged) {
        if (Test-Path -LiteralPath $file) {
            Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
        }
    }
    if (Test-Path -LiteralPath $stagingDir) {
        Remove-Item -LiteralPath $stagingDir -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
