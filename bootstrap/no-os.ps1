# The freestanding gate: two compilers, one crate, one 24-byte answer.
#
# 'examples/no-os' asks the machine for nothing: no import table, no CRT, no allocator, no printer,
# and an entry point that ends by returning to whoever called it. Two compilers in this repository
# can build that image — the Rust backend ('karat native --no-os') and the compiler written in
# Karat ('bootstrap/karatn --bare', the same construct under the name the Rust backend uses) — and
# this gate is the only place that says they mean the same thing by it: the same 24 bytes, written
# into the same 1 MiB window, read back by the same loader, which is this script.
#
# The claim is narrow and every part of it is measured:
#
#   1. both images import nothing (directory #1 is '(0, 0)', and the bytes 'kernel32' are absent)
#   2. each entry point is inside '.text'
#   3. each program runs with no CRT and no 'kernel32' — it returns to this script
#   4. what each wrote into the window equals 'examples/no-os/expected', byte for byte
#   5. the same source under 'karat run' writes nothing to stdout and exits 0
#
# One thing is patched, and only one: 'karatn --bare' ends its entry point with the syscall
# 'NtTerminateProcess(0, status)' because a bare image is the whole process and the compiler has no
# operating system to ask. Here the entry point is a *call*, not a process, so the two bytes of
# that syscall become two 'NOP's before the image is mapped and the count of patched sites is
# asserted to be exactly one. Nothing else in the image is touched (`12 § 8.90`).
#
#   pwsh bootstrap/no-os.ps1
#
# Exit codes: 0 agreed, 1 disagreed, 2 a build failed.

param(
    [string]$Karat = (Join-Path $PSScriptRoot '..\tools\karat\target\release\karat.exe'),
    [string]$Karatn = (Join-Path $PSScriptRoot 'karatn\target\c\karatn.exe')
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat — build it with: cd tools/karat; cargo build --release -j4"
}

$repo = Split-Path $PSScriptRoot -Parent
$crate = Join-Path $repo 'examples\no-os'
$rustImage = Join-Path $crate 'target\exe\no-os.exe'
$krtnImage = Join-Path ([IO.Path]::GetTempPath()) 'no-os-karatn.exe'
$expectedPath = Join-Path $crate 'expected'

# ---- the machine ---------------------------------------------------------------------
#
# Only what a loader does: reserve-and-commit at a *fixed* address, copy bytes, hand over
# control. 'VirtualAlloc' at a requested address fails rather than moving the image, which is
# the property the whole freestanding design rests on: neither image has a '.reloc' and every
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

$failures = @()
function Check([bool]$ok, [string]$what) {
    if (-not $ok) {
        Write-Host ("FAIL {0}" -f $what) -ForegroundColor Red
        $script:failures += $what
    }
}

# ---- 0. build both images -------------------------------------------------------------

# The Karat-written compiler is a crate of this repository, so the gate builds it: a gate that
# trusted a stale binary would be measuring the wrong compiler.
$built = & $Karat build (Join-Path $repo 'bootstrap\karatn') 2>&1
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Karatn)) {
    Write-Host ("FAIL build: 'karat build bootstrap/karatn' exited {0}" -f $LASTEXITCODE) -ForegroundColor Red
    Write-Host ($built | Out-String) -ForegroundColor Yellow
    exit 2
}

$build = & $Karat native $crate --no-os 2>&1
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $rustImage)) {
    Write-Host ("FAIL build: 'karat native examples/no-os --no-os' exited {0}" -f $LASTEXITCODE) -ForegroundColor Red
    Write-Host ($build | Out-String) -ForegroundColor Yellow
    exit 2
}

Remove-Item $krtnImage -ErrorAction SilentlyContinue
$kn = & $Karatn --bare (Join-Path $crate 'src\main.krt') $krtnImage 2>&1
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $krtnImage)) {
    Write-Host ("FAIL build: 'karatn --bare examples/no-os/src/main.krt' exited {0}" -f $LASTEXITCODE) -ForegroundColor Red
    Write-Host ($kn | Out-String) -ForegroundColor Yellow
    exit 2
}

$expected = ([IO.File]::ReadAllText($expectedPath)) -replace "`r`n", "`n"
$expected = $expected.TrimEnd([char]10, [char]13)
$expectedBytes = [Text.Encoding]::ASCII.GetBytes($expected)

# ---- 0a. the same flag under both names ------------------------------------------------
#
# `--bare` and `--no-os` are one construct: the name the compiler written in Karat prefers, and the
# name the Rust backend uses for it, so that one crate's build line does not have to know which
# compiler builds it. Two spellings, and the images must be the same bytes.

$aliasImg = Join-Path ([IO.Path]::GetTempPath()) 'no-os-alias.exe'
Remove-Item $aliasImg -ErrorAction SilentlyContinue
$alias = & $Karatn --no-os (Join-Path $crate 'src\main.krt') $aliasImg 2>&1
Check ($LASTEXITCODE -eq 0) "``karatn --no-os`` builds the same crate"
Check ((Test-Path $aliasImg) -and ((Get-FileHash $aliasImg).Hash -eq (Get-FileHash $krtnImage).Hash)) "``--no-os`` writes the same image as ``--bare``, byte for byte"
Remove-Item $aliasImg -ErrorAction SilentlyContinue

