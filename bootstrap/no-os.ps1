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
#      writes; a number, a boolean and a byte print the same way — each is one string and one syscall
#   8. the same crate under '--image=flat' — this repository's own 64-byte header — runs at three
#      addresses, one of them above four gigabytes, and the three images differ only in the bytes
#      the base is written in; '--image=flat' without '--bare' is refused in one sentence ('12 § 8.94')
#   9. six instructions a kernel starts with — 'hlt', 'cli', 'sti', 'outb', 'inb', 'rdtsc' — are names
#      in a bare image and refused by name in every engine that has an operating system; the cycle
#      counter is read twice around a spin and measured by *running* the image, and the five privileged
#      ones are read back with objdump as one 'F4', one 'FA', one 'FB', one 'EE' and one 'EC' inside a
#      wait with no exit ('12 § 8.95')
#  10. two contexts, two stacks, and a switch that saves six registers and one stack pointer: an image
#      that writes the same six lines as its crate's 'expected', three round trips in each direction,
#      and ends the process with the status the second context returned ('12 § 8.103')
#  11. a context that finishes hands control back instead of ending the process: three nested contexts,
#      a state word written by one and read by another across two handoffs, five lines and status 7 —
#      and all three ways a switch can be handed a block it cannot resume end with status 72 and no
#      words on either stream ('12 § 8.104')
#
#  12. a run queue of three contexts — four slices of eight work units each, twelve switches, each
#      task's own sum printed, and a clock that says every slice cost time — and the reason a slice
#      ends on work and not on an interrupt: 'cli', 'hlt' and 'sti' are names a bare image carries
#      and a ring-3 process may not execute, measured as status 0xC0000096 with nothing on either
#      stream ('12 § 8.105')
#  13. a gate written into that table — sixteen bytes, a code selector, a type word and a handler's
#      address taken with '__caddr', every field read back and compared — and 'lidt' ending the
#      process with 0xC0000096 anyway, because what it checks first is the caller and not the
#      descriptor: the table is a process's to build and a kernel's to install ('12 § 8.107')
#  14. an 'iretq' that lands — five words a crate writes (RIP, CS, RFLAGS, RSP, SS), a switch that
#      puts 'rsp' inside the crate's own block, and a transcript of four functions: 'hop', 'landed',
#      'fin', then status 0xC0000096; the one-instruction probe is 7,168 B and ends at 0xC0000005,
#      and the engines that have an operating system refuse the name ('12 § 8.108')
#  15. a 'lgdt' that cannot run — ten descriptors a crate builds, the ring-3 pair at the two indices
#      this process is already running on ('0x33' is descriptor 6, '0x2B' descriptor 5), a sixteen-byte
#      64-bit TSS descriptor whose base is the crate's own address reassembled from the bytes it wrote,
#      and 'lgdt' ending the process at 0xC0000096 while the one-instruction probe at address zero
#      answers the *same* status, because the operand is never read ('12 § 8.109')
#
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
    [string]$Karatn = (Join-Path $PSScriptRoot 'karatn\target\c\karatn.exe'),
    # The other 'karatn': 'karat native bootstrap/karatn' writes it with no C anywhere. Section 17
    # uses it when it is here, and says so when it is not, because a gate may not invent a build.
    [string]$KaratnNative = (Join-Path $PSScriptRoot 'karatn\target\exe\karatn.exe'),
    # A hidden mode, for the one thing a gate host can do exactly once: map a given base and call the
    # image there. Section 9 runs the mark image through it, in its own process ('12 § 8.99').
    [string]$FlatProbe = ''
)

$ErrorActionPreference = 'Stop'

# Every image and log this gate writes goes under one directory named for this run, because the
# images keep the process alive after the summary (a delegate and its threads outlive the script), and
# a later run then found its own files locked by the earlier one (12 § 8.99).
$gateTemp = Join-Path ([IO.Path]::GetTempPath()) ('no-os-' + $PID)
New-Item -ItemType Directory -Force -Path $gateTemp | Out-Null

if (-not (Test-Path $Karat)) {
    Write-Error "no karat binary at $Karat — build it with: cd tools/karat; cargo build --release -j4"
}

$repo = Split-Path $PSScriptRoot -Parent
$crate = Join-Path $repo 'examples\no-os'
$heapCrate = Join-Path $repo 'examples\no-os-heap'
$entryCrate = Join-Path $repo 'examples\no-os-entry'
$printCrate = Join-Path $repo 'examples\no-os-print'
$rustImage = Join-Path $crate 'target\exe\no-os.exe'
$krtnImage = Join-Path $gateTemp 'no-os-karatn.exe'
$heapImage = Join-Path $gateTemp 'no-os-heap.exe'
$heapSmall = Join-Path $gateTemp 'no-os-heap-64k.exe'
$entryImage = Join-Path $gateTemp 'no-os-entry.exe'
$entryAlt = Join-Path $gateTemp 'no-os-entry-alt.exe'
$printImage = Join-Path $gateTemp 'no-os-print.exe'
$dumpFile = Join-Path $gateTemp 'no-os-heap-window.bin'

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
[DllImport("kernel32", SetLastError = true)]
public static extern IntPtr GetCurrentProcess();
[DllImport("kernel32", SetLastError = true)]
public static extern bool TerminateProcess(IntPtr process, uint code);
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

# ---- ending ---------------------------------------------------------------------------------
#
# A host that has called a 'KRTIMG01' image cannot shut down: the next 'GC.Collect', and the exit
# itself, wait forever for a thread that never reaches a safepoint. So the gate does not exit — it
# terminates itself with the status it means to report, which is the same call a process makes when
# it exits, minus the wait ('12 § 8.99').
function Finish([int]$code) {
    # Terminating the process skips every buffer between this process and whoever reads its output:
    # a gate whose rows only reach a file when the file is written is a gate that reported nothing.
    # The two console streams are emptied here, before the call that cannot return.
    try { [Console]::Out.Flush() } catch { }
    try { [Console]::Error.Flush() } catch { }
    [void][NoOs.Native]::TerminateProcess([NoOs.Native]::GetCurrentProcess(), [uint32]$code)
    Start-Sleep -Seconds 10
}
# ---- the one-image mode ('-FlatProbe') ---------------------------------------------------
#
# Measured, and the reason this exists: a host that has mapped and unmapped one 'KRTIMG01' image at
# a base cannot map a second one at that base — the call ends the process with no window read and no
# exit status a test can see. A fresh process does the first image of its life perfectly, so the
# image that needs a base of its own is called from a process of its own. The child writes what the
# window says, names the bump pointer, and ends by killing itself: an image also leaves this host
# unable to shut down ('12 § 8.99').
if ($FlatProbe -ne '') {
    $bytes = [IO.File]::ReadAllBytes($FlatProbe)
    if ([Text.Encoding]::ASCII.GetString($bytes, 0, 8) -ne 'KRTIMG01') { [Environment]::Exit(3) }
    $base = U64 $bytes 16
    $entry = [uint64](U64 $bytes 24)
    $text = [int](U64 $bytes 32)
    $rdata = [int](U64 $bytes 40)
    $image = [uint64](U64 $bytes 56)
    $tpad = [int]([math]::Floor(($text + 4095) / 4096) * 4096)
    $rdataAt = 64 + $tpad
    $at = Map $base $image $PAGE_EXECUTE_READWRITE
    if ([IntPtr]::Zero -eq $at -or [uint64]$at.ToInt64() -ne $base) { [Environment]::Exit(4) }
    $code = New-Object byte[] $text
    [Array]::Copy($bytes, 64, $code, 0, $text)
    [Runtime.InteropServices.Marshal]::Copy($code, 0, [IntPtr]([int64]($base + 64)), $text)
    $rd = New-Object byte[] $rdata
    [Array]::Copy($bytes, $rdataAt, $rd, 0, $rdata)
    [Runtime.InteropServices.Marshal]::Copy($rd, 0, [IntPtr]([int64]($base + $rdataAt)), $rdata)
    $dev = [uint64]0x0000200000000000
    $window = Map $dev ([uint64](1 -shl 20)) $PAGE_READWRITE
    if ([IntPtr]::Zero -eq $window -or [uint64]$window.ToInt64() -ne $dev) { [Environment]::Exit(5) }
    $entryAt = [IntPtr]([int64]($base + $entry))
    $fn = [Runtime.InteropServices.Marshal]::GetDelegateForFunctionPointer($entryAt, [Action])
    $fn.Invoke()
    $win = New-Object byte[] 32
    [Runtime.InteropServices.Marshal]::Copy($window, $win, 0, 32)
    $bssAt = [uint64]([math]::Floor(($rdataAt + $rdata + 4095) / 4096) * 4096)
    $head8 = New-Object byte[] 8
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($base + $bssAt)), $head8, 0, 8)
    $bump = [uint64]([BitConverter]::ToUInt64($head8, 0)) - $base - $bssAt
    $lines = @(
        ('window=' + [Text.Encoding]::ASCII.GetString($win, 0, 10)),
        ('probe=' + [Text.Encoding]::ASCII.GetString($win, 24, 4)),
        ('bump=' + $bump)
    )
    [IO.File]::WriteAllLines($env:KARAT_FLAT_REPORT, $lines)
    Write-Host ("idt: {0:N0} B, no import table, {1} byte(s) on stdout: a 256-gate table counted by len, and sidt at ring 3 ending at the store rather than at the instruction — the two one-instruction images are 7,168 B each, 0xC0000096 and 0xC0000005" -f $idtBytes, $idtWant.Length) -ForegroundColor Green
    Write-Host ("gate: {0:N0} B, no import table, {1} byte(s) on stdout: one sixteen-byte gate built from a selector, a type word and `__caddr(handler)`, every field read back, one `lidt` and status 0xC0000096 — the table is the process's and the installation is not" -f $gtBytes, $gtWant.Length) -ForegroundColor Green
    Finish 0
}


$failures = @()
function Row([string]$tag, [string]$what) {
    Write-Host ("{0} {1}" -f $tag, $what)
    Add-Content -LiteralPath (Join-Path $gateTemp 'rows.log') -Value ("{0} {1}" -f $tag, $what) -Encoding UTF8
}

function Check([bool]$ok, [string]$what) {
    if ($ok) {
        Row 'ok  ' $what
    } else {
        Row 'FAIL' $what
        $script:failures += $what
    }
}

