# 08 — Diagnostics

`04 § 6` says what a diagnostic looks like on a terminal. This document says what it *is*,
because for a compiler that agents and CI also read, the machine form is the primary form
and the terminal form is a rendering of it.

## 1. The anatomy of one diagnostic

A diagnostic has exactly these fields. Anything not in this list is not a diagnostic.

| Field | Type | Notes |
|---|---|---|
| `code` | string | `E-0301`, `W-0501`. Stable forever once shipped; a code is never reused for a different meaning |
| `severity` | `error` \| `warning` \| `note` | Only the first two affect the exit code |
| `message` | string | One sentence, lowercase start, no trailing period, no "please" |
| `file` | string | `/`-separated on every host. v0.1 prints the path as it resolved it (relative to the working directory); M1 makes it crate-relative, which is what `tests/expected/*.txt` already assumes |
| `line`, `col` | 1-based integers | `col` counts characters, not bytes, so a UTF-8 identifier does not shift a caret |
| `end_line`, `end_col` | optional | Present when the tool knows the span; absent is legal and means "this line" |
| `help` | optional string | The fix, imperative, one sentence. A diagnostic without a `help` must still say what is wrong |
| `related` | optional array | `{file, line, col, message}` — the loan site, the other branch, the earlier definition |

Ordering is deterministic and is part of the contract: by `file` (byte order of the relative
path), then `line`, then `col`, then `code`. Two runs on the same input produce the same
order or it is a bug — the same rule `docs/02 § 6` applies to receipts.

## 2. The machine form

`check --json` carries an array of exactly the fields above, alongside the existing crate
summary (`04 § 9`):

```json
{
  "crates": [ … ],
  "jobs": 4,
  "diagnostics": [
    { "code": "E-0301", "severity": "error", "message": "`unsafe` requires a reason",
      "file": "src/main.krt", "line": 41, "col": 5,
      "help": "write `unsafe(reason: \"why this is sound\") { .. }`" }
  ],
  "total": { "crates": 7, "files": 7, "functions": 40, "goals": 31, "errors": 0, "warnings": 0 }
}
```

Three rules make this usable by something that is not a human:

1. **No prose parsing.** Anything a consumer needs is a field. A consumer must never have to
   match on the `message`, and the message is free to be reworded without notice.
2. **No new keys without a document change.** Adding a key is a compatible change and needs
   an entry in this file; renaming or removing one is a break and needs an edition.
3. **Absent, not null.** A field that does not apply is omitted. `null` invites consumers to
   distinguish "no help" from "unknown help", and the compiler never knows the difference.

For the terminal, the same diagnostic renders as at most three lines (`04 § 6`): the header,
the location, the help. Colour is used only when stdout is a TTY and `NO_COLOR` is unset;
`--json` never carries colour or alignment.

## 3. Severity, exit codes, and the one place they couple

| Situation | Exit |
|---|---|
| no errors, no warnings | 0 |
| warnings only | 0, or 2 if a code is promoted to an error by `-D` |
| warnings with `--deny-warnings` | 2 |
| any error | 1 |
| the command cannot run (no crate, bad flag, missing backend) | 3 or 4, per `04 § 1` |

A warning is a claim that the code is legal and probably wrong; an error is a claim that the
tool cannot continue. The distinction is enforced by fixtures: `tests/fixtures/` holds one
crate per error class that must fail with exactly one code at exactly one line
(`tests/README.md`), and `tests/run.ps1` is green or CI is red.

## 4. Codes: allocation and lifetime

Bands are allocated by stage, not by topic, so a code's number tells you which phase found it:

| Band | Phase | Examples |
|---|---|---|
| `E-00xx` | driver, CLI, missing capability | `E-0001` |
| `E-01xx` | manifest and target resolution | `E-0101`…`E-0103` |
| `E-02xx` | lexing and delimiter structure | `E-0201`, `E-0202` |
| `E-03xx` | attributes, `cfg`, `unsafe` form | `E-0301`…`E-0304` |
| `E-04xx` | proofs, `admit`, contract form | `E-0401` |
| `E-05xx` | reserved for contract warnings that must become errors | `W-0501`, `W-0502` |
| `E-06xx` | dependencies and the lockfile | `E-0601` |
| `E-07xx` | obligation classes, one per class | `E-0700`, `E-0701`…`E-0711` |

`E-07xx` splits along the one line that matters: the numbered codes (`E-0701`…) are obligations
the *compiler* refuses because it cannot discharge them, and `E-0700` is an obligation *kept as a
check* — an array index whose bound the interval analysis could not prove, lowered to a checked
load (`12 § 8.7`). It is the only code this repository emits at run time, it is emitted by both
engines with identical text (`index 3 is out of bounds for length 3`), and the process exits 70
so a trap is distinguishable from a usage error (`11 § 3`).

A code is retired the same way a feature is: it stays valid for one edition after it stops
being emitted, and the registry entry says which edition retired it. Removing a code without
that grace period is a break in the interface, because every `#[allow(E-0301)]` and every CI
grep depends on it.

