# The freestanding gate: two compilers, one crate, one 24-byte answer — and, one crate further,
# an image that allocates with nothing imported, and one whose entry point the caller names.
#
# 'examples/no-os' asks the machine for nothing: no import table, no CRT, no allocator, no printer,
# and an entry point that ends by returning to whoever called it. Two compilers in this repository
# can build that image — the Rust backend ('karat native --no-os') and the compiler written in
# Karat ('bootstrap/karatn --bare', the same construct under the name the Rust backend uses) — and
# this gate is the only place that says they mean the same thing by it: the same 24 bytes, written
# into the same 1 MiB window, read back by the same loader, which is this script.
#
# 'examples/no-os-heap' goes one step past that, and only one compiler can build it: a bare image
# with a heap. 'karatn --bare' gives it a third section — '.bss', no bytes on disk, '--arena=N'
# bytes in the address space — and a bump allocator that imports nothing, so 'zeros', 'bytes',
# '"a" + "b"', 'substr' and '.push' are ordinary code in a program with no operating system. The
# Rust backend refuses that crate by name ('zeros' needs an operating system), and this gate
# asserts the refusal too: a difference between two engines is a row here, not a surprise later
# ('12 § 8.91').
#
# The claim is narrow and every part of it is measured:
#
#   1. both 'no-os' images import nothing (directory #1 is '(0, 0)', and 'kernel32' is absent)
#   2. each entry point is inside '.text'
#   3. each program runs with no CRT and no 'kernel32' — it returns to this script
#   4. what each wrote into the window equals its crate's 'expected', byte for byte — and for the
#      heap crate the evaluator's own window is dumped and compared too, so the agreement is three
#      ways: the written expectation, the interpreter, the image
#   5. the heap image's '.bss' is a section with no file bytes, its first word is zero before the
#      call and a bump pointer inside the arena after it, and the first object in it is the string
#      the program built
#   6. the same source under 'karat run' writes nothing to stdout and exits 0
#   7. a crate that prints builds into an image with no import table, and puts the crate's own
#      'expected' and 'expected-err' on the two streams, byte for byte — the same bytes 'karat run'
#      writes; a number printed is still refused by name ('12 § 8.93')
#
# One thing is patched, and only one: 'karatn --bare' ends its entry point with the syscall
# 'NtTerminateProcess(0, status)' because a bare image is the whole process and the compiler has no
# operating system to ask. Here the entry point is a *call*, not a process, so the two bytes of
# that syscall become two 'NOP's before the image is mapped and the count of patched sites is
# asserted to be exactly one. Nothing else in the image is touched ('12 § 8.90').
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
$heapCrate = Join-Path $repo 'examples\no-os-heap'
$entryCrate = Join-Path $repo 'examples\no-os-entry'
$printCrate = Join-Path $repo 'examples\no-os-print'
$rustImage = Join-Path $crate 'target\exe\no-os.exe'
$krtnImage = Join-Path ([IO.Path]::GetTempPath()) 'no-os-karatn.exe'
$heapImage = Join-Path ([IO.Path]::GetTempPath()) 'no-os-heap.exe'
$heapSmall = Join-Path ([IO.Path]::GetTempPath()) 'no-os-heap-64k.exe'
$entryImage = Join-Path ([IO.Path]::GetTempPath()) 'no-os-entry.exe'
$entryAlt = Join-Path ([IO.Path]::GetTempPath()) 'no-os-entry-alt.exe'
$printImage = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print.exe'
$dumpFile = Join-Path ([IO.Path]::GetTempPath()) 'no-os-heap-window.bin'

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

function Same([byte[]]$a, [byte[]]$b) {
    if ($a.Length -ne $b.Length) { return $false }
    for ($i = 0; $i -lt $a.Length; $i++) {
        if ($a[$i] -ne $b[$i]) { return $false }
    }
    return $true
}

# Bytes as a file holds them: a console program's output is a claim about bytes, and the newline at
# the end of a line is one of them, so nothing here trims what it read.
function Read-Raw([string]$path) {
    if (-not (Test-Path $path)) { return [byte[]]@() }
    return [IO.File]::ReadAllBytes($path)
}

# ---- 0. build the compiler, then the images ------------------------------------------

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

