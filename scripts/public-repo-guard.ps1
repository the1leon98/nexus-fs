#Requires -Version 7.0
<#
.SYNOPSIS
    Fails when a tracked file contains a term from an optional local deny list.

.DESCRIPTION
    Checks every file reported by `git ls-files --cached --others --exclude-standard`, so `.git`,
    `node_modules`, `target` and other ignored paths are never scanned. Binary files such as images and
    fonts are skipped (known extensions plus a NUL-byte probe).

    The deny list is read from the file named by the environment variable NEXUS_GUARD_TERMS_FILE or,
    by default, from ../tools/public-guard-terms.txt next to the repository root. It contains one term
    per line; blank lines and lines starting with "#" are ignored, and matching is case-insensitive.
    Without a usable list the check is skipped with a notice and exit code 0, so a standalone clone of
    the repository does not fail.

    A line of the form "allow|<relative/path>|<term>" permits exactly that term in exactly that file
    (path compared case-insensitively, forward slashes). It does not add a term and does not permit
    any other term in that file or that term in any other file.

    Each hit is printed as "path:line: term" and the script exits with code 1. Without hits it prints a
    short OK message and exits with code 0. The script excludes itself from the search.

.PARAMETER SelfTest
    Runs the matching rules against small in-memory examples and exits with 0 (pass) or 1 (fail).

.EXAMPLE
    ./scripts/public-repo-guard.ps1
#>
[CmdletBinding()]
param(
    [switch]$SelfTest
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Returns "path:line: term" for every forbidden term on every line, except terms explicitly
# allowed for exactly this path.
function Get-GuardHits {
    param(
        [string]$RelativePath,
        [string[]]$Lines,
        [string[]]$Terms,
        [object[]]$Allowed
    )

    $result = [System.Collections.Generic.List[string]]::new()
    $lineNumber = 0
    foreach ($line in $Lines) {
        $lineNumber++
        foreach ($term in $Terms) {
            if (-not $line.Contains($term, [System.StringComparison]::OrdinalIgnoreCase)) {
                continue
            }
            $isAllowed = $false
            foreach ($entry in $Allowed) {
                if ([string]::Equals($entry.Path, $RelativePath, [System.StringComparison]::OrdinalIgnoreCase) -and
                    [string]::Equals($entry.Term, $term, [System.StringComparison]::OrdinalIgnoreCase)) {
                    $isAllowed = $true
                    break
                }
            }
            if ($isAllowed) {
                continue
            }
            $result.Add(('{0}:{1}: {2}' -f $RelativePath, $lineNumber, $term))
        }
    }
    return $result.ToArray()
}

if ($SelfTest) {
    $terms = @('Secret Tool', 'PRIVATE.md')
    $allowed = @([pscustomobject]@{ Path = 'docs/guide.md'; Term = 'Secret Tool' })
    $cases = @(
        @{ Name = 'allowed term in allowed file'; Path = 'docs/guide.md'; Line = 'Use secret tool here'; Expected = 0 }
        @{ Name = 'allowed term in other file'; Path = 'README.md'; Line = 'Use Secret Tool here'; Expected = 1 }
        @{ Name = 'other term in allowed file'; Path = 'docs/guide.md'; Line = 'see PRIVATE.md'; Expected = 1 }
        @{ Name = 'similar path is not allowed'; Path = 'docs/guide.md.bak'; Line = 'Secret Tool'; Expected = 1 }
    )
    $failed = 0
    foreach ($case in $cases) {
        $found = @(Get-GuardHits -RelativePath $case.Path -Lines @($case.Line) -Terms $terms -Allowed $allowed)
        if ($found.Count -ne $case.Expected) {
            Write-Host ('public-repo-guard self-test FAILED: {0} (expected {1} hit(s), got {2})' -f $case.Name, $case.Expected, $found.Count) -ForegroundColor Red
            $failed++
        }
    }
    if ($failed -gt 0) {
        exit 1
    }
    Write-Host ('public-repo-guard self-test: OK - {0} case(s)' -f $cases.Count) -ForegroundColor Green
    exit 0
}

# Binary content cannot reference a term as text; skip by extension and additionally by NUL bytes.
$binaryExtensions = @(
    '.png', '.jpg', '.jpeg', '.gif', '.webp', '.ico', '.bmp', '.tif', '.tiff',
    '.woff', '.woff2', '.ttf', '.otf', '.eot',
    '.pdf', '.zip', '.gz', '.7z', '.exe', '.dll', '.msi', '.node'
)

$root = Split-Path -Parent $PSScriptRoot
$selfPath = [System.IO.Path]::GetRelativePath($root, $PSCommandPath).Replace('\', '/')

# The deny list is optional and never part of this repository: the path comes from the environment
# or points next to the repository root. One term per line, "#" starts a comment line.
$termsFile = $env:NEXUS_GUARD_TERMS_FILE
if ([string]::IsNullOrWhiteSpace($termsFile)) {
    $termsFile = Join-Path (Split-Path -Parent $root) (Join-Path 'tools' 'public-guard-terms.txt')
}

$forbiddenTerms = [System.Collections.Generic.List[string]]::new()
$allowedTerms = [System.Collections.Generic.List[object]]::new()
if (Test-Path -LiteralPath $termsFile -PathType Leaf) {
    foreach ($line in [System.IO.File]::ReadAllLines($termsFile)) {
        $term = $line.Trim()
        if ($term.Length -eq 0 -or $term.StartsWith('#')) {
            continue
        }
        if ($term.StartsWith('allow|', [System.StringComparison]::OrdinalIgnoreCase)) {
            $parts = $term.Split('|')
            if ($parts.Count -ne 3 -or $parts[1].Trim().Length -eq 0 -or $parts[2].Trim().Length -eq 0) {
                throw ('public-repo-guard: invalid allow line in term list: {0}' -f $term)
            }
            $allowedTerms.Add([pscustomobject]@{ Path = $parts[1].Trim().Replace('\', '/'); Term = $parts[2].Trim() })
            continue
        }
        $forbiddenTerms.Add($term)
    }
}

if ($forbiddenTerms.Count -eq 0) {
    Write-Host 'public-repo-guard: skipped – no local term list found' -ForegroundColor Yellow
    exit 0
}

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
        $fileHits = Get-GuardHits -RelativePath $relative -Lines ($text -split '\r?\n') -Terms $forbiddenTerms.ToArray() -Allowed $allowedTerms.ToArray()
        foreach ($hit in $fileHits) {
            $hits.Add($hit)
        }
    }

    if ($hits.Count -gt 0) {
        foreach ($hit in $hits) {
            Write-Host $hit
        }
        Write-Host ('public-repo-guard: {0} forbidden term(s) found.' -f $hits.Count) -ForegroundColor Red
        exit 1
    }

    Write-Host ('public-repo-guard: OK - {0} text file(s) checked, no forbidden terms.' -f $checked) -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
