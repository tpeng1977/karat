# language: PowerShell
# Gate 9: the Karat-written compiler, and its self-hosting fixpoint.
#
# `bootstrap/karatn` is a compiler written in Karat that emits x86-64 and a PE32+ image with no C
# and no `cc` behind it. This gate proves it is a compiler, not a mock, and that it can compile
# itself:
#
#   1. build stage 0 with the direct backend (`karat native`) — the Rust front end, no C, no cc;
#   2. stage 0 compiles its own source into stage 1, and stage 1 compiles the same source into
#      stage 2; stage 1 must equal stage 2 byte for byte (the fixpoint, docs/12 § 8.11);
#   2b. the same compiler built by the other backend (karat build, C + cc) must write the
#      same image — the fixpoint is a property of the language, not of one backend's codegen;
#   3. on every example, all three compilers must produce the *same* image, byte for byte — a
#      fixpoint would also hold if the compiler were consistently wrong, so the images are also
#      checked against what the example is supposed to print, run through the interpreter
#      (`karat run`) and written down here before the tool was run;
#   4. each image is a PE32+ console executable and prints exactly the bytes the example asks for;
#   5. source it cannot parse is refused, with a diagnostic on stderr and no image.
#
# The images are produced one byte at a time through `write_byte`, so the comparison is on bytes
# and not on lines: `print!` must not grow a newline, and `\t` must be 0x09.

param([string]$Cc = 'cc')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools\karat\target\release\karat.exe'
$crate = Join-Path $root 'bootstrap\karatn'
$work = Join-Path $env:TEMP ('karatn-gate-' + [Guid]::NewGuid().ToString('n').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

function Say($ok, $what) {
    $script:total = $script:total + 1
    $mark = if ($ok) { 'ok  ' } else { 'FAIL' }
    Write-Host "  $mark $what"
    if (-not $ok) { $script:bad++ }
}
$bad = 0
$total = 0

# Run one compiler with the source on stdin and the image on stdout. Returns the image path.
# The launcher is `cmd /c` and not `Start-Process -RedirectStandardInput`: the latter deadlocks
# once the child writes an image larger than the pipe buffer, which is a property of the harness
# and not of the compiler (the same compiler, named by an argument, finishes in under a second).
function Compile($compiler, $src, $tag) {
    $exe = Join-Path $work "$tag.exe"
    $err = Join-Path $work "$tag.err"
    $line = '"' + $compiler + '" < "' + $src + '" > "' + $exe + '" 2> "' + $err + '"'
    $null = cmd /c $line
    return $exe
}

# Run one compiler the way a driver is used: the source named by an argument, the image on
# stdout. This is the path `arg` + `read_file` exist for (12 § 8.11). The launcher is `cmd /c`
# for the same reason `Compile` uses it: `Start-Process -RedirectStandardOutput` hands the child a
# pipe and blocks in `WaitForExit`, and a child that writes more than one pipe buffer into it stops
# dead (# the 409,600-byte fixpoint image is six buffers). The form being checked is "the source is
# an argument rather than stdin", and a shell redirect does not change that.
function CompileByPath($compiler, $src, $tag) {
    $exe = Join-Path $work "$tag.exe"
    $err = Join-Path $work "$tag.err"
    $line = '"' + $compiler + '" "' + $src + '" > "' + $exe + '" 2> "' + $err + '"'
    $null = cmd /c $line
    # A zero-byte image is not an image, and `cmd` hangs rather than says so when it is handed one
    # to run: a red captions the next section, not this one. Checked here, where the compiler's own
    # sentence is still in hand.
    if (-not (Test-Path $exe) -or (Get-Item $exe).Length -eq 0) { throw "${tag}: the compiler wrote no image: $((Get-Content $err -Raw).Trim())" }
    return $exe
}

# Run one compiler the way a driver is used *and* let it open its own output: two arguments, no
# redirection at all. This is the form that needs `bytes` and `write_bytes` — a program that
# constructs a binary image in memory and puts it on the disk itself (docs/01 § 19).
function CompileToPath($compiler, $src, $tag, $limitMs = 120000) {
    $exe = Join-Path $work "$tag.exe"
    $err = Join-Path $work "$tag.err"
    if (Test-Path $exe) { Remove-Item $exe }
    $p = Start-Process $compiler -ArgumentList ('"' + $src + '" "' + $exe + '"') -RedirectStandardOutput (Join-Path $work "$tag.stdout") -RedirectStandardError $err -PassThru -NoNewWindow
    if (-not $p.WaitForExit($limitMs)) { $p.Kill(); throw "${tag}: compiler did not finish in $([int]($limitMs / 1000)) s" }
    if (-not (Test-Path $exe) -or (Get-Item $exe).Length -eq 0) { throw "${tag}: the compiler wrote no image: $((Get-Content $err -Raw).Trim())" }
    return $exe
}

# Read a file the gate has just produced. Defender opens a freshly written `.exe` for a scan and
# `ReadAllBytes` — which asks for read access while allowing nobody else anything — fails with "the
# file is being used by another process". That is a property of the machine and not of the compiler,
# so the read does two things instead of turning a green build into a red gate: it opens with
# `FileShare::ReadWrite`, which is compatible with a scanning reader, and it retries for twenty
# seconds. Both are needed — the share mode covers a reader holding the file, the retry covers a
# scanner holding it exclusively — and neither weakens the comparison, which is on the bytes.
function Read-Bytes($path) {
    $n = 0
    while ($true) {
        try {
            $fs = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
            try {
                $len = $fs.Length
                $buf = New-Object byte[] $len
                $got = 0
                while ($got -lt $len) {
                    $r = $fs.Read($buf, $got, $len - $got)
                    if ($r -le 0) { break }
                    $got += $r
                }
                return ,$buf
            } finally { $fs.Dispose() }
        } catch {
            $n++
            if ($n -ge 600) { throw }
            Start-Sleep -Milliseconds 200
        }
    }
}

function SameBytes($a, $b) {    $x = Read-Bytes $a; $y = Read-Bytes $b
    if ($x.Length -ne $y.Length) { return $false }
    for ($i = 0; $i -lt $x.Length; $i++) { if ($x[$i] -ne $y[$i]) { return $false } }
    return $true
}

Write-Host 'karatn: a compiler for Karat, written in Karat'

if (-not (Test-Path $karat)) { throw "no $karat — run cargo build --release in tools/karat" }

# 1. Stage 0: the compiler through the direct backend.
$stage0 = Join-Path $work 'karatn.exe'
& $karat native $crate --out $stage0 | Out-Null
Say ($LASTEXITCODE -eq 0 -and (Test-Path $stage0)) ('stage 0: karat native built karatn.exe (' + (Get-Item $stage0).Length + ' B)')

# 2. The fixpoint: stage 1 and stage 2 are the same file.
$own = Join-Path $crate 'src\main.krt'
$s1 = Compile $stage0 $own 'stage1'
$s2 = Compile $s1 $own 'stage2'
$l1 = (Get-Item $s1).Length; $l2 = (Get-Item $s2).Length
Say ($l1 -gt 4096 -and (SameBytes $s1 $s2)) "fixpoint: stage1 == stage2, $l1 B byte for byte"

# 2c. The driver form. A compiler that can only read stdin is a filter, not a compiler: it cannot
#     say which file it read, and it cannot be called twice in one process tree without a shell.
#     `arg(i)` and `read_file` are lowered by karatn itself (three more kernel32 imports —
#     CreateFileA, CloseHandle, GetCommandLineA — and both string builtins), so the same source
#     named on the command line must produce the same image, byte for byte, as the same source on
#     the pipe. A driver that disagreed with itself here would mean the two paths through `main`
#     lowered differently.
$p1 = CompileByPath $s1 $own 'stage1-path'
Say ($l1 -gt 4096 -and (SameBytes $p1 $s1)) ("driver form: karatn src.krt wrote $((Get-Item $p1).Length) B, the same as the pipe")

# 2d. The driver form with no shell in it at all: `karatn src.krt out.exe`, where the compiler
#     opens the output itself. That path did not exist until the language had a mutable byte
#     buffer, because an image is 200 KB of binary and every type Karat had was either a text
#     string (measured with `strlen`, so it stops at the first NUL) or an `[i64]` (eight bytes per
#     byte). Three routines and five builtins later, the compiler writes its own file
#     (docs/01 § 19, 12 § 8.11).
$p2 = CompileToPath $s1 $own 'stage1-wrote'
Say ($l1 -gt 4096 -and (Test-Path $p2) -and (SameBytes $p2 $s1)) ("self-written image: karatn src.krt out.exe wrote $((Get-Item $p2).Length) B, byte for byte")
$p3 = CompileToPath $p2 $own 'stage2-wrote'
Say ($l1 -gt 4096 -and (Test-Path $p3) -and (SameBytes $p3 $s1)) ("and again: the compiler that wrote that image writes the same one ($((Get-Item $p3).Length) B)")

# 3. The same compiler through the other backend. `karat build` lowers the same source to C and
#    calls `cc`; if the compiler's own codegen leaked into the bytes it writes, the two builds of
#    karatn would disagree on the image for the same input. They agreed only after the `c`
#    backend's stdout became binary: in text mode every 0x0A came out as 0x0D 0x0A, so a
#    2,048-byte image was 2,049 bytes and every offset after the first newline had moved.
$c0 = Join-Path $work 'karatn-c.exe'
& $karat build $crate --out $c0 | Out-Null
Say ($LASTEXITCODE -eq 0 -and (Test-Path $c0)) ('stage 0 (C backend): karat build built karatn-c.exe (' + (Get-Item $c0).Length + ' B)')
$c1 = Compile $c0 $own 'stage1-c'
Say ($l1 -gt 4096 -and (SameBytes $c1 $s1)) ("two backends, one image: both wrote $((Get-Item $c1).Length) B, byte for byte")

# 4 and 5. Every example: three compilers agree, the image is a PE32+, and it prints the text.
# `structs` is the v0.44 shape set — a struct, its `impl`, and `f64` — because the direct backend
# refused all three until then, and a shape the compiler is written in has to be a shape it
# compiles (`12 § 8.25`).
$expected = @{
    'empty'   = ''
    'strings' = "hello from karatn`nno newline here`nand a tab:`there`na quote: `", a backslash: \, a nul next: `0 end.`n"
    'expr'    = "42`n67`n-7`n0`n-10`n14`n"
    'control' = "55`n5050`n18`nnegative`nzero`npositive`n012!`n"
    'memory'  = "5`n30`n16`n5`n101`nA`n"
    'shapes'  = "3 0 428 428 431`n"
    'bool'    = "true false false`ntrue false`nfalse true`n10 true`n"
    'consts'  = "1 193`n42`n"
    'structs' = "dot 7.25`nscaled 2.5 5.0 7.5`nsum 15.000`npair 7 1.50`nhalf 1.500`nint 3 true`ncast 10 3.0`nneg -1.50 -2.25`nacc 1.00 true`n"
    'sconsts' = "origin 0 0`nbase 3 4`nsum 7`nmixed 13`nlocal 4 3`nacc 3`n"
    'arrays'  = "3`n60`n60`n0`n4 99`n"
    'for'     = "sum 6`nwalk 10`nnested 6`nbreak 3`nempty 0`n"
    'ifcast'  = "-1 1 1`nbig mid small`n5.000`n0.000`n6`n1`n"
    'parencast' = "100.000`n2400.000`n10.000 0.000`n1.500`n"
    'f64cmp'  = "false true false true false true`ntrue false true false false true`ntrue false false`n3`n"
    'methods' = "[0]`n[42]`n[-9223372036854775808]`n[-75]`n[ababab]`n[]`n[2.500]`n[-1.00]`n[3.1416]`n[id:    ]`n[hi]`n[7]`n[8]`n"
    'slots'   = "inc 6`nzero unit odd`n---- 3`n[ 1 2 3]`nlexer -> parser -> evaluator`nfalse true`n[    42] [ab    ]`nn       7`n44 4464 5`n"
    'arrays-str' = "[a, bc, ]`na`nbc`n[]`na-bc-`na, bc, `n0. a`n1. bc`n2. `n"
    'arrays-num' = "[0, 0, 0]`n[1, -2, 300]`n[7, 8]`n[]`nbytes [4 bytes]`na=[0, 0, 0] l=[1, -2, 300]`n"
    'math-shapes' = "5.00`n5.00`n4.00 2.50`n0.50 9.00`n1.414`n6.00 8.00`n"
    'parse' = "42 -7 1234`n35`n617`n901`n"
    'fconst' = "1.00 2.00`n3.14`n4.14`n-2.50`n5.64`n"
    'arrtype' = "0`n"
    'push' = "100`n0`n2500`n9801`nka-rat`n2`n"
    'arrstruct' = "2 1.50 -1.25`n1.50 3.75 1.00`ndt=0.001 c=-1.25 small=true`nv=0.001`n1.0 0.0 100.0 3.0`n`n"
    'strmeth' = "content-type=Application/JSON`ntrue false true`nhdr=2 len=16`n3 [a,b,c]`ntrue false true`ntrue false`nMIXED 42! mixed 42! `n"
    'braces' = "a{b}c`n{7}`n{}`nx } y {lit}`n{{7}}`n"
    'struct-print' = "P { x: 1, y: 2 }`n[P { x: 1, y: 2 }]`nQ { name: hi, ok: true, dt: 1.5, n: 42 }`nQ { name: hi, ok: true, dt: 1.5, n: 42 }`nOuter { tag: t, inner: Inner { v: -3 } }`nRow { xs: [3, 4], name: n }`nNames { names: [a, b], n: 2 }`nP { x: 0, y: 0 }`n"
    # The second line is the point of the file: `{:.2}` on 91.895 is 91.89, because the double is
    # 91.89499999999999602 and 53 bits cannot tell its hundredfold apart from 9189.5 (`12 § 8.55`).
    'arms'    = "two`nz`n1`n2`n3 0 5`n1.0 [1.0, 2.5] 1.0-2.5`n"
    # An empty literal learns its element kind at the first `push`: a struct literal, a double and
    # a `str` field reached through an element, plus a chain that answers a struct and then a
    # double (`12 § 8.58`).
    'arrels'  = "p 2.0 3.0`nd 1.5 -0.25`nn ab`nchain 9.0`ncopy 0.0`n"
    # Ten shapes a probe batch ran and found no disagreement in: division and modulo with both
    # signs, unary minus on a field and on a call, an `if` body, compound assignment on two
    # fields, a nested loop with `continue` outside and `break` inside, the four bit operators,
    # the three escapes, `.len()` twice, a comparison in a `let`, and two casts (`12 § 8.60`).
    'ops'     = "div -3 mod -1 div2 -3 mod2 1`nneg -3 -3`npick 7 9`ncmp 6 6`nloop 103`nbits 20 15 8 15`nesc [a`tb] [c\d] [e""f]`nlen 5 3`nbool true`ncast 3 -1`n"
    # An ordinary program whose *image* is inspected by the section below: the import table is a
    # table now, so the bytes have to carry two DLLs and eleven hint/name entries (`12 § 8.61`).
    'imports' = "8 54`ndll 0`ndll 1`n"
    'fmt'     = "[42] [      42] [42      ] [3.142]`n[      ab] [ab      ] [91.89]`nneg [-7] [    -7] [-0.000]`nbig [9223372036854775807] [-9223372036854775808]`ndbl [1.0] [0.0] [100.0] [-2.5]`ntiny [0.000001] [1234567890.5]`nstruct P { x: 1, y: -2 }`nbraces { } [5]`njoin a-b-c`nrepeat xyxyxy`nfixed 3.14 -1.5`nfixed0 [0] [2] [7]`nempty []`nparse 123`ncentre [  9  ] [  ab  ] [abcdef ] [ -12 ]`nlen [6] [6] [2] [2]`nchain [6] [3.5] [XYXY]`nsplit [3] [a-b-c]`nnumjoin [312] [3,1,2]`nparen [2] [abc]`n"
    # The one crate in this list that imports `ui`: two value types, their constructors, their
    # fields, a whole value through `{}`, one component out of range where `as u8` truncates, one
    # field written back, a value that came out of a function, and the three constants the
    # prelude declares inside `impl Color` (`12 § 8.63`, `12 § 8.64`).
    'ui-types' = "10 3`nColor { r: 10, g: 20, b: 30 }`nRect { x: 1, y: 2, w: 3, h: 4 }`n44 255 7`n0 0 15 10`nColor { r: 200, g: 100, b: 50 }`n255 255`n128 0`n"
    # A `const` inside an `impl` is a value: `Type::NAME` read as a whole, bound to a local, as a
    # field, as a receiver for a method, from a second `impl`, and a crate-level constant read by
    # its bare name in the same program (`12 § 8.64`).
    'assoc-const' = "0 0`n1 1`n5`n20`n2`n"
    # A `const` inside an `impl` is a *number*: `Type::NAME` folded at the read, in the body of a
    # method and in `main`, and one name carried by two `impl`s so the owner word cannot be
    # dropped without a wrong answer (`12 § 8.65`).
    'impl-number' = "3 6`n6`n7`n10`n"
    # A value with no slot as a receiver: a literal's method, a literal bound to a local, a chain
    # through a struct answer, an associated call as the receiver, a `}` inside a string field that
    # must not end the literal scan, and a field read at the end of the chain (`12 § 8.66`).
    'literal-receiver' = "3`n10`n26`n10`n2`n9`n"
    # `a.clear()`: the length word back to zero with the capacity kept, so the same buffer takes
    # the next pass — on a number array and on a `[str]`, twice in a row on an empty one, and a
    # `join` after the clear that must see nothing (`12 § 8.69`).
    'clear'   = "len 3 first 11`nlen 0 after clear`nlen 2 first 7 last 8`nlen 0 cleared twice`n2 alice|bob`nnames 0`n"
    # Rung D's first calls, and the table's first caller: `WSAStartup`, `socket`, `closesocket` —
    # `WSAStartup` answers 0, a stream socket answers a handle above zero, and the handle closes —
    # the two printed numbers being the startup status and whether all three steps held (`12 § 8.73`).
    'net'     = "0 1`n"
    # Rung E's first step: a thread created by the program itself, joined before the program reads
    # what it wrote. __th0 is CreateThread and __th1 is WaitForSingleObject: the handle is
    # not zero, the wait answers 0 (WAIT_OBJECT_0), and the cell holds all 200 counts because the
    # join is the barrier (12 § 8.77).
    'thread'  = "th 0 0 0 50`n"
    # Rung E's second step: two threads that allocate, so the arena's one cursor is behind a
    # spinlock. Two markers checked after filling 200 blocks each:   0 means neither thread ever saw
    # the other's byte, which is what a bump pointer with no lock gives 18 runs out of 20 (12 § 8.78).
    'thread2' = "th2 0 0 0 0 0`n"
}

foreach ($name in @('empty', 'strings', 'expr', 'control', 'memory', 'shapes', 'bool', 'consts', 'structs', 'sconsts', 'arrays', 'for', 'ifcast', 'parencast', 'f64cmp', 'methods', 'slots', 'arrays-str', 'arrays-num', 'math-shapes', 'parse', 'fconst', 'arrtype', 'push', 'arrstruct', 'strmeth', 'braces', 'struct-print', 'fmt', 'arms', 'arrels', 'ops', 'imports', 'ui-types', 'assoc-const', 'impl-number', 'literal-receiver', 'clear', 'net', 'thread', 'thread2')) {
    $src = Join-Path $crate "examples\$name.krt"
    $a = Compile $stage0 $src "$name.s0"
    $b = Compile $s1 $src "$name.s1"
    $c = Compile $s2 $src "$name.s2"
    Say ((Get-Item $a).Length -gt 512 -and (SameBytes $a $b) -and (SameBytes $a $c)) ("$name.krt: stage0 == stage1 == stage2 (" + (Get-Item $a).Length + ' B)')

    $img = Read-Bytes $a
    $isPe = $img.Length -ge 0x200 -and $img[0] -eq 0x4D -and $img[1] -eq 0x5A -and $img[0x40] -eq 0x50 -and $img[0x41] -eq 0x45
    $machine = [BitConverter]::ToUInt16($img, 0x44)
    $entry = [BitConverter]::ToUInt32($img, 0x58 + 16)
    $subsys = [BitConverter]::ToUInt16($img, 0x58 + 68)
    $imgsize = [BitConverter]::ToUInt32($img, 0x58 + 56)
    Say ($isPe -and $machine -eq 0x8664 -and $entry -ge 0x1000 -and $entry -lt $imgsize -and $subsys -eq 3) ("$name.exe → $($img.Length) B PE32+ (entry at 0x$($entry.ToString('x')), console)")

    $out = Join-Path $work "$name.out"
    $r = Start-Process $a -RedirectStandardOutput $out -PassThru -NoNewWindow
    if (-not $r.WaitForExit(60000)) { $r.Kill(); throw "$name.exe did not finish in 60 s" }
    $got = Read-Bytes $out
    $want = [Text.Encoding]::UTF8.GetBytes($expected[$name])
    $same = $got.Length -eq $want.Length
    if ($same) {
        for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $same = $false; break } }
    }
    Say ($r.ExitCode -eq 0 -and $same) ("$name.exe printed $($got.Length) B, byte for byte")
}