Remove-Item $heapImage -ErrorAction SilentlyContinue
$knHeap = & $Karatn --bare (Join-Path $heapCrate 'src\main.krt') $heapImage 2>&1
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $heapImage)) {
    Write-Host ("FAIL build: 'karatn --bare examples/no-os-heap/src/main.krt' exited {0}" -f $LASTEXITCODE) -ForegroundColor Red
    Write-Host ($knHeap | Out-String) -ForegroundColor Yellow
    exit 2
}

function Read-Expected([string]$path) {
    $t = ([IO.File]::ReadAllText($path)) -replace "`r`n", "`n"
    $t = $t.TrimEnd([char]10, [char]13)
    return [Text.Encoding]::ASCII.GetBytes($t)
}

$expected = Read-Expected (Join-Path $crate 'expected')
$heapExpected = Read-Expected (Join-Path $heapCrate 'expected')
$entryExpected = Read-Expected (Join-Path $entryCrate 'expected')
# The other entry's answer is not in a file, because 'expected' is what the *evaluator* runs and an
# evaluator has one entry point: the name the language gives it ('11 § 1'). The second four bytes are
# a property of the image, and they are written here.
$altExpected = [Text.Encoding]::ASCII.GetBytes('ALT!')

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

# The heap crate is refused by the Rust backend in one sentence that names the allocator, and by
# `karat build` on the two machine intrinsics it also uses. Two engines, two names, one crate.
$rustHeap = & $Karat native $heapCrate --no-os 2>&1
Check ($LASTEXITCODE -ne 0) "``karat native examples/no-os-heap --no-os`` is refused"
Check (($rustHeap | Out-String) -match 'zeros') "the direct backend names ``zeros``: a bare image of its own carries no allocator"
$cHeap = & $Karat build $heapCrate 2>&1
Check ($LASTEXITCODE -ne 0) "``karat build examples/no-os-heap`` is refused"
Check (($cHeap | Out-String) -match '__store8') "the ``c`` backend names ``__store8``"

# A print of a string is not a refusal any more: a bare image carries the write itself, out of the
# PEB ('12 § 8.93'), so the same source that asks for nothing else builds. What is still refused is
# a *number* printed, and that refusal is section 0e's, next to the crate that would exercise it.

# ---- 0c. the arena is the caller's number ---------------------------------------------
#
# `--arena=N` is not a constant in the toolchain: a bare image's memory is the loader's gift, so
# the size is a build-time decision the caller makes. Two sizes, two images, and the section
# carries the number (`12 § 8.91`, `AGENTS.md` rule 10).

Remove-Item $heapSmall -ErrorAction SilentlyContinue
$small = & $Karatn --bare --arena=65536 (Join-Path $heapCrate 'src\main.krt') $heapSmall 2>&1
Check ($LASTEXITCODE -eq 0) "``karatn --bare --arena=65536`` builds the heap crate"
if (Test-Path $heapSmall) {
    $sb = [IO.File]::ReadAllBytes($heapSmall)
    $spe = [int](U32 $sb 0x3C)
    $sopt = $spe + 4 + 20
    $ssecs = [int](U16 $sb ($spe + 6))
    $stab = $sopt + [int](U16 $sb ($spe + 20))
    $sbss = $null
    for ($i = 0; $i -lt $ssecs; $i++) {
        $at = $stab + 40 * $i
        if (([Text.Encoding]::ASCII.GetString($sb, $at, 8)).TrimEnd([char]0) -eq '.bss') {
            $sbss = [pscustomobject]@{ vsize = [uint64](U32 $sb ($at + 8)); rawn = [uint64](U32 $sb ($at + 16)) }
        }
    }
    Check ($null -ne $sbss -and $sbss.vsize -eq 65536 -and $sbss.rawn -eq 0) "``--arena=65536`` writes a 64 KiB '.bss' with no bytes in the file"
    Check ((Get-FileHash $heapSmall).Hash -ne (Get-FileHash $heapImage).Hash) "the arena size changes the image"
    Remove-Item $heapSmall -ErrorAction SilentlyContinue
}

# ---- 0d. the entry point is the caller's name -------------------------------------------
#
# An image begins where its header says, and before this version that place was always 'main' —
# the one name the driver looked for. '--entry=NAME' moves it, so the same source writes two
# images that start at two different functions, and the two failures a name can be are refusals
# by name rather than images that misbehave at run time (`12 § 8.92`).

