> **Warning — read this first.** Karat is a research prototype, and it has **not** been tested
> rigorously or completely. The fourteen gates described below, over the crates checked in here, on
> one development machine, are the *entire* test suite; nothing here has had an independent
> audit, a large-scale fuzzing campaign, or a security review, and no part of it has been run in
> production. Expect wrong answers, silent miscompiles and missing checks. **Use it at your own
> risk**: nothing in this repository is a promise of correctness, and none of it should be
> pointed at data, code or machines you cannot afford to lose.

> **How the one crash in the ladder was found, because the method matters more than the fix.**
> `bootstrap/ladder.ps1` rung 5b kept dying with `0xC0000005` after writing the right bytes, at a
> different byte each run, and never under `gdb`. A 13-line Python script that launches the image
> under `DEBUG_ONLY_THIS_PROCESS` reported one instruction and one address every time:
> `rip=0x140001B3B write addr=0x0` — the allocator had returned null and the caller stored through
> it. The allocator returned null because it was out of address space, and it was out of address
> space because one byte of machine code said `C7 00` (`mov dword [rax]`) where the comment said
> `mov dword [rcx]`: the arena's magic word went into the first four bytes of the chunk instead of
> into the header, so every allocation re-initialised the arena with another 256 MiB it never gave
> back. One byte, found by making the crash say where it was. `docs/07-review-log.md` R61-01.
# Karat

A systems language and toolchain that tries to keep three things that have never been kept
together: Rust's ownership, Rattle's machine-checked contracts, and C++'s reach.

**Where this is going.** The workload that decides whether any of this was worth doing is AI
compute: the machine is a CPU with a GPU, an NPU and a TPU beside it, and today each of those is
programmed in a different language, through a different framework, with its own runtime in the way.
Karat's bet is that one language, one AST and one set of contracts, compiling straight to each
processor, is not merely tidier but *faster* — the layers between a program and the silicon are
where the time goes. `docs/00-task.md § AI compute` states that as five claims a gate can measure
and says which of them exist; `docs/03-targets.md § 5.1` says what each rung — CPU, GPU, NPU, TPU —
asks of the compiler. **Only the first rung, and half of the second, are real**: `par_run` across
every core, and one OpenCL path (`gpu_run`) that falls back to the CPU when there is no usable
device. NPU and TPU are a plan with a rule attached — a rung is claimed only when a gate runs it on
hardware that exists here, and this box exposes no accelerator tier at all, which the loader reports
rather than hides.

**The name.** A karat is the number an assay reports: 24 of 24 is fine gold, 14 is not, and the
number is what a buyer acts on. That is what `karat trust` prints — how much of a crate is
proved, how much is kept as a run-time check, and how much is assumed. The language is named
after the reading, not the metal, which is why the receipt is the product.

Status: **v0.44 is self-hosted — one C compile, no Rust after it, the compiler reproduces itself byte for byte — it compiles demos, a compiled binary opens a window, the compiler written in Karat compiles one (`examples/gui-demo` through `karatc` and `cc` draws the same three PNGs as `karat run`, byte for byte), and the compiler with no C behind it now reads a struct, an `impl` and `f64` — the shapes `physics`, `raytracer` and `compute` are written in.** The ladder is a gate (`bootstrap/ladder.ps1`, 7/7) and the two Karat-written compilers each compile the other. Each compiles
itself twice — through C, and straight to machine code — takes the source it compiles from a
filename as well as from a pipe, writes the image it produced to a file it opens itself, and
refuses an index off the end with the same sentence and the same status the evaluator uses — on a
read as well as on a store. `karatc` reads `karatn`'s source and prints 220,437 bytes
of C for it; `karatn` compiles `karatc` into 247,296
bytes of machine code, and so does `karat native` — 206,336 bytes from a Karat source with no C
compiler anywhere in the chain. **That C, compiled once by `cc`, is a `karatn` that produces the same
408,064-byte image as the native one** — so one C compile is
enough to get from a Karat-written compiler to a self-reproducing Karat compiler, and the Rust
backend is needed only for the first `karatc` (`tests/agree.ps1` and `bootstrap/ladder.ps1`). Between
them: concatenation with `+` and comparison with `==` in an image as in the evaluator, a
parameter's declared type deciding what the value is — a `str` parameter formats as text, is one
byte under `s[i]` and concatenates with `+`, a `[i64]` parameter is indexed as elements — `bytes`
as its own type, `& | ^ << >>` at Rust's precedence, every string allocated out of one arena
instead of one `VirtualAlloc` per string, and `+ - *`, `a[i]`, `byte_at`, `set_byte` lowered to
instructions instead of calls into itself, with `/ d` by a literal turned into a magic number it
certifies before using, and a `bool` printed as `true` or `false` from an image as from the
evaluator.** It
parses manifests, tokenizes source, checks structure, inventories every
claim a crate makes, writes a trust report that says `inventory` because nothing has been
proved — `karat run` *evaluates* a crate, and **`karat build` now produces a native
executable**: the AST is lowered to readable C, and the system C compiler does the last mile
(assembly, link). Both paths share one AST, so a program that runs also compiles.

