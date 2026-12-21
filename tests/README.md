# tests/ — the negative-path gate

`docs/05-evidence.md` proves the tool says the *right thing* when everything is fine. This
directory proves it says the right thing when something is wrong, which is the half that
users actually hit.

Every fixture is a crate that must **fail** `karat check`, with a specific set of
`(code, file:line)` pairs recorded in `expected/<name>.txt`. Passing means: same codes, same
lines, same count, exit code 1. A fixture that starts passing is as much a regression as a
green test turning red.

Each fixture is checked in **both renderings**: the terminal output is parsed into
`(code, file:line)`, and `check --json` is parsed into the same triples from the `diagnostics`
array (`docs/08 § 2`). The two must agree with the same expectation — two renderings, one
truth. A JSON document that will not parse is reported as `UNPARSABLE-JSON`, not as a crash:
the gate is supposed to diagnose, not to die.

```sh
cd tools/karat && cargo build --release -j4
pwsh tests/run.ps1        # Windows
```

## Fixtures

| Fixture | What it locks down |
|---|---|
| `unreasoned-unsafe` | a bare `unsafe { }` is `E-0301`, not a warning |
| `no-unsafe-crate` | `#![no_unsafe]` makes even a *reasoned* escape `E-0302` |
| `unknown-attr` | `#[totl]` is `E-0303` — a typo cannot silently drop an effect |
| `admit` | `admit` without `--allow-admit` is `E-0401`, and it points at the statement |
| `lost-delimiter` | an unterminated string is `E-0202` on its own line, an unclosed `{` is `E-0201` on the line it opened |
| `bad-manifest` | an unknown table is `E-0101`, a bad `mode` is `E-0102` **with the line it is on** |

## Two bugs this suite found on the day it was written

Worth recording, because they are the kind that a positive-only test suite never sees:

1. `E-0102` (bad `mode`, unknown backend) was reported with the manifest path and **no line
   number** — a diagnostic that tells you which file but not which line, in a file whose
   whole job is to be read.
2. A key inside an unknown table produced **two** diagnostics for one problem: "stray key
   outside a table" and then "unknown key in this table". The second added nothing, and a
   tool that pads its error count is a tool whose exit codes stop meaning anything.

Both were fixed in `tools/karat/src/manifest.rs` in the same change that added the fixture,
which is the rule: **a fixture and the behaviour it pins land together**, or the fixture
tests nothing.

## Adding a fixture

1. Write the crate under `tests/fixtures/<name>/` (`Karat.toml` + `src/main.krt`).
2. Run `karat check tests/fixtures/<name>` by hand.
3. Read every diagnostic and decide which are *right*. If one is wrong, fix the tool, not
   the expectation.
4. Write `tests/expected/<name>.txt`, one `CODE src/main.krt:LINE` per line, `#` comments
   allowed, order irrelevant.
5. `pwsh tests/run.ps1` must be green.

An expectation copied from the tool's output tests that the tool has not changed. An
expectation written from the specification tests that the tool is right. This file asks for
the second, and if the two disagree, the specification wins and the tool gets fixed.

## The benchmark gate

`pwsh tests/bench.ps1` is the tenth gate and the only one about speed. It has no fixtures and
no expectations; it has four crates and a file of numbers.

`bench/` holds four kernels, each a crate of its own so that a kernel that stops compiling is
that kernel's problem:

| Kernel | What it measures | Printed answer |
|---|---|---|
| `arith` | 60M iterations of `acc = acc + (i*3+7)/2 - i%5` — the shape of every scalar loop | `2700000030000000` |
| `sieve` | a 6M-byte sieve through `bytes`, `byte_at`, `set_byte` — addressing and bounds checks | `412849` |
| `matmul` | 128×128 fixed-point over three `[i64]` — the inner loop AI kernels are shaped like | `-11601` |
| `calls` | `fib(31)` — 2.7M calls, the cost of a frame | `1346269` |

The gate builds each crate both ways (`karat build`, the C route with `gcc -O3 -march=native`;
`karat native`, the direct backend), and does three things in this order:

1. **Agreement first.** Both binaries must print the same answer, and the answer must be the one
   the kernel was written for. A kernel that is fast and wrong is not a data point.
2. **Minimum of N runs.** `-Runs 5` by default. The minimum, not the mean: this machine runs a
   compiler, a VM and a chat client beside the benchmark, and a mean measures the neighbours. A
   baseline recorded while something else was busy is a false ceiling — the first recording of
   this file reported `calls` at 126 ms for C and the same binary re-ran at 25 ms ten minutes
   later (`docs/07 § Pass 55`).
3. **Compare with `bench/baseline.txt`** at a 1.25 tolerance, both columns. The C column is
   recorded too, because a ratio is the only number here that survives a hardware change, and a
   ratio needs both of its terms measured on the same machine, in the same run.

`-Record` rewrites `bench/baseline.txt`. It is run in the same commit that changes the backend,
never afterwards: a baseline recorded later has been recorded against a tree nobody has.

A ratio that crosses its ceiling (`docs/12 § 10.3`) is a failure, not a note. So is a kernel
whose answer changed, and so is a `native` column that improved while the `c` column moved by
more than the tolerance — the second of those means the machine changed, not the compiler.


## The agreement gate

`pwsh tests/agree.ps1` is the eleventh gate and the only one that compares the two compilers on
inputs that are not their own source. `bootstrap/karatc` is one source file compiled two ways — by
`karat build` through C, and by `karatn` straight to machine code — and both binaries are run over
every crate in `examples/` and every compiler in `bootstrap/`. Three things must match byte for
byte: the exit status, stdout (the C, or the same prefix), and stderr (the same named refusal in the
same place).

The fixpoint gates cannot see this class of defect by construction: they run the compiler on the one
input both builds are known to handle. This gate measured the size of `karatc`'s subset — it was
two crates written and ten refused by name, and since v0.37 it is **three written** (`examples/index`,
`bootstrap/karatc`, `bootstrap/karatn`), **twelve refused with a named error, none too slow** — and it
is one line away from the only `str`-parameter bug the project has had (`karatc: line 2: 5368879664`
instead of the sentence in its own source).

`-TimeoutSec` bounds each run (default 90 s). A crate past the bound is reported as slow and not
compared rather than failing: `karatc`'s emitter is quadratic in nesting depth, so a deeply nested
crate can take minutes in either build, and a comparison that never finishes proves nothing.

**The ladder.** The last three checks close the loop past "the two compilers agree on text": the
C-route `karatc` writes C for `bootstrap/karatn`, `cc -O2` builds that C into a working `karatn`,
and the binary it built must write the same 303,616 B image as the native compiler. If it does, one
C compile is enough to get from a compiler written in Karat to a self-reproducing one, and the Rust
backend is needed only for the first `karatc`. The ladder is skipped with a note when `cc` is not on
`PATH`.

A crate that carries a *recorded* known defect is reported as `known` rather than as a pass or a
failure: the gate keeps that defect's shape, and goes red if the shape changes, which is the only
way an entry leaves the table. The table is empty as of v0.38 — its one entry was R60-01, closed by
the one-byte `ModRM` fix in R61-01 — and the mechanism stays because the next one will need it.
