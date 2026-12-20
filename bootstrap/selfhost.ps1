# The sixth gate: Karat compiles Karat.
#
# Gate 5 (proofs.ps1) says the emitted C means what the interpreter means. This gate says the
# compiler written in Karat is a compiler: `karat build bootstrap/karatc` produces a `karatc`
# binary from the Rust backend (stage 1), stage 1 compiles `bootstrap/karatc/src/main.krt` into
# C, `cc` turns that into stage 2, and stage 2 compiles the same source again. If the two C
# files are byte-identical the compiler has reached a fixpoint: the tool that compiles Karat is
# itself compiled by Karat, and recompiling it changes nothing.
#
# Four things are checked, and each one fails the gate on its own:
#   1. the checked-in `krt_runtime.h` is what `karat build --emit-runtime` writes today;
#   2. stage 1 exits 0 on its own source with no diagnostic on stderr;
#   3. `stage1.c` == `stage2.c`, byte for byte;
#   4. every `tests/*.krt` compiled by stage 2, run, prints exactly `tests/*.expected`.
#
#   pwsh bootstrap/selfhost.ps1            # the gate
#   pwsh bootstrap/selfhost.ps1 -Keep      # keep the generated C and binaries
#
# Exit 0 only when all four hold.

[CmdletBinding()]
param(
    [switch]$Keep,
    [string]$Cc = "cc"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root "tools/karat/target/release/karat.exe"
$crate = Join-Path $root "bootstrap/karatc"
$src = Join-Path $crate "src/main.krt"
$work = Join-Path $crate "target/selfhost"

$fail = 0
function Bad($msg) { Write-Host "  FAIL  $msg" -ForegroundColor Red; $script:fail++ }
function Ok($msg) { Write-Host "  ok    $msg" -ForegroundColor Green }
function Size($p) { (Get-Item $p).Length }

if (-not (Test-Path $karat)) { throw "no karat binary at $karat - run: cd tools/karat; cargo build --release -j4" }
if (-not (Test-Path $work)) { New-Item -ItemType Directory -Path $work | Out-Null }

Write-Host ""
Write-Host "== 1. the runtime header is the one the backend emits today" -ForegroundColor Cyan
$fresh = Join-Path $work "krt_runtime.h"
& $karat build --emit-runtime $fresh > $null
if ($LASTEXITCODE -ne 0) { Bad "karat build --emit-runtime exited $LASTEXITCODE" }
else {
    $a = (Get-FileHash (Join-Path $crate "krt_runtime.h")).Hash
    $b = (Get-FileHash $fresh).Hash
    if ($a -ne $b) { Bad "bootstrap/karatc/krt_runtime.h has drifted from karat build --emit-runtime" }
    else { Ok ("krt_runtime.h matches, " + (Size $fresh) + " bytes") }
}

Write-Host ""
Write-Host "== 2. stage 1: the Rust backend builds the Karat compiler" -ForegroundColor Cyan
$out = & $karat build $crate 2>&1
if ($LASTEXITCODE -ne 0) { Bad "karat build bootstrap/karatc exited $LASTEXITCODE"; $out | Select-Object -Last 6 }
$stage1c = Join-Path $crate "target/c/karatc.exe"
if (-not (Test-Path $stage1c)) { Bad "no stage-1 compiler at $stage1c"; exit 1 }
Ok ("stage 1 built, " + (Size $stage1c) + " bytes")

Write-Host ""
Write-Host "== 3. stage 1 compiles its own source" -ForegroundColor Cyan
$c1 = Join-Path $work "stage1.c"
$e1 = Join-Path $work "stage1.err"
$null = & $stage1c $src 1> $c1 2> $e1
$rc = $LASTEXITCODE
if ($rc -ne 0) { Bad "stage 1 exited $rc on its own source"; Get-Content $e1 | Select-Object -First 6 }
if ((Size $e1) -ne 0) { Bad "stage 1 wrote diagnostics:"; Get-Content $e1 | Select-Object -First 6 }
else { Ok ("stage1.c emitted, " + (Size $c1) + " bytes, stderr empty") }

Write-Host ""
Write-Host "== 4. stage 2: cc compiles stage1.c, stage 2 compiles the same source" -ForegroundColor Cyan
$exe2 = Join-Path $work "stage2.exe"
& $Cc -std=c11 -O2 -I $crate $c1 -o $exe2 2>&1 | Select-Object -First 8
if ($LASTEXITCODE -ne 0) { Bad "$Cc refused stage1.c"; exit 1 }
Ok ("stage 2 built, " + (Size $exe2) + " bytes")
$c2 = Join-Path $work "stage2.c"
$e2 = Join-Path $work "stage2.err"
$null = & $exe2 $src 1> $c2 2> $e2
$rc = $LASTEXITCODE
if ($rc -ne 0) { Bad "stage 2 exited $rc on its own source"; Get-Content $e2 | Select-Object -First 6 }
if ((Size $e2) -ne 0) { Bad "stage 2 wrote diagnostics:"; Get-Content $e2 | Select-Object -First 6 }

$h1 = (Get-FileHash $c1).Hash
$h2 = (Get-FileHash $c2).Hash
if ($h1 -ne $h2) {
    Bad ("fixpoint broken: stage1.c " + (Size $c1) + " bytes, stage2.c " + (Size $c2) + " bytes")
}
else { Ok ("fixpoint: stage2.c is stage1.c, byte for byte (" + $h1.Substring(0,16) + ")") }

Write-Host ""
Write-Host "== 5. stage 2 compiles the test programs, and they print what they should" -ForegroundColor Cyan
$tests = @(Get-ChildItem (Join-Path $crate "tests") -Filter *.krt | Sort-Object Name)
$pass = 0
foreach ($t in $tests) {
    $name = [IO.Path]::GetFileNameWithoutExtension($t.Name)
    $c = Join-Path $work ($name + ".c")
    $err = Join-Path $work ($name + ".err")
    $null = & $exe2 $t.FullName 1> $c 2> $err
    if ($LASTEXITCODE -ne 0 -or (Size $err) -ne 0) {
        Bad ($name + ".krt: karatc exited " + $LASTEXITCODE + ", " + (Size $err) + " bytes on stderr")
        Get-Content $err | Select-Object -First 4
        continue
    }
    $exe = Join-Path $work ($name + ".exe")
    & $Cc -std=c11 -O2 -I $crate $c 2>&1 -o $exe | Select-Object -First 6
    if ($LASTEXITCODE -ne 0) { Bad ($name + ".c: " + $Cc + " refused it"); continue }
    $got = (& $exe) -join "`n"
    $wantPath = Join-Path $crate ("tests/" + $name + ".expected")
    if (-not (Test-Path $wantPath)) { Bad ($name + ": no tests/" + $name + ".expected"); continue }
    $want = ((Get-Content $wantPath) -join "`n").TrimEnd()
    if ($got.TrimEnd() -ne $want) {
        Write-Host ("        " + $name + " printed:") -ForegroundColor DarkGray
        $got -split "`n" | ForEach-Object { Write-Host ("          " + $_) -ForegroundColor DarkGray }
        Bad ($name + ": output differs from " + $name + ".expected")
    }
    else { Ok ($name + ": " + (($want -split "`n") -join " / ")); $pass++ }
}

Write-Host ""
if ($fail -eq 0) {
    Write-Host ("selfhost: fixpoint reached, " + $pass + "/" + $tests.Count + " test programs agree with their .expected") -ForegroundColor Green
    if (-not $Keep) { Get-ChildItem $work -File | Where-Object { $_.Name -ne 'krt_runtime.h' } | Remove-Item }
    exit 0
}
Write-Host ("selfhost: " + $fail + " failure(s) - the compiler written in Karat is not yet a compiler") -ForegroundColor Red
exit 1
