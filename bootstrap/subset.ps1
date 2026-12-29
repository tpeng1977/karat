# language: PowerShell
# Gate 13: the subset — which crates in this repository `karatc` accepts, and whether the binary
# its C becomes prints what `karat run` prints.
#
# The other gates ask whether the compiler reproduces itself. This one asks the question a user
# asks: can the compiler in `bootstrap/karatc` build the programs in `examples/`? For every crate
# it lists, gate 13 assembles the unit (dependencies first, root last), runs `karatc` over it,
# hands the C to `cc`, runs the binary, and compares its stdout with `karat run`'s, byte for byte
# after the wall-clock numbers are masked.
#
# A crate that is *not* in the table is refused by name, with the reason it is refused, so the
# boundary is a row in a script and not a sentence in a document (`12 § 8.8`, `14 § coverage`).
#
# Usage: pwsh bootstrap/subset.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$karat = Join-Path $root 'tools/karat/target/release/karat.exe'
$karatc = Join-Path $root 'bootstrap/karatc/target/c/karatc.exe'
$cc = Get-Command cc -ErrorAction SilentlyContinue

$bad = 0
function Say($ok, $msg) {
    if ($ok) { Write-Host "  ok   $msg" } else { Write-Host "  FAIL $msg"; $script:bad++ }
}

if (-not (Test-Path $karat)) { Write-Host "subset: no karat at $karat"; exit 1 }
if ($null -eq $cc) { Write-Host "subset: no cc on PATH"; exit 1 }

# The compiler under test is the one the Rust backend builds, exactly as gate 12 does, so this
# gate measures the source in `bootstrap/karatc/src/main.krt` and not a stale binary.
Write-Host "== 0. build karatc (the compiler whose subset this measures)"
$log = Join-Path ([IO.Path]::GetTempPath()) 'karat-subset-build.log'
& $karat build (Join-Path $root 'bootstrap/karatc') *> $log
Say ($LASTEXITCODE -eq 0 -and (Test-Path $karatc)) "karatc built"

