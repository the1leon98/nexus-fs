#Requires -Version 7.0
<#
.SYNOPSIS
    Verifies that the NEXUS FS Cargo workspace only uses the allowed crate edges.

.DESCRIPTION
    Reads `cargo metadata --format-version 1 --no-deps` (or a saved metadata JSON file) and
    compares every dependency between workspace crates with the allowed graph from
    docs/architecture/ARCHITECTURE.md 3.1. Exits with code 1 on any forbidden edge.

.PARAMETER MetadataPath
    Optional path to a saved `cargo metadata` JSON document. Useful for tests and for
    environments without a Rust toolchain.

.PARAMETER SelfTest
    Runs the check against two small in-memory metadata documents (one allowed, one
    forbidden) and exits with code 0 only if both behave as expected. Does not need cargo.

.EXAMPLE
    ./scripts/check-deps.ps1

.EXAMPLE
    ./scripts/check-deps.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$MetadataPath,
    [switch]$SelfTest
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Allowed dependency edges: crate -> crates it may depend on (ARCHITECTURE.md 3.1).
# Every workspace crate must be listed here, even if it has no dependencies.
$allowedEdges = @{
    'nexus-protocol'   = @()
    'nexus-filesystem' = @()
    'nexus-db'         = @('nexus-protocol')
    'nexus-index'      = @('nexus-filesystem', 'nexus-db', 'nexus-protocol')
    'nexus-ai'         = @('nexus-protocol')
    'nexus-core'       = @('nexus-filesystem', 'nexus-db', 'nexus-index', 'nexus-ai', 'nexus-protocol')
    'nexus-ipc'        = @('nexus-protocol')
    'nexusd'           = @('nexus-core', 'nexus-ipc')
    'nexus-cli'        = @('nexus-core', 'nexus-protocol')
    'nexus-mcp'        = @('nexus-ipc', 'nexus-protocol')
    # Sprint 1-5: the desktop host also owns the core and runs it in-process (ARCHITECTURE.md 3.1, 4.3).
    'nexus-desktop'    = @('nexus-core', 'nexus-ipc', 'nexus-protocol')
    # Build-time helper: exports the protocol JSON schemas for TypeScript generation (S1-09).
    'schema-export'    = @('nexus-protocol')
    # Benchmark tool: drives the core in-process and runs one dataset (S3-09).
    'nexus-bench'      = @('nexus-core', 'nexus-protocol')
}

function Get-ForbiddenEdges {
    param(
        [Parameter(Mandatory)]
        [object]$Metadata
    )

    $violations = [System.Collections.Generic.List[string]]::new()

    foreach ($package in $Metadata.packages) {
        if (-not $allowedEdges.ContainsKey($package.name)) {
            continue
        }

        $allowed = $allowedEdges[$package.name]
        $dependencies = @()
        if ($null -ne $package.PSObject.Properties['dependencies']) {
            $dependencies = @($package.dependencies)
        }

        foreach ($dependency in $dependencies) {
            if (-not $allowedEdges.ContainsKey($dependency.name)) {
                continue
            }
            if ($allowed -notcontains $dependency.name) {
                $violations.Add(('{0} -> {1}' -f $package.name, $dependency.name))
            }
        }
    }

    return $violations.ToArray()
}

function Read-Metadata {
    param([string]$Path)

    if ($Path) {
        if (-not (Test-Path -LiteralPath $Path)) {
            throw "Metadata file not found: $Path"
        }
        return (Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json)
    }

    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargo) {
        throw 'cargo was not found. Install the pinned Rust toolchain (see DEVELOPMENT.md) or pass -MetadataPath.'
    }

    $json = (& cargo metadata --format-version 1 --no-deps) -join "`n"
    if ($LASTEXITCODE -ne 0) {
        throw "cargo metadata failed with exit code $LASTEXITCODE."
    }
    return ($json | ConvertFrom-Json)
}

if ($SelfTest) {
    $allowedMetadata = [pscustomobject]@{
        packages = @(
            [pscustomobject]@{
                name         = 'nexus-cli'
                dependencies = @(
                    [pscustomobject]@{ name = 'nexus-core' },
                    [pscustomobject]@{ name = 'nexus-protocol' }
                )
            }
        )
    }
    $forbiddenMetadata = [pscustomobject]@{
        packages = @(
            [pscustomobject]@{
                name         = 'nexus-cli'
                dependencies = @(
                    [pscustomobject]@{ name = 'nexus-ipc' },
                    [pscustomobject]@{ name = 'nexus-db' }
                )
            }
        )
    }

    $allowedResult = @(Get-ForbiddenEdges -Metadata $allowedMetadata)
    $forbiddenResult = @(Get-ForbiddenEdges -Metadata $forbiddenMetadata)

    if ($allowedResult.Count -ne 0) {
        Write-Host ('Self-test failed: allowed graph reported {0} violation(s).' -f $allowedResult.Count) -ForegroundColor Red
        exit 1
    }
    if (($forbiddenResult.Count -ne 1) -or ($forbiddenResult[0] -ne 'nexus-cli -> nexus-db')) {
        Write-Host ('Self-test failed: forbidden graph produced: {0}' -f ($forbiddenResult -join ', ')) -ForegroundColor Red
        exit 1
    }

    Write-Host 'check-deps self-test: OK (allowed graph green, nexus-cli -> nexus-db red)'
    exit 0
}

$metadata = Read-Metadata -Path $MetadataPath
$violations = @(Get-ForbiddenEdges -Metadata $metadata)

if ($violations.Count -gt 0) {
    Write-Host 'Forbidden crate dependencies:' -ForegroundColor Red
    foreach ($violation in $violations) {
        Write-Host ("  {0}" -f $violation) -ForegroundColor Red
    }
    exit 1
}

Write-Host 'check-deps: OK (all crate edges are allowed)'
exit 0
