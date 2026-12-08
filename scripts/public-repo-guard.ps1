#Requires -Version 7.0
<#
.SYNOPSIS
    Fails when a tracked or unignored file of the public repository references a private workspace document.

.DESCRIPTION
    Checks every file reported by `git ls-files --cached --others --exclude-standard`, so `.git`,
    `node_modules`, `target` and other ignored paths are never scanned. Binary files such as images and
    fonts are skipped (known extensions plus a NUL-byte probe).

    Each hit is printed as "path:line: term" and the script exits with code 1. Without hits it prints a
    short OK message and exits with code 0. The script excludes itself from the search.

.EXAMPLE
    ./scripts/public-repo-guard.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Private workspace documents that must never be referenced from the public repository.
# Keep the whole list in this single place.
$forbiddenTerms = @(
    'AGENTS.md'
    'PROJECT_OVERVIEW'
    'PROJECT_STATE'
    'PLAN.md'
    'TASKS.md'
    'HANDOVER'
    '00_PROJECT_CONTROL'
    '01_DESIGN'
    '03_AGENT_CONFIG'
    '04_TESTING'
    '06_HANDOVERS'
)

# Binary content cannot reference a document as text; skip by extension and additionally by NUL bytes.
$binaryExtensions = @(
    '.png', '.jpg', '.jpeg', '.gif', '.webp', '.ico', '.bmp', '.tif', '.tiff',
    '.woff', '.woff2', '.ttf', '.otf', '.eot',
    '.pdf', '.zip', '.gz', '.7z', '.exe', '.dll', '.msi', '.node'
)

$root = Split-Path -Parent $PSScriptRoot
$selfPath = [System.IO.Path]::GetRelativePath($root, $PSCommandPath).Replace('\', '/')

Push-Location -LiteralPath $root
try {
    $files = @(& git ls-files --cached --others --exclude-standard)
    if ($LASTEXITCODE -ne 0) {
        throw 'git ls-files failed; the public repository guard must run inside a Git repository.'
    }

    $hits = [System.Collections.Generic.List[string]]::new()
    $checked = 0

    foreach ($file in $files) {
        if ([string]::IsNullOrWhiteSpace($file)) {
            continue
        }

        $relative = $file.Replace('\', '/')
        if ([string]::Equals($relative, $selfPath, [System.StringComparison]::OrdinalIgnoreCase)) {
            continue
        }

        $fullPath = Join-Path $root $file
        if (-not (Test-Path -LiteralPath $fullPath -PathType Leaf)) {
            continue # Listed in the index but already deleted.
        }

        $extension = [System.IO.Path]::GetExtension($relative).ToLowerInvariant()
        if ($binaryExtensions -contains $extension) {
            continue
        }

        $bytes = [System.IO.File]::ReadAllBytes($fullPath)
        if ([System.Array]::IndexOf($bytes, [byte]0) -ge 0) {
            continue # Binary file without a known extension.
        }

        $checked++
        $text = [System.Text.Encoding]::UTF8.GetString($bytes)
        $lineNumber = 0
        foreach ($line in ($text -split '\r?\n')) {
            $lineNumber++
            foreach ($term in $forbiddenTerms) {
                if ($line.Contains($term, [System.StringComparison]::OrdinalIgnoreCase)) {
                    $hits.Add(('{0}:{1}: {2}' -f $relative, $lineNumber, $term))
                }
            }
        }
    }

    if ($hits.Count -gt 0) {
        foreach ($hit in $hits) {
            Write-Host $hit
        }
        Write-Host ('public-repo-guard: {0} forbidden reference(s) to private workspace files found.' -f $hits.Count) -ForegroundColor Red
        exit 1
    }

    Write-Host ('public-repo-guard: OK - {0} text file(s) checked, no references to private workspace files.' -f $checked) -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