# 4a. The import table, as a table (docs/12 § 8.61). Ten imports used to be ten hand-numbered slots
#     plus two numbers written down in a comment — a hint/name block of 158 B and `OBJ_BASE = 40` —
#     and an eleventh import from a second DLL would have meant two more numbers of the same kind.
#     The table answers two questions (which DLL a slot comes from, and what the slot is called),
#     and every offset, block size and descriptor is a prefix sum over it. What is checked here is
#     the *image*, not the compiler: `imports.krt` is an ordinary program whose image must carry
#     three descriptors, fifty-two hint/name entries in slot order, and a zero terminator after each
#     DLL's run of ILT slots and after each run in the IAT. The third is the drawing half:
#     `gdi32.dll` with the nineteen calls the window host makes (`12 § 8.67`).
function Raw([byte[]]$img, [int]$rva) {
    $pe = [BitConverter]::ToInt32($img, 0x3C)
    $n = [BitConverter]::ToUInt16($img, $pe + 6)
    $t = $pe + 24 + 240
    for ($i = 0; $i -lt $n; $i++) {
        $o = $t + $i * 40
        $va = [BitConverter]::ToInt32($img, $o + 12)
        $vs = [BitConverter]::ToInt32($img, $o + 8)
        $raw = [BitConverter]::ToInt32($img, $o + 20)
        if ($rva -ge $va -and $rva -lt $va + $vs) { return $raw + ($rva - $va) }
    }
    -1
}
function PeName([byte[]]$img, [int]$off) {
    $s = ''
    for ($k = 0; $k -lt 64; $k++) {
        $ch = $img[$off + $k]
        if ($ch -eq 0) { break }
        $s += [char]$ch
    }
    $s
}
$impImg = Read-Bytes (Compile $stage0 (Join-Path $crate 'examples\imports.krt') 'imports')
$impPe = [BitConverter]::ToInt32($impImg, 0x3C)
$impDirRva = [BitConverter]::ToInt32($impImg, $impPe + 24 + 120)
$impDirSize = [BitConverter]::ToInt32($impImg, $impPe + 24 + 124)
$impDesc = Raw $impImg $impDirRva
$impTerm = $true
for ($k = 0; $k -lt 20; $k++) { if ($impImg[$impDesc + 120 + $k] -ne 0) { $impTerm = $false } }
Say (($impDirSize -eq 140) -and $impTerm) ("import table: six descriptors and a 20-byte terminator, $impDirSize B")

$dllWant = @('kernel32.dll', 'user32.dll', 'gdi32.dll', 'ucrtbase.dll', 'ws2_32.dll', 'kernel32.dll')
$slotWant = @('GetStdHandle', 'WriteFile', 'ExitProcess', 'VirtualAlloc', 'ReadFile', 'CreateFileA',
              'CloseHandle', 'GetCommandLineA', 'GetTickCount64', 'GetActiveProcessorCount', 'CreateDirectoryA',
              'GetSystemMetrics', 'GetDC', 'ReleaseDC', 'SetProcessDPIAware', 'RegisterClassExW',
              'CreateWindowExW', 'DefWindowProcW', 'ShowWindow', 'UpdateWindow', 'PeekMessageW',
              'TranslateMessage', 'DispatchMessageW', 'PostQuitMessage', 'DestroyWindow', 'BeginPaint',
              'EndPaint', 'GetClientRect', 'AdjustWindowRect', 'LoadCursorW', 'SetForegroundWindow',
              'SetWindowTextW', 'MessageBoxW',
              'CreateCompatibleDC', 'CreateDIBSection', 'SelectObject', 'DeleteObject', 'DeleteDC',
              'CreateSolidBrush', 'CreatePen', 'GetStockObject', 'SetTextColor', 'SetBkMode', 'TextOutW',
              'GetTextExtentPoint32W', 'CreateFontW', 'BitBlt', 'Ellipse', 'RoundRect', 'MoveToEx', 'LineTo',
              'SetTextAlign', 'sin', 'cos',
              'WSAStartup', 'socket', 'connect', 'bind', 'listen', 'accept', 'recv', 'send', 'closesocket',
        'inet_pton', 'CreateThread', 'WaitForSingleObject')
