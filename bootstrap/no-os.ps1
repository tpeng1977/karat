# The freestanding gate: a '--no-os' image, mapped and called by this process as the machine.
#
# 'karat native examples/no-os --no-os' emits a 'PE32+' with an empty import directory and an
# entry point that ends in 'ret'. There is no loader to be the other half of that contract here —
# so this script *is* the loader: it reads the headers, maps the image at its preferred base, maps
# a 1 MiB window at the address the program writes to, copies the sections, calls the entry point
# the way a machine would, and then reads back the window.
#
# The claim being tested is narrow and the test is exact:
#
#   1. the image imports nothing (directory #1 is '(0, 0)', and the bytes 'kernel32' are absent)
#   2. the entry point is inside '.text'
#   3. the program runs with no CRT, no 'kernel32', no 'ExitProcess' — it returns
#   4. what it wrote into the window equals 'examples/no-os/expected', byte for byte
#   5. the same source under 'karat run' writes nothing to stdout and exits 0
#
#   pwsh bootstrap/no-os.ps1
#
# Exit codes: 0 agreed, 1 disagreed, 2 the build failed.

param(
    [string]$Karat = (Join-Path $PSScriptRoot '..\tools\karat\target\release\karat.exe')
)

$ErrorAssertion = 'Stop'
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat — build it with: cd tools/karat; cargo build --release -j4"
}

$repo = Split-Path $PSScriptRoot -Parent
$crate = Join-Path $repo 'examples\no-os'
$exe = Join-Path $crate 'target\exe\no-os.exe'
$expectedPath = Join-Path $crate 'expected'

# ---- the machine ---------------------------------------------------------------------
#
# Only what a loader does: reserve-and-commit at a *fixed* address, copy bytes, hand over
# control. 'VirtualAlloc' at a requested address fails rather than moving the image, which is
# the property the whole '--no-os' design rests on: the image has no '.reloc' and every
# reference in it is a 'rip'-relative displacement or an absolute address from the preferred base.

Add-Type -Namespace NoOs -Name Native -MemberDefinition @'
[DllImport("kernel32", SetLastError = true)]
public static extern IntPtr VirtualAlloc(IntPtr addr, UIntPtr size, uint allocType, uint protect);
[DllImport("kernel32", SetLastError = true)]
public static extern bool VirtualFree(IntPtr addr, UIntPtr size, uint freeType);
'@

$MEM_COMMIT = 0x1000
$MEM_RESERVE = 0x2000
$MEM_RELEASE = 0x8000
$PAGE_READWRITE = 0x04
$PAGE_EXECUTE_READWRITE = 0x40

function Map([UInt64]$base, [UInt64]$size, [uint32]$protect) {
    $at = [NoOs.Native]::VirtualAlloc([IntPtr]$base, [UIntPtr]$size, ($MEM_COMMIT -bor $MEM_RESERVE), $protect)
    return $at
}

function U16([byte[]]$b, [int]$at) { [BitConverter]::ToUInt16($b, $at) }
function U32([byte[]]$b, [int]$at) { [BitConverter]::ToUInt32($b, $at) }
function U64([byte[]]$b, [int]$at) { [BitConverter]::ToUInt64($b, $at) }

# ---- 0. build the image ---------------------------------------------------------------

$build = & $Karat native $crate --no-os 2>&1
if ($LASTEXITCODE -ne 0) {
    Write-Host ("FAIL build: 'karat native examples/no-os --no-os' exited {0}" -f $LASTEXITCODE) -ForegroundColor Red
    Write-Host ($build | Out-String) -ForegroundColor Yellow
    exit 2
}
if (-not (Test-Path $exe)) {
    Write-Host "FAIL build: no image at $exe" -ForegroundColor Red
    exit 2
}


$bytes = [IO.File]::ReadAllBytes($exe)
$expected = ([IO.File]::ReadAllText($expectedPath)) -replace "`r`n", "`n"
$expected = $expected.TrimEnd([char]10, [char]13)
$expectedBytes = [Text.Encoding]::ASCII.GetBytes($expected)

