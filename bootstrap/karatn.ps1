# language: PowerShell
# Gate 9: the Karat-written compiler.
#
# `bootstrap/karatn` is a compiler for a small language, written in Karat. This gate proves it
# is a compiler and not a mock:
#
#   1. build it with the direct backend — no C, no cc;
#   2. compile each example, and check the image is a PE32+ console executable;
#   3. run each image, and compare its bytes with the text the example should print;
#   4. check that source it cannot parse is refused, with an exit code and no image.
#
# The images are produced one byte at a time through `write_byte`, so the comparison is on bytes
# and not on lines: `print!` must not grow a newline, and `\t` must be 0x09.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools\karat\target\release\karat.exe'
$crate = Join-Path $root 'bootstrap\karatn'
$work = Join-Path $env:TEMP ('karatn-gate-' + [Guid]::NewGuid().ToString('n').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

function Say($ok, $what) {
    $mark = if ($ok) { 'ok  ' } else { 'FAIL' }
    Write-Host "  $mark $what"
    if (-not $ok) { $script:bad++ }
}
$bad = 0

Write-Host 'karatn: a compiler for Karat, written in Karat'

if (-not (Test-Path $karat)) { throw "no $karat — run cargo build --release in tools/karat" }

# 1. The compiler itself, through the direct backend.
$karatn = Join-Path $work 'karatn.exe'
& $karat native $crate --out $karatn | Out-Null
Say ($LASTEXITCODE -eq 0 -and (Test-Path $karatn)) ('karat native built ' + (Split-Path -Leaf $karatn) + ' (' + (Get-Item $karatn).Length + ' B)')

# 2 and 3. Each example: compile, check the image, run it, compare the bytes.
$expected = @{
    'empty'   = ''
    'strings' = "hello from karatn`nno newline here`nand a tab:`there`na quote: `", a backslash: \, a nul next: `0 end.`n"
    'expr'    = "42`n67`n-7`n0`n-10`n14`n"
    'control' = "55`n5050`n18`nnegative`nzero`npositive`n012!`n"
    'memory'  = "5`n30`n16`n5`n101`nA`n"
}

foreach ($name in @('empty', 'strings', 'expr', 'control', 'memory')) {
    $src = Join-Path $crate "examples\$name.krt"
    $exe = Join-Path $work "$name.exe"
    $out = Join-Path $work "$name.out"
    $err = Join-Path $work "$name.err"
    $p = Start-Process $karatn -ArgumentList $src -RedirectStandardOutput $exe -RedirectStandardError $err -PassThru -NoNewWindow
    $p.WaitForExit()
    $img = [IO.File]::ReadAllBytes($exe)
    $isPe = $img.Length -ge 0x200 -and $img[0] -eq 0x4D -and $img[1] -eq 0x5A -and $img[0x40] -eq 0x50 -and $img[0x41] -eq 0x45
    $machine = [BitConverter]::ToUInt16($img, 0x44)
    $entry = [BitConverter]::ToUInt32($img, 0x58 + 16)
    $subsys = [BitConverter]::ToUInt16($img, 0x58 + 68)
    Say ($isPe -and $machine -eq 0x8664 -and $entry -ge 0x1000 -and $entry -lt 0x2000 -and $subsys -eq 3) ("$name.krt → $($img.Length) B PE32+ (.text at 0x$($entry.ToString('x')), console)")

    $r = Start-Process $exe -RedirectStandardOutput $out -PassThru -NoNewWindow
    $r.WaitForExit()
    $got = [IO.File]::ReadAllBytes($out)
    $want = [Text.Encoding]::UTF8.GetBytes($expected[$name])
    $same = $got.Length -eq $want.Length
    if ($same) {
        for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $same = $false; break } }
    }
    Say ($r.ExitCode -eq 0 -and $same) ("$name.exe printed $($got.Length) B, byte for byte")
}

# 4. Refusal. The compiler says which check refused it and writes no image.
$badSrc = Join-Path $work 'bad.krt'
Set-Content -Path $badSrc -Value "fn main() { x = 1; }" -NoNewline -Encoding utf8
$badExe = Join-Path $work 'bad.exe'
$badErr = Join-Path $work 'bad.err'
$p = Start-Process $karatn -ArgumentList $badSrc -RedirectStandardOutput $badExe -RedirectStandardError $badErr -PassThru -NoNewWindow
$p.WaitForExit()
$said = (Get-Content $badErr -Raw).Trim()
$empty = (Get-Item $badExe).Length -eq 0
Say ($said -like 'karatn: cannot parse*' -and $empty) ("refused an undeclared name, wrote no image: `"$said`"")

Remove-Item -Recurse -Force $work
if ($bad -ne 0) { Write-Host "$bad check(s) failed"; exit 1 }
Write-Host 'karatn: 8/8'
