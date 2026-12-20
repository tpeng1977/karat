# 04 — `karat`, the tool

Cargo's contribution to Rust was not a build system; it was that a stranger can build your
project with one command, and that the build graph is data rather than folklore. Karat
keeps that and adds three commands no other toolchain has: `prove`, `trust`, `diff`.

## 1. Commands

```
karat new <path> [--kind bin|lib|os|kernel|service|net|gui|gpu] [--mode safety|proved]
karat check [path..] [--json] [--deny-warnings] [--allow-admit]
karat prove [path..] [--json]                       list goals and their status
karat trust [path] [--json]                         write and print the trust report
karat build [path] [--emit c] [--out FILE] [--cc PATH] [--native] [--run] [-- args..]
                                                    lower to C and produce a native
                                                    executable (today: `12` is the contract;
                                                    `--target/--profile/--debuginfo` M3)
karat tokens <file>                                 the Rust front end's token census of one
                                                    file, in the same five-class form the
                                                    Karat-written lexer prints (`12 § 7`) —
                                                    the oracle `bootstrap/diff.ps1` diffs against
karat shape <file>                                  the Rust front end's item census: one line
                                                    per top-level `fn`/`struct`/`impl`/`const`,
                                                    `kind name line`, in source order, then
                                                    `items <n>` — the oracle `bootstrap/shape.ps1`
                                                    diffs against the Karat-written stage 1
                                                    (`12 § 7.1`)
karat census <file>                                 the Rust front end's statement census: one
                                                    line per function, 11 class counts, then
                                                    `stmts <n>` — the oracle
                                                    `bootstrap/census.ps1` diffs against the
                                                    Karat-written stage 2 (`12 § 7.2`)
karat run [path] [--time] [--ast] [--frames N] [--shot DIR] [--every N]
                                                    parse and evaluate (today: an evaluator,
                                                    not codegen; `11` is the contract)
karat run [--] [args..]                             pass arguments to the program (today:
                                                    `karat run <crate> -- a b c`, and
                                                    `karat build --run -- a b c`); the
                                                    `--` split is `12 § 1`
karat diff --a A --b B [--inputs corpus/]           differential run of two backends (M5)
karat target list                                   the nine built-in targets
karat test [filter] [--emulate]                     unit, integration, kernel tests (M9)
karat fmt [--check]                                 the one canonical style (M1)
karat doc [--open]                                  Markdown from doc comments (M9)
karat lsp                                           language server over stdio (M9)
karat audit [--json]                                unsafe surface + admitted goals (M2)
karat bind <header.h> [--out DIR]                   C header import (M5)
karat tree | add <dep> | remove <dep> | vendor      M1/M5 (today: E-0001, exit 3)
```

Every command accepts `-j N` / `--jobs N` (see `§ 9`); it is global, not per-command.
`10 § 8` is the table of which of these exist today, which are reserved, and which are
refused on purpose; a reserved command exits 3 with `E-0001` and a help line naming its
milestone.

Three environment variables are part of `build`'s interface: `KARAT_CC` picks the system C
compiler when `--cc` is absent, `KARAT_RG_TRACE=1` makes the range analysis print the
interval it holds at each loop head (`rg head: [("i", 8..4999999), …]`) — the handle that found
the four miscompiles `12 § 8.6` records — and `KARAT_OCL_LOG=1` prints the OpenCL device
compiler's own build log when a `gpu_run` program is rejected (a rejected device program is a
silent CPU fallback, `12 § 9`). Each costs nothing when unset: they only decide whether a
line is printed. `--native` passes `-O3 -march=native` to the C compiler, which ties the
binary to the machine that built it and is therefore not the default.

The gates are scripts, not subcommands, because they must be runnable without the tool being
built by a particular version of itself: `tests/run.ps1` (the 6 negative fixtures fire with the
expected codes at the expected lines), `bootstrap/diff.ps1` (the Karat-written lexer and the
Rust front end agree on all 10 `.krt` files), `tests/proofs.ps1` (the overflow checks that
`12 § 8` *deleted* are re-tested by `gcc -ftrapv`, by 60 generated programs and by 35 named
shapes) and `tests/native.ps1` (the direct backend's machine code, the interpreter and the
written-down expectation agree on all 13 crates under `tests/native`, `12 § 8.9`). `AGENTS.md`
is the one place that says all eight must be green.

`check`, `prove` and `trust` take a crate directory or a tree; without a path they use `.`.
A path counts as a crate when it holds `Karat.toml`; a directory is walked, skipping
`target/`, `.git/`, `vendor/` and `node_modules/`.

`run` takes one crate and evaluates it. It is the one command whose behaviour is specified
outside this file, because its contract is a language subset rather than a CLI:
`docs/11-runtime.md` says what parses, what evaluates, what is skipped, and where the
evaluator is deliberately smaller than `01`. Exit codes: 0 if `main` returned, 1 for a
diagnostic or a runtime error, 4 for usage.