$dllOk = $true; $rowOk = $true; $hintOk = $true
$slot = 0
for ($d = 0; $d -lt 6; $d++) {
    $do = $impDesc + $d * 20
    $iltRva = [BitConverter]::ToInt32($impImg, $do)
    $dllRva = [BitConverter]::ToInt32($impImg, $do + 12)
    $iatRva = [BitConverter]::ToInt32($impImg, $do + 16)
    if ((PeName $impImg (Raw $impImg $dllRva)) -ne $dllWant[$d]) { $dllOk = $false }
    $q = Raw $impImg $iltRva
    $ia = Raw $impImg $iatRva
    $n = 0
    while ($true) {
        $e = [BitConverter]::ToInt64($impImg, $q + $n * 8)
        if ($e -eq 0) { break }
        $h = Raw $impImg ([int]$e)
        if ([BitConverter]::ToUInt16($impImg, $h) -ne 0) { $hintOk = $false }
        if ((PeName $impImg ($h + 2)) -ne $slotWant[$slot]) { $rowOk = $false }
        if ([BitConverter]::ToInt64($impImg, $ia + $n * 8) -ne $e) { $rowOk = $false }
        $slot += 1
        $n += 1
    }
}
Say ($dllOk) 'each descriptor names its own DLL, in order: kernel32, user32, gdi32, ucrtbase, ws2_32, kernel32 again'
Say (($rowOk -and $slot -eq 66)) 'sixty-six hint/name entries in slot order, each ILT slot mirrored in the IAT'
Say ($hintOk) 'every entry begins with the ordinal 0 and ends with a NUL'

# 4b. A unit, not a file. `karatn dep.krt … root.krt out.exe` compiles every file as one
#     translation unit, dependencies first — the form `karatc` takes and every crate outside
#     `bootstrap/` needs, because they are all two or three files (`12 § 8.27`). The fixture names a
#     struct, a method, a constant and a free function that are written in the other file, so this
#     fails if a name does not cross the boundary; the four lines were written down from the
#     interpreter before the unit was compiled.
$uf = @((Join-Path $crate 'examples\unit-math.krt'), (Join-Path $crate 'examples\unit.krt'))
$uerr = Join-Path $work 'unit.err'
$uexe = @()
foreach ($pair in @(@($stage0, 's0'), @($s1, 's1'), @($s2, 's2'))) {
    $exe = Join-Path $work ('unit.' + $pair[1] + '.exe')
    if (Test-Path $exe) { Remove-Item $exe }
    $line = '"' + $pair[0] + '" "' + $uf[0] + '" "' + $uf[1] + '" "' + $exe + '" 2> "' + $uerr + '"'
    $null = cmd /c $line
    if (-not (Test-Path $exe)) { throw "unit: the compiler wrote no image: $((Get-Content $uerr -Raw).Trim())" }
    $uexe += $exe
}
Say ((SameBytes $uexe[0] $uexe[1]) -and (SameBytes $uexe[0] $uexe[2])) ("unit.krt: two files, one unit — stage0 == stage1 == stage2 (" + (Get-Item $uexe[0]).Length + ' B)')
$uo = Join-Path $work 'unit.out'
$r = Start-Process $uexe[0] -RedirectStandardOutput $uo -PassThru -NoNewWindow
if (-not $r.WaitForExit(60000)) { $r.Kill(); throw 'unit.exe did not finish in 60 s' }
$got = Read-Bytes $uo
$want = [Text.Encoding]::UTF8.GetBytes("a 3 4 b 6 8`nnorth 1 0`ndot 50`nacc 30`n")
$same = $got.Length -eq $want.Length
if ($same) {
    for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $same = $false; break } }
}
Say ($r.ExitCode -eq 0 -and $same) ("unit.exe printed $($got.Length) B, byte for byte")

# 4c. A PNG, written by the subset. `examples/png.krt` encodes a 16x16 RGBA frame — signature,
#     `IHDR`, one stored-deflate `IDAT`, `IEND`, and the CRC-32/Adler-32 the format requires — with
#     no device context and no new import (`12 § 8.54`). Three things are checked. All three stages
#     write the same image. All three images print the four numbers written down here before the
#     fixture ran: `png 16 16 1040 1108` is 16 rows of one filter byte plus 64 pixel bytes, and
#     8 + 25 + (12 + 11 + 1040) + 12 file bytes. And the file a compiled image wrote passes a check
#     made *outside* the compiler — every chunk CRC, the zlib inflate, the Adler-32 and the pixels
#     are recomputed here — so two engines that agreed on a wrong encoder would still fail.
function PngCrc([byte[]]$b, [int]$from, [int]$n) {
    [uint64]$c = 4294967295
    for ($i = 0; $i -lt $n; $i++) {
        $c = ($c -bxor [uint64]$b[$from + $i]) -band 4294967295
        for ($k = 0; $k -lt 8; $k++) {
            if (($c -band 1) -ne 0) { $c = (($c -shr 1) -bxor 3988292384) -band 4294967295 }
            else { $c = ($c -shr 1) -band 4294967295 }
        }
    }
    ($c -bxor 4294967295) -band 4294967295
}
function PngBe([byte[]]$b, [int]$at) {
    [uint64]((([int]$b[$at]) * 16777216) + (([int]$b[$at + 1]) * 65536) + (([int]$b[$at + 2]) * 256) + [int]$b[$at + 3])
}
function PngOk($path, $w, $h) {
    $b = Read-Bytes $path
    $stride = 1 + $w * 4
    if ($b.Length -ne (8 + 25 + 12 + 11 + $h * $stride + 12)) { return $false }
    $sig = @(137, 80, 78, 71, 13, 10, 26, 10)
    for ($i = 0; $i -lt 8; $i++) { if ($b[$i] -ne $sig[$i]) { return $false } }
    $at = 8
    $chunks = 0
    $idat = $null
    while ($at -lt $b.Length) {
        $len = [int](PngBe $b $at)
        if ($at + 12 + $len -gt $b.Length) { return $false }
        $type = [Text.Encoding]::ASCII.GetString($b, $at + 4, 4)
        if ((PngBe $b ($at + 8 + $len)) -ne (PngCrc $b ($at + 4) (4 + $len))) { return $false }
        if ($type -eq 'IHDR') {
            if ((PngBe $b ($at + 8)) -ne $w -or (PngBe $b ($at + 12)) -ne $h) { return $false }
            if ($b[$at + 16] -ne 8 -or $b[$at + 17] -ne 6 -or $b[$at + 18] -ne 0 -or $b[$at + 19] -ne 0 -or $b[$at + 20] -ne 0) { return $false }
        }
        if ($type -eq 'IDAT') { $idat = $b[($at + 8)..($at + 7 + $len)] }
        $chunks = $chunks + 1
        $at = $at + 12 + $len
    }
    if ($chunks -ne 3 -or $null -eq $idat) { return $false }
    $body = New-Object 'byte[]' ($idat.Length - 6)
    [Array]::Copy($idat, 2, $body, 0, $idat.Length - 6)
    $ms = New-Object IO.MemoryStream(, $body)
    $ds = New-Object IO.Compression.DeflateStream($ms, [IO.Compression.CompressionMode]::Decompress)
    $raw = New-Object IO.MemoryStream
    $ds.CopyTo($raw)
    $ds.Dispose()
    $px = $raw.ToArray()
    if ($px.Length -ne $h * $stride) { return $false }
    [uint64]$a = 1
    [uint64]$s = 0
    foreach ($v in $px) {
        $a = ($a + $v) % 65521
        $s = ($s + $a) % 65521
    }
    if (($s * 65536 + $a) -ne (PngBe $idat ($idat.Length - 4))) { return $false }
    for ($y = 0; $y -lt $h; $y++) {
        if ($px[$y * $stride] -ne 0) { return $false }
        for ($x = 0; $x -lt $w; $x++) {
            $o = $y * $stride + 1 + $x * 4
            if ($px[$o] -ne $x * 16 -or $px[$o + 1] -ne $y * 16 -or $px[$o + 2] -ne (($x -bxor $y) * 16) -or $px[$o + 3] -ne 255) { return $false }
        }
    }
    $true
}

$pngSrc = Join-Path $crate 'examples\png.krt'
$pngExe = @()
$pngOut = @()
$pngSaid = 0
foreach ($pair in @(@($stage0, 's0'), @($s1, 's1'), @($s2, 's2'))) {
    $exe = Compile $pair[0] $pngSrc ('png.' + $pair[1])
    $shot = Join-Path $work ('png.' + $pair[1] + '.png')
    $out = Join-Path $work ('png.' + $pair[1] + '.out')
    $r = Start-Process $exe -ArgumentList $shot -WorkingDirectory $work -RedirectStandardOutput $out -PassThru -NoNewWindow
    if (-not $r.WaitForExit(60000)) { $r.Kill(); throw 'png.exe did not finish in 60 s' }
    $got = Read-Bytes $out
    $want = [Text.Encoding]::UTF8.GetBytes("png 16 16 1040 1108`n")
    $sameLine = $got.Length -eq $want.Length
    if ($sameLine) {
        for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $sameLine = $false; break } }
    }
    if ($r.ExitCode -eq 0 -and $sameLine -and (Test-Path $shot)) { $pngSaid = $pngSaid + 1 }
    $pngExe += $exe
    $pngOut += $shot
}
Say ((SameBytes $pngExe[0] $pngExe[1]) -and (SameBytes $pngExe[0] $pngExe[2])) ("png.krt: stage0 == stage1 == stage2 (" + (Get-Item $pngExe[0]).Length + ' B)')
Say ($pngSaid -eq 3) 'png.krt: three stages printed png 16 16 1040 1108 and wrote a file'

# The other engine, on the same source: a crate directory for `karat run`, one argument, the same
# 1,108 bytes out. Rule 9 is why the numbers above were written down first; this is why they are
# not merely this compiler's opinion of itself.
$pngCrate = Join-Path $work 'pngcrate'
New-Item -ItemType Directory -Force -Path (Join-Path $pngCrate 'src') | Out-Null
Copy-Item $pngSrc (Join-Path $pngCrate 'src\main.krt') -Force
[IO.File]::WriteAllText((Join-Path $pngCrate 'Karat.toml'), "[package]`nname = `"png`"`nversion = `"0.1.0`"`n")
$pngInterp = Join-Path $work 'png.interp.png'
$pngIO = Join-Path $work 'png.interp.out'
$line = '"' + $karat + '" run "' + $pngCrate + '" -- "' + $pngInterp + '" > "' + $pngIO + '" 2>&1'
$null = cmd /c $line
Say ((Test-Path $pngInterp) -and (SameBytes $pngOut[0] $pngInterp)) ("png.krt: karat run and the compiled image wrote the same " + (Get-Item $pngInterp).Length + ' B PNG')
Say (PngOk $pngOut[0] 16 16) 'png.krt: the PNG passes an outside check — chunk CRCs, inflate, Adler-32, pixels'
Say (PngOk $pngInterp 16 16) 'png.krt: the PNG the interpreter wrote passes the same outside check'

# 5. An image that reads the pipe. `karatn` reads its own source from stdin, so a compiler that
#    could not read stdin could not compile itself — this checks the same mechanism from the
#    generated side, on five bytes whose newline count was written down here first.
$inFile = Join-Path $work 'five.txt'
[IO.File]::WriteAllBytes($inFile, [Text.Encoding]::UTF8.GetBytes("a`nbc`n"))
$se = Compile $stage0 (Join-Path $crate 'examples\stdin-echo.krt') 'stdin-echo'
$seOut = Join-Path $work 'stdin-echo.out'
$r = Start-Process $se -RedirectStandardInput $inFile -RedirectStandardOutput $seOut -PassThru -NoNewWindow
if (-not $r.WaitForExit(60000)) { $r.Kill(); throw 'stdin-echo.exe did not finish in 60 s' }
$got = Read-Bytes $seOut
$want = [Text.Encoding]::UTF8.GetBytes("len 5`nnewlines 2`n")
$same = $got.Length -eq $want.Length
if ($same) {
    for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $same = $false; break } }
}
Say ($r.ExitCode -eq 0 -and $same) ("stdin-echo.exe read 5 B from the pipe and printed $($got.Length) B, byte for byte")

# 5b. The driver's two halves, on the generated side: `arg(0)` is the file, `arg(1)` is a word
#     with a space in it (so the split has to respect quotes), `read_file` answers with the file,
#     and a path that names nothing answers with an empty string rather than an error. The text
#     below was written down before this fixture was compiled.
[IO.File]::WriteAllText((Join-Path $work 'data.txt'), "hello, karatn`n")
$af = Compile $stage0 (Join-Path $crate 'examples\args-file.krt') 'args-file'
$afOut = Join-Path $work 'args-file.out'
$r = Start-Process $af -ArgumentList 'data.txt', '"two words"' -WorkingDirectory $work -RedirectStandardOutput $afOut -PassThru -NoNewWindow
if (-not $r.WaitForExit(60000)) { $r.Kill(); throw 'args-file.exe did not finish in 60 s' }
$got = Read-Bytes $afOut
$want = [Text.Encoding]::UTF8.GetBytes("a0 data.txt`na1 two words`nlen 14`nmissing 0`n")
$same = $got.Length -eq $want.Length
if ($same) {
    for ($i = 0; $i -lt $got.Length; $i++) { if ($got[$i] -ne $want[$i]) { $same = $false; break } }
}
Say ($r.ExitCode -eq 0 -and $same) ("args-file.exe printed an argument and a 14-byte file, $($got.Length) B byte for byte")

