# 02 — Verification and the trust report

The point of Karat is not "has contracts". It is that a build produces a **receipt**: an
artifact plus a statement of exactly what was proved, what was assumed, and which machine
that statement is about. Rattle's sharpest lesson is that a verification story is only as
good as its accounting of the trusted base; Rust and C++ have no such accounting at all.

## 1. Layers

```
source .krt ──frontend (trusted, small, one per crate)──► COR ──► backends ──► bytes
                │                                         │
                │                                         ├── llvm      (reach, perf)
                │                                         ├── karatver  (verified subset)
                │                                         └── cranelift (dev only, never ships)
                │
                └── contracts ──► obligations ──► solver / proof ──► verdict
```

- **COR** (Karat Ownership Representation) is a typed, CFG-based IR with explicit drops,
  borrows and places. Contracts attach to COR, and each backend must preserve COR
  semantics for the subset it accepts.
- The **frontend is trusted**, and it is deliberately the only trusted component written
  in unsafe code. It must be small: one pass from AST to COR, no optimizations, no
  language extensions. It is fuzzed against the reference interpreter in `karatver`.
- **Backends are proved against COR**, not against source. That is Rattle's structure and
  the reason its theorems survive self-hosting.
- The CLI (`tools/karat`) is **not** in the soundness TCB — it emits no bytes in v0.1 — but
  it is in the TCB for the *receipt*, because it writes the report. That is why the report
  must be regenerable from source alone and why repro checks compare reports as well as
  artifacts: a tool that can print a nicer receipt than it earned is the failure mode this
  document exists to prevent.

## 2. Obligation classes

Every goal carries a class, because the classes have different costs and different failure
modes. `karat prove` groups by class.

| Class | Example | Discharged by |
|---|---|---|
| `bounds` | `a[i]`, `a[i..j]` | simplifier + `req` facts |
| `overflow` | `x + y`, `x as u8` | bitvector SMT |
| `division` | `x / y` | bitvector SMT (non-zero, no `MIN / -1`) |
| `init` | read of `MaybeUninit` | definite-assignment analysis |
| `alias` | `&mut` overlapping, raw pointer writes | separation logic |
| `termination` | `while`, `loop`, recursive `fn` | `decreases` + well-founded ordering |
| `panic` | any panic in `#[no_panic]` | effect check |
| `deadlock` | `lock()` order | lock levels, like Rattle's `Leveled` mutex |
| `race` | shared access from two threads | `Send`/`Sync`-style capability |
| `invariant` | `invariant { }` preserved by one iteration | SMT, with the pre-state as a fresh constant |
| `functional` | `ens` clauses | SMT, then `by { }` |

Eleven classes. The first six are what Rust's borrow checker and MIR do informally; Karat
states them so they compose with the last five, which Rust cannot express and C++ cannot
check.

Each class has one diagnostic code, so a failed goal is machine-triageable rather than
prose. The codes are reserved now and become live with the milestone that can emit them:

| Class | Code | Arrives |
|---|---|---|
| `bounds` | `E-0701` | M1 |
| `overflow` | `E-0702` | M1 |
| `division` | `E-0703` | M1 |
| `init` | `E-0704` | M1 |
| `alias` | `E-0705` | M1 |
| `termination` | `E-0706` | M2 |
| `panic` | `E-0707` | M1 |
| `deadlock` | `E-0708` | M3 |
| `race` | `E-0709` | M3 |
| `invariant` | `E-0710` | M2 |
| `functional` | `E-0711` | M2 |

The code says *which* obligation failed; the message names the goal ID, so
`E-0711: goal net_service::parse::ens#2 is open` is a thing you can grep for in CI and in
the review log.

## 3. Discharge

Three tiers, tried in order, and the report records which tier closed each goal.

1. **Simplify** — normalization, constant folding, congruence closure, alias facts from
   ownership. Free, no solver.