Remove-Item $entryImage, $entryAlt -ErrorAction SilentlyContinue
$en = & $Karatn --bare (Join-Path $entryCrate 'src\main.krt') $entryImage 2>&1
Check ($LASTEXITCODE -eq 0 -and (Test-Path $entryImage)) "``karatn --bare`` builds the entry crate, which starts at ``main``"
$enAlt = & $Karatn --bare --entry=alt (Join-Path $entryCrate 'src\main.krt') $entryAlt 2>&1
Check ($LASTEXITCODE -eq 0 -and (Test-Path $entryAlt)) "``--entry=alt`` builds the same crate, starting at ``alt``"
if ((Test-Path $entryImage) -and (Test-Path $entryAlt)) {
    $h1 = [IO.File]::ReadAllBytes($entryImage)
    $h2 = [IO.File]::ReadAllBytes($entryAlt)
    $e1 = U32 $h1 ([int](U32 $h1 0x3C) + 4 + 20 + 16)
    $e2 = U32 $h2 ([int](U32 $h2 0x3C) + 4 + 20 + 16)
    Check ($e1 -ne $e2) ("the two images begin at different addresses ({0:X} and {1:X})" -f $e1, $e2)
    Check ((Get-FileHash $entryImage).Hash -ne (Get-FileHash $entryAlt).Hash) "and they are different files, not one image written twice"
}

# A name the source does not have: a refusal, and no image — the same shape as `--entry`'s other
# mistake, which is a function that wants arguments the loader has none of.
$badName = Join-Path ([IO.Path]::GetTempPath()) 'no-os-entry-bad.exe'
$badArgs = Join-Path ([IO.Path]::GetTempPath()) 'no-os-entry-args.exe'
Remove-Item $badName, $badArgs -ErrorAction SilentlyContinue
$missing = & $Karatn --bare --entry=nope (Join-Path $entryCrate 'src\main.krt') $badName 2>&1
Check ($LASTEXITCODE -eq 65) "``--entry=nope`` exits 65"
Check (($missing | Out-String) -match "names no fn") "the refusal names the name: it is not a function of this crate"
Check (-not (Test-Path $badName)) "the refused name wrote no image"
$takesArgs = & $Karatn --bare --entry=put (Join-Path $entryCrate 'src\main.krt') $badArgs 2>&1
Check ($LASTEXITCODE -eq 65) "``--entry=put`` — a function of two parameters — exits 65"
Check (($takesArgs | Out-String) -match 'takes parameters') "the refusal says an entry point is called with none"
Check (-not (Test-Path $badArgs)) "and it wrote no image either"

# ---- 0e. the console, with nothing imported ---------------------------------------------
#
# A bare image has no import table, so 'GetStdHandle' and 'WriteFile' are not there to call — and a
# program that cannot say anything is a program nobody can run, which is why the console came
# before 'free'. The handle is in the PEB, the write is the syscall the imported one ends in, and
# the claim is that one crate writes the same bytes three ways: its 'expected' file, the evaluator,
# and an image that imports nothing (`12 § 8.93`).

Remove-Item $printImage -ErrorAction SilentlyContinue
$pn = & $Karatn --bare (Join-Path $printCrate 'src\main.krt') $printImage 2>&1
Check ($LASTEXITCODE -eq 0 -and (Test-Path $printImage)) "``karatn --bare`` builds a crate that prints"

# The Rust backend refuses this crate by name: in its image a print is an import too, and '--no-os'
# means an image with no operating system at all. The 'c' backend build it, because its `main`
# returns nothing — so the same source is a whole hosted program and a whole bare image, which is
# what makes the bytes comparable (`12 § 8.93`).
$pnNoOs = & $Karat native $printCrate --no-os 2>&1
Check ($LASTEXITCODE -ne 0) "``karat native examples/no-os-print --no-os`` is refused"
Check (($pnNoOs | Out-String) -match 'needs an operating system') "the refusal says a print needs an operating system, by name"
$pnHosted = & $Karat build $printCrate 2>&1
Check ($LASTEXITCODE -eq 0) "``karat build examples/no-os-print`` is accepted: a hosted program prints"