# ---- 0b. the boundary, measured -------------------------------------------------------
#
# The same source must be refused, by name, by every build that has an operating system: the `c`
# backend has no lowering for `__store8`, and the direct backend refuses it because this image is
# not `--no-os` — and `karatn` says the same thing in the same words, because the name exists in
# the language and the refusal is not about spelling. A bare image also refuses the features it
# has no mechanism for, by name, at the site that asks for them (`12 § 8.88`, `12 § 8.90`).

$withOs = & $Karat build $crate 2>&1
Check ($LASTEXITCODE -ne 0) "``karat build examples/no-os`` is refused"
Check (($withOs | Out-String) -match '__store8') "the ``c`` backend names ``__store8`` in its refusal"
$plain = & $Karat native $crate 2>&1
Check ($LASTEXITCODE -ne 0) "``karat native examples/no-os`` (without --no-os) is refused"
Check (($plain | Out-String) -match 'operating system') "the direct backend says an operating system is the reason"
$knos = & $Karatn (Join-Path $crate 'src\main.krt') (Join-Path ([IO.Path]::GetTempPath()) 'no-os-os.exe') 2>&1
Check ($LASTEXITCODE -eq 65) "``karatn`` without --bare refuses examples/no-os (exit 65)"
Check (($knos | Out-String) -match 'operating system') "``karatn`` says an operating system is the reason, in the direct backend's words"

