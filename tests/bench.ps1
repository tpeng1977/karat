# The performance gate: the same four kernels, through both backends, timed on this machine.
#
# What this gate is for. Every other gate asks whether the compiler is *right*; this one asks
# what it costs. It builds each crate under `bench/` twice — through `karat build` (AST -> C ->
# the system compiler at -O3) and through `karat native` (AST -> x86-64 -> PE32+) — runs both,
# insists they print the same thing, and times them.
#
# The two numbers are not a contest to be won: the C route has a mature optimiser behind it and
# the direct backend has none, so `native` being slower is expected. What the gate enforces is
# that the gap *shrinks* rather than grows and that a change to either backend does not quietly
# cost time. Ratios are recorded in `bench/baseline.txt`:
#
#   crate    c-ms   native-ms        # measured once, on the machine that developed this
#
# and a run fails when either engine is more than the tolerance slower than its recorded number.
# Wall-clock time on a shared machine is noisy, so the tolerance is deliberately wide (25%) and
# the minimum of three runs is used: this is a tripwire for an order-of-magnitude regression, not
# a benchmark suite that certifies a number.
#
#   pwsh tests/bench.ps1              measure, compare with the baseline, exit 0 or 1
#   pwsh tests/bench.ps1 -Record      measure and rewrite bench/baseline.txt (review the diff!)
#   pwsh tests/bench.ps1 -Runs 5      more runs per engine; the minimum is still what is used
#
# Exit codes: 0 all four agreed and nothing regressed, 1 a regression or a disagreement,
# 2 a build failed.

param(
    [string]$Karat = (Join-Path $PSScriptRoot '..\tools\karat\target\release\karat.exe'),
    [string]$Bench = (Join-Path $PSScriptRoot '..\bench'),
    [switch]$Record,
    [int]$Runs = 3,
    [double]$Tolerance = 1.25
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat - build it with: cd tools/karat; cargo build --release -j4"
}

$crates = @('arith', 'sieve', 'matmul', 'calls')
$baselinePath = Join-Path $Bench 'baseline.txt'

function Say([bool]$ok, [string]$what) {
    if ($ok) { Write-Host "  ok   $what"; return $true }
    Write-Host "  FAIL $what"
    $script:bad++
}

$script:bad = 0
function Time-Best([string]$exe, [int]$runs) {
    $best = [double]::MaxValue
    for ($i = 0; $i -lt $runs; $i++) {
        $t = (Measure-Command { & $exe | Out-Null }).TotalMilliseconds
        if ($t -lt $best) { $best = $t }
    }
    return $best
}

$results = @()
foreach ($c in $crates) {
    $dir = Join-Path $Bench $c
    $cExe = Join-Path $dir "target\c\$c.exe"
    $nExe = Join-Path $dir "target\exe\$c.exe"
    if (Test-Path $cExe) { Remove-Item $cExe -Force }
    if (Test-Path $nExe) { Remove-Item $nExe -Force }
    $null = & $Karat build $dir 2>&1
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $cExe)) { Write-Host "  FAIL $c : karat build"; exit 2 }
    $null = & $Karat native $dir 2>&1
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $nExe)) { Write-Host "  FAIL $c : karat native"; exit 2 }

    $outC = (& $cExe) -join "`n"
    $outN = (& $nExe) -join "`n"
    if (-not (Say ($outC -eq $outN) "$c : both engines print the same answer ($($outC.Trim()))")) {
        Write-Host "        karat build: $($outC.Trim())"
        Write-Host "        karat native: $($outN.Trim())"
    }
    $tc = Time-Best $cExe $Runs
    $tn = Time-Best $nExe $Runs
    $results += [pscustomobject]@{ Crate = $c; C = $tc; Native = $tn }
}

Write-Host ''
Write-Host ("  {0,-8} {1,9} {2,11} {3,8}" -f 'crate', 'c -O3', 'native', 'ratio')
foreach ($r in $results) {
    Write-Host ("  {0,-8} {1,8:N0}ms {2,9:N0}ms {3,7:N2}x" -f $r.Crate, $r.C, $r.Native, ($r.Native / [Math]::Max($r.C, 0.01)))
}
Write-Host ''

if ($Record) {
    $lines = @('# The performance baseline, measured by `pwsh tests/bench.ps1 -Record`.')
    $lines += '# crate    c-ms    native-ms'
    foreach ($r in $results) {
        $lines += ('{0,-8} {1,6}  {2,7}' -f $r.Crate, [int]$r.C, [int]$r.Native)
    }
    Set-Content -Path $baselinePath -Value $lines -Encoding utf8
    Write-Host "  recorded $($results.Count) crate(s) in $baselinePath"
    Say ($script:bad -eq 0) 'the two engines agree on every kernel'
    exit $(if ($script:bad -eq 0) { 0 } else { 1 })
}

if (-not (Test-Path $baselinePath)) {
    Write-Host "  no baseline at $baselinePath - run `pwsh tests/bench.ps1 -Record` and commit it"
    exit 2
}
$base = @{}
foreach ($line in (Get-Content $baselinePath)) {
    if ($line -match '^\s*#' -or $line -match '^\s*$') { continue }
    $f = $line -split '\s+'
    if ($f.Count -ge 3) { $base[$f[0]] = @{ C = [double]$f[1]; Native = [double]$f[2] } }
}
foreach ($r in $results) {
    if (-not $base.ContainsKey($r.Crate)) { continue }
    $b = $base[$r.Crate]
    Say ($r.C -le $b.C * $Tolerance) ("$($r.Crate) : karat build {0:N0}ms, baseline {1:N0}ms" -f $r.C, $b.C)
    Say ($r.Native -le $b.Native * $Tolerance) ("$($r.Crate) : karat native {0:N0}ms, baseline {1:N0}ms" -f $r.Native, $b.Native)
}

if ($script:bad -ne 0) {
    Write-Host "$script:bad check(s) failed"
    exit 1
}
Write-Host 'bench: both engines agree, and neither regressed past the baseline'
exit 0