# 6. Refusal. The compiler says which check refused it and writes no image.
$badSrc = Join-Path $work 'bad.krt'
Set-Content -Path $badSrc -Value "fn main() { x = 1; }" -NoNewline -Encoding utf8
$badExe = Join-Path $work 'bad.exe'
$badErr = Join-Path $work 'bad.err'
$p = Start-Process $stage0 -RedirectStandardInput $badSrc -RedirectStandardOutput $badExe -RedirectStandardError $badErr -PassThru -NoNewWindow
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'bad.krt: the compiler did not finish in 30 s' }
$said = (Get-Content $badErr -Raw).Trim()
$empty = (Get-Item $badExe).Length -eq 0
Say ($said -like 'karatn: cannot parse*' -and $empty -and $p.ExitCode -eq 65) ("stage 0 refused an undeclared name, wrote no image, exit 65: `"$said`"")

$p = Start-Process $s1 -RedirectStandardInput $badSrc -RedirectStandardOutput (Join-Path $work 'bad2.exe') -RedirectStandardError (Join-Path $work 'bad2.err') -PassThru -NoNewWindow
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'bad.krt: stage 1 did not finish in 30 s' }
$said = (Get-Content (Join-Path $work 'bad2.err') -Raw).Trim()
$empty = (Get-Item (Join-Path $work 'bad2.exe')).Length -eq 0
Say ($said -like 'karatn: cannot parse*' -and $empty -and $p.ExitCode -eq 65) ("stage 1 refused it too, wrote no image, exit 65: `"$said`"")

#    `ui` is no longer a refusal. There were three: `ui::App` was the name the sentence carried for
#    a crate that draws (`12 § 8.63`), `use ui;` imported "the whole window module", and `use ui::*`
#    the glob (`12 § 8.25`). Layers 2-5 (`12 § 8.68`) lower the value types, the frame buffer, the
#    canvas methods, the closure and the window procedure, so the shapes that needed a refusal
#    compile and run now — and the check is that they do, because a compiler that still refused
#    them would be refusing `examples/gui-demo`, which section 20 compiles and renders.
$uiShapes = @(
    @{ n = 'ui-bare'; src = 'use ui;' + "`n" + 'fn main() { println!("1"); }' },
    @{ n = 'ui-glob'; src = 'use ui::*;' + "`n" + 'fn main() { println!("1"); }' }
)
foreach ($r in $uiShapes) {
    $sp = Join-Path $work "$($r.n).krt"
    [IO.File]::WriteAllText($sp, $r.src, (New-Object Text.UTF8Encoding($false)))
    $spExe = Join-Path $work "$($r.n).exe"
    if (Test-Path $spExe) { Remove-Item $spExe }
    $p = Start-Process $stage0 -ArgumentList ('"' + $sp + '"'), ('"' + $spExe + '"') -RedirectStandardOutput (Join-Path $work "$($r.n).out") -RedirectStandardError (Join-Path $work "$($r.n).err") -PassThru -NoNewWindow
    if (-not $p.WaitForExit(30000)) { $p.Kill(); throw "$($r.n): stage 0 did not finish in 30 s" }
    $err = Get-Content (Join-Path $work "$($r.n).err") -Raw -ErrorAction SilentlyContinue
    if ($null -eq $err) { $err = '' }
    $made = (Test-Path $spExe) -and ((Get-Item $spExe).Length -gt 0)
    $ran = ''; $code = -1
    if ($made) {
        $q = Start-Process $spExe -RedirectStandardOutput (Join-Path $work "$($r.n).run.out") -RedirectStandardError (Join-Path $work "$($r.n).run.err") -PassThru -NoNewWindow
        if (-not $q.WaitForExit(30000)) { $q.Kill(); throw "$($r.n).exe did not finish in 30 s" }
        $ran = (Get-Content (Join-Path $work "$($r.n).run.out") -Raw -ErrorAction SilentlyContinue)
        if ($null -eq $ran) { $ran = '' }
        $ran = $ran.Trim()
        $code = $q.ExitCode
    }
    Say ($p.ExitCode -eq 0 -and $made -and $code -eq 0 -and $ran -eq '1' -and $err.Trim() -eq '') ("$($r.n):" + ' imported, compiled, ran and printed "' + $ran + '", nothing on stderr')
}
#    The name that used to be refused, now compiled by both stages and run: a constant of a
#    runtime type is a value like any other (`12 § 8.64`).
$uiWhite = Join-Path $work 'ui-white.krt'
[IO.File]::WriteAllText($uiWhite, 'use ui::{Color};' + "`n" + 'fn main() { let w = Color::WHITE; println!("{} {}", w.r, w.g); }', (New-Object Text.UTF8Encoding($false)))
$uiWhiteExe = Join-Path $work 'ui-white.exe'
$p = Start-Process $stage0 -ArgumentList ('"' + $uiWhite + '"'), ('"' + $uiWhiteExe + '"') -RedirectStandardOutput (Join-Path $work 'ui-white.out') -RedirectStandardError (Join-Path $work 'ui-white.err') -PassThru -NoNewWindow
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'ui-white: stage 0 did not finish in 30 s' }
$uiWhiteRun = Join-Path $work 'ui-white.run.out'
$q = Start-Process $uiWhiteExe -RedirectStandardOutput $uiWhiteRun -RedirectStandardError (Join-Path $work 'ui-white.run.err') -PassThru -NoNewWindow
if (-not $q.WaitForExit(30000)) { $q.Kill(); throw 'ui-white.exe did not finish in 30 s' }
$got = Get-Content $uiWhiteRun -Raw -ErrorAction SilentlyContinue
if ($null -eq $got) { $got = '' }
$got = $got.Trim()
Say ($p.ExitCode -eq 0 -and $q.ExitCode -eq 0 -and $got -eq '255 255') ('`Color::WHITE` is a value now: it compiles and prints "' + $got + '"')
#    And the same file with the name in a comment and not in code: prepending the prelude must not
#    turn documentation into a refusal, which is the mistake this check exists to keep.
$uiDoc = Join-Path $work 'ui-comment.krt'
[IO.File]::WriteAllText($uiDoc, 'use ui::{Color};' + "`n" + '// Color::WHITE is the one name in this import that this compiler does not have.' + "`n" + 'fn main() { let c = Color::rgb(1, 2, 3); println!("{}", c); }', (New-Object Text.UTF8Encoding($false)))
$uiDocExe = Join-Path $work 'ui-comment.exe'
$p = Start-Process $stage0 -ArgumentList ('"' + $uiDoc + '"'), ('"' + $uiDocExe + '"') -RedirectStandardOutput (Join-Path $work 'ui-comment.out') -RedirectStandardError (Join-Path $work 'ui-comment.err') -PassThru -NoNewWindow
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'ui-comment: stage 0 did not finish in 30 s' }
$uiDocRun = Join-Path $work 'ui-comment.run.out'
$q = Start-Process $uiDocExe -RedirectStandardOutput $uiDocRun -RedirectStandardError (Join-Path $work 'ui-comment.run.err') -PassThru -NoNewWindow
if (-not $q.WaitForExit(30000)) { $q.Kill(); throw 'ui-comment.exe did not finish in 30 s' }
$got = Get-Content $uiDocRun -Raw -ErrorAction SilentlyContinue
if ($null -eq $got) { $got = '' }
$got = $got.Trim()
Say ($p.ExitCode -eq 0 -and $q.ExitCode -eq 0 -and $got -eq 'Color { r: 1, g: 2, b: 3 }') ('a name in a comment is documentation, not an import: the same file compiles, runs and prints "' + $got + '"')
#    The other half of that row, still a refusal and still by number: a string or a float constant
#    inside an `impl` would need the string and float tables keyed by the type that owns the name,
#    and neither has that word (`12 § 8.65`).
$implOther = @(
    @{ n = 'impl-str';   src = 'struct Body { n: i64 }' + "`n" + 'impl Body { pub const K: str = "x"; }' + "`n" + 'fn main() { println!("{}", Body::K); }' },
    @{ n = 'impl-float'; src = 'struct Body { n: i64 }' + "`n" + 'impl Body { pub const K: f64 = 1.5; }' + "`n" + 'fn main() { println!("{:.1}", Body::K); }' }
)
foreach ($r in $implOther) {
    $sp = Join-Path $work "$($r.n).krt"
    [IO.File]::WriteAllText($sp, $r.src, (New-Object Text.UTF8Encoding($false)))
    $spExe = Join-Path $work "$($r.n).exe"
    if (Test-Path $spExe) { Remove-Item $spExe }
    $p = Start-Process $stage0 -ArgumentList ('"' + $sp + '"'), ('"' + $spExe + '"') -RedirectStandardOutput (Join-Path $work "$($r.n).out") -RedirectStandardError (Join-Path $work "$($r.n).err") -PassThru -NoNewWindow
    if (-not $p.WaitForExit(30000)) { $p.Kill(); throw "$($r.n): stage 0 did not finish in 30 s" }
    $said = (Get-Content (Join-Path $work "$($r.n).err") -Raw).Trim()
    $empty = (-not (Test-Path $spExe)) -or ((Get-Item $spExe).Length -eq 0)
    Say ($p.ExitCode -eq 65 -and $empty -and $said -like '*check 94*') ("$($r.n): refused by number, wrote no image, exit 65: `"$said`"")
}
#    What a struct's rendering does *not* carry, said with a number: a field width. `{:>6}` on a
#    struct is a padded rendering, and padding a block's text is a string operation this compiler
#    has no rule for; `check 98` says so instead of printing the block's address (`12 § 8.49`).
$spW = Join-Path $work 'struct-width.krt'
Set-Content -Path $spW -Value "struct P { x: i64 }`nfn main() { let p = P { x: 1 }; println!(`"[{:>6}]`", p); }" -NoNewline -Encoding utf8
$spWExe = Join-Path $work 'struct-width.exe'
$p = Start-Process $stage0 -ArgumentList ('"' + $spW + '"'), ('"' + $spWExe + '"') -RedirectStandardOutput (Join-Path $work 'spw.out') -RedirectStandardError (Join-Path $work 'spw.err') -PassThru -NoNewWindow
if (-not $p.WaitForExit(30000)) { $p.Kill(); throw 'struct-width: stage 0 did not finish in 30 s' }
$said = (Get-Content (Join-Path $work 'spw.err') -Raw).Trim()
$empty = (-not (Test-Path $spWExe)) -or ((Get-Item $spWExe).Length -eq 0)
Say ($p.ExitCode -eq 65 -and $empty -and $said -like '*check 98*') ("stage 0 refused a field width on a struct, wrote no image, exit 65: `"$said`"")

#    `["a", "b"]` used to be refused at `check 94`, because an array was eight-byte words with no
#    element type and `{}` on a read would have printed an address where `karat run` prints text.
#    The array now carries the kind (`KIND_ARRSTR`), so reading an element is the object stored
#    there and the two engines answer the same thing — the fixture moved from a refusal to the
#    byte-for-byte table above (`12 § 8.36`).

# 7. The status is part of the interface. `exit(code)` is a builtin now because a driver has two
#    answers and `return` can only express one: a compiler that exits 0 after refusing a program
#    tells `make` the build succeeded and produced nothing. 65 is "data error", 73 "cannot create".
$nowhere = Join-Path $work 'nodir\out.exe'
$p = Start-Process $s1 -ArgumentList ('"' + $own + '"'), ('"' + $nowhere + '"') -RedirectStandardOutput (Join-Path $work 'nowhere.out') -RedirectStandardError (Join-Path $work 'nowhere.err') -PassThru -NoNewWindow
if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'the writable-path check did not finish in 120 s' }
$said = (Get-Content (Join-Path $work 'nowhere.err') -Raw).Trim()
Say ($p.ExitCode -eq 73 -and $said -like 'karatn: wrote 0 of*') ("a path that cannot be created: exit 73, no image: `"$said`"")

# 8. The full compiler. `bootstrap/karatc` is Karat's `c` backend written in Karat: a lexer, three
#    passes, a Pratt expression parser, a type pass and an emitter — the thing that has been
#    compiling this repository since v0.16. Until now only the C backend could build it, so "Karat
#    compiles Karat" was true of a subset compiler (this one) and not of the real one. Stage 0 must
#    compile it, and the compiler it produces must write exactly the C the C-built karatc writes:
#    on a fixture, and on its own source. Then the C fixpoint is re-taken through that build, so
#    the chain is Karat source -> Karat compiler -> C -> cc -> the same C again.
function Emit($compiler, $src, $tag) {
    $out = Join-Path $work "$tag.c"
    $err = Join-Path $work "$tag.cerr"
    $line = '"' + $compiler + '" "' + $src + '" > "' + $out + '" 2> "' + $err + '"'
    $null = cmd /c $line
    if (-not (Test-Path $out)) { throw "${tag}: the compiler wrote nothing: $((Get-Content $err -Raw).Trim())" }
    return $out
}

$kcCrate = Join-Path $root 'bootstrap\karatc'
$kcOwn = Join-Path $kcCrate 'src\main.krt'
$ref = Join-Path $work 'karatc-ref.exe'
& $karat build $kcCrate --out $ref | Out-Null
Say ($LASTEXITCODE -eq 0 -and (Test-Path $ref)) ('the reference: karat build built karatc.exe (' + (Get-Item $ref).Length + ' B)')

$kc = CompileByPath $stage0 $kcOwn 'karatc-by-karatn'
Say ((Get-Item $kc).Length -gt 32768) ("stage 0 compiled karatc: $((Get-Item $kc).Length) B of image, no C and no cc in the build")

$fixture = Join-Path $root 'tests\native\n10-primes\src\main.krt'
$p = Emit $kc $fixture 'karatn-primes'
$q = Emit $ref $fixture 'ref-primes'
Say ((Get-Item $p).Length -gt 256 -and (SameBytes $p $q)) ("karatn-built karatc wrote the C the C-built karatc writes for n10-primes ($((Get-Item $p).Length) B)")

$p = Emit $kc $kcOwn 'karatn-self'
$q = Emit $ref $kcOwn 'ref-self'
Say ((Get-Item $p).Length -gt 50000 -and (SameBytes $p $q)) ("and for its own source ($((Get-Item $p).Length) B)")

# The largest source is the other compiler: 259 functions, and the static tables in `karatc`
# are sized from the biggest file it has read (`12 § 8.43`). This row is the one that went red at
# `index 6400 is out of bounds for length 6400` when the function table stopped at 256; a check on
# `karatc`'s own 117 functions could not see it.
$knOwn = Join-Path $root 'bootstrap\karatn\src\main.krt'
$u = Emit $kc $knOwn 'karatn-on-karatn'
$v = Emit $ref $knOwn 'ref-on-karatn'
Say ((Get-Item $u).Length -gt 300000 -and (SameBytes $u $v)) ("and for karatn itself, the largest source ($((Get-Item $u).Length) B)")

$stage2 = Join-Path $work 'karatc-stage2.exe'
& $Cc -std=c11 -O2 -I $kcCrate $p -o $stage2 2>&1 | Select-Object -First 6
$ok = $LASTEXITCODE -eq 0
if ($ok) { $r = Emit $stage2 $kcOwn 'karatn-fix'; $ok = SameBytes $p $r }
Say $ok ("fixpoint through karatn: cc of the C karatn-built karatc wrote emits the same $((Get-Item $p).Length) B again")

# 8b. The second generation. Everything above proves one compiler agrees with itself; this row
#     proves the *chain* closes: the C that `karatc` — itself built by `karatn`, no C compiler
#     anywhere in that build — wrote for `karatn` is compiled once by `cc`, and the `karatn` that
#     comes out must write the same image stage 0 wrote. The intermediate compiler read a
#     259-function source to size its own tables (`12 § 8.43`), so this is also the row where a
#     table one function short of the largest input fails: a fixpoint on `karatc`'s own 117
#     functions cannot see it.
$knFromC = Join-Path $work 'karatn-from-karatc-c.exe'
& $Cc -std=c11 -O2 -I $kcCrate $u -o $knFromC 2>&1 | Select-Object -First 6
$okL = $LASTEXITCODE -eq 0
if ($okL) {
    # 156 s on this box against stage 0's two: `karatc` writes the checked arithmetic and the
    # `krt_at` calls that `karatn` proves away, so the same source runs through a slower compiler.
    # The limit is the machine's patience, not the compiler's contract.
    $img = CompileToPath $knFromC $knOwn 'karatn-from-karatc-image' 600000
    $okL = (Test-Path $img) -and (SameBytes $img $s1)
}
Say $okL ("second generation: cc of the C the no-C karatc wrote for karatn is a karatn that writes the same $($l1) B image")

# 9. The trap, in one message. Until v0.27 an image karatn wrote exited 70 for an index off the
#    end and said nothing, while both `tools/karat` engines printed
#    `error[E-0700]: index N is out of bounds for length M` (12 § 8.11 named the difference). The
#    two lines below were written down from the interpreter before this check existed, and the
#    check is that all three engines now produce them — same words, same stream, same status.
$oobCrate = Join-Path $work 'oob'
New-Item -ItemType Directory -Force -Path (Join-Path $oobCrate 'src') | Out-Null
Set-Content -Path (Join-Path $oobCrate 'Karat.toml') -Value @'
[package]
name = "oob"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
$oobSrc = Join-Path $oobCrate 'src\main.krt'
Set-Content -Path $oobSrc -Value @'
fn main() {
    let mut a = zeros(3);
    a[3] = 7;
    println!("{}", a[0]);
}
'@

function RunSay($exe, $argList, $errPath, $tag) {
    $p = Start-Process $exe -ArgumentList $argList -RedirectStandardOutput (Join-Path $work "$tag.out") -RedirectStandardError $errPath -PassThru -NoNewWindow
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$tag did not finish in 120 s" }
    return $p.ExitCode
}

$wantStore = 'error[E-0700]: index 3 is out of bounds for length 3'
$e1 = Join-Path $work 'oob-run.err'
$c1 = RunSay $karat @('run', ('"' + $oobCrate + '"')) $e1 'oob-run'
$said1 = (Get-Content $e1 -Raw).Trim()

$oobExe = Compile $stage0 $oobSrc 'oob-stage0'
$e2 = Join-Path $work 'oob-s0.err'
$c2 = RunSay $oobExe @() $e2 'oob-s0'
$said2 = (Get-Content $e2 -Raw).Trim()

$oobExe2 = Compile $s1 $oobSrc 'oob-stage1'
$e3 = Join-Path $work 'oob-s1.err'
$c3 = RunSay $oobExe2 @() $e3 'oob-s1'
$said3 = (Get-Content $e3 -Raw).Trim()

Say ($c1 -eq 70 -and $c2 -eq 70 -and $c3 -eq 70 -and $said1 -eq $wantStore -and $said2 -eq $wantStore -and $said3 -eq $wantStore) `
    ("a store off the end: interpreter, stage 0 and stage 1 all say `"$wantStore`" and exit 70")

# The same for `set_byte`, which is the other bounds-checked store in the subset: a byte buffer of
# four, written at index nine. The count is the buffer's, not the program's.
$byteSrc = Join-Path $work 'oobbyte.krt'
Set-Content -Path $byteSrc -Value @'
fn main() {
    let b = bytes(4);
    set_byte(b, 9, 65);
    println!("{}", 1);
}
'@
$wantByte = 'error[E-0700]: index 9 is out of bounds for length 4'
$byteExe = Compile $s1 $byteSrc 'oobbyte'
$e4 = Join-Path $work 'oobbyte.err'
$c4 = RunSay $byteExe @() $e4 'oobbyte'
$said4 = (Get-Content $e4 -Raw).Trim()
Say ($c4 -eq 70 -and $said4 -eq $wantByte) ("a byte off the end: `"$wantByte`" and exit 70")

# A *read* off the end. `a[i]` used to be a plain load in karatn's images — it wrote into whatever
# followed the object on a store and read whatever followed it on a load. The load is now the same
# test as the store, with the same sentence, so the three engines are one engine again.
$readSrc = Join-Path $work 'oobread.krt'
Set-Content -Path $readSrc -Value @'
fn main() {
    let a = zeros(3);
    a[0] = 7;
    println!("{}", a[0]);
    println!("{}", a[3]);
    println!("{}", 1);
}
'@
$wantRead = 'error[E-0700]: index 3 is out of bounds for length 3'
$readExe = Compile $s1 $readSrc 'oobread'
$e5 = Join-Path $work 'oobread.err'
$c5 = RunSay $readExe @() $e5 'oobread'
$said5 = (Get-Content $e5 -Raw).Trim()
$out5 = Get-Content (Join-Path $work 'oobread.out') -Raw
Say ($c5 -eq 70 -and $said5 -eq $wantRead -and $out5.Trim() -eq '7') `
    ("a read off the end: `"$wantRead`", exit 70, and the line before it printed")

# `byte_at` is the other half of the same question, and `docs/01 § 19` answers it the other way: a
# byte outside the buffer is 0, on both ends, because a scanner must be able to look past its data.
# All three engines answer 97 0 0 for `"abc"` at 0, 3 and -2 — and this is the shape karatn's own
# parser is written in, so the check is also a check that the compiler can read its own source.
$totCrate = Join-Path $work 'totalbyte-crate'
New-Item -ItemType Directory -Force -Path (Join-Path $totCrate 'src') | Out-Null
Set-Content -Path (Join-Path $totCrate 'Karat.toml') -Value @'
[package]
name = "totalbyte"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
$totSrc = Join-Path $totCrate 'src\main.krt'
Set-Content -Path $totSrc -Value @'
fn main() {
    let s = "abc";
    println!("{} {} {}", byte_at(s, 0), byte_at(s, 3), byte_at(s, -2));
}
'@
$totExe = Compile $s1 $totSrc 'totalbyte'
$e6 = Join-Path $work 'totalbyte.err'
$c6 = RunSay $totExe @() $e6 'totalbyte'
$said6 = (Get-Content (Join-Path $work 'totalbyte.out') -Raw).Trim()
$e7 = Join-Path $work 'totalbyte-i.err'
$c7 = RunSay $karat @('run', ('"' + $totCrate + '"')) $e7 'totalbyte-i'
$said7 = (Get-Content (Join-Path $work 'totalbyte-i.out') -Raw).Trim()
Say ($c6 -eq 0 -and $c7 -eq 0 -and $said6 -eq '97 0 0' -and $said7 -eq '97 0 0') `
    ("byte_at is total: `"97 0 0`" for abc at 0, 3 and -2, from the interpreter and from an image")

# 10. `+` on two strings. In both full engines it concatenates, and until v0.29 karatn's images
#     added two pointers instead: the same program that printed `karat!` from the interpreter died
#     of an access violation in `WriteFile`, because the "length" of the sum was an address. A path
#     built out of `arg(0)` is the shape this exists for.
$catSrc = Join-Path $work 'concat.krt'
Set-Content -Path $catSrc -Value @'
fn main() {
    let a = "ka";
    let b = "rat";
    let s = a + b;
    let t = s + "!" + a;
    println!("{} {} {}", s, len(t), t);
    let e = "";
    let u = e + a + e;
    println!("[{}] {} {}", u, len(u), arg(0) + "/" + arg(1));
}
'@
$wantCat = 'karat 8 karat!ka
[ka] 2 one/two'
$cat0 = Compile $stage0 $catSrc 'concat-s0'
$e8 = Join-Path $work 'concat-s0.err'
$c8 = RunSay $cat0 @('one', 'two') $e8 'concat-s0'
$said8 = (Get-Content (Join-Path $work 'concat-s0.out') -Raw).Trim()
$cat1 = Compile $s1 $catSrc 'concat-s1'
$e9 = Join-Path $work 'concat-s1.err'
$c9 = RunSay $cat1 @('one', 'two') $e9 'concat-s1'
$said9 = (Get-Content (Join-Path $work 'concat-s1.out') -Raw).Trim()
Say ($c8 -eq 0 -and $c9 -eq 0 -and $said8 -eq $wantCat -and $said9 -eq $wantCat) `
    ("`"a + b`" concatenates: stage 0 and stage 1 both print the two lines the interpreter prints")

$catCrate = Join-Path $work 'concat-crate'
New-Item -ItemType Directory -Force -Path (Join-Path $catCrate 'src') | Out-Null
Set-Content -Path (Join-Path $catCrate 'Karat.toml') -Value @'
[package]
name = "concat"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
Copy-Item $catSrc (Join-Path $catCrate 'src\main.krt')
$e10 = Join-Path $work 'concat-i.err'
$c10 = RunSay $karat @('run', ('"' + $catCrate + '"'), '--', 'one', 'two') $e10 'concat-i'
$said10 = (Get-Content (Join-Path $work 'concat-i.out') -Raw).Trim()
Say ($c10 -eq 0 -and $said10 -eq $wantCat) "and so does the interpreter, word for word"

# 11. `==` on two strings. It compared the two pointers, so the same text spelled twice answered
#     "not equal" in an image and "equal" in the interpreter — a wrong number rather than a crash,
#     which is the worse of the two to leave in. `!=` is the same routine, flipped.
$eqSrc = Join-Path $work 'streq.krt'
Set-Content -Path $eqSrc -Value @'
fn main() {
    let a = "karat";
    let b = "karat";
    let c = "kara";
    let n = 3;
    let mut k = 0;
    if a == b { k = k + 1; }
    if a == c { k = k + 10; }
    if a != c { k = k + 100; }
    if n == 3 { k = k + 1000; }
    println!("{}", k);
}
'@
$wantEq = '1101'
$eq0 = Compile $stage0 $eqSrc 'streq-s0'
$e11 = Join-Path $work 'streq-s0.err'
$c11 = RunSay $eq0 @() $e11 'streq-s0'
$said11 = (Get-Content (Join-Path $work 'streq-s0.out') -Raw).Trim()
$eq1 = Compile $s1 $eqSrc 'streq-s1'
$e12 = Join-Path $work 'streq-s1.err'
$c12 = RunSay $eq1 @() $e12 'streq-s1'
$said12 = (Get-Content (Join-Path $work 'streq-s1.out') -Raw).Trim()
Say ($c11 -eq 0 -and $c12 -eq 0 -and $said11 -eq $wantEq -and $said12 -eq $wantEq) `
    ("`"a == b`" compares the bytes: stage 0 and stage 1 both answer `"$wantEq`"")

$eqCrate = Join-Path $work 'streq-crate'
New-Item -ItemType Directory -Force -Path (Join-Path $eqCrate 'src') | Out-Null
Set-Content -Path (Join-Path $eqCrate 'Karat.toml') -Value @'
[package]
name = "streq"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
Copy-Item $eqSrc (Join-Path $eqCrate 'src\main.krt')
$e13 = Join-Path $work 'streq-i.err'
$c13 = RunSay $karat @('run', ('"' + $eqCrate + '"')) $e13 'streq-i'
$said13 = (Get-Content (Join-Path $work 'streq-i.out') -Raw).Trim()
Say ($c13 -eq 0 -and $said13 -eq $wantEq) "and the interpreter answers the same numbers"

# 12. `s[i]` on a string is one byte, as a string of length 1 (`01 § 19`), and an index off either
#     end is `E-0700` with status 70 rather than a clamp. The check folds the string comparison into
#     a number for the same reason section 10 does: `{}` prints `true` in the interpreter and `1` in
#     an image (`00 § Open`).
$idxSrc = Join-Path $work 'stridx.krt'
Set-Content -Path $idxSrc -Value @'
fn main() {
    let s = "abcdef";
    println!("{} {} {}", s[0], s[3], len(s[0]));
    let mut i = 0;
    let mut out = "";
    loop invariant { i >= 0 } {
        if i >= len(s) { break; }
        out = out + s[i];
        i += 1;
    }
    if out == s { println!("same {}", len(out)); } else { println!("different {}", len(out)); }
}
'@
$wantIdx = 'a d 1
same 6'
$idx0 = CompileByPath $stage0 $idxSrc 'stridx-s0'
$e14 = Join-Path $work 'stridx-s0.err'
$c14 = RunSay $idx0 @() $e14 'stridx-s0'
$said14 = (Get-Content (Join-Path $work 'stridx-s0.out') -Raw).Trim()
$idx1 = CompileByPath $s1 $idxSrc 'stridx-s1'
$e15 = Join-Path $work 'stridx-s1.err'
$c15 = RunSay $idx1 @() $e15 'stridx-s1'
$said15 = (Get-Content (Join-Path $work 'stridx-s1.out') -Raw).Trim()
$idxCrate = Join-Path $work 'stridx-crate'
New-Item -ItemType Directory -Force -Path (Join-Path $idxCrate 'src') | Out-Null
Set-Content -Path (Join-Path $idxCrate 'Karat.toml') -Value @'
[package]
name = "stridx"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
Copy-Item $idxSrc (Join-Path $idxCrate 'src\main.krt')
$e16 = Join-Path $work 'stridx-i.err'
$c16 = RunSay $karat @('run', ('"' + $idxCrate + '"')) $e16 'stridx-i'
$said16 = (Get-Content (Join-Path $work 'stridx-i.out') -Raw).Trim()
Say ($c14 -eq 0 -and $c15 -eq 0 -and $c16 -eq 0 -and $said14 -eq $wantIdx -and $said15 -eq $wantIdx -and $said16 -eq $wantIdx) `
    ("`"s[i]`" is one byte as a string: stage 0, stage 1 and the interpreter print the same two lines, and a loop that rebuilds the string gets it back")

$oobIdx = Join-Path $work 'stridx-oob.krt'
Set-Content -Path $oobIdx -Value @'
fn main() {
    let s = "abc";
    println!("{}", s[3]);
}
'@
$wantIdxOob = 'error[E-0700]: index 3 is out of bounds for length 3'
$oobIdxExe = CompileByPath $s1 $oobIdx 'stridx-oob'
$e17 = Join-Path $work 'stridx-oob.err'
$c17 = RunSay $oobIdxExe @() $e17 'stridx-oob'
$said17 = (Get-Content $e17 -Raw).Trim()
Say ($c17 -eq 70 -and $said17 -eq $wantIdxOob) ("a byte past the end of a string is the same trap: `"$wantIdxOob`" and exit 70")

# 13. The type of a parameter is read, and it decides three things (`12 § 8.11`): a `[i64]`
#     parameter is indexed as eight-byte elements, a `str` parameter formats as text rather than as
#     the address of its first byte, is one byte under `s[i]`, and concatenates with `+`. All three
#     engines must print the same four lines. The second line is the one that was wrong: with a
#     `str` parameter unmarked, karatn emitted the address (`5368717368`) where the interpreter
#     printed `param`, and the `karatc` it built said `karatc: line 2: 5368879664` instead of the
#     sentence in its own source (R56-05, R57-01).
$parSrc = Join-Path $work 'parkinds.krt'
Set-Content -Path $parSrc -Value @'
fn g(xs: [i64], i: i64) -> i64 { xs[i] }
fn say(x: str) -> i64 { println!("{}", x); len(x) }
fn bang(x: str) -> str { x + "!" }
fn first(x: str) -> str { x[0] }
fn main() {
    let mut a = zeros(4);
    a[2] = 9;
    println!("{} {}", g(a, 2), len(a));
    say("param");
    println!("{} {}", bang("hi"), first("xyz"));
}
'@
$wantPar = "9 4`nparam`nhi! x"
$par0 = CompileByPath $stage0 $parSrc 'parkinds-s0'
$e18 = Join-Path $work 'parkinds-s0.err'
$c18 = RunSay $par0 @() $e18 'parkinds-s0'
$said18 = ((Get-Content (Join-Path $work 'parkinds-s0.out') -Raw) -replace "`r`n","`n").Trim()
$par1 = CompileByPath $s1 $parSrc 'parkinds-s1'
$e19 = Join-Path $work 'parkinds-s1.err'
$c19 = RunSay $par1 @() $e19 'parkinds-s1'
$said19 = ((Get-Content (Join-Path $work 'parkinds-s1.out') -Raw) -replace "`r`n","`n").Trim()
$parCrate = Join-Path $work 'parkinds-crate'
New-Item -ItemType Directory -Force -Path (Join-Path $parCrate 'src') | Out-Null
Set-Content -Path (Join-Path $parCrate 'Karat.toml') -Value @'
[package]
name = "parkinds"
version = "0.1.0"
edition = "2027"
mode = "safety"

[lib]
crate-type = ["bin"]
'@
Copy-Item $parSrc (Join-Path $parCrate 'src\main.krt')
$e20 = Join-Path $work 'parkinds-i.err'
$c20 = RunSay $karat @('run', ('"' + $parCrate + '"')) $e20 'parkinds-i'
$said20 = ((Get-Content (Join-Path $work 'parkinds-i.out') -Raw) -replace "`r`n","`n").Trim()
Say ($c18 -eq 0 -and $c19 -eq 0 -and $c20 -eq 0 -and $said18 -eq $wantPar -and $said19 -eq $wantPar -and $said20 -eq $wantPar) `
    ("a parameter's declared type decides how it is read: stage 0, stage 1 and the interpreter all print ``9 4``, ``param`` as text, and ``hi! x``")

# 14. A crate under `examples/`, compiled by the compiler this repository writes in Karat, with no
#     C anywhere: `examples/index` is the crate that asks the second obligation of the backend, so
#     it carries `req`/`ens` blocks this compiler does not read and walks three arrays with
#     `for i in 0..len(xs)`. Its four lines must be the interpreter's four lines (`12 § 8.29`).
$idxCrate = Join-Path $root 'examples\index'
$idxSrc = Join-Path $idxCrate 'src\main.krt'
$eIdxI = Join-Path $work 'index-i.err'
$cIdxI = RunSay $karat @('run', ('"' + $idxCrate + '"')) $eIdxI 'index-i'
$wantIdx = ((Get-Content (Join-Path $work 'index-i.out') -Raw) -replace "`r`n","`n")
$idx0 = CompileByPath $stage0 $idxSrc 'index-s0'
$eIdx0 = Join-Path $work 'index-s0.err'
$cIdx0 = RunSay $idx0 @() $eIdx0 'index-s0'
$gotIdx0 = ((Get-Content (Join-Path $work 'index-s0.out') -Raw) -replace "`r`n","`n")
$idx1 = CompileByPath $s1 $idxSrc 'index-s1'
$eIdx1 = Join-Path $work 'index-s1.err'
$cIdx1 = RunSay $idx1 @() $eIdx1 'index-s1'
$gotIdx1 = ((Get-Content (Join-Path $work 'index-s1.out') -Raw) -replace "`r`n","`n")
Say ($cIdxI -eq 0 -and $cIdx0 -eq 0 -and $cIdx1 -eq 0 -and $gotIdx0 -eq $wantIdx -and $gotIdx1 -eq $wantIdx) `
    ("examples/index compiled with no C prints the interpreter's four lines (index: by_constant 90 / by_loop 36 / by_argument 12 / total 138)")

# 15. The crate this whole line of work was for: `examples/cli-demo` is two files (`vendor/cli` and
#     the demo), a table with a formatted column, a `match` that answers a string, a `while` with
#     its clauses, `now_ms`, `join`, `to_string` on four kinds and a narrowing cast. Compiled by the
#     compiler written in Karat, with no C anywhere, its 36 lines must be the interpreter's 36 lines
#     once the wall-clock columns are masked — the two engines are allowed to take different times
#     and are not allowed to print different answers (`12 § 8.34`, `12 § 8.35`).
$cliCrate = Join-Path $root 'examples\cli-demo'
$cliUnit = @((Join-Path $root 'vendor\cli\src\lib.krt'), (Join-Path $cliCrate 'src\main.krt'))
$eCliI = Join-Path $work 'cli-i.err'
$cCliI = RunSay $karat @('run', ('"' + $cliCrate + '"')) $eCliI 'cli-i'
$mask = { param($p) ((Get-Content $p -Raw) -replace "`r`n","`n") -replace '\d+ ms','N ms' }
$wantCli = & $mask (Join-Path $work 'cli-i.out')
$cliExe = Join-Path $work 'cli.s0.exe'
if (Test-Path $cliExe) { Remove-Item $cliExe }
$eCli = Join-Path $work 'cli-s0.err'
$line = '"' + $stage0 + '" "' + $cliUnit[0] + '" "' + $cliUnit[1] + '" "' + $cliExe + '" 2> "' + $eCli + '"'
$null = cmd /c $line
if (-not (Test-Path $cliExe)) { throw "cli-demo: the compiler wrote no image: $((Get-Content $eCli -Raw).Trim())" }
$cCli0 = RunSay $cliExe @() (Join-Path $work 'cli-s0.err2') 'cli-s0'
$gotCli = & $mask (Join-Path $work 'cli-s0.out')
Say ($cCliI -eq 0 -and $cCli0 -eq 0 -and $gotCli -eq $wantCli) `
    ("examples/cli-demo compiled with no C prints the interpreter's 36 lines, every one of them (v0.54)")

# 16. `examples/physics` — three files (`vendor/math`, `vendor/cli`, and the demo), an array of
#     structs (`[Body]`), nested `Vec3`/`f64` field reads (`bodies[i].p`, `b[k].p.x`), growable
#     `out.push(bodies[i].p)`, `1e-9`, `{}` on `f64`, and bare `println!()`. 100 steps through both
#     engines must match byte for byte once wall-clock `N ms` is masked (v0.61).
$physCrate = Join-Path $root 'examples\physics'
$physUnit = @((Join-Path $root 'vendor\math\src\lib.krt'), (Join-Path $root 'vendor\cli\src\lib.krt'), (Join-Path $physCrate 'src\main.krt'))
$ePhysI = Join-Path $work 'phys-i.err'
$cPhysI = RunSay $karat @('run', ('"' + $physCrate + '"'), '--', '100') $ePhysI 'phys-i'
$wantPhys = & $mask (Join-Path $work 'phys-i.out')
$physExe = Join-Path $work 'phys.s0.exe'
if (Test-Path $physExe) { Remove-Item $physExe }
$ePhys = Join-Path $work 'phys-s0.err'
$line = '"' + $stage0 + '" "' + $physUnit[0] + '" "' + $physUnit[1] + '" "' + $physUnit[2] + '" "' + $physExe + '" 2> "' + $ePhys + '"'
$null = cmd /c $line
if (-not (Test-Path $physExe)) { throw "physics: the compiler wrote no image: $((Get-Content $ePhys -Raw).Trim())" }
$cPhys0 = RunSay $physExe @('100') (Join-Path $work 'phys-s0.err2') 'phys-s0'
$gotPhys = & $mask (Join-Path $work 'phys-s0.out')
Say ($cPhysI -eq 0 -and $cPhys0 -eq 0 -and $gotPhys -eq $wantPhys) `
    ("examples/physics compiled with no C prints the interpreter's lines for 100 RK4 steps, byte for byte (v0.61)")

# 17. `examples/http-demo` — HTTP/1.1 parse, route and serialise (`vendor/cli` + demo), using
#     `split`, `starts_with`, `to_lower`, `trim`, chained methods on `[str]` indexing and struct
#     fields, and `len(r.body).to_string()`. Output must match `karat run` byte for byte (v0.61).
$httpCrate = Join-Path $root 'examples\http-demo'
$httpUnit = @((Join-Path $root 'vendor\cli\src\lib.krt'), (Join-Path $httpCrate 'src\main.krt'))
$eHttpI = Join-Path $work 'http-i.err'
$cHttpI = RunSay $karat @('run', ('"' + $httpCrate + '"')) $eHttpI 'http-i'
$wantHttp = ((Get-Content (Join-Path $work 'http-i.out') -Raw) -replace "`r`n","`n")
$httpExe = Join-Path $work 'http.s0.exe'
if (Test-Path $httpExe) { Remove-Item $httpExe }
$eHttp = Join-Path $work 'http-s0.err'
$line = '"' + $stage0 + '" "' + $httpUnit[0] + '" "' + $httpUnit[1] + '" "' + $httpExe + '" 2> "' + $eHttp + '"'
$null = cmd /c $line
if (-not (Test-Path $httpExe)) { throw "http-demo: the compiler wrote no image: $((Get-Content $eHttp -Raw).Trim())" }
$cHttp0 = RunSay $httpExe @() (Join-Path $work 'http-s0.err2') 'http-s0'
$gotHttp = ((Get-Content (Join-Path $work 'http-s0.out') -Raw) -replace "`r`n","`n")
Say ($cHttpI -eq 0 -and $cHttp0 -eq 0 -and $gotHttp -eq $wantHttp) `
    ("examples/http-demo compiled with no C prints the interpreter's output byte for byte (v0.61)")

# 18. `examples/compute` — `vendor/math` plus a fixed-point Mandelbrot — calls `par_run` and
#     `gpu_run` on a chunk function and prints the same sum from one core, from every core and from
#     the device. An image this compiler writes has neither a thread pool nor an OpenCL loader, so
#     both names lower to the evaluator's own split run here, and the three sums must still be one
#     number: the columns are the point of the crate (`12 § 8.48`).
$computeCrate = Join-Path $root 'examples\compute'
$computeUnit = @((Join-Path $root 'vendor\math\src\lib.krt'), (Join-Path $computeCrate 'src\main.krt'))
$eComputeI = Join-Path $work 'compute-i.err'
$cComputeI = RunSay $karat @('run', ('"' + $computeCrate + '"')) $eComputeI 'compute-i'
$wantCompute = ((Get-Content (Join-Path $work 'compute-i.out') -Raw) -replace "`r`n","`n")
$computeExe = Join-Path $work 'compute.s0.exe'
if (Test-Path $computeExe) { Remove-Item $computeExe }
$eCompute = Join-Path $work 'compute-s0.err'
$line = '"' + $stage0 + '" "' + $computeUnit[0] + '" "' + $computeUnit[1] + '" "' + $computeExe + '" 2> "' + $eCompute + '"'
$null = cmd /c $line
if (-not (Test-Path $computeExe)) { throw "compute: the compiler wrote no image: $((Get-Content $eCompute -Raw).Trim())" }
$cCompute0 = RunSay $computeExe @() (Join-Path $work 'compute-s0.err2') 'compute-s0'
$gotCompute = ((Get-Content (Join-Path $work 'compute-s0.out') -Raw) -replace "`r`n","`n")
Say ($cComputeI -eq 0 -and $cCompute0 -eq 0 -and $gotCompute -eq $wantCompute) `
    ("examples/compute compiled with no C prints the interpreter's three sums byte for byte (v0.67)")

# 19. `examples/accel` — the same four names without a library, and the one crate whose output says
#     where its numbers came from. Two lines are allowed to differ and both are named: `device`,
#     because an image has no `dlopen` and says `none (karatn)` where the evaluator says
#     `none (interpreter)`, and the three `ms` figures, which every gate in this repository masks.
$accelCrate = Join-Path $root 'examples\accel'
$accelUnit = @((Join-Path $root 'vendor\math\src\lib.krt'), (Join-Path $accelCrate 'src\main.krt'))
$maskDev = { param($p) (& $mask $p) -replace '(?m)^device\s+.*$','<device>' }
$eAccelI = Join-Path $work 'accel-i.err'
$cAccelI = RunSay $karat @('run', ('"' + $accelCrate + '"')) $eAccelI 'accel-i'
$wantAccel = & $maskDev (Join-Path $work 'accel-i.out')
$accelExe = Join-Path $work 'accel.s0.exe'
if (Test-Path $accelExe) { Remove-Item $accelExe }
$eAccel = Join-Path $work 'accel-s0.err'
$line = '"' + $stage0 + '" "' + $accelUnit[0] + '" "' + $accelUnit[1] + '" "' + $accelExe + '" 2> "' + $eAccel + '"'
$null = cmd /c $line
if (-not (Test-Path $accelExe)) { throw "accel: the compiler wrote no image: $((Get-Content $eAccel -Raw).Trim())" }
$cAccel0 = RunSay $accelExe @() (Join-Path $work 'accel-s0.err2') 'accel-s0'
$gotAccel = & $maskDev (Join-Path $work 'accel-s0.out')
Say ($cAccelI -eq 0 -and $cAccel0 -eq 0 -and $gotAccel -eq $wantAccel) `
    ("examples/accel compiled with no C agrees with the evaluator on one answer from three engines (v0.67)")
# 19b. `par_run` is the machine's cores, and a claim like that is a measurement or it is nothing
#     (`12 § 8.79`). The same crate, the same 4096 chunks, a range big enough for `now_ms()` to
#     see: the pieces must still add up to the single-core answer, and the threaded line must be
#     at least twice as quick as the one-core line. Those two numbers are printed by the crate
#     itself, so nothing here has to trust a stopwatch around a process.
$cParBig = RunSay $accelExe @('64000000', '4096') (Join-Path $work 'accel-par.err') 'accel-par'
$parText = ((Get-Content (Join-Path $work 'accel-par.out') -Raw) -replace "`r`n","`n")
$parSeq = [regex]::Match($parText, '(?m)^seq\s+(\d+)$').Groups[1].Value
$parPar = [regex]::Match($parText, '(?m)^par\s+(\d+)$').Groups[1].Value
$parGpu = [regex]::Match($parText, '(?m)^gpu\s+(\d+)$').Groups[1].Value
$msSeq = [int][regex]::Match($parText, 'seq (\d+) ms').Groups[1].Value
$msPar = [int][regex]::Match($parText, 'par (\d+) ms').Groups[1].Value
$parRatio = [math]::Round(($msSeq / [math]::Max($msPar, 1)), 1)
Say ($cParBig -eq 0 -and $parSeq -eq $parPar -and $parSeq -eq $parGpu -and $msSeq -gt 100 -and $msPar * 2 -lt $msSeq) `
    ("par_run on the core count: one answer ($parSeq) and $msPar ms against $msSeq ms on one core (${parRatio}x, v1.00)")

# 20. `examples/gui-demo` — a window drawn by an image. This is the crate the whole `ui` layer
#     exists for, and until v0.88 the only engine that could draw it was the evaluator: the
#     `c` backend refuses `ui` by name (`12 § 8.8`). Two things are checked. Offscreen first, because
#     a PNG is a file and a file can be compared: `--shot` frames from the image and from
#     `karat run` must be the same bytes, and the encoder was already checked from the outside
#     (`12 § 8.54`). Then the window, which is not compared but *run*: `RegisterClassExW`,
#     `CreateWindowExW`, a window procedure written in Karat whose address went into the class
#     through an immediate, and a `BitBlt` from the image's own DIB every frame (`12 § 8.68`).
#     The window needs a desktop, so it is the one check this gate skips when there is none.
$guiSrc = Join-Path $root 'examples\gui-demo\src\main.krt'
$guiExe = @()
foreach ($pair in @(@($stage0, 's0'), @($s1, 's1'), @($s2, 's2'))) {
    $guiExe += (Compile $pair[0] $guiSrc ('gui.' + $pair[1]))
}
Say ((SameBytes $guiExe[0] $guiExe[1]) -and (SameBytes $guiExe[0] $guiExe[2])) ("gui-demo: stage0 == stage1 == stage2 (" + (Get-Item $guiExe[0]).Length + ' B)')
$fa = Join-Path $work 'gui-a'
$fb = Join-Path $work 'gui-b'
$ei = Join-Path $work 'gui-i.err'
$cGuiI = RunSay $karat @('run', (Join-Path $root 'examples\gui-demo'), '--shot', $fb, '--frames', '8', '--every', '1') $ei 'gui-i'
$cGuiA = RunSay $guiExe[0] @('--shot', $fa, '--frames', '8', '--every', '1') (Join-Path $work 'gui-a.err') 'gui-a'
$frames = 0
for ($f = 0; $f -lt 8; $f++) {
    $nm = 'frame_' + ([string]$f).PadLeft(4, '0') + '.png'
    $x = Join-Path $fa $nm
    $y = Join-Path $fb $nm
    if ((Test-Path $x) -and (Test-Path $y) -and (SameBytes $x $y)) { $frames += 1 }
}
Say ($cGuiI -eq 0 -and $cGuiA -eq 0 -and $frames -eq 8) ("gui-demo --shot: 8 frames, image == karat run, byte for byte (" + (Get-Item (Join-Path $fa 'frame_0000.png')).Length + ' B each)')
if ($env:SESSIONNAME) {
    #    A frame budget, when one is asked for: `--frames 2` draws two and leaves.
    $gw = Join-Path $work 'gui-win.err'
    $cGuiW = RunSay $guiExe[0] @('--frames', '2') $gw 'gui-win'
    Say ($cGuiW -eq 0 -and (Get-Item $gw).Length -eq 0) 'gui-demo without --shot: a window, two frames, a closed message loop, exit 0'
    #    And with no budget at all the window must *stay*: `ui.rs` reads `frames: None` as "until the
    #    window is closed", and a compiled frame that drew once and returned was the same program
    #    answering a different question — the user saw a flash (`12 § 8.68`, R113-01). Three
    #    seconds is long enough that one frame and a return cannot pass and short enough to be a
    #    gate; the process is then ended from here because a gate cannot press the close box.
    $wi = Start-Process -FilePath $guiExe[0] -RedirectStandardError (Join-Path $work 'gui-idle.err') -PassThru -NoNewWindow
    Start-Sleep -Seconds 3
    $alive = -not $wi.HasExited
    if ($alive) { Stop-Process -Id $wi.Id -Force }
    $idleErr = Get-Content (Join-Path $work 'gui-idle.err') -Raw -ErrorAction SilentlyContinue
    if ($null -eq $idleErr) { $idleErr = '' }
    Say ($alive -and $idleErr.Trim() -eq '') 'gui-demo with no --frames: the window is still open after 3 s (it runs until it is closed)'
} else {
    Say $true 'gui-demo without --shot: skipped (no desktop session)'
}
# ---- 21. A bare image: no import table, and its status is its answer (v0.91, 12 § 8.70) --------
#    `--bare` writes an image that names no DLL at all. "No imports" is a byte question — the
#    import directory's RVA and size are zero and none of the four DLL names appears anywhere in
#    the file — and "the answer" is a process question: `main`'s value is the status the process
#    exits with, which is the only channel an image with no imports has.
$bareSrc = Join-Path $root 'bootstrap\karatn\examples\bare.krt'
$bareExe = Join-Path $work 'bare.exe'
$bareErr = Join-Path $work 'bare.err'
$bp = Start-Process $s2 -ArgumentList ('--bare "' + $bareSrc + '" "' + $bareExe + '"') -RedirectStandardOutput (Join-Path $work 'bare.out') -RedirectStandardError $bareErr -PassThru -NoNewWindow
#    A poll, not `WaitForExit($ms)`: that call answers `false` when the process has already exited
#    before it looks, and this compiler finishes a two-function program in milliseconds (measured:
#    `WaitForExit(30000)` false, `HasExited` true, status 0 on the next line).
$deadline = (Get-Date).AddSeconds(120)
while (-not $bp.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 50 }
if (-not $bp.HasExited) { $bp.Kill(); throw 'bare: the compiler did not finish in 120 s' }
$bb = Read-Bytes $bareExe
$brace = [Text.Encoding]::ASCII.GetString($bb)
$impRva = [BitConverter]::ToUInt32($bb, 208)
$impSize = [BitConverter]::ToUInt32($bb, 212)
$dllNames = 0
foreach ($nm in @('KERNEL32.dll', 'user32.dll', 'gdi32.dll', 'ucrtbase.dll')) {
    if ($brace.Contains($nm)) { $dllNames += 1 }
}
Say ($bp.ExitCode -eq 0 -and $impRva -eq 0 -and $impSize -eq 0 -and $dllNames -eq 0) ('a bare image names no import directory and no DLL: import RVA ' + $impRva + ', size ' + $impSize + ', ' + (Get-Item $bareExe).Length + ' B')
#    And it runs. `main` returns 1 + 2 + … + 99, and 4950 is the status the process ends with.
#    It ends there by syscall and not by returning: measured on this machine, an image that only
#    returned stayed alive with four threads waiting, because Windows ends a process when its
#    *last* thread exits and the host had injected threads of its own.
$brun = Start-Process $bareExe -RedirectStandardOutput (Join-Path $work 'bare-run.out') -RedirectStandardError (Join-Path $work 'bare-run.err') -PassThru -NoNewWindow
$bcode = -1
$bdead = (Get-Date).AddSeconds(30)
while (-not $brun.HasExited -and (Get-Date) -lt $bdead) { Start-Sleep -Milliseconds 50 }
if ($brun.HasExited) { $bcode = $brun.ExitCode } else { $brun.Kill() }
Say ($bcode -eq 4950) ("a bare image runs and exits with main's value: status $bcode (1 + 2 + … + 99 = 4950)")
#    A bare image that prints builds, and writes the bytes. The console is `12 § 8.93`: the handle is
#    the process's own `StandardOutput` out of the PEB and the write is the syscall `WriteFile` ends
#    in, so the image still imports nothing — and what it writes has to be the program's bytes, which
#    is why this check reads a file rather than a terminal.
$barep = Join-Path $work 'barep.krt'
[IO.File]::WriteAllText($barep, "fn main() {`n    println!(`"hi`");`n}`n", (New-Object Text.UTF8Encoding($false)))
$berr = Join-Path $work 'barep.err'
$barepExe = Join-Path $work 'barep.exe'
$bx = Start-Process $s2 -ArgumentList ('--bare "' + $barep + '" "' + $barepExe + '"') -RedirectStandardOutput (Join-Path $work 'barep.out') -RedirectStandardError $berr -PassThru -NoNewWindow
$bxdead = (Get-Date).AddSeconds(60)
while (-not $bx.HasExited -and (Get-Date) -lt $bxdead) { Start-Sleep -Milliseconds 50 }
if (-not $bx.HasExited) { $bx.Kill() }
$bxmsg = ((Get-Content $berr -Raw -ErrorAction SilentlyContinue) + '').Trim()
Say ($bx.ExitCode -eq 0 -and (Test-Path $barepExe)) ('a bare print builds an image: exit ' + $bx.ExitCode + ', "' + $bxmsg + '"')
if (Test-Path $barepExe) {
    $bpr = Start-Process $barepExe -RedirectStandardOutput (Join-Path $work 'barep-run.out') -RedirectStandardError (Join-Path $work 'barep-run.err') -PassThru -NoNewWindow
    $bprdead = (Get-Date).AddSeconds(30)
    while (-not $bpr.HasExited -and (Get-Date) -lt $bprdead) { Start-Sleep -Milliseconds 50 }
    if (-not $bpr.HasExited) { $bpr.Kill() }
    $bpout = ((Get-Content (Join-Path $work 'barep-run.out') -Raw -ErrorAction SilentlyContinue) + '') -replace "`r`n", "`n"
    Say ($bpr.HasExited -and $bpr.ExitCode -eq 0 -and $bpout -eq "hi`n") ('a bare image writes its own bytes: exit ' + $bpr.ExitCode + ', stdout "' + $bpout.Trim() + '"')
}

#    Rung D's conversation (`12 § 8.74`): two images, a server and a client, on loopback. The
#    server starts first, the client connects to it, and fixed bytes cross the socket — `KARAT`
#    and its echo — so the printed line is numbers and not handles. Two pairs: IPv4
#    (127.0.0.1, a 16-byte `sockaddr_in`) and IPv6 (`::1`, family 23, 28 bytes).
foreach ($fam in @(@('net-srv', 'net-cli', 'srv 1 0 0 0 5 5 1', 'cli 1 0 5 5 1'),
                   @('net6-srv', 'net6-cli', 'srv6 1 0 0 0 5 5 1', 'cli6 1 0 5 5 1'))) {
    $srv = $fam[0]
    $cli = $fam[1]
    $srvExe = Compile $s2 (Join-Path $crate "examples\$srv.krt") "$srv.exe"
    $cliExe = Compile $s2 (Join-Path $crate "examples\$cli.krt") "$cli.exe"
    $srvOut = Join-Path $work "$srv.out"
    $sp = Start-Process $srvExe -RedirectStandardOutput $srvOut -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 900
    $cliTxt = ((& $cliExe 2>&1 | Out-String) + '').Trim()
    $sdead = (Get-Date).AddSeconds(15)
    while (-not $sp.HasExited -and (Get-Date) -lt $sdead) { Start-Sleep -Milliseconds 50 }
    if (-not $sp.HasExited) { $sp.Kill() }
    $srvTxt = ''
    if (Test-Path $srvOut) { $srvTxt = ((Get-Content $srvOut -Raw) + '').Trim() }
    Say (($srvTxt -eq $fam[2]) -and ($cliTxt -eq $fam[3])) ("$srv -> $cli on loopback: server '" + $srvTxt + "', client '" + $cliTxt + "'")
}
#    `inet_pton` has to *parse*, and a parser that answered 1 for everything would pass both
#    conversations above. So a text that is not an address must answer 0: `256.0.0.1` is four
#    numbers with one of them out of range — the case a byte table cannot get wrong and a parser
#    can.
$ptonSrc = Join-Path $work 'pton.krt'
$ptonLines = @(
    'fn fill(dst: bytes, s: str) {'
    '    let mut i = 0;'
    '    while i < len(s)'
    '        invariant { 0 <= i }'
    '        decreases { len(s) - i }'
    '    {'
    '        set_byte(dst, i, byte_at(s, i));'
    '        i += 1;'
    '    }'
    '    set_byte(dst, len(s), 0);'
    '}'
    ''
    'fn main() {'
    '    let good = zeros(16);'
    '    let bad = zeros(16);'
    '    let sa = zeros(16);'
    '    fill(good, "127.0.0.1");'
    '    fill(bad, "256.0.0.1");'
    '    let ok = __ws(9, 2, __bptr(good, 0), __bptr(sa, 4), 0);'
    '    let no = __ws(9, 2, __bptr(bad, 0), __bptr(sa, 4), 0);'
    '    println!("{} {}", no, ok);'
    '    0'
    '}'
) -join "`n"
$ptonCode = ($ptonLines -join "`n") + "`n"
[IO.File]::WriteAllText($ptonSrc, $ptonCode, (New-Object Text.UTF8Encoding($false)))
$ptonExe = Compile $s2 $ptonSrc 'pton.exe'
$ptonTxt = ((& $ptonExe 2>&1 | Out-String) + '').Trim()
Say ($ptonTxt -eq '0 1') ("inet_pton parses an address and refuses a number out of range: '256.0.0.1' -> " + $ptonTxt)
#    And the conversation can be a protocol (`12 § 8.75`): `http-srv.krt` accepts three
#    connections in a loop, reads each request until its blank line, decides a status by
#    comparing the path bytes — `/health` 200, `/echo` 201, anything else 404 — builds the
#    response as text and sends it in one write. `http-cli.krt` takes the path as an argument,
#    sends a real request line and reads the status digits back off the wire, so the number it
#    prints is the peer's and not one this file wrote down. The sizes below are what the wire
#    arithmetic gives: a 37-byte request, and 86, 95 and 101 bytes back for bodies of 3, 7 and 10 — the status line grows from `200 OK` to `201 Created` to `404 Not Found`, and so does `Content-Length`.
$httpSrv = Compile $s2 (Join-Path $crate 'examples\http-srv.krt') 'http-srv.exe'
$httpCli = Compile $s2 (Join-Path $crate 'examples\http-cli.krt') 'http-cli.exe'
$httpOut = Join-Path $work 'http-srv.out'
$hp = Start-Process $httpSrv -RedirectStandardOutput $httpOut -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 900
$hCli = @()
foreach ($path in @('/health', '/echo', '/missing')) {
    $hCli += ((& $httpCli $path 2>&1 | Out-String) + '').Trim()
}
$hdead = (Get-Date).AddSeconds(15)
while (-not $hp.HasExited -and (Get-Date) -lt $hdead) { Start-Sleep -Milliseconds 50 }
$hkilled = -not $hp.HasExited
if ($hkilled) { $hp.Kill() }
$hSrvTxt = ''
if (Test-Path $httpOut) { $hSrvTxt = (((Get-Content $httpOut -Raw) + '') -replace "`r`n", "`n").Trim() }
$hWant = @(  # what the server must print, one connection per line
    'serve 0 0 0'
    'srv 0 200 3 37 86 0'
    'srv 1 201 7 35 95 0'
    'srv 2 404 10 38 101 0'
    'done 0'
) -join "`n"
$hWantCli = @('cli 0 0 200 86', 'cli 0 0 201 95', 'cli 0 0 404 101')
Say ((-not $hkilled) -and ($hSrvTxt -eq $hWant) -and (($hCli -join "`n") -eq ($hWantCli -join "`n"))) ("http-srv -> http-cli on loopback: three paths served in one accept loop, server '" + ($hSrvTxt -replace "`n", '; ') + "', clients '" + ($hCli -join '; ') + "'")
#    And one connection is not one request (`12 § 8.80`). `keep-srv.krt` frames a request past
#    its headers: it reads `Content-Length` body bytes before it looks at the next request, keeps a
#    cursor so two requests handed over in one write are two requests, serves until the request
#    asks for `Connection: close`, and resets its cursor when a new connection is accepted.
#    `keep-cli.krt` sends four requests on one socket — the third and fourth in a single 85-byte
#    write — and then a fifth on a fresh socket, reading every answer through the same rule. Two
#    numbers can only come from a real body read: the echo's body sums to 532, which is the five
#    bytes of `hello`, and its answer carries `Content-Length: 6`, which is `len=5` plus a newline.
$keepSrv = Compile $s2 (Join-Path $crate 'examples\keep-srv.krt') 'keep-srv.exe'
$keepCli = Compile $s2 (Join-Path $crate 'examples\keep-cli.krt') 'keep-cli.exe'
$keepOut = Join-Path $work 'keep-srv.out'
$kp = Start-Process $keepSrv -RedirectStandardOutput $keepOut -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 900
$kCli = ((((& $keepCli 2>&1 | Out-String) + '').Trim()) -replace "`r`n", "`n")
$kdead = (Get-Date).AddSeconds(15)
while (-not $kp.HasExited -and (Get-Date) -lt $kdead) { Start-Sleep -Milliseconds 50 }
$kkilled = -not $kp.HasExited
if ($kkilled) { $kp.Kill() }
$kSrvTxt = ''
if (Test-Path $keepOut) { $kSrvTxt = (((Get-Content $keepOut -Raw) + '') -replace "`r`n", "`n").Trim() }
$kWant = @(  # one accept, four requests, then a second connection with its own cursor
    'serve 0 0 0'
    'req 0 1 200 3 0 91 37'
    'req 0 2 200 6 532 94 97'
    'req 0 3 200 3 0 91 128'
    'req 0 4 404 10 0 101 182'
    'end 0 4 0'
    'req 1 1 200 3 0 86 56'
    'end 1 1 0'
    'done 0'
) -join "`n"
$kWantCli = @(
    'resp 0 1 200 3 91'
    'resp 0 2 200 6 94'
    'resp 0 3 200 3 91'
    'resp 0 4 404 10 101'
    'conn 0 4 37 60 85 182'
    'resp 1 1 200 3 86'
    'conn 1 1 56 0 0 56'
    'done 0 0 0'
) -join "`n"
Say ((-not $kkilled) -and ($kSrvTxt -eq $kWant) -and ($kCli -eq $kWantCli)) ('keep-alive: one accept carried four requests (the third and fourth in a single 85-byte write, the echo body summing to 532), a second connection started at its own cursor — server ' + ($kSrvTxt -replace "`n", '; ') + ' | client ' + ($kCli -replace "`n", '; '))
#    Defender, a scanner and a just-ended process can each hold one of the files in `$work` for a
#    moment; a gate that turns green and then throws on `Remove-Item` is a gate that fails for a
#    reason that is not a claim.
$tries = 0
while ($tries -lt 20) {
    try { Remove-Item -Recurse -Force $work -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 500; $tries += 1 }
}
if ($bad -ne 0) { Write-Host "$bad of $total check(s) failed"; exit 1 }
Write-Host "karatn: $total/$total"