Exit codes are part of the interface, because CI and agents gate on them:

| Code | Meaning |
|---|---|
| 0 | every requested operation succeeded and nothing is open |
| 1 | diagnostics (errors) — the build is not usable |
| 2 | warnings only, but `--deny-warnings` was passed |
| 3 | not implemented in this version (e.g. `build` in v0.1) |
| 4 | usage error |

## 2. Manifest

`Karat.toml`, a strict TOML subset: tables, `key = value`, strings, integers, booleans,
inline arrays of strings, and inline tables. No multi-line strings, no dotted keys, no
dates — the parser is 394 lines in `src/manifest.rs`, small enough to audit in one sitting
and to vendor.

```toml
[package]
name = "net-service"
version = "0.1.0"
edition = "2027"          # grammar the crate is written against
mode = "proved"           # safety | proved

[lib]
crate-type = ["bin"]

[deps]
core = { path = "../core" }

[[axiom]]
name = "vendored-parser"
why = "upstream proof, hash pinned"
```

Unknown keys are `E-0101` (not a warning): a manifest that silently ignores a key is a
manifest that lies about the build. The complete set of keys, and nothing else:

| Table | Key | Type | Meaning |
|---|---|---|---|
| `[package]` | `name` | string | crate name; the `ident` in goal IDs is this with `-`→`_` |
| | `version` | string | `MAJOR.MINOR.PATCH`, no ranges |
| | `edition` | string | grammar the crate is written against, e.g. `"2027"` |
| | `mode` | string | `safety` \| `proved` (`01 § 10`) |
| `[features]` | *(each key)* | array | named toggles, `[]` by default; consumed by `#[cfg(feature = "…")]` and never enabled implicitly |
| `[lib]` | `crate-type` | array | one of `bin`, `lib`, `cdylib` (`cdylib` is M8) |
| `[deps]` | *(each key)* | table | `{ path = "…" \| git = "…" + rev = "…" \| version = "…" }`, plus `optional = true` and `default-features = false` |
| `[target.<triple>]` | `backend` | string | `llvm`, `karatver`, `cranelift`, `spirv`, `ptx` |
| | `profile` | string | `freestanding` \| `host` |
| | `features` | array | target features, e.g. `["avx2"]` |
| | `model` | table | `{ name, version, sha256 }`, optional until M2 |
| `[[axiom]]` | `name`, `why` | string | a stated assumption, printed in every report |

There is no `[profile]`, no `[patch]`, and no `[workspace]` table in v1. A workspace is a
directory tree that contains several crates; `karat check` walks it, and that is the whole of
workspace semantics until M1 adds shared lockfiles. Anything a build needs to know beyond
these keys is either derived (paths, hashes) or absent.

**Features are not `#ifdef`.** A feature is declared in `[features]` with its default set,
enabled only by a dependent crate (never by the crate itself), and every `cfg(feature = …)`
must name a declared feature or be `E-0304`. That gives the additive-only rule C++ lacks:
enabling a feature may not change an existing item's signature, and a feature that would is a
compile error at M1 rather than a surprise at link time.

**`edition` is a promise about meaning**, not about syntax sugar: within an edition a
construct never silently changes meaning, and an edition bump is an explicit manifest edit
that a formatter cannot make on its own.

## 3. Lockfile

`Karat.lock` records, for every dependency: source (path/git+rev/registry), version, and the
**content hash** of the resolved tree. Versions are `1.2.3`; ranges exist only in the
manifest and are resolved exactly once, then frozen. A build never changes the lock:
`karat build --locked` is the default, and `--update` is the only thing that rewrites it.

`Karat.lock` also carries target records:

```toml
[[target]]
name = "aarch64-none-elf"
backend = "karatver"
model = { name = "aarch64", version = "1.0", sha256 = "…" }
```

A path dependency is recorded the same way as a git one — source plus the content hash of
the resolved tree — because a path that changes under a lock is a registry with extra
steps:

```toml
[[package]]
name = "core"
version = "0.1.0"
source = "path+../../vendor/core"
sha256 = "…"        # hash of the tree, not of the manifest
```

`--locked` is the default for `build`; `--update` rewrites the lock and is the only thing
that may. A lock entry whose tree hash no longer matches the tree is `E-0601`, not a silent
re-resolution.

