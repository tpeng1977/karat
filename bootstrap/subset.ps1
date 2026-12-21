# language: PowerShell
# Gate 13: the subset — which crates in this repository `karatc` accepts, and whether the binary
# its C becomes prints what `karat run` prints.
#
# The other gates ask whether the compiler reproduces itself. This one asks the question a user
# asks: can the compiler in `bootstrap/karatc` build the programs in `examples/`? For every crate
# it lists, gate 13 assembles the unit (dependencies first, root last), runs `karatc` over it,
# hands the C to `cc`, runs the binary, and compares its stdout with `karat run`'s, byte for byte
# after the wall-clock numbers are masked.
#
# A crate that is *not* in the table is refused by name, with the reason it is refused, so the
# boundary is a row in a script and not a sentence in a document (`12 § 8.8`, `14 § coverage`).
#
# Usage: pwsh bootstrap/subset.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools/karat/target/release/karat.exe'
$karatc = Join-Path $root 'bootstrap/karatc/target/c/karatc.exe'
$cc = Get-Command cc -ErrorAction SilentlyContinue

$bad = 0
function Say($ok, $msg) {
    if ($ok) { Write-Host "  ok   $msg" } else { Write-Host "  FAIL $msg"; $script:bad++ }
}

if (-not (Test-Path $karat)) { Write-Host "subset: no karat at $karat"; exit 1 }
if ($null -eq $cc) { Write-Host "subset: no cc on PATH"; exit 1 }

# The compiler under test is the one the Rust backend builds, exactly as gate 12 does, so this
# gate measures the source in `bootstrap/karatc/src/main.krt` and not a stale binary.
Write-Host "== 0. build karatc (the compiler whose subset this measures)"
$log = Join-Path ([IO.Path]::GetTempPath()) 'karat-subset-build.log'
& $karat build (Join-Path $root 'bootstrap/karatc') *> $log
Say ($LASTEXITCODE -eq 0 -and (Test-Path $karatc)) "karatc built"

