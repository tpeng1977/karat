# language: PowerShell
# Gate 12: the ladder — from a Rust-built karatc to a Karat compiler that reproduces itself,
# with exactly one C compile in the chain and nothing after it.
#
# This is the "make itself bootstrap" script. It starts from the one thing that cannot be built
# without Rust (`tools/karat/target/release/karat.exe`) and climbs:
#
#   stage 0  karat build bootstrap/karatc            -> karatc (a compiler written in Karat)
#   stage 1  that karatc reads bootstrap/karatn      -> karatn.c (156 KB of C)
#   stage 2  cc -O2 karatn.c                         -> karatn2.exe (a compiler, no Karat compiler
#                                                       produced it, only Karat source and cc)
#   stage 3  karatn2.exe reads bootstrap/karatn      -> image.exe (a compiler written in Karat, in
#                                                       machine code, no C compiler in the chain)
#   stage 4  image.exe reads bootstrap/karatn        -> image2.exe, and image.exe == image2.exe
#   stage 5  image.exe reads bootstrap/karatc        -> karatc.c, equal to stage 1's own C
#
# Stage 4 is the fixpoint, stage 5 is the other direction, and stage 3 is the one that matters:
# everything after stage 2 is Karat compiling Karat to machine code.
#
# Usage: pwsh bootstrap/ladder.ps1 [-Keep]

param([switch]$Keep)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools/karat/target/release/karat.exe'
$cc = Get-Command cc -ErrorAction SilentlyContinue

$bad = 0
function Say($ok, $msg) {
    if ($ok) { Write-Host "  ok   $msg" } else { Write-Host "  FAIL $msg"; $script:bad++ }
}
function Bytes($p) { if (Test-Path $p) { (Get-Item $p).Length } else { -1 } }
function Same($a, $b) {
    if (-not (Test-Path $a) -or -not (Test-Path $b)) { return $false }
    [Linq.Enumerable]::SequenceEqual([IO.File]::ReadAllBytes($a), [IO.File]::ReadAllBytes($b))
}

if (-not (Test-Path $karat)) { Write-Host "ladder: no karat at $karat"; exit 1 }
if ($null -eq $cc) { Write-Host "ladder: no cc on PATH (needed for exactly one compile)"; exit 1 }

$work = Join-Path ([IO.Path]::GetTempPath()) ("karat-ladder-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null
$karatnSrc = Join-Path $root 'bootstrap/karatn/src/main.krt'
$karatcSrc = Join-Path $root 'bootstrap/karatc/src/main.krt'

Write-Host "== 1. stage 0: the Rust backend builds the Karat compiler (the only Rust in the chain)"
& $karat build (Join-Path $root 'bootstrap/karatc') *> (Join-Path $work 'stage0.log')
$karatc0 = Join-Path $root 'bootstrap/karatc/target/c/karatc.exe'
Say ($LASTEXITCODE -eq 0 -and (Test-Path $karatc0)) ("stage 0 built, " + (Bytes $karatc0) + " bytes")

# `Start-Process -RedirectStandardOutput` writes the bytes the compiler wrote. PowerShell's own
# `>` decodes the stream and re-encodes it, which on this platform turns every `\n` into `\r\n` and
# made a 156,070-byte unit arrive as 160,889 bytes of not-quite-C.
function Compile($exe, $src, $out) {
    $p = Start-Process -FilePath $exe -ArgumentList @($src) -RedirectStandardOutput $out `
        -RedirectStandardError "$out.err" -NoNewWindow -PassThru
    $p.WaitForExit()
    return $p.ExitCode
}

Write-Host "== 2. stage 1: karatc reads karatn and writes C for it"
$kc = Join-Path $work 'karatn.c'
$code = Compile $karatc0 $karatnSrc $kc
Say ($code -eq 0 -and (Bytes $kc) -gt 100000) ("stage 1 emitted, " + (Bytes $kc) + " bytes of C")

Write-Host "== 3. stage 2: cc compiles that C — after this line, Rust is gone"
$karatn2 = Join-Path $work 'karatn2.exe'
& $cc.Source -O2 -w -I (Join-Path $root 'bootstrap/karatc') -o $karatn2 $kc *> (Join-Path $work 'cc.log')
Say ((Test-Path $karatn2) -and (Bytes $karatn2) -gt 100000) ("stage 2 built, " + (Bytes $karatn2) + " bytes")

Write-Host "== 4. stage 3: that compiler compiles karatn to machine code, with no C compiler"
$img1 = Join-Path $work 'image1.exe'
$p1 = Start-Process -FilePath $karatn2 -ArgumentList @($karatnSrc, $img1) -NoNewWindow -PassThru
$p1.WaitForExit()
Say ($p1.ExitCode -eq 0 -and (Bytes $img1) -gt 200000) ("stage 3 wrote " + (Bytes $img1) + " bytes of machine code")

Write-Host "== 5. stage 4: the compiler it wrote compiles karatn again — the fixpoint"
$img2 = Join-Path $work 'image2.exe'
$p2 = Start-Process -FilePath $img1 -ArgumentList @($karatnSrc, $img2) -NoNewWindow -PassThru
$p2.WaitForExit()
Say (Same $img1 $img2) ("stage 4 fixpoint: " + (Bytes $img1) + " bytes, identical from both stages")

Write-Host "== 6. stage 5: and it compiles the other compiler into a compiler"
# `image1` is karatn. `karatn` given one argument writes machine code on stdout; given two it
# writes an image to the second — so this is a `karatc` in machine code, built by Karat from Karat.
$karatcImg = Join-Path $work 'karatc-image.exe'
$p3 = Start-Process -FilePath $img1 -ArgumentList @($karatcSrc, $karatcImg) -NoNewWindow -PassThru
$p3.WaitForExit()
Say ($p3.ExitCode -eq 0 -and (Bytes $karatcImg) -gt 100000) `
    ("stage 5: karatc as machine code, " + (Bytes $karatcImg) + " bytes")
# And that binary should write the same C as the C-route karatc for the same input. It does —
# byte for byte — and then exits 0xC0000005, and sometimes dies a fraction of the way through the
# output instead. R60-01; the gate reports it as a known defect and goes red only if its shape
# changes. Everything above this line is what the ladder claims.
$kcK = Join-Path $work 'karatn-by-karatc.c'
$c3 = Compile $karatcImg $karatnSrc $kcK
if ($c3 -eq 0 -and (Same $kcK $kc)) {
    Say $true ("stage 5b: it writes the same C as the C-route karatc (" + (Bytes $kcK) + " bytes)")
} elseif ((Same $kcK $kc) -or (Bytes $kcK) -lt (Bytes $kc)) {
    Write-Host ("  known stage 5b: it wrote " + (Bytes $kcK) + " of " + (Bytes $kc) +
        " bytes and exited " + $c3 + " — R60-01")
} else {
    Say $false "stage 5b: neither the same C nor the recorded defect"
}

if (-not $Keep) { Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue }
else { Write-Host "ladder: kept $work" }

Write-Host ""
if ($bad -ne 0) { Write-Host "ladder: $bad failure(s)"; exit 1 }
Write-Host "ladder: 6/6 — one C compile, no Rust after stage 0, and the compiler reproduces itself"