## 5. `#[allow]`, `#[warn]`, `#[deny]`

Lint control is per-item, not per-crate, and it is written where the exception is:

```karat
#[allow(W-0501)]                       // a loop whose invariant is the hardware's business
#[deny(E-0301)]
#[allow(E-0301, reason: "the FFI shim is the reason")]
fn tick() { … }
```

An `allow` for an error code is only legal with a `reason:`, and that reason reaches the trust
report the same way an `unsafe` reason does — otherwise "allow the safety check" becomes an
unlogged escape hatch. An `allow` for a code that was not emitted in that item is `W-0602`
(unused allowance), because silent allowances are how a codebase stops being checkable.

**Status as of v1.18.** This section is the specification; the front end parses `#[allow(..)]` and
does *not* honor it yet, on the item or on the loop, so a suppression written here is currently a
comment. `#[spin]` — the freestanding dialect's "this loop is a wait" — *is* honored, and it is what
`examples/no-os-halt` uses for its two device loops rather than muting `W-0501`/`W-0502`
(`07 Pass 142`, R142-04). The difference matters for how a warning is read: a warning that cannot be
suppressed is a warning that has to be answered, and "the hardware's business" is a better answer
than an empty attribute.

## 6. Language and tone

Diagnostics are English in v1, and the message is written for two readers at once: a person
who is wrong about their code, and an agent that must decide what to edit next. That leads to
four rules, all violated by at least one compiler we have used:

1. **Name the thing and the fix**: "`unsafe` requires a reason", not "invalid unsafe".
2. **Do not blame**: no "you forgot", no exclamation marks.
3. **Location before explanation**: the caret line comes before the paragraph. A reader who
   has scrolled past the caret is already editing.
4. **One diagnostic per cause.** A cascade is not a service. When a single mistake produces
   five errors, the first is the diagnosis and the other four are noise; suppress the noise
   rather than listing it (this is why `manifest.rs` gained an `ignored_table`, Pass 7).

Localisation is deliberately out of scope for v1: a translated diagnostic is a second copy of
the message that no fixture checks, and the machine form already means nobody has to parse
it. If it arrives later, it is a rendering layer keyed by `code`, never a change to `message`.

## 7. What this document does not say

- It does not promise a fix-it engine. `help` is prose; machine-applicable suggestions
  (`fix: {range, text}`) are a later key, and they must be added here first.
- It does not promise that every diagnostic has a `related` span. v0.1 never sets it.
- It does not define the *content* of any message beyond the code's meaning. Messages are
  free to improve; codes are not.

## 8. The compiler's own report: `check N`

The two compilers written in Karat do not carry a diagnostic registry of their own. When one of them
refuses a source it says `cannot parse near byte N (check K)`: `S[S_ERR]` holds `K`, and `fail(S, src)`
turns that number plus the byte offset into the one sentence. `K` is a **reporting aid, not a stable
code** — it names which assertion inside the compiler disagreed with the input — and `docs/00`,
`docs/12` and `docs/07` quote it whenever a defect had to be located by it. Three are worth naming
here, because all three have been mistaken for something else:

- **`check 21`** — no primary where an expression needed one (`expr_prim`). An unknown name in an
  argument list reads this way, which is why a `const` declared below its use looked like a syntax
  error rather than an ordering rule (`00 § Open`'s old item).
- **`check 60`** — the struct-item parser could not read a `struct` or `impl` item to its closing
  brace, including `impl` written on a name that is not a struct here. It is the code a *misplaced*
  item surfaces as, which is exactly how the constant-table overflow of `12 § 8.97` presented itself:
  `check 60` at byte 88, three regions away from the write that caused it.
- **`check 99`** — a **table is full**. v1.19 introduced `fn room(n, base, per, end)` and nine call
  sites that ask before writing: the fixup table, the symbol table, the label table, the function
  table, the struct table, the field table and the method table all set `99` and refuse rather than
  write into their neighbour. Its cure is a larger `S_*` layout or fewer items — never a weaker
  guard. With 341 rows claimed and 349 `const` items written, the program did not report `99` at all;
  it reported `60` and an offset, which is the failure mode this number exists to replace.