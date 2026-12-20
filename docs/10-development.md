# 10 — Working on Karat code

A language is only as usable as the tooling around the compiler, and this document is the
inventory of that tooling: what ships, what is reserved, and what is refused. Every command
named here appears in `04 § 1`; every milestone is in `00 § Milestones`.

## 1. The loop a person actually runs

```
karat fmt                    # rewrite in the one canonical style
karat check --deny-warnings  # structure today, types from M1
karat test                   # unit + integration, from M9
karat run -- args            # build and run, from M3
karat doc --open             # docs from doc comments, from M9
```

There is no `karat clippy`. Lints that are worth blocking an error on are *errors* with codes
(`08 § 4`); lints that are stylistic do not exist, because there is exactly one style and
`fmt` writes it. That is a decision, not an oversight: a second style is a second opinion
about code that nobody can settle.

## 2. Testing

`karat test` runs three kinds of test, all of them plain Karat:

| Kind | Where | What it can do |
|---|---|---|
| unit | `#[test]` in any module, in the same crate | reach private items, no `no_std` restriction beyond the crate's own |
| integration | `tests/*.krt`, each a crate depending on the library | only the `pub` surface, which is the surface a user has |
| kernel | `tests/kernel/*.krt` with `target = "*unknown-none*"` | run inside the platform model's emulator (`02 § 4`), no hardware required |

Rules that make the suite trustworthy:

- **A test that cannot fail is not a test.** `#[test]` bodies must contain at least one
  `assert!`-family call or return `Result`; a test with no assertion is `W-0801`.
- **No hidden globals.** Tests run in one process by default and the runner may run them in
  any order, so a test that mutates global state must be `#[serial]` and say why.
- **A failing test prints the inputs.** The runner records the arguments of the panicking
  assertion, which is why `assert_eq!` is a macro rather than a function (`01 § 13`).
- **The gate is `karat test`, not "the examples still check".** `docs/05` captures both.

The repository's own negative-path suite (`tests/fixtures/`, `tests/run.ps1`) is the model for
this: an expectation written from the spec, checked against the tool, and a failure that names
the code and the line.

## 3. Formatting

`karat fmt` is canonical and not configurable. 100 columns, four-space indent, one item per
line, trailing commas in multi-line lists, no alignment of `=` or `:` across lines (alignment
is a diff generator: one rename reformats a whole block). `karat fmt --check` exits 1 if
anything would change, which is the form CI uses.

Why no configuration: a project's style must be readable by someone who has never seen the
project, and a style file is a per-project dialect. Rust spent years learning that a *single*
formatter is worth more than a configurable one; Karat starts there.

## 4. Documentation

`///` documents the item below it; `//!` documents the module or crate. `karat doc` renders
MDX-free Markdown to static HTML, and refuses to build documentation that contains a broken
intra-doc link (`E-0901`) — a link that 404s is a promise the code did not keep.

Doc comments are **not** tests in v1. Doctests are attractive and expensive: they re-enter the
compiler per snippet, they need the crate's private context to be reproduced, and they fail
for reasons unrelated to the documentation. M9 may add them; until then an example in a doc
comment is a claim, and the tests in `tests/` are the evidence.

## 5. The language server

`karat lsp` speaks LSP over stdio and offers: diagnostics (the same objects as `08 § 2`),
go-to-definition, find-references, hover with the inferred type and the item's contract,
rename, and code actions for the fixes `08` calls `help`. It is a *client* of the same
analysis the CLI runs, not a second implementation — two implementations of name resolution
is the classic way to make an editor disagree with the build.

Incremental analysis is keyed on the same fingerprints as the build cache (`04 § 9`), so a
keystroke re-analyzes one item, not the crate. The target is 50 ms for an edit in a
10 000-line crate on the development box; it is a target, not a measurement.

## 6. Debugging and profiling

- **Debug info**: DWARF 5 on ELF, PDB on PE/COFF, `--debuginfo=none|line|full`. Line tables
  are generated from the same spans the diagnostics use, so a breakpoint and a caret agree.
- **Symbols**: a Karat symbol is mangled deterministically (`03 § 7`), and `--demangle` is
  what `gdb`/`lldb` plugins call. `#[no_mangle]` opts out.
- **Backtraces**: only where a panic handler prints them; a `freestanding` profile has no
  unwinder, so a panic there is `abort` plus a message, by design (`03 § 7`).
- **Profiling hooks**: `karat build --profile-hooks` emits `__karat_enter/__karat_exit`
  calls that `perf`/Tracy/Chrome tracing can consume. They are off by default and cost
  nothing when off.
- **`karat audit`** prints the unsafe surface of the dependency graph and the list of admitted
  goals — the command a reviewer runs before trusting a crate they did not write.

## 7. Editions and the bootstrap

An **edition** (`edition = "2027"`) pins the grammar, the meaning of a construct, and the
diagnostics that are errors. Editions are opt-in per crate, they are additive, and a crate on
an old edition can depend on one on a new edition — the ABI is the boundary, not the syntax.

Bootstrapping is staged and stated rather than implied:

1. **v0–v1**: the compiler is Rust (`tools/karat`), std-only, no dependencies. That is a
   supply-chain decision: a compiler you cannot audit is a compiler you cannot trust, and one
   with 400 transitive crates is not auditable.
2. **v1+**: the compiler is rewritten in Karat, `proved` where its own contracts allow, and
   the Rust build is kept as the reference for one release cycle — the classic
   self-hosting-with-a-witness pattern.
3. **Forever after**: the receipt for the compiler is published with the compiler, generated
   by the previous compiler. Trust is a chain, and a chain with a visible first link is
   better than one that starts "some binary".

## 8. What is reserved, and what is refused

| Command | Status | Note |
|---|---|---|
| `karat test` | M9 | reserved; today exits 3 with `E-0001` |
| `karat fmt`, `karat fmt --check` | M1 | reserved; the formatter lands with the parser it needs |
| `karat doc` | M9 | reserved |
| `karat lsp` | M9 | reserved |
| `karat audit` | M2 | reserved; needs the obligation inventory to be real |
| `karat run` | **implemented** (evaluator) | evaluates the subset in `docs/11` |
| `karat build` | **implemented** (`c` backend) | lowers the subset in `docs/12 § 2` to C and links it with the system compiler; `--target/--profile/--debuginfo` and the LLVM/karatver backends are still M3 |
| `karat bind` (C/C++ header import) | M5 | reserved; `03 § 7` describes what it generates |
| `karat clippy`-style lint tool | refused | one style, one formatter, errors with codes (`§ 1`) |
| `karat publish` to a central registry | refused | v1 is git + hashes + vendoring (`04 § 3`) |

A reserved command exits 3 with `E-0001` and a help line naming its milestone. A command that
silently succeeds without doing its job would be worse than one that refuses, which is the
same rule `04 § 9` applies to reserved flags.