Self-hosting is done twice, and gated. `bootstrap/lexer`, written in Karat, is the front end
in three stages, each diffed against the Rust side: the lexer (`bootstrap/diff.ps1`, **45 files,
96,945 tokens, 0 mismatches**), the item grammar (`bootstrap/shape.ps1`, **45 files, 741 items, 0
mismatches**) and the statement grammar (`bootstrap/census.ps1`, **45 files, 527 functions, 8,619
statements, 0 mismatches**).

`bootstrap/karatc` (3,804 lines of Karat) is the compiler itself: it reads a `.krt` file — or a
whole unit, dependencies first — and prints C. `karat native` builds it (206,336 bytes, 117
functions) and `karatn` compiles it (247,296 bytes), so the C path is reachable without a C
compiler having built the C compiler. `bootstrap/selfhost.ps1` is the gate that says so — stage 1 (built by the Rust backend)
compiles the compiler into `stage1.c`, `cc` builds that into stage 2, stage 2 compiles the same
source into `stage2.c`, and **the two are byte-identical**. Four test programs must print exactly
what was written down for them before the tool ran. A compiler that reproduces itself and gets
four independent programs right is a compiler; `12 § 7.3` states the subset it covers and names
what it refuses.

`bootstrap/karatn` is the same claim with **no C in it**. It is a compiler for the executable
subset, written in that subset, emitting x86-64 and the PE32+ image directly — `karatn src out.exe`, one file in, one executable
out, with no `cc` and no linker in the path — and no shell either: the compiler builds the image in
a `bytes` buffer and writes it to the path it was given, because v0.24 gave the language a mutable
byte buffer (`01 § 19`). `karat native` builds it (344,576 bytes); it compiles its own 6,517-line
source into a 408,064-byte image; that image compiles the same source into the same 408,064 bytes,
**byte for byte** — and so does the compiler built by `karat build` (C, then `cc`), which is how we
know the fixpoint is a property of the language and not of one backend — and comparing the two is
also how a text-mode `stdout` that wrote `0x0D` before every `0x0A` (and silently corrupted every
image) was found. `bootstrap/karatn.ps1` takes both fixpoints, checks the image the compiler writes
with its own two hands against the image it writes to a pipe, and then compiles nine fixtures with
all three stages, runs each image and compares the output with what was written down before the
run — one of them a struct, its `impl` and `f64`, which is what `physics`, `raytracer` and `compute`
are written in (`12 § 8.25`) — plus one image that reads five bytes from the pipe and counts their
newlines, one that reads a
14-byte file it was handed by name and prints the two arguments it was given, refuses bad source with status 65 and an unwritable path with 73, refuses an index off the end with
`error[E-0700]: index N is out of bounds for length M` and status 70 — in the interpreter, in an
image from stage 0 and in an image from stage 1, for a store, for a `set_byte` and for a **read** —
and answers 0 for a `byte_at` outside its buffer, which is the one read the language makes total —
and — the last five checks —
compiles `bootstrap/karatc` and requires the C it writes to be byte-identical to the C the
C-built `karatc` writes, on a fixture and on its own source, with `cc` reproducing that C through
the build, and compiles a fixture that reaches a `bool` four ways and requires the three stages to
write the same image and print the same words: **55/55** (`12 § 8.11`, `12 § 8.25`).
`tests/native/n19-bytes` is the other side of `bytes`: it fills a buffer, reads both kinds of
index, writes with an honest count and a clamped one, reads the file back, and asks for a path that
cannot be created — `0`.

