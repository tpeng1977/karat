# tests/proofs.ps1 — audit the `c` backend's range proofs (`docs/12 § 8`).
#
# The backend drops an overflow check when it can prove the result fits in `i64`. A proof that
# is wrong does not fail a build: it produces a program that wraps silently, which is the one
# failure this repository cannot afford. So the proof gets its own gate, and the gate does not
# read the analysis — it runs the emitted machine code under a compiler that traps on every
# signed overflow (`-ftrapv`), which is an opinion independent of ours.
#
#   A. every crate the backend accepts: `-ftrapv` build runs clean and prints what `karat run`
#      prints (timings normalised), so no elided operation overflowed on the exercised path;
#   B. random programs: interpreted and compiled-agree, or both fail. A silent wrap shows up as
#      "interpreter said overflow, binary said a number", which is exactly the bug to catch;
#   C. shapes that must trap: the proof must not have eaten a check that was doing work.
#
# Exit 0 iff every case agrees. Usage:  pwsh tests/proofs.ps1 [-Fuzz 40] [-Seed 20261220]

param([int]$Fuzz = 40, [int]$Seed = 20261220)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools\karat\target\release\karat.exe'
$cc = 'gcc'
$work = Join-Path $env:TEMP ('karat-proofs-' + $PID)
New-Item -ItemType Directory -Force -Path $work | Out-Null

if (-not (Test-Path $karat)) {
    Write-Host "error: $karat is missing; build it with: cd tools/karat; cargo build --release -j4"
    exit 2
}

$script:failures = New-Object System.Collections.Generic.List[string]
$script:cases = 0

function Normalize([string[]]$lines) {
    # Timing is measurement, not output. So is the device name: it is a property of the machine
    # (`12 § 9`), and the interpreter reports "none (interpreter)" on purpose — the comparison
    # that matters is the numbers above and below it.
    $lines |
        ForEach-Object { $_ -replace '\b\d+ ms\b', 'MS' } |
        ForEach-Object { $_ -replace '^device\s+.*$', 'device   DEVICE' } |
        Where-Object { $_ -ne '' }
}

function Compare-Two([string]$label, [string[]]$interp, [string[]]$native, [int]$interpCode, [int]$nativeCode) {
    $script:cases++
    $bothFailed = ($interpCode -ne 0) -and ($nativeCode -ne 0)
    if ($bothFailed) { return }
    if ($interpCode -ne 0) {
        $script:failures.Add("$label : interpreter failed (exit $interpCode), binary did not (exit $nativeCode)")
        return
    }
    if ($nativeCode -ne 0) {
        $script:failures.Add("$label : binary failed (exit $nativeCode) where the interpreter succeeded")
        return
    }
    $a = Normalize $interp
    $b = Normalize $native
    $d = Compare-Object $a $b
    if ($d) {
        $script:failures.Add("$label : output differs on $($d.Count) line(s): " + (($d | ForEach-Object { $_.SideIndicator + $_.InputObject }) -join ' | '))
    }
}

function Emit-C([string]$crate) {
    $out = & $karat build $crate --emit c 2>&1
    $code = $LASTEXITCODE
    $line = $out | Select-String 'arithmetic:'
    if ($code -ne 0) {
        # Either a named refusal (`E-0001`) or a parse outside the subset docs/12 § 2 covers.
        # Both mean "this crate has no emitted C to audit", not "a proof failed".
        $why = ($out | Select-String 'error' | Select-Object -First 1)
        return @{ refused = $true; text = if ($why) { $why.Line.Trim() } else { 'refused' }; arith = $null }
    }
    return @{ refused = $false; text = $null; arith = if ($line) { $line.Line.Trim() } else { '' } }
}

# ---------------------------------------------------------------- A. the real crates
$crates = @()
$crates += Get-ChildItem (Join-Path $root 'examples') -Directory | ForEach-Object { $_.FullName }
$crates += Join-Path $root 'bootstrap\lexer'