# A number is the one thing a bare image still refuses to print: turning one into text allocates,
# and the byte-at-a-time routine a hosted print ends in is an import. The refusal is by name, at the
# site, and it writes no image.
$numSrc = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print-num.krt'
$numImg = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print-num.exe'
Remove-Item $numImg -ErrorAction SilentlyContinue
Set-Content -LiteralPath $numSrc -NoNewline -Encoding ascii -Value @'
fn main() -> i64 {
    let n = 41;
    println!("value {}", n);
    n
}
'@
$num = & $Karatn --bare $numSrc $numImg 2>&1
Check ($LASTEXITCODE -eq 65) "``karatn --bare`` refuses a number printed (exit 65)"
Check (($num | Out-String) -match 'a number printed') "the refusal says which feature it is: the number, not the print"
Check (-not (Test-Path $numImg)) "the refused print wrote no image"
Remove-Item $numSrc -ErrorAction SilentlyContinue

# ---- the loader ------------------------------------------------------------------------
#
# Maps one image at its preferred base, maps the 1 MiB window the crate writes into, calls the
# entry point, reads the window back, and gives the address space back — so the second image finds
# the same zeroed pages and the same free address the first one did. The window must be re-mapped
# for each run because 'MEM_RELEASE' takes the whole reservation with it.

function Load-Run([string]$path, [bool]$patchSyscall, [byte[]]$want, [bool]$usesHeap) {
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
    $uninit = [uint64](U32 $bytes ($opt + 12))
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
            flags = [uint64](U32 $bytes ($at + 36))
        }
    }
    $text = $secs | Where-Object { $_.name -eq '.text' }
    Check ($null -ne $text) "$name has a '.text' section"
    Check ($entryRva -ge $text.va -and $entryRva -lt ($text.va + $text.vsize)) "$name's entry point is inside '.text'"

    # ---- the one patched site ----
    $patched = 0
    if ($patchSyscall) {
        # The exit syscall is the one whose number is 'mov eax, 0x2C' — an image that prints carries
        # a second '0F 05' for the write, and that one has to keep working — followed by the
        # epilogue's 'leave; ret'. One site, asserted to be one.
        for ($i = 5; $i -le $bytes.Length - 4; $i++) {
            if ($bytes[$i] -eq 0x0F -and $bytes[$i + 1] -eq 0x05 -and
                $bytes[$i + 2] -eq 0xC9 -and $bytes[$i + 3] -eq 0xC3 -and
                $bytes[$i - 5] -eq 0xB8 -and $bytes[$i - 4] -eq 0x2C -and
                $bytes[$i - 3] -eq 0x00 -and $bytes[$i - 2] -eq 0x00 -and $bytes[$i - 1] -eq 0x00) {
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

    # ---- the arena, before the call: a section the file does not carry and the loader zeroed ----
    $bss = $secs | Where-Object { $_.name -eq '.bss' }
    $bssVa = [uint64]0
    if ($null -ne $bss) {
        $bssVa = $imageBase + $bss.va
        # '0x40000000' is read, '0x80000000' is write, '0x00000080' is uninitialised data — the
        # three bits that make a section a heap rather than a page of the file.
        Check (($bss.flags -band 0x40000000) -ne 0 -and ($bss.flags -band 0x80000000) -ne 0) "$name's '.bss' is readable and writable"
        Check (($bss.flags -band 0x00000080) -ne 0) "$name's '.bss' is uninitialised data, so the loader zeroes it"
        Check ($uninit -eq $bss.vsize) "$name counts its '.bss' in SizeOfUninitializedData"
        $head = New-Object byte[] 16
        [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]$bssVa), $head, 0, 16)
        $allZero = $true
        foreach ($b in $head) { if ($b -ne 0) { $allZero = $false; break } }
        Check $allZero "$name's arena is zeroed before the call — the bump pointer starts at nothing"
    } else {
        Check ($uninit -eq 0) "$name carries no '.bss', and says so (SizeOfUninitializedData is 0)"
    }

    # ---- call ----
    $entryAt = [IntPtr]([int64]($imageBase + $entryRva))
    $entry = [Runtime.InteropServices.Marshal]::GetDelegateForFunctionPointer($entryAt, [Action])
    $entry.Invoke()

    # ---- read back ----
    $after = New-Object byte[] $want.Length
    [Runtime.InteropServices.Marshal]::Copy($window, $after, 0, $want.Length)
    $same = $true
    for ($i = 0; $i -lt $want.Length; $i++) {
        if ($after[$i] -ne $want[$i]) { $same = $false; break }
    }
    $got = [Text.Encoding]::ASCII.GetString($after)
    Check $same ("$name wrote '{0}', which is what 'expected' says — {1} byte(s)" -f $got, $want.Length)

    # One byte past the message must still be zero: the program writes its fixed span and stops, and
    # a window that kept growing would mean a loop that did not.
    $tail = New-Object byte[] 1
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($dev + $want.Length)), $tail, 0, 1)
    Check ($tail[0] -eq 0) "$name left the byte after the message at zero"

    # ---- the arena, after the call: the bump pointer, and the first object in it ----
    $used = [uint64]0
    if ($null -ne $bss) {
        $np = New-Object byte[] 8
        [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]$bssVa), $np, 0, 8)
        $next = [BitConverter]::ToUInt64($np, 0)
        $end = $bssVa + $bss.vsize
        if ($usesHeap) {
            Check (($next -gt ($bssVa + 16)) -and ($next -le $end)) ("$name's bump pointer is inside the arena it was given (offset {0})" -f ($next - $bssVa))
            Check ((($next - $bssVa) % 16) -eq 0) "$name's bump pointer is sixteen-byte aligned"
            $used = $next - $bssVa
            $first = New-Object byte[] 32
            [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($bssVa + 16)), $first, 0, 32)
            $count = [BitConverter]::ToUInt64($first, 0)
            $word = [Text.Encoding]::ASCII.GetString($first, 8, 6)
            Check ($count -eq 6 -and $word -eq 'katrat') ("$name's first object is the six-byte string the program built ('{0}')" -f $word)
        } else {
            # A program that allocates nothing leaves the arena alone: the section is declared by
            # the image, and the bump pointer stays at zero until something asks (`12 § 8.91`).
            Check ($next -eq 0) "$name's arena was never touched — a program that allocates nothing takes no byte of it"
        }
    }

    # ---- give the address space back ----
    [void][NoOs.Native]::VirtualFree($window, [UIntPtr]0, $MEM_RELEASE)
    [void][NoOs.Native]::VirtualFree($at, [UIntPtr]0, $MEM_RELEASE)

    return [pscustomobject]@{ name = $name; bytes = $bytes.Length; base = $imageBase; entry = $entryRva; patched = $patched; sections = $sections; hasBss = ($null -ne $bss); arena = $used }
}

