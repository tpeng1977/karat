# The direct-backend gate: interpreter, machine code, and the written-down answer.
#
# Every fixture under tests/native is a crate that compiles and runs. For each one this
# script runs the program three ways and insists all three agree:
#
#   karat run      the interpreter — the reference semantics (docs/11)
#   <name>.exe     what `karat native` emitted: x86-64 and a hand-written PE, no C, no cc
#   expected/      the answer, checked into the repository and reviewed by a human
#
# All three, because any two can agree by sharing a mistake. The interpreter and the direct
# backend are separate code — one walks the AST with a `Value`, the other emits bytes — so
# agreement is a real signal; the expectation is there so that a *shared* misreading of the
# language cannot pass either.
#
#   pwsh tests/native.ps1            build, run, compare
#   pwsh tests/native.ps1 -Keep      leave target/exe/*.exe in place for inspection
#
# Exit codes: 0 every fixture agreed, 1 any disagreement, 2 a build failed.
#
# Adding a fixture: write the crate, run `karat run` and read the output, decide whether it
# is *right*, and only then write expected/<name>.{out,err,exit}. A copy-pasted expectation
# tests nothing but the copy.

param(
    [string]$Karat = (Join-Path $PSScriptRoot '..\tools\karat\target\release\karat.exe'),
    [switch]$Keep
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat — build it with: cd tools/karat; cargo build --release -j4"
}

function Run-Capture([string]$exe, [string[]]$argv, [string]$in = $null) {
    $outFile = [IO.Path]::GetTempFileName()
    $errFile = [IO.Path]::GetTempFileName()
    try {
        $p = Start-Process -FilePath $exe -ArgumentList $argv -NoNewWindow -Wait -PassThru `
            -WorkingDirectory $(if ($in) { $in } else { (Get-Location).Path }) `
            -RedirectStandardOutput $outFile -RedirectStandardError $errFile
        return @{
            Out  = ((Get-Content $outFile -Raw -ErrorAction SilentlyContinue) -replace "`r`n", "`n")
            Err  = ((Get-Content $errFile -Raw -ErrorAction SilentlyContinue) -replace "`r`n", "`n")
            Code = $p.ExitCode
        }
    } finally {
        Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
    }
}

function Norm([string]$s) {
    if ($null -eq $s) { return '' }
    return ($s -replace "`r`n", "`n").TrimEnd("`n")
}

$root = $PSScriptRoot
$failures = 0
$checked = 0
$rows = @()
$totalBytes = 0

foreach ($fixture in (Get-ChildItem (Join-Path $root 'native') -Directory |
        Where-Object { $_.Name -ne 'expected' } | Sort-Object Name)) {
    $name = $fixture.Name
    $checked++

    $expOutPath = Join-Path $root "native\expected\$name.out"
    $expErrPath = Join-Path $root "native\expected\$name.err"
    $expCodePath = Join-Path $root "native\expected\$name.exit"
    if (-not (Test-Path $expCodePath)) {
        Write-Host ("FAIL {0}: no expectation at tests/native/expected/{0}.exit" -f $name) -ForegroundColor Red
        $failures++
        continue
    }
    $expOut = Norm (Get-Content $expOutPath -Raw)
    $expErr = Norm (Get-Content $expErrPath -Raw)
    $expCode = [int]((Get-Content $expCodePath -Raw).Trim())

    # 1. Build. A refusal here is a failure of the backend, not of the fixture: every crate
    #    in this directory is inside the subset the direct backend claims (docs/12 § 8.8).
    $build = Run-Capture $Karat @('native', $fixture.FullName)
    if ($build.Code -ne 0) {
        Write-Host ("FAIL {0}: `karat native` exited {1}" -f $name, $build.Code) -ForegroundColor Red
        Write-Host ($build.Out + $build.Err) -ForegroundColor Yellow
        $failures++
        continue
    }

    $exe = Join-Path $fixture.FullName "target\exe\$name.exe"
    if (-not (Test-Path $exe)) {
        Write-Host ("FAIL {0}: no image at {1}" -f $name, $exe) -ForegroundColor Red
        $failures++
        continue
    }
    $size = (Get-Item $exe).Length
    $totalBytes += $size

    # 2. Run the same program two ways. The working directory is the crate itself, so a fixture
    #    that reads a file names it the way a program run by hand would.
    $interp = Run-Capture $Karat @('run', $fixture.FullName) $fixture.FullName
    $native = Run-Capture $exe @() $fixture.FullName

    $problems = @()
    foreach ($pair in @(
            @('interpreter stdout', (Norm $interp.Out), $expOut),
            @('native stdout', (Norm $native.Out), $expOut),
            @('interpreter stderr', (Norm $interp.Err), $expErr),
            @('native stderr', (Norm $native.Err), $expErr)
        )) {
        if ($pair[1] -ne $pair[2]) {
            $problems += ("{0} != expected`n            expected: {1}`n            actual:   {2}" -f
                $pair[0], ($pair[2] -replace "`n", '\n'), ($pair[1] -replace "`n", '\n'))
        }
    }
    if ($interp.Code -ne $expCode) { $problems += "interpreter exit $($interp.Code) != $expCode" }
    if ($native.Code -ne $expCode) { $problems += "native exit $($native.Code) != $expCode" }

    if ($problems.Count -eq 0) {
        $rows += [pscustomobject]@{ fixture = $name; exit = $expCode; bytes = $size; agreed = 'yes' }
    } else {
        Write-Host ("FAIL {0}" -f $name) -ForegroundColor Red
        foreach ($p in $problems) { Write-Host "       $p" -ForegroundColor Yellow }
        $rows += [pscustomobject]@{ fixture = $name; exit = $expCode; bytes = $size; agreed = 'no' }
        $failures++
    }

    if (-not $Keep) {
        Remove-Item (Join-Path $fixture.FullName 'target') -Recurse -Force -ErrorAction SilentlyContinue
    }
}

$rows | Format-Table -AutoSize | Out-String | Write-Host

Write-Host ""
if ($failures -eq 0) {
    Write-Host ("all {0} fixtures agreed: interpreter == machine code == expectation ({1:N0} B of image)" -f
        $checked, $totalBytes) -ForegroundColor Green
    exit 0
}
Write-Host ("{0} of {1} fixtures disagreed" -f $failures, $checked) -ForegroundColor Red
exit 1