$failures = @()
function Check([bool]$ok, [string]$what) {
    if (-not $ok) {
        Write-Host ("FAIL {0}" -f $what) -ForegroundColor Red
        $script:failures += $what
    }
}
# The same source must be refused, by name, by the two builds that have an operating system: the
# `c` backend has no lowering for `__store8`, and the direct backend refuses it because this image
# is not `--no-os`. Without this the boundary would be a sentence without a measurement.
$withOs = & $Karat build $crate 2>&1
Check ($LASTEXITCODE -ne 0) "`karat build examples/no-os` is refused"
Check (($withOs | Out-String) -match '__store8') "the `c` backend names `__store8` in its refusal"
$plain = & $Karat native $crate 2>&1
Check ($LASTEXITCODE -ne 0) "`karat native examples/no-os` (without --no-os) is refused"
Check (($plain | Out-String) -match 'operating system') "the direct backend says an operating system is the reason"

# ---- 1. headers -----------------------------------------------------------------------

Check ($bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A) "the file starts with 'MZ'"
$pe = [int](U32 $bytes 0x3C)
Check ([Text.Encoding]::ASCII.GetString($bytes, $pe, 4) -eq "PE$([char]0)$([char]0)") "the 'PE' signature is where 'e_lfanew' says"

$coff = $pe + 4
$sections = [int](U16 $bytes ($coff + 2))
$optSize = [int](U16 $bytes ($coff + 16))
$opt = $coff + 20
Check ((U16 $bytes $opt) -eq 0x20B) "the optional header is 'PE32+'"
Check (($bytes.Length % 512) -eq 0) "the file is a whole number of 512-byte blocks"

$entryRva = [uint64](U32 $bytes ($opt + 16))
$imageBase = (U64 $bytes ($opt + 24))
$sizeOfImage = [uint64](U32 $bytes ($opt + 56))
$subsystem = [int](U16 $bytes ($opt + 68))
Check ($subsystem -eq 3) "the subsystem is console (3), as every other image here is"

$importRva = [uint64](U32 $bytes ($opt + 120))
$importSize = [uint64](U32 $bytes ($opt + 124))
Check ($importRva -eq 0 -and $importSize -eq 0) "the import directory is '(0, 0)' — the image imports nothing"

$kernel = [Text.Encoding]::ASCII.GetBytes("kernel32")
$found = $false
for ($i = 0; $i -le $bytes.Length - $kernel.Length; $i++) {
    if ($bytes[$i] -eq $kernel[0] -and $bytes[$i + 1] -eq $kernel[1]) {
        $hit = $true
        for ($j = 2; $j -lt $kernel.Length; $j++) {
            if ($bytes[$i + $j] -ne $kernel[$j]) { $hit = $false; break }
        }
        if ($hit) { $found = $true; break }
    }
}
Check (-not $found) "no 'kernel32' anywhere in the file"

$table = $opt + $optSize
$secs = @()
for ($i = 0; $i -lt $sections; $i++) {
    $at = $table + 40 * $i
    $name = ([Text.Encoding]::ASCII.GetString($bytes, $at, 8)).TrimEnd([char]0)
    $secs += [pscustomobject]@{
        name = $name
        va   = [uint64](U32 $bytes ($at + 12))
        vsize = [uint64](U32 $bytes ($at + 8))
        raw  = [uint64](U32 $bytes ($at + 20))
        rawn = [uint64](U32 $bytes ($at + 16))
    }
}
$text = $secs | Where-Object { $_.name -eq '.text' }
Check ($null -ne $text) "there is a '.text' section"
Check ($entryRva -ge $text.va -and $entryRva -lt ($text.va + $text.vsize)) "the entry point is inside '.text'"

# ---- 2. map the image, map the window -------------------------------------------------

$at = Map $imageBase $sizeOfImage $PAGE_EXECUTE_READWRITE
Check ([IntPtr]::Zero -ne $at -and [uint64]$at.ToInt64() -eq $imageBase) ("the image is mapped at its preferred base {0:X}" -f $imageBase)