# ---- 1. the Rust backend's image, then the Karat-written compiler's ---------------------

$rust = Load-Run $rustImage $false $expected $false
$krtn = Load-Run $krtnImage $true $expected $false

# The two images are different sizes because the two compilers carry different runtime — the
# claim is about the bytes the same source writes, not about the bytes the compilers emit.
Check ($rust.bytes -ne $krtn.bytes) "the two images are different builds of the same source"
Check ($krtn.hasBss -and -not $rust.hasBss) "only the Karat-written compiler declares an arena for a crate that allocates nothing"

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

# ---- 3. the heap image: three ways, one 16-byte answer -------------------------------
#
# The evaluator's window has to be a file before it can be compared, which is what
# 'KARAT_MACHINE_DUMP' is for: the window is a 'Vec' and dies with the process, so without that
# variable the interpreter's answer would be the one nobody checked (`12 § 8.91`).

Remove-Item $dumpFile -ErrorAction SilentlyContinue
$outFile = [IO.Path]::GetTempFileName()
$errFile = [IO.Path]::GetTempFileName()
$env:KARAT_MACHINE_DUMP = $dumpFile
try {
    $p = Start-Process -FilePath $Karat -ArgumentList @('run', $heapCrate) -NoNewWindow -Wait -PassThru `
        -WorkingDirectory $heapCrate -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    $out = (Get-Content $outFile -Raw -ErrorAction SilentlyContinue)
    $err = (Get-Content $errFile -Raw -ErrorAction SilentlyContinue)
    Check ($p.ExitCode -eq 0) ("'karat run examples/no-os-heap' exits 0 (got {0})" -f $p.ExitCode)
    Check ([string]::IsNullOrWhiteSpace($out)) "'karat run examples/no-os-heap' prints nothing"
    Check ([string]::IsNullOrWhiteSpace($err)) "'karat run examples/no-os-heap' reports no diagnostic"
} finally {
    Remove-Item Env:\KARAT_MACHINE_DUMP -ErrorAction SilentlyContinue
    Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
}
Check (Test-Path $dumpFile) "'karat run' wrote the window 'KARAT_MACHINE_DUMP' asked for"
if (Test-Path $dumpFile) {
    $dump = [IO.File]::ReadAllBytes($dumpFile)
    Check ($dump.Length -eq 1048576) "the dumped window is the evaluator's 1 MiB machine"
    $same = $true
    for ($i = 0; $i -lt $heapExpected.Length; $i++) {
        if ($dump[$i] -ne $heapExpected[$i]) { $same = $false; break }
    }
    Check $same ("the evaluator wrote '{0}', which is what 'expected' says" -f [Text.Encoding]::ASCII.GetString($dump, 0, $heapExpected.Length))
    Remove-Item $dumpFile -ErrorAction SilentlyContinue
}

$heap = Load-Run $heapImage $true $heapExpected $true
Check ($heap.hasBss) "the heap image carries a '.bss' — the arena a program with no kernel allocates from"
Check ($heap.sections -eq 3) "the heap image has three sections: '.text', '.rdata', '.bss'"
Check (($heap.arena - $heapExpected.Length) -ge 16) "the heap image's arena was used for more than the window it wrote"

# ---- 4. two images, two entry points, two answers ---------------------------------------
#
# The same source, built twice with one word different, and the window says which function ran:
# 'MAIN' from the image that starts at `main`, 'ALT!' from the one that starts at `alt`. Neither
# name is reachable from the other — nothing in the crate calls `alt` — so the bytes in the window
# are the only evidence, and they are the evidence a loader would have.

$entryMain = Load-Run $entryImage $true $entryExpected $false
$entryOther = Load-Run $entryAlt $true $altExpected $false
Check ($entryMain.entry -ne $entryOther.entry) ("the two images start at different entries ({0:X} and {1:X})" -f $entryMain.entry, $entryOther.entry)
Check ($entryMain.sections -eq $entryOther.sections) "both images have the same shape: the flag moves the entry, not the layout"

# The evaluator is one image with one entry, and its answer is `expected` — the crate's own `main`.
Remove-Item $dumpFile -ErrorAction SilentlyContinue
$outFile = [IO.Path]::GetTempFileName()
$errFile = [IO.Path]::GetTempFileName()
$env:KARAT_MACHINE_DUMP = $dumpFile
try {
    $p = Start-Process -FilePath $Karat -ArgumentList @('run', $entryCrate) -NoNewWindow -Wait -PassThru `
        -WorkingDirectory $entryCrate -RedirectStandardOutput $outFile -RedirectStandardError $errFile
    Check ($p.ExitCode -eq 0) ("'karat run examples/no-os-entry' exits 0 (got {0})" -f $p.ExitCode)
    Check ((Get-Item $outFile).Length -eq 0) "'karat run examples/no-os-entry' prints nothing"
} finally {
    Remove-Item Env:\KARAT_MACHINE_DUMP -ErrorAction SilentlyContinue
    Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
}
if (Test-Path $dumpFile) {
    $dump = [IO.File]::ReadAllBytes($dumpFile)
    $same = $true
    for ($i = 0; $i -lt $entryExpected.Length; $i++) {
        if ($dump[$i] -ne $entryExpected[$i]) { $same = $false; break }
    }
    Check $same ("the evaluator's window says '{0}', which is what 'expected' says" -f [Text.Encoding]::ASCII.GetString($dump, 0, $entryExpected.Length))
    Remove-Item $dumpFile -ErrorAction SilentlyContinue
}