`s[i]` on a `str` is one byte, as a string of length 1, and an index off either end is `E-0700` and
status 70 — in the interpreter, in the C route, and now in an image. Shipping that exposed a bug in
the compiler's own symbol table rather than in the lowering: a function's symbols start at slot 0,
but the words that say what kind each slot holds were never cleared, so slot 1 of one function read
the kind of slot 1 of the function above it. `fn out_line(S: [i64], s: str)` left "string" on slot 1,
and the next function's *array* parameter was read one byte at a time as if it was text. `sym_add`
clears the kind it hands out, the table records `KIND_STR`, `KIND_ARR` or unknown, and the compiler
that compiles the compiler compiles `karatc` again — 168,448 B, and the same 2,044 B of C
(`12 § 8.11`).

With that table honest, the type in a declaration became readable, and the deliveries after it read
it: a parameter declared `[i64]` or `bytes` is a buffer whose elements are eight bytes with the trap
for an index off the end, and a parameter declared `str` is *known* to be a string — `params` records
`KIND_STR`, `a[i]` on a string is one byte as a string of length 1, and a `str` parameter concatenates
with `+`, so `f("hi")` and `f("hi" + "!")` print the same thing in an image as in the evaluator
(`12 § 8.11`, `bootstrap/karatn.ps1` 55/55). The bug that paragraph used to describe — slot 1 of one
function reading the kind of slot 1 of the function above it, so an array parameter was read one byte
at a time as text — is closed by `sym_add` clearing the kind it hands out, and the compiler that
compiles the compiler compiles `karatc` again: 247,296 B, and the same 2,044 B of C (`12 § 8.11`).
`karat native` answers a different question: what does Karat compile to when nobody else is
compiling? It emits x86-64 and writes the PE32+ image itself — no `cc`, no assembler, no linker,
three kernel32 imports, a runtime made of instructions. `hello` is 3,584 bytes and takes 0.1 ms;
twenty-four programs in `tests/native` are checked three ways each — interpreter, machine code, and
the answer written down before either ran (`12 § 8.9`). That path is **3.6× slower than `gcc -O3`
on a loop of `* + / %`, 2.0× on a byte-sieve, and 1.3× on a 128×128 fixed-point multiply and on
`fib(31)`** — measured, not estimated: `bench/` holds the four kernels and `pwsh tests/bench.ps1`
builds each one both ways, checks that both engines print the same answer, and compares the minimum
of five runs against `bench/baseline.txt`. The same arithmetic loop took **1,831 ms when this work
started and takes 458 ms now**, from four changes — `+ - *` inline instead of called, `a[i]` and
`byte_at` as one addressing mode with the bounds check kept, constant divisors strength-reduced
with a self-checked magic number instead of `idiv`, and a name or a literal as an operand never
touching the stack. What is left is written down as requirements and ceilings in `12 § 10`, with
what is deliberately not required and why; two of the four ceilings are still missed, and the
document says which.

```
karat new      scaffold one of 8 crate kinds
karat check    diagnostics + inventory, exit 0/1/2
karat run      parse and evaluate a crate (--time, --ast, --frames, --shot)
karat build    lower to C and produce a native executable (--emit c, --out, --cc, --run, --)
karat native   lower straight to x86-64 and write the PE itself — no C, no cc (--out, --run)
karat tokens   the front end's token census of one file (the self-hosting diff oracle)
karat prove    every goal with a stable ID, all `inventory`
karat trust    text and JSON report -> target/<target>/<mode>/trust-report.json
karat target   9 targets, 4 ISAs, 5 backends
```

## Why a fourth language

| | Rust | C++ | Rattle | Karat |
|---|---|---|---|---|
| Memory safety without GC | yes | no | partial | yes (linear + loans) |
| Machine-checked functional correctness | no | no | **yes** | yes, as a tier |
| Reach: OS, GUI, GPU, every ABI | partial | **yes** | no | yes |
| Compiler feedback an agent can act on | **yes** | no | partial | yes |
| Cost to adopt today | — | — | 32 GiB / 4–6 h bootstrap | one `cargo build` |

