#Requires -Version 7.0
<#
.SYNOPSIS
    Runs every quality gate of NEXUS FS in one command.

.DESCRIPTION
    Loads scripts/dev-env.ps1 and then runs the checks from docs/architecture/TESTING.md 3 plus the
    crate dependency graph check, the generated design assets, the window background colour and the
    production build (which includes the mock bundle check). The first step rejects files that contain
    a term from an optional local deny list.

    The script stops at the first failing step, prints a summary (step, result, duration) and exits
    with a non-zero code when any step fails.

.EXAMPLE
    ./scripts/check.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Dot-source so CARGO_TARGET_DIR and the tool report apply to this session.
. (Join-Path $PSScriptRoot 'dev-env.ps1')

$root = Split-Path -Parent $PSScriptRoot

Push-Location -LiteralPath $root
try {
    # rustup installs its binaries into %USERPROFILE%\.cargo\bin, which is not always on PATH
    # (DEVELOPMENT.md 7). Use the existing installation instead of failing the whole gate.
    if ($null -eq (Get-Command -Name 'cargo' -ErrorAction SilentlyContinue)) {
        $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
        $cargoBin = Join-Path $cargoHome 'bin'
        if (Test-Path -LiteralPath (Join-Path $cargoBin 'cargo.exe')) {
            $env:PATH = '{0}{1}{2}' -f $cargoBin, [System.IO.Path]::PathSeparator, $env:PATH
        }
    }

    # Prefer npm.cmd over npm.ps1 so that a restrictive execution policy cannot block the gate.
    $npmCommand = 'npm'
    $npm = Get-Command -Name 'npm.cmd' -ErrorAction SilentlyContinue
    if ($null -eq $npm) {
        $npm = Get-Command -Name 'npm' -ErrorAction SilentlyContinue
    }
    if ($null -ne $npm) {
        $npmCommand = $npm.Source
    }

    <#
        Runs an external command and throws when it exits with a non-zero code, so that the caller
        can stop at the first failing step.
    #>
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

    <#
        Maps every file below the given paths to its SHA-256 hash, keyed by its repository-relative
        path with forward slashes.
    #>
    function Get-AssetFingerprint {
        param([Parameter(Mandatory)][string[]]$Paths)

        $fingerprint = [ordered]@{}
        foreach ($path in $Paths) {
            $item = Get-Item -LiteralPath $path -ErrorAction Stop
            $files = if ($item.PSIsContainer) {
                @(Get-ChildItem -LiteralPath $path -File -Recurse)
            }
            else {
                @($item)
            }

            foreach ($file in $files) {
                $relative = [System.IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
                $fingerprint[$relative] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
            }
        }

        return $fingerprint
    }

    <#
        Regenerates the design-token stylesheet and the icon copies (`npm run tokens`) and compares
        the result with the working tree. Both outputs stay checked in (S1-11).
    #>
    function Test-GeneratedDesignAssets {
        $paths = @(
            (Join-Path $root 'apps/desktop/src/styles/tokens.css'),
            (Join-Path $root 'apps/desktop/public/icons')
        )

        if (-not (Test-Path -LiteralPath $paths[0])) {
            throw 'apps/desktop/src/styles/tokens.css is missing. Run "npm --prefix apps/desktop run tokens" and commit the result.'
        }

        $before = Get-AssetFingerprint -Paths $paths
        Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'tokens')
        $after = Get-AssetFingerprint -Paths $paths

        $differences = [System.Collections.Generic.List[string]]::new()
        foreach ($key in $after.Keys) {
            if (-not $before.Contains($key)) {
                $differences.Add(('{0} is missing in the working tree' -f $key))
            }
            elseif ($before[$key] -ne $after[$key]) {
                $differences.Add(('{0} is outdated' -f $key))
            }
        }
        foreach ($key in $before.Keys) {
            if (-not $after.Contains($key)) {
                $differences.Add(('{0} is no longer produced' -f $key))
            }
        }

        if ($differences.Count -gt 0) {
            $details = $differences -join '; '
            throw ('Generated design assets do not match design/tokens.json and design/icons/: {0}. Run "npm --prefix apps/desktop run tokens" and commit the result.' -f $details)
        }

        $tracked = @(& git -C $root ls-files -- 'apps/desktop/src/styles/tokens.css' 'apps/desktop/public/icons')
        if ($LASTEXITCODE -ne 0) {
            throw 'git ls-files failed while checking the generated design assets.'
        }

        $untracked = @($after.Keys | Where-Object { $tracked -notcontains $_ })
        if ($untracked.Count -gt 0) {
            throw ('Generated design assets are not checked in: {0}. Add and commit them.' -f ($untracked -join ', '))
        }
    }

    <#
        Compares every window background in tauri.conf.json with `color.bg.window` from
        design/tokens.json. There is intentionally no generator (S1-11).
    #>
    function Test-WindowBackgroundColour {
        $tokensPath = Join-Path $root 'design/tokens.json'
        $configPath = Join-Path $root 'apps/desktop/src-tauri/tauri.conf.json'

        $tokens = Get-Content -LiteralPath $tokensPath -Raw | ConvertFrom-Json
        try {
            $expected = $tokens.color.bg.window.value
        }
        catch {
            throw 'design/tokens.json has no color.bg.window.value.'
        }
        if ([string]::IsNullOrWhiteSpace($expected)) {
            throw 'design/tokens.json has no color.bg.window.value.'
        }

        $config = Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
        foreach ($window in @($config.app.windows)) {
            $label = 'main'
            if ($null -ne $window.PSObject.Properties['label']) {
                $label = $window.label
            }

            $backgroundProperty = $window.PSObject.Properties['backgroundColor']
            if ($null -eq $backgroundProperty -or [string]::IsNullOrWhiteSpace($backgroundProperty.Value)) {
                throw ('Window "{0}" in tauri.conf.json has no backgroundColor; expected {1} from color.bg.window.' -f $label, $expected)
            }

            $actual = $backgroundProperty.Value
            if (-not [string]::Equals($actual, $expected, [System.StringComparison]::OrdinalIgnoreCase)) {
                throw ('Window "{0}" in tauri.conf.json uses backgroundColor {1}; expected {2} from color.bg.window in design/tokens.json.' -f $label, $actual, $expected)
            }
        }
    }

    <#
        Desktop host, CLI and MCP must reach the core only through the pipe (ARCHITECTURE.md 3.1,
        S6-03). The guard also covers test and build dependencies.
    #>
    function Test-ClientsDoNotDependOnCore {
        $json = (& cargo metadata --format-version 1 --no-deps) -join "`n"
        if ($LASTEXITCODE -ne 0) {
            throw 'cargo metadata failed while checking the client dependencies.'
        }
        $metadata = $json | ConvertFrom-Json
        $clients = @('nexus-desktop', 'nexus-cli', 'nexus-mcp')
        $forbidden = @('nexus-core', 'nexus-db', 'nexus-filesystem')
        foreach ($name in $clients) {
            $clientPackages = @($metadata.packages | Where-Object { $_.name -eq $name })
            if ($clientPackages.Count -ne 1) {
                throw ('Client package {0} was not found in cargo metadata.' -f $name)
            }
            $dependencies = @($clientPackages[0].dependencies)
            foreach ($dependency in $dependencies) {
                if ($forbidden -contains $dependency.name) {
                    throw ('{0} must not depend on {1}; use nexus-ipc and the pipe (ARCHITECTURE.md 3.1).' -f $name, $dependency.name)
                }
            }
        }
    }

    <#
        Proves that the fault-injection feature can never reach a release build (S5-07):
        1. Neither the desktop app nor nexusd enables the feature.
        2. A release check with the feature fails because of the compile_error guard.
        3. The same release check without the feature compiles.
    #>
    function Test-FaultInjectionIsDebugOnly {
        foreach ($package in @('nexus-desktop', 'nexusd')) {
            $tree = & cargo tree -e features -p $package 2>&1
            if ($LASTEXITCODE -ne 0) {
                throw ('cargo tree failed for {0}.' -f $package)
            }
            if (($tree | Out-String) -match 'fault-injection') {
                throw ('{0} enables the fault-injection feature; releases must not contain it.' -f $package)
            }
        }

        & cargo check --release -p nexus-core --features fault-injection 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0) {
            throw 'a release build with fault-injection compiled; the compile_error guard is missing.'
        }

        Invoke-Native -FilePath 'cargo' -Arguments @('check', '--release', '-p', 'nexus-core')
    }

    $steps = @(
        [pscustomobject]@{
            Name   = 'public-repo-guard'
            Action = {
                & (Join-Path $PSScriptRoot 'public-repo-guard.ps1') -SelfTest
                if ($LASTEXITCODE -ne 0) {
                    throw 'public-repo-guard self-test failed.'
                }
                Invoke-Native -FilePath (Join-Path $PSScriptRoot 'public-repo-guard.ps1')
            }
        }
        [pscustomobject]@{
            Name   = 'destructive calls'
            Action = {
                & (Join-Path $PSScriptRoot 'check-no-delete.ps1') -SelfTest
                if ($LASTEXITCODE -ne 0) {
                    throw 'check-no-delete self-test failed.'
                }
                Invoke-Native -FilePath (Join-Path $PSScriptRoot 'check-no-delete.ps1')
            }
        }
        [pscustomobject]@{
            Name   = 'client crates without core'
            Action = { Test-ClientsDoNotDependOnCore }
        }
        [pscustomobject]@{
            Name   = 'generated design tokens and icons'
            Action = { Test-GeneratedDesignAssets }
        }
        [pscustomobject]@{
            Name   = 'window background colour'
            Action = { Test-WindowBackgroundColour }
        }
        [pscustomobject]@{
            Name   = 'cargo fmt'
            Action = { Invoke-Native -FilePath 'cargo' -Arguments @('fmt', '--all', '--', '--check') }
        }
        [pscustomobject]@{
            Name   = 'cargo clippy'
            Action = { Invoke-Native -FilePath 'cargo' -Arguments @('clippy', '--workspace', '--all-targets', '--', '-D', 'warnings') }
        }
        [pscustomobject]@{
            Name   = 'cargo test'
            Action = { Invoke-Native -FilePath 'cargo' -Arguments @('test', '--workspace') }
        }
        [pscustomobject]@{
            Name   = 'fault injection tests'
            Action = {
                Invoke-Native -FilePath 'cargo' -Arguments @('test', '-p', 'nexus-core', '--features', 'fault-injection', '--test', 'recovery')
                Invoke-Native -FilePath 'cargo' -Arguments @('clippy', '-p', 'nexus-core', '--features', 'fault-injection', '--all-targets', '--', '-D', 'warnings')
            }
        }
        [pscustomobject]@{
            Name   = 'fault injection is debug only'
            Action = { Test-FaultInjectionIsDebugOnly }
        }
        [pscustomobject]@{
            Name   = 'crate dependency graph'
            Action = { Invoke-Native -FilePath (Join-Path $PSScriptRoot 'check-deps.ps1') }
        }
        [pscustomobject]@{
            Name   = 'frontend lint'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'lint') }
        }
        [pscustomobject]@{
            Name   = 'preview safety'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'check:preview') }
        }
        [pscustomobject]@{
            Name   = 'TypeScript typecheck'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'typecheck') }
        }
        [pscustomobject]@{
            Name   = 'Vitest'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'test') }
        }
        [pscustomobject]@{
            Name   = 'Playwright (mocked)'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'test:ui') }
        }
        [pscustomobject]@{
            Name   = 'generated protocol types'
            Action = { Invoke-Native -FilePath 'node' -Arguments @('scripts/check-generated-types.mjs') }
        }
        [pscustomobject]@{
            Name   = 'production build'
            Action = { Invoke-Native -FilePath $npmCommand -Arguments @('--prefix', 'apps/desktop', 'run', 'build') }
        }
    )

    $results = [System.Collections.Generic.List[object]]::new()
    $failedIndex = -1

    for ($index = 0; $index -lt $steps.Count; $index++) {
        $step = $steps[$index]
        Write-Host ''
        Write-Host ('[{0}/{1}] {2}' -f ($index + 1), $steps.Count, $step.Name) -ForegroundColor Cyan

        $stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            & $step.Action
            $stopwatch.Stop()
            $results.Add([pscustomobject]@{
                    Name    = $step.Name
                    Status  = 'OK'
                    Seconds = $stopwatch.Elapsed.TotalSeconds
                })
        }
        catch {
            $stopwatch.Stop()
            $results.Add([pscustomobject]@{
                    Name    = $step.Name
                    Status  = 'FAILED'
                    Seconds = $stopwatch.Elapsed.TotalSeconds
                })
            Write-Host ('FAILED: {0}' -f $_.Exception.Message) -ForegroundColor Red
            $failedIndex = $index
            break
        }
    }

    if ($failedIndex -ge 0) {
        for ($index = $failedIndex + 1; $index -lt $steps.Count; $index++) {
            $results.Add([pscustomobject]@{
                    Name    = $steps[$index].Name
                    Status  = 'SKIPPED'
                    Seconds = 0
                })
        }
    }

    Write-Host ''
    Write-Host 'Check summary' -ForegroundColor Cyan
    foreach ($result in $results) {
        $colour = switch ($result.Status) {
            'OK' { 'Green' }
            'FAILED' { 'Red' }
            default { 'DarkGray' }
        }
        Write-Host ('  {0,-34} {1,-8} {2,7:N1}s' -f $result.Name, $result.Status, $result.Seconds) -ForegroundColor $colour
    }

    $totalSeconds = ($results | Measure-Object -Property Seconds -Sum).Sum
    Write-Host ('  {0,-34} {1,-8} {2,7:N1}s' -f 'total', '', $totalSeconds) -ForegroundColor Cyan

    if ($failedIndex -ge 0) {
        Write-Host ''
        Write-Host ('check: FAILED at step "{0}".' -f $steps[$failedIndex].Name) -ForegroundColor Red
        exit 1
    }

    Write-Host ''
    Write-Host 'check: all steps passed.' -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