# A print is the first thing a bare image cannot do, and the refusal has to name it: a call to a
# routine `emit_runtime` never emitted would land on the image's first instruction (`12 § 8.90`).
$printSrc = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print.krt'
$printImg = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print.exe'
[IO.File]::WriteAllText($printSrc, "fn main() -> i64 {`n    println!(`"a print`");`n    0`n}`n")
Remove-Item $printImg -ErrorAction SilentlyContinue
$printOut = & $Karatn --bare $printSrc $printImg 2>&1
Check ($LASTEXITCODE -eq 65) "a bare image refuses ``println!`` (exit 65)"
Check (($printOut | Out-String) -match 'a print needs') "the refusal names the print"
Check (-not (Test-Path $printImg)) "the refused program wrote no image"
Remove-Item $printSrc -ErrorAction SilentlyContinue

# ---- the loader ------------------------------------------------------------------------
#
# Maps one image at its preferred base, maps the 1 MiB window the crate writes into, calls the
# entry point, reads the window back, and gives the address space back — so the second image finds
# the same zeroed pages and the same free address the first one did. The window must be re-mapped
# for each run because 'MEM_RELEASE' takes the whole reservation with it.

function Load-Run([string]$path, [bool]$patchSyscall) {
    $bytes = [IO.File]::ReadAllBytes($path)
    $name = Split-Path $path -Leaf

    # ---- headers ----
    Check ($bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A) "$name starts with 'MZ'"
    $pe = [int](U32 $bytes 0x3C)
    Check ([Text.Encoding]::ASCII.GetString($bytes, $pe, 4) -eq "PE$([char]0)$([char]0)") "$name has the 'PE' signature where 'e_lfanew' says"
    $coff = $pe + 4
    $sections = [int](U16 $bytes ($coff + 2))
    $optSize = [int](U16 $bytes ($coff + 16))
    $opt = $coff + 20
    Check ((U16 $bytes $opt) -eq 0x20B) "$name is 'PE32+'"
    Check (($bytes.Length % 512) -eq 0) "$name is a whole number of 512-byte blocks"
    Check ((U16 $bytes ($opt + 68)) -eq 3) "$name has the console subsystem (3)"

    $entryRva = [uint64](U32 $bytes ($opt + 16))
    $imageBase = (U64 $bytes ($opt + 24))
    $sizeOfImage = [uint64](U32 $bytes ($opt + 56))
    $importRva = [uint64](U32 $bytes ($opt + 120))
    $importSize = [uint64](U32 $bytes ($opt + 124))
    Check ($importRva -eq 0 -and $importSize -eq 0) "$name has an import directory of '(0, 0)' — it imports nothing"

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
    Check (-not $found) "$name contains no 'kernel32'"

    $table = $opt + $optSize
    $secs = @()
    for ($i = 0; $i -lt $sections; $i++) {
        $at = $table + 40 * $i
        $secs += [pscustomobject]@{
            name  = ([Text.Encoding]::ASCII.GetString($bytes, $at, 8)).TrimEnd([char]0)
            va    = [uint64](U32 $bytes ($at + 12))
            vsize = [uint64](U32 $bytes ($at + 8))
            raw   = [uint64](U32 $bytes ($at + 20))
            rawn  = [uint64](U32 $bytes ($at + 16))
        }
    }
    $text = $secs | Where-Object { $_.name -eq '.text' }
    Check ($null -ne $text) "$name has a '.text' section"
    Check ($entryRva -ge $text.va -and $entryRva -lt ($text.va + $text.vsize)) "$name's entry point is inside '.text'"

    # ---- the one patched site ----
    $patched = 0
    if ($patchSyscall) {
        # '0F 05' (syscall) followed by the epilogue's 'leave; ret' — one site, asserted to be one.
        for ($i = 0; $i -le $bytes.Length - 4; $i++) {
            if ($bytes[$i] -eq 0x0F -and $bytes[$i + 1] -eq 0x05 -and $bytes[$i + 2] -eq 0xC9 -and $bytes[$i + 3] -eq 0xC3) {
                $bytes[$i] = 0x90
                $bytes[$i + 1] = 0x90
                $patched += 1
            }
        }
        Check ($patched -eq 1) "$name ends its entry point with one exit syscall (found $patched)"
    }

    # ---- map ----
    $at = Map $imageBase $sizeOfImage $PAGE_EXECUTE_READWRITE
    Check ([IntPtr]::Zero -ne $at -and [uint64]$at.ToInt64() -eq $imageBase) ("$name is mapped at its preferred base {0:X}" -f $imageBase)
    foreach ($s in $secs) {
        if ($s.rawn -eq 0) { continue }
        $dst = [IntPtr]([int64]($imageBase + $s.va))
        $src = New-Object byte[] $s.rawn
        [Array]::Copy($bytes, [int]$s.raw, $src, 0, [int]$s.rawn)
        [Runtime.InteropServices.Marshal]::Copy($src, 0, $dst, [int]$s.rawn)
    }

    $dev = [uint64]0x0000200000000000
    $window = Map $dev ([uint64](1 -shl 20)) $PAGE_READWRITE
    Check ([IntPtr]::Zero -ne $window -and [uint64]$window.ToInt64() -eq $dev) ("$name's window is mapped at {0:X}" -f $dev)
    $before = New-Object byte[] 32
    [Runtime.InteropServices.Marshal]::Copy($window, $before, 0, 32)
    $zeroed = $true
    foreach ($b in $before) { if ($b -ne 0) { $zeroed = $false; break } }
    Check $zeroed "$name's window starts as zeroed pages, so what is read back is what the program wrote"

    # ---- call ----
    $entryAt = [IntPtr]([int64]($imageBase + $entryRva))
    $entry = [Runtime.InteropServices.Marshal]::GetDelegateForFunctionPointer($entryAt, [Action])
    $entry.Invoke()

    # ---- read back ----
    $after = New-Object byte[] $expectedBytes.Length
    [Runtime.InteropServices.Marshal]::Copy($window, $after, 0, $expectedBytes.Length)
    $same = $true
    for ($i = 0; $i -lt $expectedBytes.Length; $i++) {
        if ($after[$i] -ne $expectedBytes[$i]) { $same = $false; break }
    }
    $got = [Text.Encoding]::ASCII.GetString($after)
    Check $same ("$name wrote '{0}', which is what 'expected' says — {1} byte(s)" -f $got, $expectedBytes.Length)

    # One byte past the message must still be zero: the program writes 24 bytes and stops, and a
    # window that kept growing would mean a loop that did not.
    $tail = New-Object byte[] 1
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($dev + $expectedBytes.Length)), $tail, 0, 1)
    Check ($tail[0] -eq 0) "$name left the byte after the message at zero"

    # ---- give the address space back ----
    [void][NoOs.Native]::VirtualFree($window, [UIntPtr]0, $MEM_RELEASE)
    [void][NoOs.Native]::VirtualFree($at, [UIntPtr]0, $MEM_RELEASE)

    return [pscustomobject]@{ name = $name; bytes = $bytes.Length; base = $imageBase; entry = $entryRva; patched = $patched }
}

# ---- 1. the Rust backend's image, then the Karat-written compiler's ---------------------

$rust = Load-Run $rustImage $false
$krtn = Load-Run $krtnImage $true

# The two images are different sizes because the two compilers carry different runtime — the
# claim is about the bytes the same source writes, not about the bytes the compilers emit.
Check ($rust.bytes -ne $krtn.bytes) "the two images are different builds of the same source"

# ---- 2. the same source, run by the evaluator ----------------------------------------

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

Remove-Item $krtnImage -ErrorAction SilentlyContinue

Write-Host ""
if ($failures.Count -eq 0) {
    Write-Host ("no-os: 2 image(s), {0:N0} B and {1:N0} B, both mapped at {2:X}, entries {3:X} and {4:X} into '.text', {5} byte(s) agreed" -f
        $rust.bytes, $krtn.bytes, $rust.base, $rust.entry, $krtn.entry, $expectedBytes.Length) -ForegroundColor Green
    Write-Host ("the compiler written in Karat writes the same 24 bytes as the Rust backend; {0} exit syscall turned into NOPs" -f ($rust.patched + $krtn.patched)) -ForegroundColor Green
    exit 0
}
Write-Host ("{0} check(s) failed" -f $failures.Count) -ForegroundColor Red
exit 1