# A defect this repository knows about, on the record: not a pass (the gate did not prove the claim)
# and not a failure (nothing regressed) — the shape `tests/agree.ps1` uses for R60-01.
function Known([string]$what) {
    Row 'known' $what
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

# Bytes from a program that IS a process: its two streams go to two files and are read as bytes,
# because a console program's claim is about bytes and one of them is the newline at the end of a
# line ('12 § 8.101'). Two files rather than two pipes because this host has called bare images by
# the time these rows run, and a child started with a pipe redirect from that host does not come
# back — 'Start-Process -RedirectStandardOutput' is the shape 'Run-Say' already uses late in this
# file, and the read is shared so that a file the parent still has open can be read at all.
function Read-Shared([string]$path) {
    if (-not (Test-Path $path)) { return [byte[]]@() }
    $fs = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
    try {
        $ms = New-Object IO.MemoryStream
        $fs.CopyTo($ms)
        return $ms.ToArray()
    } finally { $fs.Close() }
}

function Read-SharedText([string]$path) {
    if (-not (Test-Path $path)) { return '' }
    $fs = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite')
    try {
        $sr = New-Object IO.StreamReader($fs)
        return $sr.ReadToEnd()
    } finally { $fs.Close() }
}

function Run-Bytes([string]$exe, [string[]]$argv = @(), [int]$timeoutMs = 8000) {
    $tag = [guid]::NewGuid().ToString('N')
    $out = Join-Path $gateTemp ('rb-' + $tag + '.out')
    $errf = Join-Path $gateTemp ('rb-' + $tag + '.err')
    $proc = Start-Process -FilePath $exe -ArgumentList $argv -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError $errf
    # `WaitForExit(ms)` with a redirected stream can answer false for a process that has *already*
    # exited — the handle is closed but the pipe is not drained, and .NET's wait ends on the stream
    # rather than on the process. That false negative is what "a bare entry point that returns an
    # i64 never exits" was: the image exited with 41 on every run and this helper said it had not.
    # So the timeout is followed by the one question that is honest, `HasExited`, and a short grace
    # before it is asked (`12 § 8.101`, `00 § Open`).
    $ended = $proc.WaitForExit($timeoutMs)
    if (-not $ended) {
        for ($i = 0; $i -lt 40 -and -not $proc.HasExited; $i++) { Start-Sleep -Milliseconds 50 }
        $ended = $proc.HasExited
    }
    if (-not $ended) {
        try { $proc.Kill() } catch { }
        try { $null = $proc.WaitForExit(3000) } catch { }
    }
    $code = if ($ended) { $proc.ExitCode } else { -1 }
    $proc.Dispose()
    $bytes = Read-Shared $out
    $err = Read-SharedText $errf
    Remove-Item $out, $errf -Force -ErrorAction SilentlyContinue
    [pscustomobject]@{ bytes = $bytes; err = $err; code = $code; ended = $ended }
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

$aliasImg = Join-Path $gateTemp 'no-os-alias.exe'
Remove-Item $aliasImg -ErrorAction SilentlyContinue
$alias = & $Karatn --no-os (Join-Path $crate 'src\main.krt') $aliasImg 2>&1
Check ($LASTEXITCODE -eq 0) "``karatn --no-os`` builds the same crate"
Check ((Test-Path $aliasImg) -and ((Get-FileHash $aliasImg).Hash -eq (Get-FileHash $krtnImage).Hash)) "``--no-os`` writes the same image as ``--bare``, byte for byte"
Remove-Item $aliasImg -ErrorAction SilentlyContinue
# The same source under the same flag, twice. An image is a function of its input and nothing
# else — and this is the check that said so when it was not true: `bytes(n)` did not mean `n`
# zero bytes in the C runtime, so the compiler's own image buffer carried three bytes of a freed
# source buffer into the PE header and two builds of one crate differed at byte 2 (`12 § 8.102`).
$againImg = Join-Path $gateTemp 'no-os-again.exe'
Remove-Item $againImg -ErrorAction SilentlyContinue
$again = & $Karatn --bare (Join-Path $crate 'src\main.krt') $againImg 2>&1
Check ($LASTEXITCODE -eq 0) "``karatn --bare`` builds the same crate a second time"
Check ((Test-Path $againImg) -and ((Get-FileHash $againImg).Hash -eq (Get-FileHash $krtnImage).Hash)) "the same source built twice is the same image, byte for byte"
Remove-Item $againImg -ErrorAction SilentlyContinue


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
$knos = & $Karatn (Join-Path $crate 'src\main.krt') (Join-Path $gateTemp 'no-os-os.exe') 2>&1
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
$badName = Join-Path $gateTemp 'no-os-entry-bad.exe'
$badArgs = Join-Path $gateTemp 'no-os-entry-args.exe'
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

# A number is printed the way a string is: the printer assembles the whole decimal string in its own
# frame and one 'NtWriteFile' writes it, so this probe is a run and not a refusal ('12 § 8.101').
# The nine shapes 'examples/no-os-num' claims are section 11; here it is the one shape.
$numSrc = Join-Path $gateTemp 'no-os-print-num.krt'
$numImg = Join-Path $gateTemp 'no-os-print-num.exe'
Remove-Item $numImg -ErrorAction SilentlyContinue
Set-Content -LiteralPath $numSrc -NoNewline -Encoding ascii -Value @'
fn main() -> i64 {
    let n = 41;
    println!("value {}", n);
    n
}
'@
$num = & $Karatn --bare $numSrc $numImg 2>&1
Check ($LASTEXITCODE -eq 0 -and (Test-Path $numImg)) "``karatn --bare`` builds a crate that prints a number"
$numRun = Run-Bytes $numImg
Check (Same $numRun.bytes ([Text.Encoding]::ASCII.GetBytes("value 41" + [char]10))) "and writes 'value 41' and one newline, byte for byte"
Check ($numRun.err.Length -eq 0) "with nothing on stderr"
# An entry point that names `i64` as its return type ends the process with that value as the exit
# status: 41 here, and measured at 7 and 0 as well. The earlier reading — "returns to a loader that
# is not there" — came from reading the bytes through a pipe, and the promise is now the language's
# (`12 § 8.101`, `00 § Open` is closed).
Check ($numRun.ended) "an entry point that returns an i64 ends the process"
Check ($numRun.ended -and $numRun.code -eq 41) ("and the value it returned is the status it exited with (got {0})" -f $numRun.code)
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
            # The block's eight-byte size word is first, then the object: a string built by '+'
            # takes the payload at block+8, so the count is at offset 8 of this copy and the bytes
            # at 16 — sixteen bytes past the arena's start is where the first block begins
            # (`12 § 8.96`).
            $first = New-Object byte[] 32
            [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($bssVa + 16)), $first, 0, 32)
            $count = [BitConverter]::ToUInt64($first, 8)
            $word = [Text.Encoding]::ASCII.GetString($first, 16, 6)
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

# The flat image is the one this repository defines rather than one a loader already knows: sixty-four
# bytes of header, then the bytes, mapped where they lie. So there is nothing to parse but the header,
# and the property to assert is the one the format exists for — every byte's file offset is its offset
# from the base, which makes the file one contiguous span a loader can copy in (`12 § 8.94`). The rest
# of the run is the loader above with three numbers changed.
# A flat image read without running it: the header's own arithmetic, which is the whole of what this
# repository's format claims, and no call. The halt image needs this one, because an instruction
# the operating system owns is not something this script may execute ('12 § 8.95').
function Flat-Head([string]$path) {
    $bytes = [IO.File]::ReadAllBytes($path)
    $name = Split-Path $path -Leaf
    Check ([Text.Encoding]::ASCII.GetString($bytes, 0, 8) -eq 'KRTIMG01') "$name begins with the magic 'KRTIMG01'"
    Check ((U32 $bytes 8) -eq 64) "$name's header is 64 bytes long, and says so"
    Check ((([uint64](U32 $bytes 12)) -band 1) -ne 0) "$name's flags say it imports nothing (bit 0)"
    $base = U64 $bytes 16
    $entry = [uint64](U64 $bytes 24)
    $text = [uint64](U64 $bytes 32)
    $rdata = [uint64](U64 $bytes 40)
    $bss = [uint64](U64 $bytes 48)
    $image = [uint64](U64 $bytes 56)
    $tpad = [uint64]([math]::Floor(($text + 4095) / 4096) * 4096)
    $rpad = [uint64]([math]::Floor(($rdata + 511) / 512) * 512)
    $rdataAt = [uint64](64 + $tpad)
    Check ($entry -ge 64 -and ($entry - 64) -lt $text) ("$name's entry 0x{0:X} is the {1}th byte of the code the file holds" -f $entry, ($entry - 64))
    Check ([uint64]$bytes.Length -eq ($rdataAt + $rpad)) ("$name is the header, then '.text' padded to a page, then '.rdata' — {0} bytes" -f $bytes.Length)
    Check ((($image % 4096) -eq 0) -and ($image -ge ($rdataAt + $rdata + $bss))) ("$name's mapped size 0x{0:X} is page-aligned and holds every section" -f $image)
    return [pscustomobject]@{ name = $name; bytes = $bytes.Length; base = $base; entry = $entry; text = $text; rdata = $rdata; bss = $bss; image = $image }
}

# The code the file holds, as bytes: '.text' starts at file offset 64, which is the format's one
# departure from a PE and the reason a flat image can be mapped by copying bytes.
function Text-Of([string]$path, [uint64]$text) {
    $bytes = [IO.File]::ReadAllBytes($path)
    return $bytes[64..(64 + [int]$text - 1)]
}

# objdump, because "the image carries 'hlt'" is a claim about instructions and the honest way to read
# instructions back is a disassembler this repository already uses for its PE images.
function Disasm([string]$path, [uint64]$text) {
    $bin = Join-Path $gateTemp ((Split-Path $path -Leaf) + '.text.bin')
    [IO.File]::WriteAllBytes($bin, (Text-Of $path $text))
    # The disassembly goes to a file, not through a pipe. A few thousand bytes of code is tens of
    # kilobytes of text, and a child whose stdout is a pipe that the caller only drains once the
    # child exits blocks when the pipe's buffer fills, while the caller blocks waiting for the exit:
    # five thousand seven hundred and sixty-nine bytes of '.text' was enough to do exactly that, and
    # the eight 'objdump' processes the hung gate left behind were all reading this one image.
    # '12 § 8.98'.
    $out = Join-Path $gateTemp ((Split-Path $path -Leaf) + '.text.dis')
    $err = Join-Path $gateTemp ((Split-Path $path -Leaf) + '.text.err')
    Remove-Item $out, $err -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $objdump -ArgumentList @('-D', '-b', 'binary', '-m', 'i386:x86-64', '-M', 'intel', $bin) -NoNewWindow -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    $rows = New-Object 'System.Collections.Generic.List[string]'
    if (Test-Path $out) { foreach ($l in [IO.File]::ReadAllLines($out)) { $rows.Add($l) } }
    if ((Test-Path $err) -and ((Get-Item $err).Length -gt 0)) { foreach ($l in [IO.File]::ReadAllLines($err)) { $rows.Add($l) } }
    return $rows.ToArray()
}

# The disassembly as rows: address, mnemonic, operand text. A checker that only counted mnemonics
# could not say *where* the wait goes, and "the byte after 'hlt' is a jump" is exactly the kind of
# claim that quietly passes when it is not true — objdump wraps a long instruction over two lines and
# the byte that follows 'F4' here is the first byte of `movabs`, not a jump.
function Disasm-Lines($dis) {
    # objdump separates its three columns with tabs, and the columns have to be split on those
    # rather than pattern-matched: the byte column is hex, so a byte can start with a letter that
    # reads exactly like the start of a mnemonic (`e9 d9 ff ff ff`). A line with two columns is the
    # tail of an instruction objdump wrapped, and it carries no mnemonic of its own.
    $out = @()
    foreach ($line in $dis) {
        $cols = $line -split "`t"
        if ($cols.Count -ge 3 -and $cols[0] -match '^\s*([0-9a-f]+):\s*$') {
            $text = $cols[2].Trim()
            if ($text -match '^([a-z][a-z.0-9]*)\s*(.*)$') {
                $at = [Convert]::ToInt64(($cols[0] -replace ':', '').Trim(), 16)
                $out += [pscustomobject]@{ at = $at; mn = $Matches[1]; arg = $Matches[2].Trim() }
            }
        }
    }
    return $out
}

# A refusal, run and read: the sentence an engine prints is a fact of the gate, and a native command
# whose output is piped into 'Out-String' can leave the caller waiting on a pipe that the child fills
# — the same shape as 'Disasm' above, so the same answer, a file ('12 § 8.98').
function Run-Say([string]$exe, [string[]]$argv) {
    $out = Join-Path $gateTemp 'karat-say.out'
    $err = Join-Path $gateTemp 'karat-say.err'
    Remove-Item $out, $err -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $exe -ArgumentList $argv -NoNewWindow -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    $rows = @()
    if (Test-Path $out) { $rows += [IO.File]::ReadAllLines($out) }
    if (Test-Path $err) { $rows += [IO.File]::ReadAllLines($err) }
    if ($rows.Count -eq 0) { $rows = @('') }
    return [pscustomobject]@{ code = $p.ExitCode; text = ($rows -join "`n") }
}

function Mnemonic-Count($dis, [string]$mn) {
    $n = 0
    foreach ($row in (Disasm-Lines $dis)) {
        if ($row.mn -eq $mn) { $n += 1 }
    }
    return $n
}

function Load-Run-Flat([string]$path, [bool]$patchSyscall, [byte[]]$want, [uint64]$wantBase, [int]$probeAt = -1, [byte[]]$probeWant = $null, [uint64]$wantBump = 0) {
    $bytes = [IO.File]::ReadAllBytes($path)
    $name = Split-Path $path -Leaf

    # ---- the header ----
    Check ([Text.Encoding]::ASCII.GetString($bytes, 0, 8) -eq 'KRTIMG01') "$name begins with the magic 'KRTIMG01'"
    Check ((U32 $bytes 8) -eq 64) "$name's header is 64 bytes long, and says so"
    $flags = [uint64](U32 $bytes 12)
    Check (($flags -band 1) -ne 0) "$name's flags say it imports nothing (bit 0)"
    $base = U64 $bytes 16
    Check ($base -eq $wantBase) ("$name is built for base 0x{0:X}" -f $wantBase)
    $entry = [uint64](U64 $bytes 24)
    $text = [uint64](U64 $bytes 32)
    $rdata = [uint64](U64 $bytes 40)
    $bss = [uint64](U64 $bytes 48)
    $image = [uint64](U64 $bytes 56)

    $tpad = [uint64]([math]::Floor(($text + 4095) / 4096) * 4096)
    $rpad = [uint64]([math]::Floor(($rdata + 511) / 512) * 512)
    $rdataAt = [uint64](64 + $tpad)
    Check ([uint64]$bytes.Length -eq ($rdataAt + $rpad)) ("$name is the header, then '.text' padded to a page, then '.rdata' — {0} bytes" -f $bytes.Length)
    Check ($entry -lt $rdataAt -and ($entry - 64) -lt $text) ("$name's entry {0:X} is the {1}th byte of the code the file holds" -f $entry, ($entry - 64))
    Check ((($image % 4096) -eq 0) -and ($image -ge ($rdataAt + $rdata + $bss))) ("$name's mapped size {0:X} is page-aligned and holds every section" -f $image)

    # ---- the one patched site ----
    $patched = 0
    if ($patchSyscall) {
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

    # ---- map: file offset 64 goes to base+64, because the format says those are the same number ----
    $at = Map $base $image $PAGE_EXECUTE_READWRITE
    Check ([IntPtr]::Zero -ne $at -and [uint64]$at.ToInt64() -eq $base) ("$name is mapped at the base in its header, 0x{0:X}" -f $base)
    $code = New-Object byte[] $text
    [Array]::Copy($bytes, 64, $code, 0, [int]$text)
    [Runtime.InteropServices.Marshal]::Copy($code, 0, [IntPtr]([int64]($base + 64)), [int]$text)
    $rd = New-Object byte[] $rdata
    [Array]::Copy($bytes, [int]$rdataAt, $rd, 0, [int]$rdata)
    [Runtime.InteropServices.Marshal]::Copy($rd, 0, [IntPtr]([int64]($base + $rdataAt)), [int]$rdata)
    # The identity, measured rather than assumed: two bytes a reader can name, at the address the
    # header's arithmetic gives them.
    $one = New-Object byte[] 1
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($base + 64)), $one, 0, 1)
    Check ($one[0] -eq $bytes[64]) "$name's first code byte is at base+64, where its file offset says"
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($base + $entry)), $one, 0, 1)
    Check ($one[0] -eq $bytes[[int]$entry]) ("$name's entry byte is at base+{0:X}, where its file offset says" -f $entry)

    # ---- the arena, before the call ----
    $bssAt = [uint64]([math]::Floor(($rdataAt + $rdata + 4095) / 4096) * 4096)
    if ($bss -eq 0) {
        Check (($flags -band 2) -eq 0) "$name's flags clear bit 1: there is nothing the file does not hold"
    } else {
        Check (($flags -band 2) -ne 0) "$name's flags set bit 1: the mapped size includes bytes the file does not hold"
        $head = New-Object byte[] 16
        [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($base + $bssAt)), $head, 0, 16)
        $allZero = $true
        foreach ($b in $head) { if ($b -ne 0) { $allZero = $false; break } }
        Check $allZero "$name's arena is zeroed before the call"
    }

    $dev = [uint64]0x0000200000000000
    $window = Map $dev ([uint64](1 -shl 20)) $PAGE_READWRITE
    Check ([IntPtr]::Zero -ne $window -and [uint64]$window.ToInt64() -eq $dev) ("$name's window is mapped at {0:X}" -f $dev)
    $before = New-Object byte[] 32
    [Runtime.InteropServices.Marshal]::Copy($window, $before, 0, 32)
    $zeroed = $true
    foreach ($b in $before) { if ($b -ne 0) { $zeroed = $false; break } }
    Check $zeroed "$name's window starts as zeroed pages"

    # ---- call ----
    $entryAt = [IntPtr]([int64]($base + $entry))
    $fn = [Runtime.InteropServices.Marshal]::GetDelegateForFunctionPointer($entryAt, [Action])
    $fn.Invoke()

    # ---- read back ----
    $after = New-Object byte[] $want.Length
    [Runtime.InteropServices.Marshal]::Copy($window, $after, 0, $want.Length)
    $got = [Text.Encoding]::ASCII.GetString($after)
    Check (Same $after $want) ("$name wrote '{0}', which is what 'expected' says — {1} byte(s)" -f $got, $want.Length)
    $tail = New-Object byte[] 1
    [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($dev + $want.Length)), $tail, 0, 1)
    Check ($tail[0] -eq 0) "$name left the byte after the message at zero"

    # ---- the two things a window cannot say: a literal still where it was, and the bump pointer ----
    if ($probeAt -ge 0) {
        $gotb = New-Object byte[] $probeWant.Length
        [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($dev + $probeAt)), $gotb, 0, $probeWant.Length)
        Check (Same $gotb $probeWant) ("{0} wrote '{1}' at window+{2} — the block a static object came from still holds it after free linked it" -f $name, [Text.Encoding]::ASCII.GetString($gotb), $probeAt)
    }
    $bumpUsed = [uint64]0
    if ($wantBump -gt 0 -and $bss -ne 0) {
        $head8 = New-Object byte[] 8
        [Runtime.InteropServices.Marshal]::Copy([IntPtr]([int64]($base + $bssAt)), $head8, 0, 8)
        $bumpUsed = [uint64]([BitConverter]::ToUInt64($head8, 0)) - $base - $bssAt
        Check ($bumpUsed -eq ($wantBump + 16)) ("{0}'s bump pointer is {1:N0} bytes past the arena's start — 16 for the head and word, then the {2:N0} the crate's 'arena_used' records" -f $name, $bumpUsed, $wantBump)
    }

    # ---- give the address space back ----
    [void][NoOs.Native]::VirtualFree($window, [UIntPtr]0, $MEM_RELEASE)
    [void][NoOs.Native]::VirtualFree($at, [UIntPtr]0, $MEM_RELEASE)

    return [pscustomobject]@{ name = $name; bytes = $bytes.Length; base = $base; entry = $entry; text = $text; rdata = $rdata; bss = $bss; image = $image; patched = $patched; bump = $bumpUsed }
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

