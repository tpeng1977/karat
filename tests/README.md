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
