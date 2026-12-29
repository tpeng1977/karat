# AGENTS.md — Karat

You are working on **Karat**: a systems language and toolchain that fuses Rust's ownership
model, Rattle's machine-checked contracts, and C++'s reach (OS, GUI, GPU, every target), aimed at
the workload that decides whether any of it matters — **AI compute on the CPU, GPU, NPU and TPU of
one machine, from one source, with no framework between the program and the silicon**
(`docs/00-task.md § AI compute`).
The full design is in `docs/`. This file is the operating contract: how to build, what
you may change, and what "done" means.

Read `docs/00-task.md` before your first change. Read `docs/01-language.md` and
`docs/02-verification.md` before you touch anything under `tools/`.

## Environment you are given (the development box, not the product)

| | |
|---|---|
| Disk | 128 GB (build cache, targets, model snapshots) |
| RAM | 8 GB — assume you cannot link more than one large target at once |
| CPU | 4 threads — `-j4` everywhere, one concurrent `cargo` or `bazel` per worktree |
| Host today | x86-64. ARM, freestanding and GPU targets are cross-only until a runner exists |

These numbers are a **quota on this machine**, and they govern what CI must be able to do
here. They are not properties of Karat. In production the toolchain is entitled to every core,
every byte of RAM and every disk the user has; `docs/00-task.md § Budget` is where that
distinction is written down, and a document that states a dev-box number as a product limit
is a bug in the document.

Budget rules here: 4 threads is a hard ceiling *on this box*. Never start a second build in
the same target dir. If a job needs more than 6 GB, stop and open a task instead of swapping.

Never encode this quota into behaviour: no constant `4`, no `-j` default of 4, no artifact
size limit, no "we only support N crates". The default is what the host reports; CI passes
`-j4` explicitly. If you catch yourself writing a cap that a user cannot override, you are
writing the quota into the product.

## Repository map

```
AGENTS.md              this file
README.md              what Karat is, in one page, and what v0.2 does not do
CHANGELOG.md           what changed between deliveries of this repository
CONTRIBUTING.md        the human version of this file: gates, what gets a change rejected
docs/00-task.md        the defined task: mission, non-goals, acceptance, milestones
docs/01-language.md    surface language, ownership, contracts, effects, unsafe, targets
docs/02-verification.md trust architecture, obligation classes, solver, trust report, backends
docs/03-targets.md     platform models, OS/self-hosted, network, GUI, GPU, ABI, C++ interop
docs/04-tooling.md     the `karat` CLI, manifest, lockfile, registry, reproducibility
docs/05-evidence.md    a captured transcript of the tool against this repository
docs/06-glossary.md    every term, defined once
docs/07-review-log.md  review passes over these documents: 21 x 20 comments, plus 22 (runtime), 23 (backend), 24 (self-hosting), 25 (prove-not-check), 26 (the proof audit), 27 (the hardware), 28 (index bounds), 29 (compiler-vs-interpreter), 30 (the item grammar), 31 (the statement grammar), 32 (stage 3 and the fixpoint), 33 (the licence), 34-47 (one per delivery)
docs/08-diagnostics.md diagnostic anatomy, the --json contract, code registry and retirement
docs/09-stdlib.md      the five library crates, their trust levels, and what is not in them
docs/10-development.md fmt / test / doc / lsp / audit, editions, and the self-hosting plan
docs/11-runtime.md     `karat run`: the executable subset, its deviations, the window host
docs/12-backend.md     `karat build`: the `c` backend, what it lowers, refuses, and measures
examples/              one runnable-shaped crate per domain; all must pass `karat check`
examples/cli-demo/     the evaluator on the command line: primes, fib, a 5M loop, formatting
examples/gui-demo/     a real Win32 window from a display list; renders to PNG with --shot
examples/accel/        one sum from one core, from every core, and from the GPU (`12 § 9`)
examples/index/        one array read and written three ways: proved, kept-with-assume, out of bounds (`12 § 8.7`)
examples/compute/      a fixed-point Mandelbrot over one core, every core and the device; runs *and* builds
examples/raytracer/    spheres, a plane, shadows and mirror bounces — P3 on stdout or the same pixels in a window
examples/physics/      the figure-eight three-body orbit under RK4: energy drift and closure, measured
examples/http-demo/    HTTP/1.1 parse + route + serialise over a corpus; no socket, on purpose — every engine compiles it
examples/http-serve/   the same router behind a real listener: four requests over 127.0.0.1 and ::1, both engines identical
examples/parallel/     the crate that reads its own two numbers: par_run over cores() chunks, seq vs par, one sum
examples/threads/      four handles of the language's own threads joined in reverse: thread_start/thread_join, seq == par
vendor/                the vendored slice the examples import — two libraries, three declarations
vendor/math/           Vec3, Ray, Rng, clamp/lerp/gamma: real code, lowered by both engines
vendor/cli/            arguments, padded rows, rules, scientific notation: real code, `run` only (`[str]`)
vendor/core/ net/ ui/  item names the OS, service and window crates check against; no bodies (`09 § 10`)
bootstrap/             compiler stages written in Karat and compiled by `karat build`
bootstrap/lexer/       the front end written in Karat: two stages, one crate, one exe
  src/main.krt         stage 0: a lexer whose census is diffed against `karat tokens` (385 lines)
  src/shape.krt        stage 1: the item grammar, whose census is diffed against `karat shape` (493 lines)
  src/census.krt       stage 2: the statement grammar, diffed against `karat census` (755 lines)
bootstrap/karatc/      stage 3: a Karat compiler that emits C, written in Karat
  src/main.krt         lexer + three passes + Pratt expressions + a type pass + the C emitter (4,565 lines);
                       since v0.43 it lowers the five `ui` types, their methods and the one `on_draw`
                       closure, so a crate that draws compiles here too (`12 § 8.24`)
  krt_runtime.h        printed by `karat build --emit-runtime`; the gate fails if it drifts (2,398 lines, 92,011 B)
  tests/               four programs whose output is checked in beside them as `.expected`
bootstrap/karatn/      the fifth stage, and the only one with no C in it: a compiler for the
                       executable subset, written in that subset, emitting x86-64 and PE32+
  src/main.krt         lexer + parser + encoder + linker for the subset; compiles the file its
                       argument names (or stdin when there is none) and writes the image to the
                       path a second argument names, or to stdout when there is none, so both
                       `karatn src.krt out.exe` and `karatn src.krt > out.exe` (16,656 lines)
  examples/            fifty-five fixture sources, each compiled by stages 0, 1
                       and 2 (12 § 8.11; the three newest are `literal-receiver`, 12 § 8.66; `impl-number`, 12 § 8.65; `assoc-const`, 12 § 8.64;
                       and `ui-types`, 12 § 8.63)
bootstrap/selfhost.ps1 the seventh gate: karatc -> stage1.c -> cc -> stage2 -> stage2.c, and
                       stage1.c must equal stage2.c byte for byte (the fixpoint)
bootstrap/karatn.ps1   the ninth gate: stage0 == stage1 == stage2 for six fixtures, the argument
                       form writing the same image as the pipe, the compiler writing its own image
                       to a path it opens (and the compiler built from that image writing it again),
                       every image a PE32+ that runs and prints what was written down, bad source
                       refused twice
bootstrap/diff.ps1     the token diff, as a gate: builds the crate, compares 105 files / 192,077 tokens, 0 mismatches
bootstrap/shape.ps1    the item diff, as a gate: same crate, compares 105 files / 1,344 items, 0 mismatches
bootstrap/census.ps1   the statement diff: 875 functions / 18,370 statements over 105 files, 0 mismatches
bootstrap/subset.ps1   what the Karat-written compilers accept, and what they refuse in their own
                       words: karatc on its own source and ten example crates (11/11 identical to
                       `karat run`), eight more through the `c` backend (8/8), and twenty-three refused with
                       the compiler's first line quoted verbatim
bootstrap/gui.ps1      the fourteenth gate: a compiled binary that draws — gui-demo's PNGs and
                       raytracer's PPM byte-identical between `karat build` and `karat run`
tests/                 negative-path fixtures: crates that must fail, with expected codes and lines
tests/native.ps1       the eighth gate: for every crate under tests/native, interpreter == machine
                       code == reviewed expectation, on stdout, stderr and exit status
tools/karat/           the CLI itself (Rust, std only, no dependencies)
  src/lex.rs           tokens: operators, literals, escapes, nested comments (262 lines)
  src/parse.rs         AST + recursive descent + Pratt precedence; skips non-executable items
  src/interp.rs        tree-walking evaluator, builtins, methods, the `ui` bridge, the crate's own threads (1,932 lines)
  src/ui.rs            display list `Cmd`, Win32/GDI host, offscreen renderer (675 lines)
  src/png.rs           PNG writer: CRC-32 + Adler-32 + stored deflate, no crate (92 lines)
  src/native.rs        the direct backend: AST -> x86-64 -> PE32+, with a runtime made of
                       instructions; no C, no cc, no assembler, no imports but three kernel32
                       calls (docs/12 § 8.9)
  src/cgen.rs          the `c` backend: AST -> readable C, with the C runtime inline; and the
                       interval + trip-count analysis that emits a plain operator when it can
                       prove the result fits in `i64`, and a plain load when it can prove
                       `0 <= i < len`, keeping the check only when it cannot (6,478 lines)
tests/proofs.ps1       the fourth gate: rebuilds the emitted C with `-ftrapv`, fuzzes interpreter
                       against binary, asserts named arithmetic shapes, and asserts on the
                       *emitted C* that a proved index became a plain load — because a deleted
                       check is only safe if something other than the analysis says so
```

## Commands

```sh
# the only supported build today
cd tools/karat && cargo build --release -j4

# verify the repository's own claims (this is the gate; run it before every handoff)
cargo run --release -j4 -- check ../../examples ../../vendor --deny-warnings

# verify that the diagnostics still fire on programs that are wrong
pwsh ../../tests/run.ps1

# inspect what a crate claims about itself
cargo run --release -- trust ../../examples/gpu-kernel
cargo run --release -- prove ../../examples/gpu-kernel
cargo run --release -- check ../../examples --json | Select-String total

# scaffold
cargo run --release -- new ../../examples/scratch --kind service

# evaluate: the executable core (docs/11)
cargo run --release -- run ../../examples/cli-demo --time
cargo run --release -- run ../../examples/gui-demo --frames 120 --shot ../../shots --every 60

# compile: the `c` backend (docs/12), needs a system cc/gcc/clang on PATH
cargo run --release -- build ../../examples/cli-demo          # -> target/c/cli-demo.exe
cargo run --release -- build ../../examples/cli-demo --emit c  # the C, and nothing else
cargo run --release -- build ../../examples/cli-demo --run

# the census `karat build` is diffed against, and the Karat-written lexer itself
cargo run --release -- tokens ../../examples/cli-demo/src/main.krt
cargo run --release -- build ../../bootstrap/lexer            # -> bootstrap/lexer/target/c/lexer.exe
pwsh ../../bootstrap/diff.ps1          # both front ends agree on every token of every .krt file
cargo run --release -- shape ../../bootstrap/lexer/src/main.krt   # the item census (12 § 7.1)
pwsh ../../bootstrap/shape.ps1         # both front ends agree on every item, in source order
cargo run --release -- census ../../bootstrap/lexer/src/main.krt  # statement census (12 § 7.2)
pwsh ../../bootstrap/census.ps1        # both front ends agree on every statement, class by class

# Karat compiles Karat (docs/12 § 7.3): the fixpoint, and the programs it must still get right
cargo run --release -- build ../../bootstrap/karatc   # -> bootstrap/karatc/target/c/karatc.exe
pwsh ../../bootstrap/selfhost.ps1      # stage1.c == stage2.c byte for byte, 4/4 .expected
pwsh ../../bootstrap/selfhost.ps1 -Keep
cargo run --release -- build --emit-runtime ../../bootstrap/karatc/krt_runtime.h

# the direct backend (docs/12 § 8.9): bytes, no C — and the three-way gate
cargo run --release -- native ../../tests/native/n10-primes --run
pwsh ../../tests/native.ps1            # interpreter == machine code == expectation, 26 fixtures

# audit the range proofs (docs/12 § 8): -ftrapv rebuilds, differential fuzz, named shapes
pwsh ../../tests/proofs.ps1 -Fuzz 60
$env:KARAT_RG_TRACE=1; cargo run --release -- build ../../examples/cli-demo --emit c

# every core, and the device when there is one (docs/12 § 9)
cargo run --release -- build ../../examples/accel --run -- 200000000 4096
$env:KARAT_OCL_LOG=1; cargo run --release -- build ../../examples/accel --run -- 4000000
cargo run --release -- build ../../examples/accel --native --run -- 200000000

# the second obligation: which bounds checks survived, and why (docs/12 § 8.7)
cargo run --release -- build ../../examples/index                     # index: 5 proved, 1 kept, 1 assumed
cargo run --release -- build ../../examples/index --run               # same three sums as `karat run`
cargo run --release -- build ../../examples/index --run -- --trap     # exit 70, E-0700 on stderr
```

```pwsh
# a real window, no --frames: close it to exit
.\target\release\karat.exe run ..\..\examples\gui-demo
```

All fifteen gates must be green. `karat check` must exit 0 on every crate under `examples/` and
`vendor/` and `bootstrap/`; `tests/run.ps1` must report every fixture failing exactly as specified;
`tests/agree.ps1` must report 0 failures, because it is the only check that runs the *two builds of
the same compiler* over inputs that are not that compiler's own source — same exit status, same
stdout bytes, same stderr text, including on the crates both refuse — and its last three checks are
the ladder: the C it writes for `bootstrap/karatn`, compiled once by `cc`, must be a `karatn` that
writes the native image byte for byte, and a crate carrying a recorded known defect (R60-01) is reported as known - not as a pass and not as a failure - so the only way it leaves that table is by passing;
`bootstrap/diff.ps1` must report 0 mismatches, because it is the only check that the Karat
front end and the Rust front end agree on what a token is; `bootstrap/shape.ps1` and
`bootstrap/census.ps1` must report 0 mismatches for the same reason one level up — items, then
the statements inside every function; `bootstrap/selfhost.ps1` must report the fixpoint, because
it is the only check that the compiler written in Karat is a compiler — one that reproduces itself
byte for byte and whose test programs print what was written down before it ran; and
`tests/proofs.ps1` must report 0
failures, because it is the only check that the overflow checks `docs/12 § 8` *deleted* were not
doing work — it recompiles the emitted C with `gcc -ftrapv`, an opinion independent of ours, and
compares the interpreter with the binary on 60 generated programs, six accelerator shapes, four index reads and three index writes. And `tests/native.ps1` must report every fixture agreeing three
ways — interpreter, machine code, written-down expectation — because it is the only check that the
*direct* backend (`docs/12 § 8.9`, the one with no `cc` behind it) is compiling the same language
as the engine a reader can step through. And `bootstrap/karatn.ps1` must report `191/191` — the
compiler written in Karat compiles itself, stage 1 equals stage 2 byte for byte, the same source
named as an argument produces the same image as the same source on the pipe, the compiler *writes
that image to a path it opens itself* and the compiler built from that image writes the same one
again (no shell anywhere in the chain), six fixtures are
identical from three stages and print what was written down, one fixture reads a 14-byte file it
was given by name and prints two arguments, bad source is refused at both
stages, the same compiler built by the *other* backend (`karat build`, C + `cc`) writes the
same image, an index off the end prints the interpreter's `E-0700` sentence and exits 70 in all
three engines — for a store, for a `set_byte` and for a read — and answers 0 for a `byte_at` outside its buffer, the one read the language makes total — and — the last five checks — that same compiler
compiles `bootstrap/karatc` and the C
it writes is byte-identical to the C the C-built `karatc` writes, on a fixture and on its own
source, with `cc` reproducing that C through the build — because it is the only check that Karat
reaches machine code *without* a C compiler,
that the fixpoint is a property of the language and not of one backend (a text-mode `stdout` wrote
every `0x0A` byte as `0x0D 0x0A` and nothing else noticed), and that the language it accepts is the
language it is written in (`docs/12 § 8.11`). And `bootstrap/ladder.ps1` must report 7/7, because it is the only gate that never goes through the Rust
backend except at rung 0: `karat build karatc`, then `karatc` writes the C for `karatn`, then one
`cc -O2`, and after that line nothing but Karat compilers — a `karatn` that writes its own image, a
compiler that writes the same image, the compiler as machine code, and R60-01 recorded as a known
defect with its measured shape — and, before the `cc`, the one rung that is Rust's *direct* backend
instead of Rust's C backend: `karat native bootstrap/karatc` must build the same compiler as
machine code with no C anywhere, and that compiler must write the same C for `karatn` as the
C-route one does (`docs/12 § 8.24`). That rung is how a false `ui` refusal and a missing `+` on
`str` were found in the same delivery.

`bootstrap/subset.ps1` must report every crate it lists compiled by `karatc`, linked by `cc`, run, and
printing what `karat run` prints once the wall-clock numbers are masked, and every crate it does
*not* list still refused by name with the reason beside it — because the boundary of the subset is a
row in a script, and a row can be moved on purpose and not by accident. `tests/bench.ps1` must report every kernel
agreeing and every ratio inside its recorded value — it builds four crates two ways, compares the
two engines' answers, takes the minimum of five runs and reads `bench/baseline.txt`, because it is
the only check that the *speed* of the direct backend is a number in this repository rather than a
claim in a document, and the only one that would notice an inlining pass costing 20% on a kernel
it was not aimed at. `-Record` rewrites the baseline, and it belongs in the same commit as the
code, never after it (`docs/12 § 10`). A
non-zero exit with new diagnostics, or a fixture whose codes moved, is a regression unless
you are changing that diagnostic on purpose, in which case the crate, the expectation and
the doc line change in the same commit.

The device path has no such gate, because there is nothing to trap: `gpu_run` emits unchecked
arithmetic (`12 § 9`). What guards it is agreement — `examples/accel` prints the same sum from
one core, from twelve threads and from the GPU and says `MISMATCH` when they differ, and
`KARAT_OCL_LOG=1` is how you find out that the answer you got came from the CPU after the device
compiler said no.

## Baseline, measured 2026-12-20

Not a claim, a transcript: `cargo build --release -j4` finishes in ~8 s; `check
examples vendor bootstrap --deny-warnings` exits 0 over 19 crates / 21 files / 283 functions /
191 goals;
`tests/run.ps1` reports 6 fixtures failing exactly as specified; a deliberately broken crate
produces `E-0101`, `E-0201`, `E-0202`, `E-0301`, `E-0303`, `E-0401`, `W-0501`, `W-0502` at the
right lines; `run examples/cli-demo` exits 0 in ~0.9 s (parse 0.6–0.9 ms, 5M-iteration loop
~720 ms); `run examples/gui-demo --frames 120 --shot …` writes PNGs without a window;
`build examples/cli-demo` exits 0 and writes a 265 KB `target/c/cli-demo.exe` whose 32 output
lines are byte-identical to `karat run`'s apart from its three timings (0.44–0.67 s for the
whole build, 0.054 s for `--emit c`), and reports `arithmetic: 12 op(s) proved in range, 6
check(s) kept · index: 0 proved, 0 kept, 0 assumed` — the `c` backend proves integer operations in range and emits plain C for them
instead of a run-time overflow check (`docs/12 § 8`); on a 100M-iteration provable loop that
puts it at 268 ms median against 269 ms for `gcc -O2` on the same source, 270 ms for the same
loop with hand-written overflow guards, 331 ms for `rustc -O` and 314 ms for `gcc -O2 -ftrapv`;
`build examples/gui-demo` exits 3 with `E-0001` and the
`ui` help line; `build bootstrap/lexer` exits 0 and writes a 271 KB `target/c/lexer.exe` in
~2 s (two source files, 35 functions, 27 goals) with 44 proved / 63 kept and no indexing,
`bootstrap/diff.ps1` reports 28 files / 41,576 tokens / 0 mismatches against `karat tokens`
(1 ms to lex a 113-line file; ~47 ms per process run, ~109 ms for `karat tokens` on the same
file in the same 200-run loop), and `bootstrap/shape.ps1` reports 28 files / 304 items in the
same order on both sides / 0 mismatches, with 1 `enum`/`trait`/`extern`/`macro_rules!` form
outside the census because neither front end lowers it yet (`docs/12 § 7.1`); `bootstrap/census.ps1`
reports 28 files / 260 functions / 3,234 statements counted the same way by two parsers, 0
mismatches (`docs/12 § 7.2`), and building the three-stage crate gives 3 files / 58 functions /
45 goals with 64 proved / 108 kept; `build bootstrap/karatc` exits 0 with 58 proved / 249 kept /
154 index checks kept and 56 assumed, its `karatc.exe` (335 KB) compiles its own 2,445-line
source into a 90,734-byte `stage1.c` with an empty stderr, `cc -std=c11 -O2` turns that into a
313,308-byte stage 2, and stage 2's `stage2.c` is `stage1.c` byte for byte — `bootstrap/selfhost.ps1`
reports the fixpoint and 4/4 test programs matching their `.expected` (`docs/12 § 7.3`);
`tests/proofs.ps1 -Fuzz
60` reports 137 comparisons / 0 failures (117 at `-Fuzz 40`, 108 at `-Fuzz 30`); `build examples/compute` exits 0
with 22 proved / 18 kept and its binary prints `116390` from `mandel_chunk`, from 32 chunks and
from the RTX 3060, then `agree`, while `run examples/physics` closes the figure-eight orbit with
`max |dE/E| = 1.46e-13` and `closure = 0.000109` after 6,326 RK4 steps in 2.1 s, and
`run examples/raytracer -- 240 135 3 ppm` traces 97,200 rays into a P3 image in 9.5 s;
`build examples/accel` exits 0 with 10 proved / 1 kept
and its binary prints one sum from `seq`, `par_run` and `gpu_run`; `build examples/index` exits 0 with `index: 5 proved, 1 kept, 1 assumed`, its binary and `karat run` both print `by_constant 90 / by_loop 36 / by_argument 12 / total 138`, and `--trap` is the same trap in both engines: `error[E-0700]: index 3 is out of bounds for length 3` and exit 70 from `karat run` and from the binary alike — on the development laptop
(6 cores / 12 threads, RTX 3060 Laptop) 200,000,000 elements take 236 ms on one core, 47 ms on
twelve threads and 3 ms on the GPU (`docs/12 § 9`). If your run disagrees with this paragraph, one of
the two is wrong — say which in your change.

## Baseline, re-measured 2026-12-21, after `karatn` became a driver and then a writer

`bootstrap/karatn` now opens the file its argument names, so the fixpoint no longer needs a shell
to feed it. `check examples vendor
bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**; `bootstrap/diff.ps1` reports
**42 files / 68,065 tokens / 0 mismatches**, `bootstrap/shape.ps1` **42 files / 529 items / 0
mismatches**, `bootstrap/census.ps1` **42 files / 409 functions / 5,850 statements / 0
mismatches** (the counts rose because `bootstrap/karatn`'s own source and fixtures are in the
census — now including `args-file.krt` — and because `skip_balanced` no longer counts a `>>` in a
body as two closers: five items
of `karatn/src/main.krt` had been invisible, `12 § 8.11`); `bootstrap/selfhost.ps1` reports the C
fixpoint and 4/4; `bootstrap/karatn.ps1` reports **30/30** with stage 0 at 186,368 B (native) and
357,536 B (C), stages 1, 2, 3 and the argument-form build all at 198,656 B and identical byte for
byte, the same 198,656 B whichever of the two stage-0 builds wrote it; `tests/native.ps1` reports
**19/19** agreeing three ways over 89,600 B of image;
`tests/proofs.ps1 -Fuzz 30` reports 108 comparisons / 0 failures; `tests/run.ps1` 6/6. `read_stdin`
is a builtin in all
three engines now (`12 § 8.11`), and the `c` backend's version switches `stdin` to binary mode:
without it the same 524-byte source arrived as 523 bytes and `karat run` and the emitted binary
disagreed about `len`. Three more kernel32 imports (`CreateFileA`, `CloseHandle`,
`GetCommandLineA`) moved `ILT_SIZE` 48 → 72 and the hint/name block 68 → 114 bytes, and `arg(0)`
in the direct backend now means the first argument the user typed — it used to be the program's
own path, which the evaluator and the `c` backend had always disagreed with. Then `bytes`
(`docs/01 § 19`) let the compiler write its own image: `karatn src.krt out.exe`, no shell, no
redirection, the same 198,656 bytes as the pipe form and as the compiler built from them. Two
`tools/karat` engines print `error[E-0700]` on a `set_byte` past the end and exit 70; `karatn`'s
own lowering exits 70 and prints nothing, a named deviation in `12 § 8.11`.

## Baseline, re-measured 2026-12-21, after `karatn` compiled `karatc`

The subset compiler reproduced itself; now the *real* compiler is built by it, with no C compiler
in the build. `check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22
files**; `diff`/`shape`/`census` report **42 files / 70,473 tokens / 539 items / 412 functions /
6,080 statements / 0 mismatches** (the counts rose again because `bootstrap/karatc/src/main.krt`
grew: a typed `const`, `arg(0)`, and the `ty_of` fix); `bootstrap/selfhost.ps1` reports the C
fixpoint at **90,734 B** and 4/4; `bootstrap/karatn.ps1` reports **35/35** with stage 0 at
205,824 B (native, 129 fn, 202,240 B of x86-64) and 356 KB (C), stages 1–3 and the argument-form
build all at **246,272 B**, and the five new checks: `karat native bootstrap/karatc` → 141,824 B,
89 fn; `karatn` on `karatc/src/main.krt` → 164,375 B; that compiler's C for `n10-primes` 2,044 B
and for its own source 90,734 B, both byte-identical to the C-built `karatc`'s; `cc` on the second
reproduces it. `tests/native.ps1` reports **23/23** over 309,760 B of image — `n21-args5` (six,
seven and ten parameters: the fifth and later on the stack at `[rsp+32]`/`[rbp+48]`) and
`n22-compound` (`a[i] += -= *= /= %=`) are the two new ones; `tests/proofs.ps1 -Fuzz 30` 108
comparisons / 0 failures; `tests/run.ps1` 6/6. The image grew from 198,656 to 246,272 bytes
because 129 frames are now wide enough to hold stack parameters.


## Baseline, re-measured 2026-12-21, after the trap learned to say what it is

`karatn`'s images used to refuse an index off the end with status 70 and no words, and `a[i] = v`
did not check at all. Both are closed: the trap assembles `error[E-0700]: index N is out of bounds
for length M` in its own frame and exits 70, and store sites call one unsigned-compare routine
first. `check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` report **42 files / 71,645 tokens / 556 items / 419 functions / 6,183
statements / 0 mismatches**; `bootstrap/selfhost.ps1` the C fixpoint at **90,734 B** and 4/4;
`bootstrap/karatn.ps1` reports **39/39** with stage 0 at 214,016 B (native, 136 fn, 210,382 B of
x86-64) and 372,359 B (C route), the fixpoint at **264,704 B**, `karat native bootstrap/karatc`
unchanged at 141,824 B / 89 fn and `karatn` on `karatc/src/main.krt` at **168,448 B** — the four new
checks being the interpreter, stage 0 and stage 1 all printing the same `E-0700` sentence for a
store and for a `set_byte` off the end. `tests/native.ps1` **23/23** over 309,760 B of image;
`tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures; `tests/run.ps1` 6/6.

## Baseline, re-measured 2026-12-21, after `a[i]` became a check and `byte_at` stayed a question

The last named deviation in `12 § 8.11` is closed: a read off the end in an image `karatn` wrote
traps with the interpreter's `error[E-0700]` sentence and status 70, and `byte_at` is the one read
that still answers — 0, on both ends, because `01 § 19` says so and because this compiler's own
parser ends every loop on `byte_at(src, len(src)) == 0`. `check examples vendor bootstrap
--deny-warnings` exits 0 over **20 crates / 22 files**; `diff`/`shape`/`census` **42 files /
71,645 tokens / 556 items / 419 functions / 6,183 statements / 0 mismatches**;
`bootstrap/selfhost.ps1` the C fixpoint at **90,734 B** and 4/4; `bootstrap/karatn.ps1` **39/39**
with stage 0 at 214,016 B (native, 136 fn, 210,382 B of x86-64) and 372,359 B (C route), the
fixpoint at **264,704 B** — identical from the direct build and from the C build — and `karatn` on
`karatc/src/main.krt` at **168,448 B**; `tests/native.ps1` **23/23** over 309,760 B of image;
`tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures; `tests/run.ps1` 6/6. The gate's stdin
form is `cmd /c … < src > image` because `Start-Process -RedirectStandardInput` deadlocks once the
child's image outgrows the pipe buffer; one constant-in-an-argument-list quirk in `karatn`'s front
end is written down in `00 § Open`, with the raw-byte encoding that ships instead.

## Baseline, re-measured 2026-12-21, after `+` on two strings became a concatenation

A probe found the hole: `let s = a + b;` on two strings printed from the interpreter and died with
an access violation in an image `karatn` wrote, because the backend had one `+` and on two objects
it added two pointers. `LBL_CAT` now builds the sum, and `expr_sum` decides with the one bit of type
information the compiler already keeps, `sym_str`. `check examples vendor bootstrap
--deny-warnings` exits 0 over **20 crates / 22 files**; `diff`/`shape`/`census` **42 files /
72,687 tokens / 562 items / 420 functions / 6,282 statements / 0 mismatches**;
`bootstrap/selfhost.ps1` the C fixpoint at **90,734 B** and 4/4; `bootstrap/karatn.ps1` **41/41**
with stage 0 at **222,720 B** (native, 137 fn, 218,754 B of x86-64), the fixpoint at **275,968 B**
— identical from the direct build, from the pipe, from an argument, from the compiler's own file
write, and from the C route (**376,564 B** of exe) — and `karatn` on `karatc/src/main.krt` at
**168,448 B**; the two new checks are `"ka" + "rat"`, a three-term chain, an empty string and
`arg(0) + "/" + arg(1)` printing the same lines from stage 0, stage 1 and the interpreter.
`tests/native.ps1` **23/23** over 309,760 B of image; `tests/proofs.ps1 -Fuzz 30` 108 comparisons /
0 failures; `tests/run.ps1` 6/6.

## Hard rules

1. **Never weaken a claim to make a check pass.** No deleting an `ens`, no relaxing a
   `req`, no `#[trusted]`, no `admit`, no lowering `unsafe_budget`, no adding `#[spin]` to
   quiet a termination warning. If a goal is open, say which goal and why in the task file.
   This mirrors Rattle's rule for the same reason: a proof tool that lets you lie is worse
   than no tool.
2. **Every `unsafe` carries a reason string**, and that string reaches the trust report.
   `unsafe { .. }` without `unsafe(reason: "..")` is an error, not a warning.
3. **A trust report is an artifact, not a log.** If you change anything that affects
   codegen, the platform model, or a trusted crate, regenerate it in the same change.
4. **Declared capability is enforced.** A `#[no_alloc]` crate that calls an allocating
   API fails the build; a `#![safety]` crate may not be a dependency of a `#![proved]`
   crate without an explicit `axiom`.
5. **No new dependencies in `tools/karat`.** It is deliberately std-only so it can be
   vendored into an air-gapped build of the OS it compiles.
6. **Docs are code.** If you change syntax or a diagnostic, update `docs/` and the
   examples in the same change. `docs/01-language.md` is normative for examples.
7. **One concern per change.** Cross-cutting rewrites get a task in `docs/00-task.md`
   first, with an acceptance criterion you can measure.
8. **A diagnostic and its fixture land together.** Every error code the tool emits has a
   crate under `tests/fixtures/` that provokes it, and `tests/run.ps1` is green. A code with
   no fixture is a code nobody has tried since it was written.
9. **Write the expectation before you run the tool.** An expectation copied from output
   pins today's behaviour; one written from the spec pins the intended behaviour. When they
   disagree, the spec wins and the tool is wrong — that has already happened twice.
10. **The quota is not the product.** A resource number may enter `docs/` only with the label
    *dev-box* or *hard*. Never compile the 4-thread / 8 GB / 128 GB quota into behaviour: no
    constant `4`, no `-j` default of 4, no fixed-size pools, no artifact or crate-count caps,
    no O(n²) justified by "there are only seven crates". Production runs on the user's
    machine, where the machine's resources are the only limit. A number that a user cannot
    override is a defect even when it is faster here.