$pout = Join-Path $gateTemp 'no-os-print.out'
$perr = Join-Path $gateTemp 'no-os-print.err'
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
$outFile = Join-Path $gateTemp 'no-os-print-run.out'
$errFile = Join-Path $gateTemp 'no-os-print-run.err'
Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue
$pr = Start-Process -FilePath $Karat -ArgumentList @('run', $printCrate) -NoNewWindow -Wait -PassThru `
    -WorkingDirectory $printCrate -RedirectStandardOutput $outFile -RedirectStandardError $errFile
Check ($pr.ExitCode -eq 0) ("'karat run examples/no-os-print' exits 0 (got {0})" -f $pr.ExitCode)
Check (Same (Read-Raw $outFile) $printExpected) "'karat run' writes the same stdout, byte for byte"
Check (Same (Read-Raw $errFile) $printErrExpected) "and the same stderr, byte for byte"
Remove-Item $outFile, $errFile -ErrorAction SilentlyContinue

# ---- 6. the header this repository defines, and a base it is told -----------------------
#
# '--image=flat' writes an image with nothing a loader already understands: sixty-four bytes this
# repository defines, then the bytes. Two claims, both measured here. The two flat images of one
# crate differ only in where they are built to live — same length, same sizes, same entry offset,
# and every differing byte is one of the absolute addresses — and each of them runs, mapped by this
# script at the base written in its own header. The third base is above four gigabytes, because the
# header holds a 64-bit address and a base of 0x400000 would not tell 'u64' from 'u32'.
#
# The fourth claim is the refusal: the flag without '--bare' is one sentence and one exit code,
# because a header with no import table cannot describe an image whose imports need one, and no
# image is written at all ('12 § 8.94').

$flatImage = Join-Path $gateTemp 'no-os-flat.bin'
$flatAlt = Join-Path $gateTemp 'no-os-flat-400000.bin'
$flatHigh = Join-Path $gateTemp 'no-os-flat-1g.bin'
$flatRefuse = Join-Path $gateTemp 'no-os-flat-refused.exe'
$src = Join-Path $crate 'src\main.krt'

function Write-Flat([string]$out, [string]$extra) {
    Remove-Item $out -ErrorAction SilentlyContinue
    if ($extra -eq '') {
        $line = (& $Karatn --bare --image=flat $src $out 2>&1 | Out-String)
    } else {
        $line = (& $Karatn --bare --image=flat $extra $src $out 2>&1 | Out-String)
    }
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $out)) {
        Write-Host ("FAIL build: 'karatn --bare --image=flat {0} examples/no-os/src/main.krt' exited {1}" -f $extra, $LASTEXITCODE) -ForegroundColor Red
        Write-Host $line -ForegroundColor Yellow
        exit 2
    }
}
Write-Flat $flatImage ''
Write-Flat $flatAlt '--base=0x400000'
Write-Flat $flatHigh '--base=0x100000000'

$flatDef = Load-Run-Flat $flatImage $true $expected ([uint64]0x140000000)
$flatLow = Load-Run-Flat $flatAlt $true $expected ([uint64]0x400000)
$flatBig = Load-Run-Flat $flatHigh $true $expected ([uint64]0x100000000)

# One source, three addresses: every number but the base is the same, in all three headers.
Check ($flatDef.bytes -eq $flatLow.bytes -and $flatDef.bytes -eq $flatBig.bytes) ("the three flat images are the same length ({0} bytes)" -f $flatDef.bytes)
Check ($flatDef.text -eq $flatLow.text -and $flatDef.text -eq $flatBig.text) ("the same '.text' length ({0} bytes) at every base" -f $flatDef.text)
Check ($flatDef.rdata -eq $flatLow.rdata -and $flatDef.rdata -eq $flatBig.rdata) ("the same '.rdata' length ({0} bytes) at every base" -f $flatDef.rdata)
Check ($flatDef.bss -eq $flatLow.bss -and $flatDef.bss -eq $flatBig.bss) ("the same '.bss' ({0} bytes) at every base" -f $flatDef.bss)
Check ($flatDef.entry -eq $flatLow.entry -and $flatDef.entry -eq $flatBig.entry) ("the entry is at offset {0:X} in the file at every base, because the base moved and the code did not" -f $flatDef.entry)
Check ((($flatLow.base) -eq ([uint64]0x400000)) -and (($flatBig.base) -eq ([uint64]0x100000000)) -and ($flatDef.base -eq ([uint64]0x140000000))) "each header carries the base it was built for, in 64 bits"

# The bytes: what moved is the addresses, and only the addresses — every differing byte lives past
# the header, in the eight-byte immediates the fixup pass wrote.
$a = [IO.File]::ReadAllBytes($flatImage)
$b = [IO.File]::ReadAllBytes($flatAlt)
$diff = 0
$inHeader = 0
$strayHeader = 0
for ($i = 0; $i -lt $a.Length; $i++) {
    if ($a[$i] -ne $b[$i]) {
        $diff += 1
        if ($i -ge 16 -and $i -lt 24) { $inHeader += 1 }
        elseif ($i -lt 64) { $strayHeader += 1 }
    }
}
Check ($inHeader -ge 1 -and $inHeader -le 8) ("the two headers disagree only in the bytes the base is written in ({0} of the field's 8)" -f $inHeader)
Check ($strayHeader -eq 0) "and in no other byte before the code: the magic, the length, the flags and the sizes are the same"
Check (($diff - $inHeader) -le 40) ("{0} byte(s) of the code hold the base, in the immediates the fixup pass wrote" -f ($diff - $inHeader))
Check ($flatDef.patched -eq 1 -and $flatLow.patched -eq 1 -and $flatBig.patched -eq 1) "each flat image ends its entry point with one exit syscall, patched to a call here"

# The two formats place the same code at the same offset inside it — the PE at RVA 4096+o, the flat
# image at 64+o — which is what makes the writer one function with three numbers rather than two.
Check (($flatDef.entry - 64) -eq ($krtn.entry - 4096)) ("both formats put the entry at the same {0}th byte of the code" -f ($flatDef.entry - 64))

Remove-Item $flatRefuse -ErrorAction SilentlyContinue
$refuse = (& $Karatn --image=flat $src $flatRefuse 2>&1 | Out-String)
Check ($LASTEXITCODE -eq 65) ("'--image=flat' without '--bare' exits 65 (got {0})" -f $LASTEXITCODE)
Check ($refuse -match 'add --bare \(12 . 8\.94\)') "and says which flag is missing, in the words the doc prints"
Check (-not (Test-Path $flatRefuse)) "and writes no image at all"
# ---- 7. the six instructions a kernel starts with ---------------------------------------------
#
# A program that is an operating system needs six instructions this language had no name for:
# 'hlt', 'cli', 'sti', 'outb(port, byte)', 'inb(port)' and 'rdtsc()'. Each is one or two bytes of
# code and no import, so they belong to a bare image and to nothing else: with an operating system
# present those instructions are the operating system's to issue, and the three hosted engines refuse
# the names — 'karat build', 'karat native' and 'karat run' each in its own words — and both sides of
# that line are measured here ('12 § 8.95').
#
# 'no-os-clock' is the half that can be measured by running it: two 'rdtsc' readings around a spin,
# and a byte saying whether the second was later than the first. The counter is readable from ring 3,
# which is why this half is a run rather than a disassembly. 'no-os-halt' is the half that cannot be
# run here — the first 'cli' would end the process — so its claim is the bytes, read back with
# objdump: one 'F4', one 'FA', one 'FB', one 'EE', one 'EC', and a 'hlt' inside a loop whose jump
# goes back to or below it, which is what waiting for an interrupt looks like.

$objdump = (Get-Command objdump -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $objdump -and (Test-Path 'C:\msys64\ucrt64\bin\objdump.exe')) {
    $objdump = 'C:\msys64\ucrt64\bin\objdump.exe'
}
Check ($null -ne $objdump) "objdump is here to read the eight bytes back as instructions"

$clockCrate = Join-Path $repo 'examples\no-os-clock'
$haltCrate = Join-Path $repo 'examples\no-os-halt'
$clockSrc = Join-Path $clockCrate 'src\main.krt'
$haltSrc = Join-Path $haltCrate 'src\main.krt'
$clockImage = Join-Path $gateTemp 'no-os-clock-flat.bin'
$haltImage = Join-Path $gateTemp 'no-os-halt-flat.bin'
$haltHosted = Join-Path $gateTemp 'no-os-halt-hosted.exe'

Remove-Item $clockImage, $haltImage, $haltHosted -ErrorAction SilentlyContinue
& $Karatn --bare --image=flat $clockSrc $clockImage 2>&1 | Out-Null
Check ($LASTEXITCODE -eq 0 -and (Test-Path $clockImage)) "'karatn --bare --image=flat' builds examples/no-os-clock"
& $Karatn --bare --image=flat $haltSrc $haltImage 2>&1 | Out-Null
Check ($LASTEXITCODE -eq 0 -and (Test-Path $haltImage)) "'karatn --bare --image=flat' builds examples/no-os-halt"

# ---- 7a. the clock: mapped, called, the window read back ----
$clockWant = Read-Expected (Join-Path $clockCrate 'expected')
Check ([Text.Encoding]::ASCII.GetString($clockWant) -eq '15428') ("examples/no-os-clock's 'expected' is the five bytes '15428'")
$clock = Load-Run-Flat $clockImage $true $clockWant ([uint64]0x140000000)
Check ($clock.patched -eq 1) "the clock image ends its entry point with one exit syscall, patched to a call here"

$clockHead = Flat-Head $clockImage
$clockDis = Disasm $clockImage $clockHead.text
Check ((Mnemonic-Count $clockDis 'rdtsc') -eq 2) ("objdump finds exactly two 'rdtsc' in the clock image's {0} bytes of code" -f $clockHead.text)
Check (((Mnemonic-Count $clockDis 'hlt') + (Mnemonic-Count $clockDis 'cli') + (Mnemonic-Count $clockDis 'sti') + (Mnemonic-Count $clockDis 'out') + (Mnemonic-Count $clockDis 'in')) -eq 0) "and none of the five privileged instructions, because this crate names none of them"

# ---- 7b. the halt: the header, then the instructions, and no call ----
$haltHead = Flat-Head $haltImage
$haltDis = Disasm $haltImage $haltHead.text
Check ((Mnemonic-Count $haltDis 'hlt') -eq 1) "the halt image carries one 'hlt'"
Check ((Mnemonic-Count $haltDis 'cli') -eq 1) "one 'cli'"
Check ((Mnemonic-Count $haltDis 'sti') -eq 1) "one 'sti'"
Check ((Mnemonic-Count $haltDis 'out') -eq 1) "one 'out dx, al', which is what 'outb(COM1, byte)' lowers to"
Check ((Mnemonic-Count $haltDis 'in') -eq 1) "one 'in al, dx', which is what 'inb(COM1 + 5)' lowers to"
Check ((Mnemonic-Count $haltDis 'rdtsc') -eq 0) "and no 'rdtsc': a crate gets the instructions it names, not the six it could name"

# The wait has no exit: the first jump after 'hlt' goes back to the loop's head, which is at or
# below 'hlt' itself — so the next thing the machine does after waiting is wait again.
$lines = Disasm-Lines $haltDis
$hltAt = -1
$jmpAt = -1
$jmpTo = -1
foreach ($row in $lines) {
    if ($hltAt -lt 0 -and $row.mn -eq 'hlt') { $hltAt = $row.at }
    elseif ($hltAt -ge 0 -and $jmpAt -lt 0 -and $row.mn -eq 'jmp') {
        $jmpAt = $row.at
        if ($row.arg -match '0x([0-9a-f]+)') { $jmpTo = [Convert]::ToInt64($Matches[1], 16) }
    }
}
Check ($hltAt -ge 0) "objdump finds the 'hlt' this crate wrote"
Check ($jmpAt -gt $hltAt -and $jmpTo -ge 0 -and $jmpTo -le $hltAt) ("the first jump after 'hlt' is at 0x{0:X} and goes back to 0x{1:X}, at or below the 'hlt' itself, so the wait has no exit" -f $jmpAt, $jmpTo)

# ---- 7c. with an operating system present, one sentence and no image ----
$said = (& $Karatn $haltSrc $haltHosted 2>&1 | Out-String)
Check ($LASTEXITCODE -eq 65) ("'karatn' without '--bare' exits 65 (got {0})" -f $LASTEXITCODE)
Check ($said -match 'is a machine instruction, and this image has an operating system') "'karatn' says the instruction is the machine's, not the language's"
Check (-not (Test-Path $haltHosted)) "and writes no image at all"

$cSaid = (& $Karat build $haltCrate 2>&1 | Out-String)
Check ($LASTEXITCODE -eq 3 -and $cSaid -match 'is not a builtin the .c. backend implements') ("'karat build' refuses the crate through C, exit 3: {0}" -f ($cSaid -split "`n")[0].Trim())
$nSaid = (& $Karat native $haltCrate --no-os --out $haltHosted 2>&1 | Out-String)
Check ($LASTEXITCODE -eq 3 -and $nSaid -match 'is not in the direct subset yet') ("'karat native --no-os' refuses it too, exit 3: {0}" -f ($nSaid -split "`n")[0].Trim())
$rSaid = (& $Karat run $haltCrate 2>&1 | Out-String)
Check ($LASTEXITCODE -ne 0 -and $rSaid -match 'unknown function') ("'karat run' has no such instruction either: {0}" -f ($rSaid -split "`n")[0].Trim())

# ---- 8. memory a program gives back ---------------------------------------------------------
#
# Section 6 left the arena a bump pointer: memory comes out of '.bss' and never goes back. That is
# enough for a compiler, which allocates once and keeps everything, and not enough for a program
# that builds and drops a buffer in a loop. The allocator now writes each block's size in front of
# it and keeps a list of the blocks a program hands back, and 'arena_used()' is the number that
# shows the list being used — the only way a crate with no imports can report it is the window
# ('12 § 8.96').
#
# What is proved here, in one run:
#   - 48 and 80 and 144 bytes wanted are carved as 64, 96 and 160 (the size word, then sixteen);
#     a join of seven bytes asks for 16, which is one 32-byte block;
#   - a 64-byte block that went back serves the next 48-byte request, and a 96-byte block serves
#     one too, and a 224-byte block serves 24 — the bump pointer does not move for any of them;
#   - a 160-byte block does not serve 224, so that one request is carved at the end;
#   - the block a re-used allocation lands in reads zero before it is written, which is the re-used
#     bytes being clean rather than the old contents being handed over;
#   - a literal's bytes are still there after the frees, and the bump pointer read straight out of
#     '.bss' agrees with the crate's own 'arena_used' count.

$freeCrate = Join-Path $repo 'examples\no-os-free'
$freeSrc = Join-Path $freeCrate 'src\main.krt'
$freeImage = Join-Path $gateTemp 'no-os-free-flat.bin'
Remove-Item $freeImage -ErrorAction SilentlyContinue
& $Karatn --bare --image=flat $freeSrc $freeImage 2>&1 | Out-Null
Check ($LASTEXITCODE -eq 0 -and (Test-Path $freeImage)) "'karatn --bare --image=flat' builds examples/no-os-free"
# The mark image is compiled here, before section 8's image is called: a child process started
# after a bare image has run in this host does not come back — measured, and the reason the
# compile sits beside the other one rather than beside the run that reads its window.
$markCrate = Join-Path $repo 'examples\no-os-mark'
$markSrc = Join-Path $markCrate 'src\main.krt'
$markImage = Join-Path $gateTemp 'no-os-mark-flat.bin'
Remove-Item $markImage -ErrorAction SilentlyContinue
& $Karatn --bare --image=flat --base=0x150000000 $markSrc $markImage 2>&1 | Out-Null
Check ($LASTEXITCODE -eq 0 -and (Test-Path $markImage)) "'karatn --bare --image=flat' builds examples/no-os-mark"
# The task-table image takes a base of its own for the same reason, and is compiled here for the
# same reason: a child process started after a bare image has run in this host does not come back.
$tasksCrate = Join-Path $repo 'examples\no-os-tasks'
$tasksSrc = Join-Path $tasksCrate 'src\main.krt'
$tasksImage = Join-Path $gateTemp 'no-os-tasks-flat.bin'
Remove-Item $tasksImage -ErrorAction SilentlyContinue
& $Karatn --bare --image=flat --base=0x160000000 $tasksSrc $tasksImage 2>&1 | Out-Null
Check ($LASTEXITCODE -eq 0 -and (Test-Path $tasksImage)) "'karatn --bare --image=flat' builds examples/no-os-tasks"

$freeWant = Read-Expected (Join-Path $freeCrate 'expected')
# 576 is the crate's own claim: 64 + 96 + 160 for the three zeroed arrays, 32 for the join, and 224
# for the one block that had to be carved after three blocks went back — the other three requests
# were served from the list, so the bump pointer did not move for them.
$free = Load-Run-Flat $freeImage $false $freeWant ([uint64]0x140000000) 24 ([Text.Encoding]::ASCII.GetBytes('racy')) ([uint64]576)