# ---- 5. a console, and the same bytes on it ---------------------------------------------
#
# The print image imports nothing — the same check section 1 makes of the other two images — so the
# bytes it puts on its two streams are the only thing it can say, and they have to be the crate's
# 'expected' and 'expected-err' unmodified. The newline that ends a line is part of the claim, which
# is why this section compares bytes rather than text.
#
# Running it is the honest measurement: a bare image is a whole process, so it is started as one,
# both streams redirected to files, and the number it returns is the value of `main`.

$pbytes = [IO.File]::ReadAllBytes($printImage)
$ppe = [int](U32 $pbytes 0x3C)
$popt = $ppe + 24
Check ((U32 $pbytes ($popt + 120)) -eq 0) "'no-os-print.exe' has no import table: directory #1 is '(0, 0)'"
Check ((U32 $pbytes ($popt + 124)) -eq 0) "and its import table has no size either"
Check (-not ([Text.Encoding]::ASCII.GetString($pbytes) -match 'kernel32')) "'kernel32' is not named anywhere in 'no-os-print.exe'"

$printExpected = Read-Raw (Join-Path $printCrate 'expected')
$printErrExpected = Read-Raw (Join-Path $printCrate 'expected-err')

$pout = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print.out'
$perr = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print.err'
Remove-Item $pout, $perr -ErrorAction SilentlyContinue
$rp = Start-Process -FilePath $printImage -NoNewWindow -Wait -PassThru `
    -RedirectStandardOutput $pout -RedirectStandardError $perr
Check ($rp.ExitCode -eq 0) ("the image exits 0 — ``main`` returns nothing, as it does when hosted (got {0})" -f $rp.ExitCode)
$gotOut = Read-Raw $pout
$gotErr = Read-Raw $perr
Check (Same $gotOut $printExpected) ("the image wrote the crate's 'expected', byte for byte ({0} of {1} byte(s))" -f $gotOut.Length, $printExpected.Length)
Check (Same $gotErr $printErrExpected) ("and the error stream carries 'expected-err' ({0} of {1} byte(s))" -f $gotErr.Length, $printErrExpected.Length)
if (-not (Same $gotOut $printExpected)) {
    Write-Host ("  image stdout: {0}" -f (($gotOut | ForEach-Object { $_ }) -join ',')) -ForegroundColor Yellow
    Write-Host ("  expected    : {0}" -f (($printExpected | ForEach-Object { $_ }) -join ',')) -ForegroundColor Yellow
}
Remove-Item $pout, $perr -ErrorAction SilentlyContinue

# The evaluator is the same crate and the same claim: what 'karat run' writes is what the image
# wrote, so a difference between the two engines would be a row here, not a surprise later.
$outFile = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print-run.out'
$errFile = Join-Path ([IO.Path]::GetTempPath()) 'no-os-print-run.err'
Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
$pr = Start-Process -FilePath $Karat -ArgumentList @('run', $printCrate) -NoNewWindow -Wait -PassThru `
    -WorkingDirectory $printCrate -RedirectStandardOutput $outFile -RedirectStandardError $errFile
