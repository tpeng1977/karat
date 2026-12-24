# language: PowerShell
# Gate 14: the window — a binary `karat build` produced draws the same pixels the evaluator draws.
#
# `docs/12 § 8.23` lowers the `ui` crate: `App::new`, `on_draw`, the canvas methods, the GDI host
# and the PNG writer are C now, so a crate that draws is a crate the `c` backend accepts. This
# gate is what says the two engines agree, and it compares the strongest thing available — the
# files, byte for byte:
#
#   1. `karat build examples/gui-demo`, then the binary with `--frames 6 --shot <a> --every 2`.
#   2. `karat run examples/gui-demo` with the same flags into `<b>`.
#   3. Every `frame_*.png` in `<a>` is byte-identical to the one in `<b>`, and both sides printed
#      the same `wrote …` lines with the directory masked.
#   4. The same two engines over `examples/raytracer` in its window mode, which is the largest
#      `ui` program in the repository (97,200 rays, a captured closure, 240×135).
#   5. A binary with `--frames` and no `--shot` renders offscreen and exits 0, which is the path a
#      machine without a desktop takes.
#
# A window is not opened here: the gate must run on a machine with no visible desktop. Opening one
# is a manual check (`README`, "a real window"), and the pixels are the same code either way.
#
# Usage: pwsh bootstrap/gui.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools/karat/target/release/karat.exe'
$cc = Get-Command cc -ErrorAction SilentlyContinue

$bad = 0
function Say($ok, $msg) {
    if ($ok) { Write-Host "  ok   $msg" } else { Write-Host "  FAIL $msg"; $script:bad++ }
}

if (-not (Test-Path $karat)) { Write-Host "gui: no karat at $karat"; exit 1 }
if ($null -eq $cc) { Write-Host "gui: no cc on PATH"; exit 1 }