$accepted = 0
foreach ($crate in $crates) {
    $name = Split-Path -Leaf $crate
    $e = Emit-C $crate
    if ($e.refused) { Write-Host ("  skip  {0,-12} refused by the backend" -f $name); continue }
    $cpath = Join-Path $crate "target\c\$name.c"
    if (-not (Test-Path $cpath)) { $script:failures.Add("$name : --emit c wrote no $cpath"); continue }
    $trap = Join-Path $work "$name-trap.exe"
    # A crate that draws names two libraries no other crate names (`12 § 8.23`); the C carries
    # `#define KRT_UI 1`, so the gate asks the same question of the same file and links what
    # `karat build` links. Anything else would be auditing a program nobody builds.
    $libs = @()
    $nativeArgs = @()
    $interpArgs = @()
    # The socket runtime is emitted with every crate and reaches `ws2_32` (`12 § 8.81`), so a hand
    # build names it exactly as `karat build` does — the audit has to link what the shipped binary
    # links, or it is auditing a program nobody builds.
    if ($env:OS -eq 'Windows_NT') { $libs += '-lws2_32' }
    if ((Get-Content $cpath -TotalCount 2) -match 'KRT_UI') {
        $libs += @('-lgdi32', '-luser32')
        # A drawing crate must not open a window inside a gate, and `--frames` alone does not
        # make it offscreen: `--shot` does (`12 § 8.23`). gui-demo has no product but its pixels,
        # so both engines write three frames into the same directory and the stdout that names
        # them must match; raytracer's product is the PPM on stdout, so both sides print 379 KB
        # of pixels and the comparison is over the image, not over a blank frame.
        if ($name -eq 'raytracer') {
            # width, height, samples, mode: the four arguments `main` reads, with `ppm` last so
            # the program prints the image instead of opening a window (`12 § 8.23`).
            $nativeArgs = @('96', '54', '1', 'ppm')
            $interpArgs = @('--') + $nativeArgs
        } else {
            $shut = Join-Path $work 'shots'
            Remove-Item -LiteralPath $shut -Recurse -Force -ErrorAction SilentlyContinue
            $nativeArgs = @('--frames', '3', '--shot', $shut, '--every', '1')
            $interpArgs = @('--frames', '3', '--shot', $shut, '--every', '1')
        }
    }
    & $cc -std=c11 -O2 -ftrapv -o $trap $cpath @libs 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { $script:failures.Add("$name : cc -ftrapv failed to build the emitted C"); continue }
    $native = & $trap @nativeArgs 2>&1
    $nativeCode = $LASTEXITCODE
    $interp = & $karat run $crate @interpArgs 2>&1
    $interpCode = $LASTEXITCODE
    Compare-Two "$name (-ftrapv)" $interp $native $interpCode $nativeCode
    $accepted++
    Write-Host ("  ok    {0,-12} {1}" -f $name, $e.arith)
}

# ------------------------------------------------ A2. the engines agree with each other
# `examples/accel` prints the same sum from one core, from every core and from the device, and
# says `MISMATCH` when they differ. This is not a proof about the device — nothing can be, the
# device has no trap to check against (`12 § 9`) — it is the check that the *decomposition*
# `par_run`/`gpu_run` share with the interpreter is the one the sequential loop used. The
# shapes include the three that break a naive split: an empty range, more chunks than elements,
# a chunk count that does not divide the span, and 40,000 chunks — more than one grid slot on any device, which exercises the kernel stride.
$accel = Join-Path $root 'examples\accel'
$accelExe = Join-Path $accel 'target\c\accel.exe'
$b = & $karat build $accel 2>&1
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $accelExe)) {
    $script:failures.Add("accel : could not build the engines demo")
} else {
    foreach ($shape in @('0 5', '1 5', '3 10', '1000 7', '200000 1024', '200000 40000')) {
        $out = & $accelExe $shape.Split(' ') 2>&1
        $code = $LASTEXITCODE
        $script:cases++
        if ($code -ne 0) { $script:failures.Add("accel ($shape) : exit $code"); continue }
        if ($out -match 'MISMATCH') {
            $script:failures.Add("accel ($shape) : " + (($out | Select-String 'MISMATCH').Line.Trim() -join ' | '))
            continue
        }
        $nums = ($out | Select-String -Pattern '^(seq|par|gpu)\s+(\d+)$') | ForEach-Object { $_.Matches[0].Groups[2].Value }
        if ($nums.Count -ne 3 -or ($nums | Select-Object -Unique).Count -ne 1) {
            $script:failures.Add("accel ($shape) : three engines, not one answer: $($nums -join ' ')")
        }
    }
    $accepted++
    Write-Host "  ok    accel        one answer from one core, from every core and from the device (6 shapes)"
}

# The lexer is the one crate whose output is checkable against a second front end as well.
$lexerTrap = Join-Path $work 'lexer-trap.exe'
$lexerC = Join-Path $root 'bootstrap\lexer\target\c\lexer.c'
if (Test-Path $lexerTrap) {
    $mismatch = 0
    $files = Get-ChildItem (Join-Path $root 'examples'), (Join-Path $root 'vendor'), (Join-Path $root 'bootstrap') -Recurse -Filter *.krt
    foreach ($f in $files) {
        $a = (& $lexerTrap $f.FullName 2>&1 | Select-Object -First 1)
        $b = (& $karat tokens $f.FullName 2>&1 | Select-Object -First 1)
        if ($a -ne $b) { $mismatch++; $script:failures.Add("census: $($f.Name) : '$a' vs '$b'") }
    }
    $script:cases++
    Write-Host ("  ok    lexer -ftrapv census over {0} file(s), {1} mismatch(es)" -f $files.Count, $mismatch)
}

# ---------------------------------------------------------------- B. random programs
function Rand-Int([int]$lo, [int]$hi) { Get-Random -Minimum $lo -Maximum ($hi + 1) }

function Rand-Expr([string[]]$vars) {
    $pick = Rand-Int 0 9
    if ($pick -lt 4) { return [string](Rand-Int 0 9) }
    if ($pick -lt 7) { return ($vars | Get-Random) }
    $op = @('+', '-', '*', '/', '%') | Get-Random
    $a = Rand-Expr $vars
    $b = Rand-Expr $vars
    if ($op -eq '/' -or $op -eq '%') { $b = [string](Rand-Int 1 9) }
    return "($a $op $b)"
}

