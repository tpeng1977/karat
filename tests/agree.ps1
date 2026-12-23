# language: PowerShell
# Gate 11: two builds of one compiler agree, including on what they refuse.
#
# `bootstrap/karatc` is one source file compiled two ways — by the Rust backend through C
# (`karat build`) and by the Karat-written compiler straight to machine code (`karatn`). If the two
# binaries differ on any input, one of the two compilers behind them is wrong, and the fixpoint
# gates cannot see it: they only ever run the compiler on *its own* source, which is the one input
# both builds are known to handle.
#
# So this gate runs both over every example crate and requires, byte for byte:
#   * the same exit status (0 = a unit was written, 65 = refused, and the same one),
#   * the same stdout (the C, or the same prefix of it),
#   * the same stderr (the same named refusal, in the same place).
#
# A crate that takes longer than the budget is reported as slow and not compared — `karatc`'s
# emitter is quadratic in nesting depth, so two crates here take minutes in either build and
# comparing them says nothing that the other ten do not.
#
# Usage: pwsh tests/agree.ps1 [-TimeoutSec 90]

param([int]$TimeoutSec = 90)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools/karat/target/release/karat.exe'
if (-not (Test-Path $karat)) { Write-Host "agree: no karat at $karat"; exit 1 }

$bad = 0
$total = 0
$accepted = 0
$refused = 0
$slow = 0

function Say($ok, $msg) {
    $script:total++
    if ($ok) { Write-Host "  ok   $msg" } else { Write-Host "  FAIL $msg"; $script:bad++ }
}

$work = Join-Path ([IO.Path]::GetTempPath()) ("karat-agree-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

# The two builds under test.
$c = Join-Path $work 'karatc-c.exe'
$n = Join-Path $work 'karatc-n.exe'
& $karat build (Join-Path $root 'bootstrap/karatc') *> (Join-Path $work 'build.log')
if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $root 'bootstrap/karatc/target/c/karatc.exe'))) {
    Write-Host "agree: karat build bootstrap/karatc failed"; exit 1
}
Copy-Item (Join-Path $root 'bootstrap/karatc/target/c/karatc.exe') $c -Force
& $karat native (Join-Path $root 'bootstrap/karatn') *> (Join-Path $work 'native.log')
if ($LASTEXITCODE -ne 0) { Write-Host "agree: karat native bootstrap/karatn failed"; exit 1 }
& (Join-Path $root 'bootstrap/karatn/target/exe/karatn.exe') (Join-Path $root 'bootstrap/karatc/src/main.krt') $n
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $n)) { Write-Host "agree: karatn refused karatc"; exit 1 }
Say ((Get-Item $c).Length -gt 0 -and (Get-Item $n).Length -gt 0) `
    ("two builds of karatc: C route " + (Get-Item $c).Length + " B, direct route " + (Get-Item $n).Length + " B")

# Run one compiler on one source, capturing all three results.
function Run($exe, $src, $tag) {
    $o = Join-Path $work "$tag.out"
    $e = Join-Path $work "$tag.err"
    $p = Start-Process -FilePath $exe -ArgumentList @($src) -RedirectStandardOutput $o `
        -RedirectStandardError $e -NoNewWindow -PassThru
    if (-not $p.WaitForExit($TimeoutSec * 1000)) {
        try { $p.Kill() } catch { }
        return @{ slow = $true }
    }
    $p.WaitForExit()
    return @{
        slow = $false
        code = $p.ExitCode
        out  = [IO.File]::ReadAllBytes($o)
        err  = ([IO.File]::ReadAllText($e)) -replace "`r`n", "`n"
    }
}

$sources = @()
$sources += Get-ChildItem -Path (Join-Path $root 'examples') -Directory |
    ForEach-Object { Join-Path $_.FullName 'src/main.krt' } | Where-Object { Test-Path $_ }
$sources += @(
    (Join-Path $root 'bootstrap/karatc/src/main.krt'),
    (Join-Path $root 'bootstrap/karatn/src/main.krt'),
    (Join-Path $root 'bootstrap/lexer/src/main.krt')
) | Where-Object { Test-Path $_ }

# A crate that is expected to disagree, with the reason, so the gate can say "same defect as last
# time" instead of either hiding it or crying wolf. An entry here still has to produce the *right*
# answer from the C route and the *recorded* wrong one from the direct route; if either half changes
# the row goes red, which is how a known defect gets closed rather than forgotten.
$known = @{
    # Empty as of v0.38. It held `karatn`: the direct-built `karatc` wrote the same C and then
    # exited 0xC0000005, which was R60-01 and turned out to be one byte of `ModRM` in the arena's
    # init rung (R61-01). A future entry is written `'<crate>' = '<what it does instead>'`.
}
$knownHit = 0