foreach ($s in $secs) {
    if ($s.rawn -eq 0) { continue }
    $dst = [IntPtr]([int64]($imageBase + $s.va))
    $src = New-Object byte[] $s.rawn
    [Array]::Copy($bytes, [int]$s.raw, $src, 0, [int]$s.rawn)
    [Runtime.InteropServices.Marshal]::Copy($src, 0, $dst, [int]$s.rawn)
}

$dev = [uint64]0x0000200000000000
$window = Map $dev ([uint64](1 -shl 20)) $PAGE_READWRITE
Check ([IntPtr]::Zero -ne $window -and [uint64]$window.ToInt64() -eq $dev) ("the window is mapped at {0:X}" -f $dev)
$before = New-Object byte[] 32
[Runtime.InteropServices.Marshal]::Copy($window, $before, 0, 32)
$zeroed = $true
foreach ($b in $before) { if ($b -ne 0) { $zeroed = $false; break } }
Check $zeroed "the window starts as zeroed pages, so what is read back is what the program wrote"

# ---- 3. call the entry point ----------------------------------------------------------

$entryAt = [IntPtr]([int64]($imageBase + $entryRva))
$entry = [Runtime.InteropServices.Marshal]::GetDelegateForFunctionPointer($entryAt, [Action])
$entry.Invoke()

# ---- 4. read the window back ----------------------------------------------------------

$after = New-Object byte[] $expectedBytes.Length
[Runtime.InteropServices.Marshal]::Copy($window, $after, 0, $expectedBytes.Length)
$same = $true
for ($i = 0; $i -lt $expectedBytes.Length; $i++) {
    if ($after[$i] -ne $expectedBytes[$i]) { $same = $false; break }
}
$got = [Text.Encoding]::ASCII.GetString($after)
Check $same ("the window holds '{0}', which is what 'expected' says — {1} byte(s)" -f $got, $expectedBytes.Length)

# One byte past the message must still be zero: the program writes 24 bytes and stops, and a
# window that kept growing would mean a loop that did not.
$tail = New-Object byte[] 1
$tailAt = [IntPtr]([int64]($dev + $expectedBytes.Length))
[Runtime.InteropServices.Marshal]::Copy($tailAt, $tail, 0, 1)
Check ($tail[0] -eq 0) "the byte after the message is still zero"

# ---- 5. the same source, run by the evaluator ----------------------------------------

$outFile = [IO.Path]::GetTempFileName()
$errFile = [IO.Path]::GetTempFileName()
try {
    $p = Start-Process -FilePath $Karat -ArgumentList @('run', $crate) -NoNewWindow -Wait -PassThru `
        -WorkingDirectory $crate -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    $out = (Get-Content $outFile -Raw -ErrorAction SilentlyContinue)
    $err = (Get-Content $errFile -Raw -ErrorAction SilentlyContinue)
    Check ($p.ExitCode -eq 0) ("'karat run examples/no-os' exits 0 (got {0})" -f $p.ExitCode)
    Check ([string]::IsNullOrWhiteSpace($out)) "'karat run examples/no-os' prints nothing — there is no console"
    Check ([string]::IsNullOrWhiteSpace($err)) "'karat run examples/no-os' reports no diagnostic"
} finally {
    Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
}

# ---- 6. give the address space back ----------------------------------------------------

[void][NoOs.Native]::VirtualFree($window, [UIntPtr]0, $MEM_RELEASE)
[void][NoOs.Native]::VirtualFree($at, [UIntPtr]0, $MEM_RELEASE)

Write-Host ""
if ($failures.Count -eq 0) {
    Write-Host ("no-os: 1 image(s), {0:N0} B, mapped at {1:X}, entry {2:X} into '.text', {3} byte(s) agreed" -f
        $bytes.Length, $imageBase, $entryRva, $expectedBytes.Length) -ForegroundColor Green
    Write-Host "no import, no CRT, no process — the entry point returned to this script" -ForegroundColor Green
    exit 0
}
Write-Host ("{0} check(s) failed" -f $failures.Count) -ForegroundColor Red
exit 1