2. **SMT** — bitvectors, arrays, linear integer arithmetic, uninterpreted functions, with
   sequences encoded as (length, `select`). Budgeted per goal in *time*, not in cores: 2 s per
   goal and 30 s per crate on the development box (4 threads — `00 § Budget`), with the solver
   pool sized from `-j` so a bigger machine finishes sooner rather than differently. Timeout is
   `open`, never `proved`.
3. **Proof** — a `by { }` block in CL: `induction on xs`, `cases i < n`, `sep_auto`,
   `grind`, or a lemma from the crate's `proof/` module. CL's kernel is an LCF-style
   checker of ~2k lines with one axiom rule; proof terms are checked, not trusted.

A goal never silently becomes true: `admit` is `E-0401` unless the crate is built with
`--allow-admit`, and then the trust report's verdict is `assumed`.

Two rules that keep the tiers honest. First, the tiers are a chain, not a vote: tier 1 is a
sub-normal form of tier 2, so a goal that tier 1 closes and tier 2 refutes is a **compiler
bug**, reported as an internal error and failing the build — never a verdict. Second, a goal
that times out is `open`, which means the crate's verdict can be `partial` or `inventory` but
never `proved`; budget exhaustion is a result, not an absence of one.

## 4. Backends and the theorem

`karatver` compiles a subset of COR (no dynamic dispatch, bounded arithmetic, explicit
allocation sites) and emits, per function, a certificate that the emitted bytes refine the
COR function for the target's platform model. Certificates are checked by CL, so the
checker is the same one users already trust for their own proofs.

`llvm` is not proved. Instead:

- Every optimization we depend on is either (a) already covered by a published refinement
  result we cite, or (b) validated per compilation by a translation-validation pass that
  emits a CL obligation, or (c) explicitly listed as assumed for that target.
- `karat diff` runs the `karatver` and `llvm` artifacts on the same input corpus
  (10⁶ cases for the crate suite) inside the platform model's emulator, and reports any
  behavioral divergence. Divergence on a `proved` crate fails the build. The corpus is
  generated, hashed, and cached; 10⁶ cases at 64 bytes is 64 MB on disk, and the run is
  streamed, so the *development-box* budget of 1 GB of RAM and 60 s is met by construction
  (`00 § Budget`: 4 threads and 8 GB is CI's machine, not a product limit — on production
  hardware the same run may take every core and as much memory as it likes, because the
  algorithm is a single streaming pass and nothing in it is capped at four). The budget is
  a CI constraint for one reason: a verification step nobody can afford to run is a step
  nobody runs.

The honest summary, printed in every trust report: **a `proved` artifact is a theorem
about COR and the platform model, on the backend named, assuming the frontend and the
model.** That is a narrower claim than "correct", and wider than anything Rust or C++
offers.

A fourth path exists today and is deliberately *unproved*: the `c` backend (`12`) lowers the
subset in `12 § 2` to C and lets the system compiler finish. It emits no certificate, so a
crate built with it stays `inventory` in the trust report even after `karat build` produces a
binary. It exists so the toolchain can be end-to-end before `karatver` is real, and the report
says which backend produced the artifact.

## 5. The trust report

`karat trust` writes `target/<target>/<mode>/trust-report.json` next to the artifact, and
prints it as text. It is data, so a reviewer or a CI policy can gate on it.

The schema below is the **v0.1 schema as emitted today**; fields that arrive with M2/M3 are
listed after it rather than mixed in, so a reader can diff the file against the example.

```json
{
  "crate": "hello-os", "version": "0.1.0", "mode": "safety",
  "target": "x86_64-unknown-none", "backend": "karatver",
  "platform_model": "x86-64",
  "counts": { "files": 1, "lines": 116, "functions": 8, "goals": 7, "clauses": 3, "unsafe": 2 },
  "axioms": [],
  "unsafe": [
    { "file": "examples/hello-os/src/main.krt", "line": 55, "reason": "COM1 is the 16550 UART at 0x3F8 on every x86-64 PC; the board doc pins it", "proved": false }
  ],
  "assumed_progress": [
    { "file": "examples/hello-os/src/main.krt", "line": 52, "reason": "`putb` spins: 1 loop(s) assumed to make progress by the hardware" }
  ],
  "verdict": "inventory: 7 goals and 3 contract clauses across 8 functions, 2 unsafe blocks, 0 axioms; v0.1 does not typecheck, prove or emit code, so nothing here is a theorem"
}
```