$work = Join-Path ([IO.Path]::GetTempPath()) ("karat-subset-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

# Each case: the unit in dependency order (root last) and the arguments the demo needs.
# `vendor/math` is a real crate with real bodies; `vendor/core`, `vendor/net` and `vendor/ui` are
# declarations only (`09 § 10`), so a crate that calls one of them cannot be compiled to C at all
# — the window host and the OS calls live in the evaluator (`11`, `12 § 4`).
$cases = @(
    @{ name = 'index';    files = @('examples/index/src/main.krt');                                  args = @() }
    @{ name = 'cli-demo'; files = @('examples/cli-demo/src/main.krt');                              args = @() }
)

# Crates the `c` backend accepts but the compiler in `bootstrap/karatc` does not — yet. The gate
# still measures them, on the engine that does accept them: `karat build` must produce a binary
# whose stdout is `karat run`'s, line for line. A crate on this list is a promise with a date on
# it, and its reason says what `karatc` would have to learn (`12 § 8.8`).
$built = @(
    @{ name = 'physics';   why = 'karatc has no element type for `[Body]`, so `bodies[i].m` would be read as an `i64` (`12 § 8.21`)' }
    @{ name = 'http-demo'; why = 'karatc does not lower `str.split` yet (`12 § 8.22`)' }
)

# Crates this compiler refuses, and the reason a reader can check. Each reason names the construct
# and the section of `docs/12` that explains why it is where it is.
$refused = @(
    @{ name = 'raytracer';   why = '`Color` and `App` come from `vendor/ui`, which declares names and has no bodies (`09 § 10`)' }
    @{ name = 'gui-demo';    why = '`Canvas::circle(..)`: the window host is the evaluator (`12 § 4`)' }
    @{ name = 'accel';       why = '`par_run`/`gpu_run`: the device path emits unchecked arithmetic and has no interpreter to agree with (`12 § 9`)' }
    @{ name = 'compute';     why = '`par_run`/`gpu_run`: same device path (`12 § 9`)' }
    @{ name = 'hello-os';    why = '`vendor/core` declares the OS entry points and has no bodies (`09 § 10`)' }
    @{ name = 'net-service'; why = '`vendor/net` declares the socket and has no bodies (`09 § 10`)' }
    @{ name = 'gpu-kernel';  why = 'a `gpu_run` kernel is device code, not host code (`12 § 9`)' }
    @{ name = 'gui-app';     why = '`vendor/ui` declares the widget tree and has no bodies (`09 § 10`)' }
)

$passed = 0
foreach ($case in $cases) {
    $name = $case.name
    $unit = @($case.files | ForEach-Object { Join-Path $root $_ })
    $c = Join-Path $work "$name.c"
    $exe = Join-Path $work "$name.exe"

    Write-Host "== $name"
    $p = Start-Process -FilePath $karatc -ArgumentList $unit -RedirectStandardOutput $c `
        -RedirectStandardError "$c.err" -NoNewWindow -PassThru
    $p.WaitForExit()
    $err = (Get-Content "$c.err" -ErrorAction SilentlyContinue | Select-Object -First 3) -join '; '
    Say ($p.ExitCode -eq 0) "karatc emitted $(if (Test-Path $c) { (Get-Item $c).Length } else { 0 }) bytes of C$(if ($err) { " — $err" })"
    if ($p.ExitCode -ne 0) { continue }

    & $cc -std=c11 -O2 -I (Join-Path $root 'bootstrap/karatc') $c -o $exe 2> "$c.ccerr" | Out-Null
    $ccErr = (Get-Content "$c.ccerr" -ErrorAction SilentlyContinue | Select-Object -First 2) -join '; '
    Say ($LASTEXITCODE -eq 0 -and (Test-Path $exe)) "cc built the binary$(if ($ccErr) { " — $ccErr" })"
    if ($LASTEXITCODE -ne 0) { continue }

    $mineOut = Join-Path $work "$name.mine.txt"
    $ranOut = Join-Path $work "$name.run.txt"
    $p = Start-Process -FilePath $exe -ArgumentList $case.args -RedirectStandardOutput $mineOut `
        -RedirectStandardError (Join-Path $work "$name.mine.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeMine = $p.ExitCode
    $p = Start-Process -FilePath $karat -ArgumentList (@('run', (Join-Path $root "examples/$name")) + $case.args) `
        -RedirectStandardOutput $ranOut -RedirectStandardError (Join-Path $work "$name.run.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeRun = $p.ExitCode

    # The three numbers in `cli-demo` that are wall-clock cannot be equal in two engines, and the
    # baseline in this repository says so for the `c` backend too. Everything else must be equal,
    # including the width of every column, or the difference is a bug and not a timing.
    $mine = [regex]::Replace([IO.File]::ReadAllText($mineOut), '\d+ ms', '<ms>')
    $ran = [regex]::Replace([IO.File]::ReadAllText($ranOut), '\d+ ms', '<ms>')
    Say ($codeMine -eq $codeRun) "same exit status ($codeMine)"
    Say ($mine -ceq $ran) "same stdout, $(($ran -split "`n").Count) lines"
    if ($mine -cne $ran) {
        $a = $mine -split "`r?`n"; $b = $ran -split "`r?`n"
        $shown = 0
        for ($i = 0; $i -lt [Math]::Max($a.Count, $b.Count) -and $shown -lt 3; $i++) {
            if ($a[$i] -cne $b[$i]) {
                Write-Host "       line $($i + 1)"
                Write-Host "         karatc: $($a[$i])"
                Write-Host "         run   : $($b[$i])"
                $shown++
            }
        }
    }
    if ($mine -ceq $ran -and $codeMine -eq $codeRun) { $passed++ }
}

Write-Host ""
Write-Host "== the crates the `c` backend builds and karatc does not, yet"
$builtOk = 0
foreach ($b in $built) {
    $name = $b.name
    $crate = Join-Path $root "examples/$name"
    $log = Join-Path $work "$name.build.log"
    & $karat build $crate *> $log
    $ok = $LASTEXITCODE -eq 0
    Say $ok "karat build $name$(if (-not $ok) { ' — ' + (((Get-Content $log) | Select-String 'error' | Select-Object -First 1)) })"
    if (-not $ok) { continue }

    $exe = Join-Path $crate "target/c/$name.exe"
    $mineOut = Join-Path $work "$name.cbuild.txt"
    $ranOut = Join-Path $work "$name.run2.txt"
    $p = Start-Process -FilePath $exe -RedirectStandardOutput $mineOut `
        -RedirectStandardError (Join-Path $work "$name.cbuild.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeMine = $p.ExitCode
    $p = Start-Process -FilePath $karat -ArgumentList @('run', $crate) `
        -RedirectStandardOutput $ranOut -RedirectStandardError (Join-Path $work "$name.run2.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeRun = $p.ExitCode

    $mine = [regex]::Replace([IO.File]::ReadAllText($mineOut), '\d+(\.\d+)? ms', '<ms>')
    $ran = [regex]::Replace([IO.File]::ReadAllText($ranOut), '\d+(\.\d+)? ms', '<ms>')
    Say ($codeMine -eq $codeRun) "${name}: same exit status ($codeMine)"
    Say ($mine -ceq $ran) "${name}: same stdout, $(($ran -split "`n").Count) lines"
    if ($mine -cne $ran) {
        $a = $mine -split "`r?`n"; $b2 = $ran -split "`r?`n"
        $shown = 0
        for ($i = 0; $i -lt [Math]::Max($a.Count, $b2.Count) -and $shown -lt 3; $i++) {
            if ($a[$i] -cne $b2[$i]) {
                Write-Host "       line $($i + 1)"
                Write-Host "         c    : $($a[$i])"
                Write-Host "         run  : $($b2[$i])"
                $shown++
            }
        }
    }
    if ($mine -ceq $ran -and $codeMine -eq $codeRun) { $builtOk++ }
}

Write-Host ""
Write-Host "== the crates this compiler refuses, and why"
foreach ($r in $refused) {
    $f = Join-Path $root "examples/$($r.name)/src/main.krt"
    if (-not (Test-Path $f)) { continue }
    $p = Start-Process -FilePath $karatc -ArgumentList @($f) -RedirectStandardOutput (Join-Path $work 'x.c') `
        -RedirectStandardError (Join-Path $work 'x.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say ($p.ExitCode -ne 0) "$($r.name) is refused — $($r.why)"
}

Write-Host ""
if ($bad -eq 0) {
    Write-Host "subset: $passed/$(($cases).Count) crates compiled by karatc and identical to karat run," `
        "$builtOk/$(($built).Count) built by the c backend and identical to karat run," `
        "and $(($refused).Count) refused by name"
    exit 0
}
Write-Host "subset: $bad failure(s)"
exit 1
