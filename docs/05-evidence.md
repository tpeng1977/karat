# 05 — Evidence

Transcript of the v0.1 tool against this repository, captured 2026-12-20 on
Windows / PowerShell 7.6.4 / rustc 1.100.0. Regenerate with the commands in `AGENTS.md`;
if a number here disagrees with your run, one of the two is wrong.

## Gate 1 — the crates must check

```
  gpu-kernel               1 file(s)  4 fn  9 goal(s)  0 error(s)  0 warning(s)
  gui-app                  1 file(s)  3 fn  5 goal(s)  0 error(s)  0 warning(s)
  hello-os                 1 file(s)  8 fn  7 goal(s)  0 error(s)  0 warning(s)
  net-service              1 file(s)  3 fn  9 goal(s)  0 error(s)  0 warning(s)
  core                     1 file(s)  7 fn  1 goal(s)  0 error(s)  0 warning(s)
  net                      1 file(s)  7 fn  0 goal(s)  0 error(s)  0 warning(s)
  ui                       1 file(s)  8 fn  0 goal(s)  0 error(s)  0 warning(s)
checked 7 crate(s), 7 file(s): 0 error(s), 0 warning(s)
exit 0
```

## Gate 2 — the fixtures must fail, exactly as specified, in both renderings

```
ok   admit                exit 1, 1 diagnostic(s), terminal == json
ok   bad-manifest         exit 1, 2 diagnostic(s), terminal == json
ok   lost-delimiter       exit 1, 2 diagnostic(s), terminal == json
ok   no-unsafe-crate      exit 1, 1 diagnostic(s), terminal == json
ok   unknown-attr         exit 1, 1 diagnostic(s), terminal == json
ok   unreasoned-unsafe    exit 1, 1 diagnostic(s), terminal == json

all 6 fixtures failed exactly as specified
```

## The machine form of a diagnostic

`check --json` carries the `diagnostics` array of `08 § 2`. A clean crate and a broken one:

```
$ karat check examples/hello-os --json | jq .diagnostics
[]

$ karat check tests/fixtures/unreasoned-unsafe --json   # the diagnostics array, reflowed
[
  {"code": "E-0301", "severity": "error", "message": "`unsafe` requires a reason",
   "file": "tests/fixtures/unreasoned-unsafe/src/main.krt", "line": 2,
   "help": "write `unsafe(reason: \"why this is sound\") { .. }`"}
]
```

Ordering is deterministic (file, line, col, code), absent fields are omitted, and the
same fixture is compared in this form by `tests/run.ps1` — one expectation, two renderings.

## Goals are inventoried, never claimed

```
net-service 0.1.0 [proved]
  inventory  net_service::new::req#1
  inventory  net_service::new::ens#1
  inventory  net_service::parse::ens#1
  inventory  net_service::parse::ens#2
  inventory  net_service::parse::ens#3
  inventory  net_service::parse::loop#1/invariant
  inventory  net_service::serve::req#1
  inventory  net_service::serve::ens#1
  inventory  net_service::serve::loop#1/invariant

9 goal(s), all `inventory`: v0.1 has no solver, so none of these is proved.
```

## The trust report

```
trust report — hello-os 0.1.0
  mode      safety
  target    x86_64-unknown-none  (backend karatver, model x86-64)
  source    1 files, 116 lines, 8 functions
  goals     7 (3 contract clauses)
  deps      core
  axioms    none
  unsafe
    - examples/hello-os/src/main.krt:55  COM1 is the 16550 UART at 0x3F8 on every x86-64 PC; the board doc pins it
    - examples/hello-os/src/main.krt:65  reading the line status register of the same fixed UART
  assumed
    - examples/hello-os/src/main.krt:52  `putb` spins: 1 loop(s) assumed to make progress by the hardware
  verdict   inventory: 7 goals and 3 contract clauses across 8 functions, 2 unsafe blocks, 0 axioms; v0.1 does not typecheck, prove or emit code, so nothing here is a theorem; 1 function(s) marked `#[spin]` assume hardware progress
```

The same report is written to `examples/hello-os/target/x86_64-unknown-none/safety/trust-report.json`,
and `--json` prints it. `target/` is disposable; the report is regenerable from source alone.

## Targets

```
target                         backend          model                  use
x86_64-unknown-linux           llvm, karatver   x86-64 + Linux 6.18    services, GUI, general
x86_64-pc-windows-msvc         llvm             x86-64 + Win32/NT      GUI, services
aarch64-unknown-linux          llvm             aarch64 + Linux        servers, phones
aarch64-apple-darwin           llvm             aarch64 + Mach         GUI
x86_64-unknown-none            karatver         x86-64 + our ABI       our OS
aarch64-none-elf               karatver         aarch64 + our ABI      our OS, boot
riscv64gc-unknown-none-elf     karatver         riscv64 + our ABI      our OS, no_mmu
spirv-unknown-vulkan           spirv            SPIR-V 1.6             GPU compute
nvptx64-nvidia-cuda            ptx              PTX ISA                GPU compute

9 targets, 4 ISAs, 5 backends. Cross-compilation is the default.
```

## The job budget belongs to the user

```
$ karat check vendor -j 999 --json
note: -j999 exceeds this host's 12 thread(s); clamping to 12
{ "crates": [ … ], "jobs": 12, …
```

The default is the host's thread count, not a constant, and an impossible request is
clamped rather than obeyed — `00 § Budget`, `AGENTS.md` rule 10. Nothing here yet uses the
budget, which is why it shows up as a number and not as a speedup.

## What a refusal looks like

```
error[E-0001]: `build` needs a code generator
  help: v0.1 ships the front end only; see docs/00-task.md M3
exit 3
```

## Timing on the development box (4 threads)

`check examples vendor`, real process wall time, ten runs: median 283 ms, min 223 ms, max 4.2 s.
Spawning the binary alone is median 241 ms on this machine (real-time virus scanning), so the
check itself is a few tens of milliseconds and the spikes are the scanner, not the tool.
`cargo build --release -j4`: 3 s. Both are far under the 60 s budget — which is the point of
keeping the front end small — but note that no command here yet needs four threads, so the
4-thread limit has not actually been stressed.

**Read this section as a measurement of the development box, not as a capability ceiling.**
Four threads, 8 GB and 128 GB are the quota this repository is gated on (`00 § Budget`);
production runs on the user's machine and is expected to use all of it. These numbers say
nothing about how the tool scales upward, and nothing here has yet tried.