function New-Program([int]$id) {
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add("fn calc(p: i64, q: i64) -> i64 {")
    $vars = New-Object System.Collections.Generic.List[string]
    $nv = Rand-Int 2 3
    # Every fourth program starts at magnitudes that sit one step from the `i64` edge, so the
    # `fits_i64` boundary is exercised rather than only small numbers.
    $big = ($id % 4) -eq 0
    $bigInit = @('4611686018427387904', '-4611686018427387904', '9223372036854775807', '-9223372036854775807', '3037000499')
    for ($i = 0; $i -lt $nv; $i++) {
        $n = "v$i"
        $init = if ($big) {
            if ((Rand-Int 0 2) -eq 0) { $bigInit | Get-Random } else { "(p % $(Rand-Int 1 50))" }
        } elseif ((Rand-Int 0 1) -eq 0) { [string](Rand-Int 0 20) } else { "(p % $(Rand-Int 1 50))" }
        $lines.Add("    let mut $n = $init;")
        $vars.Add($n)
    }
    $body = Rand-Int 1 3
    for ($i = 0; $i -lt $body; $i++) {
        $t = Rand-Int 0 7
        switch ($t) {
            0 { $lines.Add("    $($vars | Get-Random) = " + (Rand-Expr $vars) + ";") }
            1 {
                $v = $vars | Get-Random
                $lines.Add("    if $v < $(Rand-Int 0 15) {")
                $lines.Add("        $v = " + (Rand-Expr $vars) + ";")
                $lines.Add("    } else {")
                $lines.Add("        $v = " + (Rand-Expr $vars) + ";")
                $lines.Add("    }")
            }
            2 {
                $n = Rand-Int 1 6
                $acc = $vars | Get-Random
                $lines.Add("    let mut i$i = 0;")
                $lines.Add("    while i$i < $n invariant { i$i >= 0 && i$i <= $n } {")
                $lines.Add("        $acc = $acc + i$i;")
                $lines.Add("        i$i = i$i + 1;")
                $lines.Add("    }")
            }
            3 {
                $n = Rand-Int 1 5
                $acc = $vars | Get-Random
                $lines.Add("    for j$i in 0..=$n {")
                $lines.Add("        $acc = $acc + j$i;")
                $lines.Add("    }")
            }
            4 {
                $v = $vars | Get-Random
                $lines.Add("    $v = ($v * $(Rand-Int 2 9)) % $(Rand-Int 10 1000);")
            }
            5 {
                # Shadowing: the inner bound must not survive the block.
                $v = $vars | Get-Random
                $lines.Add("    {")
                $lines.Add("        let $v = $(Rand-Int 0 5);")
                $lines.Add("        println!(`"{}$v`", $v);")
                $lines.Add("    }")
            }
            6 {
                # A bound earned by the loop test, discarded by `break`.
                $acc = $vars | Get-Random
                $stop = Rand-Int 1 3
                $lines.Add("    let mut b$i = 0;")
                $lines.Add("    while b$i < 10 {")
                $lines.Add("        if b$i == $stop { break; }")
                $lines.Add("        $acc = $acc + b$i;")
                $lines.Add("        b$i = b$i + 1;")
                $lines.Add("    }")
            }
            7 {
                # A cast narrows, and the narrowed value is then used arithmetically.
                $v = $vars | Get-Random
                $w = @('u8', 'i32') | Get-Random
                $lines.Add("    $v = ($v as $w) as i64;")
            }
        }
    }
    $sum = ($vars | ForEach-Object { $_ }) -join ' + '
    $lines.Add("    $sum")
    $lines.Add("}")
    $lines.Add("")
    $lines.Add("fn main() {")
    # The two calls are bound to locals first, on purpose: a `println!` whose arguments both call
    # a function that prints is the one documented place where the interpreter and the emitted C
    # order output differently (`docs/12 § 6`), and that ambiguity would show up here as a
    # difference the audit cannot attribute to a proof.
    $lines.Add("    let a = calc($(Rand-Int 0 30), $(Rand-Int 1 40));")
    $lines.Add("    let b = calc($(Rand-Int 31 60), $(Rand-Int 41 80));")
    $lines.Add("    println!(`"{} {}`", a, b);")
    $lines.Add("}")
    return ($lines -join "`n")
}

Get-Random -SetSeed $Seed | Out-Null
for ($k = 1; $k -le $Fuzz; $k++) {
    $dir = Join-Path $work ("fuzz{0:D3}" -f $k)
    New-Item -ItemType Directory -Force -Path (Join-Path $dir 'src') | Out-Null
    Set-Content (Join-Path $dir 'Karat.toml') "[package]`nname = `"fuzz$k`"`nversion = `"0.1.0`"`nedition = `"2027`"`nmode = `"safety`"`n`n[lib]`ncrate-type = [`"bin`"]`n" -NoNewline
    $src = New-Program $k
    Set-Content (Join-Path $dir 'src\main.krt') $src -NoNewline

    $b = & $karat build $dir 2>&1
    if ($LASTEXITCODE -ne 0) {
        # A generated program the backend refuses is a generator bug, not a proof bug; say so.
        $script:failures.Add("fuzz$k : backend refused a generated program: " + (($b | Select-String 'error') | Select-Object -First 1).Line)
        continue
    }
    $exe = Join-Path $dir ("target\c\fuzz$k.exe")
    $cfile = Join-Path $dir ("target\c\fuzz$k.c")
    $trap = Join-Path $work "fuzz$k.exe"
    & $cc -std=c11 -O2 -ftrapv -o $trap $cfile 2>&1 | Out-Null
    $interp = & $karat run $dir 2>&1
    $interpCode = $LASTEXITCODE
    $native = & $trap 2>&1
    $nativeCode = $LASTEXITCODE
    Compare-Two "fuzz$k" $interp $native $interpCode $nativeCode
}

# ---------------------------------------------------------------- C. named shapes
# One case per rule the analysis claims. `trap` means both runtimes must fail; `agree` means
# they must print the same thing, whatever that is. Each case is also rebuilt with `-ftrapv`, so
# a silently wrapped elided check shows up as a trap the interpreter never reported.
function New-Case([string]$name, [string]$body, [string]$expect, [string]$prelude = '') {
    $dir = Join-Path $work $name
    New-Item -ItemType Directory -Force -Path (Join-Path $dir 'src') | Out-Null
    Set-Content (Join-Path $dir 'Karat.toml') "[package]`nname = `"$name`"`nversion = `"0.1.0`"`nedition = `"2027`"`nmode = `"safety`"`n`n[lib]`ncrate-type = [`"bin`"]`n" -NoNewline
    $top = if ($prelude) { "$prelude`n" } else { '' }
    Set-Content (Join-Path $dir 'src\main.krt') ("$top" + "fn main() {`n$body`n}") -NoNewline
    $b = & $karat build $dir 2>&1
    if ($LASTEXITCODE -ne 0) { $script:failures.Add("$name : build failed: " + (($b | Select-String 'error') | Select-Object -First 1).Line); return }
    $exe = Join-Path $dir ("target\c\$name.exe")
    $cfile = Join-Path $dir ("target\c\$name.c")
    $trap = Join-Path $work "$name-trap.exe"
    & $cc -std=c11 -O2 -ftrapv -o $trap $cfile 2>&1 | Out-Null

    $native = & $exe 2>&1; $code = $LASTEXITCODE
    $interp = & $karat run $dir 2>&1; $icode = $LASTEXITCODE
    $trapped = & $trap 2>&1; $tcode = $LASTEXITCODE

    $script:cases++
    if ($expect -eq 'trap') {
        if ($code -eq 0) { $script:failures.Add("$name : the binary did not trap") }
        if ($icode -eq 0) { $script:failures.Add("$name : the interpreter did not trap") }
        return
    }
    Compare-Two "$name" $interp $native $icode $code
    if ($tcode -ne 0 -and $code -eq 0) {
        $script:failures.Add("$name : -ftrapv trapped where the shipped binary wrapped silently")
    }
}

New-Case 'trap-add' @'
    let mut a = 9000000000000000000;
    a = a + a;
    println!("{}", a);
'@ 'trap'
New-Case 'trap-mul' @'
    let mut a = 4000000000;
    a = a * a;
    println!("{}", a);
'@ 'trap'
New-Case 'trap-div0' @'
    let mut d = 0;
    let mut a = 7;
    println!("{}", a / d);
'@ 'trap'
New-Case 'trap-rem0' @'
    let mut d = 0;
    let mut a = 7;
    println!("{}", a % d);
'@ 'trap'
New-Case 'trap-grow' @'
    let mut s = 1;
    let mut i = 0;
    while i < 200 invariant { i >= 0 } {
        s = s * 2;
        i = i + 1;
    }
    println!("{}", s);
'@ 'trap'
New-Case 'trap-param' @'
    println!("{}", big(3));
}

fn big(n: i64) -> i64 {
    let mut s = 1;
    let mut i = 0;
    while i < n {
        s = s * 1000000000000;
        i = i + 1;
    }
    s
'@ 'trap'
New-Case 'trap-early' @'
    let mut a = 9223372036854775807;
    println!("before");
    a = a + 1;
    println!("after {}", a);
'@ 'trap'

# The edge, one step at a time: MAX - 1 + 1 must be allowed, and the step after it must not.
New-Case 'edge-max' @'
    let mut a = 9223372036854775806;
    a = a + 1;
    println!("{}", a);
'@ 'agree'
New-Case 'edge-min' @'
    let mut a = -9223372036854775807;
    a = a - 1;
    println!("{}", a);
'@ 'agree'
New-Case 'edge-half' @'
    let mut a = 4611686018427387904;
    a = a * 2;
    println!("{}", a);
'@ 'trap'
New-Case 'edge-neg-half' @'
    let mut a = -4611686018427387904;
    a = a * 2;
    println!("{}", a);
'@ 'agree'
New-Case 'edge-min-div' @'
    let mut a = -9223372036854775807;
    a = a - 1;
    println!("{}", a / -1);
'@ 'trap'
New-Case 'edge-neg-mod' @'
    let mut a = 7;
    let mut d = -3;
    println!("{} {}", a / d, a % d);
'@ 'agree'
New-Case 'edge-cast' @'
    let mut a = 300;
    let mut b = a as u8;
    let mut c = b as i64;
    println!("{} {}", b, c);
'@ 'agree'
New-Case 'edge-cast-neg' @'
    let mut a = -1;
    let mut b = a as u8;
    println!("{}", b);
'@ 'agree'
New-Case 'shape-shadow' @'
    let mut x = 9000000000000000000;
    {
        let mut x = 3;
        x = x * 4;
        println!("inner {}", x);
    }
    println!("outer {}", x);
    x = x + x;
    println!("{}", x);
'@ 'trap'
New-Case 'shape-join' @'
    let mut v = 0;
    let mut t = 1;
    if t == 1 {
        v = 9000000000000000000;
    } else {
        v = 1;
    }
    v = v + v;
    println!("{}", v);
'@ 'trap'
New-Case 'shape-break' @'
    let mut i = 0;
    let mut s = 9223372036854775807;
    while i < 100 {
        if i == 2 {
            break;
        }
        s = s - 1;
        i = i + 1;
    }
    println!("{} {}", i, s);
'@ 'agree'
New-Case 'shape-for' @'
    let mut s = 0;
    for j in 0..=1000 {
        s = s + j;
    }
    println!("{}", s);
'@ 'agree'
New-Case 'shape-invariant' @'
    let mut s = 0;
    let mut i = 0;
    while i < 1000 invariant { 0 <= i && i <= 1000 } {
        s = s + i;
        i = i + 1;
    }
    println!("{}", s);
'@ 'agree'
New-Case 'shape-tight' @'
    let mut s = 9223372036854775807;
    let mut i = 0;
    while i < 3 invariant { i >= 0 } {
        s = s - 1;
        i = i + 1;
    }
    println!("{}", s);
'@ 'agree'

# ---------------------------------------------------------------- D. the trip-count rule
# `acc += i` is bounded by `n * |i|`, not by iterating the interval domain. Every case here is a
# place the rule must refuse to fire, plus two places it must.
New-Case 'trip-sum' @'
    let mut s = 0;
    let mut i = 0;
    while i < 100000000 {
        s = s + i;
        i = i + 1;
    }
    println!("{}", s);
'@ 'agree'
New-Case 'trip-sum-down' @'
    let mut s = 0;
    let mut i = 0;
    while i < 1000 {
        s = s - i;
        i = i + 1;
    }
    println!("{}", s);
'@ 'agree'
New-Case 'trip-big-step' @'
    let mut s = 0;
    let mut i = 0;
    while i < 1000000 {
        s = s + 9223372036854775807;
        i = i + 1;
    }
    println!("{}", s);
'@ 'trap'
New-Case 'trip-unstable' @'
    let mut i = 0;
    let mut s = 0;
    let mut k = 0;
    while i < 3 {
        k = k + 4611686018427387904;
        s = s + k;
        i = i + 1;
    }
    println!("{}", s);
'@ 'trap'
New-Case 'trip-double-write' @'
    let mut i = 0;
    let mut s = 0;
    while i < 4 {
        s = s + 9223372036854775807;
        i = i + 1;
        if i == 2 { i = i + 0; }
    }
    println!("{}", s);
'@ 'trap'
New-Case 'trip-self' @'
    let mut i = 0;
    let mut s = 1;
    while i < 100 {
        s = s + s;
        i = i + 1;
    }
    println!("{}", s);
'@ 'trap'
New-Case 'trip-edge' @'
    let mut i = 0;
    let mut s = 9223372036854775807;
    while i < 3 {
        s = s + 1;
        i = i + 1;
    }
    println!("{}", s);
'@ 'trap'

# ------------------------------------------- E. shifts, negation, `abs`: the wrapping edges
# None of these trap in either runtime, so `-ftrapv` cannot guard them — C says `<<` and unary
# `-` are undefined at exactly these inputs and no sanitizer complains, so the only witness is
# agreement between the two runtimes. If the backend ever emits `x << n` raw again, gcc is free
# to fold it to whatever it likes and these five cases are the alarm.
New-Case 'edge-shl-wrap' @'
    let a = 1;
    println!("{}", a << 63);
    println!("{}", a << 70);
    println!("{}", a << 62);
'@ 'agree'
New-Case 'edge-shr-arith' @'
    let a = 0 - 8;
    println!("{}", a >> 1);
    println!("{}", a >> 65);
    println!("{}", a >> 63);
'@ 'agree'
New-Case 'edge-neg-min' @'
    let m = 0 - 9223372036854775807 - 1;
    println!("{}", m);
    println!("{}", -m);
    println!("{}", 0 - m);
'@ 'agree'
New-Case 'edge-abs-min' @'
    let m = 0 - 9223372036854775807 - 1;
    println!("{}", m.abs());
    println!("{}", (0 - 7).abs());
'@ 'agree'
New-Case 'edge-shift-loop' @'
    let mut x = 1;
    let mut i = 0;
    while i < 5 {
        x = x << 40;
        i = i + 1;
    }
    println!("{}", x);
'@ 'agree'

# F. masks: `a & m` with `m >= 0` is in `[0, m]` (§ 8.2), which is what makes arithmetic after a
# mask provable. The rule is sound only for a non-negative mask, so both sides are named: the
# proved one must agree, and the one that must *not* be proved (`& -1`) must still trap.
New-Case 'mask-proved' @'
    let a = 0 - 123456789;
    let m = a & 1023;
    let mut s = 0;
    let mut i = 0;
    while i < 100 {
        s = s + m;
        i = i + 1;
    }
    println!("{}", m);
    println!("{}", s);
'@ 'agree'
New-Case 'mask-sign-extends' @'
    let big = 9223372036854775807;
    let keep = big & (0 - 1);
    println!("{}", keep);
    println!("{}", keep + keep);
'@ 'trap'
New-Case 'mask-not-negative' @'
    let big = 4000000000000000000;
    let x = big & 4294967295;
    println!("{}", x + x);
'@ 'agree'
New-Case 'shape-nested' @'
    let mut i = 0;
    let mut total = 0;
    while i < 1000 {
        let mut j = 0;
        while j < 1000 {
            total = total + j;
            j = j + 1;
        }
        i = i + 1;
    }
    println!("{}", total);
'@ 'agree'
New-Case 'shape-continue' @'
    let mut i = 0;
    let mut s = 0;
    while i < 300 {
        i = i + 1;
        if i % 7 == 0 { continue; }
        s = s + i;
    }
    println!("{} {}", s, i);
'@ 'agree'

# ---------------------------------------------------------------- D. index bounds
# An index is the second obligation the analysis discharges (`12 § 8.7`), and it is the one a
# *text* assertion has to carry: "it printed the right number" cannot tell a plain load from a
# checked load, and the whole question is which one the C contains.
function New-Index-Case([string]$name, [string]$body, [string]$mustMatch, [string]$mustNotMatch, [string]$expect) {
    $dir = Join-Path $work $name
    New-Item -ItemType Directory -Force -Path (Join-Path $dir 'src') | Out-Null
    Set-Content (Join-Path $dir 'Karat.toml') "[package]`nname = `"$name`"`nversion = `"0.1.0`"`nedition = `"2027`"`nmode = `"safety`"`n`n[lib]`ncrate-type = [`"bin`"]`n" -NoNewline
    Set-Content (Join-Path $dir 'src\main.krt') ("fn main() {`n$body`n}") -NoNewline
    $script:cases++
    $b = & $karat build $dir 2>&1
    if ($LASTEXITCODE -ne 0) { $script:failures.Add("$name : build failed: " + (($b | Select-String 'error') | Select-Object -First 1).Line); return }
    $cfile = Join-Path $dir ("target\c\$name.c")
    $exe = Join-Path $dir ("target\c\$name.exe")
    $c = Get-Content -Raw $cfile
    # Only the emitted functions matter: the runtime preamble contains these names on purpose,
    # and the task is to tell a plain load from a checked one *in the code the program became*.
    $boundary = $c.IndexOf("static int64_t fn_")
    if ($boundary -lt 0) { $boundary = $c.IndexOf("static void fn_") }
    if ($boundary -lt 0) { $script:failures.Add("$name : the C has no emitted functions to inspect"); return }
    $body = $c.Substring($boundary)
    if ($mustNotMatch -and ($body -match $mustNotMatch)) {
        $script:failures.Add("$name : the C still contains /$mustNotMatch/ where the proof should have removed it")
    }
    if ($mustMatch -and -not ($body -match $mustMatch)) {
        $script:failures.Add("$name : the C does not contain /$mustMatch/")
    }
    $icode = 0
    if ($expect -eq 'trap') {
        $out = & $karat run $dir 2>&1
        $icode = $LASTEXITCODE
        if ($icode -eq 0) { $script:failures.Add("$name : the interpreter read past the end without refusing") }
        & $exe > $null 2>&1
        $ncode = $LASTEXITCODE
        if ($ncode -eq 0) { $script:failures.Add("$name : the binary read past the end without refusing") }
        # The same fault must be the same diagnostic and the same status in both engines,
        # otherwise a script that checks `$?` sees the interpreter and the binary differently.
        if ($icode -ne $ncode) {
            $script:failures.Add("$name : the engines disagree on the trap's exit status ($icode vs $ncode)")
        }
        if ($icode -ne 70) { $script:failures.Add("$name : a bounds trap exited $icode, not 70") }
        if ("$out" -notmatch 'E-0700') {
            $script:failures.Add("$name : the interpreter's trap did not name E-0700")
        }
        $err = & $exe 2>&1 | Out-String
        if ($err -notmatch 'E-0700') {
            $script:failures.Add("$name : the binary's trap did not name E-0700")
        }
    }
}

New-Index-Case 'index-proved' @'
    let t = [10, 20, 30];
    let mut s = 0;
    for i in 0..len(t) {
        s = s + t[i];
    }
    println!("{}", s);
'@ '\[i[_0-9]*\]' 'krt_get_i64\(t_' 'agree'

New-Index-Case 'index-kept' @'
    let t = [10, 20, 30];
    let k = now_ms() % 3;
    println!("{}", t[k + 0]);
'@ 'krt_get_i64\(' '' 'agree'

New-Index-Case 'index-trap' @'
    let t = [10, 20, 30];
    let mut k = 7;
    println!("{}", t[k]);
'@ 'krt_get_i64\(' '' 'trap'

# The write side of the same obligation (§ 8.7): a proved store lowers to a plain `=`, a kept one
# to `krt_set_i64`, and a trap is the same code and the same status as a trap on a read.
New-Index-Case 'store-proved' @'
    let mut t = [1, 2, 3];
    let mut i = 0;
    while i < len(t) {
        t[i] = t[i] + 1;
        i = i + 1;
    }
    println!("{}", t[0] + t[1] + t[2]);
'@ '\*\(\(int64_t\*\)' 'krt_set_i64\(' 'agree'

New-Index-Case 'store-kept' @'
    let mut t = [1, 2, 3];
    let mut k = now_ms() % 3;
    k = k + 0;
    t[k] = 7;
    println!("{}", t[0] + t[1] + t[2]);
'@ 'krt_set_i64\(' '' 'agree'

New-Index-Case 'store-trap' @'
    let mut t = [1, 2, 3];
    let mut k = 9;
    t[k] = 7;
    println!("{}", t[0]);
'@ 'krt_set_i64\(' '' 'trap'

# The `assume` half lives in `examples/index` (an index the `req` bounds but the intervals do
# not), so the assertion is on the crate a reader can open, not on a fixture nobody sees.
$indexC = Join-Path $root 'examples\index\target\c\index.c'
$script:cases++
if (-not (Test-Path $indexC)) {
    $script:failures.Add('index-assume : examples/index has no emitted C; run the A section first')
} else {
    $bodyText = Get-Content -Raw $indexC
    $cut = $bodyText.IndexOf('static int64_t fn_')
    if ($cut -lt 0) { $cut = 0 }
    $bodyText = $bodyText.Substring($cut)
    if ($bodyText -notmatch 'krt_assume\(') {
        $script:failures.Add('index-assume : the C kept a check but handed the optimiser no proof')
    }
    if ($bodyText -notmatch 'krt_get_i64\(') {
        $script:failures.Add('index-assume : the C has no checked access, so nothing was kept')
    }
}

# ---------------------------------------------------------------- E. one vector, two answers
# `12 § 8.110` (the shrink methods) and `12 § 8.111` (argument order). Both were found by the
# same crate, and both belong to the class of defect that prints a plausible number instead of
# crashing: one engine is simply one step ahead of the other, and every number is a number some
# program could have produced. `agree` is the only assertion that catches that.
New-Case 'vec-order-slot' @'
    let mut v = [1, 2, 3];
    println!("{} {}", v.len(), v.pop());
    println!("{} {}", v.len(), v.pop());
    println!("{}", v.len());
'@ 'agree'
New-Case 'vec-order-args' @'
    let mut v = [1, 2, 3];
    println!("{}", mix(v.len(), v.pop()));
    println!("{}", v.len());
}

fn mix(a: i64, b: i64) -> i64 { a * 100 + b }
'@ 'agree'
New-Case 'vec-order-binop' @'
    let mut v = [1, 2, 3];
    println!("{}", v.len() * 10 + v.pop());
    println!("{}", v.len() * 10 + v.pop());
'@ 'agree'
New-Case 'vec-clear' @'
    let mut v = [4, 5, 6];
    v.clear();
    println!("{}", v.len());
    v.push(7);
    println!("{} {}", v.len(), v[0]);
'@ 'agree'
# The trap is an *index* obligation, so it is checked by the same helper that checks `a[i]`:
# E-0700 in both engines, the same status, and a `krt_arr_pop` in the code the program became.
New-Index-Case 'pop-empty' @'
    let mut e = zeros(0);
    println!("{}", e.len());
    println!("{}", e.pop());
'@ 'krt_arr_pop\(' '' 'trap'
# `insert` and `remove` are the same obligation with a different pair of bounds (`12 § 8.112`):
# an insert is legal at `n` and a remove is not, so the two traps are one index either side of
# the end. The agreeing cases hold the two engines to the same lines, and the index cases hold
# them to the same sentence, status and runtime call.
New-Case 'vec-middle' @'
    let mut v = [1, 2, 3];
    v.insert(1, 9);
    println!("{} {} {} {}", v.len(), v[0], v[1], v[2]);
    v.insert(v.len(), 4);
    println!("{} {}", v.len(), v[4]);
    let g = v.remove(0);
    println!("{} {} {}", g, v.len(), v[0]);
    let mut w = ["a", "b"];
    w.insert(1, "c");
    println!("{}", w.join(","));
    println!("{}", w.remove(2));
'@ 'agree'
New-Case 'vec-middle-struct' @'
    let mut it = [Item { key: 7 }, Item { key: 9 }];
    it.insert(0, Item { key: 3 });
    let last = it.remove(2);
    println!("{} {} {} {}", it.len(), it[0].key, it[1].key, last.key);
}

struct Item {
    key: i64,
}
'@ 'agree'
New-Index-Case 'insert-past-end' @'
    let mut v = [1, 2, 3];
    v.insert(99, 5);
    println!("{}", v.len());
'@ 'krt_arr_insert\(' '' 'trap'
New-Index-Case 'remove-past-end' @'
    let mut v = [1, 2, 3];
    let x = v.remove(3);
    println!("{}", x);
'@ 'krt_arr_remove\(' '' 'trap'
# An argument that reads the length beside one that changes it is the same statement the order
# fix was written for (`12 § 8.111`), one level in: the index of an `insert` and the value that
# pops are both arguments of one call.
New-Case 'vec-middle-order' @'
    let mut v = [1, 2, 3];
    v.insert(v.len() - 1, v.pop());
    println!("{} {} {} {}", v.len(), v[0], v[1], v[2]);
    let mut w = [10, 20, 30];
    let k = w.remove(w.len() - 1);
    println!("{} {} {}", k, w.len(), w[1]);
'@ 'agree'

# A `Color` and a `Rect` are runtime *values*: the runtime declares them and the runtime prints
# them (`12 § 8.113`). Three shapes, because the slot, the padding and the string builder are
# three different code paths in `cgen.rs`.
New-Case 'color-print' @'
    let c = Color::rgb(1, 2, 3);
    println!("{}", c);
    println!("[{:>30}]", c);
    println!("[{:^30}]", c);
    println!("{} {}", Color::WHITE.r, Color::WHITE.g);
'@ 'agree'
New-Case 'rect-print' @'
    let r = Rect::new(5, 6, 7, 8);
    println!("{}", r);
    println!("[{:<30}]", r);
'@ 'agree'
New-Case 'color-in-struct' @'
    let t = Theme { bg: Color::WHITE, box: Rect::new(1, 2, 3, 4), name: "t" };
    println!("{}", t);
    println!("{}", t.bg);
'@ 'agree' "struct Theme { bg: Color, box: Rect, name: str }"

# `format!` with text before a slot: v1.30's slot hoisting put the builder's declaration after
# the literal, and v1.32 found it because the colour rendering needed this shape (`12 § 8.114`).
New-Case 'format-text-before-slot' @'
    let n = 7;
    let s = format!("n={} and twice {}", n, n * 2);
    println!("{}", s);
    let t = format!("[{}]", "x");
    println!("{} then {}", t, t);
'@ 'agree'

# The three questions a text program asks, in the shapes an answer can take: a suffix that matches
# and one that does not, an empty suffix (a suffix of length zero is a suffix), a needle at 2, a
# needle that is not there (-1), an empty needle (0), every occurrence replaced and none, and
# `str::replace`'s empty needle — `-a-b-c-` — because that is what a reader of Rust expects and the
# rule both engines now spell (`12 § 8.115`).
New-Case 'str-find-replace' @'
    let s = "a-b-c";
    println!("{} {}", s.ends_with("c"), s.ends_with(""));
    println!("{} {} {}", s.find("b"), s.find("z"), s.find(""));
    println!("{}", s.replace("-", "+"));
    println!("{}", s.replace("-", ""));
    println!("{}", "abc".replace("", "-"));
    println!("{} {}", s.find("a-b"), s.replace("a-b", "x"));
    let path = "/tmp/log.txt";
    println!("{} {}", path.ends_with(".txt"), path.replace("/tmp/", ""));
'@ 'agree'

# A closure written where it is used is a function pointer: one C function, called through a
# variable, in a loop, four return types — because the arithmetic inside a closure body is the
# same arithmetic the range analysis decides on, and a check it elided there has to hold too
# (`12 § 8.116`).
New-Case 'closure-pointer' @'
    let twice = |x: i64| -> i64 { x * 2 };
    let add = |a: i64, b: i64| -> i64 { a + b };
    let say = |s: str| -> str { s + "!" };
    let neg = |v: bool| -> bool { !v };
    println!("{} {}", twice(21), add(20, 22));
    println!("{} {}", say("ka"), neg(false));
    let mut total = 0;
    for i in 0..5 {
        total = total + twice(i);
    }
    println!("{}", total);
'@ 'agree'

# ---------------------------------------------------------------- report
Write-Host ""
Write-Host ("proof audit: {0} crate(s) exercised, {1} comparison(s), {2} failure(s)" -f $accepted, $script:cases, $script:failures.Count)
if ($script:failures.Count -gt 0) {
    foreach ($f in $script:failures) { Write-Host "  FAIL  $f" }
    Write-Host "the range analysis dropped a check that was doing work; see docs/12 § 8"
    exit 1
}
Write-Host "every elided check held: -ftrapv agrees with the interpreter on every path exercised"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
exit 0