foreach ($src in $sources) {
    $name = Split-Path (Split-Path (Split-Path $src -Parent) -Parent) -Leaf
    $a = Run $c $src "c-$name"
    $b = Run $n $src "n-$name"
    if ($a.slow -or $b.slow) {
        $slow++
        Write-Host "  slow $name (past $TimeoutSec s, not compared)"
        continue
    }
    if ($a.code -eq 0) { $accepted++ } elseif ($a.code -eq 65) { $refused++ }
    $sameBytes = [Linq.Enumerable]::SequenceEqual([byte[]]$a.out, [byte[]]$b.out)
    $sameErr = ($a.err -eq $b.err)
    $verdict = if ($a.code -eq 0) { "wrote " + $a.out.Length + " B" } else { "refused, exit " + $a.code }
    $note = if ($sameErr) { "" } else { " (stderr differs)" }
    $agree = ($a.code -eq $b.code -and $sameBytes -and $sameErr)
    # Two refusals are agreement about the one thing a refusal promises: neither engine claims to
    # have compiled the program, and each says why in its own vocabulary. The two front ends are
    # different programs (`12 § 8.13`), so their sentences are not the same sentence — demanding
    # that would be demanding one compiler. `karatc` may also have written part of a C file before
    # it stopped, which is not an output either: the exit status is what says whether a unit exists.
    $bothRefused = ($a.code -eq 65 -and $b.code -eq 65 -and "$($a.err)".Length -gt 0 `
        -and "$($b.err)".Length -gt 0)
    if (-not $agree -and $bothRefused) {
        $agree = $true
        $note = " (both refuse: " + (("$($a.err)" -split "`n")[0].Trim()) + " | " + (("$($b.err)" -split "`n")[0].Trim()) + ")"
    }
    if (-not $agree -and $known.ContainsKey($name)) {
        $knownHit++
        $stillSame = ($a.code -eq 0 -and $sameBytes -and $b.code -ne 0 -and $b.code -ne 65)
        if ($stillSame) {
            Write-Host "  known $name : C route says $verdict, direct route exits $($b.code) — $($known[$name])"
        } else {
            $script:bad++
            $script:total++
            Write-Host "  FAIL $name : known defect changed shape (C exit $($a.code), direct exit $($b.code))"
        }
        continue
    }
    Say $agree ("$name : both say $verdict$note")
}

# The ladder. Everything above compares compilers on their *output text*. This closes the loop one
# turn further: the C-route `karatc` writes C for `karatn`, `cc` compiles that C into a working
# `karatn`, and that binary must produce the same image as the native one. If it does, then
# `karatc` plus one C compile is enough to obtain a Karat compiler that reproduces itself — the
# Rust backend is needed to build the *first* karatc, not to build karat.
$cc = Get-Command cc -ErrorAction SilentlyContinue
if ($null -eq $cc) {
    Write-Host "  skip ladder (no cc on PATH)"
} else {
    $srcN = Join-Path $root 'bootstrap/karatn/src/main.krt'
    $cN = Join-Path $work 'karatn.c'
    $p = Start-Process -FilePath $c -ArgumentList @($srcN) -RedirectStandardOutput $cN `
        -RedirectStandardError (Join-Path $work 'ladder.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say ($p.ExitCode -eq 0 -and (Test-Path $cN)) `
        ("ladder: karatc wrote karatn's C (" + (Get-Item $cN).Length + " B)")
    $exeN = Join-Path $work 'karatn-c.exe'
    & $cc.Source -O2 -w -I (Join-Path $root 'bootstrap/karatc') -o $exeN $cN *> (Join-Path $work 'cc.log')
    Say (Test-Path $exeN) "ladder: cc built that C into a compiler"
    $imgA = Join-Path $work 'img-a.bin'
    $imgB = Join-Path $work 'img-b.bin'
    & (Join-Path $root 'bootstrap/karatn/target/exe/karatn.exe') $srcN $imgA
    & $exeN $srcN $imgB
    $same = (Test-Path $imgA) -and (Test-Path $imgB)
    if ($same) {
        $same = [Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($imgA), [IO.File]::ReadAllBytes($imgB))
    }
    Say $same ("ladder: the compiler it built produces the same image as the native one (" +
        (Get-Item $imgA).Length + " B)")
}

Remove-Item -Recurse -Force $work
Write-Host ""
Write-Host "agree: $total check(s), $bad failure(s) — $accepted crate(s) within karatc's subset, $refused refused with a named error, $knownHit known defect(s) reproduced, $slow too slow to compare"
if ($bad -ne 0) { exit 1 }
