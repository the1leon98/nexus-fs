#Requires -Version 7.0
<#
.SYNOPSIS
    Fails when NEXUS code deletes files outside the allowed temp and snapshot functions.

.DESCRIPTION
    Scans the Rust sources below crates/, bins/ and apps/ for destructive delete calls:
    DeleteFileW, RemoveDirectoryW, remove_file, remove_dir, remove_dir_all and delete_entry.
    Tests and development tools in tools/ are skipped; test code inside a file ends at the first
    `#[cfg(test)]`.

    A hit is allowed only when the enclosing function belongs to the cleanup of NEXUS's own temp
    files (cleanup_temp, write_temp, write_atomic, copy_file_atomic) or to snapshots (a function
    name containing "snapshot"). Everything else would delete a user file and is refused; user
    files go to the recycle bin instead (D-109, D-141, D-142).

    Function declarations themselves are skipped, so a repository function that happens to be
    called `remove_file` (for a database row) does not trip the guard.

    Exits with code 1 on any violation and prints `path:line: function: symbol`.

.PARAMETER SelfTest
    Runs the analysis against small in-memory samples instead of the repository.

.EXAMPLE
    ./scripts/check-no-delete.ps1
#>
[CmdletBinding()]
param(
    [switch]$SelfTest
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot

# Calls that remove a name from the file system. `delete_entry` is NEXUS's own handle-based helper.
# Each name is matched as a whole identifier, with or without a following parenthesis, so a delete
# function passed as a value (`try_for_each(std::fs::remove_file)`) is found, while a longer name
# such as the database function `remove_files` is not.
$symbols = @(
    'DeleteFileW',
    'RemoveDirectoryW',
    'remove_file',
    'remove_dir',
    'remove_dir_all',
    # Qualified: index repositories have their own `delete_entry` for database rows.
    'handle::delete_entry'
)

# Functions that may delete: own temp files, snapshots and old database backups only.
$allowedFunctions = @(
    'cleanup_temp',
    'write_temp',
    'write_atomic',
    'write_atomic_inner',
    'copy_file_atomic',
    'prune_daily_backups'
)

function Test-AllowedFunction {
    param([string]$Name)

    if ($allowedFunctions -contains $Name) {
        return $true
    }
    return $Name.Contains('snapshot')
}

function Find-Violations {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$Text
    )

    $violations = [System.Collections.Generic.List[string]]::new()
    $function = '<top level>'
    $lineNumber = 0
    foreach ($line in ($Text -split '\r?\n')) {
        $lineNumber++

        # Test modules may delete their own temp folders.
        if ($line -match '^\s*#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]') {
            break
        }

        # Remember the last function start; `pub(crate) unsafe fn name` and similar.
        $match = [regex]::Match(
            $line,
            '(?:^|\s)(?:pub(?:\s*\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z0-9_]+)'
        )
        if ($match.Success) {
            $function = $match.Groups[1].Value
        }

        # A declaration of a function with a forbidden name is not a call.
        if ($line -match 'fn\s+(DeleteFileW|RemoveDirectoryW|remove_file|remove_dir|delete_entry)\b') {
            continue
        }

        foreach ($symbol in $symbols) {
            if ($line -cmatch ('(?<![A-Za-z0-9_]){0}(?![A-Za-z0-9_])' -f [regex]::Escape($symbol))) {
                if (-not (Test-AllowedFunction -Name $function)) {
                    $violations.Add(('{0}:{1}: {2}: {3}' -f $Path, $lineNumber, $function, $symbol))
                }
            }
        }
    }
    return $violations.ToArray()
}

function Get-SourceFiles {
    $folders = @(
        (Join-Path $root 'crates'),
        (Join-Path $root 'bins'),
        (Join-Path $root 'apps')
    )
    $files = foreach ($folder in $folders) {
        if (-not (Test-Path -LiteralPath $folder)) {
            continue
        }
        Get-ChildItem -LiteralPath $folder -Recurse -File -Filter '*.rs' |
            Where-Object {
                # Integration tests and test fixtures may create and delete their own folders.
                $relative = [System.IO.Path]::GetRelativePath($root, $_.FullName).Replace('\', '/')
                $relative -notmatch '(^|/)tests?/'
            }
    }
    return @($files)
}

if ($SelfTest) {
    $samples = @(
        [pscustomobject]@{
            Path  = 'sample/temp.rs'
            Text  = "fn write_temp() {`n    fs::remove_file(x);`n}"
            Valid = $true
        },
        [pscustomobject]@{
            Path  = 'sample/snapshot.rs'
            Text  = "fn purge_snapshot_files() {`n    fs::remove_file(x);`n}"
            Valid = $true
        },
        [pscustomobject]@{
            Path  = 'sample/user.rs'
            Text  = "fn delete_user_file() {`n    fs::remove_file(x);`n}"
            Valid = $false
        },
        [pscustomobject]@{
            Path  = 'sample/decl.rs'
            Text  = "pub async fn remove_file() {`n    sql(x);`n}"
            Valid = $true
        },
        [pscustomobject]@{
            Path  = 'sample/value.rs'
            Text  = "fn delete_all(paths: &[PathBuf]) {`n    paths.iter().try_for_each(std::fs::remove_file);`n}"
            Valid = $false
        },
        [pscustomobject]@{
            Path  = 'sample/spaced.rs'
            Text  = "fn delete_tree() {`n    std::fs::remove_dir_all (p);`n}"
            Valid = $false
        },
        [pscustomobject]@{
            Path  = 'sample/projects.rs'
            Text  = "fn remove_from_project() {`n    projects::remove_files(conn, id, items);`n}"
            Valid = $true
        },
        [pscustomobject]@{
            Path  = 'sample/tests.rs'
            Text  = "#[cfg(test)]`nmod tests {`n    fn x() { fs::remove_dir_all(p); }`n}"
            Valid = $true
        }
    )

    foreach ($sample in $samples) {
        $found = @(Find-Violations -Path $sample.Path -Text $sample.Text)
        $ok = if ($sample.Valid) { $found.Count -eq 0 } else { $found.Count -gt 0 }
        if (-not $ok) {
            Write-Host ('Self-test failed for {0}: {1}' -f $sample.Path, ($found -join '; ')) -ForegroundColor Red
            exit 1
        }
    }
    Write-Host 'check-no-delete self-test: OK'
    exit 0
}

$violations = [System.Collections.Generic.List[string]]::new()
foreach ($file in Get-SourceFiles) {
    $relative = [System.IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
    foreach ($violation in @(Find-Violations -Path $relative -Text (Get-Content -LiteralPath $file.FullName -Raw))) {
        $violations.Add($violation)
    }
}

if ($violations.Count -gt 0) {
    foreach ($violation in $violations) {
        Write-Host $violation
    }
    Write-Host ('check-no-delete: {0} destructive call(s) outside temp and snapshot cleanup.' -f $violations.Count) -ForegroundColor Red
    exit 1
}

Write-Host ('check-no-delete: OK - {0} source file(s) checked, no destructive user-file call.' -f (Get-SourceFiles).Count) -ForegroundColor Green
exit 0