Each parent wins one axis and loses the others. Karat's bet is that the axes are separable:
own the reach the way C++ does always, own the safety the way Rust does by default, and make
proof an **opt-in tier with a visible trust report** instead of a separate universe.

## The shape of the thing

- **Language** (`docs/01-language.md`): `.krt`, `Karat.toml`, linear ownership with escape
  analysis, contracts attached to a canonical IR rather than to source, declared effects
  (`#[total] #[no_panic] #[no_alloc] #[no_block] #[irq_safe] #[thread_safe] #[unconfined]
  #[spin]`), and `unsafe(reason: "…")` as mandatory syntax — a bare `unsafe` is `E-0301`.
- **Verification** (`docs/02-verification.md`): 11 obligation classes, three discharge
  levels (Simplify → SMT with a 2 s budget → a CL proof), per-function certificates from
  `karatver`, translation validation for `llvm`, and `karat diff` against a corpus.
- **Targets** (`docs/03-targets.md`): 9 triples. `x86_64-unknown-none`, `aarch64-none-elf`
  and `riscv64gc-unknown-none-elf` are freestanding (no libc, `#[entry]`, `asm!`);
  `spirv-unknown-vulkan` and `nvptx64-nvidia-cuda` cover GPUs; GUI comes from generated
  Win32/Cocoa/X11/Wayland bindings (`karat-ui`), so an app writes no `unsafe` to draw.
  A 32-row matrix maps C++ features to native (25) / bridge (3) / refuse (4); the refusals
  are exceptions and unwinding, `setjmp`/computed `goto`, `#include`-driven build graphs,
  and "undefined behaviour as an optimisation licence" — each with the mechanism that
  replaces it. Three native rows (coroutines, plugin loading, reflection) are `(M8)`:
  sequenced, not dropped, because C++ has them and "as versatile as C++" is the requirement.
- **Library** (`docs/09-stdlib.md`): five crates with different trust levels — `core` (the
  freestanding floor), `alloc`, `net`, `ui`, `gpu`. Nothing is in the library that could be a
  crate, and there is no `std` to select.
- **Diagnostics** (`docs/08-diagnostics.md`): the `--json` form is the primary interface, with
  a stable field set, deterministic ordering, and a code registry that retires codes instead
  of reusing them.
- **Developer tooling** (`docs/10-development.md`): `fmt` (one canonical style, no config),
  `test` (unit, integration, kernel), `doc`, `lsp`, `audit` — reserved with milestones until
  they exist, refused only where a second opinion would hurt.
- **Toolchain** (`docs/04-tooling.md`): one binary, std-only Rust, no dependencies, so it
  can be vendored into the OS it compiles. Exit codes are part of the interface.
- **Executable core** (`docs/11-runtime.md`): `karat run` — a lexer, a recursive-descent
  parser and a tree-walking evaluator in ~3,100 lines, plus a Win32/GDI window host and a PNG
  encoder that the tool writes itself. No backend, no solver, no dependencies.
- **Resources** (`docs/00-task.md § Budget`): 4 threads / 8 GB / 128 GB is the *development
  box* this repo is gated on, never a product limit. `-j` defaults to the host's thread
  count, and there is no compiled-in cap on threads, artifact size or crate count.

## Quickstart

```sh
cd tools/karat && cargo build --release -j4

cargo run --release -- check ../../examples ../../vendor --deny-warnings
pwsh ../../tests/run.ps1                 # every fixture must fail, exactly as specified
pwsh ../../bootstrap/diff.ps1            # the Karat-written lexer and the Rust front end agree
pwsh ../../bootstrap/shape.ps1           # … and agree on every item, in source order
pwsh ../../bootstrap/census.ps1          # … and agree on every statement, class by class
pwsh ../../bootstrap/selfhost.ps1         # the Karat compiler reproduces itself, byte for byte
pwsh ../../bootstrap/karatn.ps1          # … and the one with no C in it does too: 55/55
pwsh ../../tests/native.ps1              # interpreter == machine code == written-down answer
pwsh ../../tests/proofs.ps1 -Fuzz 60     # the deleted overflow checks, re-tested by -ftrapv
cargo run --release -- build ../../examples/cli-demo --run
cargo run --release -- run   ../../examples/cli-demo --time
cargo run --release -- run   ../../examples/gui-demo            # a window; close it to exit
cargo run --release -- run   ../../examples/gui-demo --frames 120 --shot ../../shots --every 60
cargo run --release -- prove ../../examples/net-service
cargo run --release -- trust ../../examples/hello-os
cargo run --release -- new   ../../examples/scratch --kind os

cargo run --release -- run   ../../examples/compute        # every engine, and a Mandelbrot
cargo run --release -- build ../../examples/compute --run
cargo run --release -- run   ../../examples/raytracer -- 240 135 3 ppm > scene.ppm
cargo run --release -- run   ../../examples/physics        # figure-eight, one period
cargo run --release -- run   ../../examples/http-demo      # parse, route, serialise
```