**What v0.5 does instead of a lockfile.** `[deps]` entries that name a `path` are resolved by
splicing the dependency's `src/*.krt` into the dependent's flat namespace, dependencies first,
depth-first, with a visited set so a cycle terminates instead of recursing. That is what makes
`vendor/math` and `vendor/cli` libraries rather than documentation: `karat run` and
`karat build` see their functions, `karat check` still reports each crate on its own line (so a
dependency's goals are not counted twice, `00 § Canonical numbers`). There is no content hash,
no lock, and no version negotiation yet — a path dependency is trusted to be the tree it is,
and `E-0601` covers the path that is not there. `git`/`registry` sources parse and are refused
at resolution time; nothing fetches.

## 4. Reproducibility

Three rules, all enforced:

1. **Hermetic inputs.** A build reads only its crate tree, the lock, and the declared
   model. `comptime` IO is sandboxed to the crate directory.
2. **No timestamps, no paths in artifacts.** Everything that would vary is replaced by an
   index into a side table, or by the content hash.
3. **Content-addressed cache.** Cache keys are (source hash, dependency interface hash,
   target, backend, model hash, flags). Two machines with the same key get the same bytes,
   and `karat build --check-repro` builds twice and compares.

Receipts do contain source paths, deliberately: they are **crate-relative**
(`examples/hello-os/src/main.krt:55`), so the same crate checked from two directories
produces the same report. Absolute paths are the thing that would break reproducibility, and
they never appear.

```sh
karat build --target aarch64-none-elf --check-repro   # exits 0 only if byte-identical
```

## 5. Registry, or the absence of one

v1 has no central server. Dependencies are paths, git+rev, or a `registry/` directory that
is itself a git repo with content hashes. Publishing is `karat publish --to <git-url>` (M5),
which writes an index entry with the tree hash. Vendoring is `karat vendor <dir>` (M1), which
materializes the whole graph for an air-gapped build — the mode an OS vendor actually
needs. Both commands are stubs in v0.1 and exit 3; the `vendor/` directory in this
repository is a hand-written slice, not their output.

## 6. Diagnostics

Format, always three lines at most:

```
error[E-0301]: `unsafe` requires a reason
  --> src/main.krt:41:5
  help: write `unsafe(reason: "why this is sound") { .. }`
```

`docs/08-diagnostics.md` is normative for the rest: the machine form (`check --json`
carries a `diagnostics` array), field semantics, deterministic ordering, `#[allow]` rules,
and code allocation and retirement. This table is the registry of meanings.

| Code | Meaning | In v0.1 |
|---|---|---|
| `E-0001` | operation needs a backend that v0.1 does not have | implemented |
| `E-0101` | manifest: missing/malformed field, or unknown key | implemented |
| `E-0102` | manifest: unknown target, backend, or mode | implemented |
| `E-0103` | clause not expressible in COR | reserved (M2) |
| `E-0201` | unbalanced delimiter | implemented |
| `E-0202` | unterminated string or block comment | implemented |
| `E-0203` | source is not valid UTF-8 | reserved (M1) |
| `E-0204` | missing `;` (no automatic insertion, `01 § 15`) | reserved (M1) |
| `E-0205` | refutable pattern in `let` | reserved (M1) |
| `E-0206` | chained comparison (`a < b < c`) | reserved (M1) |
| `E-0207` | non-exhaustive `match`, or an unreachable-by-construction arm set (`01 § 16`) | reserved (M1) |
| `E-0301` | `unsafe` without a reason | implemented |
| `E-0302` | `unsafe` in a `#![no_unsafe]` crate | implemented |
| `E-0303` | unknown attribute | implemented |
| `E-0304` | unknown `cfg` predicate or undeclared feature | reserved (M1) |
| `E-0305` | unwinding out of an `extern "C"` function (`03 § 7.4`) | reserved (M1) |
| `E-0401` | `admit` used without `--allow-admit` | implemented |
| `E-0601` | dependency path does not exist | implemented |
| `E-0602` | `#![no_std]` crate depends on `net`/`ui` | reserved (M1) |
| `E-0603` | niche-layout type at an FFI boundary (`03 § 7.1`) | reserved (M1) |
| `E-0604` | call through an unchecked gap in a bound header | reserved (M5) |
| `E-0605` | plugin interface hash does not match (`03 § 7.6`) | reserved (M8) |
| `E-0701`…`E-0711` | one code per obligation class, in the order of `02 § 2` | reserved (M1–M3) |
| `E-0901` | broken intra-doc link | reserved (M9) |
| `W-0501` | `while`/`loop` without an `invariant` | implemented |
| `W-0502` | `while`/`loop` without a `decreases` measure | implemented |
| `W-0602` | `#[allow]` for a code that was not emitted | reserved (M1) |
| `W-0801` | `#[test]` with no assertion | reserved (M9) |
| `W-0802` | item name does not match the canonical case | reserved (M1) |
| `W-0803` | unreachable `match` arm | reserved (M1) |

A code's "reserved" row is a promise about meaning, not about schedule: the number will not
be reused for something else, which is why they are assigned before the passes that emit
them exist.

Codes are never reused with a different meaning. Adding one means editing this table, and a
code marked "reserved" may not be emitted by the tool until the milestone that implements it.
`E-0501`/`E-0502` are skipped on purpose: `E-05xx` is the warning band (`W-05xx` today), and
a future *error* about loops — an unprovable `decreases` — becomes `E-0503` rather than
reusing a warning number.

## 7. Why the tool is std-only Rust

`tools/karat` has no dependencies on purpose: it must be buildable inside the OS it
compiles (stage-0 self-hosting), auditable in a sitting, and vendorable into an air-gapped
environment. It is 1,887 lines across four files today — `main.rs` (dispatch and the
command bodies), `manifest.rs` (TOML subset), `scan.rs` (lexer, structure, inventory),
`report.rs` (text and JSON). The ceiling for the front end is 30k lines, at which point it
should be rewritten in Karat and checked against itself.

## 8. What v0.1 actually does

| Feature | v0.1 | Notes |
|---|---|---|
| `new` | yes | 8 kinds, correct manifests, seven of them check clean as generated |
| `check` | yes | lexer, delimiters, items, contracts, effects, unsafe reasons, loop obligations |
| `prove` | inventory | goals with stable IDs (`crate::fn::req#1`) via `--json` too; no solver, so every status is `inventory` |
| `trust` | yes | JSON + text report from source facts and the manifest, written to `target/<target>/<mode>/trust-report.json` |
| `target list` | yes | the nine targets of docs/03 |
| `build` | no | `E-0001`, exit 3 |
| typecheck / borrowck | no | M1 |
| `fmt` / `doc` / `add` / `vendor` | no | M1/M5 |

The report path is a promise: `target/` is disposable, and the report inside it must be
regenerable from source alone.

Nothing in this table is allowed to be described as "verified". A goal that no solver has
seen is `inventory`, and a report that says `inventory` is telling the truth.

## 9. Flags, layout, and what `new` writes

**Global flags.** `-j N` caps jobs; the default is the number of hardware threads the host
reports, not a constant — this repository's CI passes `-j4` because the development box has
four (`AGENTS.md`, `00 § Budget`). `KARAT_JOBS` is the environment form. A value larger than
the host's thread count is accepted and clamped with a note, and a value smaller than the
work available is honoured exactly: the cap is the user's, never the tool's. There is no
compiled-in ceiling on threads, on artifact size, or on crate count; nothing in the tool
should read "we only support four". v0.1 accepts `-j`, clamps it against the host and
reports it as `"jobs"` in `check --json`; it does not yet have parallel work to spend it on,
which is stated here rather than implied. `--json` is
available on `check`/`prove`/`trust` and is a stable API: key names never change, arrays keep
their documented order, and no float ever appears in it. `--deny-warnings` turns code 2 into
a gate; `--allow-admit` turns `E-0401` into an `assumed` verdict; `--locked`/`--update`
govern the lock and are `build`-only.

Two flags are **reserved**: `check --types` (M1) runs the type and ownership pass, and
`build --check-repro` (M3) builds twice and compares. Both are named here so that
`00 § Milestones` and `00 § D7` can cite a flag instead of a hope, and both exit 3 with
`E-0001` until their milestone lands — a reserved flag that silently succeeds would be worse
than one that refuses.

**Artifact layout.** Everything generated lives under `target/`, which is disposable:

```
target/<target>/<mode>/trust-report.json      # v0.1, and stable
target/<target>/<mode>/obj/<crate>/*.o        # M3
target/<target>/<mode>/bin/<crate>[.exe]      # M3
target/cache/<sha256 of inputs>/              # M3, content-addressed
```

`mode` is `safety` or `proved`; a `dev`/`release` split arrives in M3 as a directory level
*below* mode, so a receipt never has to be re-read to know whether it was a debug build.

**What `new` writes.** Eight kinds, and the differences are the only things that vary:

| `--kind` | `crate-type` | default `mode` | targets written | body |
|---|---|---|---|---|
| `bin` | bin | safety | host | `fn main() { println!(…) }` |
| `lib` | lib | safety | host | one `#[total]` function with an `ens` |
| `service`, `net` | bin | proved | host | `serve` with `#[no_alloc] #[no_panic]` |
| `os`, `kernel` | bin | proved | `x86_64-unknown-none`, `aarch64-none-elf` | `#![no_std] #![no_main]`, `#[entry]`, reasoned `outb` |
| `gui` | bin | safety | linux + windows | `App::new(…)`, `on_draw` |
| `gpu` | bin | proved | host + `spirv-unknown-vulkan` | `#[kernel(block = 256)]` |

Two rules the scaffolder obeys, both learned the hard way: every generated crate must pass
`karat check --deny-warnings` as written (verified for all eight), and `[deps]` is emitted
empty with a commented example, because a hard-coded `../vendor/…` path is only correct at
one depth in one tree.



