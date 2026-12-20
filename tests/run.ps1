# Negative-path gate for the karat front end.
#
# Every fixture under tests/fixtures is a crate that must FAIL `karat check`, in a
# specific way: a specific set of (code, file:line) pairs, recorded in
# tests/expected/<name>.txt. A fixture that starts passing, or that fails with a
# different code or a different line, is a regression — either the diagnostic broke
# or the fixture drifted. Both are worth knowing before a user finds them.
#
#   pwsh tests/run.ps1
#
# Exit codes: 0 all fixtures as specified, 1 any disagreement.
#
# Adding a fixture: write the crate, run it once by hand, read the diagnostics,
# decide which of them are *right*, and only then write the expectation. A
# copy-pasted expectation tests nothing.

param(
    [string]$Karat = (Join-Path $PSScriptRoot '..\tools\karat\target\release\karat.exe')
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat — build it with: cd tools/karat; cargo build --release -j4"
}

function Get-Diagnostics([string]$crateDir) {
    $raw = & $Karat check $crateDir 2>&1 | Out-String
    $exit = $LASTEXITCODE
    $found = @()
    $pending = $null
    foreach ($line in ($raw -split "`r?`n")) {
        if ($line -match '^(?:error|warning)\[([A-Z]-\d{4})\]') {
            $pending = $Matches[1]
            continue
        }
        if ($pending -and $line -match '-->\s+(.+):(\d+)\s*$') {
            $rel = $Matches[1] -replace '\\', '/'
            # Strip everything up to and including the fixture directory, so an
            # expectation says `src/main.krt:5` and does not depend on where the
            # repository lives.
            $marker = 'fixtures/'
            $at = $rel.LastIndexOf($marker)
            if ($at -ge 0) { $rel = $rel.Substring($at + $marker.Length) }
            $rel = $rel -replace '^[^/]+/', ''
            $found += ('{0} {1}:{2}' -f $pending, $rel, $Matches[2])
            $pending = $null
        }
    }
    return @{ Exit = $exit; Diags = @($found | Sort-Object -Unique) }
}

# The machine form is the primary form (docs/08 § 2), so it is checked against the same
# expectation as the terminal form: two renderings, one truth. A code that appears in one
# and not the other is a bug in the renderer, not in the fixture.
function Get-JsonDiagnostics([string]$crateDir) {
    $raw = & $Karat check $crateDir --json 2>$null | Out-String
    try {
        $doc = $raw | ConvertFrom-Json
    } catch {
        return @('UNPARSABLE-JSON')
    }
    $found = @()
    foreach ($d in @($doc.diagnostics)) {
        if ($null -eq $d) { continue }
        $rel = ($d.file -replace '\\', '/')
        $marker = 'fixtures/'
        $at = $rel.LastIndexOf($marker)
        if ($at -ge 0) { $rel = $rel.Substring($at + $marker.Length) }
        $rel = $rel -replace '^[^/]+/', ''
        $found += ('{0} {1}:{2}' -f $d.code, $rel, [int]$d.line)
    }
    return @($found | Sort-Object -Unique)
}

$failures = 0
$checked = 0
foreach ($fixture in (Get-ChildItem (Join-Path $PSScriptRoot 'fixtures') -Directory | Sort-Object Name)) {
    $checked++
    $name = $fixture.Name
    $expectedPath = Join-Path $PSScriptRoot "expected\$name.txt"
    if (-not (Test-Path $expectedPath)) {
        Write-Host ("FAIL {0}: no expectation file at tests/expected/{0}.txt" -f $name) -ForegroundColor Red
        $failures++
        continue
    }
    $expected = @(Get-Content $expectedPath |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -ne '' -and -not $_.StartsWith('#') } |
        Sort-Object -Unique)
    $result = Get-Diagnostics $fixture.FullName
    $jsonDiags = Get-JsonDiagnostics $fixture.FullName

    $problems = @()
    if ($result.Exit -eq 0) { $problems += 'crate passed but must fail' }
    foreach ($m in ($expected | Where-Object { $result.Diags -notcontains $_ })) {
        $problems += "missing diagnostic:    $m"
    }
    foreach ($m in ($result.Diags | Where-Object { $expected -notcontains $_ })) {
        $problems += "unexpected diagnostic: $m"
    }
    foreach ($m in ($expected | Where-Object { $jsonDiags -notcontains $_ })) {
        $problems += "missing in --json:     $m"
    }
    foreach ($m in ($jsonDiags | Where-Object { $expected -notcontains $_ })) {
        $problems += "unexpected in --json:  $m"
    }

    if ($problems.Count -eq 0) {
        Write-Host ("ok   {0,-20} exit {1}, {2} diagnostic(s), terminal == json" -f $name, $result.Exit, $result.Diags.Count) -ForegroundColor Green
    } else {
        Write-Host ("FAIL {0}" -f $name) -ForegroundColor Red
        foreach ($p in $problems) { Write-Host "       $p" -ForegroundColor Yellow }
        $failures++
    }
}

Write-Host ""
if ($failures -eq 0) {
    Write-Host "all $checked fixtures failed exactly as specified" -ForegroundColor Green
    exit 0
}
Write-Host "$failures of $checked fixtures disagreed with their expectation" -ForegroundColor Red
exit 1