Reading order: `docs/06-glossary.md` for the vocabulary, `docs/00-task.md` for the task and
its acceptance criteria, `docs/08-diagnostics.md` and `docs/09-stdlib.md` for the two
interfaces a user actually touches, `docs/05-evidence.md` for what the tool really prints,
and `docs/07-review-log.md` for the 400 review comments that shaped these documents.

`examples/` holds one crate per domain, all of which check clean:

| crate | what it shows |
|---|---|
| `cli-demo` | `karat run` **and** `karat build`: primes with a contracted loop, `fib(25)`, 5M iterations, string spec, `match`, casts |
| `gui-demo` | `karat run` **and** `karat build`: a 780×500 window, gradients, rings, orbits and a sine wave — also renders to PNG headless |
| `hello-os` | freestanding x86-64, UART via `unsafe(reason: …)`, a `Frames` allocator with `req`/`ens` |
| `net-service` | `mode = "proved"`, a parser whose contract *is* the grammar, `#[no_alloc] #[no_panic]` serve path |
| `gui-app` | one window, three targets, no per-platform code |
| `gpu-kernel` | `#[kernel(block = 256)]` SAXPY plus a host launch with a checked contract — the *design*; `karat build` still refuses it (`03 § 5`) |
| `index` | `karat run` **and** `karat build`: one array read three ways — a constant index, a counted loop whose bound is the length, and an index the `req` bounds but the intervals do not — with `index: 5 proved, 1 kept, 1 assumed` printed by the build (`12 § 8.7`) |
| `accel` | `karat build` **and** `karat run`: one sum computed on one core, on every core (`par_run`), and on the GPU (`gpu_run` → OpenCL), all three printed and compared — 236 ms / 47 ms / 3 ms on 200M elements (`12 § 9`) |
| `compute` | `karat run` **and** `karat build`: a fixed-point Mandelbrot over the same three engines, with the set drawn as ASCII — the compiled binary prints `116390` from one core, from 32 chunks and from the RTX 3060, and says `agree` |
| `raytracer` | `karat run` **and** `karat build`: spheres and a checkerboard plane, shadows, mirror bounces, stratified samples — a P3 image on stdout, or the same pixels in a window (`--shot` writes PNG) |
| `physics` | `karat run`: the figure-eight three-body orbit integrated with RK4 — one period in 2.1 s, energy held to `1.5e-13` relative, closure `1.1e-4` |
| `http-demo` | `karat run`: an HTTP/1.1 request parsed, routed and serialised, over a corpus that includes the malformed requests — the protocol half of a service, with the socket named as the missing half |

The two crates under `vendor/` that are **libraries** rather than declarations — `math` and
`cli` — are imported by those three demos through `[deps] path`, which `karat run` and
`karat build` resolve by splicing sources (`04 § 3`, `09 § 10`). `vendor/core`, `net` and `ui`
are still checked slices with no bodies.

## What v0.43 does not do

- No typecheck and no borrow check: `check` is structure. `karat build` is a **real** compiler
  to native code, but only over the subset in `docs/12 § 2` — tuples, generics, traits, `enum`
  and a closure that is not a callback (`on_draw`) are refused by name (`E-0001`) rather than
  miscompiled. Array reads and writes
  are lowered, with the bounds check proved away only when an interval says it can be.