$work = Join-Path ([IO.Path]::GetTempPath()) ("karat-gui-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

# The whole point of the gate: two runs, two directories, and the bytes either agree or they do
# not. `[IO.File]::ReadAllBytes` and `SequenceEqual`, because `Get-FileHash` was refused by the
# virus scanner on this development box and this is the same question without it.
function Same-Bytes($a, $b) {
    $x = [IO.File]::ReadAllBytes($a)
    $y = [IO.File]::ReadAllBytes($b)
    if ($x.Length -ne $y.Length) { return $false }
    [Linq.Enumerable]::SequenceEqual($x, $y)
}

function Mask($s) { [regex]::Replace($s, '[A-Za-z]:[\\/][^\r\n]*', '<dir>') }

$checks = 0

Write-Host "== 1. gui-demo: build, then 6 frames every 2 into a directory"
$crate = Join-Path $root 'examples/gui-demo'
$log = Join-Path $work 'gui-demo.build.log'
& $karat build $crate *> $log
Say ($LASTEXITCODE -eq 0) "karat build gui-demo$(if ($LASTEXITCODE -ne 0) { ' — ' + ((Get-Content $log | Select-String 'error' | Select-Object -First 1)) })"
$checks += 1
$exe = Join-Path $crate 'target/c/gui-demo.exe'

$mine = Join-Path $work 'mine'
$theirs = Join-Path $work 'theirs'
$p = Start-Process -FilePath $exe -ArgumentList @('--frames', '6', '--shot', $mine, '--every', '2') `
    -RedirectStandardOutput (Join-Path $work 'mine.txt') -RedirectStandardError (Join-Path $work 'mine.err') -NoNewWindow -PassThru
$p.WaitForExit()
$codeMine = $p.ExitCode
Say ($codeMine -eq 0) "the binary drew 6 frames and exited 0$(if ($codeMine -ne 0) { " (exit $codeMine)" })"
$checks += 1

$p = Start-Process -FilePath $karat -ArgumentList @('run', $crate, '--frames', '6', '--shot', $theirs, '--every', '2') `
    -RedirectStandardOutput (Join-Path $work 'theirs.txt') -RedirectStandardError (Join-Path $work 'theirs.err') -NoNewWindow -PassThru
$p.WaitForExit()
Say ($p.ExitCode -eq 0) "the evaluator drew 6 frames and exited 0"
$checks += 1

Write-Host "== 2. the same frames, byte for byte"
$minePngs = @(Get-ChildItem $mine -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
$theirsPngs = @(Get-ChildItem $theirs -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
Say ($minePngs.Count -eq 3 -and $theirsPngs.Count -eq 3) "3 frames each (every 2 of 6)"
$checks += 1
if ($minePngs.Count -eq 3 -and $theirsPngs.Count -eq 3) {
    $same = 0
    for ($i = 0; $i -lt 3; $i++) {
        if ($minePngs[$i].Name -ne $theirsPngs[$i].Name) { break }
        if (Same-Bytes $minePngs[$i].FullName $theirsPngs[$i].FullName) { $same++ }
    }
    Say ($same -eq 3) "3/3 frames identical — $(($minePngs[0].Length)) bytes, PNG stored-deflate (`png.rs` § 3)"
    $checks += 1
}

$mineSaid = Mask ([IO.File]::ReadAllText((Join-Path $work 'mine.txt')))
$theirsSaid = Mask ([IO.File]::ReadAllText((Join-Path $work 'theirs.txt')))
Say ($mineSaid -ceq $theirsSaid) "the same 'wrote …' lines, $(($theirsSaid -split "`n").Count) of them"
$checks += 1

Write-Host "== 3. raytracer in window mode: 240x135, 3 bounces, two engines"
$crate = Join-Path $root 'examples/raytracer'
$log = Join-Path $work 'raytracer.build.log'
& $karat build $crate *> $log
Say ($LASTEXITCODE -eq 0) "karat build raytracer$(if ($LASTEXITCODE -ne 0) { ' — ' + ((Get-Content $log | Select-String 'error' | Select-Object -First 1)) })"
$checks += 1
$exe = Join-Path $crate 'target/c/raytracer.exe'
if ($LASTEXITCODE -eq 0 -or (Test-Path $exe)) {
    $a = Join-Path $work 'rt-mine.ppm'
    $b = Join-Path $work 'rt-theirs.ppm'
    $p = Start-Process -FilePath $exe -ArgumentList @('240', '135', '3', 'ppm') -RedirectStandardOutput $a `
        -RedirectStandardError (Join-Path $work 'rt-mine.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say ($p.ExitCode -eq 0) "the binary traced 97,200 rays and exited 0"
    $checks += 1
    $p = Start-Process -FilePath $karat -ArgumentList @('run', $crate, '--', '240', '135', '3', 'ppm') -RedirectStandardOutput $b `
        -RedirectStandardError (Join-Path $work 'rt-theirs.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say (Same-Bytes $a $b) "the same $(if (Test-Path $a) { (Get-Item $a).Length } else { 0 }) bytes of P3"
    $checks += 1
}

Write-Host "== 4. offscreen: --frames with no --shot opens no window and exits 0"
$p = Start-Process -FilePath (Join-Path $root 'examples/gui-demo/target/c/gui-demo.exe') -ArgumentList @('--frames', '3') `
    -RedirectStandardOutput (Join-Path $work 'offscreen.txt') -RedirectStandardError (Join-Path $work 'offscreen.err') -NoNewWindow -PassThru
$p.WaitForExit()
Say ($p.ExitCode -eq 0) "3 frames offscreen, exit 0"
$checks += 1

Write-Host "== 5. the same crate through the compiler written in Karat"
# `bootstrap/karatc` is the compiler in Karat, and `12 § 8.24` teaches it the window host: the
# five types, the four constructors, the canvas methods, `#define KRT_UI 1`, and the closure as a
# `static void krt_draw_1`. The evidence is the frames `karat run` already drew in step 1.
$karatc = Join-Path $root 'bootstrap/karatc/target/c/karatc.exe'
if (-not (Test-Path $karatc)) {
    Write-Host "  skip: no karatc — build bootstrap/karatc first"
} else {
    $c = Join-Path $work 'gui-demo.karatc.c'
    $e = Join-Path $work 'gui-demo.karatc.exe'
    $p = Start-Process -FilePath $karatc -ArgumentList @((Join-Path $root 'examples/gui-demo/src/main.krt')) `
        -RedirectStandardOutput $c -RedirectStandardError (Join-Path $work 'karatc.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    $first = ''
    if (Test-Path (Join-Path $work 'karatc.err')) {
        $first = (Get-Content (Join-Path $work 'karatc.err') | Select-Object -First 1)
    }
    Say ($p.ExitCode -eq 0) "karatc accepted gui-demo$(if ($p.ExitCode -ne 0) { " — $first" })"
    $checks += 1
    & cc -std=c11 -O2 -I (Join-Path $root 'bootstrap/karatc') $c -o $e -lgdi32 -luser32 *> (Join-Path $work 'karatc.cc.log')
    Say ($LASTEXITCODE -eq 0) "cc linked the C karatc wrote$(if ($LASTEXITCODE -ne 0) { ' — ' + ((Get-Content (Join-Path $work 'karatc.cc.log') | Select-Object -First 1)) })"
    $checks += 1
    $karatcShots = Join-Path $work 'karatc-shots'
    $p = Start-Process -FilePath $e -ArgumentList @('--frames', '6', '--shot', $karatcShots, '--every', '2') `
        -RedirectStandardOutput (Join-Path $work 'karatc.txt') -RedirectStandardError (Join-Path $work 'karatc-run.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say ($p.ExitCode -eq 0) "the karatc-built binary drew 6 frames and exited 0"
    $checks += 1
    $kPngs = @(Get-ChildItem $karatcShots -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
    $same = 0
    if ($kPngs.Count -eq 3 -and $theirsPngs.Count -eq 3) {
        for ($i = 0; $i -lt 3; $i++) {
            if ($kPngs[$i].Name -ne $theirsPngs[$i].Name) { break }
            if (Same-Bytes $kPngs[$i].FullName $theirsPngs[$i].FullName) { $same++ }
        }
    }
    Say ($same -eq 3) "3/3 frames identical to the evaluator's — a Karat-written compiler drew them"
    $checks += 1
}

Write-Host "== 6. gui-app: the smallest window, three engines, two frames"
# `examples/gui-app` is written with a *sized* literal — `0xff5f57u32` — and that one token is how
# v0.70 found two readers that could not read it: `karatc` copied the `32` of `u32` into the hex
# digits and wrote `0xff5f5732`, and the evaluator handed the name `u32` to the module loader,
# which parsed `vendor/ui/src/lib.krt` and stopped at a tuple (`12 § 8.51`). The manifest used to
# name `ui` as a dependency, which is what made every engine parse that file; `ui` is a native
# module (`12 § 8.23`), and the crate now says so.
$crate = Join-Path $root 'examples/gui-app'
$log = Join-Path $work 'gui-app.build.log'
& $karat build $crate *> $log
Say ($LASTEXITCODE -eq 0) "karat build gui-app$(if ($LASTEXITCODE -ne 0) { ' — ' + ((Get-Content $log | Select-String 'error' | Select-Object -First 1)) })"
$checks += 1
$exe = Join-Path $crate 'target/c/gui-app.exe'
$gaRun = Join-Path $work 'ga-run'
$gaBuild = Join-Path $work 'ga-build'
$gaKaratc = Join-Path $work 'ga-karatc'
$p = Start-Process -FilePath $karat -ArgumentList @('run', $crate, '--frames', '4', '--shot', $gaRun, '--every', '2') `
    -RedirectStandardOutput (Join-Path $work 'ga-run.txt') -RedirectStandardError (Join-Path $work 'ga-run.err') -NoNewWindow -PassThru
$p.WaitForExit()
Say ($p.ExitCode -eq 0) "the evaluator drew 2 frames of gui-app"
$checks += 1
$p = Start-Process -FilePath $exe -ArgumentList @('--frames', '4', '--shot', $gaBuild, '--every', '2') `
    -RedirectStandardOutput (Join-Path $work 'ga-build.txt') -RedirectStandardError (Join-Path $work 'ga-build.err') -NoNewWindow -PassThru
$p.WaitForExit()
Say ($p.ExitCode -eq 0) "the karat-build binary drew 2 frames of gui-app"
$checks += 1
$gaSame = 0
$gaRunPngs = @(Get-ChildItem $gaRun -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
$gaBuildPngs = @(Get-ChildItem $gaBuild -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
if ($gaRunPngs.Count -eq 2 -and $gaBuildPngs.Count -eq 2) {
    for ($i = 0; $i -lt 2; $i++) {
        if ($gaRunPngs[$i].Name -eq $gaBuildPngs[$i].Name -and (Same-Bytes $gaRunPngs[$i].FullName $gaBuildPngs[$i].FullName)) { $gaSame++ }
    }
}
Say ($gaSame -eq 2) "2/2 gui-app frames identical between karat run and the c backend"
$checks += 1
if (Test-Path $karatc) {
    $c = Join-Path $work 'gui-app.karatc.c'
    $e = Join-Path $work 'gui-app.karatc.exe'
    $p = Start-Process -FilePath $karatc -ArgumentList @((Join-Path $crate 'src/main.krt')) -RedirectStandardOutput $c `
        -RedirectStandardError (Join-Path $work 'ga-karatc.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    Say ($p.ExitCode -eq 0) "karatc accepted gui-app$(if ($p.ExitCode -ne 0) { ' — ' + ((Get-Content (Join-Path $work 'ga-karatc.err') | Select-Object -First 1)) })"
    $checks += 1
    & cc -std=c11 -O2 -I (Join-Path $root 'bootstrap/karatc') $c -o $e -lgdi32 -luser32 *> (Join-Path $work 'ga-karatc.cc.log')
    Say ($LASTEXITCODE -eq 0) "cc linked the C karatc wrote for gui-app$(if ($LASTEXITCODE -ne 0) { ' — ' + ((Get-Content (Join-Path $work 'ga-karatc.cc.log') | Select-Object -First 1)) })"
    $checks += 1
    $p = Start-Process -FilePath $e -ArgumentList @('--frames', '4', '--shot', $gaKaratc, '--every', '2') `
        -RedirectStandardOutput (Join-Path $work 'ga-karatc.txt') -RedirectStandardError (Join-Path $work 'ga-karatc-run.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    $gaKSame = 0
    $gaKPngs = @(Get-ChildItem $gaKaratc -Filter 'frame_*.png' -ErrorAction SilentlyContinue | Sort-Object Name)
    if ($gaKPngs.Count -eq 2 -and $gaRunPngs.Count -eq 2) {
        for ($i = 0; $i -lt 2; $i++) {
            if ($gaKPngs[$i].Name -eq $gaRunPngs[$i].Name -and (Same-Bytes $gaKPngs[$i].FullName $gaRunPngs[$i].FullName)) { $gaKSame++ }
        }
    }
    Say ($gaKSame -eq 2) "2/2 gui-app frames identical from karatc's binary — a sized literal read right"
    $checks += 1
}

Write-Host ""
if ($bad -eq 0) {
    Write-Host "gui: $checks/$checks — a compiled binary and the evaluator drew the same bytes"
    exit 0
}
Write-Host "gui: $bad failure(s) of $checks"
exit 1