# The three refusals a program's own bug reaches are not run here: a zero is a no-op, and a pointer
# outside the arena, or one already on the list, is the same 'ud2' an index off the end becomes — a
# fault ends the process, and a gate cannot catch that. What can be counted is that the two routines
# end in one, so the image carries two more 'ud2's than the source's index checks would explain. The
# count is measured, not assumed: the message says what it found.
$freeHead = Flat-Head $freeImage
$freeDis = Disasm $freeImage $freeHead.text
Check ((Mnemonic-Count $freeDis 'ud2') -ge 2) ("the free image carries {0} 'ud2' — one where the arena ends and one where a pointer is refused" -f (Mnemonic-Count $freeDis 'ud2'))

# Both hosted engines refuse the crate, each in its own words, and the evaluator has no arena to
# count: the names belong to a bare image, the same way the six instructions do ('12 § 8.95').
$fC = Run-Say $Karat @('build', $freeCrate)
Check ($fC.code -eq 3 -and $fC.text -match 'is not a builtin the .c. backend implements') ("'karat build' refuses examples/no-os-free, exit 3: {0}" -f ($fC.text -split "`n")[0].Trim())
$fR = Run-Say $Karat @('run', $freeCrate)
Check ($fR.code -ne 0 -and $fR.text -match 'unknown function') ("'karat run' has no arena either: {0}" -f ($fR.text -split "`n")[0].Trim())

# ---- 9. memory a program takes back in one step ---------------------------------------------
#
# Section 8 kept a list of the blocks a program hands back, which answers "these bytes again". A
# kernel's per-request work asks the other question — "everything since here" — and a list cannot
# answer it: it holds blocks, not an order. 'arena_mark()' is the address the next object will
# start at; 'arena_release(mark)' puts the bump pointer back there and empties the list. The crate
# writes the numbers that make the difference visible ('12 § 8.99').
#
# What is proved here, in one run:
#   - a mark allocates nothing: the count at the mark is the count before it;
#   - a release puts it back — 320 becomes 160 — and the next 64-byte request is carved *at the
#     mark* rather than served from the block freed before it: byte 6 is 224, and it would be 160
#     if the release had kept the list;
#   - the twenty-four words a 'zeros(24)' handed out sum to 552, the four words to 6;
#   - the literal beside the raised bump pointer is still 'racy';
#   - and the release is one 'cmp' and one 'cmovb' more than the allocator's own 'cmovz', so a
#     mark under the arena's head is raised rather than carved below it.



$markWant = Read-Expected (Join-Path $markCrate 'expected')
# 448 is the crate's own count: 160 (the block the release forgot), 64 for the request after the
# release, and 224 for the twenty-four words after it. The bump pointer is at 464 and the count
# starts sixteen bytes past the arena's head.
#
# The image is built for 0x150000000 and called from a process of its own: one host maps one base
# once ('-FlatProbe' above), and the free image took 0x140000000 in section 8.
$markReport = Join-Path $gateTemp 'no-os-mark-report.txt'
Remove-Item $markReport -ErrorAction SilentlyContinue
$env:KARAT_FLAT_REPORT = $markReport
$markProc = Start-Process -FilePath 'pwsh' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-FlatProbe', $markImage) -PassThru -WindowStyle Hidden
$markEnded = $markProc.WaitForExit(60000)
Check $markEnded "the process that called the mark image ended within 60 s"
Remove-Item Env:\KARAT_FLAT_REPORT -ErrorAction SilentlyContinue
$markLines = if (Test-Path $markReport) { @(Get-Content $markReport) } else { @() }
Check ($markLines.Count -eq 3) "the child wrote three lines: the window, the probe bytes, the bump pointer"
$markWin = if ($markLines.Count -ge 1) { ($markLines[0] -split '=', 2)[1] } else { '' }
$markProbe = if ($markLines.Count -ge 2) { ($markLines[1] -split '=', 2)[1] } else { '' }
$markBump = if ($markLines.Count -ge 3) { [uint64](($markLines[2] -split '=', 2)[1]) } else { [uint64]0 }
$markBytes = if (Test-Path $markImage) { (Get-Item $markImage).Length } else { 0 }
# The child's Process object is disposed and dropped: a handle a script still names keeps this host
# from ending, and the gate has to end with a status ('12 § 8.99').
$markProc.Dispose()
$markProc = $null
Check ($markWin -eq [Text.Encoding]::ASCII.GetString($markWant)) ("the mark image wrote '{0}', which is what 'expected' says — {1} byte(s)" -f $markWin, $markWant.Length)
Check ($markProbe -eq 'racy') ("the literal at window+24 is still '{0}' after the release" -f $markProbe)
Check ($markBump -eq [uint64]464) ("the mark image's bump pointer is {0:N0} bytes past the arena's start — 16 for the head and word, then the crate's 448" -f $markBump)

$markHead = Flat-Head $markImage
$markDis = Disasm $markImage $markHead.text
Check ((Mnemonic-Count $markDis 'cmovb') -ge 1) ("the mark image carries {0} 'cmovb' — the release raising a mark under the arena's head" -f (Mnemonic-Count $markDis 'cmovb'))

$mC = Run-Say $Karat @('build', $markCrate)
Check ($mC.code -eq 3 -and $mC.text -match 'is not a builtin the .c. backend implements') ("'karat build' refuses examples/no-os-mark, exit 3: {0}" -f ($mC.text -split "`n")[0].Trim())
$mR = Run-Say $Karat @('run', $markCrate)
Check ($mR.code -ne 0 -and $mR.text -match 'unknown function') ("'karat run' has no arena either: {0}" -f ($mR.text -split "`n")[0].Trim())
# ---- 10. a task table, and one arena step per request -------------------------------------------
#
# Sections 8 and 9 asked a program what its arena looks like at the two moments a checker can see:
# after a free list served a request, and after a release put the bump pointer back. A kernel's
# scheduler asks the third question — what if every request is one of those, in a loop, over a table
# — and the answer is 'examples/no-os-tasks': two `zeros(4)` tables the scheduler keeps for its whole
# life, four tasks, three rounds, and inside each turn one mark, one `zeros(8 + 4t)`, one sum, one
# release.
#
# What is proved here, in one run:
#   - the four per-task totals are the four numbers the crate's comment computes — 168, 594, 1,440
#     and 2,850 — each folded into one byte with its own quotient, so a wrong total moves a digit;
#   - the largest count any request reached is 320: the two tables (128) plus the last task's
#     192-byte block, which is the request that asks for the most;
#   - after the last release the count is 128 — exactly the two tables — and the mark is the one
#     taken after the tables were carved, so `arena_mark() - kept` is 0 to the byte;
#   - a mark is an *address*, so the crate prints a difference and not an address: the window is
#     the same string wherever the image is mapped, which is what makes it comparable at all.
#
# The third base in this file (0x160000000), and the same reason: one host maps one base once.
$tasksWant = Read-Expected (Join-Path $tasksCrate 'expected')
$tasksReport = Join-Path $gateTemp 'no-os-tasks-report.txt'
Remove-Item $tasksReport -ErrorAction SilentlyContinue
$env:KARAT_FLAT_REPORT = $tasksReport
$tasksProc = Start-Process -FilePath 'pwsh' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-FlatProbe', $tasksImage) -PassThru -WindowStyle Hidden
$tasksEnded = $tasksProc.WaitForExit(60000)
Check $tasksEnded "the process that called the tasks image ended within 60 s"
Remove-Item Env:\KARAT_FLAT_REPORT -ErrorAction SilentlyContinue
$tasksLines = if (Test-Path $tasksReport) { @(Get-Content $tasksReport) } else { @() }
Check ($tasksLines.Count -eq 3) "the tasks child wrote three lines: the window, the probe bytes, the bump pointer"
$tasksWin = if ($tasksLines.Count -ge 1) { ($tasksLines[0] -split '=', 2)[1] } else { '' }
$tasksBump = if ($tasksLines.Count -ge 3) { [uint64](($tasksLines[2] -split '=', 2)[1]) } else { [uint64]0 }
$tasksBytes = if (Test-Path $tasksImage) { (Get-Item $tasksImage).Length } else { 0 }
$tasksProc.Dispose()
$tasksProc = $null
Check ($tasksWin -eq [Text.Encoding]::ASCII.GetString($tasksWant)) ("the tasks image wrote '{0}', which is what 'expected' says — {1} byte(s)" -f $tasksWin, $tasksWant.Length)
Check ($tasksBump -eq [uint64]144) ("the tasks image's bump pointer is {0:N0} bytes past the arena's start — 16 for the head and word, then the two tables' 128" -f $tasksBump)

$tasksHead = Flat-Head $tasksImage
$tasksDis = Disasm $tasksImage $tasksHead.text
# 'cmove' is what objdump calls the zero flag's conditional move, and it is the mark's: a bump pointer
# of zero — nothing carved yet — answers the arena's own head. 'cmovb' is the release raising a mark
# under that head, the pair section 9 measures one at a time.
Check ((Mnemonic-Count $tasksDis 'cmove') -ge 1) ("the tasks image carries {0} 'cmove' — the mark answering the arena's head before anything is carved" -f (Mnemonic-Count $tasksDis 'cmove'))
Check ((Mnemonic-Count $tasksDis 'cmovb') -ge 1) ("the tasks image carries {0} 'cmovb' — the release raising a mark under the arena's head" -f (Mnemonic-Count $tasksDis 'cmovb'))
Check ((Mnemonic-Count $tasksDis 'imul') -ge 1) ("the tasks image carries {0} 'imul' — '8 + 4t' and the request's own 'i * step'" -f (Mnemonic-Count $tasksDis 'imul'))

$tC = Run-Say $Karat @('build', $tasksCrate)
Check ($tC.code -eq 3 -and $tC.text -match 'is not a builtin the .c. backend implements') ("'karat build' refuses examples/no-os-tasks, exit 3: {0}" -f ($tC.text -split "`n")[0].Trim())
$tR = Run-Say $Karat @('run', $tasksCrate)
Check ($tR.code -ne 0 -and $tR.text -match 'unknown function') ("'karat run' has no arena either: {0}" -f ($tR.text -split "`n")[0].Trim())

# ---- 11. a number on the console ----------------------------------------------------------------
#
# Section 5 wrote a string through one syscall: the handle from the PEB, the length and the bytes,
# one 'NtWriteFile'. A number is the same call with a different buffer — the printer assembles the
# digits in its own frame — so what section 5 proved for a string holds for a number, and this
# section is the run that says so (`12 § 8.101`).
#
# 'examples/no-os-num' is nine shapes in one program, because a printer is wrong at its edges and
# nowhere else: zero, a small positive, a negative, a million, i64::MAX, i64::MIN, two booleans, and
# a 5,050 that only comes out right if a loop runs. The expectation is 74 bytes, and a console
# program's claim is bytes (`12 § 8.101`).
#
# Four engines write those bytes: the evaluator, the C backend's binary, and the image that imports
# nothing. The bare image is the one this section exists for, and the instruction is asserted on its
# '.text' as well as the header: "no import table" is only half the claim — the write has to be the
# syscall, not a call to a library that is not there.
#
# The ending is asserted, not hoped for: this image's entry point ends with the redeclared exit
# syscall, and measured on this machine that call does end the process with status 0. The row for it
# is a 'Check', and the 'Known' beside it is only the branch that would fire if the entry point
# returned a value instead — the one shape in this section that does return, and therefore returns
# to the loader and never exits ( 0 § Open, 12 § 8.101).

$numCrate = Join-Path $repo 'examples\no-os-num'
$numSrc = Join-Path $numCrate 'src\main.krt'
$numImage = Join-Path $gateTemp 'no-os-num-bare.exe'
$numWant = [IO.File]::ReadAllBytes((Join-Path $numCrate 'expected'))
Check ($numWant.Length -eq 74) ("examples/no-os-num's 'expected' is 74 bytes, and they are the whole claim (got {0})" -f $numWant.Length)

Remove-Item $numImage -ErrorAction SilentlyContinue
$numK = Run-Say $Karatn @('--bare', $numSrc, $numImage)
Check ($numK.code -eq 0 -and (Test-Path $numImage)) ("'karatn --bare' builds examples/no-os-num (exit {0})" -f $numK.code)