11. **Versatility is a requirement, not an aspiration.** A C++ capability that Karat cannot
    reach — natively or through a named bridge — is a defect. `docs/03 § 6` is the list; an
    implementation that silently narrows it (a refused feature, a `(M8)` row quietly dropped)
    is a documentation bug in the same change.
12. **A proof may replace a check, never the other way round.** Two obligations exist today —
    `+` fitting in `i64` and `0 <= i < len` — and each has exactly one decision point
    (`int_op`, `index` in `cgen.rs`). Deleting a proof is a performance change; deleting a
    check without a proof is a miscompile. When you add a third obligation, it gets one
    function and one counter, and `tests/proofs.ps1` gets a case that fails if the counter
    moves without the emitted code moving with it.
13. **The alias stance is written down, not assumed.** `docs/12 § 8.7` rests on `n` being
    written once in the emitted C — not on the array being immutable: `a[i] = v` is lowered,
    `.push`/`.pop`/`.clear` are refused by name. That is a *structural* premise, not a borrow
    checker: do not describe it as one, and do not let a growing array become legal in one
    engine and not the other without a line in `§ 4`. `krt_assume` hands trusted
    `req`/`invariant` facts to gcc as `__builtin_unreachable`; a wrong contract becomes UB,
    which is why the audit gate rebuilds every crate under `-ftrapv` and compares against the
    interpreter.
14. **Parity between the two engines is a feature with a list, not a slogan.** `docs/12 § 8.8`
    is the list of what `karat run` accepts and `karat build` refuses, each row naming what it
    would take. Adding a builtin or a statement form to the evaluator without lowering it is
    allowed only if that table gains a row in the same change (that is how `rand` and `a[i] = v`
    were found missing). "The compiler is as strong as the interpreter" is not a claim to make
    in prose; the claim is "the same program gives the same answer, or one engine says in one
    line why it will not run", and `tests/proofs.ps1` is what checks it.

## Reviewing these documents

`docs/07-review-log.md` is the record of review passes (twenty-one at twenty
comments, then one per delivery). It is
not a museum: if you disagree with a `kept` item, reopen it there with a new entry rather
than silently changing the text. When you change a document, the log gets a line, and any
`moved` item you finish gets its disposition updated from `moved` to `fixed`.

Cadence: one full pass over `docs/` per milestone (M1–M9), attacking a different failure
mode each time — counts, then spec holes, then examples-vs-spec, then claims, then the
manifest, then the contract language, then this file, then falsifiability, then coherence,
then a hostile reader, then *scope*: what the document quietly refuses, and what it mistakes
for a hardware fact. Twenty-one passes is a lot; the order is why it worked.

## Definition of done for a document change

1. It agrees with `docs/00 § Canonical numbers`, or that table is updated in the same change.
2. Every claim in it is either measured (with the command that measures it) or marked as a
   plan with a milestone.
3. Any diagnostic, flag, file path or command it mentions exists in `tools/karat`, or is
   explicitly marked "reserved"/"M*n*".
4. If it is normative for examples, every construct it introduces appears in an example or
   in `docs/01 § 14`'s coverage-gap paragraph.
5. `docs/07-review-log.md` gets an entry.

## The loop

1. Read the goal in `docs/00-task.md`; find the smallest step that moves a milestone.
2. Edit; run `karat check` on the crate you touched, then on `examples/`.
3. If a diagnostic is wrong, fix the diagnostic — not the test crate. If the *crate* is
   wrong, fix the crate. Decide explicitly and say which in the change description.
4. When obligations change, re-run `karat prove` and paste the open goals (they are
   stable IDs: `crate::fn::ens#2`) into the change description.
5. Hand off with: what changed, what is now checked, what is still assumed.

## Style

- Contracts are part of the API: write them where a reader looks first, above the body.
- Prefer `#[total]` over `#[no_panic]` when both hold — it is the stronger claim.
- Name proof lemmas after the goal they close (`area_ens2`), never `lemma1`.
- Diagnostics: `error[E-CODE]: problem` / one line of context / one line of "help:".
  Codes are stable; keep the list in `docs/04-tooling.md` in sync.
- In prose, prefer measured numbers over adjectives. "1,175,297 lines across 8,002 files"
  beats "a large codebase".

## When you are stuck

Escalate to the task file rather than working around it. Append an entry to the `## Open`
section of `docs/00-task.md` using this shape, and nothing else:

```markdown
### Open — <goal ID>
Facts:      the exact solver output, quoted, and the command that produced it.
Tried:      two approaches, each with the reason it failed.
Options:    (a) … cost … ; (b) … cost …
Blocked by: … or "nothing but a decision".
```

Do not silence the goal, do not invent a fact you did not read, and do not "temporarily"
remove a contract to get a green gate — that turns a blocked milestone into a false claim,
which is the one failure this project cannot recover from.







## Baseline, re-measured 2026-12-21, after the arena learned to remember itself

`karat native` no longer emits `call rt_add`-style routines for `+ - *`, `a[i]`, `byte_at` or
`set_byte` (R55-01..03); `karatn` images no longer take one `VirtualAlloc` per string (one 256 MiB
arena, chained when full, 64-byte carve, four-byte tail word — R56-01..04); `params` writes
`KIND_STR`, because with it unwritten a `str` parameter printed its address (`5368717368`) where the
interpreter printed `hello` (R57-01); and `bootstrap/karatc` had three tables sized for the only file
that had ever been fed to it, which is why it trapped on `karatn`'s source instead of reading it
(R59-01..05).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **42 files / 76,465 tokens / 594 items / 427 functions / 6,650 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` **23/23** over 309,760 B of image;
`tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures; `bootstrap/ladder.ps1` **6/6** — 346,168 B `karatc` → 156,358 B of C → one `cc -O2` → 343,076 B → a 303,616 B image → the same 303,616 B from the compiler that image is → 179,200 B `karatc` as machine code → the same 156,358 B of C from it, which is the rung R61-01 had been blocking.

`tests/bench.ps1` four kernels inside their
ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **95,478 B** and 4/4 (`stage2.c == stage1.c`,
FNV-1a `981B1AB0E4359A36`); `bootstrap/karatn.ps1` **46/46** — the parameter probe prints `9 4`,
`param`, `hi! x` from three engines — with stage 0 at **252,928 B** (native, 142 fn, 249,145 B of
x86-64) and the fixpoint at **303,616 B**, identical from the pipe, from an argument, from the
compiler's own file write and from the C route; `tests/agree.ps1` **19 checks / 0 failures**.

`karatc`: 95,478 B of C for itself (C-route binary 346,168 B, stage 2 binary 315,356 B), **156,070 B**
of C for `bootstrap/karatn`, and `karatn` writes **95,478 B** of C for it — each compiler reads the
other's source. The ladder closes it: that 156,358 B, compiled once by `cc -O2`, is a `karatn` whose
image is the native one, byte for byte. Three of the fifteen sources in this repository are inside
`karatc`'s subset (`examples/index`, `bootstrap/karatc`, `bootstrap/karatn`); the other twelve are
refused by name with exit 65. One finding stays open in `00 § Open`: `{}` prints a boolean as a
number in an image.

## Baseline, re-measured 2026-12-21, after an image learned to print `true`

The last node of the "the interpreter and the compiler disagree" tree: `println!("{}", a == b)`
printed `true` from `karat run` and `1` from an image. `karatc` had emitted `krt_bool_str(...)` all
along, so the open item was wrong about one half of what it claimed — the difference was `karatn`'s
alone. It has a third kind now (`KIND_BOOL`, `S_SFLAG`), a printer `LBL_KBOOL` that assembles `true`
or `false` in its own frame, and `expr_is_bool`, which decides from four sources: the literals and
`!x`; the kind a `let` recorded; a function declared `-> bool` (`S_FN`'s fourth word is `1` for `str`,
`2` for `bool`, `ret_kind`/`fn_ret_bool`); and a comparison at the piece's own bracket depth.
`expr_term` also reads `0x`/`0X` now, because the printer that writes `0x65757274` broke the fixpoint
with `check 61`: this compiler was the only one in the tree without radix prefixes.

Two bugs, both of the same species — a scanner that stopped too late. The comparison scan did not
stop at `;`, so `let a = 3;` read on to `let ok = a < 5;`, marked `a` a boolean, and printed
`true true` where the interpreter printed `10 3`; and the hex literal was read as `0` followed by a
name.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **43 files / 77,937 tokens / 606 items / 435 functions / 6,803 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` **23/23** over 309,760 B of image;
`tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures; `tests/bench.ps1` four kernels inside
their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **95,478 B** and 4/4; `tests/agree.ps1`
**19 checks / 0 failures**.

`bootstrap/karatn.ps1` **49/49** — the new fixture is `examples/bool.krt`, six ways to reach a
boolean printed from stage 0, stage 1 and stage 2, 6,144 B of image and 47 B of output, expectation
taken from `karat run` first — with stage 0 at **263,168 B** (native, 148 fn, 259,202 B of x86-64,
77 strings) and the fixpoint at **315,904 B**, identical from the pipe, from an argument, from the
compiler's own file write and from the C route.

`bootstrap/ladder.ps1` **6/6** — 346,168 B `karatc` → **162,960 B** of C → one `cc -O2` → 345,801 B
→ a 315,904 B image → the same 315,904 B from the compiler that image is → 179,200 B `karatc` as
machine code → the same 162,960 B of C from it. `00 § Open` no longer holds a boolean item.
## Baseline, re-measured 2026-12-21, after a `const` became an item wherever it is written

The last Open item read "a constant in an argument list, in one place, desynchronizes the parser".
Its evidence was right and its diagnosis was not: `const R_CX = 1;` is declared 200 lines *below*
`index_read`, and the first pass (`scan_fns`, the pass that lets a call name a function written
further down) skipped every `const` line by jumping to its `;`. A constant was therefore usable only
after its declaration, while `01 § 3` makes every item order-independent, and the failure came out
as `cannot parse near byte N (check 21)` — `expr_prim`'s "no primary here" — because an unknown name
in an argument list has nowhere else to go. `scan_fns` calls `parse_const` now and `parse_const`
refuses to re-enter a name the first pass already has; `index_read` writes `192 + R_CX` again
instead of the three raw bytes the workaround shipped.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **44 files / 77,965 tokens / 610 items / 437 functions / 6,802 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` **23/23** over 309,760 B of image;
`tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures; `tests/bench.ps1` four kernels inside
their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **95,478 B** and 4/4; `tests/agree.ps1`
**19 checks / 0 failures**.

`bootstrap/karatn.ps1` **52/52** — `examples/consts.krt` is the new fixture — with stage 0 at
**262,656 B** (native, 148 fn, 258,993 B of x86-64, 77 strings) and the fixpoint at **315,904 B**,
identical from the pipe, from an argument, from the compiler's own file write and from the C route.
`bootstrap/ladder.ps1` **6/6** — 346,168 B `karatc` → **162,788 B** of C → one `cc -O2` → 345,856 B
→ a 315,904 B image → the same 315,904 B from the compiler that image is → 179,200 B `karatc` as
machine code → the same 162,788 B of C from it.

## Baseline, re-measured 2026-12-21, after `karatc` learned to read a unit

`bootstrap/karatc` reads a **unit** now — `karatc a.krt b.krt … root.krt`, dependencies first, root
last — because every crate outside `bootstrap/` says `use vendor/math` or `use vendor/cli` and a
compiler that cannot put two files in one translation unit cannot compile one example it exists to
serve. One C namespace needs distinct names, so a name written in a non-root file is emitted
`f<k>_<name>` and the root file keeps the bare name: **a one-file unit emits exactly the bytes it
emitted before**, and the fixpoint below survived byte for byte. `FN` grew from four words to five
(the fifth is the file), `SF`'s fourth word became the file, and `emit_call` prefixes with the
callee's file rather than the caller's.

The static pass grew the shapes a demo is written in: `&T`/`&mut T` as `TY_REF + inner` (`o->f`,
`&(x)`, and a receiver that is already an address), `Type::name(..)` with the owner in the call
node, `if` and `match` as values, `pub` fields, `Vec3 { x, y, z }` shorthand, `println!()` with no
format string, `.repeat`/`.join`/`.to_string`/`.to_fixed`/`.parse`, `+` on two strings, and the whole
format-slot language `{} {name} {:>8} {:<12} {:.3} {x:>4} {{ }}` — because two engines that print
different tables disagree.

Three of those were wrong columns with names. `print_i64` was `print!("{}", v)`, a slot with no
argument, so `{RULE}` in a demo came out as five letters. `{:.2}` on 91.89 printed `91.00` because
`x as f64` was emitted as an `int64_t` cast. `300 as u8` printed 300 because the cast's width was in
the type and the type had already forgotten it. The fixes are a real `print_i64`, `((double)(v))`
for a `f64` target, and `ty_narrow` for every other cast, which asks the token the source wrote.

`karatn` gained `%`: `karatc`'s source is compiled by `karatn`, and `print_i64`'s `v % 10` made the
whole file unparseable at byte 68,994 with `cannot parse near byte N (check 0)` — `expr_term`
accepted `*` and `/` and stopped. The modulo is the same `idiv` plus `mov rax, rdx`. Two
`if`-expressions in `karatc` became statements for the same reason: `if` used as a value is a named
deviation of `karatn`'s subset (`12 § 8.19`), not a hole in the language.

Gate 13 is `bootstrap/subset.ps1`: for every crate it lists, assemble the unit, run `karatc`, hand
the C to `cc`, run the binary, and compare with `karat run` — same exit status, and the same stdout
once the wall-clock numbers are masked. It also asserts that every crate *not* in the table is still
refused, with the reason written beside it.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 446
functions, 253 goals; `diff` **44 files / 82,476 tokens / 0**; `shape` **633 items / 0**; `census`
**450 functions / 7,238 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0
failures (5 crates inside `karatc`'s subset, 10 refused with a named error); `tests/native.ps1`
**23/23** over 309,760 B of image; `tests/proofs.ps1 -Fuzz 30` 108 comparisons / 0 failures;
`tests/bench.ps1` inside every ceiling; `bootstrap/selfhost.ps1` the C fixpoint at **325,281 B**
(`stage2.c == stage1.c`, FNV-1a `9B04E316039B9192`) and 4/4; `bootstrap/karatn.ps1` **52/52** with
stage 0 at **263,680 B** (148 fn, 259,661 B of x86-64, 77 strings) and the fixpoint at **316,416 B**
from the pipe, from an argument, from the compiler's own file write and from the C route;
`bootstrap/ladder.ps1` **6/6** — 361,833 B `karatc` → **163,148 B** of C for `karatn` → one `cc -O2`
→ 345,856 B → a 316,416 B image → the same 316,416 B from the compiler that image is → **216,576 B**
`karatc` as machine code → the same 163,148 B of C out of it; `bootstrap/subset.ps1` 2/2 crates
compiled and identical to `karat run` (`index`, `cli-demo` — 37 lines including every column of its
table), 10 refused by name.

`karatc` is 3,316 lines and 104 functions; `karatn` is 4,860 lines and 148 functions. Four Karat
sources are inside `karatc`'s subset — `examples/index`, `examples/cli-demo`, and the two compilers
themselves — and the eleven other crates under `examples/` are refused by name, each with the
construct that refuses it and the section that explains it.
## Baseline, re-measured 2026-12-21, after a borrow, a growable array and `split`

The `c` backend stops refusing the two crates the language exists for. `examples/physics` and
`examples/http-demo` now build, run, and print — from their binaries, once wall-clock numbers are
masked — exactly what `karat run` prints: 20 lines of three-body orbit and 33 lines of HTTP request.
Four features bought that, all of them in `tools/karat/src/cgen.rs`, and none of them a new
obligation: `&T` as a type with `->` on a reference base and one call-site rule (`arg_for`) that
bridges a declared `&T` parameter and a value argument in either direction; a growable array whose
element type is remembered (`elem_of`, `elems`), indexed through `krt_at`/`krt_at_mut` for any
element width, with `push` as a *statement* that revokes the length proof it invalidates
(`physics` reports `index: 0 proved, 29 kept, 1 assumed` where `index` reports `5 proved`); `abs` on
an `f64` lowered to `fabs`, because `krt_abs` on a double printed `max |dE/E| 0` where the
interpreter printed `1.46e-13`; and `krt_str_split` matching Rust's `str::split` on both edges.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **44 files / 82,476 tokens / 633 items / 450 functions / 7,238 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1`
23/23 over 309,760 B; `tests/proofs.ps1 -Fuzz 30` **8 crates / 110 comparisons / 0 failures**;
`tests/bench.ps1` four kernels inside their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at
**118,097 B** (`stage2.c == stage1.c`, FNV-1a `9B04E316039B9192`), stage 2 327,390 B, 4/4;
`bootstrap/karatn.ps1` **52/52**; `bootstrap/ladder.ps1` **6/6** — to `karatc` as machine code at
**217,600 B**, writing the same 163,148 B of C as the C-route compiler. `bootstrap/subset.ps1` now
reports three tables: **2/2 crates compiled by `karatc` and identical to `karat run`, 2/2 built by
the `c` backend and identical to `karat run` (`physics`, `http-demo`), and 8 refused by name.**

`tools/karat` is 13,925 lines in 11 files with no dependency (`cgen.rs` 4,387); `bootstrap/karatc`
is 3,316 lines and 104 functions; `bootstrap/karatn` is 4,860 lines and 148 functions. The runtime
header a C route compiles against is generated (`build --emit-runtime`) and is now 41,549 B; a gate
fails if it drifts.
## Baseline, re-measured 2026-12-21, after a compiled binary learned to draw

`ui` is lowered by the `c` backend (`12 § 8.23`), so the two crates whose whole product is a picture
now compile: `examples/gui-demo` and `examples/raytracer`. Their binaries produce the same bytes as
`karat run` — 1,170,653 B per PNG frame, 379,621 B of P3 — and the fourteenth gate
(`bootstrap/gui.ps1`, **10/10**) is what compares them, with `[Linq.Enumerable]::SequenceEqual`,
because `Get-FileHash` is blocked by Defender on this box.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 446
functions / 253 goals**; `bootstrap/diff.ps1` reports **44 files / 82,476 tokens / 0 mismatches**;
`bootstrap/shape.ps1` **44 files / 633 items / 0**; `bootstrap/census.ps1` **44 files / 450
functions / 7,238 statements / 0**; `bootstrap/selfhost.ps1` the C fixpoint at **118,097 B**
(FNV-1a `9B04E316039B9192`) and 4/4; `bootstrap/ladder.ps1` **6/6** (`karatc` as machine code
217,600 B, its C for `karatn` 163,148 B); `bootstrap/karatn.ps1` **52/52**; `tests/native.ps1`
**23/23** over 309,760 B of image; `tests/agree.ps1` 19 checks / 0 failures; `tests/run.ps1` 6/6;
`bootstrap/subset.ps1` **2/2 karatc, 5/5 `karat build`, 4 refused**; `tests/proofs.ps1 -Fuzz 30`
**10 crates / 112 comparisons / 0 failures** — the ten include the two drawing crates, and the two
of them are the reason section A grew a rule: a drawing crate must not open a window inside a gate.
`--frames` does not make a window offscreen; `--shot` does (`ui.rs` branches on `shot_dir` first).
So `gui-demo` renders three frames into one directory from both engines and their `wrote …` lines
must match, and `raytracer` prints `96 54 1 ppm` from both — 60,687 characters of image, compared
rather than assumed. A gate that passed `--frames` on the command line instead opened a real window
and blocked until the process was killed.

`gui-demo`'s build reports `5 proved / 12 kept · index 0/0/0`; `raytracer`'s `14 proved / 12 kept ·
index 0 proved, 7 kept, 0 assumed`, and both binaries are 288 KB. `karatc` still refuses four
crates by name — `hello-os` (`Port::COM1` in an argument position), `net-service` (`b"GET"`),
`gpu-kernel` (`vec![x; n]`), `gui-app` (a tuple return) — and `bootstrap/subset.ps1` now quotes the
compiler's own first line for each instead of paraphrasing it.

`tools/karat` is **15,094 lines / 11 files / 0 dependencies**: `cgen.rs` 5,552 (the window host,
the canvas methods, the closure-to-function-pointer rule and the PNG writer are C text in it),
`native.rs` 3,210, `interp.rs` 1,605, `main.rs` 1,332, `parse.rs` 1,179, `scan.rs` 565,
`manifest.rs` 394, `report.rs` 228, `lex.rs` 262, `png.rs` 92.

## Baseline, measured 2026-12-22, after the compiler written in Karat learned to draw

`examples/gui-demo` compiles through `bootstrap/karatc` now: 6,062 B of C, one `cc`, and three
`frame_*.png` at 1,170,653 bytes each, identical to the evaluator's. `bootstrap/gui.ps1` is the
gate (14/14) and three of its fourteen checks are a Karat-built compiler's frames (`12 § 8.24`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **44 files / 85,731 tokens / 654 items / 463 functions / 7,512 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` **19 checks / 0 failures — 6 crates inside
`karatc`'s subset (its own source, `karatn`, `lexer`, `index`, `cli-demo`, `gui-demo`), 9 refused by
name, 0 known defects**; `tests/native.ps1` **24/24** over 319,488 B of image; `tests/proofs.ps1
-Fuzz 30` **10 crates / 112 comparisons / 0 failures**; `bootstrap/subset.ps1` **3/3 by `karatc`,
5/5 by `karat build`, 4 refused**; `tests/bench.ps1` inside every ceiling.

`bootstrap/selfhost.ps1` the C fixpoint at **133,591 B** (`stage2.c == stage1.c`, FNV-1a
`5949FDF6E9D6DC07`), stage 2 334,888 B, 4/4. `bootstrap/karatn.ps1` **52/52**. `bootstrap/ladder.ps1`
**7/7**: `karat build karatc` 396,487 B → 163,148 B of C for `karatn` → one `cc -O2` → 345,599 B →
a 316,416 B image → the same 316,416 B from the compiler that image is → `karatc` as machine code
at **246,784 B** → the same 163,148 B of C out of it; and the new rung 0b, `karat native
bootstrap/karatc`, **206,336 B of machine code, 117 functions**, writing the same 163,148 B of C.

Three defects in the way of that rung, all of them found by it and none of them new:
`karat native` refused any crate whose *text* said `use ui` or `ui::`, including this delivery's own
comment about the module (`main.rs` now tests the token stream); `karat native` had no `+` on `str`
while `karatn` had lowered it since v0.36, so the compiler that has read a unit since v0.41 could
not be built by it (`rt_cat`, `native.rs`, fixture `tests/native/n24-cat`); and `ty_of`'s `+` arm
answered `Int` for two strings, which printed a new object's *address* where the evaluator printed
`karat`.

`tools/karat` is **15,215 lines / 11 files / 0 dependencies**: `cgen.rs` 5,552, `native.rs` 3,311,
`interp.rs` 1,605, `main.rs` 1,352, `parse.rs` 1,179, `ui.rs` 675, `scan.rs` 565, `manifest.rs` 394,
`lex.rs` 262, `report.rs` 228, `png.rs` 92. `bootstrap/karatc` is **3,804 lines / 117 functions /
62 goals**; `bootstrap/karatn` is 4,860 lines / 148 functions.

## Baseline, re-measured 2026-12-22, after a struct, an `impl` and `f64`

`karatn` — the compiler written in Karat that emits x86-64 and PE32+ with no C anywhere — could
compile `karatc` and could not compile a point. It reads a struct, its `impl` and `f64` now
(`12 § 8.25`): an `f64` is one 64-bit word holding a double's bit pattern (`movq`, `addsd`/`subsd`/
`mulsd`/`divsd` as 88/92/89/94, `ucomisd` with `setnp`/`setp` so a NaN compares the way the
interpreter compares it); a float literal is *computed* by the image (`mant / 10^p` against an exact
`10.0`, one correctly rounded `divsd`) instead of transcribed; `{:.N}` is exact through `cvtsd2si`
and round-half-to-even, and `{}` on an `f64`, `%` on two doubles and `{:.N}` with `N > 9` are
refused by name; a struct is a pointer and `n` words of eight bytes with an omitted field an error,
and a method is a function whose parameter 0 is the receiver.