- No solver. `prove` still reports `inventory`; the contracts are checked structurally, not
  proved. The `c` backend *reads* `req` and `invariant` as assumptions it may use to elide an
  overflow check (`12 § 8`) — trusted, not verified, which is the trust boundary that section
  states in one paragraph rather than hiding. What *is* checked is the consequence: every check
  the analysis deletes is re-tested by C's own `-ftrapv` build, 60 generated programs and 38
  named shapes (`tests/proofs.ps1`, `12 § 8.6`), which is how five silent miscompiles were found
  in the first place.
- No NPU path. `gpu_run` reaches an OpenCL device at run time and falls back to `par_run` if the
  driver says no; a device exposed as `CL_DEVICE_TYPE_ACCELERATOR` would take the same kernel
  path, but there is no NPU on the box this was built on, so nothing about one is claimed
  (`03 § 5`).
- No integration with Rattle's `.rt`/`.antt` artefacts; the design borrows the idea, not the
  code, and the parent's own trusted base is narrower than its marketing.
- No sockets, and therefore no server. `vendor/net` is a checked declaration and
  `examples/http-demo` is the protocol half of a service — parse, route, serialise — with the
  four builtins a socket layer needs named in `09 § 10`. Dependencies are paths only: `[deps]`
  with a `path` is spliced into the build, and nothing resolves a version, a git revision or a
  registry yet (`04 § 3`).
- No claim that `examples/` build for real hardware. `hello-os` and `gpu-kernel` are refused by
  `karat build` at the first construct the backend cannot lower — a port constant in an argument
  position, a repeated-vector literal — with a `file:line`.
- The trust report is a measurement of source, not a theorem about a binary.
- Karat compiles itself for the subset it is written in, and that is a smaller claim than "Karat
  compiles Karat". `bootstrap/karatc` reads a unit and prints C, and `stage1.c` equals
  `stage2.c` byte for byte; it also refuses traits, generics, `enum`, `match`, a growable array
  and a closure outside `on_draw` by name. Measured (`tests/agree.ps1`), it writes a unit for six
  of the fifteen sources in this repository — its own, `bootstrap/karatn`'s, `bootstrap/lexer`'s,
  `examples/index`, `examples/cli-demo` and `examples/gui-demo` (the window host, `12 § 8.24`) —
  and refuses the other nine with a named error and exit 65. Those nine are the example crates that
  reach a crate `09 § 10` declares and does not implement, a `&` parameter in a shape the subset
  has no rule for, or `push` in a place it cannot prove. The examples run on the Rust backend,
  which is what `karat build` and `karat native` are, and `karatc`'s C runs through `cc` and draws
  the same pixels.
  `12 § 7`–`§ 7.3` are the honest scoreboard, and `§ 8.8` is the list of gaps.

Read `docs/00-task.md` for the milestones that turn each of those into a `yes`, and
`AGENTS.md` for the rules that keep the claims from drifting.

## License

**MIT + NO CLAUDE (`MITNC-1.0`)**, copyright 2026 tpeng1977. `LICENSE` is the whole text:
MIT-style permission for every person and entity — fork it, modify it, ship it, sell it — with
one exclusion. Anthropic, PBC, its affiliates, and anything they operate (including Claude,
Claude Code, ClaudeBot, `anthropic-ai`, and their training, evaluation and distillation
pipelines) get **no** rights at all: no copying, crawling, ingesting, training on, evaluating
on, or generating data from this work, and the text-and-data-mining rights are expressly
reserved (EU DSM Directive Art. 4(3) and equivalents). Copies and derivative work must carry
the same exclusion.

Two consequences worth stating plainly:

- **This is source-available, not OSI open source.** The Open Source Definition forbids
  discrimination against persons or groups (OSD §5), so GitHub shows this repository as
  `Other`, not `MIT`. If your organisation's policy requires an OSI-approved licence, this one
  does not qualify — say so in a fork's README rather than assuming otherwise.
- **The exclusion is a restriction on use, not on inspection.** Everything this repository
  claims stays checkable: a reader of any affiliation can clone it, build `karat`, and run
  `bootstrap/selfhost.ps1` to see the fixpoint for themselves. What the licence withholds is
  the right to train on it.

Contributions are offered under the same terms; there is no CLA and no copyright assignment.