$nb = [IO.File]::ReadAllBytes($numImage)
$npe = [int](U32 $nb 0x3C)
$nopt = $npe + 4 + 20
Check ((U16 $nb $nopt) -eq 0x20B) "'no-os-num-bare.exe' is PE32+"
Check ((U32 $nb ($nopt + 120)) -eq 0 -and (U32 $nb ($nopt + 124)) -eq 0) "'no-os-num-bare.exe' has no import table: directory #1 is '(0, 0)'"
Check ([Text.Encoding]::ASCII.GetString($nb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"

$npRun = Run-Bytes $numImage
Check (Same $npRun.bytes $numWant) "the bare image wrote all 74 bytes of 'expected'"
Check ($npRun.err.Length -eq 0) "and nothing on the error stream"
Check ($npRun.ended) "the image ends itself"
Check ($npRun.ended -and $npRun.code -eq 0) ("and its entry point returns nothing, so the status is 0 (got {0})" -f $npRun.code)

$nrpRun = Run-Bytes $Karat @('run', $numCrate)
Check ($nrpRun.ended -and $nrpRun.code -eq 0) ("'karat run examples/no-os-num' exits 0 (got {0})" -f $nrpRun.code)
Check (Same $nrpRun.bytes $numWant) "the evaluator wrote the same 74 bytes"

$numBuilt = Run-Say $Karat @('build', $numCrate)
Check ($numBuilt.code -eq 0) ("'karat build examples/no-os-num' exits 0 (got {0})" -f $numBuilt.code)
$nExe = Join-Path $numCrate 'target\c\no-os-num.exe'
$ncpRun = if (Test-Path $nExe) { Run-Bytes $nExe } else { [pscustomobject]@{ bytes = [byte[]]@(); err = ''; code = -1; ended = $false } }
Check ($ncpRun.ended -and $ncpRun.code -eq 0) ("the binary 'karat build' linked exits 0 (got {0})" -f $ncpRun.code)
Check (Same $ncpRun.bytes $numWant) "and that binary wrote the same 74 bytes"

# The write is an instruction and not an import: the two syscalls in the image are counted.
$nsec = [int](U16 $nb ($npe + 4 + 2))
$noptSize = [int](U16 $nb ($npe + 4 + 16))
$ntable = $nopt + $noptSize
$ntextRaw = 0; $ntextSize = 0
for ($i = 0; $i -lt $nsec; $i++) {
    $at = $ntable + 40 * $i
    $secName = [Text.Encoding]::ASCII.GetString($nb, $at, 8).TrimEnd([char]0)
    if ($secName -eq '.text') { $ntextRaw = [int](U32 $nb ($at + 20)); $ntextSize = [int](U32 $nb ($at + 16)) }
}
Check ($ntextRaw -gt 0) ("'.text' is a section of the image ({0:N0} bytes at file offset {1:N0})" -f $ntextSize, $ntextRaw)
$nraw = $ntextRaw
$nend = $ntextRaw + $ntextSize
# objdump reads the image as a PE, through 'Run-Say': the stdout goes to a file and not through a
# pipe, which is the only shape that does not deadlock once this host has called images ('12 § 8.98').
$ndis = Run-Say $objdump @('-d', $numImage)
$nsyscall = @($ndis.text -split "`n" | Select-String -Pattern 'syscall').Count
Check ($nsyscall -eq 4) ("the image carries {0} 'syscall' — three writes and one exit — and no library behind any of them" -f $nsyscall)
Check (($ndis.text -split "`n" | Select-String -Pattern 'mov    \$0x2c,%eax').Count -eq 1) "exactly one of them is the exit: its syscall number is 0x2c, the redeclared 'NtTerminateProcess'"

# And the half still refused, in one sentence at exit 65: a fixed-point number, whose printer lays
# x87 state beside the text and needs a frame this image does not reserve.
$nFix = Join-Path $gateTemp 'no-os-num-fix.krt'
$nFixText = 'fn main() {' + [char]10 + '    let x = 3.5;' + [char]10 + '    println!("{:.2}", x);' + [char]10 + '}' + [char]10
[IO.File]::WriteAllText($nFix, $nFixText)
$nFixOut = Run-Say $Karatn @('--bare', $nFix, (Join-Path $gateTemp 'no-os-num-fix.exe'))
Check ($nFixOut.code -eq 65 -and $nFixOut.text -match 'lays x87 state') ("'karatn --bare' still refuses '{{:.2}}' by name, exit 65: {0}" -f ($nFixOut.text -split "`n")[0].Trim())

# ---- 12. a second context, and the switch between them -------------------------------------------
#
# Every section above is one stack. Section 10 is a scheduler that calls each task and waits for it:
# four tasks run to completion, one after another, and nothing in that table can be stopped in the
# middle. A kernel's scheduler needs the other shape — a context that can be left and entered again
# with a stack of its own — and 'examples/no-os-ctx' is the smallest crate that has one (`12 § 8.103`).
#
# Three names are the whole of it. `__ctx_new(entry, words, arg, parent)` carves a block out of the
# arena and writes eight words into its top: six callee-saved registers, the parent handle, the
# argument, and the entry; it answers a one-word handle whose only content is the new stack pointer.
# `__ctx_switch(from, to)` pushes those six, stores `rsp` in `from[0]`, loads `to[0]`, pops the six
# and `ret`s — and in a fresh frame the `ret` lands on a trampoline, which calls the entry with
# `(arg, handle, parent)`. Six round trips, three in each direction, are six lines and one status:
#
#   r0 0 / w0 40 / r1 5 / w1 41 / r2 10 / w2 42      and `worker` returns 3 — that is the status
#
#   - the image is built by `karatn --bare` alone, is a PE32+, and imports nothing: directory #1 is
#     `(0, 0)` and the string 'kernel32' is nowhere in it;
#   - run as a real process it writes the crate's own 'expected', byte for byte, with nothing on
#     stderr and status 3. The six numbers are values only one of the two frames holds, so a switch
#     that saved the wrong registers moves one of them and a switch that resumed in the wrong place
#     repeats or skips a line;
#   - the instruction is counted: five 'syscall's — three write routines and two exits, the entry
#     point's and the trampoline's, which has no frame to return to — exactly two sites of
#     `mov $0x2c,%eax`, exactly one absolute code address (the trampoline, written into the fresh
#     frame), and one `call *%rax` where the trampoline enters the context;
#   - the two full engines refuse the crate by name: `karat run` says a function is not a value it
#     has, and `karat build` says `__ctx_switch` is not a builtin the `c` backend implements.
#
# The ending is measured, not assumed. A context whose function returns ends the *process* with
# that value, because there is no supervisor to hand it to, and the exit passes `rcx = -1`:
# `NtTerminateProcess` refuses the handle `0` with `STATUS_INVALID_HANDLE`, which v1.23 found when
# the trampoline — the one exit with no frame to `leave` — executed `ud2` after it (`12 § 8.103`).

$ctxCrate = Join-Path $repo 'examples\no-os-ctx'
$ctxSrc = Join-Path $ctxCrate 'src\main.krt'
$ctxImage = Join-Path $gateTemp 'no-os-ctx.exe'
# Read as bytes and not as lines: a console program's claim is the newline at the end of a line too,
# and `Read-Expected` trims it — which is right for a window and wrong for stdout (`12 § 8.101`).
$ctxWant = Read-Raw (Join-Path $ctxCrate 'expected')
Check ($ctxWant.Length -eq 34) ("examples/no-os-ctx's 'expected' is 34 bytes — six lines, three rounds, each with its newline (got {0})" -f $ctxWant.Length)

Remove-Item $ctxImage -ErrorAction SilentlyContinue
$ctxK = Run-Say $Karatn @('--bare', $ctxSrc, $ctxImage)
Check ($ctxK.code -eq 0 -and (Test-Path $ctxImage)) ("'karatn --bare' builds examples/no-os-ctx (exit {0})" -f $ctxK.code)

$cb = [IO.File]::ReadAllBytes($ctxImage)
$cpe = [int](U32 $cb 0x3C)
$copt = $cpe + 4 + 20
Check ((U16 $cb $copt) -eq 0x20B) "'no-os-ctx.exe' is PE32+"
Check ((U32 $cb ($copt + 120)) -eq 0 -and (U32 $cb ($copt + 124)) -eq 0) "'no-os-ctx.exe' has no import table: directory #1 is '(0, 0)'"
Check ([Text.Encoding]::ASCII.GetString($cb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"

$ctxRun = Run-Bytes $ctxImage
Check (Same $ctxRun.bytes $ctxWant) "the image wrote all 34 bytes of 'expected' — six lines, three round trips"
Check ($ctxRun.err.Length -eq 0) "and nothing on the error stream"
Check ($ctxRun.ended) "the image ends itself — from the trampoline's exit, not the entry point's"
Check ($ctxRun.ended -and $ctxRun.code -eq 3) ("and the status is what 'worker' returned (got {0})" -f $ctxRun.code)

$ctxDis = Run-Say $objdump @('-d', $ctxImage)
$ctxSys = @($ctxDis.text -split "`n" | Select-String -Pattern 'syscall').Count
Check ($ctxSys -eq 6) ("the image carries {0} 'syscall' — three write routines and three exits: the entry point's, the trampoline's, and the refusal a switch shares (`12 § 8.104`)" -f $ctxSys)
Check (@($ctxDis.text -split "`n" | Select-String -Pattern 'mov    \$0x2c,%eax').Count -eq 3) "and exactly three of them end the process: three sites whose syscall number is 0x2c"
# Two code addresses, and no more: `worker`'s own, which the crate names as `__ctx_new`'s first
# argument, and the trampoline's, which a fresh frame carries where a return address would go. A
# third one would be a fixup nobody asked for; a missing one is a frame that `ret`s into nothing.
$ctextRva = [uint64]0; $ctextSize = [uint64]0
$csec = [int](U16 $cb ($cpe + 4 + 2))
$coptSize = [int](U16 $cb ($cpe + 4 + 16))
$ctable = $copt + $coptSize
for ($i2 = 0; $i2 -lt $csec; $i2++) {
    $at2 = $ctable + 40 * $i2
    $nm2 = [Text.Encoding]::ASCII.GetString($cb, $at2, 8).TrimEnd([char]0)
    if ($nm2 -eq '.text') { $ctextRva = [uint64](U32 $cb ($at2 + 12)); $ctextSize = [uint64](U32 $cb ($at2 + 8)) }
}
$cbase = [uint64](U64 $cb ($copt + 24))
$ctextLo = $cbase + $ctextRva
$ctextHi = $ctextLo + $ctextSize
$ctxAbs = 0
foreach ($ln in ($ctxDis.text -split "`n")) {
    $m2 = [regex]::Match($ln, 'movabs \$0x([0-9a-fA-F]+),')
    if ($m2.Success) {
        $v2 = [Convert]::ToUInt64($m2.Groups[1].Value, 16)
        if ($v2 -ge $ctextLo -and $v2 -lt $ctextHi) { $ctxAbs = $ctxAbs + 1 }
    }
}
Check ($ctxAbs -eq 2) ("{0} absolute code addresses in the image, both inside '.text' — 'worker', which the crate names, and the trampoline a fresh frame carries" -f $ctxAbs)
Check (@($ctxDis.text -split "`n" | Select-String -Pattern 'call   \*%rax').Count -eq 1) "and the trampoline enters the context with one 'call *%rax'"
Check (@($ctxDis.text -split "`n" | Select-String -Pattern 'mov    \$0xffffffffffffffff,%rcx').Count -eq 2) "and the two exits with no frame to leave pass the pseudo-handle '-1': '0' is not a handle and the syscall refuses it"

$cC = Run-Say $Karat @('build', $ctxCrate)
Check ($cC.code -eq 3 -and $cC.text -match 'is not a builtin the .c. backend implements') ("'karat build' refuses examples/no-os-ctx, exit 3: {0}" -f ($cC.text -split "`n")[0].Trim())
$cR = Run-Say $Karat @('run', $ctxCrate)
Check ($cR.code -ne 0 -and $cR.text -match 'is a function') ("'karat run' has no function values: {0}" -f ($cR.text -split "`n")[0].Trim())

Remove-Item $clockImage, $haltImage, $haltHosted -ErrorAction SilentlyContinue
# ---- 13. a context that finishes, and the parent it hands control back to -------------------------
#
# Section 12 ends a context by ending the process: a context function that returns takes its value
# to the terminator, because there was nobody to hand it back to. A scheduler cannot live with that —
# a task that finishes must not stop the machine — so 'examples/no-os-super' uses the other ending.
# '__ctx_exit(me)' marks this context done in element 2 of its handle, saves what is left of its
# stack, loads its parent's out of element 1, and returns into the parent's own switch, so the
# process lives and the parent's call answers ('12 § 8.104'). The handle is three elements now:
# 0 the stack pointer, 1 the parent, 2 whether the context has finished.
#
#   root spawns mid state 0 / mid 7 spawns leaf state 0 / leaf 107 running state 0 /
#   mid sees leaf state 1 / root sees mid state 1, and 'main' returns 7
#
# Five lines, and each is a fact the crate worked out before the tool was asked: a state word
# written by one context and read by another across a handoff, two handoffs into contexts that were
# themselves suspended (mid made leaf, so mid's switch is inside a switch), and the root running
# again after both of its children had finished. That is what this section asserts, byte for byte.
#
# The other half is what an image does when a switch is handed a block it cannot resume. Two
# programs are written here and neither is a crate: one switches twice into a context that has
# finished, the other exits a root that has no parent. Both end with status 72 and nothing on either
# stream — the routine that refuses has no frame of its own to build a sentence in, which is the
# same reason a store past the end of an array exits 70 with no words ('12 § 8.11') — and both are
# measured rather than described.

$supCrate = Join-Path $repo 'examples\no-os-super'
$supSrc = Join-Path $supCrate 'src\main.krt'
$supImage = Join-Path $gateTemp 'no-os-super.exe'
$supWant = Read-Raw (Join-Path $supCrate 'expected')
Check ($supWant.Length -eq 119) ("examples/no-os-super's 'expected' is 119 bytes — five lines, each with its newline (got {0})" -f $supWant.Length)

Remove-Item $supImage -ErrorAction SilentlyContinue
$supK = Run-Say $Karatn @('--bare', $supSrc, $supImage)
Check ($supK.code -eq 0 -and (Test-Path $supImage)) ("'karatn --bare' builds examples/no-os-super (exit {0})" -f $supK.code)

$sb = [IO.File]::ReadAllBytes($supImage)
$spe = [int](U32 $sb 0x3C)
$sopt = $spe + 4 + 20
Check ((U16 $sb $sopt) -eq 0x20B) "'no-os-super.exe' is PE32+"
Check ((U32 $sb ($sopt + 120)) -eq 0 -and (U32 $sb ($sopt + 124)) -eq 0) "'no-os-super.exe' has no import table: directory #1 is '(0, 0)'"
Check ([Text.Encoding]::ASCII.GetString($sb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"

$supRun = Run-Bytes $supImage
Check (Same $supRun.bytes $supWant) "the image wrote all 119 bytes of 'expected' — five lines, one state word read across two handoffs"
Check ($supRun.err.Length -eq 0) "and nothing on the error stream"
Check ($supRun.ended) "the image ends itself — from 'main', after both contexts had handed control back"
Check ($supRun.ended -and $supRun.code -eq 7) ("and the status is what 'main' returned once both children were done (got {0})" -f $supRun.code)

$supDis = Run-Say $objdump @('-d', $supImage)
Check (@($supDis.text -split "`n" | Select-String -Pattern 'syscall').Count -eq 6) "the image carries six 'syscall's — three writes and three exits, exactly as section 12 does"
Check (@($supDis.text -split "`n" | Select-String -Pattern 'mov    \$0x2c,%eax').Count -eq 3) "and three sites whose syscall number is 0x2c end the process"
Check (@($supDis.text -split "`n" | Select-String -Pattern 'mov    %rax,0x18\(%rcx\)').Count -eq 1) "one store into '0x18(%rcx)' — element 2: the state word a finishing context writes"
Check (@($supDis.text -split "`n" | Select-String -Pattern 'mov    0x10\(%rcx\),%rdx').Count -eq 1) "and one load out of '0x10(%rcx)' — element 1: the parent it hands control to"
Check (@($supDis.text -split "`n" | Select-String -Pattern 'call   \*%rax').Count -eq 1) "and the trampoline still enters a fresh context with one 'call *%rax'"

# The three refusals. Each program is one fact about a block a switch cannot resume: a context that
# has finished (element 2 says 1), a root with no parent (element 1 is 0), and a block whose stack
# was never saved (element 0 is 0). Each must end with status 72 and write nothing — a refusal is a
# status, not a sentence, because neither routine has a frame to build one in.
$bad1Text = 'fn w(arg: i64, me: [i64], parent: [i64]) -> i64 {' + [char]10 + '    __ctx_exit(me);' + [char]10 + '    0' + [char]10 + '}' + [char]10 + 'fn main() -> i64 {' + [char]10 + '    let root = zeros(3);' + [char]10 + '    let a = __ctx_new(w, 256, 1, root);' + [char]10 + '    __ctx_switch(root, a);' + [char]10 + '    __ctx_switch(root, a);' + [char]10 + '    0' + [char]10 + '}' + [char]10
$bad2Text = 'fn main() -> i64 {' + [char]10 + '    let root = zeros(3);' + [char]10 + '    __ctx_exit(root);' + [char]10 + '    0' + [char]10 + '}' + [char]10
$bad3Text = 'fn main() -> i64 {' + [char]10 + '    let root = zeros(3);' + [char]10 + '    let other = zeros(3);' + [char]10 + '    __ctx_switch(root, other);' + [char]10 + '    0' + [char]10 + '}' + [char]10
$badCases = @(
    @{ name = 'twice'; text = $bad1Text; why = 'a second switch into a context that has already finished' },
    @{ name = 'parentless'; text = $bad2Text; why = 'an exit from a root that has no parent' },
    @{ name = 'nosave'; text = $bad3Text; why = 'a switch into a block nothing has ever been saved into' }
)
foreach ($bc in $badCases) {
    $bsrc = Join-Path $gateTemp ('no-os-super-' + $bc.name + '.krt')
    $bimg = Join-Path $gateTemp ('no-os-super-' + $bc.name + '.exe')
    [IO.File]::WriteAllText($bsrc, $bc.text)
    Remove-Item $bimg -ErrorAction SilentlyContinue
    $bk = Run-Say $Karatn @('--bare', $bsrc, $bimg)
    Check ($bk.code -eq 0 -and (Test-Path $bimg)) ("'karatn --bare' builds {0} (exit {1})" -f $bc.why, $bk.code)
    $br = Run-Bytes $bimg
    Check ($br.ended -and $br.code -eq 72) ("and it ends with status 72: {0} (got {1})" -f $bc.why, $br.code)
    Check ($br.bytes.Length -eq 0 -and $br.err.Length -eq 0) "with nothing on either stream — a status, not a sentence"
}

$supC = Run-Say $Karat @('build', $supCrate)
Check ($supC.code -eq 3 -and $supC.text -match '__ctx_exit` is not a builtin the .c. backend implements') ("'karat build' refuses examples/no-os-super by name, exit 3: {0}" -f ($supC.text -split "`n")[0].Trim())
$supR = Run-Say $Karat @('run', $supCrate)
Check ($supR.code -ne 0 -and $supR.text -match 'is a function') ("'karat run' has no function values: {0}" -f ($supR.text -split "`n")[0].Trim())
# ---- 14. what a ring-3 process may not do, measured instead of asserted --------------------------
#
# '12 § 8.95' has said since v1.18 that a bare image *could* be called at ring 0 and "must never be
# called at ring 3: the first 'cli' would end the process" — and section 9 has disassembled those
# five instructions rather than running them, so the sentence had no number behind it. This section
# reads the number. Three programs, each one instruction, each built with '--bare' and each *run* as
# a process:
#
#   fn main() -> i64 { cli() ; 0 }   ends with status 0xC0000096, nothing on either stream
#   fn main() -> i64 { hlt() ; 0 }   and so does this
#   fn main() -> i64 { sti() ; 0 }   and this
#
# 0xC0000096 is STATUS_PRIVILEGED_INSTRUCTION: the encoding is right (section 9 proves the byte), the
# image imports nothing, and the instruction faults because CPL is 3. That is the ring-0 boundary in
# the machine's own words, and it is what a *preemptive* slice would have to cross ('12 § 8.105'): a
# timer's interrupt is taken through an interrupt table, and the table is a ring-0 object.
$privCases = @(
    @{ name = 'cli'; call = 'cli()'; why = 'the interrupt flag, which only ring 0 may clear' },
    @{ name = 'hlt'; call = 'hlt()'; why = 'the instruction a kernel waits in' },
    @{ name = 'sti'; call = 'sti()'; why = 'the one that sets the flag back' }
)
$privBytes = 0
foreach ($pc in $privCases) {
    $psrc = Join-Path $gateTemp ('no-os-priv-' + $pc.name + '.krt')
    $pimg = Join-Path $gateTemp ('no-os-priv-' + $pc.name + '.exe')
    [IO.File]::WriteAllText($psrc, 'fn main() -> i64 {' + [char]10 + '    ' + $pc.call + [char]10 + '    0' + [char]10 + '}' + [char]10)
    Remove-Item $pimg -ErrorAction SilentlyContinue
    $pk = Run-Say $Karatn @('--bare', $psrc, $pimg)
    Check ($pk.code -eq 0 -and (Test-Path $pimg)) ("'karatn --bare' builds a one-instruction program for {0} (exit {1})" -f $pc.call, $pk.code)
    $pb = [IO.File]::ReadAllBytes($pimg)
    $privPe = [int](U32 $pb 0x3C)
    $privOpt = $privPe + 4 + 20
    Check ((U32 $pb ($privOpt + 120)) -eq 0 -and (U32 $pb ($privOpt + 124)) -eq 0) ("{0}'s image has no import table: directory #1 is '(0, 0)'" -f $pc.call)
    Check ($pb.Length -eq 7168) ("and it is 7,168 B — one program, one instruction, nothing imported (got {0})" -f $pb.Length)
    $privBytes = $pb.Length
    $pr = Run-Bytes $pimg
    Check ($pr.ended -and $pr.code -eq -1073741674) ("running it ends with status 0xC0000096, STATUS_PRIVILEGED_INSTRUCTION: {0} (got {1})" -f $pc.why, $pr.code)
    Check ($pr.bytes.Length -eq 0 -and $pr.err.Length -eq 0) "with nothing on either stream — the process was ended, not answered"
    Remove-Item $pimg -ErrorAction SilentlyContinue
}

# ---- 15. a run queue, a quantum, and the clock that says a slice cost time -------------------------
#
# Section 13 ended a context; this section is the scheduler that uses an ending. Three contexts, a
# queue the root walks in a fixed order, and a quantum of work — eight units to a slice, four slices
# to a task — after which a task hands the machine back and is resumed where it stopped, until its
# last slice, which is an exit instead ('12 § 8.105').
#
#   round 0 state 0 0 0     each task took its first slice and handed the machine back
#   round 1 state 0 0 0
#   round 2 state 0 0 0
#   task 1 sum 78400 clock 1    the fourth slice is the last, so each task exits instead of
#   task 2 sum 78560 clock 1    switching, and element 2 of its handle reads 1 by the time the
#   task 3 sum 78720 clock 1    round's line is printed
#   round 3 state 1 1 1
#   round 4 state 1 1 1     the queue is walked again and nothing is switched into
#   switches 12             three tasks, four slices each, and 'main' returns the count
#
# The quantum is a budget of *work* and not of time, and that is a measured limit rather than a
# preference: a slice that ended on 'rdtsc' would end at a different point on every machine, and this
# gate compares 187 bytes, so the clock is the witness instead — each task reads it at its entry and
# its exit and prints 'clock 1' — and the slot a real timer would take is the ring-0 side of the
# boundary section 14 measures. A task's counters are locals: the handle is three elements and
# belongs to the routines, and the first draft of this crate, which wrote 'me[3]', ended in the index
# check's 'ud2' fault at 0xC000001D ('12 § 8.105').
$sliceCrate = Join-Path $repo 'examples\no-os-slice'
$sliceSrc = Join-Path $sliceCrate 'src\main.krt'
$sliceImage = Join-Path $gateTemp 'no-os-slice.exe'
$sliceWant = Read-Raw (Join-Path $sliceCrate 'expected')
Check ($sliceWant.Length -eq 187) ("examples/no-os-slice's 'expected' is 187 bytes — ten lines, each with its newline (got {0})" -f $sliceWant.Length)

Remove-Item $sliceImage -ErrorAction SilentlyContinue
$sliceK = Run-Say $Karatn @('--bare', $sliceSrc, $sliceImage)
Check ($sliceK.code -eq 0 -and (Test-Path $sliceImage)) ("'karatn --bare' builds examples/no-os-slice (exit {0})" -f $sliceK.code)

$lb = [IO.File]::ReadAllBytes($sliceImage)
$lpe = [int](U32 $lb 0x3C)
$lopt = $lpe + 4 + 20
Check ((U16 $lb $lopt) -eq 0x20B) "'no-os-slice.exe' is PE32+"
Check ((U32 $lb ($lopt + 120)) -eq 0 -and (U32 $lb ($lopt + 124)) -eq 0) "'no-os-slice.exe' has no import table: directory #1 is '(0, 0)'"
Check ([Text.Encoding]::ASCII.GetString($lb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"

$sliceRun = Run-Bytes $sliceImage
Check (Same $sliceRun.bytes $sliceWant) "the image wrote all 187 bytes of 'expected' — four rounds of a run queue, and each context's own sum and clock"
Check ($sliceRun.err.Length -eq 0) "and nothing on the error stream"
Check ($sliceRun.ended -and $sliceRun.code -eq 12) ("and the status is the number of switches (got {0})" -f $sliceRun.code)

$sliceDis = Run-Say $objdump @('-d', $sliceImage)
Check (@($sliceDis.text -split "`n" | Select-String -Pattern 'syscall').Count -eq 6) "the image carries six 'syscall's — three writes and three exits, exactly as sections 12 and 13 do"
Check (@($sliceDis.text -split "`n" | Select-String -Pattern 'mov    \$0x2c,%eax').Count -eq 3) "and three sites whose syscall number is 0x2c end the process"
Check (@($sliceDis.text -split "`n" | Select-String -Pattern 'mov    \$0xffffffffffffffff,%rcx').Count -eq 2) "and the two frame-less exits pass the pseudo-handle '-1'"
Check (@($sliceDis.text -split "`n" | Select-String -Pattern 'call   \*%rax').Count -eq 1) "and one 'call *%rax' — the trampoline every fresh context is entered through"
Check (@($sliceDis.text -split "`n" | Select-String -Pattern 'rdtsc').Count -eq 2) "and two 'rdtsc's: one read at each task's entry and one at its exit"

$sliceC = Run-Say $Karat @('build', $sliceCrate)
Check ($sliceC.code -eq 3 -and $sliceC.text -match 'cannot infer the type of `rdtsc\(\)`') ("'karat build' refuses examples/no-os-slice by name, exit 3: {0}" -f ($sliceC.text -split "`n")[0].Trim())
$sliceR = Run-Say $Karat @('run', $sliceCrate)
Check ($sliceR.code -ne 0 -and $sliceR.text -match 'is a function') ("'karat run' has no function values: {0}" -f ($sliceR.text -split "`n")[0].Trim())
$hostedOut = Join-Path $gateTemp 'no-os-slice-hosted.exe'
Remove-Item $hostedOut -ErrorAction SilentlyContinue
$sliceH = Run-Say $Karatn @($sliceSrc, $hostedOut)
Check ($sliceH.code -eq 65 -and $sliceH.text -match 'is a machine instruction') ("'karatn' without '--bare' refuses the clock by name, exit 65: {0}" -f ($sliceH.text -split "`n")[0].Trim())
Check (-not (Test-Path $hostedOut)) "and it wrote no image at all"

# ---- 16. an interrupt table a process can build, and two instructions it cannot use ---------------
#
# Section 14 measured three instructions that end a ring-3 process with 0xC0000096. The interrupt
# table is the fourth thing a kernel needs and the first one that is *memory*: 256 gates of sixteen
# bytes, and every byte of it is a process's to write. What a process cannot do is install it, and
# this section measures which half of that sentence is the wall, one instruction to a program:
#
#   fn main() -> i64 { lidt(4096) ; 0 }   ends with 0xC0000096 — installing a table is a ring-0 act
#   fn main() -> i64 { sidt(4096) ; 0 }   ends with 0xC0000005 — the instruction ran and the store
#                                        faulted, so *reading* the machine's table is permitted here
#
# The second status is the interesting one: STATUS_ACCESS_VIOLATION rather than
# STATUS_PRIVILEGED_INSTRUCTION means the machine does not enforce UMIP, and a ring-3 process may
# read the interrupt descriptor table it may not replace. Address 4,096 is the first page of the
# address space, which the loader reserves and never maps, so the fault is a fact about the
# instruction and not about the address that was chosen ('12 § 8.106').
$idtCases = @(
    @{ name = 'lidt'; call = 'lidt(4096)'; status = -1073741674; statusName = '0xC0000096 STATUS_PRIVILEGED_INSTRUCTION'; why = 'installing a table is a ring-0 act' },
    @{ name = 'sidt'; call = 'sidt(4096)'; status = -1073741819; statusName = '0xC0000005 STATUS_ACCESS_VIOLATION'; why = 'the instruction ran and its store faulted, so the machine does not enforce UMIP' }
)
foreach ($ic in $idtCases) {
    $isrc = Join-Path $gateTemp ('no-os-idt-' + $ic.name + '.krt')
    $iimg = Join-Path $gateTemp ('no-os-idt-' + $ic.name + '.exe')
    [IO.File]::WriteAllText($isrc, 'fn main() -> i64 {' + [char]10 + '    ' + $ic.call + [char]10 + '    0' + [char]10 + '}' + [char]10)
    Remove-Item $iimg -ErrorAction SilentlyContinue
    $ik = Run-Say $Karatn @('--bare', $isrc, $iimg)
    Check ($ik.code -eq 0 -and (Test-Path $iimg)) ("'karatn --bare' builds a one-instruction program for {0} (exit {1})" -f $ic.call, $ik.code)
    $ib = [IO.File]::ReadAllBytes($iimg)
    $ipe = [int](U32 $ib 0x3C)
    $iopt = $ipe + 4 + 20
    Check ((U32 $ib ($iopt + 120)) -eq 0 -and (U32 $ib ($iopt + 124)) -eq 0) ("{0}'s image has no import table: directory #1 is '(0, 0)'" -f $ic.call)
    Check ($ib.Length -eq 7168) ("and it is 7,168 B — one program, one instruction, nothing imported (got {0})" -f $ib.Length)
    $ir = Run-Bytes $iimg
    Check ($ir.ended -and $ir.code -eq $ic.status) ("running it ends with {0}: {1} (got {2})" -f $ic.statusName, $ic.why, $ir.code)
    Check ($ir.bytes.Length -eq 0 -and $ir.err.Length -eq 0) "with nothing on either stream — the process was ended, not answered"
}

# The crate is the table itself: 256 gates of two words, counted by 'len' rather than written as a
# literal, and then the one instruction above that is permitted. Its 'expected' is three lines and
# the status is the fourth fact, because a fault is not a line of output.
$idtCrate = Join-Path $repo 'examples\no-os-idt'
$idtSrc = Join-Path $idtCrate 'src\main.krt'
$idtImage = Join-Path $gateTemp 'no-os-idt.exe'
$idtWant = Read-Raw (Join-Path $idtCrate 'expected')
Check ($idtWant.Length -eq 45) ("examples/no-os-idt's 'expected' is 45 bytes — three lines, each with its newline (got {0})" -f $idtWant.Length)

Remove-Item $idtImage -ErrorAction SilentlyContinue
$idtK = Run-Say $Karatn @('--bare', $idtSrc, $idtImage)
Check ($idtK.code -eq 0 -and (Test-Path $idtImage)) ("'karatn --bare' builds examples/no-os-idt (exit {0})" -f $idtK.code)
$idtBytes = 0
if (Test-Path $idtImage) {
    $idb = [IO.File]::ReadAllBytes($idtImage)
    $idtBytes = $idb.Length
    $idpe = [int](U32 $idb 0x3C)
    $idopt = $idpe + 4 + 20
    Check ((U16 $idb $idopt) -eq 0x20B) "'no-os-idt.exe' is PE32+"
    Check ((U32 $idb ($idopt + 120)) -eq 0 -and (U32 $idb ($idopt + 124)) -eq 0) "'no-os-idt.exe' has no import table: directory #1 is '(0, 0)'"
    Check ([Text.Encoding]::ASCII.GetString($idb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"
    Check ($idb.Length -eq 8192) ("and it is 8,192 B (got {0})" -f $idb.Length)

    $idtRun = Run-Bytes $idtImage
    Check (Same $idtRun.bytes $idtWant) "the image wrote all 45 bytes of 'expected' — the table counted, the limit computed, and the instruction named"
    Check ($idtRun.err.Length -eq 0) "and nothing on the error stream"
    Check ($idtRun.ended -and $idtRun.code -eq -1073741819) ("and the status is 0xC0000005, the store's fault and not the instruction's (got {0})" -f $idtRun.code)
    Check ($idtRun.bytes.Length -eq $idtWant.Length) "the fourth line the crate would have printed next was never printed: the process ended at the store"

    $idtDis = Run-Say $objdump @('-d', $idtImage)
    Check (@($idtDis.text -split "`n" | Select-String -Pattern '0f 01 08').Count -eq 1) "the image carries one 'sidt (%rax)': '0F 01 /1', the byte section 9 would have predicted and the machine confirmed"
}
else {
    Check $false "'karatn --bare' wrote no image for examples/no-os-idt"
}

$idtC = Run-Say $Karat @('build', $idtCrate)
Check ($idtC.code -eq 3 -and $idtC.text -match '`sidt` is not a builtin the `c` backend implements') ("'karat build' refuses examples/no-os-idt by name, exit 3: {0}" -f ($idtC.text -split "`n")[0].Trim())
$idtR = Run-Say $Karat @('run', $idtCrate)
Check ($idtR.code -ne 0 -and $idtR.text -match 'unknown function `sidt`') ("'karat run' prints the three lines and then has no such function: {0}" -f (($idtR.text -split "`n") | Where-Object { $_ -match 'unknown function' } | Select-Object -First 1).Trim())
$idtH = Join-Path $gateTemp 'no-os-idt-hosted.exe'
Remove-Item $idtH -ErrorAction SilentlyContinue
$idtHosted = Run-Say $Karatn @($idtSrc, $idtH)
Check ($idtHosted.code -eq 65 -and $idtHosted.text -match 'is a machine instruction') ("'karatn' without '--bare' refuses the instruction by name, exit 65: {0}" -f ($idtHosted.text -split "`n")[0].Trim())
Check (-not (Test-Path $idtH)) "and it wrote no image at all"
# ---- 17. a gate in that table: sixteen bytes a process writes, and the instruction it still cannot use
#
# Section 16 left the table empty: 256 gates of zeros, and both instructions measured against an
# address that was a literal ('12 § 8.106'). This section fills gate 0, and this time the address
# belongs to the crate: '__bptr' answers the first payload byte of a block ('12 § 8.68'), so the
# table is memory this program owns, named without a literal anywhere. Three things go into that
# gate that a ring-3 process really has — a code selector, a type word, and a handler's address
# taken with '__caddr'.
#
# The crate proves the naming before it leans on it: one 'i64' goes in through the *array's* own
# store and comes back out through '__load8', byte by byte. That is the difference between "the
# bytes landed somewhere" and "the bytes landed in the table I declared", and it is the first line
# the image prints. Then sixteen bytes, every field read back and compared with what was written,
# and then 'lidt' — which ends the process with 0xC0000096 all the same, because the first thing it
# checks is the caller and not the descriptor ('12 § 8.107').
#
# The C route writes this image; when 'karat native bootstrap/karatn' has been built it writes the
# same bytes, and that row is here too, because an image that only one backend can write is an
# image of a backend and not of the language ('12 § 8.24').
$gtCrate = Join-Path $repo 'examples\no-os-gate'
$gtSrc = Join-Path $gtCrate 'src\main.krt'
$gtImage = Join-Path $gateTemp 'no-os-gate.exe'
$gtOffImage = Join-Path $gateTemp 'no-os-gate-native.exe'
$gtWant = Read-Raw (Join-Path $gtCrate 'expected')
$gtBytes = 0
Check ($gtWant.Length -eq 176) ("examples/no-os-gate's 'expected' is 176 bytes — eleven lines, each ending in a newline (got {0})" -f $gtWant.Length)

Remove-Item $gtImage -ErrorAction SilentlyContinue
$gtK = Run-Say $Karatn @('--bare', $gtSrc, $gtImage)
Check ($gtK.code -eq 0 -and (Test-Path $gtImage)) ("'karatn --bare' builds examples/no-os-gate (exit {0})" -f $gtK.code)
if (Test-Path $gtImage) {
    $gb = [IO.File]::ReadAllBytes($gtImage)
    $gtBytes = $gb.Length
    $gpe = [int](U32 $gb 0x3C)
    $gopt = $gpe + 4 + 20
    Check ((U16 $gb $gopt) -eq 0x20B) "'no-os-gate.exe' is PE32+"
    Check ((U32 $gb ($gopt + 120)) -eq 0 -and (U32 $gb ($gopt + 124)) -eq 0) "'no-os-gate.exe' has no import table: directory #1 is '(0, 0)'"
    Check ([Text.Encoding]::ASCII.GetString($gb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"
    Check ($gb.Length -eq 13824) ("and it is 13,824 B — a 4,096-byte table, a bump allocator, and sixteen stores (got {0})" -f $gb.Length)

    $gtRun = Run-Bytes $gtImage
    Check (Same $gtRun.bytes $gtWant) "the image wrote all 176 bytes of 'expected': the probe, the table counted by len, the four fields read back, the limit, and the instruction named"
    Check ($gtRun.err.Length -eq 0) "and nothing on the error stream"
    Check ($gtRun.ended -and $gtRun.code -eq -1073741674) ("and the status is 0xC0000096 — the same status an empty table gave, because the descriptor was never the problem (got {0})" -f $gtRun.code)
    Check ([Text.Encoding]::ASCII.GetString($gtRun.bytes).IndexOf('lidt returned') -lt 0) "the line after 'lidt' was never printed: the process ended at the instruction"

    $gtDis = Run-Say $objdump @('-d', $gtImage)
    Check (@($gtDis.text -split "`n" | Select-String -Pattern '0f 01 18').Count -eq 1) "the image carries one 'lidt (%rax)': '0F 01 /3', the byte section 16 predicted and the machine has now confirmed"
    Check (@($gtDis.text -split "`n" | Select-String -Pattern 'mov    %dl,\(%rcx\)').Count -eq 16) "and sixteen 'mov %dl,(%rcx)' — one store per byte of the gate, which is what a table is"

    if (Test-Path $KaratnNative) {
        Remove-Item $gtOffImage -ErrorAction SilentlyContinue
        $gtOn = Run-Say $KaratnNative @('--bare', $gtSrc, $gtOffImage)
        Check ($gtOn.code -eq 0 -and (Test-Path $gtOffImage)) ("the native 'karatn --bare' builds it too (exit {0})" -f $gtOn.code)
        if (Test-Path $gtOffImage) {
            $go = [IO.File]::ReadAllBytes($gtOffImage)
            Check (Same $go $gb) ("and writes the same {0:N0} B, byte for byte — the sixteen bytes are the language's and not a backend's" -f $gb.Length)
        }
        else {
            Check $false "the native 'karatn --bare' wrote no image for examples/no-os-gate"
        }
    }
    else {
        Known ("the native 'karatn' is not built here ({0}); 'bootstrap/karatn.ps1' is the gate that holds the two builds together" -f $KaratnNative)
    }
}
else {
    Check $false "'karatn --bare' wrote no image for examples/no-os-gate"
}

# The four engines that *have* an operating system, each in its own words. The refusal lands one
# name earlier than the instruction, and that is the finding: what a hosted engine cannot represent
# is the address, not the gate — '12 § 8.13' for the unit, '12 § 4' for the C backend.
$gtChk = Run-Say $Karat @('check', $gtCrate)
Check ($gtChk.code -eq 0 -and $gtChk.text -match '0 error') ("'karat check' accepts it whole: {0}" -f (($gtChk.text -split "`n") | Where-Object { $_ -match 'checked ' } | Select-Object -First 1).Trim())
$gtC = Run-Say $Karat @('build', $gtCrate)
Check ($gtC.code -eq 3 -and $gtC.text -match 'cannot infer the type of') ("'karat build' refuses at the address and not at the gate, exit 3: {0}" -f ($gtC.text -split "`n")[0].Trim())
$gtR = Run-Say $Karat @('run', $gtCrate)
Check ($gtR.code -ne 0 -and $gtR.text -match 'unknown function .__bptr.') ("'karat run' has no such function to call: {0}" -f (($gtR.text -split "`n") | Where-Object { $_ -match 'unknown function' } | Select-Object -First 1).Trim())
$gtHosted = Join-Path $gateTemp 'no-os-gate-hosted.exe'
Remove-Item $gtHosted -ErrorAction SilentlyContinue
$gtH = Run-Say $Karatn @($gtSrc, $gtHosted)
Check ($gtH.code -eq 65 -and $gtH.text -match 'writes to an address') ("'karatn' without '--bare' refuses the store by name, exit 65: {0}" -f ($gtH.text -split "`n")[0].Trim())
Check (-not (Test-Path $gtHosted)) "and it wrote no image at all"
# ---- 18. an 'iretq' that lands: five words a crate writes, popped by the machine ----------------
#
# Section 17 built a gate a ring-3 process may own and measured the instruction it still may not
# execute. 'iretq' is the other half of that boundary: it is what a kernel executes after taking an
# interrupt, and — with a frame that names ring 3 again — what puts a saved context back. It reads
# five words from the stack and *moves the stack pointer with them*: RIP, CS, RFLAGS, RSP and SS, in
# that order ('12 § 8.95', '12 § 8.108'). Nothing before v1.28 had a stack to hand it, because every
# image that ended at an instruction ended when the instruction was the last thing the process did.
#
# This crate hands it one. '__ctx_switch' ('12 § 8.88') saves the callee-saved words on the real
# stack, then loads the stack pointer out of a handle's word 0 and pops six words and a return
# address from it, so 'hop' is entered on a stack inside the crate's own 'zeros(2048)'. The prologue
# of 'hop' is 'push rbp; and rsp, -16; sub rsp, 1024', which leaves its 'rsp' a fixed distance below
# the handle's word 0 — and that distance is what this crate computes and writes the frame to. Then
# the machine pops it: 'hop' prints, 'iretq' lands in 'landed' with an RSP the crate chose, 'landed'
# returns to 'fin', and 'fin' prints and calls 'hlt'. Five functions, one process, one instruction in
# the middle of it.
#
# The arithmetic has one trap worth a row of its own: '__bptr' answers a payload that starts 8 bytes
# past a 64-byte-aligned header, so 'sa + 8192' is 8 modulo 16, 'and rsp, -16' moves the frame one
# word down, and 'iretq' faults loading a selector of zero. The crate takes 'sa + 8184' instead and
# prints both word indices before the switch, so the numbers are checked before the instruction
# rather than inferred from a status afterwards ('12 § 8.108').
#
# The one-instruction probe is here too, because it is the half of the claim the crate cannot make:
# 'iretq' alone, with no frame of its own, is a bare image of 7,168 B that ends at 0xC0000005 — and
# the engines that have an operating system refuse the name, each in its own words.
$irCrate = Join-Path $repo 'examples\no-os-iret'
$irSrc = Join-Path $irCrate 'src\main.krt'
$irImage = Join-Path $gateTemp 'no-os-iret.exe'
$irOffImage = Join-Path $gateTemp 'no-os-iret-native.exe'
$irProbeSrc = Join-Path $gateTemp 'no-os-iret-one.krt'
$irProbe = Join-Path $gateTemp 'no-os-iret-one.exe'
$irHosted = Join-Path $gateTemp 'no-os-iret-hosted.exe'
$irWant = Read-Raw (Join-Path $irCrate 'expected')
$irBytes = 0
Check ($irWant.Length -eq 112) ("examples/no-os-iret's 'expected' is 112 bytes — eleven lines, each ending in a newline (got {0})" -f $irWant.Length)

Remove-Item $irImage -ErrorAction SilentlyContinue
$irK = Run-Say $Karatn @('--bare', $irSrc, $irImage)
Check ($irK.code -eq 0 -and (Test-Path $irImage)) ("'karatn --bare' builds examples/no-os-iret (exit {0})" -f $irK.code)
if (Test-Path $irImage) {
    $ib = [IO.File]::ReadAllBytes($irImage)
    $irBytes = $ib.Length
    $ipe = [int](U32 $ib 0x3C)
    $iopt = $ipe + 4 + 20
    Check ((U16 $ib $iopt) -eq 0x20B) "'no-os-iret.exe' is PE32+"
    Check ((U32 $ib ($iopt + 120)) -eq 0 -and (U32 $ib ($iopt + 124)) -eq 0) "'no-os-iret.exe' has no import table: directory #1 is '(0, 0)'"
    Check ([Text.Encoding]::ASCII.GetString($ib).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"
    Check ($ib.Length -eq 10752) ("and it is 10,752 B — two handles, one 16,384-byte block, five frame words, one 'iretq' (got {0})" -f $ib.Length)

    $irRun = Run-Bytes $irImage
    Check (Same $irRun.bytes $irWant) "the image wrote all 112 bytes of 'expected': the alignment, the two word indices, five fields read back, and four lines from four functions"
    Check ($irRun.err.Length -eq 0) "and nothing on the error stream"
    Check ($irRun.ended -and $irRun.code -eq -1073741674) ("and the status is 0xC0000096 — the process ended at the 'hlt' in 'fin', 1,024 bytes above the frame it popped (got {0})" -f $irRun.code)
    Check ([Text.Encoding]::ASCII.GetString($irRun.bytes).IndexOf('switch returned') -lt 0) "'switch returned' was never printed: the switch did not come back, the frame did"
    Check ([Text.Encoding]::ASCII.GetString($irRun.bytes).IndexOf('hop returned') -lt 0) "and 'hop returned' was never printed either: 'iretq' did not fall through to the line after it"

    $irDis = Run-Say $objdump @('-d', $irImage)
    Check (@($irDis.text -split "`n" | Select-String -Pattern '48 cf').Count -eq 1) "the image carries one '48 CF' — the encoding v1.28 gave the language"
    Check (@($irDis.text -split "`n" | Select-String -Pattern 'iretq').Count -eq 1) "and objdump reads it back as exactly one 'iretq', in the one function that names it"

    if (Test-Path $KaratnNative) {
        Remove-Item $irOffImage -ErrorAction SilentlyContinue
        $irOn = Run-Say $KaratnNative @('--bare', $irSrc, $irOffImage)
        Check ($irOn.code -eq 0 -and (Test-Path $irOffImage)) ("the native 'karatn --bare' builds it too (exit {0})" -f $irOn.code)
        if (Test-Path $irOffImage) {
            $io = [IO.File]::ReadAllBytes($irOffImage)
            Check (Same $io $ib) ("and writes the same {0:N0} B, byte for byte — the frame the machine popped is the language's, not a backend's" -f $ib.Length)
        }
        else {
            Check $false "the native 'karatn --bare' wrote no image for examples/no-os-iret"
        }
    }
    else {
        Known ("the native 'karatn' is not built here ({0}); 'bootstrap/karatn.ps1' is the gate that holds the two builds together" -f $KaratnNative)
    }
}
else {
    Check $false "'karatn --bare' wrote no image for examples/no-os-iret"
}

# The probe: 'iretq' and nothing else. Its frame is whatever the process's own stack held, so the
# selector it loads is not a selector, and the fault is an access violation rather than a
# privileged-instruction one — the instruction executes at ring 3 and faults on its own operand.
[IO.File]::WriteAllText($irProbeSrc, 'fn main() -> i64 {' + [char]10 + '    iretq()' + [char]10 + '    0' + [char]10 + '}' + [char]10)
Remove-Item $irProbe -ErrorAction SilentlyContinue
$irPk = Run-Say $Karatn @('--bare', $irProbeSrc, $irProbe)
Check ($irPk.code -eq 0 -and (Test-Path $irProbe)) ("'karatn --bare' builds a program whose only instruction is 'iretq' (exit {0})" -f $irPk.code)
if (Test-Path $irProbe) {
    $prb = [IO.File]::ReadAllBytes($irProbe)
    $prbe = [int](U32 $prb 0x3C)
    $prbopt = $prbe + 4 + 20
    Check ((U32 $prb ($prbopt + 120)) -eq 0 -and (U32 $prb ($prbopt + 124)) -eq 0) "the probe has no import table: directory #1 is '(0, 0)'"
    Check ($prb.Length -eq 7168) ("and it is 7,168 B — one program, one instruction, nothing imported (got {0})" -f $prb.Length)
    $prbRun = Run-Bytes $irProbe
    Check ($prbRun.ended -and $prbRun.code -eq -1073741819) ("running it ends with status 0xC0000005 — it executed, and faulted on the frame it found (got {0})" -f $prbRun.code)
    Check ($prbRun.bytes.Length -eq 0 -and $prbRun.err.Length -eq 0) "with nothing on either stream"
    Remove-Item $irProbe -ErrorAction SilentlyContinue
}

# With an operating system present, 'iretq' is a machine instruction and not a language builtin —
# '12 § 8.95''s line, now with the instruction it was written for behind it.
$irH = Run-Say $Karatn @($irProbeSrc, $irHosted)
Check ($irH.code -eq 65) ("'karatn' without '--bare' exits 65 (got {0})" -f $irH.code)
Check ($irH.text -match '`iretq` is a machine instruction, and this image has an operating system') "'karatn' names 'iretq' and says the instruction is the machine's"
Check (-not (Test-Path $irHosted)) "and writes no image at all"

# The crate itself, four ways. 'check' accepts it because 'iretq' is a name the checker knows; the
# engines that would have to run it stop at the first name they cannot represent, and that name is
# 'hlt' or 'print' or '__bptr' — one word earlier than the instruction this section is about.
$irChk = Run-Say $Karat @('check', $irCrate)
Check ($irChk.code -eq 0 -and $irChk.text -match '0 error') ("'karat check' accepts the crate whole: {0}" -f (($irChk.text -split "`n") | Where-Object { $_ -match 'checked ' } | Select-Object -First 1).Trim())
$irC = Run-Say $Karat @('build', $irCrate)
Check ($irC.code -eq 3 -and $irC.text -match 'is not a builtin the .c. backend implements') ("'karat build' refuses it through C, exit 3: {0}" -f ($irC.text -split "`n")[0].Trim())
$irN = Run-Say $Karat @('native', $irCrate, '--no-os', '--out', $irHosted)
Check ($irN.code -eq 3 -and $irN.text -match 'needs an operating system') ("'karat native --no-os' refuses it too, exit 3: {0}" -f ($irN.text -split "`n")[0].Trim())
$irR = Run-Say $Karat @('run', $irCrate)
Check ($irR.code -ne 0 -and $irR.text -match 'unknown function .__bptr.') ("'karat run' has no such function to call: {0}" -f (($irR.text -split "`n") | Where-Object { $_ -match 'unknown function' } | Select-Object -First 1).Trim())

Remove-Item $krtnImage, $heapImage, $entryImage, $entryAlt, $printImage, $flatImage, $flatAlt, $flatHigh, $freeImage, $markImage, $tasksImage, $numImage, $ctxImage, $supImage, $sliceImage -ErrorAction SilentlyContinue
Remove-Item $idtImage -ErrorAction SilentlyContinue
Remove-Item $gtImage, $gtOffImage, $gtHosted -ErrorAction SilentlyContinue
# ---- 19. a 'lgdt' that cannot run: a GDT a crate builds, with a TSS descriptor in it -------------
#
# Sections 17 and 18 measured two halves of one boundary: a process can build an interrupt table
# and a return frame, and it can install neither the table nor the instruction that pops the frame.
# 'lgdt' is the third register of that '0F 01' family — /2 beside lidt's /3 and sidt's /1 — and it
# decides something a ring-3 process has no business deciding: the selectors its own CS and SS
# name. The crate can name every byte of the table the register would load and cannot load it.
#
# The table is data, and data is what a ring-3 image can build: ten descriptors, laid out where the
# selectors this process is already running on point. CS is 0x33 and SS is 0x2B (section 18 read
# both out of a real frame), a selector is an index times eight, so 0x33 is descriptor 6 and 0x2B is
# descriptor 5: the ring-3 code segment sits at 6 and the ring-3 data segment at 5, ring-0 code and
# data at 1 and 2, zero at 0, 3 and 4, and at 8 and 9 — the two slots a sixteen-byte descriptor
# needs — the descriptor a kernel needs and a process cannot reach, a 64-bit available TSS. Eight
# of those sixteen bytes are an address this crate computed rather than a constant: they are written
# one 'store8' at a time and reassembled from the bytes afterwards, so a byte in the wrong half
# would not sum to the address.
#
# The limits come from 'len' and not from a literal — 79 over an eighty-byte table, 103 over the
# 104-byte TSS — and every field is read back before the instruction is named. Then 'lgdt' answers
# 0xC0000096 and the line after it never prints.
#
# The probe is the instruction alone with an address of zero: 7,168 B, 0xC0000096, nothing on
# either stream. Address zero is not mapped and the status is not an access violation, and that is
# the finding section 18 could not make: a privilege fault is decided before the operand is read.
$gdCrate = Join-Path $repo 'examples\no-os-gdt'
$gdSrc = Join-Path $gdCrate 'src\main.krt'
$gdImage = Join-Path $gateTemp 'no-os-gdt.exe'
$gdOffImage = Join-Path $gateTemp 'no-os-gdt-native.exe'
$gdProbeSrc = Join-Path $gateTemp 'no-os-gdt-one.krt'
$gdProbe = Join-Path $gateTemp 'no-os-gdt-one.exe'
$gdHosted = Join-Path $gateTemp 'no-os-gdt-hosted.exe'
$gdWant = Read-Raw (Join-Path $gdCrate 'expected')
$gdBytes = 0
Check ($gdWant.Length -eq 238) ("examples/no-os-gdt's 'expected' is 238 bytes — fourteen lines, each ending in a newline (got {0})" -f $gdWant.Length)

Remove-Item $gdImage -ErrorAction SilentlyContinue
$gdK = Run-Say $Karatn @('--bare', $gdSrc, $gdImage)
Check ($gdK.code -eq 0 -and (Test-Path $gdImage)) ("'karatn --bare' builds examples/no-os-gdt (exit {0})" -f $gdK.code)
if (Test-Path $gdImage) {
    $gb = [IO.File]::ReadAllBytes($gdImage)
    $gdBytes = $gb.Length
    $gdpe = [int](U32 $gb 0x3C)
    $gdopt = $gdpe + 4 + 20
    Check ((U16 $gb $gdopt) -eq 0x20B) "'no-os-gdt.exe' is PE32+"
    Check ((U32 $gb ($gdopt + 120)) -eq 0 -and (U32 $gb ($gdopt + 124)) -eq 0) "'no-os-gdt.exe' has no import table: directory #1 is '(0, 0)'"
    Check ([Text.Encoding]::ASCII.GetString($gb).IndexOf('kernel32') -lt 0) "and the string 'kernel32' is nowhere in it"
    Check ($gb.Length -eq 17920) ("and it is 17,920 B — three blocks, ten descriptors, one 'lgdt' (got {0})" -f $gb.Length)

    $gdRun = Run-Bytes $gdImage
    Check (Same $gdRun.bytes $gdWant) "the image wrote all 238 bytes of 'expected': four descriptor byte rows, one TSS limit and type, two reassembled bases, and one limit from 'len'"
    Check ($gdRun.err.Length -eq 0) "and nothing on the error stream"
    Check ($gdRun.ended -and $gdRun.code -eq -1073741674) ("and the status is 0xC0000096 — 'lgdt' at ring 3 is a privileged instruction, not a bad operand (got {0})" -f $gdRun.code)
    Check ([Text.Encoding]::ASCII.GetString($gdRun.bytes).IndexOf('lgdt returned') -lt 0) "'lgdt returned' was never printed: the instruction is the last thing this process does"

    $gdDis = Run-Say $objdump @('-d', $gdImage)
    Check (@($gdDis.text -split "`n" | Select-String -Pattern '0f 01 10').Count -eq 1) "the image carries one '0F 01 10' — the encoding v1.29 gave the language"
    Check (@($gdDis.text -split "`n" | Select-String -Pattern 'lgdt').Count -eq 1) "and objdump reads it back as exactly one 'lgdt', in the one function that names it"
    Check (@($gdDis.text -split "`n" | Select-String -Pattern '0f 01 18').Count -eq 0) "with no 'lidt' in this image"
    Check (@($gdDis.text -split "`n" | Select-String -Pattern '0f 01 08').Count -eq 0) "and no 'sidt' either: one register is loaded, and it is the global one"

    if (Test-Path $KaratnNative) {
        Remove-Item $gdOffImage -ErrorAction SilentlyContinue
        $gdOn = Run-Say $KaratnNative @('--bare', $gdSrc, $gdOffImage)
        Check ($gdOn.code -eq 0 -and (Test-Path $gdOffImage)) ("the native 'karatn --bare' builds it too (exit {0})" -f $gdOn.code)
        if (Test-Path $gdOffImage) {
            $go = [IO.File]::ReadAllBytes($gdOffImage)
            Check (Same $go $gb) ("and writes the same {0:N0} B, byte for byte — the table is the crate's and the encoding is the language's" -f $gb.Length)
        }
        else {
            Check $false "the native 'karatn --bare' wrote no image for examples/no-os-gdt"
        }
    }
    else {
        Known ("the native 'karatn' is not built here ({0}); 'bootstrap/karatn.ps1' is the gate that holds the two builds together" -f $KaratnNative)
    }
}
else {
    Check $false "'karatn --bare' wrote no image for examples/no-os-gdt"
}

# The probe: 'lgdt' and nothing else, given address zero. Nothing is read from that address, so the
# status is the same one the full crate gets, and the difference between this probe and section
# 18's is the finding: 'iretq' reached the memory and faulted on it; this one never gets that far.
[IO.File]::WriteAllText($gdProbeSrc, 'fn main() -> i64 {' + [char]10 + '    lgdt(0)' + [char]10 + '    0' + [char]10 + '}' + [char]10)
Remove-Item $gdProbe -ErrorAction SilentlyContinue
$gdPk = Run-Say $Karatn @('--bare', $gdProbeSrc, $gdProbe)
Check ($gdPk.code -eq 0 -and (Test-Path $gdProbe)) ("'karatn --bare' builds a program whose only instruction is 'lgdt' (exit {0})" -f $gdPk.code)
if (Test-Path $gdProbe) {
    $gprb = [IO.File]::ReadAllBytes($gdProbe)
    $gprbe = [int](U32 $gprb 0x3C)
    $gprbopt = $gprbe + 4 + 20
    Check ((U32 $gprb ($gprbopt + 120)) -eq 0 -and (U32 $gprb ($gprbopt + 124)) -eq 0) "the probe has no import table: directory #1 is '(0, 0)'"
    Check ($gprb.Length -eq 7168) ("and it is 7,168 B — one program, one instruction, nothing imported (got {0})" -f $gprb.Length)
    $gprbRun = Run-Bytes $gdProbe
    Check ($gprbRun.ended -and $gprbRun.code -eq -1073741674) ("running it ends with status 0xC0000096 too — address zero is not even consulted; the privilege is (got {0})" -f $gprbRun.code)
    Check ($gprbRun.bytes.Length -eq 0 -and $gprbRun.err.Length -eq 0) "with nothing on either stream"
    Remove-Item $gdProbe -ErrorAction SilentlyContinue
}

# With an operating system present, 'lgdt' is a machine instruction and not a language builtin.
$gdH = Run-Say $Karatn @($gdProbeSrc, $gdHosted)
Check ($gdH.code -eq 65) ("'karatn' without '--bare' exits 65 (got {0})" -f $gdH.code)
Check ($gdH.text -match '`lgdt` is a machine instruction, and this image has an operating system') "'karatn' names 'lgdt' and says the instruction is the machine's"
Check (-not (Test-Path $gdHosted)) "and writes no image at all"

# The crate itself, four ways: 'check' accepts it, and the engines that would have to run it stop
# at the first name they cannot represent — '__bptr', 'zeros', or the allocation beneath them.
$gdChk = Run-Say $Karat @('check', $gdCrate)
Check ($gdChk.code -eq 0 -and $gdChk.text -match '0 error') ("'karat check' accepts the crate whole: {0}" -f (($gdChk.text -split "`n") | Where-Object { $_ -match 'checked ' } | Select-Object -First 1).Trim())
$gdC = Run-Say $Karat @('build', $gdCrate)
Check ($gdC.code -eq 3 -and $gdC.text -match 'cannot infer the type of .__bptr') ("'karat build' refuses it through C, exit 3: {0}" -f ($gdC.text -split "`n")[0].Trim())
$gdN = Run-Say $Karat @('native', $gdCrate, '--no-os', '--out', $gdHosted)
Check ($gdN.code -eq 3 -and $gdN.text -match 'needs an operating system') ("'karat native --no-os' refuses it, exit 3: {0}" -f ($gdN.text -split "`n")[0].Trim())
$gdR = Run-Say $Karat @('run', $gdCrate)
Check ($gdR.code -ne 0 -and $gdR.text -match 'unknown function .__bptr.') ("'karat run' has no such function to call: {0}" -f (($gdR.text -split "`n") | Where-Object { $_ -match 'unknown function' } | Select-Object -First 1).Trim())
Remove-Item $gdImage, $gdOffImage, $gdProbe, $gdHosted -ErrorAction SilentlyContinue
Remove-Item $irImage, $irOffImage, $irProbe, $irHosted -ErrorAction SilentlyContinue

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
    Write-Host ("flat: {0:N0} B at three addresses (0x{1:X}, 0x{2:X}, 0x{3:X}), entry 0x{4:X}, {5} byte(s) of code carry the base" -f
        $flatDef.bytes, $flatDef.base, $flatLow.base, $flatBig.base, $flatDef.entry, ($diff - $inHeader)) -ForegroundColor Green
    Write-Host ("machine: {0:N0} B and {1:N0} B — the clock read 'rdtsc' twice and wrote '{2}' at ring 3; the halt image carries one each of 'hlt', 'cli', 'sti', 'out', 'in'" -f
        $clock.bytes, $haltHead.bytes, [Text.Encoding]::ASCII.GetString($clockWant)) -ForegroundColor Green
    Write-Host ("free: {0:N0} B, the bump pointer {1:N0} B past the arena's start after four blocks went back and four requests were served from them, '{2}' in the window and 'racy' where the literal was" -f
        $free.bytes, $free.bump, [Text.Encoding]::ASCII.GetString($freeWant)) -ForegroundColor Green
    Write-Host ("mark: {0:N0} B, the bump pointer {1:N0} B past the arena's start after a release put it back at the mark, '{2}' in the window and 'racy' where the literal was" -f
        $markBytes, $markBump, [Text.Encoding]::ASCII.GetString($markWant)) -ForegroundColor Green
    Write-Host ("tasks: {0:N0} B, four tasks and three rounds, the bump pointer {1:N0} B past the arena's start after twelve requests were released, '{2}' in the window" -f
        $tasksBytes, $tasksBump, [Text.Encoding]::ASCII.GetString($tasksWant)) -ForegroundColor Green
    Write-Host ("num: {0:N0} B, no import table, four 'syscall's — three writes and one exit — and 74 byte(s) on stdout from three engines: the evaluator, the C backend's binary, and this image; '{{:.2}}' still refused by name" -f $nb.Length) -ForegroundColor Green
    Write-Host ("ctx: {0:N0} B, no import table, six 'syscall's — three writes and three exits — and 34 byte(s) on stdout from two stacks: three round trips in each direction, and the status is what the second context returned" -f $cb.Length) -ForegroundColor Green
    Write-Host ("super: {0:N0} B, no import table, 119 byte(s) on stdout from three nested contexts and status 7 — and all three refusals end with status 72 and no words" -f $sb.Length) -ForegroundColor Green
    Write-Host ("ring3: three one-instruction images, {0:N0} B each, importing nothing, each ending with status 0xC0000096 when it is run — 'cli', 'hlt' and 'sti' are names a ring-3 process may not execute" -f $privBytes) -ForegroundColor Green
    Write-Host ("slice: {0:N0} B, no import table, {1} byte(s) on stdout from three contexts that took four slices of eight units each, status 12 — the quantum is work and the clock is the witness" -f $lb.Length, $sliceWant.Length) -ForegroundColor Green
    Write-Host ("idt: {0:N0} B, no import table, {1} byte(s) on stdout: a 256-gate table counted by len, and sidt at ring 3 ending at the store rather than at the instruction — the two one-instruction images are 7,168 B each, 0xC0000096 and 0xC0000005" -f $idtBytes, $idtWant.Length) -ForegroundColor Green
    Write-Host ("gate: {0:N0} B, no import table, {1} byte(s) on stdout: one sixteen-byte gate built from a selector, a type word and `__caddr(handler)`, every field read back, one `lidt` and status 0xC0000096 — the table is the process's and the installation is not" -f $gtBytes, $gtWant.Length) -ForegroundColor Green
    Write-Host ("iret: {0:N0} B, no import table, {1} byte(s) on stdout from four functions — 'hop' prints on the crate's stack, 'iretq' pops a frame this crate wrote, 'landed' runs on the RSP that frame named, and 'fin' ends the process at 0xC0000096; the one-instruction probe is 7,168 B and ends at 0xC0000005" -f $irBytes, $irWant.Length) -ForegroundColor Green
    Write-Host ("gdt: {0:N0} B, no import table, {1} byte(s) on stdout: ten descriptors built into a block with the ring-3 pair at the two indices this process already runs on, the two bases reassembled from the bytes they were written as, one 'lgdt' and status 0xC0000096 — the table is data a process owns and the register is not; the one-instruction probe is 7,168 B and answers 0xC0000096 as well" -f $gdBytes, $gdWant.Length) -ForegroundColor Green
    Finish 0
}
Write-Host ("{0} check(s) failed" -f $failures.Count) -ForegroundColor Red
Finish 1