$work = Join-Path ([IO.Path]::GetTempPath()) ("karat-subset-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $work | Out-Null

# Each case: the unit in dependency order (root last) and the arguments the demo needs.
# `vendor/math` is a real crate with real bodies; `vendor/core`, `vendor/net` and `vendor/ui` are
# declarations only (`09 § 10`), so a crate that calls one of them cannot be compiled to C at all
# — the window host and the OS calls live in the evaluator (`11`, `12 § 4`).
#
# `gui-demo` is here because the window host is inside the subset now (`12 § 8.24`): both engines
# write the same three frames into the same directory, so their `wrote …` lines are comparable
# and the PNGs are compared byte for byte in gate 14.
$shots = Join-Path $work 'shots'
$cases = @(
    @{ name = 'index';    files = @('examples/index/src/main.krt');                                  args = @() }
    @{ name = 'cli-demo'; files = @('examples/cli-demo/src/main.krt');                              args = @() }
    @{ name = 'gui-demo'; files = @('examples/gui-demo/src/main.krt');                              args = @('--frames','6','--shot',$shots,'--every','2'); libs = @('-lgdi32','-luser32') }
    @{ name = 'physics';  files = @('vendor/math/src/lib.krt','vendor/cli/src/lib.krt','examples/physics/src/main.krt'); args = @() }
    # v1.22 adds the crate whose whole claim is a number on a console: `write_byte`, `println!`
    # over an integer, a boolean and `i64::MIN` are all inside this compiler's subset, so the C it
    # writes is built by `cc` and must print the crate's 74 bytes (`12 § 8.101`).
    @{ name = 'no-os-num'; files = @('examples/no-os-num/src/main.krt');                          args = @() }
    @{ name = 'http-demo'; files = @('vendor/cli/src/lib.krt','examples/http-demo/src/main.krt');   args = @() }
    @{ name = 'raytracer'; files = @('vendor/math/src/lib.krt','examples/raytracer/src/main.krt');   args = @('240','135','3','ppm'); sep = $true; libs = @('-lgdi32','-luser32') }
    # `gui-app` is the one crate here whose source is written with a *sized* literal —
    # `0xff5f57u32` — and neither `karatc` nor the evaluator could read the first one until v0.70:
    # the suffix was copied into the digits (`0xff5f5732`) in C and the module loader was handed
    # the name `u32` in `karat run` (`12 § 8.51`). Its frames are compared byte for byte in gate 14.
    @{ name = 'gui-app';  files = @('examples/gui-app/src/main.krt');                                args = @('--frames','4','--shot',$shots,'--every','2'); libs = @('-lgdi32','-luser32') }
    # `compute` and `accel` are the accelerator pair. `par_run` and `cores()` are lowered; `gpu_run`
    # hands the runtime an empty program, so the runtime's own fallback runs the chunks on every
    # core — the same answer, and the device line is the one thing the two engines cannot share,
    # because the evaluator has no device and says so (`12 § 8.47`, `12 § 9`).
    @{ name = 'compute';  files = @('vendor/math/src/lib.krt','examples/compute/src/main.krt');     args = @() }
    @{ name = 'accel';    files = @('vendor/math/src/lib.krt','examples/accel/src/main.krt');       args = @(); mask = '(?m)^device\s+.*$' }
    # `parallel` is the crate the evaluator's `par_run` was missing. `karatc` accepts it because
    # `par_run` and `cores()` are lowered there since v0.47; what is new in v1.04 is that `karat run`
    # spreads the chunks too, so the two `… in … ms` lines are a measurement in three engines
    # (`12 § 9`).
    @{ name = 'parallel'; files = @('examples/parallel/src/main.krt');                              args = @() }
)

# Crates the `c` backend accepts but the compiler in `bootstrap/karatc` does not — yet. The gate
# still measures them, on the engine that does accept them: `karat build` must produce a binary
# whose stdout is `karat run`'s, line for line. A crate on this list is a promise with a date on
# it, and its reason says what `karatc` would have to learn (`12 § 8.8`).
#
# `args` is what the demo needs to run; `mask` is a pattern for the lines the two engines are
# allowed to disagree about, and every such entry names why it is allowed.
# Crates the `c` backend accepts but the compiler in `bootstrap/karatc` does not — yet. The gate
# still measures them, on the engine that does accept them: `karat build` must produce a binary
# whose stdout is `karat run`'s, line for line. A crate on this list is a promise with a date on
# it, and its reason says what `karatc` would have to learn (`12 § 8.8`).
#
# `args` is what the demo needs to run; `mask` is a pattern for the lines the two engines are
# allowed to disagree about, and every such entry names why it is allowed.
#
# **Empty from v0.66 to v1.01.** `compute` and `accel` were the last two rows, both waiting on
# `par_run`/`gpu_run` (`12 § 8.47`); every crate the `c` backend builds, `karatc` now builds too.
#
# v1.02 puts one row back, and it is a socket crate: the eight `tcp_*` builtins are preludes in
# the Rust backend's two engines and absent from `karatc`, whose own emitter has `__ws` instead
# (`12 § 8.73`, `§ 8.81`). What the row measures is the part that matters and that nothing else
# measures: the binary `karat build` writes must print what `karat run` prints, through real
# sockets, on the same box.
# v1.03 adds a second: `http-serve` puts the router from `http-demo` behind a real listener, and
# the row is what makes that a measurement rather than a demo — four requests and their statuses
# have to come out of the binary as they came out of the evaluator.
$built = @(
    @{ name = 'net-talk'; args = @() }
    @{ name = 'http-serve'; args = @() }
    # v1.05 adds a third: `threads` starts four of the language's own threads, joins them in
    # reverse, and computes the same four numbers on its own thread. The row is what makes
    # `thread_start`/`thread_join` a measurement in the `c` backend rather than a claim — the
    # binary's `handles` and `agree` lines have to be the evaluator's, byte for byte.
    @{ name = 'threads'; args = @() }
    # v1.07 adds a fourth: `channels` moves numbers between threads both ways — a queue one
    # thread fills and another drains — and the row is what makes `chan_new`/`chan_send`/
    # `chan_recv` a measurement in the `c` backend. The binary's `agree` lines have to be the
    # evaluator's, byte for byte, in both directions.
    @{ name = 'channels'; args = @() }
    # v1.08 adds the fifth: `tls` writes one slot from three threads and reads each copy back, so
    # `tls_new`/`tls_set`/`tls_get` are measured in the `c` backend — the binary's `agree` line has
    # to be the evaluator's, which is the only way to say the storage really is per thread.
    @{ name = 'tls'; args = @() }
    # v1.09 adds the sixth: `shared-heap` pushes 1,000 numbers into one block from two threads and
    # reads the length and the sum back through the handle, so `heap_new`/`heap_push`/`heap_len`/
    # `heap_at` are measured in the `c` backend — the block only counts both if the lock is real.
    @{ name = 'shared-heap'; args = @() }
    # v1.10 adds the seventh: `sched` hands 201 jobs to a scheduler of four workers and reads the
    # results back through a shared heap, so `sched_new`/`sched_submit`/`sched_wait`/`sched_stop`
    # are measured in the `c` backend — the counts only line up if the queue and the joins are real.
    @{ name = 'sched'; args = @() }
    # v1.16 adds the eighth: `no-os-print` is the crate that proves a bare image can print, and it is
    # in this table rather than the refused one because a hosted `c` `main` returns nothing — the same
    # source prints the same 43 bytes on stdout and the same 28 on stderr through the evaluator, this
    # binary and `karatn --bare` (`12 § 8.93`).
    @{ name = 'no-os-print'; args = @() }
    # v1.30 adds the ninth: `vec` grows, shrinks and empties one vector, and the row is what makes
    # `pop` and `clear` a measurement in the `c` backend rather than a claim — every line, including
    # the ones that read a length and pop in the same `println!`, has to be the evaluator's byte for
    # byte (`12 § 8.110`, `12 § 8.111`). It is in the refused table as well, because `karatc` does
    # not lower the two methods.
    @{ name = 'vec'; args = @() }
)



# Crates this compiler refuses. The gate does not put words in the tool's mouth: it requires a
# nonzero exit and a diagnostic, and it prints the tool's own first line — which is the only
# honest statement of where the front end stops.
$refused = @(
    @{ name = 'hello-os' }
    @{ name = 'net-service' }
    @{ name = 'gpu-kernel' }
    @{ name = 'net-talk' }
    @{ name = 'http-serve' }
    @{ name = 'threads' }
    @{ name = 'channels' }
    @{ name = 'tls' }
    @{ name = 'shared-heap' }
    @{ name = 'sched' }
    # v1.14 adds one: `no-os-heap` writes its answers with `__store8`, which `karatc` does not
    # declare (`12 § 8.13`) — the crate is a freestanding one and has a gate of its own (`no-os.ps1`).
    @{ name = 'no-os-heap' }
    # v1.15 adds the third of its kind for the same reason, and for one of its own: `no-os-entry`
    # exists to be built twice with two entry points, which is a thing only the image writer does
    # (`12 § 8.92`).
    @{ name = 'no-os-entry' }
    # v1.18 adds the two crates whose names are machine instructions: `no-os-clock` and
    # `no-os-halt` call `rdtsc`, `hlt`, `cli`, `sti`, `outb` and `inb`, and this compiler declares
    # no function of those names — the sentence is its own, exit 65, no C worth building (`12 § 8.95`).
    @{ name = 'no-os-clock' }
    @{ name = 'no-os-halt' }
    # v1.19 adds the crate with the two names the arena answers: `free` and `arena_used` are bare-image
    # builtins, so `karatc` refuses them the way it refuses `__store8` (`12 § 8.96`).
    @{ name = 'no-os-free' }
    # v1.20 adds the crate with the two names a release answers: `arena_mark` and
    # `arena_release` are bare-image builtins too, refused the way `free` is (`12 § 8.99`).
    @{ name = 'no-os-mark' }
    # v1.21 adds the crate whose arena steps are a loop over a task table: `arena_mark` and
    # `arena_release` are the same builtins, so the refusal is the same one (`12 § 8.100`).
    @{ name = 'no-os-tasks' }
    # v1.23 adds the crate whose two names switch stacks: `__ctx_new` and `__ctx_switch` are
    # bare-image builtins, so this compiler refuses them the way it refuses `__store8` — its first
    # line is ``karatc: a call to `__ctx_switch`: this unit declares no function of that name
    # (12 § 8.13)``, exit 65, no C written (`12 § 8.103`).
    @{ name = 'no-os-ctx' }
    # v1.24 adds the crate whose contexts finish: `__ctx_exit` is the third bare-image builtin of the
    # second stack, and this compiler declares no function of that name either — the first line of
    # its refusal is ``karatc: a call to `__ctx_exit`: this unit declares no function of that name
    # (12 § 8.13)``, exit 65, no C written (`12 § 8.104`).
    @{ name = 'no-os-super' }
    # v1.25 adds the crate that schedules: the run queue is 'no-os-slice', and its refusal is the
    # widest one yet — a type error on the `let` that would have held a handle (`cannot type this
    # 'let'` at line 73) and then each of `rdtsc`, `__ctx_switch` and `__ctx_exit` named as a
    # function this unit does not declare (12 § 8.13), fourteen errors, exit 65, no C (`12 § 8.105`).
    @{ name = 'no-os-slice' }
    # v1.26 adds the crate that builds an interrupt table: `no-os-idt` calls `sidt` at ring 3 and
    # this compiler declares no function of that name — ``karatc: a call to `sidt`: this unit
    # declares no function of that name (12 § 8.13)``, one error, exit 65, no C written (§ 8.106).
    @{ name = 'no-os-idt' }
    # v1.27 adds the crate that writes a gate into that table, and it refuses four names at once:
    # 'no-os-gate' asks for '__bptr', '__store8', '__load8' and '__caddr', and this compiler
    # declares none of them. Its first sentence is not one of those — it is a type error on the
    # `let` that would hold the address — so that is the line this gate quotes, followed by all four names, exit 65.
    @{ name = 'no-os-gate' }
    # v1.28 adds the crate that pops its own frame: 'no-os-iret' asks for iretq beside hlt,
    # __bptr, __store8 and __caddr, and this compiler declares none of them — its first
    # sentence names hlt, the second names iretq, then a type error on a let at line 78 —
    # five names in all, exit 65, no C written (12 § 8.108).
    @{ name = 'no-os-iret' }
    # v1.29 adds the crate that builds a GDT and a TSS descriptor: 'no-os-gdt' asks for `__bptr`,
    # `__store8`, `__load8` and `lgdt`, and this compiler declares none of them. Its first
    # sentence is a type error on the `let` that would hold the address — the same shape
    # 'no-os-gate' showed — and its last names `lgdt` after eighty-five other lines, exit 65,
    # 8,080 B of half-built C on stdout (12 § 8.109).
    @{ name = 'no-os-gdt' }
    # v1.30 adds the crate about a vector that shrinks: `pop` and `clear` are methods this compiler
    # does not lower, so its refusal is a *method* one and not a name it does not declare —
    # ``karatc: examples/vec/src/main.krt: line 34: a method karatc does not lower (at `}')``,
    # twelve errors, exit 65, 3,496 B of half-built C on stdout (12 § 8.110).
    @{ name = 'vec' }
)


$passed = 0
foreach ($case in $cases) {
    $name = $case.name
    $unit = @($case.files | ForEach-Object { Join-Path $root $_ })
    $c = Join-Path $work "$name.c"
    $exe = Join-Path $work "$name.exe"

    Write-Host "== $name"
    $p = Start-Process -FilePath $karatc -ArgumentList $unit -RedirectStandardOutput $c `
        -RedirectStandardError "$c.err" -NoNewWindow -PassThru
    $p.WaitForExit()
    $err = (Get-Content "$c.err" -ErrorAction SilentlyContinue | Select-Object -First 3) -join '; '
    Say ($p.ExitCode -eq 0) "karatc emitted $(if (Test-Path $c) { (Get-Item $c).Length } else { 0 }) bytes of C$(if ($err) { " — $err" })"
    if ($p.ExitCode -ne 0) { continue }

    $ccArgs = @('-std=c11', '-O2', '-I', (Join-Path $root 'bootstrap/karatc'), $c, '-o', $exe)
    if ($case.libs) { $ccArgs += $case.libs }
    & $cc @ccArgs 2> "$c.ccerr" | Out-Null
    $ccErr = (Get-Content "$c.ccerr" -ErrorAction SilentlyContinue | Select-Object -First 2) -join '; '
    Say ($LASTEXITCODE -eq 0 -and (Test-Path $exe)) "cc built the binary$(if ($ccErr) { " — $ccErr" })"
    if ($LASTEXITCODE -ne 0) { continue }

    $mineOut = Join-Path $work "$name.mine.txt"
    $ranOut = Join-Path $work "$name.run.txt"
    $p = Start-Process -FilePath $exe -ArgumentList $case.args -RedirectStandardOutput $mineOut `
        -RedirectStandardError (Join-Path $work "$name.mine.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeMine = $p.ExitCode
    # `sep` puts `--` between the crate and its arguments: without it the trailing words are the
    # evaluator's own options and the program runs on its defaults — which is exactly the kind of
    # difference this gate exists to catch (`raytracer` renders 168x96 instead of 240x135).
    $runArgs = @('run', (Join-Path $root "examples/$name"))
    if ($case.sep) { $runArgs += '--' }
    $p = Start-Process -FilePath $karat -ArgumentList ($runArgs + $case.args) `
        -RedirectStandardOutput $ranOut -RedirectStandardError (Join-Path $work "$name.run.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeRun = $p.ExitCode

    # The three numbers in `cli-demo` that are wall-clock cannot be equal in two engines, and the
    # baseline in this repository says so for the `c` backend too. Everything else must be equal,
    # including the width of every column, or the difference is a bug and not a timing.
    $mine = [regex]::Replace([IO.File]::ReadAllText($mineOut), '\d+ ms', '<ms>')
    $ran = [regex]::Replace([IO.File]::ReadAllText($ranOut), '\d+ ms', '<ms>')
    # One line per masked row, and the reason is on the row: the device name is a property of the
    # machine, and the evaluator has no device — it says `none (interpreter)` (`12 § 8.8`).
    if ($case.mask) {
        $mine = [regex]::Replace($mine, $case.mask, '<masked>')
        $ran = [regex]::Replace($ran, $case.mask, '<masked>')
    }
    Say ($codeMine -eq $codeRun) "same exit status ($codeMine)"
    Say ($mine -ceq $ran) "same stdout, $(($ran -split "`n").Count) lines"
    if ($mine -cne $ran) {
        $a = $mine -split "`r?`n"; $b = $ran -split "`r?`n"
        $shown = 0
        for ($i = 0; $i -lt [Math]::Max($a.Count, $b.Count) -and $shown -lt 3; $i++) {
            if ($a[$i] -cne $b[$i]) {
                Write-Host "       line $($i + 1)"
                Write-Host "         karatc: $($a[$i])"
                Write-Host "         run   : $($b[$i])"
                $shown++
            }
        }
    }
    if ($mine -ceq $ran -and $codeMine -eq $codeRun) { $passed++ }
}

# The evaluator's `par_run` is the machine's cores now, and a claim like that is a measurement or it
# is nothing (`12 § 9`). `examples/parallel` prints its own two numbers; what is read here is the
# *evaluator's* pair, because that is the engine v1.04 changed. A compiled image's ratio is
# `bootstrap/karatn.ps1`'s business (`12 § 8.79`), and at 1,000,000 iterations the `c` binary spends more time making
# twelve threads than walking the range — its pair is 1 ms against 2 ms and is deliberately not
# asserted, which is why the crate prints the numbers instead of deciding a verdict.
$parText = [IO.File]::ReadAllText((Join-Path $work 'parallel.run.txt'))
$parSeqV = [regex]::Match($parText, '(?m)^\s+seq (\d+)').Groups[1].Value
$parParV = [regex]::Match($parText, '(?m)^\s+par (\d+)').Groups[1].Value
$msSeq = [int][regex]::Match($parText, 'seq \d+ in (\d+) ms').Groups[1].Value
$msPar = [int][regex]::Match($parText, 'par \d+ in (\d+) ms').Groups[1].Value
$coresUsed = [regex]::Match($parText, '(?m)^\s+cores (\d+)').Groups[1].Value
$ratio = [math]::Round($msSeq / [math]::Max($msPar, 1), 1)
Say ($parSeqV -eq $parParV -and $msSeq -gt 50 -and $msPar * 2 -lt $msSeq) `
    ("the evaluator ran par_run on $coresUsed core(s): $msPar ms against $msSeq ms on one core (${ratio}x), sum $parParV (v1.04)")

Write-Host ""
Write-Host "== the crates the `c` backend builds and karatc does not, yet"
$builtOk = 0
foreach ($b in $built) {    $name = $b.name
    $crate = Join-Path $root "examples/$name"
    $log = Join-Path $work "$name.build.log"
    & $karat build $crate *> $log
    $ok = $LASTEXITCODE -eq 0
    Say $ok "karat build $name$(if (-not $ok) { ' — ' + (((Get-Content $log) | Select-String 'error' | Select-Object -First 1)) })"
    if (-not $ok) { continue }

    $exe = Join-Path $crate "target/c/$name.exe"
    $mineOut = Join-Path $work "$name.cbuild.txt"
    $ranOut = Join-Path $work "$name.run2.txt"
    $p = Start-Process -FilePath $exe -ArgumentList $b.args -RedirectStandardOutput $mineOut `
        -RedirectStandardError (Join-Path $work "$name.cbuild.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeMine = $p.ExitCode
    $p = Start-Process -FilePath $karat -ArgumentList (@('run', $crate, '--') + $b.args) `
        -RedirectStandardOutput $ranOut -RedirectStandardError (Join-Path $work "$name.run2.err") -NoNewWindow -PassThru
    $p.WaitForExit()
    $codeRun = $p.ExitCode

    $mine = [regex]::Replace([IO.File]::ReadAllText($mineOut), '\d+(\.\d+)? ms', '<ms>')
    $ran = [regex]::Replace([IO.File]::ReadAllText($ranOut), '\d+(\.\d+)? ms', '<ms>')
    if ($b.mask) {
        # One line the engines cannot share, and the reason is on the `$built` row: the device
        # name is a property of the machine, and the interpreter has no device (`12 § 8.8`).
        $mine = [regex]::Replace($mine, $b.mask, '<device>')
        $ran = [regex]::Replace($ran, $b.mask, '<device>')
    }
    Say ($codeMine -eq $codeRun) "${name}: same exit status ($codeMine)"
    Say ($mine -ceq $ran) "${name}: same stdout, $(($ran -split "`n").Count) lines"
    if ($mine -cne $ran) {
        $a = $mine -split "`r?`n"; $b2 = $ran -split "`r?`n"
        $shown = 0
        for ($i = 0; $i -lt [Math]::Max($a.Count, $b2.Count) -and $shown -lt 3; $i++) {
            if ($a[$i] -cne $b2[$i]) {
                Write-Host "       line $($i + 1)"
                Write-Host "         c    : $($a[$i])"
                Write-Host "         run  : $($b2[$i])"
                $shown++
            }
        }
    }
    if ($mine -ceq $ran -and $codeMine -eq $codeRun) { $builtOk++ }
}

Write-Host ""
Write-Host "== the crates this compiler refuses, and why (the tool's own sentence)"
foreach ($r in $refused) {
    $f = Join-Path $root "examples/$($r.name)/src/main.krt"
    if (-not (Test-Path $f)) { continue }
    $p = Start-Process -FilePath $karatc -ArgumentList @($f) -RedirectStandardOutput (Join-Path $work 'x.c') `
        -RedirectStandardError (Join-Path $work 'x.err') -NoNewWindow -PassThru
    $p.WaitForExit()
    $said = (Get-Content (Join-Path $work 'x.err') -ErrorAction SilentlyContinue | Select-Object -First 1)
    Say ($p.ExitCode -ne 0 -and "$said".Length -gt 0) "$($r.name) is refused — $said"
}

Write-Host ""
if ($bad -eq 0) {
    # The `$built` table is empty as of v0.66, and a summary that says `0/0` reads like a check that
    # did not run: the clause is printed only while the table has a row in it (`12 § 8.47`).
    $tail = if (($built).Count -gt 0) { "$builtOk/$(($built).Count) built by the c backend and identical to karat run, and " } else { '' }
    Write-Host "subset: $passed/$(($cases).Count) crates compiled by karatc and identical to karat run, $tail$(($refused).Count) refused by name"
    exit 0
}
Write-Host "subset: $bad failure(s)"
exit 1