Three defects the new fixture found, all of them wrong answers and none of them a crash:
`cast_end_at` encoded a cast's kind as `b + 1024` / `b + 2048` against a *real* byte offset, so
every literal in a source larger than 1 KB was read as a double (`07` Pass 68, R68-05); the integer
`idiv` for `/` was still emitted after the `f64` branch, so `x / 2.0` answered `0`; and the right
operand of an `f64` term arrives in `rcx` while the helper read `rdx`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 517
functions, 290 goals; `diff`/`shape`/`census` **45 files / 96,945 tokens / 741 items / 527 functions
/ 8,619 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures
(6 crates inside `karatc`'s subset, 9 refused with a named error); `tests/native.ps1` **24/24** over
319,488 B of image; `tests/proofs.ps1 -Fuzz 30` **10 crates / 122 comparisons / 0 failures**;
`tests/bench.ps1` every kernel inside its ceiling (re-run once: the first pass had `sieve` at
114 ms against a 65 ms baseline on a box that had been building for an hour, and the second at
66 ms); `bootstrap/selfhost.ps1` the C fixpoint at **134,450 B** (`stage2.c == stage1.c`, FNV-1a
`AC0C91F7E158B3EB`), stage 2 335,400 B, 4/4; `bootstrap/karatn.ps1` **55/55** with stage 0 at
344,576 B (native) and 487,512 B (C route), the fixpoint at **408,064 B** — identical from the pipe,
from an argument, from the compiler's own file write and from the C route — `structs.krt`'s nine
lines printed byte for byte by three compilers, `karatn` compiling `karatc` into **247,296 B** of
image and writing the same 2,044 B and 134,450 B of C as the C-built `karatc` does;
`bootstrap/ladder.ps1` **7/7** — 396,487 B `karatc` → **220,437 B** of C for `karatn` → one
`cc -O2` → 365,128 B → a 408,064 B image → the same 408,064 B from the compiler that image is →
**247,296 B** `karatc` as machine code → the same 220,437 B of C out of it; `bootstrap/subset.ps1`
3/3 by `karatc` and 5/5 by `karat build`, 4 refused by name; `bootstrap/gui.ps1` 14/14.

One inversion is now true and written down rather than hidden: `karat native` — the *Rust* direct
backend — refuses an `f64` parameter by name (`E-0001`, exit 3), so the compiler written in Karat
accepts a language the Rust backend does not. That is why the fixture is
`bootstrap/karatn/examples/structs.krt`, measured by gate 9, and not a crate under `tests/native`:
a fixture belongs to the engine that can compile it.

## Baseline, re-measured 2026-12-22, after the subset boundary learned to say its name

`karatn` has no lowering for `ui` at any level, and it used to answer `examples/gui-demo` with
`cannot parse near byte 478 (check 92)` — the offset of the first `const` a typed constructor hides
behind, which names nothing a reader can act on. `uses_ui` scans **line starts** for `use` + `ui`
(not substrings: `karatc`'s own source mentions `ui` in comments, and a comment is not an import —
`07` Pass 67 R67-08) and the driver prints one sentence and exits 65 (`12 § 8.25`). `check examples
vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files, 518 functions, 292 goals**;
`bootstrap/karatn.ps1` reports **56/56** with stage 0 at **346,624 B** and the fixpoint at **409,600 B**,
identical from the pipe, from an argument, from the compiler's own `write_bytes` and from the C route.

`examples/gui-demo` is still compiled by `karatc` and not by `karatn`: the three layers the subset is
missing — typed `const` and the five `ui` types, the `on_draw` closure, and the 3,109-line window host
as emitted instructions — are enumerated with their sizes in `12 § 8.25` and `CHANGELOG v0.45`, so the
refusal is truthful and the gap is a number rather than a shrug.

Two harness facts this delivery had to fix, both of them about the machine and not the compiler.
`Start-Process -RedirectStandardOutput` together with `WaitForExit` deadlocks once the child writes more
than one pipe buffer, so every image-producing launch in the gate goes through `cmd /c … > file` (the
fixpoint image is six buffers). And Windows Defender quarantined the freshly written `stage1.exe` as
`Program:Win32/Contebrew.A!ml` — a false positive on a hand-emitted PE that appears as "the file is
being used by another process", then "the system cannot execute the specified program", then a missing
file — so the gate's byte reads open with `FileShare::ReadWrite` and retry for two minutes, and the box
carries an exclusion for `%TEMP%`; without that exclusion `karatn`'s output does not survive here at all.
## Baseline, re-measured 2026-12-22, after a `const` could hold a struct

`gui-demo`'s first nine constants are the shape `check 92` refused; a constant now holds a struct
value, built once at the top of `main` into a hidden local, so `BASE.x`, `BASE.sum()` and arithmetic
with it need no second rule (`12 § 8.26`). The new refusal is `check 93` — a value that is neither a
number nor a struct construction — and `const PI: f64 = 3.14;` is in it on purpose, because a fold
with no type beside it is right in one context and wrong in the other. New fixture
`bootstrap/karatn/examples/sconsts.krt` prints six lines identically from the interpreter and from
stages 0, 1 and 2.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 520
functions / 295 goals**; `bootstrap/karatn.ps1` **59/59** with stage 0 at 350,208 B (native) and
488,080 B (C route) and the fixpoint at **413,696 B**, identical from the pipe, from an argument,
from the compiler's own `write_bytes` and from the C route; `karatn` on `karatc/src/main.krt` still
247,296 B. `gui-demo` is still compiled by `karatc` and not by `karatn`: its constants are `Color`s,
and `Color` is a `ui` type — the types row of the table in `12 § 8.25` is where the next release
starts.

## Baseline, re-measured 2026-12-22, after `karatn` learned to read a unit

`karatn` reads a **unit**, not a file: `karatn dep.krt … root.krt out.exe` concatenates every input,
dependencies first, and compiles them as one translation unit, because every crate outside
`bootstrap/` is two or three files (`12 § 8.27`). The last argument is the output and every earlier
one an input, so `karatn src.krt out.exe` and `karatn src.krt` keep their meaning. Four shapes stopped
being parse errors on the way: `use …;` (was `check 80`), `pub fn`/`pub const`/`pub struct` (the word
is skipped), `let b = scaled(a, 2);` followed by `b.x` (`expr_struct_kind` now asks a plain call's
declared answer, so a struct returned by a function is a struct), and `const G: f64 = 1.0;` (was
`check 0`, an error with no reason in it; now `check 93`, like `8.26`).

Self-hosting caught one of its own: the first version of the new driver used `if` as a value, which
`karatn` refuses by name, so the gate's "stage 1 compiles stage 0's source" step produced a 0-byte
image and `cmd` hung on it. Both are fixed: the driver assigns in an `if` *statement*, and every gate
helper treats a zero-byte image as "the compiler wrote no image" plus its own sentence.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 521
functions / 297 goals**; `bootstrap/karatn.ps1` **61/61** with stage 0 at 352,256 B (native) and
489,243 B (C route), the fixpoint at **415,232 B** — identical from the pipe, from an argument, from
the compiler's own `write_bytes` and from the C route — and a two-file unit that prints 36 B
identically from stages 0, 1 and 2; `bootstrap/ladder.ps1` **7/7**. `gui-demo` is still compiled by
`karatc` and not by `karatn`: the three layers in `12 § 8.25` stand, and the types row is next.

## Baseline, re-measured 2026-12-22, after an array literal became one allocation

`[10, 20, 30]` is lowered by `karatn` now: `lit_count` reads the number of elements off the source
(skipping a string literal whole, so a `,` inside one is not a separator), one `zeros(n)` writes the
buffer `[i64 n][e0][e1]…`, the base pointer waits on the compiler's own stack across the elements
(`push rax` … `pop rax`, because an element may call and a call may use every register), and each
value is stored at `8 + 8k` through `[rsp]`. `["a", "b"]` is refused at `check 94`: an array here has
no element type, so `{}` on a read would print an address where the interpreter prints the text.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 524
functions / 299 goals**; `bootstrap/karatn.ps1` **65/65** — `arrays.krt` 6,656 B printing 15 B
identically from stages 0, 1 and 2, `arrays-str.krt` refused by all three, stage 0 at 357,888 B
(native) and 491,825 B (C route), the fixpoint at **421,376 B** from the pipe, from an argument, from
the compiler's own write and from the C route; `karatn` is 6,829 lines and 213 functions.
`examples/index` is one construct closer: `for i in 0..len(xs)` is `check 21` now instead of the array
literal before it, and a function whose body ends in an expression instead of `return` is the one
after that. `gui-demo` is still compiled by `karatc` and not by `karatn`; the three layers in
`12 § 8.25` stand.
## Baseline, re-measured 2026-12-22, after a range learned to count

`for i in lo..hi` is lowered by `karatn` now, and `examples/index` — the crate that carries contracts
and walks three arrays — compiles with no C anywhere and prints the interpreter's four lines
(`by_constant 90 / by_loop 36 / by_argument 12 / total 138`), from stage 0 and from stage 1. The bound
of the range needed a slot, and giving it a *name* was the bug: `sym_find` answers the last
declaration, so the body's `i` read the bound and the loop printed `4 4 4 4`, then trapped one element
past the end with a message that accused the comparison. `slot_new` allocates a `(0, 0)` name range,
which no identifier can match. `req`/`ens` blocks are stepped over, in the function parser and in the
pass that finds bodies; this backend keeps every bounds check, so a contract it ignores cannot make an
image disagree with the interpreter.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 527 functions /
301 goals**; `bootstrap/karatn.ps1` reports **69/69** with stage 0 at **364,544 B** (native) and
**493,771 B** (C route) and the fixpoint at **429,056 B**, identical from the pipe, from an argument,
from the compiler's own write and from the C route; `bootstrap/karatn/examples/for.krt` compiles to a
7,168-byte image that prints `sum 6 / walk 10 / nested 6 / break 3 / empty 0`; `karatn` is 6,974 lines
and 216 functions. Twelve fixtures now, thirteen including `for.krt`.

`gui-demo` is still compiled by `karatc` and not by `karatn`; the three layers in `12 § 8.25` stand.
What `karatn` refuses next, by byte: `cli-demo` at `check 20`, `accel`/`compute`/`http-demo` at
`check 63`, `hello-os`/`net-service` at `check 60`, `physics` at `check 93`, and the three `ui`
crates by module name.
## Baseline, re-measured 2026-12-22, after `if` learned to answer

`if` is a value now, and a cast belongs to the operand it follows. `fn mean(&self) -> f64 { if c == 0
{ 0.0 } else { self.sum as f64 / self.count as f64 } }` is a sentence this compiler could not read a
week ago, and it needed no new instruction: three labels, a block per branch, and this backend's
existing habit of leaving a block's last expression in `rax`. `self.sum / self.count as f64` printed
`0.000` against the interpreter's `2.500` because `is_f64_at` asked the *member* and never saw the
cast; `member_chain_end` and `paren_end` now find where an operand ends. `self.count += 1` was
`check 20` because `field_store_at` knew `v.x = e` and not `v.x op= e`. And `let m = if n > 5 { 1 }
else { 2 };` printed `true` until the kind questions were taught to look into the first branch.

The release also caught a bug in itself: `deq` answers about a prefix, so `deq(src, p, "if")` said yes
to `if_branch_open`, and the compiler read its own helper name as syntax — `check 21`, at the call,
where nothing looked like an `if`. `kw_at` asks for the word boundary, and all five sites use it.
This is the reason the gate compiles the compiler with the compiler: a front end that cannot spell its
own function names is a front end that has never had to.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 532 functions /
304 goals**; `bootstrap/karatn.ps1` reports **72/72** with stage 0 at **375,808 B** (native) and
**498,671 B** (C route) and the fixpoint at **441,856 B**, identical from the pipe, from an argument,
from the compiler's own write and from the C route; `bootstrap/karatn/examples/ifcast.krt` compiles to
an image that prints `-1 1 1 / big mid small / 5.000 / 0.000 / 6 / 1`; `karatn` is 7,230 lines and 221
functions. Fifteen fixtures.

`gui-demo` is still compiled by `karatc` and not by `karatn`; the three layers in `12 § 8.25` stand.
What `karatn` refuses next is a short list of method names rather than a byte offset: `str.repeat`,
`i64.to_string`, `f64.to_fixed`, `arr.join` — the four runtime methods `examples/cli-demo` and
`vendor/cli` are written in. Beyond them the refusals are unchanged: `accel`/`compute` at `check 63`,
`hello-os`/`net-service` at `check 60`, `physics` at `check 93`, and the three `ui` crates by module
name.
## Baseline, re-measured 2026-12-22, after a bracket stopped lying about its type

`let q = (n as f64);` stored the double and recorded an integer, so `{:.3}` printed the bits of
`100.0` — `9223372036854775.808` — with no refusal anywhere. The question is `f64_scan`, which walks
a `let`'s initializer at bracket depth zero and therefore skipped every byte of a leading group;
`tail_cast_f64` answers for a cast at a group's end, and a group is now one primary whose type is the
answer inside it. A call's parentheses are still a call's: the byte before the `(` decides.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 533 functions /
308 goals**; `bootstrap/karatn.ps1` reports **75/75** with stage 0 at **379,392 B** (native) and
**499,183 B** (C route) and the fixpoint at **445,440 B**, identical from the pipe, from an argument,
from the compiler's own write and from the C route; `bootstrap/karatn/examples/parencast.krt` prints
`100.000 / 2400.000 / 10.000 0.000 / 1.500` from all three engines; `karatn` is 7,308 lines and 223
functions. Sixteen fixtures.

`gui-demo` is still compiled by `karatc` and not by `karatn`; the three layers in `12 § 8.25` stand.
What `karatn` refuses next is the runtime, by method name: `str.repeat`, `i64.to_string`,
`f64.to_fixed`, `arr.join`, and `[str]` array literals that `join` needs. Beyond them the refusals are
unchanged: `accel`/`compute` at `check 63`, `hello-os`/`net-service` at `check 60`, `physics` at
`check 93`, and the three `ui` crates by module name.
## Baseline, re-measured 2026-12-22, after "greater" stopped meaning "different"

`0.0 > 0.5` was `true` in an image. `>` handed the integer `setg` to the double path and `ucomisd`
leaves `sf` and `of` clear, so "greater" meant "not equal" and `<` meant "never"; the four relational
operators now use `seta`/`setae`/`setb`/`setbe`, the last two `and`ed with `setnp`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 533 functions /
308 goals**; `bootstrap/karatn.ps1` reports **78/78** with stage 0 at **380,416 B** (native) and
**500,207 B** (C route) and the fixpoint at **446,976 B**; `bootstrap/karatn/examples/f64cmp.krt` prints
the same six answers from all three engines; `karatn` is 7,336 lines. Seventeen fixtures.

Next, still by name: `str.repeat`, `i64.to_string`, `f64.to_fixed`, `arr.join`, `[str]` array literals
— the runtime methods `examples/cli-demo` and `vendor/cli` need before `karatn` can build them.
## Baseline, re-measured 2026-12-22, after four runtime methods and a label block that does not collide

`vendor/cli` is a table formatter; `examples/cli-demo` calls `.to_string()` on numbers, `.repeat(n)`
on strings and `.to_fixed(n)` on doubles. `karatn` refuses none of the three now: `rt_method` reads
the receiver's kind — `KIND_STR` for `repeat`, the length word for `to_string` — and each routine is
assembled in the image rather than written in a prelude, which would either move every diagnostic
byte offset or leave a user call site unable to see the definition.

The digits of `__i2s` live in the object being returned, and that is the load-bearing sentence. The
first version wrote them into its own frame and every image printed `[`, two NUL bytes, `]`: written
correctly, read as zero, a routine that writes to the stack and then calls the allocator being
something this backend cannot make a claim about. The runtime's label block moved to 20-39 and
100-109 with `LBL_FIRST` at 200, so no program label can share a number with a routine.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 540 functions /
310 goals**; `diff`/`shape`/`census` report **55 files / 107,357 tokens / 821 items / 572 functions /
9,681 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` **24/24** over 319,488 B of image;
`bootstrap/karatn.ps1` reports **81/81** with stage 0 at **412,672 B** (native, 229 functions) and the
fixpoint at **488,448 B**, identical from the pipe, from an argument, from the compiler's own file
write and from the C route (**526,321 B**); `bootstrap/karatn/examples/methods.krt` — 13 lines, zero,
`i64::MIN`, a negative, an empty repeat, a receiver reached through a call — is **10,752 B** of image
and **98 B** of output, the same from stage 0, stage 1, stage 2 and the interpreter. `karatn` is
**7,843 lines**, 229 functions, 101 goals. Eighteen fixtures.

Next, still by name (`12 § 8.34`): `for n in 2..=LIMIT`, `match` as a value, a `[str]` literal and
`.join(sep)` on it, `.to_string()` on a `bool`, and the alignment slots `{:<12}` / `{:>10}` / `{:>14}`.
`karatn` reads `vendor/cli` up to `classify`'s `match` today and stops with `check 21`.

## Baseline, re-measured 2026-12-23, after cli-demo compiled with no C and a `[str]` learned what it holds

`karatn vendor/cli/src/lib.krt examples/cli-demo/src/main.krt cli-demo.exe` writes an image with no
C compiler anywhere in the chain, and that image prints the 36 lines `karat run examples/cli-demo`
prints once the wall-clock columns are masked. Six shapes and one builtin got it there: `..=` (a
closed range breaks on `CC_G`; `CC_L` is the opposite question and made the body dead), `match` as a
value (`expr_match`, one compare per arm, `_` for the arm with no compare), a `str` constant
(`S_TCONST`, found by *text* — the offset version never found a name used twice), three runtime
routines emitted as assembly (`__pad`, `__b2s`, `__join`), `now_ms()` (`GetTickCount64`, the ninth
import, `ILT_SIZE` 80, `HN_SIZE` 132 — 130 was one byte short of the name and its NUL and every image
died at startup with `0xC0000139`), and `as` that narrows instead of relabelling.

Three bugs of the "prints a right-looking wrong answer" species: `print_slot` asked "boolean" before
"string", so `b.to_string()` — an object whatever `b` is — went to the word printer and every `false`
printed `true`; `as` recorded a width and emitted nothing (`300 as u8` printed 300); and
`(1 > 2).to_string()` printed `0` because the outermost bracket hid the comparison from `cmp_is_bool`.

A `[str]` is a kind now (`KIND_ARRSTR`): `stmt_let` records it for a literal whose first element is a
string, `operand_is_str` answers for `x[i]` when the slot carries it, `.join` accepts either array
kind, and `{}` on the array itself is the interpreter's `[a, bc, ]` through `__astr` (labels
133–141, two passes, one allocation). `{}` on a number array is refused by name — `check 99`, exit
65, no image, `examples/arrays-num.krt` — because `__i2s` per element and `, ` between them is a
composition this compiler does not have and one address is not an answer. Two more bugs came with
it: `mov rax, [rcx]` emitted with ModRM `0x00` (that is `[rax]`), and the routine called before the
stream handle was read, so `__astr`'s use of `rdx` left `WriteFile` with garbage and two lines
printed blank.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 549
functions / 316 goals**; `diff`/`shape`/`census` report **57 files / 115,298 tokens / 872 items / 585
functions / 10,475 statements / 0 mismatches**; `bootstrap/karatn.ps1` reports **88/88** with stage 0
at **473,088 B** and a self-compiled image of **564,736 B** from 8,800 lines of source; `karatn`
builds `bootstrap/karatc` as a **249,344 B** image with no C, and the C that compiler writes for its
own source is **134,450 B**, byte-identical from either route and reproduced by one `cc`.
## Baseline, re-measured 2026-12-23, after a number array learned to print

`{}` on a number array prints now, and so does `{}` on a `bytes`: `[0, 0, 0]`, `[1, -2, 300]`,
`[7, 8]` written straight into the slot, `[]`, and `[4 bytes]` — each one the interpreter's own
line, byte for byte. `__anum` (labels 142–150) is `__astr` with eight-byte elements through `__i2s`;
`KIND_BYTES` is the sixth kind and `__bshow` (151–153) writes the count and then ` bytes]`. `{}` on a
whole **struct** value is refused by name at `check 100` (`examples/struct-print.krt`): `karat run`
writes `P { x: 1, y: 2 }` and this compiler's struct carries no field names.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files, 550 functions,
316 goals**; `diff`/`shape`/`census` **58 files / 118,681 tokens / 891 items / 590 functions / 10,809
statements / 0 mismatches**; `bootstrap/karatn.ps1` **91/91** — `examples/arrays-num.krt` moved from
the refusal row into the byte-for-byte table and `examples/struct-print.krt` is the refusal row;
`karat native bootstrap/karatn` **498,688 B** (242 fn, 492,796 B of x86-64); that compiler writes
**599,040 B** from its own 9,180-line source, identical from the pipe, from an argument and from a
path it opens itself; `bootstrap/ladder.ps1` **7/7** — 311,623 B of C for `karatn`, one `cc -O2`,
599,040 B from both stages, `karatc` as machine code at 250,368 B writing the same 311,623 B of C.

Two bugs printed a wrong answer rather than dying, and both are one character wide: `__bshow` filled
from position zero, so the digits overwrote the `[`; and `__i2s` reads its argument in `rcx` while
`__bshow` left the count in `rax`, so the number that printed was a buffer address in decimal. The
third was a label number — 151 was already `LBL_BYTES`, the `bytes(n)` constructor — which is why the
label space is a list with names on it.

## Baseline, re-measured 2026-12-23, after `vendor/math` entered the direct backend

The library every example imports is inside `karatn`'s subset: `karatn vendor/math/src/lib.krt
examples/index/src/main.krt out.exe` compiles a two-file unit and prints `index`'s four lines, and
`examples/accel`'s first refusal moved out of `vendor/math` into its own `.parse()`. Four
suppressions, three of them in the parser. `#![no_std]` is a bracket, not a block — the first
attempt called `skip_block`, which skips the `struct Vec3` behind it. `scan_method` now skips
`-> T` and then each `req`/`ens` clause before `skip_block`, without which every method written
after `Vec3::scale` was missing from the method table and the failure surfaced one method later as
`check 64` on `length`'s `self.dot(self)`. A call that answers a struct may be followed by `.`:
`dist(a, b)` is `a.sub(b).length()` on one line and was `check 63`. And five float builtins —
`sqrt` (`sqrtsd`), `abs` (two shifts on a double, `sar`/`xor`/`sub` on an integer), `min`/`max`
(`minsd`/`maxsd`, or `cmp` + `cmov` when both are integers), `pow` (x87 `fyl2x`, `frndint`,
`f2xm1`, `fscale`) — with `is_f64_at` taught the same five names, because the *printer* asks it and
`sqrt(16.0)` used to print `92233720368547758.08`. `pow` is the one named deviation: the x87 unit
and libm's `powf` can differ in the last bit (`12 § 8.38`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 554
functions, 318 goals; `diff`/`shape`/`census` **59 files / 121,309 tokens / 896 items / 599
functions / 11,060 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks /
0 failures; `tests/native.ps1` **24/24** over 319,488 B of image; `tests/proofs.ps1 -Fuzz 30` 112
comparisons / 0 failures; `tests/bench.ps1` inside every ceiling; `bootstrap/selfhost.ps1` the C
fixpoint (`AC0C91F7E158B3EB`) and 4/4; `bootstrap/subset.ps1` 3/3 by `karatc`, 5/5 by
`karat build`, 4 refused by name; `bootstrap/gui.ps1` 14/14.

`bootstrap/karatn.ps1` **94/94** — `examples/math-shapes.krt` is the newest fixture: an inner
attribute, a clause-bearing method, one method calling another on `self`, `dist(a, b)` and all five
builtins, six lines from stages 0, 1 and 2 — with stage 0 at **517,120 B** (243 fn) and the fixpoint
at **620,544 B**, identical from the pipe, from an argument, from the compiler's own file write and
from the C route, and the `karatn`-built `karatc` writing the C the C-built one writes (2,044 B for
a fixture, 134,450 B for its own source).

`bootstrap/ladder.ps1` **7/7** — 396,487 B `karatc` → **322,739 B** of C for `karatn` → one
`cc -O2` → 413,287 B → a 620,544 B image → the same 620,544 B from the compiler that image is →
**250,368 B** `karatc` as machine code → the same 322,739 B of C out of it. `karatn` is 9,236 lines
and 243 functions. The two refusals left inside `examples/` are one construct each:
`accel`/`compute` stop on `str.parse()` and `physics` on `const G: f64 = 1.0;` (`12 § 8.26`).

## Baseline, re-measured 2026-12-23, after a string could say what number it names

`examples/accel` and `examples/compute` take their sizes from the command line, so the first thing
each does is `arg(1).parse()`; that method is lowered now (`LBL_PARSE`, 154–159: spaces, one `-`,
digits until a byte that is not one), and the accident it exposed is the interesting half.

`"42".parse()` printed `42` from `karat run` and exited `0xC0000005` from an image, because
`expr_is_str` — the function that tells `{}` what to print — judged a *piece of text* by the operand
it starts with, and the piece starts with a string literal. The slot printed an `i64` as an object
and dereferenced `7`. `rt_is_num` is the same scan `rt_is_str` already does with one name in it, and
`expr_is_str` asks it first: a method's answer is not its receiver's kind. The accelerator builtins
(`gpu_run`, `par_run`, `cores`) are refused by name at the call site now, in the same shape as the
`ui` refusal, instead of `cannot parse near byte 9408 (check 21)` (`12 § 8.39`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 556
functions, 319 goals; `diff`/`shape`/`census` **60 files / 122,731 tokens / 905 items / 602
functions / 11,199 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks /
0 failures (6 crates inside `karatc`'s subset, 9 refused by name); `tests/native.ps1` **24/24** over
319,488 B of image; `tests/proofs.ps1 -Fuzz 30` **10 crates / 112 comparisons / 0 failures**;
`tests/bench.ps1` inside every ceiling; `bootstrap/selfhost.ps1` the C fixpoint and 4/4;
`bootstrap/subset.ps1` 3/3 by `karatc`, 5/5 by `karat build`, 4 refused by name; `bootstrap/gui.ps1`
14/14.

`bootstrap/karatn.ps1` **97/97** — `examples/parse.krt` is the newest fixture, six numbers whose
expectation was taken from `karat run` first — with stage 0 at **528,384 B** (245 fn) and the
fixpoint at **634,368 B**, identical from the pipe, from an argument, from the compiler's own file
write and from the C route.

`bootstrap/ladder.ps1` **7/7** — one `cc -O2`, no Rust after stage 0: `karatc` writes **328,795 B**
of C for `karatn`, `cc` builds it, that compiler writes the same 634,368-byte image as the native
one, and `karatc` as machine code (**250,880 B**) writes the same C out of it. What is left inside
`examples/` is `physics` on `const G: f64 = 1.0;` (`12 § 8.26`), `http-demo` on a `.` past a call,
and the two service crates on their item shapes — each named in `12 § 8.38`–`§ 8.39` and in Pass 81.

## Baseline, re-measured 2026-12-23, after a named float constant and a negative immediate

`const G: f64 = 1.0;` folds in `karatn` now. A third constant region `S_FCONST` keeps
`(packed name, mantissa, fractional digits)`; `parse_const` fills it for a decimal initializer, a
read emits `emit_f64_const`, and `is_f64_at` answers for the name. The negative fixture found
`mov64` splitting an immediate with truncating division, so `-25` became `0x00000000FFFFFFE7` and
`-2.5` printed `429496727.10`; it extracts with mask and arithmetic shift as `mov_imm` already did.
Exponent notation stays a named `check 93`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 557 fn /
322 goals**; `diff` **61 files / 123,327 tokens / 0**, `shape` **912 items / 0**, `census`
**61 files / 604 functions / 11,257 statements / 0**; `tests/run.ps1` 6/6; `tests/native.ps1`
**24/24** (319,488 B); `tests/agree.ps1` **19 checks / 0 failures**; `bootstrap/selfhost.ps1` the C
fixpoint and 4/4. `bootstrap/karatn.ps1` **100/100** — `examples/fconst.krt` is the newest fixture,
six lines from `karat run` — with the Rust-direct stage 0 at **532,480 B** (246 fn / 113 goals,
9,754 lines), the C-route `karatn-c.exe` at **617,054 B**, and the fixpoint at **638,464 B**,
identical from the pipe, an argument, the compiler's own file write, the C route and
`bootstrap/ladder.ps1` (**7/7**, `karatc` machine code **250,880 B**). `physics` gets past `G` and
stops at `fn positions(bodies: [Body]) -> [Vec3]`: the `[` of an array-of-struct return type is not
skipped (`check 83`), after which `bodies[i].m` and a struct-valued `push` need struct strides — the
next delivery, named in `12 § 8.40` and Pass 82 (R82-06).

## Baseline, re-measured 2026-12-23, after array types parse in signatures

`fn positions(bodies: [Body]) -> [Vec3]` no longer fails at the body brace: `type_end`/`group_end`
skip a whole type annotation (references, `[T]`/tuple groups, `::` paths, balanced generics) at
`ret_kind`, function scan and method scan. This is the grammar boundary; address-element indexing
and struct `push` are the next row (`12 § 8.42`).

`check examples vendor bootstrap --deny-warnings` **20 crates / 22 files / 559 fn / 325 goals**;
`diff` **62 files / 123,778 tokens**, `shape` **917 items**, `census` **608 fn / 11,310
statements**, 0 mismatches; `bootstrap/karatn.ps1` **103/103** with `examples/arrtype.krt` newest
(`0` from both engines), Rust-direct stage 0 **535,040 B** (248 fn / 116 goals, 9,831 lines),
C route **617,663 B**, fixpoint **641,024 B**.
## Baseline, re-measured 2026-12-23, after a growable array learned its capacity word

`examples/physics` grows an array of struct addresses, and `push` had never been lowered: `.push`
fell through `rt_method_kind` as `check 63`. An array object is `[capacity][length][elements]` now
and the pointer every reader holds is still the length word, so `len`, `a[i]`, `a[i] = v`, a `for`
over the array and the E-0700 trap kept their encodings byte for byte; `zeros(n)` and `[...]` carry
one word more. `LBL_PUSH` (160–163) writes in place while `length < capacity` and otherwise grows to
`cap*2 + 4`, copies and appends; nothing is freed, because the arena is a bump allocator. `push` is
the only method whose receiver changes identity, so `rt_method` stores the answered pointer back
into the receiver's slot and leaves `0` in `rax` — unit, as in both full engines. The one bug is
worth the line it takes: the copy loop loaded the element with modrm `0x44` (`mov rax, …`) while the
next store wrote `rdx`, the fixture printed `0 1 2 3 104 105`, and `objdump -d -M intel` found the
`mov [rbp-0x30],rdx` beside it — `0x44` → `0x54` and the six-way-correct source became correct code.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 560
functions, 325 goals; `diff`/`shape`/`census` report **63 files / 125,176 tokens / 923 items (1
skipped form) / 610 functions / 11,452 statements / 0 mismatches**; `tests/run.ps1` 6/6;
`tests/native.ps1` **24/24** over 319,488 B of image (`push.krt` is the new fixture); `tests/agree.ps1`
**19 checks / 0 failures** — 6 crates within `karatc`'s subset, 9 refused by name; `bootstrap/selfhost.ps1`
the C fixpoint at **134,450 B** (`stage2.exe` 332,723 B) and 4/4; `bootstrap/karatn.ps1` **106/106**
with stage 0 at **545,280 B** (native, 249 fn, 540,203 B of x86-64, 117 strings) and the fixpoint at
**654,336 B**, identical from the pipe, from an argument, from the compiler's own `write_bytes`, from
the compiler built from that image, and from the C route (**626,463 B** of exe); `bootstrap/ladder.ps1`
**7/7** — to `karatc` as machine code at **250,880 B**, writing the same **338,673 B** of C as the
C-route compiler. `examples/physics` still stops at `bodies[i].p`: an index followed by a field needs
the element kind, which `[Body]` says in the source and the object does not carry yet.

## Baseline, re-measured 2026-12-23, after an array learned what its elements are

`examples/physics` reads a field of an array element and `examples/http-demo` reads a field of a
`split` part; both were `check 63`, "that is not a struct", because an array carried no element id.
`KIND_ARR_SD = 1000 + sd` carries it, from a declared parameter, a literal, a call whose return type
is `[T]`, or an element expression, and both crates now compile with no C anywhere and print the
interpreter's bytes: physics 19 lines over 100 RK4 steps, http-demo 32 lines of request table.
`{}` on an `f64` was `check 25` and is `LBL_F2SH`, a shortest-round-trip printer that appends `.0`
for an integral value below `1e15` because `fmt_float` in `interp.rs` does; two bugs under it were
found by fixtures — `LBL_F2S`'s digit buffer sat at `[rsp + 168]` and sixteen digits overwrote N and
the sign (`2.718281828459045` printed `.281828459045`), and `LBL_F2SH_DONE` took id 172, which
`LBL_TRIM` already had.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff`/`shape`/`census` **65 files / 133,343 tokens / 976 items / 625 functions / 12,248 statements /
0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures (6 crates inside
`karatc`'s subset, 9 refused by name); `tests/native.ps1` 24/24 over 319,488 B of image;
`tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons / 0 failures; `tests/bench.ps1` every kernel
inside its ceiling; `bootstrap/selfhost.ps1` the C fixpoint at **134,455 B** (`stage2.c == stage1.c`,
FNV-1a `A88F0B7B05407547`) and 4/4; `bootstrap/ladder.ps1` 7/7 — stage 2 436,354 B, stages 3 and 4
728,064 B, stage 5b 375,957 B.

`bootstrap/karatn.ps1` **116/116** — stage 0 at **604,672 B** (Rust-direct), the fixpoint at
**728,064 B** from the pipe, from an argument, from the compiler's own file write and from the C
route (664,975 B), and the two new checks are a whole crate each: physics and http-demo, compared
with `karat run` once wall-clock numbers are masked. `karatc` as machine code is 252,416 B and writes
the same 134,455 B of C as the C-route compiler. `bootstrap/subset.ps1` 3/3 by `karatc`, 5/5 by
`karat build`, 4 refused by name; `bootstrap/gui.ps1` 14/14. `karatc`'s function table was 1,280
words at five words a function and `karatn` declares 259, so the table ran into the const table and
`karatc` stopped at `index 6400 is out of bounds for length 6400`; the layout is `SYM 16 / SF 8208 /
FD 8720 / FN 10768 / CN 16912 / FT 18960 / CLS 18976 / NS 20512` (`12 § 8.43`).

## Baseline, re-measured 2026-12-23, v0.62 — the gate feeds the largest source

`bootstrap/karatn.ps1` is **116/116**: section 8 now compiles `karatn`'s own 259-function source with
the karatn-built `karatc` and requires the same **375,957 B** of C the C-built compiler writes,
beside the 2,044 B fixture and the 134,455 B self-source. The cc fixpoint still closes on
`karatc`'s own C (4/4). No compiler source changed in this delivery; `check`, `diff`, `shape`,
`census`, `native`, `proofs`, `agree`, `ladder`, `subset`, `selfhost`, `bench`, `gui` and `run` are
unchanged from the v0.61 green run (`f1b73b7`).
## Baseline, re-measured 2026-12-23, v0.63 — the second generation

`bootstrap/karatn.ps1` is **116/116**. Section 8b adds the last link of the no-C chain: `karatn`
(604,672 B, Rust-direct) compiles `bootstrap/karatc` into a 252,416 B image; that `karatc` writes
**375,957 B** of C for `karatn`, byte-identical to what the C-built `karatc` writes; `cc -O2` on it is
a `karatn` (436,354 B) that writes the same **728,064 B** image stage 0 writes. It takes 156 s
against stage 0's two — `karatc` emits the checks `karatn` proves away — so `CompileToPath` grew a
limit parameter. Everything else is the v0.61/v0.62 green run: `check` 20 crates / 22 files, run 6/6,
agree 19/0, diff 65 files / 133,343 tokens, shape 976 items, census 625 fn / 12,248 statements,
native 24/24, proofs 112/0, selfhost fixpoint 134,455 B 4/4, ladder 7/7, subset 3/3 + 5/5 + 4
refused, bench inside every ceiling, gui 14/14.
## Baseline, re-measured 2026-12-23, v0.64 — the C backend reaches `physics` and `http-demo`

`bootstrap/subset.ps1` is **5/5 + 3/3 + 4 refused**: `index`, `cli-demo`, `gui-demo`, `physics`
(three files, 20 lines including `max |dE/E| 1.46e-13`) and `http-demo` (two files, 33 lines) are
compiled by `bootstrap/karatc`, linked once by `cc`, run, and compared with `karat run`; `compute`,
`raytracer` and `accel` are built by the Rust `c` backend only; `hello-os`, `net-service`,
`gpu-kernel` and `gui-app` are refused by name. `karatc` writes 22,197 B of C for `physics`, 14,050 B
for `http-demo` and **137,796 B** for itself (was 134,455); `karatn` writes the same 375,957 B of C
for `karatn`'s own source, unchanged.

Type encoding: `TY_REF` is **100000** (it was 3000, which is `TY_ARR + TY_STRUCT`: an array of structs
tested as a reference). `&[T]` prints as the array. New lowerings in `karatc`: `push` (width from the
pushed value), a method receiver's tag through `print_pfx`, `self: &Self`, `&expr` of a temporary as
`&(T[1]){expr}[0]` (`&(T){expr}` is refused by gcc for a struct), inline `min`/`max`, libm `pow`,
`strstr`/`strncmp` for `contains`/`starts_with`, `krt_str_split`, and `abs` on an `f64` as `fabs`
with `abs`/`min`/`max` keeping their argument's type.

`tests/agree.ps1` is 19 checks / 0 failures (7 in the subset, 8 refused); a refusal now agrees when
both engines exit 65 and both say why, with the two sentences printed — one engine accepting what the
other refuses is still a failure. `bootstrap/selfhost.ps1` fixpoint **137,796 B**, FNV-1a
`C0B4A916B62FEB76`, stage 2 337,442 B, 4/4. `bootstrap/karatn.ps1` **116/116** (728,064 B).
`check` 20 crates / 22 files / 571 fn / 337 goals; `karatc` 3,928 lines / 118 fn / 62 goals;
diff 65 files / 134,018 tokens, shape 977 items, census 626 fn / 12,312 statements, all 0 mismatches;
`tests/run.ps1` 6/6; `tests/proofs.ps1 -Fuzz 30` 0 failures; `tests/native.ps1` 24/24; `ladder.ps1`
7/7; `bootstrap/gui.ps1` 14/14 (3/3 frames identical, 1,170,653 B); `tests/bench.ps1` inside every
ceiling. `12 § 8.44`, Pass 88.

## Baseline, re-measured 2026-12-23, v0.65: `raytracer` in the subset, and a brace in an image

Gate 13 is **6/6** — `examples/raytracer` joins `index`, `cli-demo`, `gui-demo`, `physics` and
`http-demo` — with 2/2 still built by the `c` backend alone (`compute`, `accel`) and 4 refused by
name. `karatc` writes 20,678 B of C for `raytracer`; the binary writes 379,621 B of P3 to stdout and
the same 100 lines `karat run` writes, the pixel data compared byte for byte.

What bought it: `learn()` refines an empty array literal's element type from the first `push` (an
empty literal is `[i64]` because it must have a type, and `let v = img[k]; v.x` emitted `(v).x` until
it stopped being one); and `on_draw` closures capture by slot — a file-scope `union krt_cap_u` over
every type a capture can have, one `static krt_cap_u krt_cap_<closure>_<k>` per possible capture (the
body's identifier count, an upper bound), a comma expression at the call site, and one local copy at
the top of the body. A written capture does not write back; a captured reference is refused by name
(`12 § 8.45`).

Then gate 11 found the second defect of the delivery: `karatc`'s own source writes
`print!(" }} krt_cap_u;")`, the C route halved the pair and the direct route did not, so `gui-demo`'s
C came out 12,593 B from one build of the compiler and 12,592 B from the other. `{{` and `}}` are one
brace each in `karat run` and were two in an image; the piece for an escaped brace is the first byte
of the pair now, one branch for both doublings, and `bootstrap/karatn/examples/braces.krt` prints
`a{b}c`, `{7}`, `{}`, `x } y {lit}`, `{{7}}` the same from stage 0, stage 1, stage 2 and the
interpreter (`12 § 8.46`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files, 579 functions,
348 goals**; `diff`/`shape`/`census` **58 files / 135,613 tokens / 976 items / 624 functions / 12,465
statements / 0 mismatches** — 58, not 65: all three now filter `\target\`, so a probe's leavings no
longer join the count (R89-06); `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures;
`tests/native.ps1` 24/24 over 319,488 B; `tests/proofs.ps1` 10 crates / 122 comparisons / 0 failures;
`bootstrap/selfhost.ps1` the C fixpoint at **146,998 B** (`stage2.c == stage1.c`, FNV-1a
`E15D6729239FE852`), stage 2 342,222 B, 4/4; `bootstrap/karatn.ps1` **119/119** with stage 0 at
**605,184 B** and the fixpoint at **729,088 B**, identical from the pipe, an argument, the compiler's
own file write and the C route (665,487 B of exe); `bootstrap/ladder.ps1` 7/7; `bootstrap/gui.ps1`
14/14; `tests/bench.ps1` inside every ceiling. `karatc` is 4,208 lines / 126 fn / 73 goals; `karatn` is
11,018 lines / 259 fn / 128 goals.

## Baseline, re-measured 2026-12-23, v0.66: the accelerator pair enters the subset

`karatc` lowers `par_run`, `gpu_run`, `cores()` and `gpu_device()`, so gate 13's second table —
crates the `c` backend builds and the compiler in `bootstrap/karatc` does not — is **empty** for the
first time: **8 of 12 example crates are compiled by `karatc` and print what `karat run` prints**, and
the other 4 are refused by name. `compute` matches with no mask at all; `accel` matches with its
`device` line masked on the row, because a binary reports the GPU it found and the evaluator reports
`none (interpreter)` (`12 § 8.47`). The one named deviation is the kernel itself: `gpu_run` hands the
runtime an empty program and the runtime's documented fallback runs the chunks on every core, so the
sum is the same integer `accel` has always demanded from all three of its engines.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 582
functions / 350 goals**; `diff`/`shape`/`census` **58 files / 136,160 tokens / 979 items / 627
functions / 12,511 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0
failures (9 crates inside `karatc`'s subset, 6 refused by name); `tests/native.ps1` 24/24 over
319,488 B of image; `tests/proofs.ps1` 10 crates / 122 comparisons / 0 failures; `bootstrap/gui.ps1`
14/14; `tests/bench.ps1` inside every ceiling; `bootstrap/subset.ps1` **8/8 by `karatc`, 0 by `karat
build`, 4 refused by name** — `karatc` writes 13,661 B of C for `compute` and 10,319 B for `accel`.

`bootstrap/selfhost.ps1` the C fixpoint at **149,493 B** (`stage2.c == stage1.c`, FNV-1a
`B3B099D52546DF60`), stage 2 343,812 B, 4/4; `bootstrap/karatn.ps1` **119/119** with stage 0 at
**605,184 B** and the fixpoint at **729,088 B**, identical from the pipe, an argument, the compiler's
own file write and the C route (665,487 B of exe), and `karatn`-built `karatc` at **278,528 B** of
image; `bootstrap/ladder.ps1` 7/7 — `karatc` 411,118 B on the C route, the same 149,493 B of C for
itself from the compiler built without C, and stage 5 writing `karatn`'s 376,588 B of C. `karatc` is
4,293 lines / 129 fn / 75 goals; `karatn` is 11,018 lines / 259 fn / 128 goals.

## Baseline, re-measured 2026-12-23, v0.67: `karatn` reaches `compute` and `accel`

The four names of `12 § 9` were the last thing `karatn` refused for a reason that was not grammar:
they need a thread pool and an OpenCL loader, and an image's runtime is instructions. The refusal was
right about the host and wrong about the requirement — the evaluator answers them sequentially, in a
program with no threads — so the decomposition is what got emitted: `cores()` through a tenth kernel32
import (`GetActiveProcessorCount`, `ILT_SIZE` 80 → 96, `HN_SIZE` 132 → 158, the new hint/name entry 26
bytes at offset 132); `par_run`/`gpu_run` as the same loop over `n` pieces, split by `chunk_bounds`'s
one-operand `imul` (a 128-bit `rdx:rax` product) and `idiv` on that pair, with `work` resolved by
`fn_find` to a direct `call rel32`; `gpu_device()` as an object the image builds (`none (karatn)`).
The deviation is on the row: pieces run one after another, and gate 9 masks the `device` line and the
three `ms` figures rather than the sum, because `12 § 9` requires the decomposition to belong to the
program and not to the machine.

One defect fell out, of R57-01's species: `{}` printed `gpu_device()` as `123404416`, the address of
the string object, because `operand_is_str` — the list `{}` consults to choose bytes over a number —
did not know the name. It knows it now.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 585 functions /
351 goals**; `diff`/`shape`/`census` **58 files / 137,635 tokens / 982 items / 630 functions / 12,629
statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures;
`tests/native.ps1` 23/23; `tests/proofs.ps1` 0 failures; `tests/bench.ps1` inside every ceiling;
`bootstrap/gui.ps1` 14/14; `bootstrap/selfhost.ps1` the C fixpoint and 4/4.

`bootstrap/karatn.ps1` **121/121** — the two new rows are `examples/compute` (byte for byte, no mask)
and `examples/accel` (one integer from three engines, `device` masked) — with stage 0 at **617,984 B**
through `karat native`, the fixpoint at **744,960 B** from the pipe, an argument, the compiler's own
`write_bytes` and the C route (`karatn-c.exe` **671,724 B**), and `karatc` writing **383,623 B** of C
for `karatn`; `bootstrap/ladder.ps1` **7/7** (stage 0b 228,352 B, stage 2 440,007 B). `karatn` is
11,194 lines / 262 functions / 129 goals.


## Baseline, re-measured 2026-12-24, after a whole struct learned to print

`{}` on a struct now answers the same sentence in all three engines. `karat run` and `karatn` and
`karat build` print `P { x: 1, y: 2 }`; `karatn` wrote the rendering in pieces straight to the
stream (`struct_render`, recursive through a field block, `check 100` past eight levels) so no
concatenation can put an address in the line, and the `c` backend grew one `krt_show_S_<n>` per
struct plus `krt_show_i64_arr`/`krt_show_f64_arr`/`krt_show_str_arr`/`krt_show_bytes`, reached from
`str_of`, so `{}`, `format!` and `{:<40}` all render. Two `ty_kind` answers were false — `[str]` and
`bytes` were both `KIND_ARR`, which printed element addresses in a field and a buffer's bytes where
the evaluator prints `[N bytes]` — and `{:?}` is the empty spec rather than `check 98`. The `c`
backend's `{}` on an integral `f64` was `1` where the evaluator's is `1.0`; `krt_f64_disp` is that
sentence in one place now, which moved `bootstrap/karatc/tests/t03-struct.expected` from `len2 25`
to `len2 25.0` — an expectation that had been pinning the wrong answer (rule 9).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 589 functions
/ 352 goals**; `diff`/`shape`/`census` **58 files / 138,679 tokens / 991 items / 634 functions /
12,722 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures
(9 crates inside `karatc`'s subset); `tests/native.ps1` 24/24 over 319,488 B; `tests/proofs.ps1
-Fuzz 30` 10 crates / 112 comparisons / 0 failures; `tests/bench.ps1` inside every ceiling;
`bootstrap/gui.ps1` 14/14; `bootstrap/selfhost.ps1` the C fixpoint at **149,493 B**, stage 2 at
343,812 B, FNV-1a `B3B099D52546DF60`, 4/4.

`bootstrap/karatn.ps1` **124/124** — `struct-print` is a byte-for-byte row now (eight lines: nested
blocks, `[i64]`, `[str]`, `{:?}`, `print!`), and a width on a struct is refused by name with
`check 98` — with stage 0 at **624,128 B** through `karat native` (266 fns, 619,177 B of x86-64, 127
strings), the fixpoint at **751,616 B** from the pipe, an argument, the compiler's own `write_bytes`
and the C route (`karatn-c.exe` **675,995 B**), and `karatc` writing **388,098 B** of C for
`karatn`; `bootstrap/ladder.ps1` **7/7** (stage 2 442,303 B, machine-code `karatc` 278,528 B).
`bootstrap/subset.ps1` 8/8 + 4 refused. `karatn` is 11,317 lines / 266 functions / 130 goals;
`karatc` 4,293 / 129 / 75; `tools/karat` 15,372 lines.

## Baseline, re-measured 2026-12-21, after the third engine learned to print a struct

`karatc` was the last engine still wrong about `{}` on a struct, and wrong in the way that costs a
reader most: exit 0, 603 bytes of C, no print anywhere in it, and `krt_put_i64(p_1, 0, 0)` where a
block was handed to an `int64_t`. It writes one `krt_show_S_<n>` per struct now — `krt_buf_*` pieces,
a nested block and an array one level down, literals added with their length counted at emission
time — and refuses by name the fields it cannot render (`Color`, `Rect`, a window handle, an array
whose element type has no renderer, a struct outside the table): one `eprintln!` naming the field,
`N error(s) — no C written`, exit 65. `put_tail`'s `str`-only test is `paren_ty`, and a width on a
struct prints the text unpadded, as `karat run` does.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 596
functions / 355 goals**; `diff`/`shape`/`census` **58 files / 140,107 tokens / 1,000 items / 641
functions / 12,875 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0
failures (9 crates inside `karatc`'s subset, 6 refused with a named error); `tests/native.ps1` 24/24
over 319,488 B of image; `tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons / 0 failures;
`tests/bench.ps1` inside every ceiling; `bootstrap/gui.ps1` 14/14; `bootstrap/subset.ps1` 8/8 + 4
refused by name.

`bootstrap/selfhost.ps1` the C fixpoint at **157,828 B** (`stage2.c == stage1.c`, FNV-1a
`C55417AFB415C650`), stage 2 at **348,250 B**, 4/4 — `t03-struct` is six lines now (a `Tag` inside a
`Row`, `[i64]`, `[str]`, `bytes`, `{:?}`, a width) and the text was taken from `karat run` before
either Karat compiler ran.

`bootstrap/karatn.ps1` **124/124** with stage 0 at 624,128 B, the fixpoint at **751,616 B** and
`karatn-c.exe` 675,995 B; `bootstrap/ladder.ps1` **7/7** — 416,995 B `karatc` → 388,098 B of C for
`karatn` → one `cc` → 442,303 B → a 751,616 B image → the same image again → `karatc` as machine code
at **238,080 B**, writing the same 388,098 B of C as the C-route compiler. `karatc` is 4,515 lines /
136 fn / 78 goals; `karatn` 11,317 lines / 266 fn.

## Baseline, re-measured 2026-12-21, after a sized literal became one token

`examples/gui-app` had never run on any engine, and v0.70 found four reasons. Its manifest named
`ui` as a path dependency, so every loader parsed `vendor/ui/src/lib.krt` and stopped at a tuple on
line 56 — the crate imports nothing now and says why (`12 § 8.23`). `Color::rgb_u24` and
`Color::gray` existed only in the evaluator, so `cgen` and `karatc` each gained the two constructors,
`krt_color_u24`/`krt_color_gray` in both platform branches, and two arity rows. `karatc`'s
`print_num` copied a literal's text and wrote `0xff5f57u32` as `0xff5f5732` — legal C, exit 0, a
frame of the right size in the wrong colours — and now stops at `u`/`U`/`i`/`I` in hex and `f`/`F` in
decimal (`12 § 8.51`). `karatn` refused any suffix (`check 32`) and learns the twelve names in
`skip_suffix`, called from both exits of `expr_term`; `tests/native/n25-sized` is the fixture.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 597
functions / 356 goals**; `diff`/`shape`/`census` **58 files / 140,532 tokens / 1,001 items / 642
functions / 12,911 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` **25/25**
over 323,584 B of image; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures;
`tests/bench.ps1` inside every ceiling; `tests/agree.ps1` 19 checks / 0 failures (10 crates inside
the subset); `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`stage2.c == stage1.c`,
FNV-1a `1DC04031E6BEE7B9`), stage 2 348,762 B, 4/4; `bootstrap/ladder.ps1` **7/7** — 417,507 B
`karatc` → 388,870 B of C for `karatn` → one `cc` → 442,866 B → a 753,664 B image → the same image
again → `karatc` as machine code at **292,352 B**, writing the same 388,870 B of C as the C-route
compiler.

`bootstrap/karatn.ps1` **124/124** with stage 0 at **625,664 B**, the fixpoint at **753,664 B** and
`karatn-c.exe` **676,558 B**; `karat native bootstrap/karatc` **240,640 B** (136 fns, 227,334 B of
x86-64, 459 strings) and `karat build bootstrap/karatc` 407 KB with 128 proved / 492 kept / 268 index
kept / 96 assumed; `bootstrap/karatc/krt_runtime.h` **1,663 lines / 63,370 B**. `bootstrap/gui.ps1`
**21/21** — its section 6 draws two `gui-app` frames from the evaluator, from the `c` backend and from
`karatc`, all three byte-identical at 1,015,813 B apiece — and `bootstrap/subset.ps1` **9/9 + 3
refused**: `gui-app` left the refusal table it had been in since v0.44, and the three that remain are
the language-level ones. `karatc` is 4,554 lines / 136 fn / 79 goals; `karatn` 11,343 lines / 267 fn.

## Baseline, re-measured 2026-12-24, after `contains` reached the no-C compiler

`karatn` compiles `str.contains(needle)` now. The evaluator and the `c` backend already had it and
the language specifies it (`docs/01`); the direct backend stopped at the call with `check 63`.
`emit_contains` is a leaf search over the two string objects (`rcx` hay, `rdx` needle; length in
the first word, bytes after it): empty needle true, over-long needle false, one outer start loop and
one inner byte compare. The seven fixed labels are 201–207 and `LBL_FIRST` moves 200 → 208. The
bool-method scanner `rt_is_starts_with` is `rt_is_bool_method` and matches both `starts_with` and
`contains`; dispatch reuses `rt_arg_call` with `LBL_CONTAINS`. `bootstrap/karatn/examples/strmeth.krt`
gained the two edge lines (`true false true`, `true false`), expected from `karat run` first; the
fixture prints 96 B. `ends_with`/`replace` were not added — the spec does not name them.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 598 fn /
356 goals** (`karatn` 268 fn / 130 goals); `diff`/`shape`/`census` **58 files / 141,358 tokens /
1,009 items / 643 functions / 12,986 statements / 0 mismatches** (one fn + seven label consts);
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 25/25 over
323,584 B; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1`
inside every ceiling; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`), stage 2 348,762 B, 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused;
`bootstrap/gui.ps1` 21/21. `bootstrap/karatn.ps1` **124/124** — stage 0 (`karat native
bootstrap/karatn`) **631,808 B**, the stage-1/stage-2 fixpoint **761,856 B**, `karatn-c.exe`
**681,731 B**, and the karatn-built `karatc` image unchanged at **292,352 B** writing the same
158,912 B of C; `bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc` → **392,145 B** of C for
`karatn` → one `cc` → **444,015 B** → a **761,856 B** image → the same image again, with `karatc`
as **292,352 B** of machine code writing the same 392,145 B of C. `karatn/src/main.krt` is
**11,428 lines**. Mechanism: `docs/12-backend.md § 8.52`; review Pass 95.

## Baseline, re-measured 2026-12-24, after `to_upper` closed the method table

`str.to_upper` was the last method `12 § 8`'s list named that `karatn` did not lower, while
`to_lower` sat a few hundred lines away. `emit_upper` is `emit_lower` with the range `97..122`
and the fold `+224` (`add al, 224` is `add al, -32` in a byte; there is `x_add8` and no
`x_sub8`). Labels 208–211, `LBL_FIRST` 208 → 212. A string-returning method is one `if` in the
dispatch plus one name in each of three scanners — `expr_is_str`'s two and `rt_is_str`'s one —
and all four gained the row together, because a method missing from a scanner compiles and prints
an address. `strmeth.krt` gained `MiXeD 42!` through `to_upper` and `to_lower` plus `""` (117 B of
output, expectation from `karat run` first). `docs/12 § 8.53`; review Pass 96.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 599 fn /
356 goals** (`karatn` 11,502 lines / 269 fn / 130 goals); `diff`/`shape`/`census` **58 files /
142,031 tokens / 1,014 items / 644 functions / 13,047 statements / 0 mismatches**; `tests/run.ps1`
6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 25/25 over 323,584 B;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` inside
every ceiling; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused; `bootstrap/gui.ps1` 21/21.
`bootstrap/karatn.ps1` **124/124** — stage 0 **636,928 B**, the fixpoint **768,512 B**, the C route
**685,365 B**; `bootstrap/ladder.ps1` **7/7** — **394,889 B** of C for `karatn`, a **445,086 B**
stage 2, and `karatc` as **292,352 B** of machine code writing that same C.

## Baseline, re-measured 2026-12-24, after an image wrote a PNG

`bootstrap/karatn/examples/png.krt` is the stored-deflate PNG writer in the subset: `put_be32`,
`crc32` bit by bit on `0xEDB88320`, `adler32`, `chunk` (the CRC computed in place over type+data
already written, so nothing is copied twice) and a `main` that lays out a 16×16 RGBA frame with
`r=16x, g=16y, b=16(x^y), a=255` — 1,040 raw bytes in five zlib chunks, 1,108 file bytes, a number
written down from the format before the compiler ran (rule 9) and matched on the first build. The
gate checks the file outside the compiler — every chunk CRC, the inflate, the Adler-32, all 1,040
pixels — so three engines agreeing on a wrong encoder would still fail.

One real defect came out of writing it. `let y = x >> 8;` printed `true` while
`fn half(x: i64) -> i64 { x >> 8 }` returned `4660`: `expr_shift` and its `48 D3 E0/F8` were right,
and `cmp_is_bool` was not — `(c == 60 || c == 62) && d != c` skipped the first `>` of a pair,
advanced one byte, and read the second `>` against the following space as a comparison, so the kind
of the `let` became bool. A pair now advances two bytes. `12 § 8.54`; review Pass 97.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 599 fn /
356 goals** (`karatn` **11,507 lines** / 269 fn / 130 goals); `diff`/`shape`/`census` **59 files /
143,047 tokens / 1,019 items / 649 functions / 13,142 statements / 0 mismatches**; `tests/run.ps1`
6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 25/25 over 323,584 B;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` inside
every ceiling; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused; `bootstrap/gui.ps1` 21/21.
`bootstrap/karatn.ps1` **129/129** — stage 0 **636,928 B**, the fixpoint **768,512 B**, the C route
**685,877 B**, `png.krt`'s image 19,456 B; `bootstrap/ladder.ps1` **7/7** — **395,013 B** of C for
`karatn`, a **445,598 B** stage 2, and `karatc` as **240,640 B** of machine code from `karat native`
or **292,352 B** from `karatn`, both writing that same C. `uses_ui` is unchanged; the drawing half
of `00 § Open` — the DIB, the font and the message loop — is what remains.

## Baseline, re-measured 2026-12-24, after `{:.2}` learned to round the exact value

`{:.2}` on `91.895` printed `91.89` from `karat run` and `91.90` from an image, and both were correct
about different numbers: the double is 91.89499999999999602…, multiplying it by 100 in `double`
lands on exactly 9189.5, and ties-to-even answers 9190. The print now scales in the x87, and it has
to set the control word first — a Windows process starts at `0x027F` (precision control = double), so
`FLD`/`FMUL`/`FISTP` alone still rounded at 53 bits; `x_fnstcw`/`x_fldcw` with `OR AX, 0x300` around
the scale, restored immediately because the control word is process state. Eight encoders
(`x_fld`, `x_fmul`, `x_fistp`, `x_fnstcw`, `x_fldcw`, `x_load16_ax`, `x_store16`, `x_or16_ax`) serve
two sites, `LBL_F2S` and `LBL_KFIX`, the first of which `to_fixed` calls. One bug on the way: `x_store`'s
`disp8` byte is unsigned, so scratch slot 160 became `[rbp+96]` and overwrote the caller's return
address (`0xC0000005` at a `ret` whose `[rsp]` was `10.0`); slots are 1..128 and `x_fld`'s doc says
so. `bootstrap/karatn/examples/fmt.krt` is 16 `println!` shapes, 303 bytes taken from `karat run`
first (`12 § 8.55`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, **607
functions**, 356 goals (`karatn` **277 fn** / 130 goals, **11,598 lines**); `diff`/`shape`/`census`
**60 files / 143,765 tokens / 1,029 items / 658 functions / 13,196 statements / 0 mismatches**;
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` **25/25** over
323,584 B; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1`
four kernels inside their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B**
(`stage2.c == stage1.c`, FNV-1a `1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused
by name; `bootstrap/gui.ps1` 21/21.

`bootstrap/karatn.ps1` **132/132** — stage 0 at **640,000 B** (native, 277 fn, 635,052 B of x86-64),
the fixpoint at **772,608 B** from the pipe, from an argument, from the compiler's own file write and
from the C route (**688,782 B** of exe), and the three new checks: `fmt.krt` the same image from
stages 0, 1 and 2 (16,896 B), a PE32+ with the console subsystem, and its 303 bytes byte for byte,
`[      ab] [ab      ] [91.89]` among them. `bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc` →
**397,198 B** of C for `karatn` → one `cc -O2` → 446,504 B → a 772,608 B image → the same 772,608 B
from the compiler that image is → 240,640 B `karatc` as machine code → the same 397,198 B of C out
of it.

## Baseline, re-measured 2026-12-24, after `to_fixed(0)` lost its point

The other half of the v0.74 printer story, found by one probe file of twenty shape assertions run
through both engines: `to_fixed(0)` on `0.5` printed `0.` from an image and `0` from `karat run`.
`LBL_F2S` wrote the point unconditionally and only then copied N fraction digits; `LBL_KFIX` had
tested N since it was written, which is how one call came to have two behaviours. `LBL_F2S_NODOT`
keeps the point out of the length, `LBL_F2S_NOPNT` out of the text, and the `{}` path is untouched
because its N == 0 branch only ever dropped a trailing point (`12 § 8.55`). The same probe leaves
three named gaps for the next delivery: `{:^5}` centre alignment, a method on a method's result
(`s.repeat(3).len()`), and a method on a float literal (`3.5.to_string()`) — all accepted by
`karat run`, all refused by an image with a byte offset.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, **607
functions**, 356 goals (`karatn` **277 fn** / 130 goals, **11,709 lines**); `diff`/`shape`/`census`
**60 files / 143,878 tokens / 1,031 items / 658 functions / 13,205 statements / 0 mismatches**;
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` **25/25** over
323,584 B; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1`
four kernels inside their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B**
(`stage2.c == stage1.c`, FNV-1a `1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused
by name; `bootstrap/gui.ps1` 21/21.

`bootstrap/karatn.ps1` **132/132** — stage 0 at **640,512 B** (native, 277 fn, 635,674 B of x86-64),
the fixpoint at **773,120 B** from the pipe, from an argument, from the compiler's own file write and
from the C route (**688,782 B** of exe), and `fmt.krt` (now 14 shapes, 322 bytes) the same image from
stages 0, 1 and 2 (17,408 B) printing `fixed0 [0] [2] [7]` byte for byte. `bootstrap/ladder.ps1`
**7/7** — 417,507 B `karatc` → **397,628 B** of C for `karatn` → one `cc -O2` → 446,504 B → a
773,120 B image → the same 773,120 B from the compiler that image is → 240,640 B `karatc` as machine
code → the same 397,628 B of C out of it.

## Baseline, re-measured 2026-12-24, after a method learned to answer with a kind

Three shapes a probe had named — `{:^5}`, `"ab".repeat(3).len()`, `3.5.to_string()` — are closed,
and a fourth fell out of the same fixture. `{:^w}` is `LBL_PAD` twice: `len + (w - len) / 2` with
the spaces in front, then `w` with them behind, which is Rust's odd byte going right. `rt_method_kind`
records what it produced in `S[S_MK]` (`KIND_STR` for `to_string`/`repeat`/`to_fixed`/`join`/`trim`/
`to_lower`/`to_upper`, `KIND_BOOL` for `starts_with`/`contains`, `KIND_ARRSTR` for `split`) and
`expr_prim` hands it to the next `.name(..)`, resetting it at every primary; `.len()` itself is one
load of the length word on a `str`, a `[i64]`, a `[str]`, a `[Struct]` and a `bytes`, and `rt_is_num`
names it too — without that half, `s.len()` on a string receiver printed an empty line. A double's
`to_string` is one call to `LBL_F2SH`. `rt_is_split` now skips a quoted run, so the `,` of
`split(",")` no longer decides that a binding is a `str`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 607 fn /
356 goals** (`karatn` 277 fn / 130 goals, **11,709 lines**); `diff`/`shape`/`census` **60 files /
144,507 tokens / 1,032 items / 658 functions / 13,274 statements / 0 mismatches**; `tests/run.ps1`
6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` **25/25** over 323,584 B;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` four kernels
inside their ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`stage2.c ==
stage1.c`, FNV-1a `1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused by name;
`bootstrap/gui.ps1` 21/21.

`bootstrap/karatn.ps1` **132/132** — stage 0 at **645,120 B** (native, 277 fn, 640,030 B of x86-64),
the fixpoint at **778,240 B** from the pipe, from an argument, from the compiler's own file write and
from the C route (**691,854 B** of exe), and `fmt.krt` (now 18 shapes, 2,072 bytes) the same image
from stages 0, 1 and 2 (19,968 B) printing `centre [  9  ] [  ab  ] [abcdef ] [ -12 ]` and
`split [3] [a-b-c]` among its 425 bytes. `bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc` →
**400,607 B** of C for `karatn` → one `cc -O2` → 447,579 B → a 778,240 B image → the same 778,240 B
from the compiler that image is → 292,352 B `karatc` as machine code → the same 400,607 B of C out
of it.

## Baseline, re-measured 2026-12-24, after a number array learned to join

`[3, 1, 2].push(9).join("")` printed `3129` from `karat run` and nothing from an image: `LBL_JOIN`
reads every element as a string object, so the number `3` became a length word and a load from
address 3. `LBL_JNUM` converts first (`zeros(n)`, one `I2S` per element, then `LBL_JOIN` on it) and
`rt_method_kind` picks it from the receiver's kind; `.join` on a `[str]` is unchanged. `(c + dd).len()`
was `check 63` because the `(` branch of `expr_prim0` never said what its piece answered — it says so
now through `has_plus` and `expr_is_str`, and `(5).len()` stays refused. Three labels carry the new
routine, so `LBL_FIRST` moved **212 → 215**.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 608
functions, 357 goals (`karatn` 278 fn / 131 goals / **11,812 lines**); `diff` **60 files / 145,258
tokens / 0**, `shape` **1,036 items / 0**, `census` **659 functions / 13,354 statements / 0**;
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures (10 crates inside `karatc`'s subset, 5
refused with a named error); `tests/native.ps1` **25/25** over 323,584 B of image;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `bootstrap/selfhost.ps1` the C
fixpoint at **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4 — unmoved, because this change is in
the direct backend and not in the C emitter; `bootstrap/karatn.ps1` **132/132** with stage 0 at
**650,240 B** (278 fn), the fixpoint at **784,896 B**, and the C route at **696,512 B**; the `fmt`
fixture is **20 shapes / 2,451 B** of source, a **21,504 B** image and **463 B** of output;
`bootstrap/ladder.ps1` **7/7** — `karatc` 417,507 B → **403,770 B** of C for `karatn` → one
`cc -O2` → 449,115 B → the **784,896 B** image → the same image from the compiler it is → `karatc`
as machine code at **292,864 B** → the same 403,770 B of C out of it; `bootstrap/subset.ps1` 9/9
crates compiled by `karatc` and identical to `karat run`, 3 refused by name; `bootstrap/gui.ps1`
21/21.
## Baseline, re-measured 2026-12-24, after a `[f64]` learned it held doubles

Twenty probe shapes found three disagreements and one oracle that agreed with the wrong side.
`[1.0, 2.5][0]` printed `4607182418800017408` from an image and `1.0` from `karat run`: the slot's
kind was the integer array kind. `KIND_ARR_F64` (7) is the element kind now — from a literal whose
first element is a double, from a declared `[f64]`, and from `let` — and `{}` / `.join` convert
through `LBL_AFBUF` (one `F2SH` per element) before `LBL_ASTR` or `LBL_JOIN`; three labels, so
`LBL_FIRST` moved **215 → 218**. `let mut a = [0; 3];` was `check 20`: `arr_repeat_count` scans for
a literal count at depth zero, `array_repeat` writes `zeros(n)` and one store per element. `1 =>
println!("one"),` was `check 70`: an arm body is a block or **one statement**, and that statement is
`one_stmt` — `compile_body`'s own dispatcher, extracted so a statement form is added once. The same
shapes found `.join` and `.len()` missing from the `c` backend's method table on `[T]`
(`krt_join_i64` / `krt_join_f64`, `(Ty::Arr(_), "len") => arr.n`), and the Karat statement census
counting an unbraced arm as no statement (`bootstrap/lexer/src/census.krt` now counts it the way
`StC::stmt` does) — that was the batch's only mismatch, and it is 0 again.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, **613
functions, 361 goals** (`karatn` 283 fn / 135 goals / **12,079 lines**); `diff` **61 files / 147,166
tokens**, `shape` **1,046 items**, `census` **665 fn / 13,543 statements**, all 0 mismatches;
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 25/25 over
323,584 B of image; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures;
`bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4 —
unmoved, because the C emitter was not touched; its runtime header was regenerated in the same
change, which is what gate 1 checks. `bootstrap/karatn.ps1` **135/135** — the thirtieth example
`arms.krt` is **13,312 B** of image and **39 B** of output from stages 0, 1 and 2 — with stage 0 at
**664,576 B** (283 fn), the fixpoint at **801,792 B** identical from the pipe, an argument, the
compiler's own `write_bytes` and the C route (**704,443 B** of exe). `bootstrap/ladder.ps1` **7/7** —
`karatc` 417,507 B → **412,496 B** of C for `karatn` → one `cc -O2` → 452,632 B → the **801,792 B**
image from stages 3 and 4 → `karatc` as machine code at **292,864 B** → the same 412,496 B of C out
of it; `bootstrap/subset.ps1` 9/9 crates compiled by `karatc` and identical to `karat run`, 3 refused
by name; `bootstrap/gui.ps1` 21/21.

## Baseline, re-measured 2026-12-24, after an empty literal learned what it holds

A `[]` is an integer array until a program says otherwise, and `push` is where it says so. Three
shapes disagreed with `karat run` and all three were silent or worse: `bs.push(P { x: 2.0 })` then
`bs[0].x` was `check 63` (the `.` on a number), `bs.push(2.0)` then `bs[0]` printed
`4611686018427387904`, and a chain that answers a struct and then a double
(`b[i].p.sub(&s[i].p).length()`) was bound as the struct and dereferenced the double's bits into an
access violation (`0xC0000005`) where the interpreter prints `0.000`. `push_kind` asks the argument's
text before `expr` moves and upgrades a slot that still carries the plain array kind — a declared
`[f64]` keeps its type, measured in both engines (`let mut a: [f64] = []; a.push(1.0)` prints
`1.0 2.5` from `karat run` and from an image); `expr_struct_kind` continues past the matching `)` of
a method whose answer is a struct; and `operand_is_str` gained the shape it did not have — an element
of a struct array followed by a `str` field, which printed `5368725640` where the interpreter prints
`ab` (`12 § 8.59`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 614
functions, 363 goals; `diff` **62 files / 147,908 tokens**, `shape` **1,051 items**, `census` **669
fn / 13,617 statements**, all 0 mismatches; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0
failures; `tests/native.ps1` 25/25 over 323,584 B of image; `tests/proofs.ps1 -Fuzz 30` 11 crates /
113 comparisons / 0 failures; `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/selfhost.ps1`
the C fixpoint at **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4 — unmoved, because the C emitter
was not touched and its runtime header was regenerated in the same change. `bootstrap/karatn.ps1`
**138/138** — the thirty-first example `arrels.krt` is **14,336 B** of image and **46 B** of output
from stages 0, 1 and 2 — with stage 0 at **668,160 B** (284 fn), the fixpoint at **805,376 B**
identical from the pipe, an argument, the compiler's own `write_bytes` and the C route (**705,467 B**
of exe). `karatn` compiles `bootstrap/karatc` into a **292,864 B** PE32+ and its C for `karatn` is
**416,069 B**. `bootstrap/ladder.ps1` **7/7** — `karatc` 417,507 B → **416,069 B** of C for
`karatn` → one `cc -O2` → 453,144 B → the **805,376 B** image from stages 3 and 4 → `karatc` as
machine code at **292,864 B** → the same 416,069 B of C out of it; its stage-0b rung is the Rust
direct backend at **240,640 B** writing the same C. `bootstrap/subset.ps1` 9/9 crates compiled by
`karatc` and identical to `karat run`, 3 refused by name; `bootstrap/gui.ps1` 21/21.

## Baseline, re-measured 2026-12-24, after a batch that found nothing to fix

No compiler code changed. Ten statement-and-expression shapes — both signs of `/` and `%`, unary
minus on a field and a call, an `if` body, two compound assignments, a nested loop with `continue`
outside and `break` inside, the four bit operators, the three escapes, `.len()` twice, a comparison
in a `let`, and `-1 as u8 as i64` — printed the interpreter's lines from an image byte for byte on
the first compile, and they are now `bootstrap/karatn/examples/ops.krt` (`12 § 8.60`).
`bootstrap/karatn.ps1` **141/141**; `diff` **63 files / 148,220 tokens**; `shape` **1,055 items**;
`census` **672 fn / 13,646 statements**, 0 mismatches; `karat check` 20 crates / 22 files / **614 fn /
363 goals** — a fixture lives beside a crate, so the census counts it and the check does not. Every
image size is where v0.79 left it: stage 0 **668,160 B**, the fixpoint **805,376 B**, the C route
**705,467 B**, `karatc` as machine code **292,864 B**, `selfhost` **158,912 B** / FNV-1a
`1DC04031E6BEE7B9`, `ladder` 7/7; `agree` 19/0, `native` 25/25 (323,584 B), `proofs` 11 crates /
113 comparisons, `subset` 9/9 + 3 refused, `gui` 21/21, `tests/run.ps1` 6/6, `tests/bench.ps1` inside
every ceiling.
## Baseline, re-measured 2026-12-24, after the import table became a table

`karatn`'s PE writer no longer describes its imports with numbers written down by hand. It has a
table — `imp_dll(idx)`, `imp_name(idx)`, `dll_file(d)` — and five prefix sums over it:
`obj_base() = (NDLL + 1) * 20`, `dll_ilt_off(d)`, `slot_off(idx)`, `hn_off(idx)`, `dll_name_off(d)`.
`OBJ_BASE`, `ILT_SIZE`, `HN_SIZE` and `DLL_SIZE` are gone as constants. Two measured facts: the old
table was two bytes wrong (`VirtualAlloc`'s entry needs 16 bytes and had 14, and only worked because
the next entry's hint 0 supplied the missing NUL), and the plan's `OBJ_BASE = 64` was wrong where
the arithmetic's 60 was right. `NDLL = 2` now: kernel32's ten, plus `user32!GetSystemMetrics`, the
first import in this tree from another DLL. `docs/00 § Open` records layer 1 as landed; layers 2
(ABI data, message loop), 3 (callback), 4 (canvas) and the DIB remain, and `gui-demo`, `gui-app`
and `raytracer` are still refused by module name with exit 65.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 627 fn /
369 goals**; `diff` **64 files / 148,362 tokens / 0 mismatches**; `shape` **1,068 items**; `census`
**686 fn / 13,687 statements**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures;
`tests/native.ps1` 25/25 over 323,584 B; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons /
0 failures; `tests/bench.ps1` four kernels inside every ceiling; `bootstrap/selfhost.ps1` the C
fixpoint at **158,912 B** (`1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused;
`bootstrap/gui.ps1` 21/21; `bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc`, **416,602 B** of C
for `karatn`, 452,281 B after one `cc -O2`, the 802,816 B image from stages 3 and 4, `karatc` as
machine code at 292,864 B.

`bootstrap/karatn.ps1` **148/148**: stage 0 **666,112 B** (297 fn, 661,033 B of x86-64, 134 strings),
the fixpoint **802,816 B** identical from the pipe, an argument, the compiler's own `write_bytes`
and the C route (**704,506 B** of exe), 33 output fixtures byte for byte, and section 4a — the import
table read out of `imports.krt`'s image: two descriptors and their terminator, both DLL names, eleven
hint/name entries in slot order, every ILT slot mirrored in the IAT, ordinal 0 and a NUL on each.
The image is 2,560 B smaller than v0.80's while the source is 13 functions larger, because thirty
hand-written emit calls in `build()` became three loops; `.text` is 795,136 B raw and `.rdata`
begins at 796,160.

## Baseline, re-measured 2026-12-24, after `.len()` became a method in the Rust direct backend

`12 § 8.62`. `karat native` had one branch for every method call — `a method call` — so `s.len()`
did not compile there while `len(s)` did, and the two `nm.len()` calls that went into
`bootstrap/karatn` during v0.81 had to be rewritten as `len(nm)`: the Karat-written compiler
accepting a form the Rust one refused, which is the inversion `12 § 8.25` names. `.len()` is now
`mov rax, [rax]` on a receiver whose declared type is `str`, `[i64]` or `bytes` (one length word in
front of the data, the same load the builtin lowers to), refused at the call site on an `i64`, and
every other method is refused *by name* (``the method `push` ``) instead of as "a method call".
Writing the fixture found the other half: `b.len()` on a `bytes` was refused by the `c` backend and
by the interpreter while `karatn` had answered it since v0.76 — so `cgen` gained
`(Ty::Bytes, "len") => krt_bytes_len(..)` and the interpreter a `Value::Bytes` arm, and
`tests/native/n26-strlen` puts a NUL in front of the buffer with `set_byte(b, 0, 0)` before asking,
so a `strlen` answer would be `0` where the count is `16`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 627 fn /
369 goals**; `diff` **64 files / 148,362 tokens / 0**; `shape` **1,068 items / 0**; `census` **686
fn / 13,687 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1` **19 checks / 0 failures**;
`tests/native.ps1` **26/26** over **328,704 B** of image (`n26-strlen` 5,120 B, 3 fns, 3,020 B of
x86-64, 19 strings); `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures;
`tests/bench.ps1` four kernels inside every ceiling; `bootstrap/selfhost.ps1` the C fixpoint at
**158,912 B** (`1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 + 3 refused;
`bootstrap/gui.ps1` 21/21; `bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc`, **416,602 B** of C
for `karatn`, 452,281 B after one `cc -O2`, the 802,816 B image from stages 3 and 4, `karatc` as
machine code at 292,864 B, and stage 0b at 240,640 B of machine code writing the same 416,602 B of
C.

`bootstrap/karatn.ps1` **148/148**: stage 0 **666,112 B** (297 fn, 661,033 B of x86-64, 134
strings), the fixpoint **802,816 B** identical from the pipe, an argument, the compiler's own
`write_bytes` and the C route (**704,506 B** of exe). The images did not move at all: `.len()` cost
nothing anywhere it was not used, which is what an added arm of a match is supposed to cost.
`tools/karat/src/native.rs` is 3,347 lines and `interp.rs` 1,613; `11 § 2`'s file-size table
and this file's repo map are re-measured in the same change (`07` Pass 106, R106-05).
## Baseline, re-measured 2026-12-24, after `ui` learned to answer by name

`ui` used to be refused as a module, in one sentence, by both compilers written in Karat. It is
read as an import now and each of its names is answered: `Color` and `Rect` are lowered — `ui_prelude`
prepends the twenty-four lines those four items would have been, `Color::rgb` truncating with
`r & 255` — and `App`, `Canvas`, `Exit`, `use ui;`, `ui::*` and `Color::WHITE` in code are refused
with a sentence that names them (`12 § 8.63`). A name in a comment is documentation: the scan skips
`//`, `/* */` and string literals, the mistake v0.43 made once (`07` R67-08). The Rust direct
backend still refuses `ui` whole, and `§ 8.63` says why — it refuses a struct parameter and an `impl`
associated function on their own, which is what the prelude needs, so the change was reverted rather
than half-shipped (`07` R107-08).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files / 632 fn /
377 goals**; `diff` **65 files / 149,585 tokens / 0**; `shape` **1,075 items / 1 skip / 0**; `census`
**65 files / 693 fn / 13,813 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1` **19 checks /
0 failures**; `tests/native.ps1` **26/26** over **328,704 B** of image; `tests/proofs.ps1 -Fuzz 30`
11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` four kernels inside every ceiling;
`bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`1DC04031E6BEE7B9`) and 4/4;
`bootstrap/subset.ps1` 9/9 + 3 refused; `bootstrap/gui.ps1` 21/21.

`bootstrap/karatn.ps1` **155/155** — stage 0 **673,792 B** (302 fn, 667,963 B of x86-64, 164
strings), the fixpoint **811,520 B** identical from the pipe, an argument, the compiler's own
`write_bytes` and the C route (**707,063 B** of exe), and the thirty-fourth fixture
`examples/ui-types.krt` at 15,872 B printing `118 B` from three stages.

`bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc`, **423,169 B** of C for `karatn`,
**454,963 B** after one `cc -O2`, the 811,520 B image from stages 3 and 4, `karatc` as machine code at
292,864 B, and stage 0b at 240,640 B of machine code writing the same 423,169 B of C.

## Baseline, re-measured 2026-12-25, after a value with no slot became a receiver

`§ 8.65` recorded the gap its probe found and `§ 8.66` closed it: `Body { n: 4 }.twice()` is `8` in
`karat run`, in `karat build` and now in an image. A literal's block is already in `rax`, so what
was missing was a kind, and the primary says it — `expr_struct_new` and `expr_assoc` end with
`S[S_MK] = KIND_STRUCT + sd` / `fn_ret_kind`, and the postfix loop hands a struct kind to
`expr_member`. The other face is the binding: `expr_struct_kind` read the literal and stopped,
which made `let b = Body { n: 4 }.twice()` a struct and `{}` walk `8` as a block address; `chain_kind`
now walks `.field`/`.method(..)` hops and answers what the chain ends on, skipping string bodies
while it steps over a literal's `}`. `S[S_MK]` is not written inside `expr_member`: one scratch word
shared with argument parsing made `len(p.v).to_string()` announce the argument's kind as the
receiver's, and two fixtures failed until the write was removed.

Still refused by number: a number-answering method followed by `.to_string()` in a chain that
starts at a literal (`check 55`), because `rt_is_str` stops at a `{` and a printer that guessed
would write the string's address.

Four engines, one table: `check` 0 over **20 crates / 22 files**, 634 functions, 380 goals;
`diff`/`shape`/`census` **68 files / 151,475 tokens / 1,092 items / 703 functions / 13,971
statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures;
`tests/native.ps1` 26/26 over 328,704 B of image; `tests/proofs.ps1` 11 crates / 113 comparisons /
0 failures; `tests/bench.ps1` both engines agree inside every ceiling; `bootstrap/selfhost.ps1`
the C fixpoint at **158,912 B** (`stage2.c == stage1.c`, FNV-1a `1DC04031E6BEE7B9`) and 4/4;
`bootstrap/subset.ps1` 9/9 by `karatc` and identical to `karat run`, 3 refused by name;
`bootstrap/gui.ps1` 21/21 (3/3 frames, 1,170,653 B of PNG, 379,621 B of P3).

`bootstrap/karatn.ps1` **166/166** — the new fixture is `examples/literal-receiver.krt`, 13,312 B of
image and 15 B of output, with a `}` inside a string field on purpose — with stage 0 at **684,544 B**
(304 fn, 678,558 B of x86-64, 166 strings) and the fixpoint at **822,272 B**, identical from the
pipe, from an argument, from the compiler's own file write and from the C route (**710,697 B**).
`bootstrap/ladder.ps1` **7/7** — 417,507 B `karatc` → **431,732 B** of C → one `cc -O2` → 457,638 B
→ an 822,272 B image → the same 822,272 B from the compiler that image is → `karatc` as machine
code at 292,864 B → the same 431,732 B of C out of it; the rung before the `cc`, `karat native
bootstrap/karatc`, is still 240,640 B and writes that same C.
## Baseline, re-measured 2026-12-25, after the import table named every DLL the window needs

`§ 8.61` made the imports a table and left the third file out; `12 § 8.67` puts it in. `NDLL` is 3
and `NIMP` 30 — `kernel32.dll` 10 rows, `user32.dll` 1, `gdi32.dll` 19, in the order
`tools/karat/src/ui.rs` declares them — and every descriptor, block size and terminator is still a
prefix sum over those rows, so an image now carries an 80-byte import directory. Nothing calls a
`gdi32` slot yet: the `Canvas` the demo draws through is a value type whose methods are Rust in
`karat run`, `App::on_draw` takes a closure, and a window needs `RegisterClassExW` with a callback
address and a message loop. The rows are the prerequisite. One lesson came with them: dropping the
`idx == 9` row sent `GetActiveProcessorCount` to the fallback `"SetTextAlign"` — a real export of
the wrong DLL — and the image compiled, passed the structure check and died in the loader
(`0xC0000139`, `STATUS_ENTRYPOINT_NOT_FOUND`).

Four engines, one table: `check` 0 over **20 crates / 22 files**, 634 functions, 380 goals;
`diff`/`shape`/`census` **68 files / 151,475 tokens / 1,092 items / 703 functions / 13,971
statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures;
`tests/native.ps1` 26/26, 328,704 B of image; `tests/proofs.ps1` 11 crates / 113 comparisons / 0
failures; `tests/bench.ps1` both engines agree inside every ceiling; `bootstrap/selfhost.ps1`
**158,912 B** of C (FNV-1a `1DC04031E6BEE7B9`) and 4/4; `bootstrap/subset.ps1` 9/9 and 3 refused by
name; `bootstrap/gui.ps1` 21/21.

`bootstrap/karatn.ps1` **166/166**: stage 0 **686,080 B** (679,756 B of x86-64, 186 strings), the fixpoint
**825,344 B** identical from the pipe, an argument, the compiler's own `write_bytes` and the C route
(**711,773 B** of exe), and section 4a — the import table read out of `imports.krt`'s image: **80 B**,
three descriptors and their terminator, three DLL names, **thirty** hint/name entries in slot order,
every ILT slot mirrored in the IAT, ordinal 0 and a NUL on each. `bootstrap/ladder.ps1` **7/7**:
**7/7** — 417,507 B `karatc` → **433,265 B** of C → one `cc -O2` → 458,662 B → an 825,344 B image →
the same 825,344 B from the compiler that image is → `karatc` as machine code at 293,376 B → the
same 433,265 B of C out of it.

## Baseline, re-measured 2026-12-25, after an image drew a frame and opened a window of its own

The last `00 § Open` item closed: `bootstrap/karatn` compiles `examples/gui-demo` — the crate that
draws — into a **69,120 B** PE32+ with no C anywhere, and the image draws the same 780×500 frames
`karat run` draws and opens a window from its own window procedure (`12 § 8.68`). The prelude is
**Karat source**: `ui_prelude()` returns 779 lines — the `BITMAPINFOHEADER`, `__surface`,
`impl Canvas`, `__txt`, the stored-deflate PNG writer, `__wndproc`, `__window` — prepended to the
crate, so a `Canvas` method is compiled by the same path as the crate's own methods. Four compiler
gaps closed with it: `FIX_GCON` and a 512-word global constant area (a crate-level struct constant
used to live in `main`'s frame and no other function could name it), `FIX_ABSL` with
`__caddr(name)` (a label's address as an `imm64`, for `WNDCLASSEXW.lpfnWndProc`), `__pokeq` (the
eight-byte store: `__poke` writes a dword and the first bridge truncated the callback's address, so
`CreateWindowExW` died with `0xC000041D` inside the API), and `sin`/`cos` on `is_f64_at` with
`ucrtbase` slots 52/53 rather than x87 `fsin`. `ui_rewrite`'s scan now skips line comments, nested
block comments and string bodies, because the compiler's own source contains the literal
`.on_draw(` and the first version cut a hole in itself (`check 20`, byte 521,230).

It also found a quadratic going back to the first C runtime: `krt_byte_at` called `strlen` per read,
so the C route compiling `karatn`'s own 500 KB source never finished — in v0.87 either. One cached
`(pointer, length)` pair (immutable strings, an arena that never frees) took it to **48.3 s,
969,728 bytes**, and those bytes are the image `karatn` writes.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 638
functions, 383 goals; `tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures (10 crates
within `karatc`'s subset, 5 refused by name); `diff`/`shape`/`census` **68 files / 158,934 tokens /
1,102 items / 707 functions / 15,062 statements / 0 mismatches** (1 declaration form outside the
census); `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`stage2.c == stage1.c`, FNV-1a
`1DC04031E6BEE7B9`), stage 2 352,440 B, 4/4; `tests/native.ps1` **26/26** over 328,704 B of image;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` both
engines agree inside every ceiling; `bootstrap/subset.ps1` 9/9 compiled and identical to `karat
run`, 3 refused by name; `bootstrap/gui.ps1` 21/21; `bootstrap/karatn.ps1` **168/168** — stage 0
**756,224 B** (308 fn, 724,382 B of x86-64, 711 strings), the fixpoint **969,728 B** identical from
the pipe, an argument, the compiler's own `write_bytes` and the C route (**779,950 B** of exe), the
import section reading **100 B** of directory with four descriptors, a 20-byte terminator, four DLL
names and **54** mirrored slots, the `ui` import shapes now *compiling* instead of refused, and
section 20 — `gui-demo` identical from stages 0, 1 and 2, eight `--shot` frames of 1,170,653 B
byte-identical to `karat run`'s, and an image that opens a window, runs two frames, closes its
message loop and exits 0 with an empty stderr. `bootstrap/ladder.ps1` **7/7**: 421,699 B `karatc` →
**494,201 B** of C for `karatn` → one `cc -O2` → 522,805 B → a 969,728 B image → the same 969,728 B
from the compiler that image is → `karatc` as machine code at 339,456 B → the same 494,201 B of C
out of it.

## Baseline, re-measured 2026-12-25, after the window learned to wait for its close box

`karat run examples/gui-demo` with no `--frames` keeps the window until it is closed; `ui.rs`
says why in one line (`RunOpts.frames: Option<u64>`, whose `None` is "until the window is
closed"). The `karatn`-built image drew one frame and returned, so a double-click gave a flash —
the same program answering a different question on the two engines (rule 14). `__run_body` now
passes `__flagnum("--frames", 0)` and `total <= 0` means no budget; the loop is `while quit == 0 …
decreases { 2147483647 - f }` with the budget applied after the draw, which is a termination
variant and not a frame ceiling (`12 § 8.68`, rule 10). Gate 10 runs the image with no arguments,
waits 3 s and requires it to still be alive, then ends it — a gate cannot press the close box.

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**, 638
functions; `diff` **68 files / 158,946 tokens / 0 mismatches**; `shape` **1,102 items / 1 skipped
form / 0**; `census` **707 functions / 15,064 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1`
19 checks / 0 failures; `tests/native.ps1` 26/26 over 328,704 B of image;
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/bench.ps1` both
engines agree inside every ceiling; `bootstrap/subset.ps1` 9/9 compiled and identical to `karat
run`, 3 refused by name; `bootstrap/gui.ps1` 21/21; `bootstrap/selfhost.ps1` the C fixpoint at
**158,912 B** and 4/4; `bootstrap/karatn.ps1` **169/169** — stage 0 **756,224 B** (308 fn, 724,440 B
of x86-64, 713 strings), the fixpoint **970,752 B** identical from the pipe, an argument, the
compiler's own `write_bytes` and the C route (**780,462 B** of exe), the import section reading
**100 B** of directory with four descriptors, a 20-byte terminator, four DLL names and **54**
mirrored slots, section 20 — `gui-demo` identical from stages 0, 1 and 2 (**69,632 B**), eight
`--shot` frames of 1,170,653 B byte-identical to `karat run`'s, `--frames 2` drawing two and
exiting 0 with an empty stderr, and a window that is **still open after 3 s** when no budget is
named. `bootstrap/ladder.ps1` **7/7**: 421,699 B `karatc` → **494,502 B** of C for `karatn` → one
`cc -O2` → 523,317 B → a 970,752 B image → the same 970,752 B from the compiler that image is →
`karatc` as machine code at 339,456 B → the same 494,502 B of C out of it.

## Baseline, re-measured 2026-12-25, after a collection learned to empty itself

`a.clear()` is the length word of `[capacity][length][elements]` and nothing else: the capacity at
`[ptr-8]` stays, so a program that fills one array per frame or per request allocates once
(`12 § 8.69`). `examples/clear.krt` reads back through the *same* buffer after the clear — a
lowering that allocated would fail the gate. `pop` stays refused by name on purpose: the evaluator
answers unit for an empty `pop` and an image has no unit kind (`12 § 8.69`, `00 § Path to
applications and an OS` rung A), and that roadmap is now a section of `docs/00`: six rungs —
collections, text, files, sockets, threads, freestanding — with today's measured state and the
exit criterion for each.

`check` exits 0 over **20 crates / 22 files**; `diff` **69 files / 159,281 tokens / 0**; `shape`
**1,103 items / 1 skipped form / 0**; `census` **708 functions / 15,098 statements / 0**;
`tests/run.ps1` 6/6; `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 26/26 over
328,704 B; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0; `tests/bench.ps1` inside
every ceiling; `bootstrap/subset.ps1` 9/9 + 3 refused; `bootstrap/gui.ps1` 21/21;
`bootstrap/selfhost.ps1` the C fixpoint at 158,912 B and 4/4; `bootstrap/karatn.ps1` **172/172** —
stage 0 **757,760 B** (308 fn, 725,699 B of x86-64, 714 strings), the fixpoint **972,288 B**
identical from the pipe, an argument, the compiler's own write and the C route (**781,486 B** of
exe), 38 listed fixtures from stages 0, 1 and 2 (the newest is `clear`), `gui-demo` 69,632 B and
eight `--shot` frames byte-identical to `karat run`'s, a window that stays open with no
`--frames`; `bootstrap/ladder.ps1` **7/7**: 421,699 B `karatc` → **495,216 B** of C for `karatn` →
one `cc -O2` → 523,829 B → a 972,288 B image → the same 972,288 B from the compiler that image is
→ `karatc` as machine code at 339,456 B → the same 495,216 B of C out of it.
### v0.91 — an image that asks the loader for nothing

`karatn --bare` writes the first image in this repository with **no import directory**: RVA 0,
size 0, no `kernel32`/`user32`/`gdi32`/`ucrtbase` name in the file, no runtime routines, and
`main`'s value as the process status through `NtTerminateProcess(0, status)` (`0x2C`) — because an
image that only returned stayed alive here with four threads waiting. `examples/bare.krt` is
5,632 B and exits **4950**; a bare print is refused by name, and a bare program takes no `ui`
prelude (`12 § 8.70`).

Measured: stage 0 **761,344 B** (309 fn); fixpoint **978,432 B** from 14,103 lines, byte-identical
from the pipe, an argument and a self-written file; `karat build` route `karatn-c.exe` **783,210 B**;
`karatc` as machine code still **339,456 B**; `gui-demo` 69,632 B and its eight `--shot` frames
byte-identical to `karat run`; `bootstrap/karatn.ps1` **175/175**. Not re-measured in this version:
`ladder`'s C size for `karatn` (495,216 B at v0.90 — it moves with the source) and the other
thirteen gates, which the change does not touch.
### v0.92 — the fifth DLL

`ws2_32.dll` is the fifth DLL in the import table: `NWSA = 8`, slots **54–61** (`WSAStartup`,
`socket`, `bind`, `listen`, `accept`, `recv`, `send`, `closesocket`), no slot renumbered, nothing
added to `build` — every offset is a prefix sum over `imp_name` (`12 § 8.71`). **Nothing calls them
yet**; `vendor/net` is still stubs and `http-demo` still stops at the socket.

Measured: stage 0 **762,368 B** (309 fn, 725 strings); fixpoint **979,456 B** from 14,140 lines,
byte-identical from the pipe and from an argument; `karat build` route **783,751 B**; `karatc`'s C
for `karatn` **498,534 B**; `gui-demo` 69,632 B and eight `--shot` frames byte-identical to
`karat run`; `bootstrap/karatn.ps1` **175/175** (descriptors 120 B, sixty-two hint/name rows).
v0.93 — the socket table is ten calls, and the two it was missing were `connect` (a client) and
`inet_pton` (an address, IPv4 or IPv6). `imp_name`'s tail was renumbered in one pass — 54
`WSAStartup`, 55 `socket`, 56 `connect`, 57 `bind`, 58 `listen`, 59 `accept`, 60 `recv`, 61
`send`, 62 `closesocket`, 63 `inet_pton` — with `NWSA = 10`, `NIMP = 64`; nothing called the
eight earlier slots yet, so no fixup moved and `build` was untouched again.

Measured: stage 0 **762,368 B** (309 fn, 727 strings); fixpoint **979,968 B** from 14,146 lines,
byte-identical from the pipe and from an argument; `karat build` route **783,751 B**; `karatc`'s
C for `karatn` **498,534 B**; `gui-demo` 70,144 B and eight `--shot` frames byte-identical to
`karat run`; `bootstrap/karatn.ps1` **175/175** (descriptors 120 B, sixty-four hint/name rows).
v0.94 — the socket table has a caller. `__ws(call, a, b, c, d)` takes a literal slot (0..9 →
`54 + call`), four arguments in `rcx`/`rdx`/`r8`/`r9`, and answers `rax`; the arguments are parked
above the shadow space and loaded at the call, the order a user call uses. `examples/net.krt`
starts WinSock, opens an `AF_INET` stream socket and closes it, printing `0 1` from a 59,392 B
image; `bind` and the loopback gate are still ahead, with `inet_pton` for the IPv4 and IPv6
addresses both.

Measured: stage 0 **766,976 B** (309 fn, 728 strings); fixpoint **985,600 B** from 14,221 lines,
byte-identical from the pipe, an argument and the C route (**786,823 B**); `gui-demo` 70,144 B,
eight `--shot` frames byte-identical to `karat run`; `bootstrap/karatn.ps1` **178/178**.
v0.95 — rung D's conversation. `net-srv.krt`/`net-cli.krt` and `net6-srv.krt`/`net6-cli.krt`
bind, listen, accept and connect over 127.0.0.1 and over `::1` (`AF_INET6` 23, 28-byte
`sockaddr_in6`, address at `[8..23]`), exchange the five bytes of `KARAT` and print
`srv 0 0 0 5 5 1` / `cli 0 5 5 1`; gate 10 starts the server, runs the client and compares both
lines, twice.

**A buffer handed to Win32 is `__bptr(obj, 0)`, never `obj`** — a `bytes` value points at an
object with a header, so passing the object makes `bind` refuse the address while `WSAStartup`
answers 0 and writes over that header.

Measured: `bootstrap/karatn.ps1` **180/180**; fixture images 59,392 B (`net`), 61,952 B
(`net-srv`, `net6-srv`), 60,928 B (`net-cli`, `net6-cli`); compiler unchanged — stage 0
766,976 B, fixpoint 985,600 B from 14,221 lines; `gui-demo` 70,144 B, frames byte-identical.
v0.96 — a protocol on loopback. `http-srv.krt` accepts three connections in one loop, reads each
request until `\r\n\r\n`, decides a status by comparing the path bytes (`/health` 200, `/echo` 201,
else 404) and sends the response as text; `http-cli.krt` takes the path from `arg(0)` and prints the
status parsed from bytes 9–11 of the answer. Gate 10 asserts a 37-byte request answered with 86,
95 and 101 bytes — the sizes the wire arithmetic gives, not the ones a run printed.

`examples/http-demo` and `docs/09 § net` no longer say a socket cannot exist; `vendor/net`'s header
says why its `Conn` bodies are still stubs (the interpreter has no `__ws`).

Measured: `bootstrap/karatn.ps1` **181/181**; `http-srv.exe` 68,096 B, `http-cli.exe` 62,464 B;
compiler unchanged — stage 0 766,976 B, fixpoint 985,600 B from 14,221 lines.
v0.97 — the address comes from text. `inet_pton` (slot 63) now has its caller: the four socket
fixtures copy `"127.0.0.1"` / `"::1"` into a NUL-terminated `bytes` through `byte_at` (which reads a
`str`) and let the API fill `[4..7]` / `[8..23]`. Their lines became `srv 1 0 0 0 5 5 1` /
`cli 1 0 5 5 1` and `srv6 1 0 0 0 5 5 1` / `cli6 1 0 5 5 1`, and gate 10 adds a probe asserting that
`256.0.0.1` answers 0 and `127.0.0.1` answers 1.

Measured: `bootstrap/karatn.ps1` **182/182**; `net-srv`/`net6-srv` 62,976 B, `net-cli`/`net6-cli`
61,440 B; compiler unchanged — stage 0 766,976 B, fixpoint 985,600 B from 14,221 lines.
v0.98 — a second stack. The table gains a sixth descriptor that names `kernel32.dll` again, so
slots 64 `CreateThread` and 65 `WaitForSingleObject` leave 0–63 where they were; the object base
moves 120 → 140 by the prefix sum, and gate 10 asserts 140 B of descriptors and 66 hint/name rows.
`__th0(start, param)` and `__th1(h)` emit the six- and two-argument forms (`sub rsp, 160` with the
last two arguments at `[rsp+32]` and `[rsp+40]`, `INFINITE` in `rdx`), and `examples/thread.krt`
proves a second stack by order instead of timing: it reads 0 through a shut gate, opens it, joins,
and reads 50.

Measured: `bootstrap/karatn.ps1` **185/185**; `thread.exe` 59,392 B; stage 0 773,120 B (309
functions), fixpoint 993,280 B from 14,345 lines; the `c` route 792,967 B.

v0.99 — the arena takes a lock. The bump pointer in `.rdata`'s front words is now behind a spinlock
in the import table's spare terminator word (`(NDLL + 1) * 20 - 16`, byte 124 at six descriptors):
`mov eax, 1; xchg eax, [rcx + 124]; test eax, eax; jne back` takes it, one store releases it, and the
kernel fallback releases too because it is reached from inside the lock. A bare image keeps the old
code — it imports nothing, so it can start no thread. Two threads may now allocate:
`examples/thread2.krt` prints `th2 0 0 0 0 0`, and with the lock switched off by one `if` the same
source printed the other thread's byte in 18 of 20 runs.

Measured: `bootstrap/karatn.ps1` **188/188**; `thread.exe` 59,392 B, `thread2.exe` 60,928 B; stage 0
775,168 B (309 functions), fixpoint 995,840 B from 14,381 lines; the `c` route 794,503 B.


v1.00 — `par_run` gets the machine's cores. The lowering is no longer the serial loop `gpu_run` still is:
the call site loads `lo`, `hi`, `n` into `rcx`, `rdx`, `r8` and the work label into `r9` as an `imm64`
(`FIX_ABSL`), and one emitted runner splits `n` into `min(cores(), n)` 64-byte cells, starts a thread
per cell through `CreateThread`, and joins with `WaitForSingleObject` before adding the partial sums.
The worker is a second emitted routine that receives only its cell pointer, walks its own `[i0, i1)`
chunks with `chunk_bounds`'s `imul`/`idiv` arithmetic, and calls `work` through `rax` — the only way
a thread entry can carry a function, since Karat has no function values and `CreateThread` passes one
pointer. `n < 1` answers 0 (`idiv` by zero is a fault, not a wrong sum); the cell is rebuilt from the
cursor after every call because the callee owns every scratch register; each Windows call gets 32 bytes
of zeroed shadow space; `--bare` refuses `par_run` by name with check 101. `gpu_run` stays serial:
an image has no `OpenCL.dll` to load, and `gpu_device()` already says `none (karatn)`.

`examples/accel` over 64,000,000 elements in 4096 chunks: `seq 750 ms · par 141 ms · gpu 750 ms`,
one 18-digit sum from all three engines, three runs at 719/140, 750/156, 766/156 — 5.3x on twelve
threads (`cores()` 12 on a 6-core box), against the 5.0x `12 § 9` measures for the same body
through the library runtime. Gate 10 asserts the sum, a factor of two, and prints the ratio.

Measured: `bootstrap/karatn.ps1` **189/189**; `thread.exe` 60,416 B, `thread2.exe` 61,952 B, `net.exe`
60,416 B; stage 0 796,672 B (324 functions), fixpoint 1,024,512 B from 14,764 lines; the `c` route
812,107 B.

v1.01 — one connection carries more than one request, and a body is read past the headers. `keep-srv.krt`
frames a request as its headers plus the `Content-Length` bytes they declare, holds `pos` and `n` as a
cursor so nothing is ever moved, reads the body before it looks at the next request, serves a connection
until a request says `close`, and gives every accept its own cursor; `keep-cli.krt` sends four requests on
one socket — the third and fourth in one 85-byte `send` — then a fifth on a fresh one. The proof is in the
numbers rather than a count of reads: the cursor at 182 is 37 + 60 + 31 + 54, so the pipelined pair
framed without a byte read twice or skipped, and the echo's body sums to 532, which is `hello` added up by
the server. Two flags stand in for the `break` the language does not have; `has_close` is a token test and
the doc says so; `Content-Length` is the only body rule (no chunked framing, no trailers, no "until close").

Measured: `bootstrap/karatn.ps1` **190/190**; `keep-srv.exe` 73,728 B, `keep-cli.exe` 70,144 B; the import
table unchanged (66 slots, 140 B of descriptors, six descriptors) because every call these fixtures use was
already there; stage 0 796,672 B (324 functions), fixpoint 1,024,512 B from 14,764 lines; the `c` route
812,107 B. Rung D's last open item is `vendor/net`'s `Conn` bodies, which need `tcp_listen`, `tcp_accept`,
`tcp_read` and `tcp_write` in `interp.rs` **and** `cgen.rs` (`docs/09 § 10`).

## Baseline, re-measured 2026-12-26, after a socket became a builtin

Rung D's last open item, closed in the language rather than in the images. Eight builtins —
`tcp_listen`/`tcp_listen6`, `tcp_connect`/`tcp_connect6`, `tcp_accept`, `tcp_read`, `tcp_write`,
`tcp_close` — exist in `interp.rs` and in `cgen.rs`, each answering or taking an `i64` handle drawn
from a table that never reuses a number; `tcp_read` answers what one `recv` returned (`0` for a peer
that closed, `-1` for an error) and never more than `n`; both listener families are loopback
(`127.0.0.1`, `::1`), so the test runs twice on a box with no network. `winsock2.h`/`ws2tcpip.h`
are included before `windows.h` in the runtime, the handle table doubles rather than being sized,
every listener sets `SO_REUSEADDR`, and `cc` gets `-lws2_32` unconditionally on Windows — which is
also what a hand build has to name, and `tests/proofs.ps1` learned that the hard way: its first run
said `cc -ftrapv failed to build the emitted C` (`12 § 8.81`).

`vendor/net` stopped being stubs: `Conn::read` calls `tcp_read` and turns `-1` into `Err`,
`respond` calls `tcp_write`, `is_open` is `self.id != 0`, `from_handle` is the one constructor. It
is still `karat check` only (`&mut [u8]`, `?`, `b"…"`) and its `respond` still writes a constant
head, both named in the crate's own header (`docs/09 § 10`).

`check examples vendor --deny-warnings` exits 0 over **18 crates / 18 files**; `check examples
vendor bootstrap --deny-warnings` does **not** exit 0 — it reports four `W-0501`/`W-0502` in
`bootstrap/karatn`'s two `__ws` digit-scanning loops (8858 and 8875), and every baseline paragraph
above that said it exits 0 over `examples vendor bootstrap` was copied forward from before those
loops existed. Stashing this version's three Rust files, rebuilding and running the same command
reproduces the four exactly, so they are not this version's; the repair is a `main.krt` change that
moves stage 0, the census counts and the fixpoint, i.e. a version of its own (R126-09). `karat
check` over the whole tree: **21 crates / 23 files / 656 functions / 390 goals**, four warnings.

`tests/agree.ps1` **20 checks / 0 failures** (10 crates inside `karatc`'s subset, 6 refused, and
`net-talk` is one of the six — one compiler built two ways refuses as one); `tests/native.ps1`
**26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz 30` **12 crates / 114 comparisons / 0
failures**; `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`), stage 2 **352,440 B**, 4/4 — unchanged, because eight `static` functions a
crate does not call cost a `-O2` binary nothing; `bootstrap/subset.ps1` **9/9 compiled by `karatc`
and identical to `karat run`, 1/1 built by the `c` backend and identical to `karat run` (the
second table's first row since v0.66), 4 refused by name**. `bootstrap/karatc/krt_runtime.h`
**1,866 lines / 71,098 B**, regenerated because the drift check is part of that gate. `tools/karat`
**15,923 lines, 11 files** (`cgen.rs` 6,044, `interp.rs` 1,768, `native.rs` 3,347).

`net-talk.exe` 267 KB, and both engines print the same nine lines: `handles 1 2 3`, `sent 7 got 7
sum 465` (75+65+82+65+84+45+49, the bytes of `KARAT-1`), `back 3 got 3 sum 228`, `tail 3 got 3`
(ten asked for, three sent), `close 0 0 0`, `handles6 4 5 6`, `sent6 3 got 3 sum 205`, `closed6 0
0 0`, `done`. `karat native examples/net-talk` is refused at exit 3 with ``the call
`tcp_listen(..)` is not in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C``,
and a handle that was never handed out is `error: runtime: `99` is not a listening socket`, exit 1,
from both engines in the same words. What rung D still lacks is not a socket: it is the dialect
(`&[u8]`, `?`, `b"…"`, `[..n]`) in the evaluated subset, and `examples/http-demo`'s last half.
Fourteen gates, measured in this tree on 2026-12-26 after the eight builtins: `check examples vendor
--deny-warnings` 0; `tests/run.ps1` 6/6; `bootstrap/diff.ps1` **82 files / 172,264 tokens / 0
mismatches**; `bootstrap/shape.ps1` **82 files / 1,189 items / 1 skipped form / 0**;
`bootstrap/census.ps1` **82 files / 770 functions / 16,392 statements / 0**; `tests/proofs.ps1
-Fuzz 30` 12 crates / 114 comparisons / 0; `bootstrap/selfhost.ps1` the fixpoint at 158,912 B and
4/4; `tests/native.ps1` 26/26 over 328,704 B; `tests/agree.ps1` 20 checks / 0 failures;
`bootstrap/karatn.ps1` **190/190** (unchanged: this version moved no `.krt` byte under
`bootstrap/`); `bootstrap/subset.ps1` 9/9 + 1/1 + 4 refused; `tests/bench.ps1` every kernel inside
its ceiling (matmul 24 ms native / 30 ms baseline, calls 20/25 build and 24/33 native);
`bootstrap/ladder.ps1` **7/7** — 421,699 B stage 0, 518,484 B of C, one `cc` to 536,040 B, a
1,024,512 B image, the same image from the compiler it is, 340,480 B `karatc` as machine code, the
same 518,484 B of C out of it; `bootstrap/gui.ps1` **21/21** — gui-demo and raytracer PNGs still
byte-identical between `karat run` and the `c` backend, gui-app 2/2 from `karatc`, because a runtime
that gained six unused `static` functions changed no pixel.
## Baseline, re-measured 2026-12-26, after the serving half existed

`examples/http-serve` is the crate v1.02's own closing paragraph predicted: the router from
`http-demo`, behind a real `tcp_listen` on `127.0.0.1` and `tcp_listen6` on `::1`, with the client
in the same program — four requests written, read off the handle, routed by comparing bytes where
the path sits (`find` takes its bound from the read's count, `eq_at` compares a field whose length
the caller checked), and answered with a status line and a `Content-Length`. `karat run` and the
269 KB binary `karat build` writes print the same 18 lines, and every number in them is off the
wire: `GET / 200 31 94 94 7502`, `GET /health 200 37 94 94 7502`, `POST /echo 201 60 100 100 8172`,
`GET /missing 404 38 122 122 9743`, `close 0 0 0`, handles `1 2 3` then `4 5 6`, then the same four
over `::1`, then `answered 2xx: 6 of 8` (`12 § 8.82`). `close` order matters as in
`net-talk`: the client closes first, so `TIME_WAIT` lands on the ephemeral port, not on the
listener's, and the crate can run twice.

`examples/http-demo` was **not** given the socket, and the reason is a gate rather than a taste:
`karatc` and `karatn` compile it, so its `\r\n\r\n` scan, header count, `Content-Length` decision and
router are measured by three engines; a `tcp_*` name in that file would turn all three into one
refusal sentence. Its closing lines now name `http-serve` and `keep-srv.krt` instead of implying a
socket, and its 32-line table is unchanged.

Gates after this version: `check examples vendor --deny-warnings` exit 0 over **19 crates / 19
files** (the new crate adds one of each); `bootstrap/diff.ps1` **83 files / 173,202 tokens / 0**;
`bootstrap/shape.ps1` **83 files / 1,198 items / 1 skipped form / 0**; `bootstrap/census.ps1`
**83 files / 779 functions / 16,491 statements / 0**; `tests/agree.ps1` **21 checks / 0 failures**
(10 crates inside `karatc`'s subset, **7 refused** — `http-serve` is the seventh, and both builds of
`karatc` say `cannot type this let` at the family choice); `bootstrap/subset.ps1` **9/9 by `karatc`
+ 2/2 by `karat build` + 5 refused** (`http-serve` is the second `$built` row and the fifth refusal).
`bootstrap/karatn.ps1` is unchanged at 190/190 in this version — it compiles `http-demo` and
`net-talk` is not in its list — and so are `tests/native.ps1` (26/26), `tests/proofs.ps1`
(12 crates / 114 comparisons), `bootstrap/selfhost.ps1` (fixpoint 158,912 B), `bootstrap/ladder.ps1`
(7/7), `bootstrap/gui.ps1` (21/21) and `tests/bench.ps1`: no `.krt` byte under `bootstrap/` moved
and no runtime text changed.

What rung D still lacks is only the dialect now — `&[u8]`, `?`, `b"…"`, `[..n]` in the evaluated
subset (rung B) — plus a routable address, a timeout, a non-blocking socket and UDP, which are
`__ws`'s (`12 § 8.76`). Rung E's `thread::spawn` (the two `__th*` builtins take an address and one
pointer, not a closure) and rung F are untouched by this version.

## Baseline, re-measured 2026-12-26, after the evaluator got its cores

v1.00 put every core behind `par_run` in the image and left the evaluator a loop, and said so in as
many words. This version closes that gap: `karat run` now spawns `min(cores(), chunks)` threads with
a contiguous run of chunks each, every worker a fresh `Interp` over the crate's own `Arc<Program>` —
the program is immutable after `parse`, so sharing it is the only lock-free way to hand a thread a
stack — and adds the partial sums after the join. Each worker installs the prelude it needs:
`prelude()` is a step now, and a version that skipped it made `examples/compute` say `error:
runtime: undefined name GRID_W`. The same ownership is why a worker's globals are its own — a value
one leaves there is not visible to the parent — while a worker **may** print, since every `println`
locks stdout for its own line and the order across workers is the scheduler's (corrected in v1.05,
where it was measured) — and why
a `par_run` reached inside a worker runs the sequential loop (`thread_local! IN_WORKER`), the same
path a single-core host takes: the program is correct everywhere and parallel where the host is.

`examples/parallel` is the fixture that reads both numbers: 1,000,000 elements of a two-term body in
`cores()` chunks, run once sequentially and once through `par_run`, printing both sums, both clocks
and `agree` — `cores 12`, `seq 2999997 in 136 ms`, `par 2999997 in 31 ms` (4.4×). Its `work` carries
`req`/`ens` and two invariants (6 operations proved, 3 checks kept), so the parallel path is
proof-carrying like every other crate. The compiled binary of the same crate prints the same two
sums with 1 ms and 2 ms: at a million iterations four thread spawns cost more than the work, and gate
13 asserts the sum for the compiled engine, not the ratio.

Gates after this version: `check examples vendor --deny-warnings` exit 0 over **20 crates / 20
files** (the new crate adds one of each); `bootstrap/diff.ps1` **84 files / 173,418 tokens / 0**;
`bootstrap/shape.ps1` **84 files / 1,200 items / 1 skipped form / 0**; `bootstrap/census.ps1`
**84 files / 781 functions / 16,513 statements / 0**; `tests/agree.ps1` **22 checks / 0 failures**
(11 crates inside `karatc`'s subset, 7 refused); `bootstrap/subset.ps1` **10/10 by `karatc` + 2/2 by
`karat build` + 5 refused**, plus the new assertion — `the evaluator ran par_run on 12 core(s):
31 ms against 136 ms on one core (4.4x), sum 2999997 (v1.04)`. `bootstrap/karatn.ps1` is unchanged
at **190/190**: `karatn` is Rust-free and no `.krt` byte under `bootstrap/` moved, so the image it
writes is the same image — and the same is true of `tests/native.ps1` (26/26 over 328,704 B),
`tests/proofs.ps1` (12 crates / 114 / 0), `bootstrap/selfhost.ps1` (fixpoint 158,912 B, 4/4),
`bootstrap/ladder.ps1` (7/7), `bootstrap/gui.ps1` (21/21) and `tests/run.ps1` (6/6). The evaluator
got faster; every answer it gives is the one it gave before.

What rung E still lacks is `thread::spawn`: the two `__th*` builtins take a function address and one
pointer, not a closure, so the library cannot yet hand a program a thread that returns a value, and
`par_run`'s worker is not a place to publish anything but a sum. Nested parallelism is sequential by
decision. Rung F is untouched by this version, as it was by the last four. (This paragraph also said
the image's own `par_run` was still the serial loop in `karatn`; that was wrong when it was written —
the image has spawned since v1.00, `12 § 8.79` — and it is corrected in v1.05.)
## Baseline, re-measured 2026-12-26, after a thread became a number

v1.04 gave `par_run` every core and left rung E one thing short, which it named: `par_run` is an
interface that takes chunks and answers a sum, so a program could borrow the machine's threads and
could not *hold* one. This version adds the pair a program holds — `thread_start(work, arg) -> i64`
and `thread_join(h) -> i64` — in `karat run` and in `karat build`, and it keeps the shape the
language forces: `work` is a path and its argument is one `i64`, because there are no closures and a
thread that carried a captured environment would be a scheduler inside the language.

A handle is an index into a table of slots that doubles from 64 (rule 10: a capacity a program can
exceed, never a limit written into one) and never reuses a number, so a second `thread_join(h)`
prints the first answer instead of complaining — the slot is `Done(v)` after the first join. The
runtime calls `CreateThread` or `pthread_create` and, when the OS refuses, runs `work(arg)` on the
caller's own stack and marks the slot finished: a refused thread is the sequential execution of the
same call, not a program that fails because a machine said no. Two differences are named in
`12 § 8.83` rather than smoothed over: a failing thread ends the process in `c` (`krt_fatal`) and
comes back as a `Result` from `thread_join` in the evaluator; and a global is per-thread in the
evaluator and shared in `c`, so publishing through one is a trap in the first engine and a race in
the second. One layer of nesting is the rule in both: a program's thread may call `par_run`, a
`par_run` worker may not start another thread.

`examples/threads` reads it: four handles of `work(100000 * (k + 1))` joined in reverse order, then
the same four numbers on the calling thread — `handles 1 2 3 4`, `joined 4 3 2 1`, `sums 200000
400000 600000 800000`, `seq 2000000`, `agree true`, `again 200000 200000` for a second join of one
handle. `karat run` and the binary `karat build` writes (261 KB, 68,539 B of C) print the same 197
bytes, and the crate carries `req`/`ens` and two invariants per loop (12 operations proved, 5 checks
kept, 6 goals, no warnings).

Gates after this version: `check examples vendor --deny-warnings` exit 0 over **21 crates / 21
files**; `bootstrap/diff.ps1` **85 files / 173,818 tokens / 0**; `bootstrap/shape.ps1` **85 files /
1,202 items / 1 skipped form / 0**; `bootstrap/census.ps1` **85 files / 783 functions / 16,546
statements / 0**; `tests/agree.ps1` **23 checks / 0 failures** (11 crates inside `karatc`'s subset,
8 refused); `bootstrap/subset.ps1` **10/10 by `karatc` + 3/3 by `karat build` + 6 refused**, with
the v1.04 assertion reading the run it just made (`the evaluator ran par_run on 12 core(s): 36 ms
against 169 ms on one core (4.7x), sum 2999997`); `tests/proofs.ps1` **15 crates / 127 comparisons /
0**; `tests/native.ps1` **26/26 over 328,704 B**; `tests/run.ps1` 6/6; `bootstrap/selfhost.ps1`
fixpoint **158,912 B**, 4/4, with the emitted runtime header regenerated to **74,062 B**; 
`bootstrap/ladder.ps1` 7/7; `bootstrap/gui.ps1` 21/21; `bootstrap/karatn.ps1` **190/190**.

`tools/karat` is **16,243 lines, 11 files** (`cgen.rs` 6,197, `interp.rs` 1,932, `native.rs` 3,347).
The two compiled compilers decline the pair by name and the gate prints their words. `karatc` stops
at `line 80: cannot type this let` — zero-based, so line 81 of the file, the second join. `karatn`
stops earlier, at `cannot parse near byte 24040 (check 21)`, because a path as a call argument is a
form its parser does not have. Four engines, two implementations, two named refusals — stated that
way rather than as "every engine lowers it".

What rung E still lacks is the library half: a scheduler, a channel, thread-local storage, and a heap
two threads can name — so a thread's communication is still its return value, and the direct backend
refuses `thread_start` by name (it starts `par_run`'s threads itself and has `CreateThread` in its
import table, so this is a lowering not yet written). Rung F is untouched by this version.

## Baseline, re-measured 2026-12-26, after the layer count moved into the runtime

v1.06 is the version that made `12 § 8.83`'s nesting rule one the compiled programs keep too:
`krt_in_worker` is thread-local in the emitted runtime, `krt_par_body` sets it for the length of its
loop and restores it, and a `krt_par_run` that finds it set runs the whole range as one job on the
caller's thread. Measured outside the tree (`%TEMP%\kt-layer`, `%TEMP%\kt-serial`, `%TEMP%\kt-nest`):
24 chunks that each ask for 12 print `sum 1439999928` in **182 ms** against a serial twin's **616 ms**,
and `Get-Process` samples **19 threads** where the twin shows 7 — 7 + the outer layer's 12, and none of
the 144 a pool that spawned pools would have added. Both engines print `nested 99999 199999` / `flat
99999 199999` for two program threads that each call `par_run`.

All fourteen gates on the committed tree: `karat check examples vendor` **21 crates / 21 files / 0
warnings**; `bootstrap/subset.ps1` **10/10 karatc + 3/3 karat build + 6 refused by name** (the
`parallel` assertion still green — 40 ms against 152 ms, 3.8x); `tests/agree.ps1` **23 checks / 0
failures** (11 crates inside `karatc`'s subset, 8 refused by name); `tests/proofs.ps1` **15 crates /
127 comparisons / 0**; `bootstrap/gui.ps1` **21/21**; `bootstrap/ladder.ps1` **7/7**;
`tests/native.ps1` **26/26, 328,704 B**; `tests/run.ps1` **6/6**; `bootstrap/diff.ps1` **85 files /
173,818 tokens / 0 mismatches**; `bootstrap/shape.ps1` **85 files / 1,202 items / 0 mismatches** (one
declaration form outside the census); `bootstrap/census.ps1` **85 files / 783 functions / 16,546
statements / 0 mismatches**; `bootstrap/karatn.ps1` **190/190**; `bootstrap/selfhost.ps1` fixpoint
**158,912 B** (FNV-1a `1DC04031E6BEE7B9`), 4/4, with `bootstrap/karatc/krt_runtime.h` regenerated to
**75,431 B**. `tools/karat` is **16,243 lines, 11 files** (`cgen.rs` 6,197, `interp.rs` 1,932,
`native.rs` 3,347); `bootstrap/karatc/src/main.krt` is 4,554 lines and `bootstrap/karatn/src/main.krt`
14,764.

One run of `bootstrap/shape.ps1` before that came back red on a file lock, not on a mismatch: an
orphaned gate from the interrupted session (the machine dropped off mid-run) was still holding
`bootstrap/lexer/target/c/lexer.exe` open, so `cc` answered `cannot open output file … Permission
denied`. Stopping the orphan and re-running the gate alone gave 1,202 items / 0 mismatches. The
lesson is the one this repository keeps relearning: a red gate has a cause, and "the gate is wrong"
is not one of them — but "another copy of the gate was still running" was.

## Baseline, re-measured 2026-12-26, after the channel landed in both engines

v1.07 is the version that gave rung E its second half. `thread_start`/`thread_join` let a program
hold a thread and read one number back when it ended; `chan_new`/`chan_send`/`chan_recv` let two
threads hand numbers to each other while both are running — a queue with a lock, a ring that doubles
from 64, a handle that is never reused, and no `chan_close`, no bound and no message type (`12 §
8.84`). The C text is `krt_lock`/`krt_cv` under `CRITICAL_SECTION`/`CONDITION_VARIABLE` on Windows and
`pthread_mutex_t`/`pthread_cond_t` elsewhere; the evaluator's table is `chans: Arc<Mutex<Vec<Arc<Chan>>>>`
cloned into every worker `thread_start` and `par_run` spawn, because each of those builds a fresh
`Interp` over the crate's `Arc<Program>`.

`examples/channels` reads it: `feed` fills one queue and `sink` drains it on two threads, then `main`
fills a second queue and a third `sink` drains it, and both sums must equal the one a single thread
computes — `handles chan 1 thread 1 2`, `fed 1000 got 2000 want 2000`, `agree true`, `back 2000 want
2000 agree true`, `sent 0 seen -1 agree true`. `karat run` and the binary `karat build` writes
(270,746 B, 62,628 B of C) print the same **212 bytes**, and the crate carries `req`/`ens` on four
functions (7 operations proved, 2 checks kept, 10 goals, no warnings).

All fourteen gates on the committed tree: `karat check examples vendor` **22 crates / 22 files / 0
warnings**; `bootstrap/subset.ps1` **10/10 karatc + 4/4 karat build + 7 refused by name** (the
`parallel` assertion still green — 36 ms against 148 ms, 4.1x); `tests/agree.ps1` **24 checks / 0
failures** (11 crates inside `karatc`'s subset, 9 refused by name); `tests/proofs.ps1` **16 crates /
128 comparisons / 0**; `bootstrap/gui.ps1` **21/21**; `bootstrap/ladder.ps1` **7/7**;
`tests/native.ps1` **26/26, 328,704 B**; `tests/run.ps1` **6/6**; `bootstrap/diff.ps1` **86 files /
174,299 tokens / 0 mismatches**; `bootstrap/shape.ps1` **86 files / 1,207 items / 0 mismatches** (one
declaration form outside the census); `bootstrap/census.ps1` **86 files / 788 functions / 16,592
statements / 0 mismatches**; `bootstrap/karatn.ps1` **190/190**; `bootstrap/selfhost.ps1` fixpoint
**158,912 B** (FNV-1a `1DC04031E6BEE7B9`), 4/4, with `bootstrap/karatc/krt_runtime.h` regenerated to
**78,978 B** (2,066 lines). `tools/karat` is **16,417 lines, 11 files** (`cgen.rs` 6,299, `interp.rs`
2,004, `native.rs` 3,347); `bootstrap/karatc/src/main.krt` is 4,554 lines and
`bootstrap/karatn/src/main.krt` 14,764.

The two compiled compilers decline the three builtins by name and the gate prints their words, with
the causes named: `karatc` stops at `line 91: cannot type this let` (zero-based, so the `let h1 =
chan_new()` — its type table has no `chan_new`), and `karatn` stops earlier at `cannot parse near byte
24141 (check 21)` because its front end resolves call names against a closed table — `let c =
nosuchbuiltin(1, 2);` fails in the same shape, and so does `thread_start`. The direct backend has
`CreateThread` in its import table and no channel lowering yet, which is a lowering not yet written
rather than a gap in the language.

What rung E still lacks is the rest of the library half: a scheduler, thread-local storage, and a
heap two threads can name — so a channel carries one `i64` and a structure still has no pointer a
program can hold across a stack. Rung F is untouched by this version.

## Baseline, re-measured 2026-12-26, after thread-local storage landed in both engines

Fourteen gates, one binary, in the order the chain runs them (all green; `shape` re-run alone after
the chain, because `shape` and `census` build the same `bootstrap/lexer` binary and collide if they
overlap):

- `karat check examples vendor --deny-warnings` — 23 crates, 23 files, 0 errors, 0 warnings.
- `tests/agree.ps1` — 25 checks, 0 failures: 11 crates inside `karatc`'s subset, 10 refused with a
  named sentence, 0 known defects reproduced.
- `bootstrap/subset.ps1` — 10/10 identical to `karat run` through `karatc`, 5/5 through `karat
  build`, 8 refused by name (`channels` and `tls` the new ones); the v1.04 parallel assertion is
  still green inside it.
- `bootstrap/selfhost.ps1` — `stage1.c` 158,912 B, FNV-1a `1DC04031E6BEE7B9`, `stage2.c` byte for
  byte, 4/4 test programs, header 81,153 B / 2,113 lines.
- `bootstrap/karatn.ps1` — 190/190.
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures, 328,704 B of image, interpreter == machine code ==
  expectation.
- `tests/proofs.ps1` — 17 crates, 129 comparisons, 0 failures; `-ftrapv` agrees with the
  interpreter on every path exercised.
- `bootstrap/diff.ps1` — 87 files, 174,488 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 87 files, 1,209 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 87 files, 790 functions, 16,610 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21: a compiled binary and the evaluator drew the same bytes.
- `bootstrap/ladder.ps1` — 7/7: one C compile, no Rust after stage 0, and the compiler reproduces
  itself.

`tools/karat` is 16,533 lines in 11 files (`cgen.rs` 6,362, `interp.rs` 2,057). Examples are 18
crates, 14 of which also build and run natively; `examples/tls` is the 18th and the new one.

## Baseline, re-measured 2026-12-26, after the shared heap landed in both engines

Fourteen gates, one binary, in chain order (all green; `shape` re-run alone after the chain, since
`shape` and `census` build the same `bootstrap/lexer` binary and collide when they overlap):

- `karat check examples vendor --deny-warnings` — 24 crates, 24 files, 0 errors, 0 warnings.
- `tests/agree.ps1` — 26 checks, 0 failures: 11 crates inside `karatc`'s subset, 11 refused with a
  named sentence, 0 known defects reproduced.
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 6/6 through `karat build`, 9 refused by name
  (`shared-heap` the new one).
- `bootstrap/selfhost.ps1` — `stage1.c` 158,912 B, FNV-1a `1DC04031E6BEE7B9`, `stage2.c` byte for
  byte, 4/4 test programs, header 84,575 B / 2,209 lines.
- `bootstrap/karatn.ps1` — 190/190.
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures, 328,704 B of image.
- `tests/proofs.ps1` — 18 crates, 130 comparisons, 0 failures.
- `bootstrap/diff.ps1` — 88 files, 174,866 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 88 files, 1,212 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 88 files, 793 functions, 16,643 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7.

`tools/karat` is 16,734 lines in 11 files (`cgen.rs` 6,478, `interp.rs` 2,142). Examples are 19
crates, 15 of which also build and run natively; `examples/shared-heap` is the 19th and the new one.

## Baseline, re-measured 2026-12-26, after the freestanding image landed

Fifteen gates, one binary, in chain order (all green; `shape` re-run alone after the chain, since
`shape` and `census` build the same `bootstrap/lexer` binary and collide when they overlap):

- `karat check` — 29 crates, 31 files, 0 errors, 4 warnings (all `W-0501`/`W-0502` in
  `bootstrap/karatn`).
- `tests/agree.ps1` — 28 checks, 0 failures: 12 crates inside `karatc`'s subset, 12 refused with a
  named sentence, 0 known defects reproduced (`no-os` is the 28th and is the boundary in
  `12 § 8.88`: both bootstrap compilers accept it and write `fn___store8`, which no unit declares).
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 7/7 through `karat build`, 10 refused by name.
- `bootstrap/selfhost.ps1` — `stage1.c` 158,912 B, FNV-1a `1DC04031E6BEE7B9`, `stage2.c` byte for
  byte, 4/4 test programs, header 91,146 B / 2,387 lines.
- `bootstrap/karatn.ps1` — 190/190.
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures, 328,704 B of image.
- `tests/proofs.ps1` — 19 crates, 131 comparisons, 0 failures.
- `bootstrap/no-os.ps1` — 1 image, 4,608 B, `.text` 2,651 B, 3 functions, 1 string; mapped at
  `140000000`, entry `1000` inside `'.text'`, import directory `(0,0)`, 24 bytes read back
  identical to `examples/no-os/expected`.
- `bootstrap/diff.ps1` — 90 files, 175,596 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 90 files, 1,219 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 90 files, 799 functions, 16,714 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7.

`tools/karat` is 17,229 lines in 11 files (`cgen.rs` 6,708, `interp.rs` 2,285, `native.rs` 3,467).
Examples are 21 crates, 16 of which also build and run natively; `examples/no-os` is the 21st and
the new one, and it is the first crate whose product is an image that imports nothing and returns
to whatever mapped it.

## Baseline, re-measured 2026-12-26, after a bootstrapped compiler wrote a freestanding image

v1.12 closed the parse side of the "name with nothing behind it" defect; v1.13 closes the emission
side, which is why the block below carries both: `--bare` used to emit no runtime at all, so a bare
program that called `byte_at` called the image's first instruction. `emit_runtime` now emits
`byte_at`, the index check and a `ud2` fault under `S_BARE`, and `call_l` refuses every other
runtime label by name at the site that asks for it (`12 § 8.90`).

Fifteen gates, one binary, in chain order (all green; `diff`, `shape` and `census` build the same
`bootstrap/lexer` binary and run one after another rather than in parallel):

- `karat check` — 29 crates, 31 files, 0 errors, 4 warnings (all `W-0501`/`W-0502` in
  `bootstrap/karatn`; unchanged from v1.12 and not silenced, so `--deny-warnings` exits 2 on them).
- `tests/agree.ps1` — 28 checks, 0 failures: 9 crates inside `karatc`'s subset, 15 refused with a
  named sentence, 0 known defects (`no-os` is the 28th and reads "both say refused, exit 65" —
  the hole `12 § 8.88` named in v1.11, closed in `12 § 8.89`).
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 7/7 through `karat build`, 10 refused by name.
- `bootstrap/selfhost.ps1` — `stage1.c` 159,399 B, FNV-1a `D53FB452B7EE1D43`, `stage2.c` byte for
  byte, 4/4 test programs, header 91,146 B / 2,387 lines (`karatc` did not change in v1.13).
- `bootstrap/karatn.ps1` — 190/190 (stage 0 804,352 B, its own image 1,033,728 B, `gui-demo`'s
  eight frames identical, the bare image 5,632 B and exit status 4950).
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures, 328,704 B of image.
- `tests/proofs.ps1` — 19 crates, 121 comparisons at `-Fuzz 30`, 0 failures.
- `bootstrap/no-os.ps1` — **2 images, one answer**: the Rust backend's 4,608 B and
  `bootstrap/karatn --bare`'s 8,704 B, both mapped at `140000000` (entries `1000` and `10DA`), both
  reading the same 24 bytes back into the same 1 MiB window; one exit syscall turned into two
  `NOP`s, because here the entry point is a call and not a process (`12 § 8.90`).
- `bootstrap/diff.ps1` — 90 files, 176,561 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 90 files, 1,226 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 90 files, 806 functions, 16,825 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7 (422,838 → 524,821 → 539,793 → 1,033,728 → 341,504, no Rust after
  stage 0).

`tools/karat` is 17,229 lines in 11 files (`cgen.rs` 6,708, `interp.rs` 2,285, `native.rs` 3,467)
and none of them changed in this version either: v1.13 also touched only the Karat compilers (and
the gate that maps them).
`bootstrap/karatc/src/main.krt` is 4,565 lines, 137 fn, 79 goals; `bootstrap/karatn/src/main.krt`
is 14,963 lines, 330 fn, 162 goals (measured, `karat check bootstrap`). Examples are 21 crates, 16
of which also build and run natively, and the freestanding image is now written by **both** backends: the
Rust one (4,608 B) and the compiler that was itself bootstrapped (8,704 B).
## Baseline, re-measured 2026-12-26, after a bare image brought its own heap

v1.14 answers the first of the four things `12 § 8.90` left on rung F, and it was the one that
needed a decision rather than a routine: a freestanding image cannot import `VirtualAlloc`, so the
memory had to be something the image *is*. It is a third section — `.bss`, `VirtualSize` = the
arena, `SizeOfRawData` 0, characteristics `0xC0000080` — which the loader that maps the image
already knows how to give zeroed pages, `SizeOfUninitializedData` counting it and `SizeOfImage`
growing by it. `--arena=BYTES` sets the capacity (1 MiB by default, page-rounded, `AGENTS.md`
rule 10), so how much heap a bare program has is the build's decision and not a constant in a
product. The allocator is sixteen instructions inside `emit_balloc` with no label of its own — 1..230
label ids are spent, so it branches with `cmovz` and skips its `ud2` with `jbe +2` — carving
sixteen-byte blocks out of `arena[0]`, which the loader zeroes, so "never used" is zero and
`ud2` is exhaustion. Nothing is freed, nothing is locked, and nothing is magic: a bare image has
no threads and one region, and a bump pointer is the smallest thing that is still a heap (`12 § 8.91`).

What that buys is the runtime `bare_why` used to refuse outright: `zeros`, `bytes`, `+` on two
`str`s, `substr`, `==` on two strings and `push` are now carried beside `byte_at`, the index check
and the `ud2` fault, and the refusals that remain are the ones with a real import behind them —
`WriteFile`, `CreateFileA`, `ReadFile`, `GetCommandLineA`, `set_byte`, `write_bytes`,
`read_stdin`, `arg`, `a number written as text`. `FIX_BSS` (kind 9) fills the arena's address at
`build` time, and the bug that made this section take an hour is written down where it belongs:
`build`'s fixup loop tested `kind >= FIX_CALL`, and 9 is one past `FIX_CALL`, so a 1,048,576-byte
arena was read as a label id (`error[E-0700]: index 1163328 is out of bounds`, exit 70).

`examples/no-os-heap` is the crate that measures it rather than illustrating it: a string built
from two, then `zeros(8)` filled and summed, then `zeros(2)` with a `push`, then `substr`, then
`==`, then **`s` read back after the array writes** — if the allocator hands out the same bytes
twice, the last read is wrong. Its 16 printable bytes are compared three ways: the evaluator's
window (`KARAT_MACHINE_DUMP`), the image's memory after the call, and `expected`. The Rust backend
refuses the crate by name — `direct backend: zeros needs an operating system, and --no-os builds
an image with none (docs/12 § 8.88)` — and that one line is the point: the two `--no-os` runtimes
are different tables, and nothing in this release needed the other one moved.

Fifteen gates, one binary, in chain order (all green; `diff`, `shape` and `census` build the same
`bootstrap/lexer` binary and run one after another rather than in parallel):

- `karat check` — 30 crates, 32 files, 0 errors, 4 warnings (all `W-0501`/`W-0502` in
  `bootstrap/karatn`; unchanged and not silenced, so `--deny-warnings` still exits 2 on them).
- `tests/agree.ps1` — 29 checks, 0 failures: 9 crates inside `karatc`'s subset, 16 refused with a
  named sentence (`no-os-heap` is the 29th, and both engines refuse it in their own words).
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 7/7 through `karat build`, 11 refused by name
  (`no-os-heap` is the eleventh: `a call to __store8: this unit declares no function of that name`).
- `bootstrap/selfhost.ps1` — `stage1.c` 159,399 B, FNV-1a `D53FB452B7EE1D43`, `stage2.c` byte for
  byte, 4/4 test programs, header 91,146 B / 2,387 lines (`karatc` and `cgen.rs` did not change).
- `bootstrap/karatn.ps1` — 190/190 (stage 0 812,032 B, its own image 1,043,968 B, the `c` route
  822,180 B, `gui-demo`'s eight frames identical, the bare image 6,656 B with exit status 4950).
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures, 328,704 B of image.
- `tests/proofs.ps1` — 19 crates, 121 comparisons at `-Fuzz 30`, 0 failures.
- `bootstrap/no-os.ps1` — **three answers**: the Rust backend's 4,608 B and `karatn --bare`'s
  9,728 B, both mapped at `140000000` (entries `1000` and `153E`) and both reading the same 24
  bytes out of the same 1 MiB window; plus `no-os-heap`'s 10,240 B image with three sections,
  256 B of its arena used, and the same 16 bytes from the evaluator, from the image and from
  `expected`. `no-os`, which allocates nothing, carries a `.bss` and leaves its bump pointer at 0.
- `bootstrap/diff.ps1` — 91 files, 178,027 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 91 files, 1,235 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 91 files, 810 functions, 16,985 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7 (422,838 → 529,326 → 542,029 → 1,043,968 → 341,504, no Rust after
  stage 0).

`tools/karat` is 17,239 lines in 11 files (`cgen.rs` 6,708, `interp.rs` 2,295, `native.rs` 3,467).
Ten of those lines are the whole Rust-side change: `Interp::run` writes its 1 MiB machine window to
the path in `KARAT_MACHINE_DUMP` when that variable is set, because the third opinion on a 16-byte
answer otherwise lives and dies inside a process (`12 § 8.91`). Everything else that moved is Karat:
`bootstrap/karatc/src/main.krt` is 4,565 lines, 137 fn, 79 goals; `bootstrap/karatn/src/main.krt` is
15,137 lines, 332 fn, 164 goals. Examples are 22 crates, 16 of which also build and run natively,
and two of them are freestanding: `no-os` (4,608 B from the Rust backend, 9,728 B from the compiler
that was itself bootstrapped) and `no-os-heap` (10,240 B, an arena of its own, and the first bare
crate that allocates).
## Baseline, re-measured 2026-12-26, after an image's entry point became the caller's name

v1.15 moves one word a build could not previously move: `AddressOfEntryPoint`. `--entry=NAME`
names the function the loader lands in, `en` empty keeps the old predicate and byte-identical
images, and a name that is no function or one that takes parameters is refused by name at exit 65
with no image written (`12 § 8.92`). `examples/no-os-entry` is the crate that measures it, and the
one thing this release spent an afternoon on is written down rather than tidied away: `substr` is
`(start, end)`, not `(start, count)`, and an assumed contract failed by returning the empty string
— which is also what "no flag" means.

`tools/karat` did not move at all this time (17,239 lines, 11 files). Everything that changed is
Karat: `bootstrap/karatn/src/main.krt` is 15,186 lines, 334 fn, 165 goals (+49 lines, +2 fn, +1
goal on the flag), `bootstrap/karatc/src/main.krt` is unchanged at 4,565 lines, 137 fn, 79 goals.

Fifteen gates, one binary, in chain order (all green; `diff`, `shape` and `census` build the same
`bootstrap/lexer` binary and run one after another rather than in parallel):

- `karat check` — 31 crates, 33 files, 0 errors, 4 warnings (all `W-0501`/`W-0502` in
  `bootstrap/karatn`; unchanged and not silenced, so `--deny-warnings` still exits 2 on them).
- `tests/agree.ps1` — 30 checks, 0 failures: 9 crates inside `karatc`'s subset, 17 refused with a
  named sentence (`no-os-entry` is the 30th, and both engines refuse it in their own words).
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 7/7 through `karat build`, 12 refused by name
  (`no-os-entry` is the twelfth: `a call to __store8: this unit declares no function of that name`).
- `karat check examples vendor bootstrap` — 32 crates, 34 files, 0 errors, 4 warnings (the four
  `W-0501`/`W-0502` in `bootstrap/karatn/src/main.krt`, unchanged since v1.13; `--deny-warnings`
  still exits 2 on them).
- `bootstrap/selfhost.ps1` — `stage1.c` 159,399 B, FNV-1a `D53FB452B7EE1D43`, `stage2.c` byte for
  byte, 4/4 test programs, header 91,653 B / 2,393 lines (`cgen.rs` changed, so the header was
  regenerated; `karatc` itself did not).
- `bootstrap/karatn.ps1` — 191/191 (stage 0 822,784 B, its own image 1,058,816 B, the `c` route
  833,035 B, `gui-demo`'s frames identical, the bare image 6,656 B with exit status 4950, a bare
  print's image 7,168 B writing 43 bytes on stdout and 28 on stderr, and the C that compiler writes
  for `karatn` 535,153 B).
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/native.ps1` — 26/26 fixtures.
- `tests/proofs.ps1` — 20 crates, 152 comparisons at `-Fuzz 60`, 0 failures.
- `bootstrap/no-os.ps1` — **four answers, and a console**: the Rust backend's 4,608 B and
  `karatn --bare`'s 9,728 B, both mapped at `140000000` (entries `1000` and `15C5`) and both reading
  the same 24 bytes out of the same 1 MiB window; `no-os-heap`'s 10,240 B image with three sections
  and 256 B of its arena used, 16 bytes agreed three ways; `no-os-entry`, one source built twice,
  entries `1570` and `16AA`, writing `MAIN` and `ALT!`; and `no-os-print`'s 7,168 B image with an
  import directory of `0/0` whose two streams are the crate's `expected` and `expected-err` byte for
  byte, beside the three refusals by name (`--entry=nope`, `--entry=put`, and a `number` printed
  under `--bare` at exit 65) each leaving no file on disk.
- `bootstrap/subset.ps1` — 10/10 by `karatc`, 8/8 by `karat build`, 12 refused by name.
- `tests/agree.ps1` — 31 checks, three engines agreeing.
- `bootstrap/diff.ps1` — 93 files, 179,551 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 93 files, 1,244 items, 1 declaration form outside the census, 0
  mismatches.
- `bootstrap/census.ps1` — 93 files, 817 functions, 17,144 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7, ending at 341,504 B for `karatc` with no Rust after stage 0.

Examples are 24 crates, 16 of which also build and run natively, and four of them are freestanding:
`no-os` (4,608 B from the Rust backend, 9,728 B from the compiler that was itself bootstrapped),
`no-os-heap` (10,240 B, an arena of its own, the first bare crate that allocates), `no-os-entry`
(one source, two images, two entry points, the first crate whose *build* chooses where the image
begins), and `no-os-print` (7,168 B, no import table, a console: the first crate whose bare image
says what it computed, in the same 43 and 28 bytes the evaluator and the `karat build` binary write).
## Baseline, re-measured 2026-12-27, after a kernel's first six instructions

v1.18 answers a question rung F had left open: which instructions can a Karat program write that no
call can express? `hlt`, `cli`, `sti`, `outb(port, byte)`, `inb(port)` and `rdtsc()` are names in a
bare image and nowhere else — `F4`, `FA`, `FB`, `0F 31` joined by `shl rdx, 32` / `or rax, rdx`, `EC`
then `movzx eax, al`, and `EE` after the port is staged in the frame — lowered at the site that
writes them beside `__store8`, not through `bare_carries`. Every engine with an operating system
refuses them by name: `karatn` in a sentence of its own at exit 65, and the `c` backend, the direct
backend and the evaluator each in theirs.

Two crates are that claim in both halves. `examples/no-os-clock` reads the counter twice around a
200-turn spin, and its 8,256 B image runs at `0x140000000` and writes `15428` into the window.
`examples/no-os-halt` is the half that is not run — objdump reads one `in al, dx`, one `out dx, al`,
one `hlt`, one `cli`, one `sti` and no `rdtsc` out of its 8,256 B, and the first jump after the `hlt`
goes back to or below the `hlt` itself, so the wait has no exit.

`tools/karat` did not move (17,239 lines, 11 files), and neither did `karatc`: the six names live in
the one engine the bootstrap does not compile from, so `stage1.c` is still 159,399 B and still hashes
`D53FB452B7EE1D43`. `bootstrap/karatn/src/main.krt` is 15,592 lines, 339 fn, 166 goals (+144 lines,
+2 fn on `machine_name`, `fail_machine` and the call site).
`tools/karat` did not move (17,239 lines, 11 files). Everything that changed is Karat:
`bootstrap/karatn/src/main.krt` is 15,448 lines, 337 fn, 166 goals (+106 lines, +2 fn, +1 goal on
the two flags and the two headers); `bootstrap/karatc/src/main.krt` unchanged at 4,565 / 137 / 79.

- `karat check` — 34 crates, 36 files, 0 errors, 4 warnings (the same four `W-0501`/`W-0502` in
  `bootstrap/karatn`; `--deny-warnings` still exits 2 on them, unchanged and not silenced).
- `tests/run.ps1` — 6/6 fixtures failed exactly as specified.
- `tests/agree.ps1` — 33 checks, 0 failures: 10 crates inside `karatc`'s subset, 19 refused with a
  named sentence, and the ladder's last rung producing the native image (1,072,128 B).
- `bootstrap/subset.ps1` — 10/10 through `karatc`, 8/8 through `karat build`, 14 refused by name.
- `bootstrap/selfhost.ps1` — `stage1.c` 159,399 B, FNV-1a `D53FB452B7EE1D43`, `stage2.c` byte for
  byte, 4/4; the runtime header 91,653 B / 2,393 lines, unchanged.
- `bootstrap/karatn.ps1` — 191/191 (stage 0 833,536 B, its own image 1,072,128 B, the `c` route
  837,878 B, the C it writes for `karatn` 542,325 B, `karatc`'s image 341,504 B and its C 159,399 B,
  `gui-demo`'s frames identical, the bare image 6,656 B with status 4950, the print image 7,168 B
  writing 43 and 28 bytes).
- `bootstrap/no-os.ps1` — six answers: the Rust backend's 4,608 B and `karatn --bare`'s 9,728 B at
  `140000000` (entries `1000` and `15C5`) reading the same 24 bytes; `no-os-heap` 10,240 B with
  three sections and 256 B of its arena used, 16 bytes three ways; `no-os-entry` entries `1570`
  and `16AA` writing `MAIN` and `ALT!`; `no-os-print` 7,168 B with no import table, 43 and 28 bytes
  on the two streams; **flat: 8,768 B at three addresses (0x140000000, 0x400000, 0x100000000),
  entry 0x605, 12 byte(s) of code carry the base**, with `--image=flat` alone refused in one
  sentence at exit 65 and no file written; and **machine: 8,256 B and 8,256 B — the clock read
  'rdtsc' twice and wrote '15428' at ring 3; the halt image carries one each of 'hlt', 'cli', 'sti',
  'out', 'in'**, with the four hosted engines' sentences measured beside it (exit 65, 3, 3, non-zero).
- `tests/native.ps1` — 26/26 over 328,704 B of image.
- `tests/proofs.ps1` — 20 crates, 152 comparisons at `-Fuzz 60`, 0 failures.
- `bootstrap/diff.ps1` — 95 files, 181,205 tokens, 0 mismatches.
- `bootstrap/shape.ps1` — 95 files, 1,260 items, 1 declaration form outside the census, 0 mismatches.
- `bootstrap/census.ps1` — 95 files, 828 functions, 17,315 statements, 0 mismatches.
- `bootstrap/gui.ps1` — 21/21.
- `bootstrap/ladder.ps1` — 7/7 (stage 0b 240,640 B of code, stage 1 542,325 B of C, stage 2 549,407 B, stages 3
  and 4 1,072,128 B, and stage 5 341,504 B for `karatc`), no Rust after stage 0.
- `tests/bench.ps1` — both engines agree, every kernel inside its ceiling.
- `docs/` — 13 files, 11,686 lines.
## Baseline, re-measured 2026-12-27, after a block could come back

`free(p)` and `arena_used()` exist in a bare image, and the price was two compiler defects that had
been invisible for as many as five versions. `emit_kzeros` and `emit_kbytes` both jumped *past* their
own zeroing loops, so `zeros` never zeroed and the kernel's zeroed pages hid it until a block could
be reused (`12 § 8.96`). And `S_CONST` held 341 rows: `main.krt` reached 349 `const` items, the
342nd row landed in the struct table, and `karatn` refused its own source with `cannot parse near
byte 88 (check 60)` at a position inside the `ui_prelude()` text that precedes the crate — which cost
a 495-second gate and three wrong hypotheses before the arithmetic `S_SD - S_CONST` over three words
was divided. The layout now sizes the seven item tables for a compiler compiling a compiler and
every write asks `room(n, base, per, end)` first, refusing with `check 99` (`12 § 8.97`). The repair
then produced images that exited **77** at `LBL_ALLOC_BAD` on their first allocation, because
`emit_kbytes` zeroed `n + 16` bytes (`bytes` requests the count plus sixteen) where it should zero
`n`: it reads slot 8 now, and the tail word survives.

`check examples vendor bootstrap --deny-warnings` exits 0 over **35 crates / 37 files**, 341 fn in
`karatn`, 166 goals, 4 warnings; `diff`/`shape`/`census` **96 files / 183,554 tokens / 1,279 items /
834 functions / 17,548 statements / 0 mismatches**; `tests/run.ps1` 6/6; `tests/native.ps1` 26/26
over 328,704 B; `bootstrap/selfhost.ps1` the C fixpoint at **95,478 B** (`981B1AB0E4359A36`) and 4/4;
`bootstrap/gui.ps1` 21/21; `bootstrap/subset.ps1` 10/10 + 8/8 with **15 refused** (the new row is
`no-os-free`); `tests/bench.ps1` inside every ceiling; `tests/agree.ps1` **19 checks / 0 failures**;
`bootstrap/ladder.ps1` 6/6; `bootstrap/no-os.ps1` **eight sections**.

`karatn` reports **52/52**: `karat native bootstrap/karatn` writes **849,408 B** (341 fn, 815,586 B
of x86-64, 764 strings) where v1.18's was 833,536 B, the `c` route writes `karatn-c.exe` at
**849,039 B**, and the fixpoint is **1,092,608 B** — identical byte for byte from the pipe, from an
argument, from the compiler's own file write and from the C route. The state array grew from 147,392
to **180,032** words (1,440,256 bytes) to hold the item tables: 1,536 functions, 1,024 constants, 512
structs, 4,096 fields, 2,048 methods, 1,024 struct constants, 512 string constants, 256 float
constants, 16,384 labels.

`bootstrap/no-os.ps1`'s eighth section is the feature's evidence and it is numbers: `arena_used` walks
0 → 64 → 160 → 352, stays 352 across two `free`-and-reuse pairs, is 576 after the fourth allocation,
the bump probe reads 592, every reused block reads zero, and the debug window is `0:8P00NNGC`. If your
run disagrees with this paragraph, one of the two is wrong — say which in your change.
## The gate that hung, 2026-12-27

`bootstrap/no-os.ps1` is green at **300 checks, 0 failures, ~18 s** and its eighth section prints
`free: 12,864 B, the bump pointer 592 B past the arena's start … '0:8P00NNGC' … 'racy'`. Two defects
stood in front of that, and both were in the harness, not in the compiler: `Disasm` piped `objdump`
through `2>&1` and 5,769 bytes of `.text` is 65,039 bytes of text, more than a pipe holds, so the
child blocked writing while the caller blocked waiting — eight `objdump.exe` children reading the
same file were the evidence, and the same command to a file exits in 0.5 s; and `Disasm-Lines` read
mnemonics with `[a-z.]`, so `ud2` parsed as `ud` plus `2` and "0 'ud2'" was a false zero over an image
that carries three. Both are fixed (`12 § 8.98`). When a parent waits on this gate the process can
outlive its own summary, because `Load-Run-Flat` runs the image inside the same pwsh: poll the log for
the last line instead of trusting `WaitForExit`. `diff` and `shape` both rebuild
`bootstrap/lexer/target/c/lexer.exe` and must not overlap — the second one gets `Permission denied`
at 3 s and passes alone in 34 s.
## Baseline, re-measured 2026-12-27, after the arena learned to take a step back

v1.20 adds `arena_mark()` and `arena_release(mark)` to a bare image: the first is the address the
next object will start at (`mov rax, [bump]`, `cmovz` to `BSS_HEAD` for the zero case), the second is
`cmp`/`cmovb` against the arena's head, the bump word written back and the free list emptied — a
release invalidates every block freed since the process began, which is the contract `12 § 8.99`
states rather than hides. `examples/no-os-mark` is the crate that shows it: window `0:88@8BV6P`, bump
464 (`arena_used` 448 — the pointer minus the sixteen bytes of head and word), the mark allocating
nothing, the release taking 320 to 160, the next `zeros(4)` carved at the mark (byte 6 reads 224),
`zeros(24)` taking it to 448, sums 6 and 552, and `racy` still at offset 24. Both hosted engines
refuse the crate by name and `bootstrap/subset.ps1` records it beside `no-os-free`.

`bootstrap/no-os.ps1` gains § 9 and, with it, two facts about calling an image that are now written
in the emitters' document: a host that has mapped and unmapped an image at a base cannot map a second
one at that base (so the mark image is built for `0x150000000` and called by a child process —
`-FlatProbe` — that writes the window, the probe and the bump pointer to `KARAT_FLAT_REPORT`), and a
host that has called an image cannot shut down (`GC.Collect` waits forever for a thread that never
reaches a safepoint), so the gate ends through `TerminateProcess(GetCurrentProcess(), status)` with
the status it means to report. Measured: the gate is 21.5 s, exits 0, and prints a ninth summary
line. Every file the gate writes now lives under `no-os-<pid>`, because the images outlive the
script.

`karat check examples vendor bootstrap` exits 0 over **28 example crates** (the two new ones are
`no-os-free` and `no-os-mark`); `bootstrap/subset.ps1` approves ten crates by `karatc` and refuses
eighteen by name, the two arena crates among them. The `expected` of the new crate was wrong on the
first run — `'N'` where the image wrote `'V'` — because the count had been read off the bump pointer
instead of measured as the pointer minus the head; the tool was right and the arithmetic was not, and
`CHANGELOG.md` keeps the episode for the reason the rule exists.



## Baseline, re-measured 2026-12-28, after a task table gave everything back

xamples/no-os-tasks is § 8.100: two zeros(4) tables a scheduler keeps for its whole life, four
tasks, three rounds, and inside each turn one rena_mark(), one zeros(8 + 4t), one sum and one
rena_release(mark). Its 12,352-byte flat image writes 4H@P2T0F=; into the window and leaves the
bump pointer at 144 — 16 for the arena's head and word, then the two 64-byte tables — so the count
after the last release is 128, exactly the tables, and nothing of the twelve requests is left. The
largest count any request reached is 320 (the tables' 128 plus the last task's 192-byte block) and
the four totals are 168, 594, 1,440 and 2,850.

The finding this version is worth keeping: **a mark is an address, not a count.** The first
xpected printed rena_mark() into byte 9 and the image wrote a different digit, because the mark
is ase + bump — the same crate writes 0x400090 at  x400000 and 0x160000090 at  x160000000.
rena_used() does not move when the image moves; a mark does. The crate prints the difference of
two marks, which is 0 to the byte at the end of the run, and § 8.100 writes both halves down.

ootstrap/no-os.ps1 grew section 10 — the image compiled beside the other two, called through
-FlatProbe in a process of its own at  x160000000 (the third base in the file), the window and
the 144-byte bump pointer and the image's cmove/cmovb all checked — and runs in 24 s with exit 0.
ootstrap/subset.ps1 gains the row, so it reports **10/10** by karatc, **8/8** by karat build
and **17 refused by name**; 	ests/agree.ps1 reports 36 checks / 0 failures with 10 crates inside
karatc's subset and 22 refused.

The other fourteen gates, measured in one serial run after this change: check examples vendor
bootstrap exits 0 over **37 crates / 39 files**, 4 warnings (the ootstrap/karatn pair,  7 Pass
137); 	ests/run.ps1 6/6; 	ests/native.ps1 26/26 over 328,704 B of image; ootstrap/selfhost.ps1
the C fixpoint and 4/4; 	ests/bench.ps1 inside every ceiling; ootstrap/gui.ps1 21/21;
ootstrap/diff.ps1 **98 files / 185,523 tokens / 0 mismatches**; ootstrap/shape.ps1 **98 files /
1,296 items / 0 mismatches**; ootstrap/census.ps1 **98 files / 847 functions / 17,724 statements /
0 mismatches**; 	ests/proofs.ps1 -Fuzz 30 20 crates / 122 comparisons / 0 failures;
ootstrap/ladder.ps1 7/7; ootstrap/karatn.ps1 **191/191** (313 s). One flake is recorded rather
than hidden: in that serial run shape.ps1 died in 2.8 s at ld: cannot open output file
bootstrap\lexer\target\c\lexer.exe: Permission denied — an existing image still open from the gate
before it — and passed in 47 s when run alone; nothing in the repository changed between the two.
## Baseline, re-measured 2026-12-28, after a bare image learned to print a number

`karatn`'s bare printer is the string printer one type further: the digits are assembled in the frame
and the write is the same `NtWriteFile`, so `println!("{}", n)`, `println!("{}", a < b)` and
`write_byte(c)` all work in an image with no import table, and `bare_why` is down to one row
(`{:.N}` on a double). `examples/no-os-num` is the crate: nine shapes, 74 bytes, identical from the
evaluator, from the `karat build` binary, from `karatc` + `cc` and from the 8,704-byte bare image
whose `.text` carries four `syscall`s — three writes and one exit — and whose entry point **ends the
process with status 0** — and so does the probe whose entry returns `i64`, whose value **is** the
status (41 → 41, 7 → 7, 0 → 0). One reading of a bare image was an artefact of a pipe and the other
of `WaitForExit` answering false for a process that had already exited; both are withdrawn, and
`00 § Open` is empty (`12 § 8.101`).

Two gate findings are the substance of this delivery. `krt_bytes_new` returned the allocator's memory
without zeroing it, so `bytes(n)` was not `n` zero bytes in the C backend; the row that caught it was
the alias row in `no-os.ps1`, and it failed at byte 2 of a PE header. It is `memset(p + 1, 0, n)` in
`cgen.rs` and in the regenerated `bootstrap/karatc/krt_runtime.h` (2,398 lines / 92,011 B), and the
row it became is "the same source built twice is the same image, byte for byte" (`12 § 8.102`).

The delivery also crossed a cap and then removed it: `tb` wrote into `zeros(1048576)`, `karatn`'s own
`.text` is 1,054,347 B, and the write landed at `index 1048576`. The code and image buffers are now
sized from the input — `len(src) * 4 + 262144` and twice that plus 192 KB — so the compiler's own
image is 1,105,408 B instead of the 1,092,608 B the previous baseline recorded.

`check examples vendor bootstrap` exits 0 over **38 crates / 40 files**, 0 errors and the four
long-standing `W-0501`/`W-0502` in `karatn`'s own source (`--deny-warnings` is therefore exit 2 and
has been since v1.21; the plain form is the exit-0 claim); `tests/run.ps1` 6/6;
`tests/agree.ps1` **37 checks / 0 failures** (11 crates inside `karatc`'s subset, 22 refused by
name); `bootstrap/diff.ps1` **99 files / 186,405 tokens / 0 mismatches**; `bootstrap/shape.ps1`
**99 files / 1,299 items / 0**; `bootstrap/census.ps1` **99 files / 850 functions / 17,822
statements / 0**; `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and
4/4; `tests/native.ps1` **26/26 over 328,704 B**; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123
comparisons / 0 failures**; `tests/bench.ps1` inside every ceiling; `bootstrap/ladder.ps1` **7/7**
(`karatc` writes 556,665 B of C for `karatn`); `bootstrap/karatn.ps1` **191/191** — stage 0 859,648 B
(native) and 857,849 B (C route), the fixpoint image **1,105,408 B** from the pipe, from a filename,
from the compiler's own `write_bytes` and again from the compiler that image is.

`bootstrap/subset.ps1` **11/11 by `karatc`, 8/8 by `karat build`, 17 refused** (the eleventh is
`no-os-num`, whose 74 bytes survive `cc`), and `bootstrap/no-os.ps1` reports **353 rows, 0 known, 0
failures**, its eleventh section being the number: the image's size, `.text` offset, four `syscall`s,
one `0x2c`, and `{:.2}` refused with 65. One flake is recorded rather than hidden: that gate printed
`karatn: 191/191` and then did not return, the same shape `R145-03` measured — a host that has called
an image cannot always shut down — so it is run on its own and its summary is the result.
## Baseline, re-measured 2026-12-28, after a second context learned to switch

`karatn`'s bare images can now hold **two stacks** and move between them. `__ctx_new(entry, words,
arg, parent)` builds an eight-word frame at the top of an arena block — `r15` = parent, `r14` = the
handle, `r13` = entry, `r12` = the argument, `rbp` = 0, `rbx` = 0, and the trampoline's address —
and returns a one-element `[i64]` whose element 0 is the fresh `rsp`; `__ctx_switch(from, to)`
pushes six callee-saved registers, stores `rsp` into `from[0]`, loads `to[0]`, pops the six and
`ret`s into the other stack. The function a context runs is fixed at `(arg: i64, me: [i64], parent:
[i64]) -> i64`, and its `return` ends the process with that value: there is no supervisor and this
delivery does not invent one. `examples/no-os-ctx` is the crate — two contexts, three rounds each,
**9,216 B**, **34 bytes** on stdout equal to its `expected`, **exit 3**, `objdump` counting five
`syscall`s, two `mov $0x2c,%eax`, one `call *%rax`, one `mov $-1,%rcx` and two absolute code
addresses in `.text` (`12 § 8.103`). Both names are emitted only when the source uses them
(`names_ctx` runs before `emit_runtime`), which the delivery proves with two images that did not
move: `no-os` 10,752 B and `no-os-num` 8,704 B.

Two claims in the record were corrected by the machine. `§ 8.70`'s exit passed handle `0` and called
it "the calling process"; the kernel answers `STATUS_INVALID_HANDLE`, the syscall returns, and the
`leave; ret` under it has always been what ends a bare image — which is why the status has always
been `main`'s value. A trampoline has no `leave` to take, so its exit is `NtTerminateProcess(-1,
status)`; a *called* image keeps handle `0`, and that difference is the protocol `§ 8.90`'s patch
marks. And `mov rax, r13` was assembled `tb(76); tb(139)` — `0x8B` with `ModRM.reg = 5` loads
`r13`, so the bytes said `mov r13, rax` and the trampoline called garbage; `137` is the fix. The
third defect was a name: `operand_is_str` asked whether a *name* was a string-returning builtin
before asking whether a local had that name, so a parameter spelled `arg` was printed as a pointer
to `4` and the image died; the crate keeps that spelling on purpose.

`check examples vendor bootstrap` exits 0 over **39 crates / 41 files**, 0 errors and the four
long-standing `W-0501`/`W-0502` in `karatn`'s own source (`--deny-warnings` is therefore exit 2; the
plain form is the exit-0 claim); `tests/run.ps1` 6/6; `tests/agree.ps1` **38 checks / 0 failures** (11
crates inside `karatc`'s subset, 23 refused by name); `bootstrap/diff.ps1` **100 files / 189,128
tokens / 0 mismatches**; `bootstrap/shape.ps1` **100 files / 1,314 items / 0**; `bootstrap/census.ps1`
**100 files / 859 functions / 18,094 statements / 0**; `bootstrap/selfhost.ps1` the C fixpoint at
**159,399 B** (`D53FB452B7EE1D43`) and 4/4, the runtime header still 92,011 B; `tests/native.ps1`
**26/26 over 328,704 B**; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123 comparisons / 0 failures**;
`tests/bench.ps1` inside every ceiling; `bootstrap/ladder.ps1` **7/7** (`karatc` writes 567,642 B of
C for `karatn`, and as machine code 341,504 B); `bootstrap/karatn.ps1` **191/191** — stage 0
879,616 B (native) and 875,280 B (C route), the fixpoint image **1,131,008 B** from the pipe, from a
filename, from the compiler's own `write_bytes` and again from the compiler that image is;
`bootstrap/subset.ps1` **11/11 by `karatc`, 8/8 by `karat build`, 18 refused**; `bootstrap/gui.ps1`
**21/21**; `bootstrap/no-os.ps1` **369 rows, 0 known, 0 failures**, its twelfth section being the
second context.

`karatn` itself: source **596,648 B / 16,462 lines / 350 functions / 167 goals**, `karat build`
**875,280 B** (`202 proved / 1475 kept · index 0 / 1059 / 448`), `karat native` **879,616 B** (350
fns, 845,696 B of x86-64, 769 strings), its own image **1,131,008 B**. What it still is not: no
preemption, no switch from an interrupt, no TLS, no floating-point state in a context, no guard page
under one — the first two need a timer and an interrupt table.

## Baseline, re-measured 2026-12-28, after a context learned to finish

`v1.23` ended with a hole it named rather than hid: a context that **returns** ends the process,
because no supervisor exists to hand its value back. `v1.24` is the other ending. `__ctx_exit(me)`
writes `1` into the handle's third element — the handle is **three elements** now, `[0]` the stack
pointer, `[1]` the parent (read from there and not from `%r15`, because callee-saved is a promise to
the caller), `[2]` `0` live / `1` done — saves this `rsp` into `[0]`, loads the parent's `rsp` out of
its `[1]` and `ret`s into the parent's own switch. It is 23 instructions and 60 bytes, `0x140001884`
through `0x1400018bf`, with no frame of its own. `__ctx_switch` grew two guards before it loads a
stack pointer (`0x14000182f` for a finished context, `0x14000183d` for a block nothing ever saved)
and `__ctx_exit` one (`0x140001895` for a root with no parent); each of the three ends the process
with **status 72 and no words**, because neither routine has a frame to assemble a sentence in.
`examples/no-os-super` runs root → mid → leaf: 9,728 B, no import table, 119 bytes on stdout equal
to its `expected`, exit 7, six `syscall`s / three `mov $0x2c,%eax` / two `mov $-1`. `examples/no-os-ctx`
had to change its root from `zeros(1)` to `zeros(3)` — the guard reads `root[2]`, and an
out-of-bounds read had made the v1.23 crate exit 72 instead of 3 — and its 34 bytes and status 3
did not move.

The bug of the delivery, recorded because it looked like a comment: `mov qword [rcx+24], 1` emitted
as `48 C7 41 18 01`, where `C7 /0` takes a sign-extended imm32 and the decoder swallowed the next
instruction as the immediate, so the state word became `0xffffffffc18b4801` and the crate printed
`mid sees leaf state -1047836671`; the fix is `mov $0x1,%eax; mov %rax,0x18(%rcx)`, and `objdump`
is what found it. `§ 8.103` was corrected in place — one element → three, five `syscall`s / two
`mov $0x2c` / one `mov $-1` → six / three / two, and "the next delivery's problem" (a timer and an
interrupt table) was the wrong promise, because this delivery spent itself on the ending.

`check examples vendor bootstrap` exits 0 over **40 crates / 42 files**, 0 errors and the four
long-standing `W-0501`/`W-0502` in `karatn`'s own source (`--deny-warnings` is therefore exit 2; the
plain form is the exit-0 claim); `tests/run.ps1` 6/6; `tests/agree.ps1` **39 checks / 0 failures** (11
crates inside `karatc`'s subset, 24 refused by name, the last three rows the ladder); `bootstrap/diff.ps1`
**101 files / 190,379 tokens / 0 mismatches**; `bootstrap/shape.ps1` **101 files / 1,323 items / 0**
(1 declaration form skipped); `bootstrap/census.ps1` **101 files / 865 functions / 18,220 statements /
0**; `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`), stage 2 353,074 B,
4/4, the runtime header still 92,011 B; `tests/native.ps1` **26/26 over 328,704 B**;
`tests/proofs.ps1 -Fuzz 30` **21 crates / 123 comparisons / 0 failures**; `tests/bench.ps1` inside
every ceiling; `bootstrap/ladder.ps1` **7/7** — `karat build` 422,838 B, the C for `karatn`
**571,989 B**, one `cc -O2` 566,294 B, the image **1,141,248 B** from that compiler and the same from
the one it wrote, and `karatc` as machine code **341,504 B** writing the same 571,989; `bootstrap/karatn.ps1`
**191/191** — stage 0 **887,808 B** (native) and **881,892 B** (C route), the fixpoint image
**1,141,248 B** from the pipe, from a filename, from the compiler's own `write_bytes` and again from
the compiler that image is; `bootstrap/subset.ps1` **11/11 by `karatc`, 8/8 by `karat build`, 19
refused**; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **394 rows, 0 known, 0 failures**, its
thirteenth section the ending.

`karatn` itself: source **603,578 B / 16,620 lines / 353 functions / 167 goals**, `karat build`
**881,892 B** (`202 proved / 1480 kept · index 0 / 1065 / 452`), `karat native` **887,808 B** (353
fns, 853,923 B of x86-64, 770 strings), its own image **1,141,248 B**. What it still is not: no
preemption, no switch from an interrupt, no supervisor that frees a finished context's stack (one
arena block leaks per finished context), no TLS, no floating-point state in a context, no guard page
under one — the first two need a timer and an interrupt table, which this delivery did not build.

## Baseline, re-measured 2026-12-28, after a bare image ran a queue

`v1.24` built an ending and no program used it for what an ending is for. `v1.25` is the first
scheduler: `examples/no-os-slice` makes three contexts from the same `task` body with arguments
1, 2 and 3, and the root walks `a, b, c` five times, handing a turn only to a context whose state
word — the `[2]` that `__ctx_exit` writes — is still `0`, because a switch into a finished context
is the refusal and status 72. A task takes four slices of eight units of work and switches back
between the first three, exiting instead of the fourth. The image is **10,752 B**, `PE32+`,
import directory `(0, 0)`, no `kernel32`; it writes **187 bytes** equal to its `expected` with an
empty stderr and exits **12**, `main`'s value and the number of switches; `objdump` counts six
`syscall`, three `mov $0x2c,%eax`, two `mov $-1`, one `call *%rax`, two `rdtsc`, five `ud2` and
61 `movabs`.

The quantum is **a budget of work and not of time**, and the crate says why in its header: a slice
that ended on a clock would end at a different instruction on every machine, and a gate compares
bytes. `rdtsc` is the witness, not the decider — one read at each task's entry and one at its exit,
printed as `clock 1` when the difference was positive — and the numbers are arithmetic a reader
can check: one unit is `2340 + 40 * ((a + k) % 7)` over eight `k`, so a slice is 19,600 / 19,640 /
19,680 and four slices 78,400 / 78,560 / 78,720.

The bug of the delivery, recorded because it was a sentence the crate had to learn: the first
draft kept `slices`, `work` and `cycles` in `me[3]`, `me[4]` and `me[6]`, and the image was gone
with **0xC000001D** and nothing on either stream — `__ctx_new` builds `zeros(3)`, `me[3]` is an
index off the end, and the index check turns it into `ud2`. Five probes narrowed it (a print; one
switch and one exit; three handles in a loop; a write and a read of `me[3]`; a `while` on `me[3]`),
and counters are locals: the handle belongs to the routines and a program reads it.

**The ring boundary is measured now, and the status is 0xC0000096.** `§ 8.95` had asserted since
v1.18 that a ring-3 image executing `cli` "would end the process", with no run behind it. Three
one-instruction programs — `cli()`, `hlt()`, `sti()` — each **7,168 B** with no import table, each
run as a process, each end with `STATUS_PRIVILEGED_INSTRUCTION` and nothing on either stream; section
9 proves the bytes are `FA`, `F4`, `FB`, so the fault is the machine's. `lidt` is the same class of
instruction, which is why an interrupt table belongs to a milestone and not to a process. `§ 8.95`
keeps its paragraph and gains a "measured at v1.25" block where it used to reason; `§ 8.105` is
the delivery itself, and it lists what a preemptive slice would still need: an interrupt table at
ring 0, a timer (PIT or APIC), a planner that chooses at the interrupt rather than at the return,
and a way back into ring 3 (`iretq` behind a TSS), because this switch is a `ret` in the caller's
own ring.

`check examples vendor bootstrap` exits 0 over **41 crates / 43 files**, 0 errors and the four
long-standing `W-0501`/`W-0502` in `karatn`'s own source (`--deny-warnings` is exit 2; the plain
form is the exit-0 claim); `tests/run.ps1` 6/6; `tests/agree.ps1` **40 checks / 0 failures** (11
crates inside `karatc`'s subset, **25** refused by name); `bootstrap/diff.ps1` **102 files /
190,827 tokens / 0**; `bootstrap/shape.ps1` **102 files / 1,330 items / 0** (1 declaration form
skipped); `bootstrap/census.ps1` **102 files / 868 functions / 18,263 statements / 0**;
`bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`), stage 2 353,074 B,
4/4; `tests/native.ps1` **26/26 over 328,704 B**; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123
comparisons / 0 failures**; `tests/bench.ps1` inside every ceiling; `bootstrap/ladder.ps1` **7/7**
— `karat build` 422,838 B, the C for `karatn` **571,989 B**, one `cc -O2` 566,294 B, the image
**1,141,248 B** from that compiler and the same from the one it wrote, `karatc` as machine code
**341,504 B**; `bootstrap/karatn.ps1` **191/191**; `bootstrap/subset.ps1` **11/11 by `karatc`,
8/8 by `karat build`, 20 refused**; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **426
rows, 0 known, 0 failures**, its fourteenth section the ring boundary and its fifteenth the queue.

`karatn` is untouched by this delivery: source **603,578 B / 16,620 lines / 353 functions / 167
goals**, `karat build` **881,892 B** (`202 proved / 1480 kept · index 0 / 1065 / 452`), `karat
native` **887,808 B** (353 fns, 853,923 B of x86-64, 770 strings), its own image **1,141,248 B**.

What the compiler still is not, in the order a scheduler would hit them: no preemption and no
switch from an interrupt (needs a table and a timer), no supervisor that frees a finished context's
stack (one arena block leaks per finished context), no TLS, no floating-point state in a context,
no guard page under one. And two shapes its own front end still will not parse, recorded here so
the next delivery does not read them as its own defect: an empty function body (`cannot parse near
byte 10 (check 60)`) and a body ending in `return 0` with no tail expression (`cannot parse near
byte 65 (check 0)`).

## Baseline, re-measured 2026-12-28, after an interrupt table became a table

`v1.25` measured the ring boundary for `cli`, `hlt` and `sti` and then only *asserted* the
fourth case — "`lidt` is a ring-0 instruction". `v1.26` lowers `lidt` and `sidt` and runs
them, and the assertion was half right: `lidt` ends a ring-3 process with **0xC0000096** and
`sidt` ends it with **0xC0000005**, because the instruction *executed* and its store faulted —
address 4,096 is reserved and never mapped, and this machine does not enforce UMIP. A process may
read the interrupt descriptor table it may not install; the crate that says so is
`examples/no-os-idt`, 256 gates of `zeros(512)` counted by `len`, 8,192 B of image, 45 B on
stdout and status 0xC0000005, byte-identical from both compilers.

`check examples vendor bootstrap --deny-warnings` exits 0 over **42 crates / 44 files**, 0 error,
4 warning (the `W-0501`/`W-0502` in `karatn`'s own source); `diff` **103 files / 191,042
tokens / 0**; `shape` **103 files / 1,332 items / 0** (1 skipped form); `census` **103 files /
869 functions / 18,286 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1` **41 checks / 0
failures** (11 crates inside `karatc`'s subset, 26 refused by name); `tests/native.ps1`
**26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123 comparisons /
0**; `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/selfhost.ps1` the C
fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4 — `karatc`'s source did not change, which
is why those two numbers did not move; `bootstrap/karatn.ps1` **191/191** with stage 0 at
**888,832 B** (353 fn) and the self-compiled image at **1,142,784 B**, identical from the pipe,
from an argument, from the compiler's own file write and from the C route; `bootstrap/ladder.ps1`
**7/7** — 882,404 B `karatc` → **572,675 B** of C for `karatn` → one `cc` → 566,806 B →
1,142,784 B of machine code → the same 1,142,784 B from the compiler that image is; and
`bootstrap/subset.ps1` **11/11 + 8/8 + 21 refused**; `bootstrap/gui.ps1` 21/21;
`bootstrap/no-os.ps1` **451 ok / 0 fail**.

Two front-end limits cost time in this delivery and are still there: a function body that is empty
fails `cannot parse near byte 10 (check 60)` and a body ending in `return 0` with no tail
expression fails `cannot parse near byte 65 (check 0)` (`07` R150-09). And the crate that
wanted an address could not name one: `[i64]` is an address and a length at run time with no cast
to a number, so `lidt`/`sidt` take a literal page (`12 § 8.106` records the limit; a
`__addr(x)` builtin is not this delivery's).
## Baseline, re-measured 2026-12-28, after a gate was written into the table

`12 § 8.106` ended by saying the address `lidt` takes had to be a literal "because an image has no
way to name one of its own buffers", and that was wrong: `__bptr` answers a block's first payload
byte (`12 § 8.68`) and carries no bare-image gate, so a bare image could always point at its own
array. `examples/no-os-gate` is the crate that says so: a `zeros(512)` table, sixteen `__store8`
that write gate 0 (offset from `__caddr(handler)`, selector 8, type `0x8E`, six zero bytes), sixteen
`__load8` that read every field back and compare it, and four printed `true`s — after a byte-by-byte
probe that establishes `__bptr` named the block the crate declared. The image is **13,824 B**, `PE32+`,
import directory `(0, 0)`, no `kernel32`; **176 B** on stdout equal to its `expected`, nothing on
stderr, status **0xC0000096**; one `0f 01 18`, no `0f 01 08`, sixteen one-byte stores `88 11`, and
the same 13,824 bytes from both compilers. `bootstrap/no-os.ps1` gains §17 and `-KaratnNative` and
reports **470 ok / 0 fail** (was 451); `bootstrap/subset.ps1` lists the crate among the refused —
**22 refused** (was 21) — with `karatc`'s own type error at the `let` that would hold the address
(`12 § 8.107`).

`check examples vendor bootstrap` exits 0 over **43 crates / 45 files**, 0 error, and the four
`W-0501`/`W-0502` warnings in `bootstrap/karatn/src/main.krt` are still the only warnings in the
tree; `diff` **104 files / 191,696 tokens / 0**, `shape` **104 files / 1,337 items / 0**, `census`
**104 files / 871 functions / 18,332 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1`
**42 checks / 0 failures** (11 crates within `karatc`'s subset, 27 refused with a named error);
`tests/native.ps1` **26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123
comparisons / 0 failures**; `tests/bench.ps1` four kernels inside their ceilings;
`bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4;
`bootstrap/karatn.ps1` **191/191**; `bootstrap/ladder.ps1` **7/7**; `bootstrap/subset.ps1`
**11/11** compiled and identical to `karat run`, **8/8** by the `c` backend, **22 refused by name**;
`bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **470 ok / 0 fail**. `docs/` is 13 files,
13,062 lines.


## Baseline, re-measured 2026-12-29, after `iretq` popped a frame a crate wrote

`examples/no-os-iret` is the thirty-sixth crate and the first one that returns *from* a frame
rather than into one. It computes both indexes out of its own block — the return slot at word
**1029** (`(h0 + 48 - sa) / 8`, because `__ctx_switch` pushes six registers and returns into
`+48`) and the five-word frame at word **901** (`(h0 - 976 - sa) / 8`, because `hop`'s prologue
reserves 1,024 bytes) — writes `__caddr(landed) / 51 / 2 / sa + 12288 / 43` into it, prints the
arithmetic, and hands over. **10,752 B**, `PE32+`, import directory `(0, 0)`, 112 B of stdout equal
to `expected`, status **0xC0000096** (that is `fin`'s `hlt`, not a fault), `hop returned` and
`switch returned` absent; one `48 cf` in the image; both compilers write the same bytes. The
one-instruction probe `fn main() -> i64 { iretq(); 0 }` is **7,168 B** and answers **0xC0000005**
instead: same instruction, no frame. The trap that cost the day is alignment, not arithmetic:
`__bptr`'s payload sits 8 past a 64-byte header, so `sa ≡ 8 (mod 16)`; `h0 = sa + 8192` put the
frame one word low once `hop`'s `and rsp, -16` moved `rsp` from `h0 + 48` to `h0 + 40`. `h0 = sa +
8184` is the fix, and `12 § 8.108` is where it is written down.

`karat check examples vendor bootstrap` **44 crates / 46 files, 0 error, 4 warning** (the four are
`karatn`'s own `W-0501`/`W-0502`); `diff` **105 files / 192,077 tokens / 0**, `shape` **105 files /
1,344 items / 0**, `census` **105 files / 875 functions / 18,370 statements / 0**; `tests/run.ps1`
6/6; `tests/agree.ps1` **43 checks / 0 failures** (11 crates within `karatc`'s subset, 28 refused
with a named error); `tests/native.ps1` **26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz
30` **21 crates / 123 comparisons / 0 failures**; `tests/bench.ps1` four kernels inside their
ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4;
`bootstrap/karatn.ps1` **191/191**, with `karatn`'s own C now **572,876 B**; `bootstrap/ladder.ps1`
**7/7** — stage 1 **572,876 B** of C, stage 2 **567,318 B**, stage 3 and the fixpoint **1,143,296 B**
(the compiler reproduces itself with no C compiler), `karatc` as machine code **341,504 B**;
`bootstrap/subset.ps1` **11/11** compiled and identical to `karat run`, **8/8** by the `c` backend,
**23 refused by name**; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **497 ok / 0 fail**
(§18 adds twenty-seven rows over the two new images and one hosted refusal). `docs/` is 13 files,
**13,268 lines**.

## Baseline, re-measured 2026-12-29, after `lgdt` loaded a table a crate builds

`lgdt` is `0F 01 /2` — the third member of the family `sidt` (`/1`) and `lidt` (`/3`) belong to, and
one code path with a nibble at the end: `tb 15; tb 1`, then `tb 16` (`0x10`) for `lgdt` where `lidt`
writes `0x18`. `machine_name` reads ten names now, and a hosted image refuses the tenth with
``karatn: `lgdt` is a machine instruction, and this image has an operating system (12 § 8.95)``,
exit 65, no image written. `examples/no-os-gdt` is the crate: `zeros(10)` is an eighty-byte table of
ten descriptors laid out where this process's own selectors already point (`CS` `0x33` is descriptor
6, `SS` `0x2B` descriptor 5, both read out of a real frame in `12 § 8.108`), ring-0 code and data at
1 and 2, zero at 0, 3 and 4, and at 8 and 9 a sixteen-byte 64-bit available TSS descriptor whose base
is `__bptr(t)`'s answer written one `__store8` at a time and reassembled with the halves summed
apart (`tss base ok true`). `limit 79` is `len(g) * 8 - 1`, the TSS limit 103 is one less than its
104-byte structure, the image is **17,920 B**, `PE32+`, import directory `(0, 0)`, no `kernel32`, **238
B** of stdout equal to `expected`, nothing on stderr, status **0xC0000096**; one `0F 01 10` in the
image and no `0F 01 18`/`0F 01 08`; both compilers write the same 17,920 B. The one-instruction probe
`fn main() -> i64 { lgdt(0); 0 }` is **7,168 B** and answers the **same 0xC0000096** — address zero is
never read, which is the finding `12 § 8.108`'s `iretq` probe (`0xC0000005`) could not make: a
privilege fault is decided before the operand.

`karat check examples vendor bootstrap` **45 crates / 47 files, 0 error, 4 warning** (the four are
`karatn`'s own `W-0501`/`W-0502`); `diff` **106 files / 193,120 tokens / 0**, `shape` **106 files /
1,351 items / 0**, `census` **106 files / 876 functions / 18,433 statements / 0**; `tests/run.ps1`
6/6; `tests/agree.ps1` **44 checks / 0 failures** (11 crates within `karatc`'s subset, 29 refused
with a named error); `tests/native.ps1` **26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz
30` **21 crates / 123 comparisons / 0 failures**; `tests/bench.ps1` four kernels inside their
ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4
(`karatc`'s own source did not move); `bootstrap/karatn.ps1` **191/191**, with `karatn` at
**889,856 B** from the direct backend (353 functions) and **882,916 B** through `c`, and `karatn`'s
own C at **573,042 B**; `bootstrap/ladder.ps1` **7/7** — stage 1 **573,042 B** of C, stage 2
**567,318 B**, stage 3 and the fixpoint **1,143,296 B**, `karatc` as machine code **341,504 B**;
`bootstrap/subset.ps1` **11/11** compiled and identical to `karat run`, **8/8** by the `c` backend,
**24 refused by name**; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **525 ok / 0 fail**
(§19 adds twenty-eight rows: the crate's bytes and transcript, the status twice, the three ModRM
bytes, the two builds agreeing, and six engines' refusals). `docs/` is 13 files, **13,469 lines**.
## Baseline, re-measured 2026-12-29, after a vector learned to shrink

`.pop` and `.clear` are lowered by the `c` backend (v1.30), and the empty `pop` is a decided
question rather than a deferred one: it is the read at `n - 1`, so it answers
`error[E-0700]: index -1 is out of bounds for length 0` with status 70 in both engines, which is
the obligation `12 § 8.7` already has (`12 § 8.110`). The crate written to prove it found a worse
defect in its own first line — `println!("{} {}", v.len(), v.pop())` printed `len 4` from the
evaluator and `len 3` from the image, because every pre-statement was flushed above the whole
statement — and that is fixed in three shapes: format slots, call/method arguments and binary
operands each capture the value where it was read (`12 § 8.111`). `&&`/`||` stay `(l && r)`:
a probe shows both engines are eager about the right operand, so there is no short-circuit to
preserve.

`check examples vendor bootstrap --deny-warnings` exits 0 over **46 crates / 48 files** (0 error,
4 warning — the four `W-0501` in `karatn`'s own source); `diff` **107 files / 193,451 tokens / 0**;
`shape` **107 files / 1,354 items / 0** (one declaration form skipped); `census` **107 files / 878
functions / 18,463 statements / 0**; `tests/run.ps1` 6/6; `tests/agree.ps1` **45 checks / 0
failures** (11 crates within `karatc`'s subset, 30 refused with a named error); `tests/native.ps1`
**26/26** over 328,704 B of image; `tests/proofs.ps1 -Fuzz 30` **22 crates / 133 comparisons / 0
failures** (`vec-order-slot`, `vec-order-args`, `vec-order-binop`, `vec-clear` and `pop-empty` are
the five new ones); `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/selfhost.ps1`
the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4, with `bootstrap/karatc/krt_runtime.h`
at **92,892 B** — it drifted by 19 lines when `krt_arr_pop` and `krt_arr_clear` joined the runtime,
and the gate's first check caught it before it reached the fixpoint; `bootstrap/karatn.ps1`
**191/191**, with `karatn` at **889,856 B** from the direct backend and **882,916 B** through `c`,
and `karatn`'s own C at **573,042 B**; `bootstrap/ladder.ps1` **7/7** — stage 1 **573,042 B** of C,
stage 2 **567,318 B**, stage 3 and the fixpoint **1,143,296 B**, `karatc` as machine code
**341,504 B**; `bootstrap/subset.ps1` **11/11** compiled and identical to `karat run`, **9/9** by
the `c` backend (`vec` is the ninth), **25 refused by name**; `bootstrap/gui.ps1` **21/21**;
`bootstrap/no-os.ps1` **525 ok / 0 fail**. `docs/` is 13 files, **13,643 lines**.
## Baseline, re-measured 2026-12-29, after a vector learned to be edited in the middle

`insert` and `remove` are in both engines now, and they were a language gap rather than a backend
one: neither name existed in the evaluator, so `12 § 8.8`'s `karat native` row and `karatc`'s refusal
were refusals of a method that nothing could lower yet. `krt_arr_grow` kept one doubling rule for
`push` and `insert`; `krt_arr_remove` copies into a caller slot *before* the shift, because a pointer
would be pointing at the neighbour by the time it was read. `insert` takes `0 <= i <= n` (so `i == n`
is an append) and `remove` takes `0 <= i < n`; both answer `error[E-0700]: index N is out of bounds
for length M` and status 70, the sentence the bounds obligation already had (`12 § 8.112`).

`check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates / 22 files**;
`diff` **107 files / 193,653 tokens / 0**; `shape` **107 files / 1,355 items / 0**; `census`
**107 files / 879 functions / 18,480 statements / 0**; `tests/run.ps1` 6/6; `tests/native.ps1`
**26/26** over 328,704 B; `tests/proofs.ps1 -Fuzz 30` **22 crates / 141 comparisons / 0**;
`tests/bench.ps1` four kernels inside their ceilings; `tests/agree.ps1` **45 checks / 0 failures**;
`bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4, with
`krt_runtime.h` at **94,980 B / 2,458 lines**; `bootstrap/ladder.ps1` **7/7**; `bootstrap/karatn.ps1`
**191/191**; `bootstrap/subset.ps1` **11/11 + 9/9 + 25 refused**; `bootstrap/gui.ps1` **21/21**;
`bootstrap/no-os.ps1` **525 ok / 0 fail**. `examples/vec` is 111 lines including its 29-line header,
prints 16 lines, and its binary is 270,989 B from 82,095 B of C with `index: 0 proved, 5 kept,
5 assumed`; `karatc` refuses it in 20 errors at line 39 after writing 5,154 B.

`tests/proofs.ps1` grew four cases (`vec-middle`, `vec-middle-struct`, `insert-past-end`,
`remove-past-end`) and then a fifth (`vec-middle-order`, the argument-order shape one level inside a
call). Two documents were the only place a stale number could hide: `12 § 8.110`'s table of this
crate and `00 § Canonical numbers`'s `tools/karat` size, which had been 17,239 / 6,708 since before
`native.rs` grew and is now 17,492 / 6,912.

## Baseline, re-measured 2026-12-29, after a `Color` stopped being a pixel

The row `12 § 8.8` had listed as "`{}` on a runtime value (`Color`, `Rect`) — no rendering in the
`c` backend" turned out to have the wrong reason. The evaluator had printed both since they existed,
as ordinary struct values; the `c` backend had known their field lists; what it had *not* done was
define `krt_color` and `krt_rect` outside the window runtime, which only a `use ui` crate compiles.
So `println!("{} {}", Color::WHITE.r, …)` in a console crate emitted C naming a type nothing defined,
`cc` said `'krt_color' undeclared`, and `karat build` reported **a bug in the backend** with exit 1 —
the one thing `§ 4` forbids, reachable without a window. Two typedefs moved into the base runtime,
then `krt_show_nv_Color` and `krt_show_nv_Rect` were added (the `nv_` prefix keeps a crate's own
`Color` on `krt_show_S_Color`), `str_of` and `show_add` learned the two names, and the refusal
narrowed to handles — `App` and `Canvas`, whose value is an address (`12 § 8.113`).

Found under the same stone: `format!` had been emitting `krt_buf buf; krt_buf_init(&buf);` *below*
the literal it built since v1.30, because `§ 8.111`'s `pre` drain moved the declaration into the
first slot's position — `'buf_3' undeclared`. No crate in the tree wrote text before a slot; a
`format!("in a format! {}", c)` did. The fix is an order (lines, then declaration, then lines) and
the rule is "a builder declares after it knows where the statements go" (`12 § 8.114`). And a third,
mine: `krt_show_nv_Rect` first passed `11` for the ten-byte `"Rect { x: "`, one byte past the literal
— `krt_buf_lit(&b, s)` `strlen`s it now, so no printer counts a literal by hand.

`check examples vendor bootstrap --deny-warnings` exits 0 over **46 crates / 48 files, 0 error /
4 warning**; `diff` **107 files / 193,653 tokens / 0**, `shape` **107 / 1,355 / 0**, `census`
**107 / 879 functions / 18,480 statements / 0**, `tests/run.ps1` **6/6** — all four unchanged,
because this version adds no Karat source, only runtime text and emitter paths. `tests/proofs.ps1
-Fuzz 30` **22 crates / 149 comparisons / 0 failures** (141 → +8 for `color-print`, `rect-print`,
`color-in-struct`, `format-text-before-slot`, each compared against `-ftrapv` and the evaluator);
`krt_runtime.h` **97,093 B / 2,502 lines** (94,980 / 2,458), which `selfhost.ps1` checks first;
`tests/native.ps1` **26/26 over 328,704 B**; `tests/agree.ps1` **45 checks / 0 failures** (11
within `karatc`'s subset, 30 refused); `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B**
(`D53FB452B7EE1D43`) and 4/4; `bootstrap/ladder.ps1` **7/7**; `bootstrap/karatn.ps1` **191/191**;
`bootstrap/subset.ps1` **11/11 + 9/9 + 25 refused**; `bootstrap/gui.ps1` **21/21**;
`bootstrap/no-os.ps1` **525 ok / 0 fail**; `tests/bench.ps1` inside its ceilings. `docs` is
**13,910 lines**; `tools/karat` **17,567 lines** in 11 files (`cgen.rs` 6,987). The two documents
that had to move with it were `00 § Canonical numbers` (the `tools/karat` size, the 149, the
documents' line count) and the tables of `12 § 8.8` and `12 § 8.64`.

## Baseline, re-measured 2026-12-29, after `str` learned to answer three questions

The three methods a text program asks of a path or a log line — does this end with that, where is
this, and what is this with that replaced — existed in neither engine. What existed was a row in
`cgen::expr_ty` that answered `bool` for `ends_with`, so `karat build` printed `` `ends_with` is not
a method the `c` backend implements `` and the evaluator printed `error: runtime: strings have no
method`, while `karat check` (which types a method call without resolving its name) reported
`0 error(s)`. Three methods landed in both engines in one version: `ends_with` inlined to one
`strlen`/`strcmp` comparison, `krt_str_find` answering a byte offset or `-1` the way `byte_at`
answers a number out of range, and `krt_str_replace` looping `strstr` left to right with the empty
needle following `str::replace` (`12 § 8.115`). The runtime is one translation unit, so the new
functions had to be written after `krt_buf_take` — above `krt_buf` was `unknown type name`, above
`krt_buf_take` was `implicit declaration of function`.

`check examples vendor bootstrap --deny-warnings` exits 0 over **46 crates / 48 files, 0 error /
4 warning**; `diff` **107 files / 193,653 tokens / 0**, `shape` **107 / 1,355 / 0**, `census`
**107 / 879 functions / 18,480 statements / 0**, `tests/run.ps1` **6/6** — all four unchanged,
because this version adds no Karat source. `tests/proofs.ps1 -Fuzz 30` **22 crates / 151
comparisons / 0 failures** (149 → +2 for `str-find-replace`, which prints ten lines and compares
them against `-ftrapv` and the evaluator); `krt_runtime.h` **98,410 B / 2,541 lines** (97,093 /
2,502), which `selfhost.ps1` checks first; `tests/native.ps1` **26/26 over 328,704 B**;
`tests/agree.ps1` **45 checks / 0 failures** (11 within `karatc`'s subset, 30 refused);
`bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`) and 4/4;
`bootstrap/ladder.ps1` **7/7**; `bootstrap/karatn.ps1` **191/191**; `bootstrap/subset.ps1` **11/11 +
9/9 + 25 refused**; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1` **525 ok / 0 fail**;
`tests/bench.ps1` inside its ceilings. `docs` is **13,980 lines**; `tools/karat` **17,647 lines** in
11 files (`cgen.rs` 7,045). The two documents that had to move with it were `00 § Canonical
numbers` (the `tools/karat` size, the 151, the documents' line count) and the method string and
semantics of `11 § 4`, with `01 § 14` gaining the coverage row.

## Baseline, re-measured 2026-12-29, after a closure became a function pointer

`karat build` takes the closure form an application writes — `let twice = |x: i64| -> i64 { x * 2 };`
then `twice(21)` — as what it is in C: one `static int64_t krt_clo_1(int64_t x_1)` beside the crate and
`int64_t (*twice_2)(int64_t) = krt_clo_1` where the `let` was, with the call lowered to the indirect
call the machine already has a form for (`12 § 8.116`). The type is `Ty::Fn(Box<Ty>, Vec<Ty>)` and
`Ty::decl` puts the name inside the declarator, because a C declarator is a string the emitter spells
and not a type the rest of the backend parses. Three refusals name their cause — a capture, an
unannotated parameter, a return type outside the five — and the first is the honest one: the
evaluator's closures share the frame that wrote them (`11 § 4`) and a C function pointer cannot. Two
bugs in the draw path were found by `cc` and fixed: `find_draws_block` counted *every* closure, so six
general closures in a crate with no `ui` emitted six `static void krt_draw_N(krt_canvas*)` prototypes
for functions that never existed (`unknown type name 'krt_canvas'; did you mean 'krt_chan'?`), and the
emitted closure definitions sit after every body, so each closure now contributes one `static …;` line
spliced in front of the bodies.

`check examples vendor bootstrap --deny-warnings` exits 0 over **46 crates / 48 files, 0 error /
4 warning**; `diff` **107 files / 193,653 tokens / 0**, `shape` **107 / 1,355 / 0**, `census`
**107 / 879 functions / 18,480 statements / 0** — all four unchanged, because this version adds no
Karat source to the tree; `tests/run.ps1` **6/6**; `tests/proofs.ps1 -Fuzz 30` **22 crates / 153
comparisons / 0 failures** (151 → +2 for `closure-pointer`, four return types, a call in a loop and an
accumulator); `tests/native.ps1` **26/26 over 328,704 B**; `tests/agree.ps1` **45 checks / 0
failures** (11 within `karatc`'s subset, 30 refused); `bootstrap/selfhost.ps1` the C fixpoint at
**159,399 B** (`D53FB452B7EE1D43`, unchanged — the C `karatc` writes does not mention closures) and
4/4; `bootstrap/ladder.ps1` **7/7** (567,318 B stage 2, a 1,143,296-byte image, 341,504 B `karatc`
as machine code, the same 573,042 B of C out of it); `bootstrap/karatn.ps1` **191/191**;
`bootstrap/subset.ps1` **11/11 + 9/9 + 25 refused**; `bootstrap/gui.ps1` **21/21**;
`bootstrap/no-os.ps1` every row; `tests/bench.ps1` inside its ceilings. `krt_runtime.h` is
**98,410 B / 2,541 lines**, unchanged, because the lowering is a `static` function and a pointer and
adds nothing to the runtime. `docs` is **14,078 lines**; `tools/karat` **17,832 lines** in 11 files
(`cgen.rs` 7,225). The documents that moved with it were `12 § 8.116` (new), `12`'s two refusal
tables, `12 § 8.23`'s "the one closure" sentence, `01 § 1`'s engine note, `11 § 4`'s row, and
`00 § Canonical numbers` (the size, the 153, the documents' line count).