Check ($pr.ExitCode -eq 0) ("'karat run examples/no-os-print' exits 0 (got {0})" -f $pr.ExitCode)
Check (Same (Read-Raw $outFile) $printExpected) "'karat run' writes the same stdout, byte for byte"
Check (Same (Read-Raw $errFile) $printErrExpected) "and the same stderr, byte for byte"
Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue

Remove-Item $krtnImage, $heapImage, $entryImage, $entryAlt, $printImage -ErrorAction SilentlyContinue

Write-Host ""
if ($failures.Count -eq 0) {
    Write-Host ("no-os: 2 image(s), {0:N0} B and {1:N0} B, both mapped at {2:X}, entries {3:X} and {4:X} into '.text', {5} byte(s) agreed" -f
        $rust.bytes, $krtn.bytes, $rust.base, $rust.entry, $krtn.entry, $expected.Length) -ForegroundColor Green
    Write-Host ("the compiler written in Karat writes the same 24 bytes as the Rust backend; {0} exit syscall turned into NOPs" -f ($rust.patched + $krtn.patched)) -ForegroundColor Green
    Write-Host ("heap: {0:N0} B, three sections, arena {1:N0} B used of the 1 MiB given, {2} byte(s) agreed three ways" -f
        $heap.bytes, $heap.arena, $heapExpected.Length) -ForegroundColor Green
    Write-Host ("entry: one source, two images, entries {0:X} and {1:X}, '{2}' and '{3}' written by the same crate" -f
        $entryMain.entry, $entryOther.entry, [Text.Encoding]::ASCII.GetString($entryExpected), [Text.Encoding]::ASCII.GetString($altExpected)) -ForegroundColor Green
    Write-Host ("print: {0:N0} B, no import table, {1} byte(s) on stdout and {2} on stderr — the crate's own 'expected' files, byte for byte" -f
        $pbytes.Length, $printExpected.Length, $printErrExpected.Length) -ForegroundColor Green
    exit 0
}
Write-Host ("{0} check(s) failed" -f $failures.Count) -ForegroundColor Red
exit 1