What v0.1 does **not** yet put in the report, and what will add it: `platform_model` as an
object with `version` and `sha256` (M2, when `models/` exists), `compiler` with commit and
`reproducible` (M3, when there are artifacts to reproduce), `counts.proved` / `counts.open`
(M2, when a status other than `inventory` exists), and `trusted_crates` (M2, transitive
closure over the dependency graph). The keys above are stable API; the missing ones are
additions, never renames.

The verdict is one of exactly four strings, in this order of strength:

| Verdict | Means |
|---|---|
| `inventory` | goals were counted, none was discharged |
| `partial` | some goals proved, some open — the report names both counts |
| `assumed` | everything proved, but at least one `admit`, `#[spin]`, `bridge` dependency or model assumption carries it |
| `proved` | every goal discharged, no `admit`, no unreasoned assumption |

`inventory` is the only one v0.1 can produce, and it is the only honest one.

Rules the tool enforces about its own report:

- A crate with a goal in `open` **cannot** print `proved`. It prints `inventory` or
  `partial`.
- Every `unsafe` in the report has a reason string from source; there is no way to add one
  from the command line. Its `proved` field is `false` for a promise and `true` only for an
  `unsafe(…) by proof` block whose certificate checked — in v0.1 it is always `false`,
  because v0.1 has no checker.
- The platform model hash is part of the artifact's build id, so a model update invalidates
  cached proof results.
- Every goal ID in the report is the ID from `01 § 3.1`, so a receipt line and a diagnostic
  line name the same goal. A report that only counts goals is not a report.
- The JSON schema is versioned by `"schema": 1` once M2 lands; v0.1 emits the keys above and
  no `schema` field, so an old consumer sees an old object rather than a wrong one.
- `trusted_crates` is transitive and closing it over anything in `bridge` dialect marks the
  verdict `assumed`.

## 6. What we deliberately do not claim

| Claim we could make, and do not | Why not |
|---|---|
| The frontend is correct | It is trusted, small and fuzzed against the interpreter — that is mitigation, not proof |
| LLVM preserves semantics for every program | Per-pass validation, cited results and `karat diff`; the residue is assumed |
| The platform model equals the hardware | It is tested against recorded traces; a model version is a *stated* assumption |
| Device (GPU) code is correct | Only the host/device boundary and the launch config are checked |
| Timing, side channels, or liveness | Out of scope in v1; every report says so |
| A `safety` crate is proved | It carries no contracts; its report says `memory-safe`, not `proved` |
| Removing a proof obligation by editing the receipt | The report is generated, and `trust` rewrites it from source every run |

## 7. What we do claim, exactly

One sentence, and it is the whole product:

> For a crate in `proved` mode, every goal was discharged by the named backend for the named
> platform model, assuming the frontend, the model, the listed axioms and the listed
> `unsafe` blocks — and the receipt lists all four.

That is narrower than "correct" and wider than anything Rust or C++ offers, and it is
falsifiable: the receipt names each assumption, so a reviewer can attack them one at a time.

The claim decays in exactly three ways, all of them visible:

| Change | What it invalidates | Where it is recorded |
|---|---|---|
| platform model version | every goal on that target | model hash inside the build id |
| backend or backend version | every certificate that backend issued | `backend` field of the report |
| new dependency edge | the transitive `trusted_crates` list | report + `Karat.lock` |

If none of the three changed and the source bytes did not change, the receipt is still valid
— which is also the rule the build cache uses (`04 § 4`).

Writing this down is the difference between a verification project and a marketing claim.
Rattle does the same thing, which is why its README is credible; the difference here is that
Karat says it for nine targets and three backends instead of one.
