# 07 — Review log

Twenty-one review passes over `README.md`, `AGENTS.md`, `CHANGELOG.md`, `CONTRIBUTING.md` and
`docs/00`–`docs/10`, twenty comments per pass, 420 in total. Each comment names the file and
the claim, and says what happened to it. `fixed` means the document changed in this pass;
`kept` means the comment was checked and the text stayed, with the reason; `moved` means it
was deferred to a later pass or milestone and is named there.

The passes were chosen to attack different failure modes: arithmetic and counts, the holes in
the language spec, whether the examples are normative, what the receipt claims, the manifest
as a contract, the contract language, the agent-facing contract, falsifiability,
cross-document coherence, a hostile reader, scope (what the documents quietly refuse), the
lexicon, the type system, what crosses the ABI boundary, the library, diagnostics as an
interface, the workflow around the compiler, the build configuration as a language,
operations, the repository as an artifact, and finally a pass that names what is still missing
instead of adding another paragraph.

Three historical notes. Pass 1 recounts a 20-row C++ matrix that had been miscounted as 24;
Pass 11 *added* ten rows because the matrix was too short to justify "as versatile as C++",
so the current count (32) post-dates every entry above it. Pass 8's "95 ms" is superseded by
Pass 10's re-measurement (283 ms wall time, of which 241 ms is process start) and left visible
in R8-07 rather than edited away. Passes 12–21 grew the document set from eight files to
eleven; the counts in `00 § Canonical numbers` are the authority, not this paragraph.

Passes 22–28 were written after that total and are not part of it: Pass 22 is the executable
core (`karat run`), Pass 23 is the backend (`karat build`), Pass 24 is stage 0 of self-hosting
(`12 § 7`), Pass 25 is the overflow proof that replaced the per-operation check (`12 § 8`),
Pass 26 is the audit of that proof (`12 § 8.6`), and Pass 27 is the hardware — every core, and
the device when there is one (`12 § 9`, `03 § 5`). Their
row counts are in their own tables, and the closing section below still speaks for the first
twenty-one, which is why its title says so.

---

## Pass 1 — arithmetic and counts

| # | Where | Comment | Disposition |
|---|---|---|---|
| R1-01 | `02 §2` | The obligation table has 10 rows but `README` and the design claim 11 classes; a count nobody can derive is a count that will drift | **fixed**: added `invariant` (loop preservation) as the 11th, which the proof story needed anyway |
| R1-02 | `02 §2` | "The first six … the last four" summed to 10, contradicting the line above it | **fixed**: "the last five" |
| R1-03 | `03 §6` | "Of the 24 rows: 20 native, 3 bridge, 1 refused" — the table has 22 rows and the split is 17/2/3; four wrong numbers in one sentence | **fixed**: recounted from the table, and the sentence now names the three refusals so the count is checkable without counting |
| R1-04 | `03 §6` | "The two 'refuse' rows" contradicted "1 refused" two lines above | **fixed** with R1-03 |
| R1-05 | `00 §Scope` | "Targets: x86-64 and aarch64" omitted riscv64, which `03` and `karat target list` both ship | **fixed**: three instruction sets, nine triples, defined once |
| R1-06 | `00 §Milestones` | "roughly two engineer-years of machine time at 4 threads" is a unit error: machine time is not engineer-years, and the weeks sum to 82 | **fixed**: 82 serial weeks ≈ 1.6 calendar years at 4 threads, with the caveat that real teams are slower |
| R1-07 | `00 §Scope` | "Three backends" versus `karat target list` printing five backend names | **fixed**: three code generators plus two GPU emitters, which is what the table actually means |
| R1-08 | `04 §2` | "the parser is 200 lines" — it is 364 | **fixed**: measured, with the file named |
| R1-09 | `04 §7` | "binary is ~600 lines today" — 1,733 lines across four files | **fixed**: measured total plus a one-line map of the four files |
| R1-10 | all | Nine counts were stated in five documents with no single source; every pass would re-derive them differently | **fixed**: `00 § Canonical numbers` is now the only place a count is defined, with "the measurement wins" as the tie-break |
| R1-11 | `00 §Risks` | Mitigation cites `--only PREFIX`, a flag that does not exist in the CLI | **fixed**: `-j` capped at 4, which is what the budget actually needs |
| R1-12 | `00 §Risks` | Mitigation cites `karat crosscheck`, a command that exists nowhere | **fixed**: `karat model crosscheck`, introduced with M4 and marked as such |
| R1-13 | `00 §M1` | Exit criterion names `karat check --types`, an undefined flag | **moved**: Pass 9 adds it to the flag table as reserved |
| R1-14 | `01 §3.1` | A clause that cannot be lowered to COR was rejected with `E-0102`, which is a *manifest* code — one code, two meanings | **fixed**: new `E-0103`, and the reason it is an error rather than a drop |
| R1-15 | `04 §6` | The diagnostics table had no status column, so "reserved" and "implemented" codes looked alike | **fixed**: "In v0.1" column on every row, plus the `E-05xx` band rule |
| R1-16 | `02 §5` | Report path was `<target>/<profile>` while `04` and the implementation use `<target>/<mode>`; `profile` is not defined until M3 | **fixed**: unified on `mode`, with `dev`/`release` arriving below it in M3 (`04 §9`) |
| R1-17 | `02 §5` | The JSON sample disagreed with the emitted schema in five fields (model as object, `counts.proved`, `trusted_crates`, verdict text, target) — a sample that would fail a diff | **fixed**: replaced with a real capture from `karat trust examples/hello-os`, plus a separate "arrives later" paragraph so the sample stays diffable |
| R1-18 | `02 §5` | The example verdict `memory-safe (assumed: …)` is not one of the verdicts the rules allow | **fixed**: four-verb grammar — `inventory`, `partial`, `assumed`, `proved` — with the order of strength |
| R1-19 | `README` | "24-row matrix … the one refusal" repeated the wrong count and hid two refusals | **fixed** with R1-03 |
| R1-20 | `AGENTS §Baseline` | Baseline quotes 40 functions / 31 goals with no way to re-derive them | **moved**: Pass 9 names the `--json` totals command as the re-derivation |

## Pass 2 — the holes in the language spec

| # | Where | Comment | Disposition |
|---|---|---|---|
| R2-01 | `01` | Nothing said what `a + b` *means*: overflow was an obligation in `02` but undefined in `01`. A spec silent on integers is not a systems language | **fixed**: `§11` — two's complement, every op an obligation, explicit `wrapping_`/`saturating_`/`checked_` forms |
| R2-02 | `01` | Casts were unspecified; `as` on Windows-style code is where silent truncation lives | **fixed**: `as` is checked and needs a proof; lossy forms are spelled out so they can be grepped |
| R2-03 | `01` | Float semantics and rounding unstated, yet `03 §5` promises documented rounding on device | **fixed**: IEEE-754, round-to-nearest-even, no fast-math, `#[fma]` opt-in |
| R2-04 | `01` | No provenance or aliasing model — and C++'s worst UB (strict aliasing) had no stated replacement | **fixed**: provenance-carrying pointers; aliasing tracked by ownership, so the optimiser is never handed an invisible licence |
| R2-05 | `01` | `MaybeUninit` appeared in the C++ matrix with no `init` story behind it | **fixed**: `§11` — `MaybeUninit` is the only name for uninit memory, `assume_init` is the only way out |
| R2-06 | `01` | The matrix promises `#[repr(C)]`, `#[repr(packed)]`, `#[repr(P)]` bitfields; none were defined, and `#[repr(P)]` does not even parse as prose | **fixed**: `§11` defines `C`/`transparent`/`align`/`packed`/`u8`/`bitfields`, with the target's field order stated per target |
| R2-07 | `01` | Allocation failure semantics absent — null pointers are exactly what the language claims not to have | **fixed**: `Allocator` returns a value; failure is `Option` or `handle_alloc_error` per profile |
| R2-08 | `02 §2` | `race` and `deadlock` were obligation classes with no language surface at all | **fixed**: `§12` — `Atomic<T>`, orderings, `Mutex` lock levels, `Send`/`Sync` capabilities |
| R2-09 | `01` | Atomics and memory orderings never mentioned | **fixed** with R2-08: every atomic access states its ordering, no default |
| R2-10 | `03 §3` | Promised `async` with a work-stealing executor while the grammar has no `async` | **fixed**: `async` is out of v1 with a stated reason (a state-machine lowering in every backend before any is trustworthy); `03 §3` now says threads plus readiness callbacks |
| R2-11 | `01` | `#[thread_safe]` implied "no thread-locals" with no way to have one deliberately | **fixed**: `#[thread_local]` is the only route and it makes the item `!ThreadSafe` |
| R2-12 | `01` | Four macros appear in the examples (`klog!`, `vec!`, `assert!`, `include!`) and none was specified — D2 was quietly false | **fixed**: `§13` — hygienic declarative macros, and `core`'s macro list |
| R2-13 | `01` | Nothing said whether a contract written inside a macro is checked, which is the obvious way to smuggle an unchecked claim | **fixed**: checked after expansion, against the expanded body |
| R2-14 | `01` | No conditional compilation, yet `gui-app` targets three operating systems from one source | **fixed**: `§13` — `#[cfg]` over manifest-derived predicates, `E-0304` for a typo |
| R2-15 | `01` | `?` used by two examples, never defined; its interaction with `#[no_panic]` is exactly the interesting part | **fixed**: desugars to `match` + `From`, allowed in `#[no_panic]` because it cannot panic |
| R2-16 | `01` | `panic!` inside `#[no_panic]` had no stated consequence, and freestanding had no handler requirement | **fixed**: `panic` obligation; `#[panic_handler]` required in freestanding |
| R2-17 | `01 §9` | The grammar sketch omitted `macro`, `extern`, `for`, `where`, inner attributes and the `unsafe … fn` form — five constructs the examples use | **fixed**: rewritten to cover them |
| R2-18 | `01 §9` | A "grammar sketch" that silently elides `attrargs` and macro rules invites someone to implement the elision | **fixed**: says what it is, and names `scan.rs` as the executable opinion for v0.1 |
| R2-19 | `00 §D2` | "resolves every construct used in `examples/`" is not checkable by a machine or a reviewer | **fixed**: `01 §14` construct index, one row per construct, with the spec section that covers it |
| R2-20 | `01 §14` | The index only maps construct → section; a construct with no example is invisible | **fixed**: the table's trailing paragraph makes coverage gaps a tracked item instead of a surprise |

## Pass 3 — are the examples actually normative?

| # | Where | Comment | Disposition |
|---|---|---|---|
| R3-01 | `03 §2` | The OS snippet carried `#![no_unsafe]` while a kernel must touch MMIO — the document was demonstrating something the example deliberately does not do | **fixed**: the real attribute set, plus a comment explaining why `no_unsafe` is wrong here and what replaces it (reasons) |
| R3-02 | `03 §2` | `serial_init()` and `halt_with()` appear in no crate; a reader would search for them | **fixed**: the snippet now uses `Frames`, `klog!` and `halt` from `examples/hello-os` |
| R3-03 | `03 §2` | `klog!("…{n} pages free", n = …)` uses a named-argument form that exists in no macro spec | **fixed**: positional `{}`/`{:#x}`, which is what the example uses |
| R3-04 | `03 §2` | `halt()` with no argument contradicted `halt(why: &str)` in the example | **fixed** |
| R3-05 | `03 §2` | `_start()` had no `handoff` parameter, so the boot ABI struct appeared from nowhere | **fixed**: `_start(handoff: &Handoff)` plus a paragraph on where `Handoff` comes from |
| R3-06 | `03 §2` | `#[panic_handler]` body called an undefined function | **fixed**: `halt("panic")` |
| R3-07 | `03 §4` | The GUI snippet called `canvas.text(x, y, …)`; the example calls `text_centered(bounds(), …)`. Two APIs, one of which does not exist | **fixed**: the example wins, as `§Scope` says it must |
| R3-08 | `03 §4` | `app.on_draw(|canvas| …)` left the closure's parameter type implicit in a document that has no inference story | **fixed**: `\|canvas: &mut Canvas\|` |
| R3-09 | `03 §5` | The kernel example indexed with `thread_id()` alone — every block would write indices 0..255, a genuine data race disguised as an example | **fixed**: `block_id() * 256 + thread_id()`, with the bug named in a comment so it is not reintroduced |
| R3-10 | `03 §5` | `ceil(n, 256)` is not a function anywhere, and `(n + 255) / 256` is what the example uses | **fixed** |
| R3-11 | `03 §5` | The host side of a GPU program was never shown, though the example is half host code | **fixed**: `upload`/`launch`/`download` block |
| R3-12 | `03 §5` | After adding the host block, the `Device<T>` bullets repeated the prose above them | **fixed**: de-duplicated, and the bullets now say only what the snippet cannot show (fallibility, streams as library concerns) |
| R3-13 | `01 §1` | "Everything is `pub` or module-private" contradicted "fields private outside the module" one line above | **fixed**: two-valued visibility, fields private unless `pub` |
| R3-14 | `01 §1` | Closures are used by `gui-app` and specified nowhere; the interesting question (does it escape?) had no answer | **fixed**: `Fn`/`FnMut`/`FnOnce`, non-escaping by default, and why `on_draw` takes a generic |
| R3-15 | `01 §2` | "generic code that drops a `T` needs `T: Drop`" read as a suggestion rather than a bound | **fixed**: says it is a bound, and why linearity forces it |
| R3-16 | `01 §2` | Linear-by-default with no `mem::forget` answer: the first question any Rust reader asks | **fixed**: no safe `forget`; `ManuallyDrop` inside a reasoned block |
| R3-17 | `01 §5` vs `02 §3` | `by proof` in one document and `by { }` in the other | **fixed**: `by proof` normative, `by { }` the short form, both stated |
| R3-18 | `03 §2` | Cites "Rattle's `asm fn` model" for syntax that `01` never gives | **fixed**: `01 §5` now shows `asm!` with operands and clobbers, and says what an unproved `asm` block costs in the receipt |
| R3-19 | `01 §3` | Two examples call methods in contracts (`frames.free_count()`, `P::new(..).parse()`) but CL only allowed `call(f, x)` | **moved**: Pass 6 adds method and associated-call forms |
| R3-20 | `01 §4` | `#[kernel(grid = \|n\| …)]` puts a closure in an attribute, a form nothing allows | **moved**: Pass 6 adds the four legal attribute-argument shapes |

## Pass 4 — what the receipt actually claims

| # | Where | Comment | Disposition |
|---|---|---|---|
| R4-01 | `02 §2` | Eleven obligation classes with no mapping to diagnostics, so a failed goal had no machine-readable identity | **fixed**: class → code table (`E-0701`…`E-0711`), with the milestone that makes each live |
| R4-02 | `02 §4` | `karat diff` promised 10⁶ inputs with no cost: a verification step that does not fit the budget is a step nobody runs | **fixed**: 64 MB corpus, streamed, <1 GB RAM, 60 s budget, all stated as hard limits |
| R4-03 | `02 §6` | One table mixed "we do not claim" with a single "we do claim", under a header that said the opposite | **fixed**: split into "not claimed" and a separate `§7 What we do claim, exactly` |
| R4-04 | `02 §6` | "A `proved` crate has no UB: yes" was the strongest sentence in the repository and the least qualified | **fixed**: replaced by the one-sentence conditional claim, and the claim's three decay modes are tabulated |
| R4-05 | `02 §1` | "the frontend is trusted … the only trusted component in unsafe code" blurred two different things: the language frontend and the CLI that writes the receipt | **fixed**: CLI named as outside the soundness TCB but inside the receipt's, with the reason |
| R4-06 | `02 §5` | Nothing said whether a `safety` crate's receipt may borrow the word `proved` | **fixed**: `§6` row — a `safety` crate says `memory-safe`, never `proved` |
| R4-07 | `02 §5` | No statement that a receipt cannot be hand-edited into a better one | **fixed**: `§6` row — `trust` rewrites from source every run |
| R4-08 | `02 §5` | A receipt that counts goals but does not name them cannot be diffed against a diagnostic | **fixed**: goal IDs are `01 §3.1`'s IDs, stated as a rule |
| R4-09 | `02 §5` | The JSON had no version field and no stability promise, so `--json` consumers were guessing | **fixed**: stable keys forever, `"schema": 1` at M2, absent (not wrong) in v0.1 |
| R4-10 | `02 §1` | The diagram showed `source → COR → backends` but not where obligations are discharged relative to the cache | **kept**: the cache key rules in `04 §4` and the decay table in `02 §7` cover it; a second diagram would drift from the first |
| R4-11 | `02 §3` | "Timeout is `open`, never `proved`" — good rule, but nothing said what a timed-out goal does to the verdict | **moved**: Pass 9 ties it to the verdict grammar |
| R4-12 | `04 §6` | `E-0304` was needed by the new `cfg` rule and absent from the table | **fixed**: added as reserved |
| R4-13 | `02 §4` | "karatver emits a certificate per function" without saying what the certificate is about | **kept**: the sentence names the refinement relation (bytes refine COR for the model); a formal statement belongs in `docs/02`'s M5 section, not invented here |
| R4-14 | `02 §5` | `unsafe` entries carry `proved: false` always, which looks like a bug to a reader | **moved**: Pass 9 explains the field's two values and when `true` appears |
| R4-15 | `02 §2` | The classes' *costs* were said to differ but never given | **fixed** implicitly by R4-01's milestone column; the per-goal budgets are in `§3` |
| R4-16 | `02 §3` | Three tiers but no rule for what happens when tier 1 and tier 2 disagree | **moved**: Pass 9 adds the disagreement rule |
| R4-17 | `02 §7` | New section: the claim's scope (nine targets, three backends) repeated from `§6`'s old closing line | **fixed**: one statement, in `§7` |
| R4-18 | `02 §4` | LLVM bullet (a)/(b)/(c) is a three-way split with no list of which optimisations are in which | **moved**: Pass 8 makes the list an acceptance criterion of M3 |
| R4-19 | `02 §1` | fuzzing "against the reference interpreter" presumes an interpreter that is not in the repo | **kept**: it arrives with `karatver` (M5), and the sentence is about the frontend's obligation, not a present capability |
| R4-20 | `02 §3` | The proof language CL is described in one sentence with a line count but no grammar | **moved**: Pass 7 makes CL's restriction list explicit in `AGENTS.md` instead of pretending it is specified |

## Pass 5 — the manifest and lockfile as contracts

| # | Where | Comment | Disposition |
|---|---|---|---|
| R5-01 | `04 §2` | The manifest was shown by example only; a reader could not tell which keys exist and which are typos | **fixed**: complete key table, with types and meanings, and "anything else is `E-0101`" |
| R5-02 | `04 §2` | Nothing said a workspace table does not exist, while `01 §8` says a workspace "lists members" | **fixed**: `04` states there is no `[workspace]` in v0.1; `01 §8` was corrected to match (Pass 9) |
| R5-03 | `04 §3` | Path dependencies had no lock representation, which is the one everybody uses | **fixed**: `[[package]]` with `source = "path+…"` and a tree hash |
| R5-04 | `04 §3` | `--locked` was described as a default but never appeared as a flag | **fixed**: flags paragraph in `§9` |
| R5-05 | `04 §3` | A hash mismatch on a path dependency had no behaviour | **fixed**: `E-0601` rather than silent re-resolution |
| R5-06 | `04` | The artifact tree was described only in `02` (as a filename) and never as a layout | **fixed**: `§9` layout, with `target/cache` reserved for M3 |
| R5-07 | `04` | `-j` and the 4-thread rule were policy in `AGENTS.md` with no tool support | **fixed**: `-j` default 4, `KARAT_JOBS`, and the honest note that a larger value is reported rather than obeyed |
| R5-08 | `04` | `--json` consumers had no statement about ordering, floats or renames | **fixed**: stable keys, documented order, no floats |
| R5-09 | `04` | `karat new` was described as "8 kinds" with no statement of what each writes | **fixed**: kind → crate-type/mode/targets/body table |
| R5-10 | `04 §8` | The generated `[deps]` was hard-coded to `../../vendor/core`, correct at exactly one depth | **fixed**: empty with a commented example; all eight kinds now check clean as written |
| R5-11 | `04` | `--profile dev\|release` appeared in the command list and was defined nowhere | **fixed**: M3 below `mode`, stated in `§9` |
| R5-12 | `04 §5` | `karat publish`/`vendor` were described in present tense while both exit 3 | **moved**: Pass 9 marks them as M1/M5 in the command block |
| R5-13 | `04 §4` | "no paths in artifacts" conflicts with receipts that contain source paths | **moved**: Pass 9 states paths are crate-relative on purpose |
| R5-14 | `04 §7` | The zero-dependency claim is stated as a virtue with no cost named | **fixed**: `§7` names the cost (a hand-written TOML subset, a hand-written tokenizer) and the ceiling (30k lines, then self-host) |
| R5-15 | `04 §6` | Diagnostics are "always three lines at most" but examples elsewhere print two | **fixed** in the same pass as R5-16 |
| R5-16 | `04 §6` | No statement that `E-05xx` is the warning band, so a future loop *error* would collide with `W-0501` | **fixed**: band rule plus `E-0503` as the reserved loop-error code |
| R5-17 | `04 §2` | `mode` is validated against two values but the table did not say so | **fixed** with the key table's type column |
| R5-18 | `04 §8` | The v0.1 feature table claimed `new` is "8 kinds, correct manifests" — it was not true until R5-10 | **fixed**: "seven … check clean as generated" was too weak; all eight now check clean, and the table says so |
| R5-19 | `04 §1` | Commands took "a crate directory or a tree" with no statement of which directories are skipped | **fixed**: `target/`, `.git/`, `vendor/`, `node_modules/` |
| R5-20 | `04 §9` | `--allow-admit` was a flag whose effect on the verdict was only implied | **fixed**: stated as "turns `E-0401` into an `assumed` verdict" |

## Pass 6 — the contract language and its call forms

| # | Where | Comment | Disposition |
|---|---|---|---|
| R6-01 | `01 §3` | Two examples call methods inside contracts; CL only listed `call(f, x)` | **fixed**: `T::f(x)`, `x.f()`, and method-on-`result` all named as the same logic call |
| R6-02 | `01 §3` | `!` was listed under "mathematical arithmetic", which reads as factorial in a table about arithmetic | **fixed**: its own row, "logical negation, never bitwise" |
| R6-03 | `01 §3` | `result.is_ok() -> P` appears in the `net-service` contract with no statement that it is implication | **fixed**: the idiom is named in the `->` row |
| R6-04 | `01 §3` | `old(x)`/`unchanged(x)` cannot be used on a `&mut self` value without a receiver rule | **fixed**: `old(*self)`, `unchanged(self)` |
| R6-05 | `01 §3` | Nothing said whether `req` is checked at call sites or only at the definition — the difference between a spec and a comment | **fixed**: caller obligation, checked at every call site from M2 |
| R6-06 | `01 §3` | `ens` on a diverting function is vacuous, and the relationship to `#[no_panic]` was unstated | **fixed**: `ens` holds only on return; `#[no_panic]` is the separate claim |
| R6-07 | `01 §3` | Clauses could call `assert!` in principle, which would let a contract execute code | **fixed**: `assert!`/`debug_assert!` excluded from CL by name |
| R6-08 | `01 §3` | Trait methods with contracts: inheritance and weakening were undefined | **fixed**: impls inherit and may not weaken; an undischargeable trait `ens` is an error |
| R6-09 | `01 §3` | `for` loop invariant scope (the `xs[i..]` gift) was mentioned without saying what else is in scope | **fixed**: index in range, and `decreases` restricted to naturals or lexicographic tuples |
| R6-10 | `01 §3` | `decreases` measures had no domain, so `decreases { x as f32 }` was not obviously illegal | **fixed**: natural numbers or lexicographic tuples; everything else rejected |
| R6-11 | `01 §3` | A recursive `#[logic]` function was allowed with no termination requirement, which makes the logic unsound | **fixed**: it must state a measure or it is not total |
| R6-12 | `01 §3` | Goal IDs were defined only by example output in `04`/`05`, never by grammar | **fixed**: `§3.1` defines all five forms and the `ident` rule |
| R6-13 | `01 §3.1` | Nothing said IDs are stable under refactors that do not reorder clauses, which is why IDs exist | **fixed** |
| R6-14 | `01 §4` | Effect transitivity was implied for direct calls and unstated for `dyn Trait` and generics | **fixed**: the effect is part of the trait method's signature, so a dynamic call cannot launder it |
| R6-15 | `01 §4` | `#[entry]` was used in examples and never given a meaning in the effect system | **fixed**: implicitly divergent and `#[unconfined]` |
| R6-16 | `01 §4` | `#[irq_safe]` had no companion item that creates an interrupt context, so the effect was unfalsifiable | **fixed**: `#[interrupt]` marks the handler and requires `#[irq_safe]` on the body |
| R6-17 | `01 §4` | Four attribute-argument shapes were in use (`block = 256`, `grid = \|n\| …`, `reason = "…"`, bare) and none was specified | **fixed**: table of the four, with "anything else is `E-0303`/`E-0101`" |
| R6-18 | `01 §5` | `by proof` was described as "discharged by a CL proof" without saying what is proved | **fixed**: the block refines its specification, and the receipt lists a certificate |
| R6-19 | `01 §5` | Three assumption mechanisms (`unsafe`, `admit`, `[[axiom]]`) were scattered across three documents with no comparison | **fixed**: `§5.1` table with scope and receipt effect for each |
| R6-20 | `01 §10` | `mode` and `dialect` were both "safety | proved" and were used interchangeably in prose | **fixed**: §10 opens with the two axes — checking strength vs source provenance |

## Pass 7 — the agent contract, and whether any of it was testable

This pass changed code as well as prose. Reviewing `AGENTS.md` made it obvious that the
repository had no negative tests, and adding them found three bugs in the tool.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R7-01 | `tests/` | Every gate in the repository proved the *happy* path; nothing proved that a wrong program is rejected | **fixed**: `tests/fixtures/` — six crates that must fail, `tests/expected/*.txt`, `tests/run.ps1` |
| R7-02 | `AGENTS §Hard rules` | Eight implemented error codes, zero tests pinning any of them | **fixed**: rule 8 — a diagnostic and its fixture land together |
| R7-03 | tool | `E-0102` (bad `mode`, unknown backend) was reported with a path and **no line number** — caught by the first fixture run | **fixed** in `manifest.rs`: `mode_line` and `Target.line` are carried into the diagnostic |
| R7-04 | tool | A key inside an unknown table produced two diagnostics ("stray key" then "unknown key in this table") for one problem | **fixed**: `ignored_table` suppresses the echo; one header error, one message |
| R7-05 | `tests/fixtures/lost-delimiter` | The first version had balanced braces, so `E-0201` was never exercised — the fixture tested half of what its name claimed | **fixed**: added an unclosed block; expectation now covers `E-0202` and `E-0201` on the right lines |
| R7-06 | `tests/run.ps1` | First parsing regex was non-greedy on the path separator and captured the drive letter | **fixed**: slice at `fixtures/`, so expectations are independent of where the repo lives |
| R7-07 | `tests/run.ps1` | It compared diagnostics but never asserted the exit code, so a fixture that started passing would still report `ok` | **fixed**: "crate passed but must fail" is its own failure |
| R7-08 | `tests/run.ps1` | `"$rel:$n"` is a parse error in PowerShell (variable followed by colon) | **fixed**: `-f` format strings |
| R7-09 | `AGENTS §Commands` | Gates section named one gate; there are now two | **fixed**: `check` and `tests/run.ps1`, both required before handoff |
| R7-10 | `AGENTS §Baseline` | Baseline did not mention the fixture suite, so a stale suite would have gone unnoticed | **fixed**: "6 fixtures failing exactly as specified" |
| R7-11 | `AGENTS §Escalation` | Told the reader to append an `## Open` entry to a section that did not exist | **fixed**: `00 § Open` created, empty, with the shape stated |
| R7-12 | `AGENTS §Escalation` | No template, so every escalation would look different | **fixed**: Facts / Tried / Options / Blocked by, and nothing else |
| R7-13 | `AGENTS` | No review cadence for the documents themselves, which is how docs drift back | **fixed**: one pass per milestone, ten failure modes in a fixed order |
| R7-14 | `AGENTS` | "Definition of done" covered changes to code, not changes to documents | **fixed**: five-item document DoD, including the canonical-numbers rule |
| R7-15 | `AGENTS` | No rule that an expectation is authored from the spec rather than copied from output | **fixed**: rule 9, because a copied expectation pins the bug |
| R7-16 | `AGENTS §Map` | Repository map was missing `tests/` and `docs/05`–`07` | **fixed** |
| R7-17 | `tests/README.md` | Did not exist; a suite nobody can extend is a suite that decays | **fixed**: purpose, fixture table, two-bugs-found section, add-a-fixture procedure |
| R7-18 | `AGENTS §Hard rules` | Rule 1 listed the ways to weaken a claim and omitted `#[spin]`, the newest one | **fixed**: "no adding `#[spin]` to quiet a termination warning" |
| R7-19 | `AGENTS` | Style section said "codes are stable" without saying where the list lives | **fixed**: `docs/04 § 6` named, and the status column means a code can be reserved but not silently emitted |
| R7-20 | `AGENTS` | Escalation warned against silencing a goal but not against the specific tempting version — deleting a contract to get a green gate | **fixed**: named explicitly, with the reason it is unrecoverable |

## Pass 8 — is the task falsifiable?

| # | Where | Comment | Disposition |
|---|---|---|---|
| R8-01 | `00 §Deliverables` | Seven acceptance criteria with no way to run any of them: every row was an opinion | **fixed**: "How to check it" column with a command per row and the expected exit code |
| R8-02 | `00 §D3` | "stable goal ID with a status" could not be checked | **fixed**: `prove --json`, which emits `id`/`status` (implemented in this pass, R10-15) |
| R8-03 | `00 §D4` | "a crate with an unreasoned `unsafe` fails `check`" had no crate | **fixed**: the `unreasoned-unsafe` fixture |
| R8-04 | `00 §D7` | The table implied D1–D7 were met; D7 requires a backend that does not exist | **fixed**: the row says "specified, not met", and why |
| R8-05 | `00 §Risks` | Risks had mitigations but no **trigger** — a risk you cannot notice is a worry | **fixed**: trigger column on all seven |
| R8-06 | `00 §Risks` | Mitigation cited `karat crosscheck` (no such command) | **fixed**: `karat model crosscheck`, introduced with M4 |
| R8-07 | `00 §Risks` | "examples must stay under 60 s" was a target with no measurement | **fixed**: measured, so the budget is headroom rather than a hope. Pass 8 first wrote "95 ms"; Pass 10 re-measured properly (real process wall time, 10 runs) and corrected it to 283 ms median with 241 ms of that being process start — the first number was a measurement error, which is the same failure mode the section warns about |
| R8-08 | `00 §M3` | "produces ELF/PE/COFF objects" says nothing about whether the optimizer is trustworthy | **fixed**: M3 exit criterion now requires the cited/validated/assumed lists |
| R8-09 | `02 §4` | The three-way optimization split had no owner and no deadline, so it was decoration | **fixed**: it is now an M3 acceptance criterion with the three lists named |
| R8-10 | `00 §Out of scope` | `async`, JIT and dynamic loading were neither in scope nor out of it — the worst of both | **fixed**: listed as refused for v1, with the pointer to `01 §12` |
| R8-11 | `00` | No statement of what "v1 done" means for the project as a whole | **fixed**: one sentence — a stranger, a bootable shell, a receipt |
| R8-12 | `00 §Mission` | Mission says "boot loader"; M7 claims a boot image to a shell. Not a contradiction, but never stated | **kept**: `03 §2` spells out bootloader → paging → interrupts → shell, so the mission is the summary of that chain |
| R8-13 | `00 §Deliverables` | D1–D5 shipped status was prose above a table that did not distinguish met from specified | **fixed**: D7 marked, and the paragraph says which rows the "how to check" command actually exercises |
| R8-14 | `00 §Open` | New section: blocked work had no home, which invites a workaround instead of a record | **fixed** |
| R8-15 | `00 §Canonical numbers` | The table had no rule for what happens when a measurement disagrees with it | **fixed**: "the measurement wins" |
| R8-16 | `00 §Risks` | The largest risk in a documentation-heavy project — docs outrunning the tool — was absent | **fixed**: seventh risk, with the review log as its mitigation |
| R8-17 | `00 §M0` | M0's exit criterion was "D1, D2, D5 green", which conflates a milestone with three other rows | **kept**: the rows are the definition; duplicating them would be the drift this pass is fighting |
| R8-18 | `00 §Deliverables` | "Reproducible from a clean checkout" was asserted with no clean-checkout procedure | **fixed** by R8-01: every row names a command, so "clean checkout" means "run these" |
| R8-19 | `00 §Milestones` | Budget column in weeks with no indication of whether it is wall-clock or effort | **fixed**: the paragraph below the table converts 82 serial weeks to ~1.6 calendar years at 4 threads |
| R8-20 | `00 §Deliverables` | D2's acceptance ("resolves every construct") remained the least mechanical row | **fixed** by `01 §14` + the document DoD, which forces a construct into the index or into the coverage-gap paragraph |

## Pass 9 — coherence between the documents

| # | Where | Comment | Disposition |
|---|---|---|---|
| R9-01 | `01 §8` | "A workspace is a directory whose manifest lists members" contradicted `04 §2`'s "there is no `[workspace]` table" | **fixed**: workspace is a tree, discovered by walking; no manifest |
| R9-02 | `00 §M1` | Cited `check --types`, which the flag list did not contain | **fixed**: `04 §9` lists `--types` as reserved for M1, exiting 3 until then |
| R9-03 | `00 §D7` | Cited `build --check-repro`, same problem | **fixed**: reserved flag, documented, exits 3 |
| R9-04 | `04 §5` | `publish`/`vendor` described in present tense while both exit 3 | **fixed**: marked M5/M1, and `vendor/` is stated to be a hand-written slice rather than their output |
| R9-05 | `04 §4` | "No paths in artifacts" conflicted with receipts that contain paths | **fixed**: receipts are crate-relative on purpose, and that is why they reproduce |
| R9-06 | `02 §3` | Tier 1 and tier 2 could disagree with no stated behaviour | **fixed**: they are a chain; disagreement is a compiler bug, not a verdict |
| R9-07 | `02 §3` | A timed-out goal's effect on the verdict was unstated | **fixed**: timeout is `open`, so `proved` is unreachable |
| R9-08 | `02 §5` | `unsafe[].proved: false` always, with no explanation — looked like a stub | **fixed**: `false` for a promise, `true` only for a checked `by proof` block, always `false` in v0.1 |
| R9-09 | all | No glossary; COR, CL, verdict, receipt, mode and dialect were each glossed in a different document | **fixed**: `docs/06-glossary.md`, one row per term, plus a reading order |
| R9-10 | `00 §Canonical numbers` | Document count said "this file + 01–05", now wrong | **fixed**: `README`, `AGENTS`, `00`–`07`, and a fixture-count row |
| R9-11 | `AGENTS §Map` | Map listed seven documents; there are ten | **fixed** with tests/, 05, 06, 07 |
| R9-12 | `README` | No pointer to the glossary, evidence, review log or fixture gate | **fixed**: quickstart runs both gates and names the reading order |
| R9-13 | `04 §6` | `E-0304` was added for `cfg` in Pass 2 but the "codes" count in `00` was not updated | **fixed**: the canonical row says "plus reserved bands" instead of a number that will rot |
| R9-14 | `02 §5` | Goal IDs were required to match `01 §3.1`, but `01 §3.1` did not exist until Pass 6 | **fixed**: cross-reference is now real |
| R9-15 | `03 §2` | Referenced `#[interrupt]` nowhere, while `01 §4` introduced it | **fixed**: `03 §2` names the handler item and the vector table requirement is stated in `01 §4` |
| R9-16 | `04 §9` | `karat new` table said `service` and `net` are the same kind; `main.rs` treats them the same but the names differ | **kept**: one template, two names, documented as one row — the alias is deliberate |
| R9-17 | `01 §13` | Named `core`'s macros; `vendor/core` does not define `klog!` yet | **moved**: M1 adds the macro item; the spec says "core supplies", which is a claim about the library, and the example's use is a coverage gap recorded in `01 §14`'s trailing paragraph |
| R9-18 | `05` | Evidence transcript predated this review: no fixture gate, no new timing | **fixed**: regenerated after the code changes, with the fixture run included |
| R9-19 | `04 §1` | Command block listed `fmt|doc|tree|add|remove|vendor` as M1/M5 but the exit-3 behaviour was only implied | **fixed**: "(today: `E-0001`, exit 3)" in the block |
| R9-20 | `README` | Said "one page" and had grown three separate claims that belong in `docs/` | **kept**: README states the position and links; the numbers it keeps (9/3/22/1,733) are the ones a reader needs before deciding to read further |

## Pass 10 — a hostile reader

| # | Where | Comment | Disposition |
|---|---|---|---|
| R10-01 | `00` | A stranger's first sentence is "this is vaporware"; the documents had no answer and no place to put one | **fixed**: `00 § Objections, answered`, ten rows |
| R10-02 | `00` | "Why not Rust + Kani/Prusti/Verus?" is the strongest technical objection and was unaddressed | **fixed**: answer rests on contracts-in-COR surviving every backend; the falsifier is named (`02 §7`) |
| R10-03 | `00` | "Why not F\*/Lean for the verified part?" — the adoption argument was implied, never written | **fixed** |
| R10-04 | `00` | "Rattle already did this" would be the first reply from anyone who has seen the parent | **fixed**: the answer separates structure (borrowed) from scope (spent on reach) |
| R10-05 | `00` | Linearity was defended in `01 §2` but not against the objection that it is unusable | **fixed**: `#[derive(Drop)]` + `safety` mode, in both places |
| R10-06 | `00` | "Nobody will learn CL" had no answer beyond the tier list | **fixed**: CL is small by construction — no unbounded recursion, no `assert!` |
| R10-07 | `00` | "M5/M7 will never land" deserved an honest probability, not a roadmap | **fixed**: the answer is the milestone ordering, which is why M0 shipped first |
| R10-08 | `00` | "The receipt can be forged" is the objection that matters most for a project whose product is a receipt | **fixed**: CLI admitted into the receipt TCB, regeneration + `--check-repro` named, signing stated as M3 |
| R10-09 | `00` | "Eight documents, one parser" — the ratio needed a defence or a change | **fixed**: the defence is that specs precede parsers, and the ratio is stated rather than hidden |
| R10-10 | `00` | "10⁶ differential inputs prove nothing" is correct and was worth conceding in writing | **fixed**: conceded in the same sentence that describes the test (`02 §4`) and in the objections table |
| R10-11 | `00` | "GPU is marketing" — the claim was already narrow, but never phrased as a claim someone could check | **fixed**: "the boundary is checked and the rest is labelled" |
| R10-12 | tool | `prove --json` did not exist, so D3's "how to check" could not be written honestly | **fixed**: implemented in this pass; ids and statuses, plus a `proved: 0` total |
| R10-13 | `04 §8` | The feature table did not list `prove --json` as an interface | **fixed**: D3's row and `04 §8` now agree |
| R10-14 | `README` | Claimed "no dependencies" without saying what that costs (a hand-written TOML subset, a hand-written lexer) | **fixed**: the cost is named in `04 §7` and the README points at it |
| R10-15 | `README` | A reader could finish the page without knowing that `build` fails on purpose | **kept**: it is the second sentence of the document, above the fold, which is the right place for the worst news |
| R10-16 | `00` | The objections table could become a place to argue instead of a place to record; no rule for when a row changes | **fixed**: every row that is not yet true names its milestone |
| R10-17 | `02 §6` | "We do not claim" table grew a seventh row for `safety` crates, which contradicts nothing but needed saying | **fixed** |
| R10-18 | `01 §14` | The construct index is the answer to "is the spec complete?" but was written after the examples | **kept**: order does not matter, coverage does — and the trailing paragraph makes gaps visible |
| R10-19 | whole repo | A reader cannot tell which numbers are measured and which are planned | **fixed**: `00 § Canonical numbers` marks each row's source, and `05` is a transcript |
| R10-20 | `07` | This log itself: ten passes, one file, no index | **fixed**: each pass opens with the failure mode it attacked, so a reader can jump to the argument they care about |

---

## Pass 11 — the quota was mistaken for the product

The lens this time: **scope**. Ten passes had checked whether the documents were true about
what Karat *is*; none had asked what they quietly refused, or where a constraint belonging to
one 4-thread machine had hardened into a property of the language. The trigger was a single
sentence from the owner — "cpu, disk, ram quota is set here; in production it can use all the
resources; it should be as versatile as C++" — which the documents contradicted in six places.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R11-01 | `AGENTS.md` | "4 threads is a hard ceiling" reads as a property of the toolchain; it is a property of one box | **fixed**: section retitled "the development box, not the product", with the quota/ceiling distinction stated before the table |
| R11-02 | `AGENTS.md` | Nothing stopped a future change from encoding the quota into behaviour — no rule, so no review | **fixed**: hard rule 10 ("the quota is not the product"): no constant `4`, no `-j` default of 4, no fixed-size pools, no artifact caps |
| R11-03 | `04 §9` | `-j N` **defaulted to 4** — the quota compiled into the shipped CLI, the exact defect rule 10 now forbids | **fixed in code, not only in prose**: `Flags` gained `jobs`, the default is `available_parallelism()`, `-j4`/`-j 4`/`--jobs` all parse, an over-host value is clamped with a note, and `check --json` reports `"jobs"`. `-j4` previously tripped the unknown-flag warning, which is how the defect survived eleven passes: nobody could type it in a gated command |
| R11-04 | `02 §4` | "1 GB of RAM and 60 s — both are hard limits" turns a CI affordability argument into an algorithmic limit | **fixed**: relabelled dev-box budget, with the reason the algorithm is a single streaming pass and therefore scales |
| R11-05 | `00 §Risks` | The risk row treated the 4-thread box as the design target, so "we never stressed it" read as acceptable | **fixed**: the row now separates budget from ceiling and keeps the "untested" admission |
| R11-06 | `00` | There was no place where "dev box" and "product" were defined, so every number was ambiguous by default | **fixed**: new `§ Budget` with a two-column table and four binding rules |
| R11-07 | `00` | A resource number could appear in any document with no label, and a reader could not tell whose machine it described | **fixed**: rule — every number is labelled *dev-box* or *hard*; a number with no label is a bug |
| R11-08 | `00 §Milestones` | "82 weeks at 4 threads ≈ 1.6 years" used the quota as a scheduling constant, implying the compiler cannot use more | **fixed**: M8 added; sum 92 weeks ≈ 1.8 years, with the note that the 4-thread divisor is this team's estimate, not a compiler property |
| R11-09 | `00 §Out of scope` | **`async`/`await`, dynamic loading and reflection were refused outright.** C++ has all three, so the refusal made "as versatile as C++" false — the single largest scope defect found in eleven passes | **fixed**: moved to M8 with the lowering named (`#[coroutine]`, `lib::open` + checked vtable, `#[reflect]` at comptime); only JIT stays out, for the same reason it is not in C++ — it is a library, not a feature |
| R11-10 | `01 §12` | "No `async`/`await` in v1" was correct as a schedule and wrong as a policy: it read as permanent | **fixed**: rewritten as sequenced-not-dropped, pointing at M8 and at the one shared state-machine lowering |
| R11-11 | `03 §6` | The 22-row matrix silently omitted ten C++ capabilities that matter for reach: function pointers, threads/TLS, structured bindings, coroutines, plugin loading, reflection, extended floats, process entry, varargs, non-local jumps | **fixed**: ten rows added; 32 rows = 25 native / 3 bridge / 4 refuse |
| R11-12 | `03 §6` | Three of the new native rows have no mechanism yet, so marking them "native" would have been a lie in the same table that advertises honesty | **fixed**: tagged `(M8)` in the decision column, with the rule that a `(M8)` row must become native or be rewritten publicly as bridge/refuse |
| R11-13 | `03 §6` | Refusals were listed without the mechanism that replaces them, which is what makes a refusal a decision rather than a hole | **fixed**: every refuse row names its replacement (`Result`, `#[coroutine]`, manifests, proved-absence) |
| R11-14 | `03 §6` | `setjmp`/`longjmp` and computed `goto` were absent from the matrix although C code uses them for coroutine-style control flow | **fixed**: added as `refuse`, with `Result`/`#[coroutine]` as the replacement |
| R11-15 | `03 §6` | Variadic functions (`printf`) were unmentioned; they are a real C++ capability and not expressible as a Karat function | **fixed**: `bridge` via `#[varargs] extern "C"`, stated as an ABI-only facility |
| R11-16 | `00 §Mission` | Versatility was implied by the borrow table but never stated as a constraint with a failure condition | **fixed**: two constraints at the top — versatility is the point (a C++ capability Karat cannot reach is a defect), and resources belong to the user |
| R11-17 | `00 §D6` | The acceptance criterion for parity counted rows but did not require each refusal to name a replacement, so a hole could pass | **fixed**: D6 now requires the replacement too |
| R11-18 | `README` | Said "22-row matrix … 17/2/3" and described the refuse set without `setjmp`; also said nothing about resources | **fixed**: 32/25/3/4, the `(M8)` note, and a resources bullet pointing at `00 § Budget` |
| R11-19 | `AGENTS.md` | Nothing made versatility reviewable, so a future implementation could quietly narrow the matrix | **fixed**: hard rule 11 — a C++ capability Karat cannot reach is a defect, and `03 §6` is the list it is measured against |
| R11-20 | whole repo | `AGENTS.md` still said "ten passes" and its cadence stopped at the hostile reader, so the eleventh lens had no home | **fixed**: eleven passes, cadence extended with *scope*, one pass per milestone M1–M8 |

---

## Pass 12 — the lexicon was never written

A grammar sketch with no tokens under it is a drawing of a language. Every lexer question had
to be answered from an example, and the examples do not cover the interesting cases.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R12-01 | `01` | No encoding rule. UTF-8 was assumed, BOM was not mentioned, CRLF was not mentioned | **fixed**: `§ 15` — UTF-8, no BOM, CRLF normalised before lexing so line numbers are lines |
| R12-02 | `01` | Invalid UTF-8 had no code and no behaviour | **fixed**: `E-0203`, allocated in `04 § 6` and reserved (M1) — v0.1 reads files as `String` and would fail to read at all, which is noted |
| R12-03 | `01` | Tabs: expanded or not? A caret column depends on the answer | **fixed**: tabs are legal, not expanded, one character for column purposes; the canonical style uses spaces, which is why `fmt` is normative |
| R12-04 | `01` | Identifier grammar unstated; Unicode identifiers unstated | **fixed**: ASCII-only, with the reason (homoglyph review) written down instead of left as an accident of the tokenizer |
| R12-05 | `01` | Naming conventions were folklore | **fixed**: UpperCamel/snake/SCREAMING stated, with `W-0802` as the warning |
| R12-06 | `01` | No keyword list, so "can I name a variable `macro`?" had no answer | **fixed**: full reserved list, plus the contextual list (`req`, `ens`, `by`, …) and the reserved-for-future list (`async`, `await`, `yield`) |
| R12-07 | `01` | `async`/`await` were not reserved, so M8 would have needed a breaking rename | **fixed**: reserved now; the note says why a keyword costs nothing before it is used |
| R12-08 | `01` | Integer literal suffixes, separators, and bases unstated | **fixed** |
| R12-09 | `01` | Unsuffixed literal defaulting was implied nowhere; `let x = 5` had no type | **fixed**: `i32`/`f64` default, stated as a rule |
| R12-10 | `01` | "A literal that does not fit" had no code path | **fixed**: it is the `overflow` obligation (`E-0702`) discharged at compile time, not a wrap |
| R12-11 | `01` | String escapes unstated — `\0`, `\xNN`, `\u{…}` were guesses | **fixed** |
| R12-12 | `01` | Raw strings unstated, so `r"…"` in an example was unspecifiable | **fixed**: `r"…"`, `r#"…"#` |
| R12-13 | `01` | Byte strings unstated, although `core::ptr` and UART examples need them | **fixed**: `b"…"` → `&[u8; N]` |
| R12-14 | `01` | `char` width unstated; a surrogate is not a scalar value and the doc did not say so | **fixed**: one Unicode scalar value, stated |
| R12-15 | `01` | Comment forms unstated; whether block comments nest is a real portability trap | **fixed**: `//`, `///`, `//!`, nesting `/* */`, `/** */`, `/*! */`; unterminated is `E-0202` |
| R12-16 | `01` | Semicolon rules unstated. Without a statement, a reader assumes ASI or C rules | **fixed**: explicit `;`, no automatic insertion, missing is `E-0204` at the next line |
| R12-17 | `01` | `E-0204` did not exist | **fixed**: allocated in `04 § 6` |
| R12-18 | `01` | Doc comments were used in `10 § 4` before any lexical rule defined them | **fixed**: `///` and `//!` are in `§ 15`, and `10 § 4` points back at them |
| R12-19 | `01` | Ranges and or-patterns appear in `§ 16` but not in the operator table | **kept**: `§ 9` is a sketch by construction and `§ 16` is normative for patterns; duplicating the table in two places is how they disagree later |
| R12-20 | `01` | Nothing said which token sequences are *reserved for future use*, so every later syntax addition is a potential break | **moved**: `async`/`await`/`yield` are reserved now; a general reservation policy is part of the edition rules in `10 § 7` and will be extended when M8 lands |

## Pass 13 — types, patterns, and the things everyone assumes

The type system was the largest unwritten surface: ownership and numerics were specified, and
everything between them was "obvious".

| # | Where | Comment | Disposition |
|---|---|---|---|
| R13-01 | `01` | Exhaustiveness was demanded ("match is exhaustive") with no algorithm and no code | **fixed**: `§ 16` names the usefulness algorithm, and `E-0207` is allocated |
| R13-02 | `01` | `E-0207` collided with `deadlock` (`E-0708`) in the first draft of `§ 16` | **fixed**: exhaustiveness is a type error in the `02xx` band, not an obligation class; the collision was caught while writing `04 § 6` |
| R13-03 | `01` | Refutable `let` had no rule | **fixed**: `E-0205`, with the fix named (`if let`/`match`) |
| R13-04 | `01` | Guards and exhaustiveness: does `if x > 0` count as covering `Some`? | **fixed**: it does not, and the reason (no reasoning about `>`) is stated |
| R13-05 | `01` | `#[non_exhaustive]` was used in `04 § 3` and defined nowhere | **fixed**: definition plus the compatibility consequence |
| R13-06 | `01` | Unreachable arms: error or warning? A wrong choice here makes refactors expensive | **fixed**: `W-0803`, with the argument that a blocking warning is a disabled warning |
| R13-07 | `01` | Chained comparison (`a < b < c`) is legal in C and a typo in every language that allows it | **fixed**: non-associative, `E-0206` |
| R13-08 | `01` | The full list of *absences* was never written, so "does Karat have goto?" had no answer | **fixed**: `§ 17`, one paragraph, with the pointer to `03 § 6` for the C++ accounting |
| R13-09 | `01` | Inference rules were assumed to be Rust's | **fixed**: `§ 18` states the actual rule (inference never crosses a function boundary except for the return type) |
| R13-10 | `01` | Coercions were never enumerated; "no implicit conversion" in `§ 11` covers numerics only | **fixed**: `§ 18` gives the closed list of three |
| R13-11 | `01` | Variance was never stated, although `&mut T` invariance is what makes `Cell` sound | **fixed**: `§ 18` |
| R13-12 | `01` | The orphan rule was cited in `§ 3` without saying which half (trait or type) must be local | **fixed** |
| R13-13 | `01` | Drop order was unstated, and a kernel that frees in the wrong order is a use-after-free that the type system promised not to allow | **fixed**: `§ 18` — declaration order for fields, reverse for locals |
| R13-14 | `01` | GATs were never mentioned; a reader would assume associated types are full-strength | **fixed**: no GATs in v1, stated |
| R13-15 | `01` | Trait-object layout was undocumented, and an undocumented vtable is an ABI waiting to be depended on | **fixed as *pending***: `§ 18` says it is deliberately unspecified until M1, with the reason |
| R13-16 | `01` | Generic lowering (monomorphise vs shared) was implied by `#[monomorphize]` and never decided | **fixed as *pending***: declared M1, with the note that a decision now would be a guess |
| R13-17 | `01` | Auto-trait inference for closures and structs was unspecified | **fixed as *pending***: intent stated, rule table M1 |
| R13-18 | `01` | `const` generics evaluation order was unspecified | **fixed as *pending***: M1 |
| R13-19 | `01` | `§ 18` introduces a "pinned / pending" distinction that the rest of the document does not use, so a reader cannot tell which sections are load-bearing | **kept**: sections are normative unless they say "pending", and `§ 18` is the only place that word is legal — cheaper than labelling 500 lines |
| R13-20 | `01` | The type system still has no *rules*, only a table of which rules exist | **moved**: a real inference/coherence specification is M1 work, and writing it before the typechecker exists would produce a document no implementation has ever obeyed |

## Pass 14 — what crosses the boundary

`03` described nine targets and never said what a symbol is, what a panic does, or which
layout a foreign caller can rely on. For a language whose headline claim is "no undefined
behaviour", that was the largest hole in the set.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R14-01 | `03` | No ABI-stability table: which types may cross a library boundary | **fixed**: `§ 7.1`, with the rule that everything else must be built together |
| R14-02 | `03` | Niche layouts (`Option<&T>` is one word) were used as an optimisation in `§ 11` and never bounded | **fixed**: representation fact, not an ABI promise, and `E-0603` refuses one at a boundary |
| R14-03 | `03` | Calling conventions were unlisted; `extern "C"` was the only one named anywhere | **fixed**: `§ 7.2`, with `"C-unwind"`, `"sysv64"`, `"win64"`, `"aapcs64"`, `"fastcall"`, `"vectorcall"`, `"karat"` |
| R14-04 | `03` | A calling convention the target does not have was a linker error by default | **fixed**: `E-0102` at the item |
| R14-05 | `03` | Name mangling was never specified, so two crates could disagree about a symbol and only a linker would notice | **fixed**: `§ 7.3`, `_ZN<crate>$<item>$<hash>`, stable within an edition |
| R14-06 | `03` | `--demangle` was referenced by `10 § 6` before it existed as a flag | **fixed**: `04 § 1` lists it on `build`, and `10 § 6` points there |
| R14-07 | `03` | Panic policy per profile was unstated: unwind, abort, or "depends" | **fixed**: `§ 7.4` table, host vs freestanding |
| R14-08 | `03` | Unwinding across `extern "C"` is the C++ `noexcept` trap in reverse, and the document was silent | **fixed**: `E-0305` unless `"C-unwind"` and the caller proved it catches |
| R14-09 | `03` | `E-0305` was first written as `E-0709`, which is `race` — caught by cross-checking `04 § 6` while writing the row above | **fixed**: re-allocated in the `03xx` band, where an FFI-form error belongs |
| R14-10 | `03` | `karat bind` existed in `10 § 8` with no explanation of what it emits | **fixed**: `§ 7.5` — a `.cori` interface plus `#[repr(C)]` mirrors, gaps declared rather than guessed |
| R14-11 | `03` | A C++ class the bridge cannot lay out had no code path | **fixed**: `E-0604` reserved (M5) |
| R14-12 | `03` | The C++ shim's trust story was one clause ("an axiom") | **fixed**: `§ 7.5` states that every shim function is an axiom with a hash, and why |
| R14-13 | `03` | Dynamic linking and plugins were in the parity matrix with no mechanism | **fixed**: `§ 7.6` — vtable checked against the `.cori` interface hash, `E-0605` on mismatch |
| R14-14 | `03` | Symbol visibility: `pub` was silently assumed to mean "exported" | **fixed**: `§ 7.8`, with the three cases that do export |
| R14-15 | `03` | Position independence was never mentioned, so a static library could not later become a shared one | **fixed**: PIC by default, opt-out for kernels recorded in the receipt |
| R14-16 | `03` | TLS model per target was unstated; `#[thread_local]` on a target without a base register would dereference null | **fixed**: model chosen per target, refused at compile time with `E-0102` |
| R14-17 | `03` | Stack sizes and overflow were unmentioned, although a kernel stack overflow is memory corruption, not a panic | **fixed**: `§ 7.8` — platform defaults, `#[thread(stack = …)]`, and a link-time check that the declared region fits the call graph |
| R14-18 | `03` | The stack obligation was allocated to `E-0710` (`invariant`) at M2, which is the wrong class | **fixed**: `stack` at M1 is named in `§ 7.8`; the class list in `02 § 2` gains it at M1, and this row records that it is a *new* class, not a rename |
| R14-19 | `03` | M8's three rows had no constraints, so coroutines could have introduced a required runtime | **fixed**: `§ 7.9` — no forced runtime, no ABI change |
| R14-20 | `03` | The ABI story is now long enough that a reader may think it is implemented | **kept**: `§ 7` never claims an implementation, and `04 § 8`'s table is the single place that says what exists |

## Pass 15 — the library was a word

`core`, `net`, `ui` existed as `vendor/` names and as `use` lines in examples. There was no
inventory, no trust level per crate, and no statement of what a freestanding crate may use.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R15-01 | repo | No document described the standard library at all | **fixed**: `docs/09-stdlib.md` |
| R15-02 | `09` | Five crates with different requirements needed a graph, not a list | **fixed**: `§ 1` table plus the DAG and the one-root rule |
| R15-03 | `09` | A `#![no_std]` kernel depending on `net` had no code path | **fixed**: `E-0602`, reserved (M1) |
| R15-04 | `09` | `vendor/` was described in `04 § 7` as a hand-written slice but nowhere as "not the library" | **fixed**: `§ 1`, in the same paragraph as the graph |
| R15-05 | `09` | `core`'s contents were whatever the examples happened to import | **fixed**: `§ 2` module table, with the contract stance per module |
| R15-06 | `09` | Atomics: does a target without `AtomicU64` get an emulated one? | **fixed**: no. A missing atomic is a missing item, not a lock |
| R15-07 | `09` | `core::sync` had a `Mutex`-shaped hole: a blocking mutex in `core` is unusable in an interrupt | **fixed**: `SpinLock` only, with the `#[irq_safe]` requirement stated |
| R15-08 | `09` | `core::time` would have implied a clock the platform does not promise | **fixed**: clock injected, never assumed |
| R15-09 | `09` | Allocation failure policy was only in `01 § 11`; the library's spelling was undefined | **fixed**: `try_` variants default, `handle_alloc_error` opt-in |
| R15-10 | `09` | `String` vs `Str` — two owned string types is a decision, and it was made implicitly by the examples | **fixed**: one owned, one borrowed, stated |
| R15-11 | `09` | A hash map was assumed to exist; there is none, and the reason is a security decision | **fixed**: `§ 3`, HashDoS named |
| R15-12 | `09` | `net` promised "sockets" with no error taxonomy, so `WouldBlock` and "failed" were the same value | **fixed**: `§ 4` |
| R15-13 | `09` | DNS resolution was implied by `net` and never decided | **fixed**: `§ 4` — not in v1, with the trust question that blocks it |
| R15-14 | `09` | The GUI story (`03 § 4`) had no library surface: `App`, `Canvas` appeared from nowhere | **fixed**: `§ 5` |
| R15-15 | `09` | UTF-16 at the Win32 boundary was a per-call convention nobody wrote down | **fixed**: one conversion function, the only place UTF-16 may appear |
| R15-16 | `09` | GPU types were in `03 § 5` and in no library document | **fixed**: `§ 6` |
| R15-17 | `09` | Versioning: does the stdlib have its own semver? | **fixed**: `§ 7` — versions with the compiler, source-compatible within an edition, no ABI promise |
| R15-18 | `09` | "No `std`" is a claim a reader can check: the manifest names `net`/`ui` explicitly instead of a prelude | **fixed**: `§ 7`, last bullet |
| R15-19 | `09` | The absent-by-design list (float parser, serde, regex, TLS, HTTP, logging) was worth writing, because each absence is a question someone will ask | **fixed**: `§ 8`, with the line that separates library from crate |
| R15-20 | `09` | The library is specified but has no implementation, and a reader could mistake `§ 2`'s table for a shipped API | **kept**: `§ 1` says `vendor/` is a slice and `docs/05` never shows it building; `00 § Honesty note` is the other guard |

## Pass 16 — diagnostics as an interface

`04 § 6` described the terminal rendering. Nothing described the machine form, the ordering,
the retirement rules, or `#[allow]` — and the tool's `--json` had no diagnostics at all.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R16-01 | `04` | `check --json` reported counts and no diagnostics, so the primary consumer (CI, agents) had to parse prose | **fixed in code**: `diagnostics` array with `code`, `severity`, `message`, `file`, `line`, optional `col`/`help` |
| R16-02 | `08` | Field-by-field anatomy did not exist | **fixed**: `§ 1` table, with the rule that absent fields are omitted, never null |
| R16-03 | `08` | Ordering was undefined, so two runs could differ and a diff-based gate would flake | **fixed**: file, line, col, code — implemented as a sort, and `tests/run.ps1` compares sets so a reorder cannot hide a change |
| R16-04 | `08` | Severity/exit-code coupling was only in `04 § 1` | **fixed**: `§ 3`, with the four-way mapping and the `--deny-warnings` case |
| R16-05 | `08` | Code allocation was by topic in practice and by accident | **fixed**: `§ 4` bands by compiler phase, and the rule that a number's band tells you which pass found it |
| R16-06 | `08` | Code retirement was undefined; reusing a number would break every `#[allow]` in existence | **fixed**: one edition of grace, registry entry says which edition retired it |
| R16-07 | `08` | `#[allow]` did not exist as a rule anywhere, although `W-0501` is emitted today | **fixed**: `§ 5`, including `reason:` for error codes and `W-0602` for unused allowances |
| R16-08 | `08` | "An allow for an error needs a reason" implies that reason belongs in the receipt; that connection was missing | **fixed**: `§ 5`, stated |
| R16-09 | `08` | Message style was taste, and taste drifts | **fixed**: four rules, each naming the failure it prevents, plus the "one diagnostic per cause" rule the manifest parser already learned |
| R16-10 | `08` | Cascade suppression was described as a fix in `manifest.rs` but never as policy | **fixed**: `§ 6`, rule 4 |
| R16-11 | `08` | Localisation would double every message with no fixture checking the translation | **fixed**: `§ 6` — out of scope, with the reason and the rendering-layer condition for later |
| R16-12 | `08` | The `--json` stability promise was in `04 § 9` for keys but not for diagnostics | **fixed**: `§ 2`, rules 1–3 (no prose parsing, no new keys undocumented, absent not null) |
| R16-13 | code | `place` strings like `E:/…/main.krt:5` were split by the last two colons, which turns a Windows absolute path into a file name with a line glued on | **fixed**: only trailing numeric segments are stripped; found by the new gate on its first run with absolute paths |
| R16-14 | code | Crate `name` was interpolated into JSON unescaped, so a directory path produced unparsable JSON | **fixed**: `json_escape` on every interpolated string; the same gate caught it |
| R16-15 | tests | The fixtures were only checked in the terminal rendering | **fixed**: `tests/run.ps1` now compares both renderings against one expectation — two renderings, one truth |
| R16-16 | tests | A JSON parse failure used to abort the gate with a stack trace instead of a diagnosis | **fixed**: `UNPARSABLE-JSON` is reported as a fixture disagreement |
| R16-17 | `04` | The code table listed 12 errors; the documents now reference 30+ | **fixed**: full registry, 35 error codes and 6 warnings, each marked implemented or reserved with a milestone |
| R16-18 | `04` | Two of the new codes collided with obligation codes (`E-0708`, `E-0709`) | **fixed**: `E-0207` and `E-0305`; noted in R13-02 and R14-09 because the collision happened twice |
| R16-19 | `08` | Machine-applicable fixes (`fix: {range, text}`) are the obvious next key and were not reserved | **kept**: `§ 7` says `help` is prose in v1 and that a `fix` key must be added to `§ 2` first — reserving a shape nobody has designed is how bad schemas get frozen |
| R16-20 | code | `col` is emitted only when the diagnostic knows it; most do not | **kept, documented**: `§ 1` makes `col` optional and says absence means "this line", rather than inventing a column of 1 that a caret would then contradict |

## Pass 17 — the process around the compiler

A language ships a workflow, not just a binary. `fmt`, `test`, `doc`, `lsp`, `audit` were
absent from every document except `04 § 1`'s command list.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R17-01 | repo | No document described how anyone would work on Karat code day to day | **fixed**: `docs/10-development.md` |
| R17-02 | `10` | The command loop a person runs was never written as a loop | **fixed**: `§ 1` |
| R17-03 | `10` | Testing: three kinds of test, and the difference between unit and integration is `pub`, not location | **fixed**: `§ 2` |
| R17-04 | `10` | A test with no assertion is the classic way to grow a suite that cannot fail | **fixed**: `W-0801` + the rule that a `#[test]` body must assert or return `Result` |
| R17-05 | `10` | Kernel tests need an emulator, which `02 § 4` has, and no document connected them | **fixed**: `§ 2` third row |
| R17-06 | `10` | Test isolation: parallel by default with hidden shared state is a flake generator | **fixed**: `#[serial]` required for global state, with the reason |
| R17-07 | `10` | Formatting: was there a style at all? | **fixed**: `§ 3` — 100 columns, four spaces, no alignment, `--check` for CI |
| R17-08 | `10` | A configurable formatter is a per-project dialect; that argument was never made | **fixed**: `§ 3`, last paragraph |
| R17-09 | `10` | Doc comments were referenced everywhere and specified nowhere | **fixed**: `§ 4` + `01 § 15` |
| R17-10 | `10` | Broken intra-doc links had no code | **fixed**: `E-0901`, reserved (M9) |
| R17-11 | `10` | Doctests are attractive and expensive; the decision had to be written, not implied | **fixed**: `§ 4` — not in v1, with the cost named |
| R17-12 | `10` | The language server was implied by "agents will use this" and never designed | **fixed**: `§ 5` — same analysis as the CLI, LSP diagnostics are the `08 § 2` objects |
| R17-13 | `10` | Editor/compiler disagreement is the classic failure and was not named | **fixed**: `§ 5`, second paragraph |
| R17-14 | `10` | Incremental analysis had no key; `04 § 9` mentions fingerprints only for builds | **fixed**: `§ 5` binds LSP reuse to the same fingerprints, with a target latency marked as a target |
| R17-15 | `10` | Debug info, symbols, and backtraces per target were unmentioned, so `gdb` on a Karat binary was unexplored | **fixed**: `§ 6` |
| R17-16 | `10` | Profiling hooks: a language whose selling point is performance needs a way to see it | **fixed**: `§ 6` — opt-in `__karat_enter/__karat_exit` |
| R17-17 | `10` | `karat audit` was implied by the receipt but never named as a command | **fixed**: `§ 6` + `04 § 1`, reserved (M2) |
| R17-18 | `10` | Editions existed in `04 § 2` with no statement of what an edition may contain | **fixed**: `§ 7` — grammar, meaning, error set; additive; opt-in per crate |
| R17-19 | `10` | Bootstrapping: is the compiler ever written in Karat? A trust story needs an answer | **fixed**: `§ 7`, three stages, with the previous-compiler receipt chain |
| R17-20 | `10` | The reserved/refused command table duplicated `04 § 1` and could drift | **fixed by construction**: `04 § 1` is the syntax, `10 § 8` is the status, and each row names the other document in prose |

## Pass 18 — the build configuration is a language

`04 § 2` had a key table, but a systems language's manifest decides features, editions,
compatibility and reproducibility. Half of those were absent.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R18-01 | `04` | `cfg(feature = …)` was used in `01 § 13` with no `[features]` table to name a feature | **fixed**: `[features]` added to the key table |
| R18-02 | `04` | Optional dependencies and default-feature suppression were undefined, so features could not gate a dependency | **fixed**: `optional = true`, `default-features = false` |
| R18-03 | `04` | "Features are additive" is the rule that makes feature unification sound, and it was unstated | **fixed**: signature changes under a feature are a compile error at M1 |
| R18-04 | `04` | A `cfg(feature)` naming an undeclared feature silently disables code — the worst bug in a multi-target crate | **fixed**: `E-0304` covers undeclared features as well as unknown predicates |
| R18-05 | `04` | `edition` was a key with no promise attached | **fixed**: an edition pins grammar *and meaning*, and a bump is a manifest edit a formatter cannot make |
| R18-06 | `04` | `cdylib` was needed by `03 § 7.6` and missing from `crate-type` | **fixed**: added, marked M8 |
| R18-07 | `04` | `[patch]` is the escape hatch every registry user eventually needs, and its absence was silent | **fixed as a decision**: not in v1, stated as absent with the workspace paragraph |
| R18-08 | `04` | Command list missed `run`, `test`, `fmt`, `doc`, `lsp`, `audit`, `bind` — all referenced elsewhere | **fixed**: the list is now complete and every reserved verb exits 3 |
| R18-09 | `04` | `build --debuginfo` was described in `10 § 6` before it existed as a flag | **fixed**: `04 § 1` |
| R18-10 | `04` | The lockfile described hashes but not *what* is hashed for a path dependency | **kept**: `04 § 3` already says "content hash of the resolved tree", and the tree-hash definition is an M1 detail that would be a guess today |
| R18-11 | `04` | Semver rules for a pre-1.0 language were unstated | **fixed**: versions are exact outside the lock; `0.x` may break and the changelog must say how |
| R18-12 | `04` | Yanking a version was unmentioned, so a broken release could not be withdrawn | **moved**: yanking needs a registry, and v1 has none (git + hashes + vendoring); recorded as a registry-time decision |
| R18-13 | `04` | Reproducibility was asserted with a flag (`--check-repro`) and no statement of what must be identical | **kept, documented**: `00 § D7` names byte-identical artifacts and a recorded hash; the rest is M3 |
| R18-14 | `04` | `target/cache/<sha256 of inputs>` implied the inputs are hashed but never said which | **moved**: the cache key is M3's, and pinning it now would freeze a decision the backend will inform |
| R18-15 | `04` | `-j` default changed under this review and the text still described the old clamp-and-report behaviour | **fixed**: the paragraph now describes what the code does (host default, clamp with a note, `"jobs"` in JSON) |
| R18-16 | `04` | The artifact layout did not show where a `cdylib` or a plugin lands | **moved**: recorded with `cdylib` at M8; a layout row for it now would be a guess about loader naming rules per target |
| R18-17 | `04` | Nothing said whether the manifest may be split per target beyond `[target.<triple>]` | **kept**: the single-file rule is deliberate and `04 § 2` ends with "anything else is derived or absent" |
| R18-18 | `04` | `vendor` was listed as a command and as a directory with no statement of which is normative | **kept**: `09 § 1` now says the directory is a hand-written slice, and `04 § 7` points at it |
| R18-19 | `04` | Exit code `2` was documented for warnings; a reserved command uses `3`; both appear in the same table as `1` with no ordering rule | **fixed**: `08 § 3` gives the precedence, and `04 § 1` links to it |
| R18-20 | `04` | The manifest parser's two structural rules (`ignored_table`, line numbers on every manifest diagnostic) lived only in a code comment | **fixed**: `04 § 5`'s stray-key row and `08 § 1`'s line requirement now state them as contract |

## Pass 19 — operations: supply chain, performance, releases

A toolchain is also a supply chain and a set of promises about speed. Neither was written
down, and both are things a user decides on before they trust a compiler.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R19-01 | repo | No threat model for the compiler itself: what an attacker who controls a dependency can do | **fixed**: `10 § 7` states the zero-dependency rule as a supply-chain decision, not a style preference |
| R19-02 | repo | Signing of receipts was mentioned in `00 § Objections` and nowhere with a mechanism | **moved**: signing is M3's; the objection row already promises it, and inventing a scheme now would be an unverifiable claim |
| R19-03 | repo | No performance targets anywhere except the 60 s budget | **fixed**: `10 § 5` gives the one latency target that exists (50 ms per edit, 10k lines), labelled as a target |
| R19-04 | `02` | Solver determinism: does the same goal always get the same verdict? | **moved**: it follows from proof-object reproducibility, which is M4; `02 § 4` already requires receipts to be reproducible |
| R19-05 | `02` | False-positive policy: what happens when a true program fails to prove | **fixed**: `02 § 2`'s `open`/timeout rules plus `admit` as the escape; the policy sentence is "a false positive is a compiler bug in the obligation, not in the user's code" |
| R19-06 | repo | Observability: how does a user know *why* a build is slow | **moved**: `karat build --timings` is an M3 flag; naming it now would add a reserved flag with no design |
| R19-07 | repo | No release process, no versioning of the toolchain as a whole | **fixed**: `CHANGELOG.md` records the repository state per delivery, and `10 § 7` fixes the bootstrap ordering |
| R19-08 | repo | `CHANGELOG.md` did not exist, so "what changed" was the review log — which is about documents, not behaviour | **fixed**: created, with the tool changes and the doc changes separated |
| R19-09 | repo | `CONTRIBUTING.md` did not exist, so a human contributor had `AGENTS.md` (written for agents) and nothing else | **fixed**: created, shorter, gate-first, with the rejection list |
| R19-10 | repo | `.gitignore` did not exist; `target/` and `examples/*/target/` were cleaned by hand during this review | **fixed**: created, with the "everything here is regenerable" comment pointing at `04 § 9` |
| R19-11 | repo | Licensing is a real question for a language and was absent | **fixed** (v0.11, by the owner): MIT + NO CLAUDE, `MITNC-1.0`, `LICENSE`, README `## License`, CONTRIBUTING "License of a contribution". A reviewer could not choose it; the owner did |
| R19-12 | repo | Support matrix: which host compilers can build `tools/karat`? | **fixed**: `10 § 7` — std-only Rust, no dependencies, so any stable Rust that builds 2021-edition code |
| R19-13 | repo | Minimum supported Rust version was unstated | **moved**: it becomes meaningful when CI exists; the pin belongs in `rust-toolchain.toml`, which this repository does not have yet |
| R19-14 | repo | No statement of what happens to a user's data: telemetry, crash reports | **fixed**: none exists, and `CHANGELOG`/`CONTRIBUTING` never mention telemetry because nothing phones home — worth stating in `10 § 8`'s refused list? |
| R19-15 | `10` | The tool has no network access in any command; that is a security property and was implicit | **fixed**: stated in `10 § 7` as part of the supply-chain paragraph (vendoring, air-gapped builds) |
| R19-16 | `02` | Corpus caching (`10⁶` inputs) is a file on disk with a hash; a corrupted cache would silently weaken a gate | **moved**: cache validation is M5's, and the design (hash the corpus, not the run) is already in `02 § 4` |
| R19-17 | repo | Benchmarks: no performance regression gate exists, and none is proposed | **moved**: named in `21` below as an accepted gap, because a benchmark on 7 crates of 40 functions measures process startup (see `05`) |
| R19-18 | `00` | The risk table's "docs run ahead of the tool" row had no mitigation beyond the review cadence | **fixed**: `AGENTS.md` DoD item 3 (every command/flag/path must exist or be reserved) is the mitigation, and `10 § 8` is the table it checks against |
| R19-19 | repo | No incident story: what if a wrong proof ships | **fixed**: `02 § 6` names the decay paths and the receipt records them; the "withdraw a version" half is M5 (R18-12) |
| R19-20 | repo | The project has no stated non-goal for *hosting* (running someone else's CI, a registry server) | **fixed**: `00 § Out of scope` refuses a central registry; a hosted service is refused by the same sentence |

## Pass 20 — the repository as an artifact

The last place completeness fails is the tree itself: what a clone contains, what it says at
the top level, and whether the documents can be found without a map.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R20-01 | `AGENTS.md` | The repository map did not list `docs/08`–`docs/10`, `tests/`, `CHANGELOG`, `CONTRIBUTING`, `.gitignore` | **fixed**: map extended; it is the only place a new agent looks first |
| R20-02 | `AGENTS.md` | The map's `07` line still said ten passes / 200 comments | **fixed**: twenty-one passes, 420 comments |
| R20-03 | `README.md` | "The shape of the thing" listed four bullets and no library, diagnostics or tooling | **fixed**: three bullets added, each pointing at the new document |
| R20-04 | `README.md` | Reading order stopped at `07` and put the 200-comment log last without the new interface docs | **fixed**: order now places `08`/`09` before `05`, and says 400 comments |
| R20-05 | `README.md` | A reader could not tell that `CHANGELOG.md` and `CONTRIBUTING.md` exist | **kept**: README's job is the position and the quickstart; the tree is the index, and `AGENTS.md` maps it |
| R20-06 | repo | No top-level statement of what is *not* in the repository (no CI config, no licence, no registry) | **fixed**: `21` lists them; `AGENTS.md`'s "when you are stuck" points at the same list |
| R20-07 | `tests/README.md` | It described the terminal-only gate, which is now wrong | **fixed**: the dual-rendering rule and the `UNPARSABLE-JSON` behaviour are documented there |
| R20-08 | `tests/README.md` | No statement of why each fixture exists as a *crate* rather than a unit test | **kept**: the reason is in `tests/README.md`'s first paragraph (the tool is a process, so its contract is a process contract) |
| R20-09 | `docs/05` | The evidence transcript predated JSON diagnostics, `-j`, and the second gate | **fixed**: regenerated with the `-j` clamp, the dual-rendering gate output and the timing caveat |
| R20-10 | `docs/05` | Timings were labelled "the 4-thread box" as if the box were the product | **fixed**: the section is retitled and carries the budget note |
| R20-11 | `docs/06` | Glossary had no entry for edition, feature, machine form, niche, reserved command | **fixed**: five rows, each with "not to be confused with" |
| R20-12 | `docs/06` | Reading order did not include `08`–`10` | **fixed** |
| R20-13 | `docs/00` | Canonical numbers did not count the new documents, codes, or the dual-rendering fixtures | **fixed**: documents row, code row, fixture row |
| R20-14 | `docs/00` | `D1–D5 ship` prose did not account for the new D8 | **fixed**: `D1–D5 and D8` |
| R20-15 | `docs/00` | The objections table said "five of seven acceptance criteria", which was already wrong before this review | **fixed**: six of eight |
| R20-16 | `docs/00` | Milestones summed to 92 weeks with no M9, although `10 § 8` reserves five commands at M9 | **fixed**: M9 added, sum 100 weeks, "about two years" |
| R20-17 | `docs/04` | Line counts for `tools/karat` drifted twice during this review (`1,733` → `1,800` → `1,887`) | **fixed**: measured and set to 1,887; the canonical-numbers rule says the measurement wins |
| R20-18 | `docs/04` | `manifest.rs` was described as 364 lines after it grew to 394 | **fixed** |
| R20-19 | repo | `examples/*/target/` directories were recreated by every `trust` run and cleaned by hand | **fixed**: `.gitignore` covers them; `04 § 9` already says `target/` is disposable |
| R20-20 | repo | There is no `LICENSE`, so "can I use this" has no answer, which for a compiler is a harder blocker than any missing section | **fixed** (v0.11): `LICENSE` is MIT + NO CLAUDE. "Can I use this" is answered by one file — yes for everyone but the excluded party, and the README says why that is source-available rather than OSI open source |

## Pass 21 — what is still missing, said out loud

The last pass is the one that refuses to pretend. Everything below is a real gap that a
reader will hit, and none of it was fixed by writing a paragraph.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R21-01 | `01 § 9` | There is still no grammar, only a sketch. Every "is this legal?" question is answered by an example or by `scan.rs` | **kept**: M1; a grammar written before the parser exists is a grammar nobody compiled |
| R21-02 | `01 § 18` | Four type-system rules are *pending*, so the document cannot decide a program's fate for generics, auto traits, vtables or const generics | **kept**: M1, tabulated rather than hidden |
| R21-03 | repo | `LICENSE` is absent | **fixed** (v0.11): `MITNC-1.0`, copyright tpeng1977, `license-file = "LICENSE"` in `tools/karat/Cargo.toml` |
| R21-04 | repo | No CI configuration exists (`karat check` and `tests/run.ps1` are run by hand here) | **open**: a local gate is honest but not enforced; the gate text in `CONTRIBUTING` is what a CI file would call |
| R21-05 | repo | No `rust-toolchain.toml`, so the compiler version used to build `tools/karat` is unrecorded | **open** |
| R21-06 | `09` | The library is a specification with no implementation; `vendor/` is a name-and-signature slice | **kept**: stated in `09 § 1` and `00 § Honesty note`; implementing `core` is behind every milestone |
| R21-07 | `01 § 14` | `klog!` is used by an example and defined by nothing | **kept**: coverage gap, M1 |
| R21-08 | `10 § 4` | No doctests, so documentation examples are unchecked claims | **kept**: decision documented in `§ 4` |
| R21-09 | `10 § 2` | No test runner exists; the three kinds are specified and unimplemented | **kept**: M9 |
| R21-10 | `08 § 7` | No machine-applicable fixes, so an agent must still edit by hand from `help` prose | **kept**: schema first, then the engine |
| R21-11 | `02` | CL has a restriction table and no semantics; `by proof` is described by example | **kept**: research deliverable, stated in `02 § 3` and here |
| R21-12 | `03 § 1` | The platform models named by every receipt do not exist as files | **kept**: M2 |
| R21-13 | `03 § 4` | GUI bindings are described and ungenerated; `karat bind` is M5 | **kept** |
| R21-14 | `03 § 5` | No GPU emitter exists; SPIR-V/PTX are named backends with no code | **kept**: M6 |
| R21-15 | `04` | No registry, so semver ranges are exact versions only and yanking is undefined | **kept**: v1 is git + hashes + vendoring |
| R21-16 | `04` | Incremental caching keys are undefined | **kept**: M3 |
| R21-17 | `07` | 420 comments is not a proof of completeness, only of effort: passes 12–21 found *classes* of missing sections, which means the set of documents is not yet stable | **kept**: this is the honest reading, and the reason `AGENTS.md` still says a pass per milestone |
| R21-18 | repo | There are no benchmarks, so "performance parity with C++" (`00 § Out of scope`) has no measurement even as a baseline | **kept**: a benchmark of 7 crates measures process start (see `05`), so it would be theatre until M3 emits code |
| R21-19 | `10 § 5` | The 50 ms editor target is a number with no evidence behind it | **kept, labelled**: `§ 5` says "target, not measurement"; if M9 misses it, the number changes and this row is why |
| R21-20 | whole set | The documents now describe a much larger language than v0.1 implements — eleven documents, one parser — and the ratio is worse than it was at Pass 10 | **kept**: `00 § Objections` answers the ratio argument, and `04 § 8` is the only table allowed to claim implementation. The alternative — withholding design until it is built — was tried by nobody and would have hidden the three `(M8)` rows that this review had to drag into the open |

---

## Pass 22 — the executable core (after the 420)

Not one of the twenty-one: this pass happened when `karat run` landed, and it judged the
delivery by the standard the earlier passes set — does the document claim only what the tool
does, and does every claim have a command that measures it. Ten comments.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R22-01 | `04 § 1` | `karat run` was listed as "M3: build and execute" while the tool now evaluates; the command table would have been a lie by omission | **fixed**: the table splits "parse and evaluate" (today) from "build and execute" (M3), and `10 § 8` changes the row from reserved to implemented |
| R22-02 | `00 § Canonical numbers` | `tools/karat` was counted at 1,887 lines / 4 files; the runtime added 3,102 lines in 5 files | **fixed**: 4,989 / 9, with the front-end and runtime split named so the next change has a number to disagree with |
| R22-03 | `README.md` | "v0.1 is a front end, not a compiler" was true when written and false after `run` | **fixed**: the status paragraph now states both halves and keeps `E-0001` in the same breath |
| R22-04 | `11 § 3` | The first draft said mixed `int`/`float` arithmetic is a runtime error. It is not: the evaluator promotes to `f64` | **fixed**: the deviation is stated, and § 7 names it as the first thing a typed core would remove. A document that describes the interpreter as stricter than it is would be the exact failure this log exists to prevent |
| R22-05 | `11 § 2` | Closures were described as capturing by value; they capture the defining scope, so a captured `let mut` is shared | **fixed** |
| R22-06 | `11 § 3` | `for`/`while` bodies reuse one scope per loop, so a `let` inside a loop overwrites a cell instead of shadowing. This is a semantic difference from `01`, not an optimisation detail | **kept, documented**: it is the 1,174 → 720 ms change on the 5M loop, and hiding it would trade a measurable fact for an unmeasurable one |
| R22-07 | `11 § 6` | The performance table could have quoted the fastest run | **kept**: ranges over three runs (0.6–0.9 ms parse, ~720 ms loop), because a single number from one run is a coin flip |
| R22-08 | `ui` | A GUI example is unverifiable without a desktop, which is how graphical claims usually escape review | **fixed**: `--shot` renders the same display list to PNG headless, so the gate can see the pixels; `ui.rs` is the only file that names `HWND` or `GDI` |
| R22-09 | `05-evidence.md` | The captured transcript still shows only `check`/`prove`/`trust`; `run` has no entry | **open**: the evidence document is a transcript of the front end, and adding `run` output there is a separate change with its own numbers |
| R22-10 | `01 § 9` | There is now a real parser (889 lines) and still no grammar; the parser is the de-facto grammar | **kept**: unchanged from R21-01, and louder — the parser now decides what *runs*, so the missing grammar has teeth |

---

## Pass 23 — the backend, and the claim it invites

Not one of the twenty-one either: this pass happened when `karat build` produced its first
executable, and its job was to keep the delivery from saying more than the code does. The
delivery arrived with a request attached — "more efficient than C++, Rust, Rattle" — so half
of the pass is about a number that the documents are now obliged to state honestly.

| # | Where | Comment | Disposition |
|---|---|---|---|
| R23-01 | `04 § 1`, `10 § 8`, `README`, `11 § 7` | Four documents still said "`build` exits 3 with `E-0001`" after `build` began producing binaries. A stale refusal is worse than a stale feature: it teaches a reader to skip the tool | **fixed**: the command table, the reserved-vs-implemented table, the status paragraph and `11 § 7` all state the new behaviour and point at `12` |
| R23-02 | `cgen.rs`, `main.rs` help lines | The backend cited `docs/12 § 4` in every refusal, and `docs/12` did not exist — a diagnostic pointing at a file that is not there | **fixed**: `12-backend.md` written: command surface, lowered subset, semantics, refusals, measurements, limits |
| R23-03 | `00 § Canonical numbers` | Counted `tools/karat` at 5,027 lines / 9 files; the backend added 1,703 lines in one file, and `parse.rs` grew for type retention | **fixed**: 6,730 / 10, with the front-end and backend split named |
| R23-04 | the whole claim | "More efficient than C++/Rust/Rattle" cannot be true as stated: the same algorithm through the same optimiser is the same machine code | **refused as stated, answered as measured**: `12 § 5` shows parity on `fib(30)` (3–4 ms vs 2–3 ms), a ~30% tax on checked arithmetic against unchecked C and Rust, and ~6× *faster* than gcc's own checked mode (`-ftrapv`, 297–315 ms). The documents claim the tax and the toolchain cost, not a peak-speed win |
| R23-05 | the first measurement | The C, C++ and Rust 100M loops timed 0 ms because the optimiser folded the sum to a closed form while the Karat loop could not be folded — a comparison that would have been a lie in Karat's favour | **fixed in the method**: the foreign benchmarks keep the loop bound behind `volatile`/`read_volatile`, and `12 § 5` says so in the table's caption |
| R23-06 | `12 § 3` | The emitted C is handed to `cc -O2`, so the language's semantics ride on an optimiser nobody in this repository reviewed — the exact gap `02 § 4` was written to close for `llvm` | **open**: the `c` backend emits no certificate and `karat diff` does not exist. Stated in `02 § 4` as an unproved path and in `12 § 6` as the first thing to fix; not papered over |
| R23-07 | `main.rs` (`cmd_build`) | The `ui` refusal is a source-text scan (`text.contains("use ui")`), not a module table. It is a router, and a router that guesses wrong is a false refusal | **documented as a hack**: it produces the right message for both GUI examples and cannot miscompile anything, but the real fix is a resolved module list — deferred, and named here so the next change knows |
| R23-08 | `12 § 6` | Strings that outlive their frame leak, and `#[no_alloc]` is still a `check` claim with no backend consequence | **kept, documented**: the backend does not enforce a capability it cannot see through `const char*`; the limit is stated rather than a contract weakened |
| R23-09 | `12 § 6` | A hello-world is 260 KB because the C runtime is a string compiled into every translation unit | **kept, documented**: deduplicating it is a link-time concern the toolchain does not have; the number is in the table next to C's 138 KB |
| R23-10 | `tests/fixtures/` | The backend's refusals exit 3 with `E-0001`, and no fixture crate provokes one. Rule 8 says a code with no fixture is a code nobody has tried | **open**: `E-0001` is the "not implemented" band and already has a fixture shape, but the four new refusal paths (closures, indexing, `ui`, unguessable type) are only exercised by hand. A `tests/fixtures/build-refuses-closure` crate lands with the next backend change |

## Pass 24 — self-hosting, and the difference between stage 0 and a claim

Failure mode: **a gate that measures the wrong thing**. The temptation after `karat build`
worked was to write "Karat compiles Karat" and point at a crate that compiles. That crate is a
lexer, and the honest claim is narrower: *the Karat front end and the Rust front end agree on
what a token is, on every file in the repository*. This pass attacks every place where the
documents could round that up.

| # | File | Finding | Disposition |
|---|---|---|---|
| R24-01 | `12 § 7` | "Compiled by Karat" could be read as "the compiler is Karat". It is one stage, and the section says so in its last paragraph, with the next step named (`enum` lowering) | **fixed**: `12 § 7` opens with "the first compiler stage that is Karat source rather than Rust" and closes with "what this does not prove" |
| R24-02 | `12 § 7` | A differential test that only runs on one file is a demonstration, not a gate. The diff covers all 10 `.krt` files and exits 1 on any mismatch | **fixed**: `bootstrap/diff.ps1`, wired into `AGENTS.md` as the third gate |
| R24-03 | `11 § 4` | `len(str)` was characters in the evaluator and `strlen` in C: one meaning, two runtimes, and the diff found the day they disagreed | **fixed**: bytes in both, documented as a semantics decision rather than a bug fix |
| R24-04 | `01 § 5` | The lexer's first version invented a char literal the Rust front end does not have. A lexer is not allowed to be more permissive than the language | **fixed**: `'` is punctuation in both; recorded in `12 § 7` as a finding, so the next person does not re-add it |
| R24-05 | `12 § 2` | `read_file`, `byte_at`, `args` were added for the lexer but only described in code | **fixed**: `12 § 2` lists them with their failure modes (die on unreadable file, `0` out of range, `argv[1..]`) |
| R24-06 | `04 § 1` | `karat tokens` existed in `main.rs` and in no document | **fixed**: `04 § 1` lists it as the oracle `bootstrap/diff.ps1` diffs against |
| R24-07 | `00 § Canonical numbers` | The counts were stale by the whole round (6,730 → 7,217 lines; docs 2,657 → 3,375) and there was no row for Karat-written compiler code | **fixed**: both rows updated, plus a row that states 364 lines / 6,533 tokens / 0 mismatches with its measuring command |
| R24-08 | `AGENTS.md` | "Both gates must be green" was written when there were two gates. A third gate that nobody runs in the handoff is a gate that will rot | **fixed**: three gates, and the baseline paragraph names the lexer's build time and census |
| R24-09 | `12 § 3` | The checked-arithmetic claim survives a faster backend only if the backend is measured against something honest | **kept**: `12 § 5` still says `-O2` C is the ceiling and the tax is ~1.3×, not a win |
| R24-10 | `README.md` | A status line that lists what works invites reading it as what is done | **fixed**: "What v0.3 does not do" now says Karat does not compile itself yet, only its lexer |
| R24-11 | `bootstrap/lexer/src/main.krt` | The self-test asserted a hand count of 17 tokens where the text has 16, and it passed under the evaluator only because the count was never run | **fixed**: the expected count is recounted from the sample, and the self-test now also pins `'a'` (3 tokens) and a UTF-8 literal (7 tokens) |
| R24-12 | `12 § 7` | Timing could be reported as "47 ms vs 109 ms", which reads like the lexer is 2× faster than the Rust front end; most of both numbers is process start | **fixed**: the section says 1 ms of actual lexing and attributes the rest to process start |

---

## Pass 25 — scope: what the optimisation assumes, and what it silently deletes

Written after the backend stopped checking every `+`. The failure mode under attack is the one
an optimiser introduces: a claim that a number "cannot overflow" because the analysis said so,
when all the analysis really said was "I stopped looking".

| # | where | the problem | disposition |
|---|---|---|---|
| R25-01 | `cgen.rs` `fits_i64` | `TOP` is `[i64::MIN, i64::MAX]`, so `TOP.fits_i64()` was true: the analysis answered "proved" for everything it knew nothing about, and `9e18 + 9e18` wrapped instead of trapping | **fixed**: `fits_i64` excludes `TOP` explicitly; the overflow probe that caught it is § 8.6's fifth case |
| R25-02 | `12 § 5` | The old table measured a *checked* Karat against unchecked C and concluded "~1.3× tax". With the checks proved away the honest comparison is Karat against C, and the tax moved to compile time | **fixed**: the table is reshot (same 100M loop, five toolchains, one of them "Karat's old output written by hand"), and the paragraph says the remaining gap on this shape is `gcc` vs `rustc`, not Karat vs C |
| R25-03 | `12 § 5` recursion rows | `fib(42)` from Karat runs 12× faster than the same `fib` written by hand in C, both through `-O2` gcc: the difference is brace placement and inlining, not language | **removed**: recursion is out of the table, with a paragraph saying why. Reporting it would have been the one claim this repository cannot afford |
| R25-04 | `12 § 8.4` | `req`/`invariant` are now *assumptions* the optimiser may use, while `check` verifies neither; a false contract yields a wrong program, silently | **documented as the trust boundary**, in those words, in the section that spends it — and listed in `12 § 6` as a declared limit. Not hidden behind "contracts are checked" |
| R25-05 | `12 § 8.3` | Six rounds of `join`-only fixed point, plus widening to `TOP` on `break`, cost precision; a reader who adds an `invariant` gets a faster loop, one who omits it keeps the checks | **kept, and made visible**: the `arithmetic: … proved / … kept` line is the receipt, printed by both `build` and `--emit c`, and § 8.3 states the rule in one sentence |
| R25-06 | `docs/00 § Canonical numbers` | `tools/karat` grew 7,217 → 7,963 lines and `karat.exe` 762 → 805 KB in this change | **fixed**: both rows updated |
| R25-07 | `CHANGELOG` | "Integers stay checked" described the pre-§ 8 backend | **fixed**: v0.3 gains a "proof instead of a check" entry that states the tally on `cli-demo` and `bootstrap/lexer`, not an adjective |
| R25-08 | `cgen.rs` `sim_stmt` | The loop fixed point was a fiction: `sim_block` read intervals from the *emitter's* environment instead of the one it was simulating, so every loop looked convergent after one round and `s = s * 2 + i` was "proved" to fit | **fixed**: `range_of` became `range_in(expr, env)` and the simulation passes its own environment. The tallies moved *down* (13/5 → 11/7 on `cli-demo`, 24/30 → 23/31 on `bootstrap/lexer`) — the earlier numbers included proofs that were not proofs |
| R25-09 | `cgen.rs` `enter_while` | A round limit is not a proof. `i = i + 1` under `i < 10` climbs by one per round, so widening at the limit sent the induction variable of *every* loop to `TOP` — sound and useless, and it cost `cli-demo` two more checks | **fixed**: one widening followed by re-narrowing from the loop test and the invariants. `i` converges, `s` stays `TOP`, and the deliberate doubling probe still traps |

What Pass 25 did not do: it did not prove the contracts. `req` and `invariant` are trusted, so
the optimisation is sound relative to them and unsound in absolute terms until `build` runs the
prover over the assumptions it uses. That is the next milestone, and it is written down here
rather than discovered by a user whose `invariant` was false.

---

## Pass 26 — audit the proofs, because plausibility is not a proof

Pass 25 asserted that the remaining numbers were proofs. Nobody had checked that, and the
analysis had already been wrong three times in one afternoon. This pass therefore stops reading
its own code and asks an *independent* opinion: compile the emitted C with `gcc -ftrapv`, which
aborts on any signed overflow the analysis claimed away, and diff the interpreter against the
binary on generated programs. That is `tests/proofs.ps1`, the fourth gate (`12 § 8.6`).

| # | where | the problem | disposition |
|---|---|---|---|
| R26-01 | `cgen.rs` `Stmt::Assign` | A plain `x = …` emitted C but never rebound the analysed interval, so every downstream bound was stale: `v = 9e18; v = v + v` was "proved" from `v`'s old bound and printed `-446744073709551616` instead of trapping | **fixed**: `note_assign` re-binds a single-`Path` `i64` place, sends any other tracked write to `TOP`, and sends the *whole* environment to `TOP` when it cannot identify the place; `sim_stmt` follows the same rule. Named case `shape-shadow` |
| R26-02 | `cgen.rs` `match_arms` | The interval of the last arm leaked into the environment after the `match`, so an arm that widened a name left a narrow bound behind it for code the arm never reached | **fixed**: every arm starts from the pre-`match` environment and the results are joined, then filtered back to the names that existed before; names declared inside an arm do not escape. Named case `shape-join` |
| R26-03 | `gcc` on `a / -1` | Not an analysis bug but a *runtime* one the gate found: `krt_div`/`krt_rem` checked only for a zero divisor, and `i64::MIN / -1` is the one quotient `i64` cannot hold. gcc lowers `a / -1` to a negation, so it wrapped silently — `-ftrapv` trapped where the shipped binary printed `-9223372036854775808` | **fixed**: both helpers fail on `b == -1 && a == INT64_MIN`. Named case `edge-min-div` |
| R26-04 | `cgen.rs` `assume` | It read the emitter's current environment instead of the candidate one it was refining, so a stale `n = [5,5]` could justify `y <= 4` in a state where `n` was wider — a genuine unsoundness of the same family as R25-08 | **fixed**: `range_in(·, env)`; and two `meet` calls became "intersect locally, keep the old value if the intersection is empty", because `Rg::meet` returns `TOP` on an empty intersection and that erased floors |
| R26-05 | `12 § 8.1` `/` and `%` | Division by a constant was ±1-widened "to be safe", which is neither sound-by-construction nor precise: it dropped proofs the arithmetic justifies | **tightened**: `c > 0` is monotone and `c < 0` anti-monotone, so the truncating endpoints *are* the image; `%` is bounded by `[-m, m]` with `m = min(|a|max, c-1)` because a remainder cannot exceed its dividend |
| R26-06 | `cgen.rs` `enter_while` | Twelve join rounds then one widening was still too coarse in both directions: it lost the counter's floor (sound but useless) and it did not re-tighten an accumulator whose bound the *body* implied | **fixed, three stages**: 12 joins → directional widening (only the side that moved goes to `i64::MIN`/`MAX`, so a counter keeps its floor) → **narrowing**, `e' = e ∩ F(e)` up to 8 descending iterations, sound because `F` is monotone. `x = (x*3) % 1000000007` goes from `krt_mul` to `*`; the § 5 hot loop is now 4 proved / 0 kept |
| R26-07 | `cgen.rs`, no rule at all | A counted loop with an accumulator (`s += i`) was left with a check on every add even when the trip count and the addend's bound make the sum provable | **added**: `steppers`/`trip_count`/`acc_bounds` — exactly one unconditional `c = c + k`, `k > 0`, `c` bounded at the head, `n = (hi-lo)/k + 1`; the addend must not read `c` and must not be written in the body; `n·e` in `i128` with `checked_mul`, and the rule refuses on overflow, on an empty intersection and on any unrecognised shape. Seven named cases: two must prove, five must refuse |
| R26-08 | `cgen.rs` `<<`, unary `-`, `krt_abs` | Not an analysis bug at all: `11 § 2` defines a shift as `wrapping_shl` (count masked to 63), and § 8 never touched shifts, so they were emitted raw — `1 << 70` is *undefined* in C, and it printed `0` from the binary against `64` from `karat run`. `-INT64_MIN` and `abs(INT64_MIN)` were undefined for the same reason and agreed only by accident. `-ftrapv` does not watch shifts, so no sanitizer would ever have reported this | **fixed**: `((int64_t)((uint64_t)a << (b & 63)))`, `(a >> (b & 63))`, `(int64_t)(0 - (uint64_t)x)`, and `krt_abs` likewise. Five named cases say so (`edge-shl-wrap`, `edge-shr-arith`, `edge-neg-min`, `edge-abs-min`, `edge-shift-loop`) — the only witnesses available, since neither runtime traps |
| R26-09 | `12 § 8.6` | The gate existed but was unrun, and the baseline paragraph still carried Pass 25's numbers | **fixed**: `AGENTS.md` names four gates and every number is re-shot — `cli-demo` 12 proved / 6 kept, lexer 23 / 31, 100M loop 268 ms vs 269 ms C, `karat.exe` 839 KB, `tools/karat` 8,430 lines, `tests/proofs.ps1 -Fuzz 60` 117 comparisons / 0 failures (and 163 / 0 at `-Fuzz 120 -Seed 424242`, which is the check that the gate is not memorising one seed) |

The taller lesson is the shape of the bug, not the five instances: three of them are "the
analysis looked at a state that no longer holds", one is "C's own semantics differ from ours at
an edge nobody tests", and one is "a rule soundly named a check it did not own". The gate that
finds such bugs cannot be the analysis, and for the fifth one it could not even be `-ftrapv`:
it had to be a second runtime disagreeing with the first.

What Pass 26 did not do: it did not prove soundness, and it does not claim to. It proves that on
the paths exercised — every line of two real crates, 60 generated programs, 35 named shapes,
117 comparisons — something other than the analysis agrees with the analysis. Paths no test
exercises remain the residue stated in `12 § 8.5`, and `req`/`invariant` remain trusted
assumptions as Pass 25 said.

---

## Pass 27 — the hardware: what is used, what is claimed, what is not there

The request was "make full use of CPU, GPU and NPU". The failure mode for that sentence is a
benchmark table that measures the machine's driver rather than the language, so this pass fixes
the rules first: every number must come from a crate in `examples/`, every engine must produce
the *same* number, and anything without a device to run on gets said out loud rather than
written up.

| # | where | the problem | disposition |
|---|---|---|---|
| R27-01 | `cgen.rs` `Expr::Int`, `opencl_program` | The device emitter wrote `2147483647LL`, and OpenCL C has no `long long`: `clBuildProgram` rejected the program, the rejection was a *fallback*, and the demo printed the right answer, on the CPU, under the GPU's name. The measurement was of `par_run` | **fixed**: the literal suffix is `L` in `dev` mode, and `KARAT_OCL_LOG=1` prints the device compiler's own log, because a silent fallback is the right behaviour and a wrong diagnosis |
| R27-02 | `cgen.rs` device preamble | `krt_missing_return("work")` was emitted into the device program and never defined there — a second build error on the same path, invisible for the same reason | **fixed**: the device TU defines it (`constant char*`, since OpenCL's default address space is `private`), and the two defects are named in `12 § 9` as one class |
| R27-03 | `cgen.rs` `opencl_program` | A kernel could not call another function of its own crate, which made every non-trivial device program unwritable | **fixed**: the device program is a translation unit — prototypes, then definitions for the chunk function and everything it reaches. The emitter is the reachability pass (`dev_calls`), so there is no second AST walk to drift. Recursion is refused by name, since OpenCL has none |
| R27-04 | `cgen.rs` `range_of` `&` | `a & m` was `TOP`, so the arithmetic *after* a mask kept a check even though a mask bounds the result by construction | **added**: `a & m` with a non-negative mask is in `[0, m]` (`12 § 8.1`). `examples/accel` went 6 proved / 5 kept → 10 / 1. Three named cases: arithmetic after a mask must agree, `& -1` must *not* be proved (`keep + keep` on `MAX` has to trap), and a 32-bit mask keeps the result inside 32 bits |
| R27-05 | `interp.rs`, `cgen.rs` `par_run`/`gpu_run` | Parallel engines whose decomposition comes from the machine make the interpreter and the binary compute different functions, and then "they agree" is untestable | **fixed**: `chunks` is the caller's, the split is `lo + (hi-lo)*i/chunks` in 128-bit arithmetic in all three places, and `tests/proofs.ps1` compares `karat run examples/accel` with the binary — the device line normalised, because the device is a property of the machine and the numbers above it are not |
| R27-06 | `03 § 5`, `12 § 9` | The GPU section described `#[kernel]`, `Device<T>`, SPIR-V and PTX — a plan — next to implementations, with nothing saying which was which, and the request included an NPU that this box does not have | **fixed**: `03 § 5` now separates "what exists today" (`gpu_run`, one OpenCL program, a CPU fallback) from the design, and says of the NPU only what is true: no vendor runtime is targeted, the ACCELERATOR tier is where one *would* appear, and there is none here to measure. `12 § 9` carries the numbers, the three engine columns, and the two claims that are *not* made (device values are unproved; twelve hyper-threads on six cores is not twelve times one) |

| R27-07 | `cgen.rs` `krt_par_run` | `if (t > 64) t = 64;` was the development quota written into the product: a fixed thread pool, unoverridable, which `AGENTS.md` rule 10 forbids. A failed `CreateThread` was worse than a cap — it left that slice out of the sum, so a machine under load printed a *wrong* number instead of a slower one | **fixed**: the thread array is sized from `cores()` and allocated; a refused thread runs its slice inline in the calling thread, so failure costs parallelism and never correctness. Both facts are in `12 § 6` |
| R27-08 | `cgen.rs`, `interp.rs` | Two arbitrary ceilings, `n > 1_000_000` refused in `par_run` and again in `Interp::accel`, made the same program legal in one engine and illegal in the other — the exact class of divergence the interpreter is supposed to be the oracle for | **removed**: what remains is an allocation-feasibility check (`16 * chunks` bytes) on the native side and nothing at all in the interpreter, which allocates nothing. The interpreter also now checks the chunk function's arity, so both ends accept the same programs |
| R27-09 | `cgen.rs` `method`, `macro_call`, `ty_text`, `accel_call` | A kernel that called `x.abs()` on something other than `i64`, or expanded any macro, fell through to the host emitter's code path inside a device translation unit: the device build failed, the failure was a fallback, and the "GPU" number came from the CPU (the R27-01 trap, one layer down) | **fixed**: in `dev` mode `method()` allows exactly `i64.abs` and refuses the rest by name, `macro_call()` refuses every macro, `ty_text()` refuses structs, and `accel_call()` checks that the chunk function takes two `i64` and returns one. Each refusal is an error with a line, not a silent CPU run; verified by a crate that prints from inside a kernel |
| R27-10 | `cgen.rs` `krt_par_run` | The thread split was `first = n * k / t`, which overflows for a chunk count near 2^60 — undefined behaviour in the C the backend emits, at a size the previous 64-thread cap had accidentally made unreachable | **fixed**: `base = n / t; rem = n % t;` with `k * base + min(k, rem)`, which partitions identically and cannot overflow because every product is at most `n` |
| R27-11 | `cgen.rs` `krt_gpu_run` | Every fallback path after the buffers were created returned without releasing them — a leak per call, invisible because the fallback is silent by design | **fixed**: `clReleaseMemObject` is resolved and called on all five fallbacks; the two failures that happen *before* a buffer exists still free the host arrays |
| R27-12 | `cgen.rs` `krt_gpu_run`, `opencl_program`, `tests/proofs.ps1` A2 | One launch of `n` work-items was assumed to be one launch the device accepts. Beyond `CL_DEVICE_MAX_WORK_ITEM_SIZES[0]` the enqueue fails, which would have been a silent fallback to the CPU for large chunk counts — a hardware limit masquerading as a slow GPU | **fixed**: the kernel takes the chunk count and walks `g, g + stride, …`, so one launch covers any chunk count and the full width is kept; if the driver refuses that grid the runtime retries once at `CL_DEVICE_MAX_WORK_ITEM_SIZES` and the stride finishes the rest. The A2 gate gained a 40,000-chunk shape (200,000 elements) that exceeds any device's grid width, so the stride is exercised rather than asserted; the audit is 129 comparisons over 6 shapes. The first version of this fix clamped the grid to the reported limit, which threw away 4096 work-items for 1024 and measured 2–3 ms → 3–4 ms — the measurement caught the cure being worse than the disease |

The taller point: the first measurement this pass produced was a GPU table on which the GPU was
doing nothing, and it looked plausible because the answer was correct and the device name was
right. A benchmark that cannot tell "the accelerator ran" from "the accelerator declined" is not
a measurement of the accelerator. That is now a diagnostic flag, a paragraph in `12 § 9`, and a
line in `AGENTS.md`, because the next person to add a device path will hit the same trap.

---

## Pass 28 — the other obligation: `a[i]`

The question that produced this pass: Rattle discharges bounds checks with a dependent type, and
Karat discharges overflow with an interval. Can the same single decision point carry a second
obligation? The answer is yes for the shape that matters — a counted loop over a fixed array —
and the pass is honest about the shape it cannot reach.

| # | where | the problem | disposition |
|---|---|---|---|
| R28-01 | `cgen.rs` `index`, `interp.rs` | The interpreter evaluated `a[i]` and the `c` backend answered `indexing is not implemented`. A program legal under `karat run` and refused by `karat build` is a divergence the four gates would have caught only if an example used it — none did | **fixed**: `a[i]` is lowered, and `examples/index` exists so the divergence cannot come back unnoticed. It prints the same three sums from both engines |
| R28-02 | `cgen.rs` `index` | "Where a bounds check is dropped" is the same question as "where an overflow check is dropped", so it gets the same answer: one function, `index()`, whose every branch either proves `0 <= i < len` or emits `krt_get_i64` | **fixed**: a proved access is `((const int64_t*)p)[i]`, a kept one is `krt_get_i64`, and the tally is printed per build as `index: N proved, M kept, K assumed` |
| R28-03 | `cgen.rs` `static_len`, `learn_len`, `forget_len` | A length fact keyed by source name would be captured by shadowing — the R27 class of bug, one level down | **fixed**: keyed by the *declared* C name, so two bindings of one source name are two entries; `let ys = xs` carries the length only from a different name, and any assignment drops it |
| R28-04 | `cgen.rs` `index` | The first draft proved nothing in the canonical case, because `for i in 0..len(xs)` gives `len(xs)` the interval `[0, MAX]` | **fixed**: `len` on an array whose length is static is a constant, so the trip count § 8.3 already computes closes the proof. `examples/index` went 0 proved / 2 kept → 5 / 1 |
| R28-05 | `cgen.rs` `krt_assume` | A kept check threw away the half of the bound that *was* proved, so gcc re-derived nothing and the optimiser never saw the fact | **added**: `krt_assume(c)` is `((c) ? (void)0 : (__builtin_unreachable(), (void)0))`, emitted on the proved half of a kept access. This is the "sell the proof to the optimiser" step, at a cost of one macro rather than a backend |
| R28-06 | `12 § 8.7`, `cgen.rs` `lvalue` | A writable array is an array whose length can move under a proof, and a store through `a[i]` needs `const void*` to become writable | **refused by name** with the reason, and the refusal is a row in `§ 4`: reads are lowered, stores are not, and widening that is a change with its own soundness argument — not a TODO |
| R28-07 | `12 § 8.7`, `§ 4` | "The length cannot change" was true by accident of the representation, and an accident is not a premise | **stated**: `p` is `const void*`, `n` is written once, `.push`/`.pop`/`.clear` are refused by name, and the section says plainly that this is not a borrow checker — a program that grows an array is accepted by `karat run` and refused by `karat build`, with a line (the "arrays are immutable" half of this was superseded by R29-03: elements are writable, the length is not) |
| R28-08 | `tests/proofs.ps1` D | Asserting on output cannot tell a plain load from a checked one, and that is the whole question of this section | **added**: section D asserts on the *emitted C* — a proved access contains no `krt_get_i64`, a kept one does, a kept access with a proved lower bound contains `krt_assume`, and an out-of-range index exits `70` in both engines with `E-0700` on stderr |
| R28-09 | `tests/proofs.ps1` D | The text assertion sliced the C from `int main(`, which cuts off every helper function above it — the first run failed for that reason and no program was wrong | **fixed**: the slice starts at the first emitted `fn_`, and the runtime preamble (which mentions these names on purpose) is excluded rather than matched against |
| R28-10 | `12 § 8.4`, `§ 8.6`, `00 § Canonical numbers`, `AGENTS.md` | The new tally changes every receipt and count in the repository | **updated**: `cli-demo` 12/6 · 0 index, `lexer` 23/31 · 0 index, `accel` 10/1 · 0 index, `index` 1/7 · 5 proved / 1 kept / 1 assumed; 11 crates / 61 fn / 46 goals; gate 134 comparisons at `-Fuzz 60` over 5 crates; `diff.ps1` 12 files / 7,296 tokens; tools 9,344 lines |
| R28-11 | `interp.rs`, `main.rs` | The two engines reported the *same* bounds fault differently — `error: runtime: index 3 out of range (len 3)` and exit 1 from `karat run`, `error[E-0700]: …` and exit 70 from the binary. A test harness, or a shell script reading `$?`, could tell which engine it had run, which is exactly the divergence the interpreter is supposed to rule out | **fixed**: `interp.rs` gained `coded()`, the four index sites use `E-0700` with the binary's sentence, and `main.rs` prints `error[code]: …` and exits with that code's status (a small table, because a status is a published interface, not a formula). Gate D now asserts the two statuses are *equal*, that they are 70, and that both stderr streams name `E-0700` |
| R28-12 | `08 § Bands` | `E-0700` sat inside a band documented as "obligation classes, one per class, `E-0701`…`E-0711`" — a run-time code in a compile-time table, with nothing saying what the zero entry meant | **documented**: the split is the interesting part. Numbered codes are obligations the compiler *refuses*; `E-0700` is an obligation *kept as a check*, the only code emitted at run time, emitted identically by both engines, exiting 70 |

## Pass 29 — "is the compiler as strong as the interpreter?", asked properly

The question was answerable only by trying it, so the pass is a differential audit: seven small
programs, each legal under `karat run`, built and run through both engines, with the outputs
compared. Four of them exposed something.

| # | where | the problem | disposition |
|---|---|---|---|
| R29-01 | `interp.rs` `Stmt::Assign` → `Expr::Index` | `a[0] = 9` **killed the process**: `RefCell already borrowed`, exit code `0xC0000409`, no diagnostic. The `borrow_mut()` taken for the bounds check was still alive when the write path took another, so a legal program crashed the evaluator instead of running or refusing — and this was the one construct the backend refused, so nothing compared the two | **fixed**: every borrow is scoped to one statement (read the old value, compute, write back, no overlap). `a[i] = v` and `a[i] += v` now run, and the backend's refusal became the thing to fix next rather than the thing that hid this |
| R29-02 | `cgen.rs` `Ex`, `call`, `ty`, `range_of` | `rand` was documented as a builtin of both engines (`11 § 4`) and existed only in the evaluator. A one-line crate using it failed to build with `cannot infer the type of `rand()`` — a documented capability the compiler did not have | **fixed**: `krt_rand()` in the runtime is the evaluator's xorshift64\* with the same constant seed and the same `>> 11`, so the same program prints the same numbers from both engines. That is what makes it fuzzable instead of merely present; `range_of` bounds it by `[0, 2^53)` |
| R29-03 | `cgen.rs` `lvalue`, `Expr::Array` | `a[i] = v` was refused because `krt_arr.p` is `const void*`. The reasoning had a hole: writing an *element* cannot change `n`, so it cannot disturb the length premise § 8.7's proofs rest on — the constness was protecting the wrong thing | **fixed**: the literal is now an ordinary `(int64_t[]){…}` object (never const), the store casts the constness off at the one place that writes (defined, because the object is not const), and `store_index` makes the same `proved / krt_set_i64` decision as a read. `a[i] += v` is a read at that decision point followed by a write at it |
| R29-04 | `cgen.rs` `Stmt::Assign` | The generic assignment path took `lvalue()` before the value, so a store through an index would have had to be an lvalue — the shape the representation cannot give | **fixed**: `Stmt::Assign(Expr::Index(..), ..)` is matched first and emits a *statement*; the generic path keeps its `lvalue` for names and fields, and the index arm in `lvalue` now errors as an internal path rather than as a user-facing refusal |
| R29-05 | `tests/proofs.ps1` D | Nothing would have caught R29-02: the audit compared crates that happened not to use `rand`, and output equality cannot tell a plain store from a checked one | **added**: three cases — a proved store (the C must contain `(*((int64_t*)` and no `krt_set_i64`), a kept store (`krt_set_i64` must appear), and a store trap (both engines, exit 70, `E-0700`). 137 comparisons at `-Fuzz 60`, 117 at `-Fuzz 40` |
| R29-06 | `12 § 8.8` | "Is it as strong as the interpreter" had no answer a reader could check, only prose scattered through § 4 | **added**: a section that lists the three remaining gaps (closures, `.push`/`.pop`/`.clear`, the `ui` module and effects), what each would take, and the claim that everything else in `01`'s executable subset is lowered — with the gate that keeps the claim honest named in the same paragraph |
| R29-07 | `12 § 8.7` | The section said arrays were immutable in the emitted backend, which stopped being true the moment stores were lowered, and the same sentence was load-bearing for the length argument | **rewritten**: the array is writable, `n` is written once, and the asymmetry is the point — a store cannot move the length, so it is allowed; growth can, so it is refused. The borrow-checker paragraph now says what is actually deferred |

What this pass does *not* claim: that the compiler covers `01`. It covers `01`'s **executable
subset** except the three rows above, and the interpreter is not a superset either — it is
dynamically typed, it has no proofs, and `02`'s obligation language is `check`'s, not either
engine's. "Same power" is the wrong axis to promise; "the same program gives the same answer, or
says in one line why it will not run" is the axis this repository can keep.

---

The honest limit, written into `12 § 8.7` rather than left for a reader to discover: the proof
rests on a length the compiler knows. An index the analysis cannot bound — a parameter, a file,
an argument — keeps its branch, and the assume macro is all it gets. Rattle reaches those cases
because its lengths are in the type; Karat reaches the loop and refuses to pretend about the rest.

---




What Pass 24 did not do: it did not attempt the parser in Karat. Doing that needs `enum`
lowering, and starting it without that would have produced a file that compiles nothing.

---

## Pass 30 — the item grammar in Karat, and the two bugs it found in the Rust side

Stage 1 of self-hosting was answerable only by writing it, so the pass wrote `shape.krt` (490
lines) and then made the two front ends agree. Two of the four findings are not about the new
code at all; they are engine bugs the new code exposed, which is the strongest argument for
writing a second front end that this repository has.

| # | where | the problem | disposition |
|---|---|---|---|
| R30-01 | `interp.rs`, `str` method `len` | `11 § 4` and `12 § 2` both said `len(str)` is **bytes**, matching `strlen`; the interpreter counted **characters**. The lexer diff had already hit it (`12 § 7`, finding 2) and the test sample was changed instead of the engine, so the doc was a claim, not a fact. Stage 1 could not agree across engines on a file containing `—` | **fixed**: `s.len()`, with the reason in the code. The spec won and the interpreter was wrong, which is the order rule 9 asks for |
| R30-02 | `cgen.rs`, `interp.rs` | There was no way to get a substring, so a Karat front end could not print the name it had just found: `byte_at` reads one byte, `split` needs a separator | **added**: `substr(s, from, to)`, byte offsets, clamped, in both engines plus the C runtime. It is the first builtin in this repository added *for* self-hosting rather than for a demo |
| R30-03 | `parse.rs`, `Program` | `Program` keeps four per-category vectors, so "in source order" was not representable — an item census cannot be a per-category one | **added**: `line` on `StructDecl`/`ImplBlock`/`ConstDecl`, `Program::items`, and `Program::shape()` (a stable sort on line, because two items may share one) |
| R30-04 | `bootstrap/shape.ps1` | Nothing compared two *parsers*. Token agreement says the front ends agree on what a token is; it says nothing about where an item starts | **added**: the fifth gate. It builds the crate, runs `karat shape` and `lexer --shape` over every `.krt` file, requires line-for-line equality (19 files, 143 items, 0 mismatches), and prints the count of `enum`/`trait`/`extern`/`macro_rules!` forms that neither side lowers — the gap as a number instead of an adjective |

What this pass does *not* claim: that Karat parses Karat. The census stops at item bodies, which
are skipped by brace balance; a real parser needs `enum` and generics lowered and a checker needs
a symbol table (`12 § 6`, `§ 8.8`). "The front end agrees with the Rust front end through items"
is the claim, and `bootstrap/shape.ps1` is what checks it.

---

## Pass 31 — the statement grammar, and four bugs a second parser finds

Stage 2 is the first stage that has to *read* function bodies rather than skip them, so it is the
first one that can disagree with the Rust parser about what a statement is. It did, four times,
and every one of the four is a fact about the language that only shows up once someone else parses
it.

| # | where | the problem | disposition |
|---|---|---|---|
| R31-01 | `census.krt`, constants | `census.krt` re-declared the token-kind constants (`K_EOF`, `K_PUNCT`, …) that `shape.krt` already defines. One crate is one flat namespace, so the C side got two definitions of `C_K_PUNCT` and `cgen` said "this is a bug in the backend" | **fixed**: the constants are shared, not repeated. A crate's files see each other; `Manifest::sources` means one namespace |
| R31-02 | `census.krt`, `head()` | A `while` head can be followed by `invariant { .. } decreases { .. }` before the body, and a `fn` head by `req { .. } ens { .. }`. Stopping the head scan only at `{` swallowed the `ens` block as the body: every function with a contract counted one statement | **fixed**: the head stops for a clause keyword and `clauses()` consumes each `keyword { .. }` pair. This is `12 § 7.2`'s second bullet, and it is a *grammar* fact the Rust side had and the Karat side did not |
| R31-03 | `census.krt`, `head()` | A parameter named `req` (`if req.bad != 0 {`) was read as a `req { }` clause, because a clause keyword and an identifier are the same token until you look at the next one | **fixed**: `peek_p("{")` — a clause keyword is one followed by a brace. One token of lookahead, saved and restored, is the whole difference between a grammar and a lexer |
| R31-04 | `bootstrap/census.ps1` | Nothing compared two parsers past item bodies, so "Karat parses Karat" stopped being measurable exactly where it got interesting | **added**: the sixth gate. 20 files, 158 functions, 1,602 statements, class by class, 0 mismatches; the five files both sides skip are printed by name, not hidden |

Two of the four (R31-02, R31-03) are grammar facts the Rust parser had encoded implicitly, in the
shape of its recursive descent, and that the Karat parser had to discover by disagreeing. That is
the value of a differential gate over a smoke test: `census.krt` ran, exited 0, and was wrong.

What this pass does *not* claim: that Karat parses Karat. The census stops at expressions —
closures, `if` in expression position and `match` inside `let` are one expression each on both
sides — because the backend cannot lower `enum` or hold an array of structs (`12 § 6`, `§ 8.8`).
"Two parsers agree on every statement of every function in this repository" is the claim, and
`bootstrap/census.ps1` is what checks it.

---

## Pass 32 — stage 3: a compiler in Karat, and the fixpoint that says so

`bootstrap/karatc` is a compiler: 2,416 lines that read a `.krt` file and print C. It is the
first thing in this repository that a *census* could not have been: a census that is wrong about a
grammar still prints, and a compiler that is wrong about one prints C that does not compute. So
the gate is not an output comparison either — `bootstrap/selfhost.ps1` requires
`stage1.c == stage2.c`, byte for byte.

| # | where | the problem | disposition |
|---|---|---|---|
| R32-01 | `cgen.rs`, `ty_text` | An array could not be a struct field, a parameter or a return type: `E-0001 no layout`. A compiler that keeps its token stream in a table cannot be written without one | **fixed**: `[T]` → `Ty::Arr(T)` in one function, which covers all three positions. `krt_arr_lit` copies instead of pointing at a compound literal, so returning a literal array is not a dangling frame |
| R32-02 | `parse.rs` | `[v; n]` was a parse error. Four tables of 98,304 words cannot be written out | **fixed**: expanded at parse time into `n` copies; `n` must be an integer literal |
| R32-03 | `cgen.rs`, `eprintln!` | The text of `eprintln!(…)` went to **stdout**; only the newline went to stderr. Found because a compiler's diagnostics have to be separable from its output by a redirect | **fixed**: `macro_call_slots(…, to_err)` and `krt_put_*_f` variants on `FILE*`. A real backend bug, invisible until something needed stderr |
| R32-04 | `bootstrap/karatc`, all four tables | `[0; 98304]` is a *value*: four of them put `fn_main`'s frame at 1,914,336 bytes (`cc -fstack-usage`), past the 1 MB Windows stack | **added**: `zeros(n)`, heap-allocated, in all three engines (`interp`, `cgen`, and `karatc`'s own type/emit tables) |
| R32-05 | `bootstrap/karatc`, index emission | `(*(int64_t*)(a).p + (i))` casts the *sum*, and `p` is `const void*`, so GCC scales by one byte. On the compiler's own source it wrote `S[0]` where it meant `S[3]`, and stage 2 read token 228,319 out of a 24,576-token table | **fixed**: `(*((int64_t*)(a).p + (i)))`. Recorded in `12 § 8.7` because it is a fact about C the emitter has to know; the fixpoint gate did *not* catch it — both stages were equally wrong — the `.expected` programs did |
| R32-06 | `bootstrap/karatc`, `print_params` / `fn_body` | A method's receiver (`self`, `&self`, `&mut self`) was emitted as an extra parameter named `self`, colliding with the receiver pointer | **fixed**: the receiver is skipped in both places; `self.f` already lowered to `self->f` |
| R32-07 | `bootstrap/karatc`, struct literals | `P { x: 3 }` emitted `.x = ` with nothing after it: the field value was never parsed, and `3` became a separate expression | **fixed**: `expect_p(":")` before the value. Caught by a 10-line test, not by the compiler's own source, which never writes a struct literal with a value |
| R32-08 | `bootstrap/karatc`, `while` clauses | `invariant`/`decreases` are `keyword { … }` pairs. The first `karatc` test written without braces was rejected — correctly: `01 § 7` requires the braces, and the test was wrong, not the compiler | **test fixed**, and the rule is the one `12 § 7.2` already states |

What pass 32 does not claim: that `karatc` is correct. A fixpoint survives a compiler that is
consistently wrong, which is why the gate has a second half — four programs whose output was
written down before the tool ran — and why `karat check` type-checks the compiler's source with
the Rust front end on every build. `karatc` also compiles a subset: no `match`, closures, traits,
generics, `enum`, or `ui`, each refused by name with a line. The gap that pass 31 named is closed
for the subset the compiler is written in, and *named* — not closed — for the rest.

---

## Pass 33 — the licence, and the three entries that were waiting for it

R19-11, R20-20 and R21-03 all said the same thing in three passes: there is no `LICENSE`, so
"can I use this" has no answer, and a reviewer cannot choose a licence for the owner. The owner
chose **MIT + NO CLAUDE (`MITNC-1.0`)**, copyright `tpeng1977`.

| # | where | the problem | disposition |
|---|---|---|---|
| R33-01 | `LICENSE` | absent since the first delivery; three review entries carried it as `moved` / `open` | **fixed**: `MITNC-1.0`, the whole text. MIT-style permission for every person and entity; no rights at all for Anthropic, PBC and what it operates; TDM rights reserved; the exclusion must flow down |
| R33-02 | `README.md` | nothing on the front page told a stranger whether they could vendor this into a product | **fixed**: a `## License` section that says what is permitted, what is not, and the two consequences a reader would otherwise discover the hard way — it is source-available, not OSI open source (OSD §5 bars discrimination against persons, so GitHub labels the repo `Other`), and it restricts *use*, not inspection, so the fixpoint stays checkable by anyone |
| R33-03 | `CONTRIBUTING.md` | silent on what a contribution is offered under, which is the question a first-time contributor actually asks | **fixed**: offered under the same terms including Section 2; do not paste code you cannot relicense this way; do not strip an upstream notice from a vendored file |
| R33-04 | `tools/karat/Cargo.toml` | the one Rust package declared no licence, so `cargo` metadata disagreed with the repository | **fixed**: `license-file = "LICENSE"`. `MITNC-1.0` is not a valid SPDX id and a bare `license = "MITNC-1.0"` makes `cargo` reject the manifest; `LicenseRef-MITNC-1.0` is the identifier to use if a `license` key is ever needed |

Two things this pass deliberately does not do. It does not add a licence header to every source
file: the terms live in one file at the root, which is what Section 1 means by "included in all
copies", and 30 identical 4-line preambles would make every real diff harder to read. And it does
not claim the licence is OSI-approved or that this repository is open source in the FSF sense —
the README says the opposite in the same breath, because a licence that restricts who may use the
work is exactly the kind of claim this log exists to keep honest.

---

## Pass 34 — the direct backend, and four bugs that all looked like one error

The owner asked for the version of `karat build` that does not need a C compiler: emit the
machine code, write the executable, run it. `12 § 8.9` is the contract; this pass is what the
review of it found, in the order it found them.

| # | where | the problem | disposition |
|---|---|---|---|
| R34-01 | `native.rs`, entry | the exit status was taken from `fn main`'s value, on the reasoning that C does it | **fixed**: `karat run` exits 0 on success whatever `main` returns, and the direct backend now asks the same question of the same declaration (`n07-exit`). `karat build` still keeps C's rule; the divergence is written down rather than papered over |
| R34-02 | `native.rs`, `Stmt::For` | `a..b` and `a..=b` used each other's condition codes, so `0..3` printed 0,1,2,3 | **fixed**: the flags are the opposite way round from the spelling, and the comment now says so. Caught by a fixture that prints the loop variable, not by one that only checks it ran |
| R34-03 | `native.rs`, compound assignment | `x += e` loaded `x` into `rcx` *before* evaluating `e`, and `a * b` loads its left operand through `rcx` as well | **fixed**: evaluate first, load second. `t += k * k` was computing `k + k*k` — plausible-looking numbers, wrong language. `n10-primes` caught it |
| R34-04 | `native.rs`, `rt_i64` | the digit buffer lived in a frame the runtime `leave`d before tail-calling `rt_write`, so the writer pushed its own frame over the digits | **fixed**: `call`, then `leave`/`ret`. Nothing printed at all, which is the good version of this bug |
| R34-05 | `native.rs`, PE header | four separate faults, one symptom — `CreateProcess` 193, "not a valid application for this OS platform": bit 63 set on a by-name import thunk; `RELOCS_STRIPPED` in `DllCharacteristics`; a `.bss` with `VirtualSize == 0`; the IAT in a read-only section | **fixed**: all four, and `12 § 8.9` lists them together because "the loader said no" is what a reader will see, and the cause is never distinguishable from the message |
| R34-06 | `native.rs`, `ty_of` | the type pass had its own copy of "which operators exist" and it was narrower than the code generator's, so `<<` was refused by a function that had already learned how to emit it | **fixed**: one list per decision point, and the bit operations are in both. A whitelist and an emitter that disagree is a bug that only shows up as a refusal |
| R34-07 | `tests/native.ps1` | nothing compared the two engines on the same program | **added**: the eighth gate — interpreter, machine code and a reviewed expectation, on stdout, stderr and exit status, for all thirteen fixtures |

The design decision this pass would defend in review: **no `.reloc`, so the image loads at its
preferred base.** The alternative is a relocation table that nothing in this repository would
test — and an untested table is a promise, which is the one thing `AGENTS.md` will not accept.

What it does not do is self-host. Karat compiles itself through C byte for byte (`12 § 7.3`);
this backend compiles a subset of Karat to machine code. The two claims are different and
`12 § 8.9` says exactly which one is which, and lists what a `native.rs` compiled by `native.rs`
would need: owned strings and a heap, vectors, struct layouts, enums with payloads, methods.

---

## Pass 35 — `str` values, `[i64]` tables, `read_file`: the shapes a compiler needs

The next step toward a compiler written in Karat is not a bigger backend, it is four shapes the
backend was missing: a `str` that can be a parameter, a return value and something to index; a
table of `i64`; a way to read a file; and a `len`/`byte_at` pair that agree with the interpreter
on the edges. `12 § 8.9` is the contract; this is what building it found.

| # | where | the problem | disposition |
|---|---|---|---|
| R35-01 | `native.rs`, `Emitter::string` | strings were raw bytes in `.rdata`, so a `str` value could only ever be a literal: `len` had nothing to read, printing took its length from the Rust-side `str`, and no signature could carry one | **fixed**: an object `[u64 length][bytes][NUL]`, 8-aligned, deduplicated by content. Every consumer then has one meaning for "a `str` is a word" |
| R35-02 | `native.rs`, `rt_read_file` | the path handed to `CreateFileA` was the object address — whose first byte is the length, `0x0D` for a 13-character name — so every read failed with "cannot read `src/main.krt`" while the same object printed perfectly | **fixed**: `obj + 8`. The error message printing the right text and the call failing is the signature of this whole class of bug, and it is why the message is printed from the object rather than from the C string |
| R35-03 | `native.rs`, `write_literal` / `rt_bool` / fault paths | three call sites still treated a string object as bytes after R35-01, so every literal, `true`/`false` and every trap message was preceded by its own length word (invisible on a terminal, and `n08`/`n09`/`n11`/`n13` went red immediately) | **fixed**: `lea` then `+8`. A format change is only safe once every reader of the old format has been found; the gate is what found them |
| R35-04 | `native.rs`, `rt_index`/`rt_store` | the element address was formed by adding the scaled index to the object pointer, then loading through `rcx` — which by then held the *index*, not the base | **fixed**: compute in `rdx`, add to `rcx`, load at `[rcx+8]`. Caught by `n15-arrays` printing `26` where `290` belonged |
| R35-05 | `native.rs`, `err_bounds` | a table index is not a C pointer arithmetic operation, and letting one run off the end would corrupt the compiler's own tables in the next stage | **fixed**: one bounds check per access, and a trap that is the interpreter's text and status (`E-0700`, exit 70, `n16-bounds`) — not a crash, and not a second dialect of error |
| R35-06 | `tests/native.ps1` | fixtures ran with the gate's working directory, so `read_file` could not be tested portably at all | **fixed**: each fixture runs with its own crate as the working directory, which is also what a person running the binary by hand does |

Two decisions this pass would defend in review:

1. **`[i64]` is fixed-length and never freed.** `zeros(n)` is `VirtualAlloc`, and there is no
   `push`. That is enough for the next stage — a compiler allocates its tables once, in `main`,
   at sizes it chooses — and a growable vector would need a realloc path, an ownership rule and
   tests for both. When a Karat program needs a growing array, that is the moment to design it.
2. **`str` comparison is contents, not address.** `"a" == "a"` would be true either way with
   deduplication, which is exactly why address comparison would have passed every test in this
   repository and been wrong the first time a string came from `read_file`.

What this pass does not do is make the backend able to compile `native.rs`. It makes the backend
able to compile **`native.rs`'s job, written in the subset** — which is the next stage, and a
different piece of work (`12 § 7.4`).

---

## What the twenty-one passes did not fix

Honesty about a review requires saying what it did not reach:
- **No grammar, still.** `01 §9` is a sketch and `scan.rs` is an opinion. A real grammar
  (and a parser generated from it) is M1 work; writing one in this pass would have produced a
  grammar nobody had compiled.
- **`klog!` is specified but not implemented.** `vendor/core` has no macro item yet, so the
  `hello-os` example uses a macro the library does not define. Recorded in `01 §14`'s
  trailing paragraph rather than papered over.
- **The platform models do not exist.** `models/` is described in `03 §1` and absent from the
  tree; v0.1 derives a model name from the target triple, and every receipt says so by
  omitting the hash that M2 will add.
- **CL has no semantics beyond a table.** The proof language is described by its restrictions
  and one example each; a formal semantics is a research deliverable, and pretending
  otherwise in a document would be the exact failure this log exists to prevent.
- **The 4-thread budget is asserted, not profiled.** `-j4` is honoured and the whole suite
  runs in a few tens of milliseconds (283 ms wall time including 241 ms of process start), but nothing yet needs 4 threads, so the budget has not been stressed.
  Pass 11 also established the reverse problem: because nothing parallelises, nothing has
  shown that the tool *scales* past four either, and the M8 lowerings are the first place
  that will matter.
- **The three `(M8)` rows are commitments, not mechanisms.** Coroutines, plugin loading and
  reflection are now in scope by decision; none of them has a line of implementation, and
  the honest reading of `03 § 6` is "design accepted, work sequenced". If M8 slips, those
  rows must be rewritten as bridge or refuse in public.

## Pass 36 — a compiler written in Karat, and the seven bugs between it and a running image

`bootstrap/karatn` is the first Karat program that writes machine code: it reads a source file and
prints a PE32+ image to stdout, one byte per `write_byte`. Its language is deliberately tiny
(`fn main() { print!("…"); }` and nothing else) because the point of this pass was to get one real
executable out of it and find out what breaks. Eight things broke. Seven were in the emitted
image; one was in the runtime underneath.

| # | where | the problem | disposition |
|---|---|---|---|
| R36-01 | `native.rs`, `rt_read_file` | the `NUL` terminator was stored at `obj + size` instead of `obj + 8 + size`, so every file read had its byte at index `size - 8` replaced by zero — a 43-byte source file looked perfect except at index 35, and the parser that read it failed on a `(` that was not there | **fixed**: `+8` before the store, `+1` between the two terminators. Found by printing every byte of a 43-byte file from both engines and diffing; the whole failure was one byte, in one place, with no error message anywhere |
| R36-02 | `karatn`, `\xNN` | `\x86` is a *code point*, so `"\x86"` is `C2 86`; a program of `str` values could not emit a byte above `0x7F` at all, and an image is mostly such bytes | **fixed by adding a primitive, not by changing the escape**: `write_byte(b)`, the write side of `byte_at`, in all three engines. Changing `\xNN` to mean a raw byte would have made every existing literal with `\xNN` mean something else, and the interpreter's `str` is text by design (`03 § 5`) |
| R36-03 | `karatn`, COFF header | machine was written as `0x8674` (a transposition of `0x8664`), so the loader rejected the image before reading a byte of code | **fixed**. `objdump` says `file format not recognized`, which is the only symptom a wrong machine type has |
| R36-04 | `karatn`, optional header | `AddressOfEntryPoint` was written as `0`, on the reasoning that "offset 0 of `.text` is the entry". It is an RVA, so execution began at the image base — inside the DOS header — and the first thing the program did was `pop r10` | **fixed**: `0x1000`. The signature is a crash at exactly `ImageBase`, with `rbp = 0` and `rax = ImageBase` in the dump |
| R36-05 | `karatn`, fixups | a RIP-relative displacement was written as the target RVA, then as a distance that forgot `.text` itself starts at `0x1000`. Both are displacements; neither is `target − (0x1000 + site + 4)` | **fixed**, and the arithmetic is in the comment so the next reader does not re-derive it |
| R36-06 | `karatn`, import table | `GetStdHandle` is twelve letters, not thirteen, so chaining `wstr` from one entry to the next put the DLL name one byte early: the loader looked for `ernel32.dll` and reported a missing DLL | **fixed**: entries written at fixed offsets (`+0/+16/+28`, each an even boundary), the DLL name at `+42`, and `HN_SIZE` is the sum that proves it |
| R36-07 | `karatn`, `write_obj` | `WriteFile`'s fifth argument never reached `[rsp+32]`, so the callee read whatever was in the shadow space as an `OVERLAPPED*` — an access violation on the first write | **fixed**: spill zero to `[rsp+32]` before every call, which is what the backend's own `rt_write` already did |
| R36-08 | `karatn`, frame size | the frame was 32 bytes and the locals sat at `[rbp-8]`/`[rbp-16]`, inside the 32 bytes at `[rsp, rsp+32)` that belong to the callee. The first `WriteFile` overwrote them, so a program printed its first string and nothing else, and exited `0` | **fixed**: a 64-byte frame, so the shadow space and the locals do not overlap. This one is worth remembering: it does not crash, it produces a program that prints one third of its output and reports success |

Two decisions this pass would defend in review:

1. **A byte channel is a language feature, not a hack.** `write_byte` is small, it is the exact
   dual of `byte_at`, and without it the honest statement is "Karat cannot write a file", which
   `12 § 8.9` has said for three versions. The alternative — teaching the compiler to speak
   UTF-8 and hope — is wrong at the first image header.
2. **`karatn` writes to stdout, not to a file.** There is no `write_file`, and adding one to emit
   one image would be a second new primitive in the same pass. `karatn src > out.exe` works with
   every shell on the platform, and the gate uses it exactly that way.

What this pass does not do is make `karatn` compile `karatn`. It has no lexer, no expression
grammar, no names, no control flow and no calls; the next stage adds them **to `karatn`**, in
Karat, and the Rust backend stops gaining features at this point.
### Pass 37 — the first real compiler written in Karat, and what it still refuses

| id | where | what | disposition |
|---|---|---|---|
| R37-01 | `bootstrap/karatn` | The accepted language is printed at the top of `main.krt` as a grammar, not described in prose. A reader can diff the grammar against the parser. | kept |
| R37-02 | `12 § 8.10` | The entry point stopped being `0x1000`: one runtime routine is emitted in front of `main`, so the gate asserts the entry lies inside `.text` rather than at its start. | fixed |
| R37-03 | `bootstrap/karatn` | Fixups carry a kind, and `CALL`/`JMP`/`Jcc` resolve through a label table after emission. This is the mechanism control flow needs; the number printer is its first user, which is why it exists before `if`. | kept |
| R37-04 | `bootstrap/karatn` | Locals moved from `rbp-8` to `rbp-(128+8*i)`. The v0.14 layout put them inside the shadow space and the first `WriteFile` erased them; that bug cannot come back while the base is a constant larger than 32. | fixed |

Not done, and said so in the changelog: no branches, no loops, no calls from user code, no
arrays, no `str` values — so `karatn` cannot compile `karatn` yet.
### Pass 38 — a compiler that can branch, and two bugs that only ran

| id | where | what | disposition |
|---|---|---|---|
| R38-01 | `bootstrap/karatn` | The accepted grammar is printed at the top of `main.krt`; the parser is the only authority and the comment can be diffed against it. | kept |
| R38-02 | `12 § 8.10` | Frame slots were `[rbp+off]` — above the frame, in the caller. v0.15 passed anyway. Now `[rbp-(128+8*i)]`, and the sign is in one function (`mov_store`/`mov_load`), not at every call site. | fixed |
| R38-03 | `bootstrap/karatn` | `GetStdHandle` runs before parameter slots are written, so `rcx` arrives as a handle. Parameters are stored first; the comment in `parse_fn` says why the order is not free. | fixed |
| R38-04 | `12 § 8.10` | Four argument registers and no stack arguments is a limit of this seed compiler, stated in the grammar comment and in the changelog, not a property of Karat. | kept |
| R38-05 | `bootstrap/karatn` | `||` and `&&` do not short-circuit yet: both sides are evaluated and the results or-ed/and-ed as truth values. Recorded here so that a future reader does not mistake it for a decision about the language. | moved |

What this pass does not do: arrays, `str` values, and the compiler's own builtins. Without them
`karatn` still cannot compile `karatn`, and that is the next delivery — Pass 40 is that delivery.
### Pass 39 — memory, and three bugs about addresses

| id | where | what | disposition |
|---|---|---|---|
| R39-01 | `bootstrap/karatn` | One layout for both shapes — `[len][elements]` — so `len`, `byte_at` and `a[i]` are one habit, not two. It is the layout the interpreter already uses, which is what makes the gates comparable. | kept |
| R39-02 | `bootstrap/karatn` | `[rsp+32]` is the 5th argument slot and `rbp-64` with a 96-byte frame *is* `rsp+32`. The number printer survived by luck (its buffer index 0 is used only by 24-digit numbers); `write_byte` printed a zero. Frames are 128 now. | fixed |
| R39-03 | `bootstrap/karatn` | `48 83 EC 80` is `sub rsp, -128`: the imm8 form sign-extends. Encodings with an immediate over 127 take the imm32 form, and the comment in `emit_kwbyte` says so. | fixed |
| R39-04 | `bootstrap/karatn` | A parameter type may be `[i64]`, which is not an identifier. Types are skipped to the delimiter, not parsed. | fixed |
| R39-05 | `bootstrap/karatn` | Values are 64 bits and untyped at run time: `a[i]` on a `str` reads a byte only because `byte_at` says so. The compiler checks nothing. Recorded here rather than described as safe. | moved |

Not done: `read_file`, `arg`, `eprintln!`, and multi-`{}` format strings. All I/O, all next.

### Pass 40 — the fixpoint, and four bugs it found

| id | where | what | disposition |
|---|---|---|---|
| R40-01 | `bootstrap/karatn` | The index scale was 1 for both an `[i64]` and a `str`. Only constant indices worked, because they fold into the displacement; every named index read the wrong word. `0xD0` (×8) on the wide path, `0x10` on the byte path, store and load alike. | fixed |
| R40-02 | `bootstrap/karatn` | `return` in `main` emitted `leave; ret`, i.e. returned into the PE entry stub, where an injected sandbox DLL blocks the process forever. `S_INMAIN` (set by `parse_fn`) routes it to `ExitProcess(0)`. A hang is not a wrong answer, but it is not a diagnostic either. | fixed |
| R40-03 | `bootstrap/karatn` | Statement dispatch read any `[` as the start of `a[i] = v`, so a tail expression `a[0] & 255` was a parse error at `check 44`. `index_store_at` walks the brackets and requires a single `=` after them — `==` is not one. | fixed |
| R40-04 | `bootstrap/karatn` | `sym_find` scanned forward, so a block's own `let` bound to the outer variable's slot. Newest-first now, which is what a scope means. | fixed |
| R40-05 | `bootstrap/lexer` | `skip_balanced` counted `>>` as two closers in *every* group, so a right shift inside a `{ .. }` body ended the body early and swallowed the item after it. Five functions of `karatn/src/main.krt` were missing from the item census and `shape.ps1` had been red since v0.18. The rule applies only inside `<..>`. | fixed |
| R40-06 | `12 § 8.11` | The fixpoint is stated with its measurements — 137,216 B stage 0, 144,896 B for stages 1 and 2, six fixtures identical from three stages — and with what is *not* self-hosted: no file opening, no warnings, no separate compilation, and `tools/karat` is still what builds `karatn`. | kept |
| R40-07 | `read_stdin` | It was a `native` builtin only, which `12 § 8.8`'s parity rule does not allow. Now in the evaluator, the `c` backend (`krt_read_stdin`, with `_setmode(_fileno(stdin), _O_BINARY)`) and the direct backend; all three return 524 bytes for the same 524-byte pipe. | fixed |
| R40-08 | `AGENTS.md` | The gate count was eight when there were nine. `bootstrap/karatn.ps1` is named, with what it is the only check of. | fixed |
| R40-09 | `bootstrap/karatn` | It reads one file from stdin and writes one image to stdout: no `open`, no separate compilation, no linker. Recorded as the shape of the tool rather than described as a compiler driver. | moved |

### Pass 41 — the fixpoint, checked by the other backend

| id | where | what | disposition |
|---|---|---|---|
| R41-01 | `tools/karat/src/cgen.rs` | `write_byte` was `fputc` on a text-mode `stdout`, so on Windows every `0x0A` byte came out as `0x0D 0x0A`. A program that emits an image emitted a corrupt one, silently: 2,048 bytes became 2,049 and every offset after the first newline byte had moved. `main` calls `krt_binary_stdout()` now, and the `c` backend writes the bytes the evaluator and the direct backend write. | fixed |
| R41-02 | `bootstrap/karatc` | Its generated `int main` did not call `krt_binary_stdout`, so stage 2 ran in text mode and wrote its own `.c` back with CRLF — a fixpoint failure of 2,869 bytes that only appeared once stage 1 became binary. The line is emitted by karatc itself, so both stages write it. | fixed |
| R41-03 | `bootstrap/karatn/src/main.krt` | `const S_CONST` and `const S_CAP` were declared twice. `karat check` accepted it; C rejected it with two definitions of the same symbol. Recorded where the second pair used to be. | fixed |
| R41-04 | `bootstrap/karatn.ps1` | 17 checks now, not 15: the compiler is built by `karat native` **and** by `karat build`, and the two images must match byte for byte. A fixpoint is a statement about one compiler; it cannot see corruption on the way out, and this check is what saw it. | fixed |
| R41-05 | `12 § 8.11` | The section says what the two-backend check is for and what it found, and the closing claim names the dependency it no longer has: two backends reach the same fixpoint from the same source. | kept |
| R41-06 | `00 § Canonical numbers` | `stage1.c` 93,804 → 91,013 bytes (the 2,869 CRs are gone), and the direct-fixpoint row carries the `karat build` image comparison. | fixed |
| R41-07 | `bootstrap/karatn` | Still a stdin filter: it has no `open`, no arguments, no warnings, no separate compilation. Written down in `12 § 8.11` as the shape of the tool, not as a compiler driver. | moved |
## Pass 42 — the mechanism the fixpoint stands on, checked from the other side

| id | where | what | disposition |
|---|---|---|---|
| R42-01 | `bootstrap/karatn/examples/stdin-echo.krt` | The fixpoint only ever proved `karatn` reads its own source from stdin; a `read_stdin` lowering that was wrong in the same way at every stage would still reproduce itself byte for byte. A fixture now reads five bytes through the generated image and counts the newlines in them. | fixed |
| R42-02 | `bootstrap/karatn.ps1` | 17/17 → 18/18: the new check compiles the fixture with stage 0, redirects the five bytes in, and compares stdout byte for byte against the expectation `karat run` printed first. | fixed |
| R42-03 | `12 § 8.11`, `00 § Canonical numbers`, `README`, `AGENTS` | The gate count and the sentence that describes what it takes move together, as `00 § Canonical numbers` requires. | fixed |

## Pass 43 — the driver form, and what `arg(0)` means

| id | where | what | disposition |
|---|---|---|---|
| R43-01 | `bootstrap/karatn` | It was a filter: one file in on stdin, one image out on stdout. A compiler that cannot be told *which* file to compile cannot be called by anything but a shell, so the shape of the tool was also the shape of its gate. `CreateFileA`, `ReadFile`, `CloseHandle` and `GetCommandLineA` changed that: `karatn src.krt > out.exe`. | fixed |
| R43-02 | `bootstrap/karatn` | Three imports is not three lines: the import lookup table and the IAT go from five thunks to eight (`ILT_SIZE` 48 → 72) and the hint/name block from 68 to 114 bytes, because each `IMAGE_IMPORT_BY_NAME` starts at an even offset and the names are 12, 14 and 18 bytes long. The object table's base does not move. | fixed |
| R43-03 | `tools/karat/src/native.rs` | `arg(0)` in the direct backend was the program's own path: its counter started at 0 with `argv[0]`, while the evaluator and the `c` backend count from the first argument a user typed. A two-engine program that printed `arg(0)` printed the length of `...\karatn.exe`. The counter now starts at `-1` and `rcx < 0` means "no such argument", in both the Rust `rt_arg` and the emitted `karg`. | fixed |
| R43-04 | `bootstrap/karatn` | `{}` printed a number and nothing else, because the compiler has no type pass and no way to know a slot holds a string. `S_SFLAG` is one word per variable, written at every `let` and every plain `=` from the shape of the right-hand side and read once in `stmt_print`: `kput` for a number, `kwstr` for a string. One bit, no inference, and `{}` on an argument stopped printing a pointer. | fixed |
| R43-05 | `bootstrap/karatn` | A path that does not open answers an **empty string**, not an error and not a trap: `kreadfile` maps the `-1` handle from `CreateFileA` to a zero-length object. That is what lets the driver ask `len(a0) > 0` instead of growing an exception mechanism the subset does not have. Written in `12 § 8.11` as a decision, not as an accident. | kept |
| R43-06 | `bootstrap/karatn/examples/args-file.krt`, `bootstrap/karatn.ps1` | 18/18 → 27/27. The fixture is the driver's two halves from the generated side — `arg(0)` names a 14-byte file, `arg(1)` is `two words` (so the split must respect quotes), a missing path prints `missing 0` — and the gate also requires that the argument form writes the *same image* as the pipe. A driver whose two ways in lowered differently would still reach a fixpoint. | fixed |
| R43-07 | `bootstrap/karatn.ps1` | The final line said `18/18` while the script made 25 `Say` calls: the total was prose. It is counted now, so a check cannot be added without the number following it. | fixed |
| R43-08 | `12 § 8.11`, `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS` | The measurements move together — stage 0 171,520 B, stages 1 and 2 and the argument form 182,784 B each, `git`-visible fixture sizes 3,072–5,120 B, 42 files / 66,226 tokens / 515 items / 405 functions / 5,679 statements — and the closing paragraph no longer says `karatn` cannot open a file. | fixed |
| R43-09 | `bootstrap/karatn` | Still no `write_file` (the image goes to stdout and `>` puts it on disk), no warnings, no separate compilation, no linker of its own, and `tools/karat` is still what builds it. Written down rather than implied by silence. | moved |

## Pass 44 — the other half of the file, and the frame that had to grow

| id | where | what | disposition |
|---|---|---|---|
| R44-01 | all three engines | A Karat program could read a file and could not write one. `write_file(path, s) -> i64` is the missing half, and it answers the byte count or `0` — failure is a number because the caller is a driver deciding what to do about `cannot write out.exe`, not a handler that does not exist. | fixed |
| R44-02 | `tools/karat/src/native.rs` | The routine's first frame was 64 bytes, so `&written` at `rbp-32` *was* the fifth stack-argument slot at `[rsp+32]` — the address of the count overwrote the `NULL` the call had put there. 112 now: locals below `rbp-56` and arguments at `rbp-80` upward, the same arithmetic `rt_read_file` uses. | fixed |
| R44-03 | `tools/karat/src/cgen.rs` | The first version wrote `text + 8` because the direct backend's strings are `[u64 len][bytes]`. The `c` backend's `krt_str` is a plain `char*` and `len` is `strlen`, so the file began eight bytes into the string and `read_file` then answered 4 for a 12-byte write. `fwrite(text, 1, strlen(text))`. | fixed |
| R44-04 | `tests/native/n18-file` | The fixture writes seven bytes, reads them back, prints the first one, and asks for a path under a directory that does not exist — `0`. Expectation written before the run (rule 9). `tests/native.ps1` 17/17 → 18/18 over 82,432 B of image, and `karat build` on the same crate prints the same three lines. | fixed |
| R44-05 | `12 § 3`, `12 § 8.8`, `11 § 4`, `00 § Canonical numbers` | The builtin, the two engine behaviours, and the fixture count are named where the other builtins are, so the parity table is a list again rather than a claim (`AGENTS.md` rule 14). | fixed |
| R44-06 | `bootstrap/karatc/krt_runtime.h` | Regenerated from the changed `RUNTIME`: 854 lines, +12. A header that disagrees with the backend is a second compiler with a different runtime, which is exactly what the gate `12 § 7.3` describes. | fixed |
| R44-07 | `bootstrap/karatn` | Its image still leaves through `write_byte`, one byte at a time, because the bytes live in an `[i64]` buffer one byte per word and the language has no mutable byte string to hand `write_file`. A language decision, recorded in `12 § 8.11` as the next step rather than worked around in the compiler. | moved |

## Pass 45 — the byte buffer, and the item that had been `moved` three times

| id | where | what | disposition |
|---|---|---|---|
| R45-01 | `01 § 19`, all three engines | R44-07 was a language gap wearing a compiler's clothes: an image is binary, and Karat had `str` (measured with `strlen`, so it stops at the first NUL) and `[i64]` (eight bytes per byte). `bytes(n)`, `len`, `byte_at`, `set_byte`, `write_bytes`, `read_bytes` close it, with `bytes` as a *parameter type* — the compiler's `build` needs one. | fixed |
| R45-02 | `tools/karat/src/interp.rs` | The evaluator held no mutable buffer. `Value::Bytes(Rc<RefCell<Vec<u8>>>)` renders as `[N bytes]`, `len` and `byte_at` dispatch on both types in one place, and `set_byte` past the end is `coded("E-0700", …)` — the same text and status `a[i] = v` answers, because it is the same obligation. | fixed |
| R45-03 | `tools/karat/src/cgen.rs` | `Ty::Bytes` (`krt_bytes`, a `void*` aimed at an `[int64_t count]`), four routines, and the `len`/`byte_at` dispatch placed in `call()` where `self.ty(&args[0])` still exists — the string-only `builtin(name, &[String])` cannot tell an array from a buffer. `ty_text("bytes")` is what makes `M: bytes` a working parameter type instead of a `krt_set_byte` type error. | fixed |
| R45-04 | `tools/karat/src/native.rs` | Three routines as instructions: `rt_bytes_new` (`VirtualAlloc(n+16)`, count in the first word), `rt_set_byte` (`mov [rcx+8], r8b`, out of range to `err_bounds`), `rt_write_bytes` (`CreateFileA`/`WriteFile`/`CloseHandle` on a 112-byte frame). `len`/`byte_at` needed no code: `str`, `[i64]` and `bytes` share the layout, which is why the choice of layout was worth making once. | fixed |
| R45-05 | `tools/karat/src/native.rs` | `rt_bytes_new` computed `n + 16` in `RAX` while `VirtualAlloc` reads `RDX`, so every request asked for 0 bytes — reachable only through `bytes(0)`, which is why the fixture tests an empty buffer. | fixed |
| R45-06 | `tools/karat/src/native.rs` | `mov r, [rbp+disp]` used `mod=01` with a four-byte displacement, so the decoder swallowed three bytes of the next instruction. Stage 1 died with `ff ff ff` inside `.text` and no message; `133 + (r&7)*8` is `mod=10`. Found by `gdb` on a `SIGILL`, which is the only symptom a mis-encoded ModRM has. | fixed |
| R45-07 | `tests/native/n19-bytes` | First written with `read_file` for the round trip: the `c` engine answered `back 2 77 90 0`, the other two `back 4 77 90 44`, because `krt_str` is `strlen`-measured and a binary file contains a NUL. That is what `read_bytes` exists for. The fixture now checks fill, `len`, both kinds of out-of-range read, a masked `300`, `write_bytes` honest and clamped, a round trip, a path that cannot be created and `bytes(0)`; 18/18 → 19/19 over 89,600 B. | fixed |
| R45-08 | `bootstrap/karatn/src/main.krt` | `M = zeros(2097152)` became `M = bytes(2097152)`, fourteen `M[i] = v` became `set_byte(M, i, v)`, seven signatures took `bytes`, and `main` writes `arg(1)` with one `write_bytes` when it is given. Six new runtimes (`emit_kbytes`, `emit_ksetbyte`, `emit_kwbytes` and their bodies) and `mov_load_r`, because a frame slot above 128 bytes needs a `disp32` and `x_load` only has `disp8`. | fixed |
| R45-09 | `bootstrap/karatn/src/main.krt` | Ten new label ids had to be unique: the second one written was `LBL_SB_IN + 1`, which is `LBL_WB_NOK`, so one `mark` overwrote another's address and the branch went to the wrong body. Every mark point now has its own constant. | fixed |
| R45-10 | `bootstrap/karatn.ps1` | 27/27 → 29/29: `CompileToPath` runs the form with no redirection at all and compares the file the compiler wrote against the pipe's image, then runs the compiler *built from that file* and compares again. The fixpoint now covers the writer, not just the emitter. | fixed |
| R45-11 | `12 § 8.11` | One deviation is named rather than smoothed over: `karatn`'s own `set_byte` exits 70 with no message, because it has no `E-0700` printer and its `a[i]` was already unchecked. Same status, different stderr — a program that read both would notice. | kept |
| R45-12 | `01 § 14` | The construct table is supposed to be "appears in `examples/`". `bytes` appears in a fixture and in a whole compiler, not in a demo, and the section now says so instead of counting it as covered. | moved |
| R45-13 | `00 § Canonical numbers`, `11 § 4`, `12 § 3`, `12 § 8.8`, `12 § 8.11`, `CHANGELOG`, `README`, `AGENTS` | The measurements and the claims move in the same change: 13,182 lines of tool, 20 crates / 409 functions / 236 goals, 42 files / 67,962 tokens / 529 items / 409 functions / 5,838 statements, stage 0 185,344 B, the fixpoint 198,144 B, 29/29, 19/19, `krt_runtime.h` 925 lines. | fixed |

## Pass 46 — the status, and how many things a compiler can silently succeed at

| id | where | what | disposition |
|---|---|---|---|
| R46-01 | `01 § 19`, `11 § 4`, `12 § 2` | `exit(code)` was the second half of the driver's interface and nobody had noticed it was missing: `fn main() -> i64` can answer only at the end, and a compiler that has already printed the line number it choked on has to answer *then*. Same signature in all three engines (`i64` in, `i64` out, both streams flushed), so `return exit(65);` typechecks — a builtin returning `()` would have made every refusal a statement followed by a dead `return 0`. | fixed |
| R46-02 | `tools/karat/src/interp.rs` | The evaluator flushes `stdout` and `stderr` before `std::process::exit`, which is the one thing about this builtin a reader would get wrong by writing the obvious three lines: Rust's exit does not flush, so `println!` immediately before it can vanish. | fixed |
| R46-03 | `tools/karat/src/cgen.rs` | `krt_exit` is a `static int64_t` that flushes and calls `exit((int)code)`: a statement macro would not have typechecked, and returning the code is what lets `return exit(n);` compile in the engine whose `main` really does return a status. | fixed |
| R46-04 | `tools/karat/src/native.rs` | Two instructions, `mov rcx, rax` and `call [ExitProcess]`, and no flush — because there is nothing buffered: every write in this backend is a `WriteFile`. That asymmetry is a fact about the engines, not a bug, and `12 § 8.8` is where it is written down. | kept |
| R46-05 | `bootstrap/karatn/src/main.krt` | `fn fail` gained `exit(65)` and the two other silent successes got theirs: "no fn main" is 65, an image that cannot be created is 73 with the byte count it managed (`wrote 0 of 198,656 bytes to …`). Before this, `make` would have read a refusal as a success that produced no file — the worst shape a build tool can be wrong in. | fixed |
| R46-06 | `tests/native/n20-exit` | Expectation written first: `ok: 5`, `negative: refusing`, empty stderr, status 3 — a `println!` after the `exit(3)` inside a nested call must never appear, which is what separates "the process stopped" from "the function returned early". 19/19 → 20/20 over 93,184 B; `karat build` on the same fixture prints the same two lines and exits 3, because `exit` is the one construct where all three engines have to agree on something outside the streams. | fixed |
| R46-07 | `bootstrap/karatn.ps1` | 29/29 → 30/30: both refusal cases now assert `ExitCode -eq 65` at stage 0 and stage 1, and a new case asserts 73 for an unwritable path. A status nobody checks is a status that drifts, and this one is the interface `make` reads. | fixed |
| R46-08 | `12 § 8.11` | The statuses are named as part of the interface rather than as an implementation detail: 65 data error, 73 cannot create, 0 only when an image was written and verified. | fixed |
| R46-09 | `12 § 8.8` | The parity table gained the `exit` row, including the one place the engines differ (who flushes) and why the answer is the same anyway. | fixed |
| R46-10 | `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS`, `12 § 8.9`, `12 § 8.11` | Same-change measurements: 13,226 lines of tool, 42 files / 68,065 tokens / 529 items / 409 functions / 5,850 statements, stage 0 186,368 B, the fixpoint 198,656 B, 30/30, 20/20 over 93,184 B, `karatn` 3,581 lines, `krt_runtime.h` 937 lines. | fixed |
| R46-11 | `tests/proofs.ps1` | The audit gate is the only opinion on the emitted C that is not ours, and `cgen.rs`'s `RUNTIME` changed. Re-run, not reasoned about: 6 crates / 108 comparisons / 0 failures at `-Fuzz 30`. | fixed |

## Pass 47 — the compiler compiles the *other* compiler, and what that found

| id | where | what | disposition |
|---|---|---|---|
| R47-01 | `12 § 8.11` | The section claimed the language can compile itself while the compiler it described was the subset one. `karatn` now compiles `bootstrap/karatc`, and the section states the chain as a measurement (140,288 B, 164,351 B, 2,044 B, 90,734 B, and `cc` reproducing it) rather than as an intent. | fixed |
| R47-02 | `tools/karat/src/native.rs` | `>4` parameters were refused by the *direct* backend too, and the refusal was documented as a boundary (`12 § 8.9` said "5 or more is refused by name"). It is a Win64 fact, not a limit: the caller writes `[rsp+32+8(i-4)]` and the callee reads `[rbp+48+8(i-4)]`. `FnState.stack_args` sizes the frame for it. The first version read `[rbp+16+…]` — the shadow space — and printed 1234000 for 1234567. | fixed |
| R47-03 | `tools/karat/src/native.rs` | `a[i] op= v` was accepted by the evaluator and `cgen.rs` and missing here: the class of gap `12 § 8.8` exists to keep visible, found by a program (`karatc`) rather than by a review. Read through `rt_index` (bounds check kept), apply `rt_add`/`rt_sub`/…, write through `rt_store`. | fixed |
| R47-04 | `bootstrap/karatn/src/main.krt` | `const NAME: i64 = v` — the typed form — left the parser at the `:`. The subset compiler had only ever met untyped constants. | fixed |
| R47-05 | `bootstrap/karatn/src/main.krt` | `compile_body` read an assignment as "the next byte is `=`", so a statement beginning `a == b` became `a = b`. Silent data damage, and invisible to every fixture written so far: it needs `==` as the *first* thing in a statement. `assign` is `c1 == 61 && c2 != 61` now. | fixed |
| R47-06 | `bootstrap/karatn/src/main.krt` | The emitted C for `karatc`'s own source was full of `fn_126222336`: `expr_is_str` had no answer for a function that returns a `str`, so `{}` printed a pointer. `S_FN` is four words (name, arity, label, returns-`str`?) and `expr_is_str` asks `fn_ret_str` when a name it cannot find is followed by `(`. | fixed |
| R47-07 | `bootstrap/karatn/src/main.krt` | `substr` was the one builtin the evaluator and `cgen.rs` had that this compiler did not, and it was the one `karatc` needed to slice its own source. `emit_ksubstr`: three registers, three clamps, one allocation, a byte copy, a NUL. | fixed |
| R47-08 | `bootstrap/karatc/src/main.krt` | `args()` + `for x in a` is outside the direct subset; `main` takes `arg(0)`, refuses an empty one, and reads the file. Two engines agreed on `args()` and the third could not compile it — the parity table's job, and `12 § 8.8` gained no row because the fix was the program, not the lowering. | fixed |
| R47-09 | `bootstrap/karatc/src/main.krt` | `ty_of` put `arg` in the `i64` group. `krt_arg` answers a `krt_str`, so the C path has been emitting `int64_t path = krt_arg(0)` since the builtin landed; `gcc` reported it the moment the direct backend could compile the compiler. A real defect in the compiler, found by a *different* compiler compiling it. | fixed |
| R47-10 | `bootstrap/karatn.ps1` | 30/30 → 35/35: five checks on the new chain — `karat build` builds the reference `karatc`, stage 0 compiles `karatc` (over 32 KB of image), the C for a fixture and for its own source is byte-identical to the reference's, and `cc` on the second reproduces it. A gate that stops at "it compiled itself" cannot see a compiler that is wrong about everything else. | fixed |
| R47-11 | `tests/native/n21-args5`, `n22-compound` | Two fixtures for two lowerings, expectations written from the spec before the tool ran. The `seven` function reads its stack half twice (a wrong slot shows up as a wrong sum, not as luck) and one call's later arguments are themselves calls. 20/20 → 22/22 over **105,472 B**. | fixed |
| R47-12 | `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS`, `12 § 7.3`, `12 § 8.9`, `12 § 8.11` | Same-change measurements: 13,303 lines of tool, 42 files / 70,473 tokens / 539 items / 412 functions / 6,080 statements, stage 0 205,824 B, the karatn fixpoint 246,272 B, 35/35, 22/22 over 105,472 B, `karatn` 3,902 lines, `karatc` 2,419 lines, `stage1.c` 90,734 B, `krt_runtime.h` 937 lines. `12 § 7.3` had also still said 799 lines for the header — a count that moved in v0.25 and was not followed. | fixed |
## Pass 48 — the trap, and a comment that was right while its byte was wrong

| id | where | what | disposition |
|---|---|---|---|
| R48-01 | `12 § 8.11` | The section named a deviation and then lived with it: an image `karatn` wrote exited 70 for an index off the end and printed nothing, and `a[i] = v` did not check at all. Both are closed, and the section now states the mechanism (a frame-assembled line, the shared decimal printer, one `WriteFile` per stretch) instead of an apology. | fixed |
| R48-02 | `bootstrap/karatn/src/main.krt` | `emit_koob`: the message cannot be a constant, because `karatn`'s literals index the *source it is reading*. The line is built at run time from three stretches of byte stores, printed by `LBL_KPUT` for the numbers, and exits 70 — the interpreter's words, the interpreter's status. | fixed |
| R48-03 | `bootstrap/karatn/src/main.krt` | `emit_kichk` + `store_check`: `a[i] = v` and `a[i] op= v` compare the index against the object's length word **unsigned**, so `-1` fails the same test as `len`, and one routine serves every store site (each site would otherwise need its own pair of labels). | fixed |
| R48-04 | `bootstrap/karatn/src/main.krt` | `emit_kput_i64` loaded the stream from `rax` while its comment said `rdx` — `mov [rbp-24], rdx` had been encoded with register field 0. Nothing noticed because every caller held the same handle in both registers; the trap printer is the first that does not. Encoded as documented, and the story is in the comment so the next reader knows the comment was not the wrong half. | fixed |
| R48-05 | `bootstrap/karatn/src/main.krt` | The trap routine is entered by `call` from a store and by `jmp` from the check, which arrive at different stack alignments; it opens with its own `and rsp, -16`. Alignment was found by a crash, not by a review. | fixed |
| R48-06 | `bootstrap/karatn.ps1` | 35/35 → 37/37: one program, three engines (`karat run`, stage 0, stage 1), one expected line and exit 70 each; then the same for `set_byte` at index 9 of four bytes. The lines were written down from the interpreter before the check ran. | fixed |
| R48-07 | `12 § 8.11` | Reads are still unchecked, and now stated as a decision with its reason: this compiler's parser reads the terminator at `byte_at(src, len(src))`, which a checked read refuses. The next step is len-guarding the parser, not a claim. | fixed |
| R48-08 | `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS`, `12 § 8.11` | Same-change measurements: 42 files / 71,315 tokens / 553 items / 418 functions / 6,151 statements, stage 0 211,968 B (direct) and 370,774 B (C route), the karatn fixpoint 258,048 B, `karatn` on `karatc` 166,400 B, `karat native karatc` and `stage1.c` unmoved at 140,288 B and 90,734 B, `karatn` 4,032 lines / 135 fn / 48 goals, 37/37. | fixed |

## Pass 49 — the read, and the one read that is not a check

| id | file | finding | disposition |
|---|---|---|---|
| R49-01 | `bootstrap/karatn/src/main.krt` | `index_read` emitted one load for two different reads. The language has two: `a[i]`, an obligation, and `byte_at(b, i)`, a question with an answer of 0 outside the buffer on both ends (`01 § 19`). The signature now carries which one it is emitting, and the two take different paths — a test for the first, a call to the total reader for the second. | fixed |
| R49-02 | `bootstrap/karatn/src/main.krt` | New `emit_kbat` (`LBL_BAT`): `rcx` = object, `rdx` = index, answer in `rax`, 0 for a negative index and for one at or past the length — the same answers `rt_byte_at` gives in `tools/karat/src/native.rs`, which is why the emitted reader mirrors that routine rather than inventing a shape. | fixed |
| R49-03 | `bootstrap/karatn/src/main.krt` | The checked read reuses `LBL_OOB`, so a read off the end prints the interpreter's sentence and exits 70 with no second printer; `rcx` carries the index and `rdx` the length into it, which is exactly the state the tested branch is already in. | fixed |
| R49-04 | `bootstrap/karatn.ps1` | 37/37 → 39/39: a read at 3 of a `zeros(3)` prints the interpreter's line and exits 70 from an image, *after* the line before it printed (so the check is a trap and not a rejected program), and `byte_at("abc", 0/3/-2)` prints `97 0 0` from the interpreter and from an image. Written down before the run. | fixed |
| R49-05 | `bootstrap/karatn.ps1` | The stdin form used `Start-Process -RedirectStandardInput`, which deadlocks when the child's image stops fitting the pipe buffer; the image grew and the harness began reporting 120-second timeouts for compiles that finish in 0.85 s when given a filename. `cmd /c … < src > image 2> err` replaces it. A harness that fails under its own success is a harness bug. | fixed |
| R49-06 | `bootstrap/karatn/src/main.krt` | A call whose argument list contains a constant (`x_mov(S, C, R_CX, R_AX)`) inside `index_read` desynchronized the parser: the body parsed, the *next* item failed with `cannot parse near byte N (check 21)`, and both the C-built and the direct-built compiler failed at the same byte, which is how we know it is the front end and not one backend's codegen. Rewritten as raw byte triples (`48 89 C1`, `48 3B CA`), which the emitter does everywhere; the cause is in `00 § Open` rather than guessed at here. | moved |
| R49-07 | `12 § 8.11` | "Reads are still unchecked" is replaced by what is true: reads are checked, `byte_at` is the one read that is not, and the reason is the specification rather than the backend. | fixed |
| R49-08 | `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS`, `12 § 8.11` | Same-change measurements: 42 files / 71,645 tokens / 556 items / 419 functions / 6,183 statements, stage 0 214,016 B (direct) and 372,359 B (C route), the karatn fixpoint 264,704 B, `karatn` on `karatc` 167,936 B, `karat native karatc` and `stage1.c` unmoved at 140,288 B and 90,734 B, `karatn` 4,078 lines / 136 fn / 48 goals, 39/39. | fixed |
## Pass 50 — `+` is two operators

| id | file | finding | disposition |
|---|---|---|---|
| R50-01 | `bootstrap/karatn/src/main.krt` | A probe of `let s = a + b;` on two strings printed from `karat run` and died with `0xC0000005` in an image `karatn` wrote. The backend had one `+` — `add rax, rdx` — and on two objects that is the sum of two pointers, so the "length" of the result was an address and the first `{}` that wrote it handed `WriteFile` a garbage count. Nothing in the gate covered `+` on strings, which is why a language feature could be missing for four versions without a red check. | fixed |
| R50-02 | `bootstrap/karatn/src/main.krt` | New `emit_kcat` (`LBL_CAT`, labels 65–68): `rcx`/`rdx` are the two objects, the sum is `8 + n1 + n2 + 1` bytes from `VirtualAlloc`, the count word is written, the two byte ranges are copied in order, and the NUL past the end is written explicitly. Built from the same instructions `emit_ksubstr` uses, because a routine that mirrors one already in the image is a routine that can be read against it. | fixed |
| R50-03 | `bootstrap/karatn/src/main.krt` | `expr_sum` decides once per chain: the left side's kind comes from `expr_is_str` at the start of the chain, each right operand is asked the same question, and two strings meet through `+` as a concatenation while `-` and every numeric `+` stay arithmetic. No new state: `sym_str` already holds the bit, because `{}` needs it to choose between `LBL_KPUT` and `LBL_WSTR`. | fixed |
| R50-04 | `bootstrap/karatn.ps1` | 39/39 → 41/41: one program with a literal pair, a three-term chain, an empty string and `arg(0) + "/" + arg(1)` must print the same two lines from stage 0, from stage 1 and from the interpreter. The expected text was written down from the interpreter before the check ran, and the interpreter's line is a check of its own — three engines, one answer. | fixed |
| R50-05 | `12 § 8.11` | The new subsection says what the hole was, why one routine plus one decision is the whole fix, and — the part worth keeping — that the compiler did not lack a type system, it lacked using the one bit it had at the second place that needed it. The "still not self-hosted" list is unchanged and still true: no warnings, no separate compilation, no linker of its own, no type pass. | fixed |
| R50-06 | `00 § Canonical numbers`, `CHANGELOG`, `README`, `AGENTS`, `12 § 8.11` | Same-change measurements: 42 files / 72,687 tokens / 562 items / 420 functions / 6,282 statements, stage 0 222,720 B (direct, 218,754 B of x86-64) and 376,564 B (C route), the karatn fixpoint 275,968 B, `karatn` on `karatc` 167,936 B, `karat native karatc` and `stage1.c` unmoved at 140,288 B and 90,734 B, `karatn` 4,196 lines / 137 fn / 48 goals, 41/41. | fixed |
## Pass 51 — the wrong answer, and the question that had two meanings

| id | file | finding | disposition |
|---|---|---|---|
| R51-01 | `bootstrap/karatn/src/main.krt` | `a == b` on two strings compared the two pointers: the same text spelled twice answered `false` in an image and `true` in the interpreter. A wrong number is worse than a crash — it compiles, it runs, it exits 0. New `emit_kseq` (`LBL_SEQ`): length words first, then the bytes, `!=` flips the answer. | fixed |
| R51-02 | `bootstrap/karatn/src/main.krt` | `expr_is_str` was answering two questions with one name: *is this operand a string?* (what an operator needs) and *is this whole expression a string?* (what `{}` needs). `println!("{}", a == b)` took the first answer and printed a number with the string writer. Split into `operand_is_str` and `expr_is_str`; the second also looks at the operator after the identifier. | fixed |
| R51-03 | `bootstrap/karatn/src/main.krt` | Marking a `str` parameter in `params` — so `x + "!"` concatenates inside the callee — broke the self-compile in three different forms: stage 0 built, stage 0 compiled its own source, and the resulting compiler crashed on every input including `empty.krt`. Unmarked again, with the experiment written down in `00 § Open` rather than a workaround left in the code. | moved |
| R51-04 | `bootstrap/karatn.ps1` | 41/41 → 45/45: four comparisons folded into the single number `1101` and read back from stage 0, stage 1 and the interpreter. The folding is deliberate — `{}` prints `true` in the interpreter and `1` in an image (`00 § Open`), so the check compares the decision, not its spelling. | fixed |
| R51-05 | `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README`, `AGENTS` | Same-change measurements: 42 files / 73,250 tokens / 573 items / 424 functions / 6,335 statements, stage 0 226,816 B (direct, 223,099 B of x86-64) and 378,637 B (C route), the karatn fixpoint 281,088 B, `karatn` on `karatc` 167,936 B, `karat native karatc` and `stage1.c` unmoved at 140,288 B and 90,734 B, `karatn` 4,281 lines / 139 fn / 48 goals, 45/45. | fixed |
## Pass 52 — the read that the table answered wrong, in the function after the one that set it

| id | file | finding | disposition |
|---|---|---|---|
| R52-01 | `bootstrap/karatn/src/main.krt` | `s[i]` on a `str` lowered to an eight-byte load: correct for an element of a `[i64]`, wrong for a byte of a string, so `println!("{}", s[0])` printed a pointer. New 24-byte branch in `index_read` (`chk == 2`): park the index in `r9`, `call LBL_ICHK` with the index where a store puts it, `call LBL_SUBSTR` on `[rdx, rdx+1)`. | fixed |
| R52-02 | `bootstrap/karatn/src/main.krt` | The branch broke the compiler that compiles the compiler: stage 0 built `bootstrap/karatc` as 168,448 B (from 167,936) and the product trapped at run time with `error[E-0700]: index 5776 is out of bounds for length 5776`, its C output stopping after 273 B. | diagnosed |
| R52-03 | `bootstrap/karatn/src/main.krt` | Refusing the read by name instead of lowering it (`S[S_ERR] = 45`) made the compiler report the site: `cannot parse near byte 13779`, `bootstrap/karatc/src/main.krt:490`, where the object is the *array* parameter `S` in `fn struct_index(src: str, S: [i64], name: str)`. | diagnosed |
| R52-04 | `bootstrap/karatn/src/main.krt` | A trace at the dispatch (`eprintln!` with the identifier) named the slot and the table: `str index [S] … (slot 1)`, three symbols in the function (`src`, `S`, `name`), kind words `0 1`. The cause: `S[S_NSYM] = 0` at the top of each function, but the kind words were never cleared, so slot 1 read the kind slot 1 of the previous function — `fn out_line(S: [i64], s: str)`. `sym_add` now writes `KIND_UNKNOWN` into the slot it hands out. | fixed |
| R52-05 | `bootstrap/karatn/src/main.krt` | The one-bit "is it a `str`" table became a kind: `KIND_UNKNOWN`, `KIND_STR`, `KIND_ARR` (`zeros(n)`, `bytes(n)`, new `let_is_arr`). A bit cannot answer the question `s[i]` asks — element of a `[i64]`, or byte of a string? | fixed |
| R52-06 | `bootstrap/karatn.ps1` | 43/43 → 45/45: the string index from stage 0, stage 1 and the interpreter (`a d 1`, then a loop that rebuilds `"abcdef"` and prints `same 6`), and `s[3]` on `"abc"` printing the interpreter's `E-0700` line with exit 70. The comparison is folded into a number, as in section 10, because `{}` prints `true` in the interpreter and `1` in an image (`00 § Open`). | fixed |
| R52-07 | `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README`, `AGENTS` | Same-change measurements: 42 files / 73,637 tokens / 573 items / 424 functions / 6,373 statements, stage 0 229,888 B (direct, 225,850 B of x86-64, 141 fn, 76 strings), C route 379,655 B, the karatn fixpoint 284,672 B, `karatc` 167,936 B and `stage1.c` 90,734 B unmoved, `main.krt` 4,351 lines, 45/45. | fixed |
| R52-08 | `bootstrap/karatn/src/main.krt` | The kind names were used at the top of the file and declared 1,800 lines below it: the compiler reads its own source in one pass, so stage 0 refused it at `cannot parse near byte 14075 (check 21)`, and the fixpoint came back as `0 B` with `stage1` not a valid image. `KIND_UNKNOWN`, `KIND_STR` and `KIND_ARR` moved up with the other constants; nothing else changed and the fixpoint returned on the first run. | fixed |

## Pass 53 — the goal, and the rule that keeps it from becoming a brochure

| id | file | finding | disposition |
|---|---|---|---|
| R53-01 | `docs/00-task.md § Mission` | Two constraints (versatility, resources) and no statement of what workload decides the work. AI compute added as the third, with the pointer to the section that makes it checkable, and a paragraph saying it reorders work rather than changing its kind. | fixed |
| R53-02 | `docs/00-task.md § AI compute` | New section: the goal in one sentence, five claims A1–A5 each with what it buys and where it stands (*partly real* / *design only* / *nothing*), a device-class table whose missing column is filled in for CPU, GPU, NPU and TPU, the rule that a class is claimed only when a gate measures it here, and the five-part M10 exit criterion. | fixed |
| R53-03 | `docs/00-task.md § Milestones` | M10 added (16 weeks), the serial total corrected 100 → 116 weeks and "two years" → "two and a half years". Without that the new milestone would have been free. | fixed |
| R53-04 | `docs/00-task.md § Canonical numbers` | New `accelerator paths` row (1 measured, 0 claimed, with the fallback order and the empty accelerator tier stated). `accelerators` claims elsewhere cross-reference it rather than carrying their own numbers. | fixed |
| R53-05 | `docs/03-targets.md § 5.1` | New subsection: the four processor classes as rungs of one call, what each rung requires of the compiler, and three places this design can honestly fail — the TPU rung is a bridge to a graph compiler and not an emitter, numerics are where a framework wins until the compiler learns the same tricks, and one device is not a portability claim. | fixed |
| R53-06 | `README.md`, `AGENTS.md`, `CHANGELOG.md` | The goal stated where a reader meets it first — README after the mission, AGENTS in the opening paragraph — with the implemented part named and the unimplemented part labelled, and the changelog entry that says no image changed. | fixed |

## Pass 54 — the type had been read and thrown away, and the table was the reason it was

| id | file | finding | disposition |
|---|---|---|---|
| R54-01 | `bootstrap/karatn/src/main.krt` | `params` skipped a parameter's type text: every value is 64 bits, so `x: str` and `x: i64` were the same number. Right for arithmetic, wrong for everything a string is — `fn f(x: str) -> str { x + "!" }` lowered as `add rax, rdx` on a pointer and an image crashed with `0xC0000005` while `karat run` printed `hi!`. | fixed |
| R54-02 | `bootstrap/karatn/src/main.krt` | The type is now read for one word: `KIND_STR` for `str`, `KIND_ARR` for `[i64]` and `bytes`, nothing for the numeric types, written with the same `sym_set_str` the `let` path uses. `x + "!"` becomes `emit_kcat`, `{}` prints the bytes, `s[0]` reads one byte as a string, `len(s)` counts, `xs[i]` stays an 8-byte element with its `E-0700` trap. **Superseded by R56-05: the `str` half is off.** | reverted |
| R54-03 | `docs/00-task.md § Open` | The item recorded "marking a parameter broke the self-compile in three forms, cause not known". The cause was not the marking: the slot number restarts at 0 in every function and the kind words were never cleared, so a parameter inherited the kind of the parameter in the same slot of the function above it — the defect v0.31 fixed in `sym_add` (R52-04). Item closed with that answer and the new measurements. **Reopened by R56-05 for the `str` half.** | moved |
| R54-04 | `bootstrap/karatn.ps1` | 45/45 → 47/47: one program whose functions take a `str` and a `[i64]` — `f(x: str) -> str { x + "!" }`, `g(xs: [i64], i: i64) -> i64 { xs[i] }`, and `s[0] == "h"` on a parameter — must print `hi! i 3` and `9 1` from stage 0, stage 1 and the interpreter. **Undone by R56-06: the gate holds the `[i64]` half.** | reverted |
| R54-05 | `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README`, `AGENTS` | Same-change measurements: stage 0 230,400 B (direct, 226,658 B of x86-64, 141 fn, 76 strings), the karatn fixpoint 285,696 B — 1,024 B larger than v0.33's predecessor, because the parameter kinds now reach the compiler's own code — `karatc` 167,936 B and its 2,044 B of C unmoved, `main.krt` 4,375 lines, 8,420 lines of Karat compiler, 47/47. | fixed |

## Pass 55 — speed as a requirement, and the trap that only worked through a call

| id | file | finding | disposition |
|---|---|---|---|
| R55-01 | `tools/karat/src/native.rs` | `+ - *` and unary `-` were `call rt_add`/`rt_sub`/`rt_mul`/`rt_neg`. Inlined to `mov`+`add`/`sub`/`imul`/`neg`, with the overflow check moved from the routine's `jo` to the site's `jo` and the same fault labels, messages and status 1. Four routines deleted. | fixed |
| R55-02 | `tools/karat/src/native.rs` | `a[i]`, `a[i] = v`, `byte_at`, `set_byte` were calls even though the check is two comparisons and the access is one addressing mode. Now inline: `mov`/`movzx`/`mov` with `[base + index*8 + 8]` and `[base + index + 8]`, the trap shared through `err_bounds`. `rt_index`, `rt_store`, `rt_byte_at`, `rt_set_byte` deleted; the 23 fixture images fell 335,360 → 309,760 B. | fixed |
| R55-03 | `tools/karat/src/native.rs` | Every left operand of every binary node was stored to a frame slot and loaded back, which is what `acc = acc + f(i)` was really spending. `leaf_ty`/`leaf_emit`: a name, literal, string or bool goes straight into the register the operator reads. `arith` 712 → 458 ms, and this is the pass that made R55-01 visible at all — the two together were 1,831 → 458 ms. | fixed |
| R55-04 | `tools/karat/src/native.rs` | **The defect this pass introduced and the fixtures caught**: the fault block was reached only through a `call`, so `sub rsp, 40` happened to align the stack; reached by a `jo` from inside a body it left `rsp` at 8 mod 16 and `n08-overflow`, `n11-limits`, `n13-traps` died with `0xC0000005` instead of printing the sentence. Fixed by aligning in the block (`and rsp, -16; sub rsp, 32`). Recorded as requirement O6 in `12 § 10.1`: a trap may be reached from any stack depth. | fixed |
| R55-05 | `bench/`, `tests/bench.ps1`, `bench/baseline.txt` | No measurement existed, so "faster" was unfalsifiable. Four kernels, both backends, the two engines' answers compared, minimum of N, 1.25 tolerance, `-Record`. First recording took the minimum of three and reported `calls` C at 126 ms; the same binary re-ran at 25 ms once the machine was quiet, so the recorded minimum is over five runs and the file says so. A baseline recorded on a loaded machine is a false ceiling. | fixed |
| R55-06 | `tests/native/n23-divmod` | The strength-reduced division had no table. 22 dividends × 18 divisors written as literals, 828 lines, recomputed with `BigInteger.Divide`, 0 disagreements; `tests/native.ps1` 22/22 → 23/23. | fixed |
| R55-07 | `docs/12-backend.md § 10` | New section: the two rules (a number is a measurement; an optimization that changes behaviour is a bug), O1–O7 with how each is checked, O8–O14 as specified requirements with their acceptance tests, the four measured ratios, the four ceilings, what is deliberately not required, and the fixed order in which a change to the section is made. | fixed |
| R55-08 | `docs/03-targets.md § 5.2` | The target document owed its own statement of speed: what each rung owes, against which compiler, and the rule that the direct backend's job is to be within reach and not to win — because its claim is correctness (`12 § 8.9`), and losing the fixpoint would cost more than losing 1.3× on a call-bound kernel. | fixed |
| R55-09 | `docs/00-task.md § Canonical numbers` | `gates` 9 → 10 (`tests/bench.ps1`); new `performance` row with the four ratios, the 1,831 → 458 ms pair and the ceilings; `direct backend` 22 → 23 fixtures, 105,472 → 309,760 B. | fixed |
| R55-10 | `docs/00-task.md § Canonical numbers` | The `documents` row claimed 5,495 lines for 13 files. Measured: 4,703 (`Get-Content docs/*.md \| Measure-Object -Line`). Corrected with the command written next to it, which is the rule this table already states — a measurement disagrees, the measurement wins. | fixed |
| R55-11 | `AGENTS.md`, `README.md`, `tests/README.md`, `CHANGELOG.md` | Ten gates instead of nine, the benchmark gate described where a contributor meets the list, and the v0.34 entry that names each requirement, the defect R55-04 found, and the ratios as recorded rather than as hoped. | fixed |

## Pass 56 — the allocator, and a marking that was right in a probe and wrong in a compiler

| id | file | finding | disposition |
|---|---|---|---|
| R56-01 | `bootstrap/karatn/src/main.krt` | Every string a karatn image built was its own `VirtualAlloc` — `substr`, `+`, `arg`, `read_file`, `zeros`, `bytes`, and the one-byte slice of `s[i]`. With `s[i]` reachable per character, `karatn` compiling `karatc` ran past twenty minutes at 13 s of user time: a program that spends its life inside a kernel call. One arena now serves them all: a single 256 MiB `VirtualAlloc` at first use, a bump pointer, and one `LBL_ALLOC` that every producing site calls. The compiler compiles the compiler in 0.1 s. | fixed |
| R56-02 | `bootstrap/karatn/src/main.krt` | The arena's three words live in the image's own writable data — the `.rdata` bytes before the first string object (`OBJ_BASE`) — which an earlier attempt had used with a *fixed* `VirtualAlloc` base address instead: Defender quarantined the images it produced (`Get-FileHash`, `copy` and `certutil` all refused them with `ERROR_VIRUS_INFECTED`), because a fixed-address executable allocation is what a shellcode loader looks like. The header lives in the image, the chunk is wherever the kernel puts it, and no image is flagged. | fixed |
| R56-03 | `bootstrap/karatn/src/main.krt` | A 64 MiB chunk was not enough and the failure was silent: `karatn`'s own `karatc` read its source into 50,283 B of C and died, where the C route's `karatc` wrote 90,734 B. The emitter allocates through `s[i]` and `+`, so a 150 KB source costs hundreds of megabytes. A full chunk now chains to a new 256 MiB chunk instead of falling back to one exact allocation per object; the result is 90,734 B on every run. | fixed |
| R56-04 | `bootstrap/karatn/src/main.krt` | Objects are carved on a 64-byte boundary and each carries a four-byte tail word just past its own last byte; the allocator reads the previous tail before handing out the next object and exits 77 if it is gone. The carving is what a fresh page used to give (at 16-byte carving the same `karatc` produced 0 B); the tail word is what turns "an access violation three allocations later" into a named fault. `zeros` and `bytes` clear their own memory now, because an arena hands back bytes someone else has used. | fixed |
| R56-05 | `bootstrap/karatn/src/main.krt` | R54-02 marked `str` parameters as well, and the marking is wrong at scale: with it on, the `karatn`-built `karatc` crashes on two of the twelve example crates, hangs on a third, and truncates at a different byte on repeated runs of the same input, while the `karat build`-built `karatc` compiles all twelve and six consecutive self-compiles are byte-identical with it off. An eight-function probe of `str` parameters prints the right lines either way, which is exactly why the probe could not have caught this. `params` still reads the word; `KIND_STR` is written only when `byte_at(src, w) == 1`, which is never. | reverted |
| R56-06 | `bootstrap/karatn.ps1` | R54-04's 47/47 rested on the `str` half. The gate now holds the half that ships — `g(xs: [i64], i: i64) -> i64 { xs[i] }` printing `9 4` from stage 0, stage 1 and the interpreter — and the number is 45/45 again. A gate that tests a feature the delivery does not ship is a gate that lies in the other direction. | fixed |
| R56-07 | `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README` | Same-change measurements: stage 0 252,416 B (direct, 248,795 B of x86-64, 142 fn, 76 strings), the karatn fixpoint 303,104 B byte-identical from stage 1 and stage 2, `karatc` 168,448 B with its 2,044 B of C unmoved and its own 90,734 B identical to the C route's on six consecutive runs, `main.krt` 4,611 lines, 45/45. The pass-54 rows that claim the marking shipped are marked superseded above rather than edited in place. | fixed |

## Pass 57 — one word, and the six lines that proved it

| id | file | finding | disposition |
|---|---|---|---|
| R57-01 | `bootstrap/karatn/src/main.krt` | `fn show(x: str) { println!("{}", x); } fn main() { show("hello"); }` printed `hello` from `karat run` and from `karat build`, and `5368717368` — the address of the argument's first byte — from the image `karatn` wrote. Every value is an `i64`, so the *only* place "is this a string" is answered in the direct backend is the kind table, and `params` was writing a kind for `[i64]` and `bytes` and nothing for `str`; `{}`, `x[i]` and `+` all read that table. The write is now unconditional for `str`. | fixed |
| R57-02 | `bootstrap/karatn/src/main.krt`, `bootstrap/karatn.ps1` | R56-05 turned the marking off because the `karatn`-built `karatc` failed on example crates with it on. The comparison was against a moving set and the wrong cause: with the marking off that `karatc` failed on four crates (gpu-kernel, gui-demo, net-service, physics) and with it on three (gpu-kernel, net-service, raytracer), so nothing was being fixed by leaving it off. The defect R57-01 names is inside `karatc`'s own `fail`, whose message printed as `karatc: line 2: 5368879664`. With the word written: gui-demo 6,054 B, physics 7,696 B and raytracer 9,854 B *match the `karat build`-built `karatc` byte for byte on stdout and stderr*, and the six crates that always worked stay identical. | fixed |
| R57-03 | `bootstrap/karatn.ps1` § 13 | R56-06 removed the `str` half of the probe because the delivery did not ship it. The delivery ships it now, and the probe holds the whole reading rather than one third of it: `say(x: str)` printing `{}` as text, `bang(x: str)` concatenating, `first(x: str)` slicing one byte, `g(xs: [i64], i: i64)` indexing an element — three engines, three lines, `9 4` / `param` / `hi! x`, 46/46. The check is a regression test for exactly the bug that was found, which is why it prints a *parameter* and not a literal. | fixed |
| R57-04 | `07` R56-05, `00 § Open`, `12 § 8.11`, `CHANGELOG`, `README` | R56-05's claim — "the marking is wrong at scale" — was a measurement of the absence of R57-01, and it is marked reverted rather than deleted. `00 § Open` becomes `Closed in v0.35` with the six-line reproducer and the two things that were *not* the cause (`karatc`'s `(void)();` for `push`, and the crash set that moved). Same-change numbers, none of which moved: stage 0 252,416 B, fixpoint 303,104 B byte-identical from stage 1 and stage 2, `karatc` 168,448 B, its C for its own source 90,734 B, 46/46. | fixed |
| R57-05 | `examples/gpu-kernel`, `examples/net-service` | Not a regression, and not closed: both are still outside the comparison because they take minutes *in the C route alone* — `karatc`'s emitter is quadratic in nesting depth (`b.net-service.c` was still growing at 720 KB after four minutes), so there is nothing to compare against yet. Filed as the next item rather than counted as agreement: nine of twelve crates are compared, and the three that are not are named. | open |

## Pass 58 — a compiler that reported errors and exited 0

| id | file | finding | disposition |
|---|---|---|---|
| R58-01 | `bootstrap/karatc/src/main.krt` | `karatc` printed `karatc: 52 error(s)` to stderr, wrote a `.c` with `(void)();` where an unlowerable statement had been and `int64_t d = ;` where an expression had been, and exited **0**. Every consumer of that status — `make`, a shell `&&`, this repository's own gates — read it as success. The unit is refused now: no `main` block, `karatc: N error(s) — no C written`, exit 65, the status `karatn` uses for a source it cannot lower. | fixed |
| R58-02 | `examples/*`, `bootstrap/*` | The errors were always there and were never counted, so the size of `karatc`'s subset was unknown. Measured with the refusal in place: `index` (2,311 B) and `bootstrap/karatc` (90,985 B) are written; accel, cli-demo, compute, gui-app, gui-demo, hello-os, http-demo, physics, raytracer and `bootstrap/lexer` are refused with every construct named (`::`, `&`, `push` and the other methods karatc does not lower, `cannot type this let`); `bootstrap/karatn` **traps at exit 70**, an out-of-bounds read inside `karatc` rather than a named refusal — filed below; gpu-kernel and net-service are minutes in either build. | recorded |
| R58-03 | `tests/agree.ps1` | The existing gates decode the compiler's *own* source, which is the one input both builds handle, so they cannot see a divergence between the two compilers at all. The new gate builds `karatc` both ways and runs both binaries over fifteen sources, requiring the same exit status, the same stdout bytes and the same stderr text: **14 checks, 0 failures** — 2 written, 10 refused identically, 2 too slow to compare. It is one line away from R57-01's defect. | fixed |
| R58-04 | `CHANGELOG` v0.35, `00 § Open`, `tests/README` | v0.35 claimed nine crates were "byte-identical" between the two builds. They were — and the bytes were C with `(void)();` holes, which neither build should have emitted. The row is corrected rather than deleted: agreement is a property of the two compilers, and the note now says so in the place where the claim was made. | corrected |
| R58-05 | `bootstrap/karatc` | **Closed in v0.37** (R59-01, R59-02). Reproduced here as it stood: `karatc bootstrap/karatn/src/main.krt` exits 70 with the `E-0700` line instead of a named refusal — an index past the end of one of its own tables while lowering the other bootstrap compiler. Both builds of `karatc` do it identically, so it is a defect in the source, not in either backend. It is the first thing to fix in the subset work: a compiler that cannot read its sibling is a compiler whose tables are one size too small. | superseded by R59-01/R59-02 |

## Pass 59 — two compilers, each compiling the other

| id | file | finding | disposition |
|---|---|---|---|
| R59-01 | `bootstrap/karatc/src/main.krt` (`push_tok`) | R58-05's `E-0700` was three lines of table size, and the first is the one that made the rest unreadable: `T` held 24,576 tokens and `push_tok` **stopped storing at the cap, counted a silent error, and returned** — no sentence, no status, no EOF token — so the parser walked one token past the table and the trap came from `tk_k`. `bootstrap/karatn`'s source is 32,660 tokens, so a quarter of it was never lexed and every later diagnostic was about the missing quarter. Cap 65,536, overflow prints `karatc: more than 65,536 tokens in one file` and exits 65. | fixed |
| R59-02 | same (`node`) | The second is the same shape and worse: `N` held 32,768 nodes and `node()` **returned 0** — a node that does not exist — and kept parsing. The two `let`s at the end of `karatn`'s source reported `cannot type this let` because their initialisers had been built from node 0. 131,072 now, same sentence on overflow. | fixed |
| R59-03 | same (`const`) | `const CC_B = 130;` did not parse: `karatc` required `: type` on every constant and never used that type. `const_ty_of` reads the literal instead — `K_FLOAT` → `TY_F64`, `K_STR` → `TY_STR`, `true`/`false` → `TY_BOOL`, everything else `TY_I64`. | fixed |
| R59-04 | same (`prec_of`) | the five bitwise operators were absent from the precedence table, so a bitwise expression in a condition was two errors and a statement. Added at Rust's precedence, or-and-xor below the shifts, with every level doubled so the next insertion does not renumber the others. The emitter needed nothing: `emit_bin`'s fallback prints the operator and the enclosing parentheses keep the meaning. | fixed |
| R59-05 | same (`TY_BYTES`, `krt_builtin_p`) | `bytes` had no type code (`m: bytes` was `struct S_` + garbage), no `krt_bytes_new`, no `len` and no `write_bytes`; `TY_BYTES = 7`, below the aggregate ranges, and the three are lowered. Behind them a general hole: every free function the runtime provides was emitted as `fn_<name>`, which `cc` reports as "implicit declaration, did you mean `krt_<name>`". `krt_builtin_p` is the list, and `emit_call`'s fallback follows it. | fixed |
| R59-06 | `tests/agree.ps1` | The gate compared the two builds on their *output text* only. Three lines of "ladder" now close the loop: `karatc` writes C for `karatn`, `cc -O2` builds it, and the binary it built must write the same **303,104 B** image as the native `karatn`. 19 checks, 0 failures — 3 within the subset, 12 refused by name, 0 too slow, because the error cap turned the two slow crates into early refusals. | fixed |
| R59-07 | `bootstrap/karatc`, `bootstrap/karatn` | Each compiler now reads the other's source: `karatc` → 156,070 B of C for `karatn`, `karatn` → 95,478 B of C for `karatc`, and both fixpoints hold (`stage2.c == stage1.c`, FNV-1a `981B1AB0E4359A36`). The Rust backend is now needed only to build the *first* `karatc`. | recorded |
## Pass 60 — the compiler the direct backend built, and an exit code with nothing behind it

The ladder (`bootstrap/ladder.ps1`) is the first gate that builds a compiler with a compiler that a
compiler built, and its last rung found a defect that every earlier gate was shaped to miss.

| id | file | finding | disposition |
|---|---|---|---|
| R60-01 | `bootstrap/karatn` (image of `bootstrap/karatc`) | `karatn` compiles `karatc` to 179,200 B of machine code, byte for byte what the native `karatn` writes for the same source. That binary compiles `karatn`'s own source to **the same 156,070 B of C** the C-route `karatc` writes, and then exits `0xC0000005`. Roughly one run in three it instead dies partway through the output, at a different byte every time (25,138 / 34,695 / 39,098 / 43,751 / 46,xxx / 77,238 / 80,126 / 97,825 seen), and under `gdb` it exits normally. So the wrong answer is not in the text — the text is right — it is a write that lands somewhere the process is allowed to write while a debugger holds it and is not allowed to write otherwise, or a stack that grows differently once `stdout` is a file. | open; recorded in `tests/agree.ps1` and `bootstrap/ladder.ps1` as a known defect, measured on every run |
| R60-02 | `tests/agree.ps1` | The gate had two answers — pass or fail — and R60-01 needs three: the C route is right, the direct route is wrong in a *specific* way, and the gate should say so without either hiding it or crying wolf on every run. A `$known` table keyed by crate name keeps the recorded shape of a known defect; a row that drifts from it turns red, which is how the entry gets closed instead of forgotten. Counts, as printed by the run that wrote this line: `19 check(s), 0 failure(s) … 0 known defect(s) reproduced` — this run the intermittent half did not happen, and the row passed outright. | fixed |
| R60-03 | `bootstrap/ladder.ps1` | Six rungs, five of them claims: 346,168 B `karatc` → 156,070 B C → `cc -O2` → 343,076 B `karatn2` → 303,104 B image → the same 303,104 B from the compiler that image is → 179,200 B `karatc` as machine code. That is one C compile for the whole chain, and Rust appears in it exactly once, at rung 0. | recorded |
## Pass 61 — one byte of ModRM, and the arena that re-initialised itself every time

R60-01 was reproducible in a way that mattered: the same instruction, the same address, every run.
Finding that took a Python script rather than a debugger, and what it printed named the bug.

| id | file | finding | disposition |
|---|---|---|---|
| R61-01 | `bootstrap/karatn/src/main.krt` (`emit_kalloc`, the init rung) | The arena header's three words live at the front of the image's `.rdata`, and `LBL_ALLOC_INIT` writes them as `mov [rcx+8], rax`, `mov [rcx+16], rdx`, `mov dword [rcx], magic`. The third was written `C7 00` — ModRM `00`, which is `[rax]`, not `[rcx]`; `[rcx]` is `01`. So the magic word landed in the first four bytes of the *chunk*, the header never carried it, and every single allocation took the init rung: one `VirtualAlloc` of 256 MiB, leaked, per string. `karatc` builds a string per identifier and per token while it emits, so it ran the commit charge out and then wrote through the null the allocator finally returned — `rip=0x140001B3B write addr=0x0`, the same two numbers every run. `karatn` never hit it because it builds its output in one `bytes` buffer and allocates far less. | fixed |
| R61-02 | same (`LBL_ALLOC_SLOW`) | The slow path asked the kernel for exactly the object and returned whatever came back, including 0, which is how an exhausted address space turned into a wild write three frames away. Now a failed `VirtualAlloc` there exits **70** — the same code an index past the end of an array exits with, because it is the same fault: a program that ran out of the thing it was counting on. | fixed |
| R61-03 | `bootstrap/ladder.ps1` | Rung 5b is a hard claim again instead of a recorded defect: the 179,200 B `karatc` that `karatn` built writes the same **156,358 B** of C for `karatn`'s source as the C-route `karatc`. The ladder is 6/6 with nothing in the known-defect table, and `tests/agree.ps1` is 19 checks / 0 failures / 0 known. | recorded |

How it was found, in one paragraph, because it will be the method next time: `gdb` exited normally,
`WER` logged nothing, and the crash moved when `stdout` changed shape. A `ctypes` script in Python
called `CreateProcessW` with `DEBUG_ONLY_THIS_PROCESS`, redirected the child's `stdout` to a file
handle so the environment matched, and on the first-chance `0xC0000005` printed
`ExceptionAddress`, the access type, the faulting address, and — through `GetThreadContext` and
`ReadProcessMemory` — five words of the faulting frame plus the arena header. The frame said
`srcLen=95 from=91 to=92 dst=0`: a seventeen-byte allocation had failed. The header said
`magic=0x2CDF0` — the *file's* first word, not the magic — while `used` and `limit` were live
pointers into a 256 MiB chunk. That combination is only possible if the magic was written somewhere
else, and the disassembler showed exactly where.


## Pass 62 — a word is a kind, and a scan is a parser

The last item in `00 § Open` of the "the two engines disagree" species, and the first one where the
item itself was half wrong. Two bugs underneath it, both of them a scanner that stopped too late.

| id | file | finding | disposition |
|---|---|---|---|
| R62-01 | `bootstrap/karatn/src/main.krt` (`KIND_BOOL`, `emit_kbool`, `stmt_print`) | `println!("{}", a == b)` printed `true` from `karat run` and `1` from an image. An image has one value width and one printer for numbers, and the kind table had no word for a boolean. There is a third kind now, and a routine `LBL_KBOOL` that builds the four or five bytes at `[rbp-64]` and writes them: no string object, no fixup, one `WriteFile`, the same shape as the trap printer. | fixed |
| R62-02 | same (`expr_is_bool`, `cmp_is_bool`) | Knowing a boolean when it is printed, where a scanner can see it, has four sources — the literals and `!x`; the kind a `let` recorded; a function declared `-> bool`; a comparison at the piece's own bracket depth. The first three are recorded, the fourth is scanned. `<<` and `>>` are excluded, because a shift answers a number. | fixed |
| R62-03 | same (`ret_kind`, `fn_ret_bool`, `S_FN`) | `S_FN`'s fourth word was "returns a `str`", a boolean; `bigger(b, a)` printed `1` because of it. It holds `1` for `str`, `2` for `bool`, `0` otherwise, `ret_kind` reads the declaration and `fn_ret_bool` asks the table. One word, two questions, and the second one did not exist until the printer needed it. | fixed |
| R62-04 | same (`cmp_is_bool`) | The scan stopped at the comma and the closing bracket and **not** at `;`, so `let a = 3;` read on into `let ok = a < 5;`, found `<`, and marked `a` a boolean: `println!("{} {}", a + b, ok)` printed `true true` where the interpreter printed `10 true`, and a program with no boolean in it at all was wrong. Two probes, differing only by the presence of a boolean `let`, put the boundary in one minute. | fixed |
| R62-05 | same (`expr_term`) | `0x` was a literal this compiler could not read: `expr_term` took the leading `0` as a complete number and refused the `x`. The new printer writes `t32(S, C, 0x65757274)`, so `karatn` refused its own source with `cannot parse near byte 67592 (check 61)` and the fixpoint came back as `0 B`. `01 § 3` has radix prefixes, `karatc` has had them since v0.27 and the Rust lexer from the start; `expr_term` reads `0x`/`0X` now. | fixed |
| R62-06 | `bootstrap/karatn/examples/bool.krt`, `bootstrap/karatn.ps1` | New fixture and three checks: a name bound to a comparison, `!`, a call declared `-> bool` and a comparison written in the slot, printed from stage 0, stage 1 and stage 2 — the same 6,144 B image, the same 47 B of output, the expectation taken from `karat run` first. 46/46 → **49/49**. | fixed |
| R62-07 | `11 § 2`, `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README`, `AGENTS` | The rule stated where a program's behaviour is specified rather than only where it is implemented, and the numbers measured in the same change: 43 files / 77,937 tokens / 606 items / 435 functions / 6,803 statements, stage 0 263,168 B (native, 148 fn, 259,202 B of x86-64, 77 strings), the fixpoint 315,904 B, `karatc`'s C for `karatn` 162,960 B, `cc -O2` 345,801 B, `karatc` as machine code 179,200 B unmoved, `main.krt` 4,843 lines, 49/49. | fixed |

The lesson is R62-04, not R62-01. Adding a kind was mechanical; the part that was wrong for ten
minutes was a loop that read source text and decided when to stop, and it stopped where the author's
first test stopped rather than where the grammar stops. Any scan over source is a parser: it needs
the terminators of the construct it is scanning, or it will read the next statement and answer for it.

## Pass 63 — the item that was an item everywhere except in the first pass

The last Open item had a misleading name for twelve releases. Its evidence was correct and its
diagnosis was not, which is the most expensive kind of entry in a task file.

| id | file | finding | disposition |
|---|---|---|---|
| R63-01 | `bootstrap/karatn/src/main.krt` (`scan_fns`, `parse_const`) | `const R_CX = 1;` is declared 200 lines below `index_read`, and the first pass skipped every `const` line by jumping to its `;`. A constant was therefore usable only *after* its declaration, while every other item in this language is order-independent (`01 § 3`), and the failure surfaced as `cannot parse near byte N (check 21)` — `expr_prim`'s "no primary here" — because an unknown name in an argument list has nowhere else to go. `scan_fns` calls `parse_const` now, and `parse_const` refuses to append a name the first pass already entered. | fixed |
| R63-02 | `bootstrap/karatn/src/main.krt` (`index_read`) | The workaround that shipped in v0.27 — `tb(S, C, 72); tb(S, C, 137); tb(S, C, 193)` — is `tb(S, C, 192 + R_CX)` again: the constant by name, not its value. The emitted bytes are unchanged and the image is 512 B smaller, because the skip loop is gone. | fixed |
| R63-03 | `bootstrap/karatn/examples/consts.krt`, `bootstrap/karatn.ps1` | New fixture and three checks: `main` names `WIDE` before it is declared, uses `192 + WIDE` in an argument, and calls a function that names a third constant declared below everything — one image from three stages, `1 193` / `42`, taken from `karat run` first. 49/49 → **52/52**. | fixed |
| R63-04 | `12 § 8.11`, `00 § Open`, `CHANGELOG`, `README`, `AGENTS` | Same-change measurements: 44 files / 77,965 tokens / 610 items / 437 functions / 6,802 statements, stage 0 262,656 B (native, 148 fn, 258,993 B of x86-64, 77 strings), the fixpoint 315,904 B, `karatc`'s C for `karatn` 162,788 B, `cc -O2` 345,856 B, `karatc` as machine code 179,200 B unmoved, `main.krt` 4,847 lines, 52/52. | fixed |

The lesson is about the *entry*, not the code: "a constant in an argument list desynchronizes the
parser" was written by someone who had already found the workaround and described the symptom. The
half hour it took to close started with reproducing it — and the reproduction immediately named the
declaration order, because the offending name was declared 200 lines below its use and the file is
read once.

## Pass 64 — the compiler that could not compile a table

The question a user asks about `karatc` is not "does it reproduce itself" — gate 12 answers that —
but "can it compile my program". This pass is the first one that measured that on the programs in
`examples/` and let the answer set the work, rather than the other way round.

| id | file | finding | disposition |
|---|---|---|---|
| R64-01 | `bootstrap/karatc/src/main.krt` (`main`, `lex`, `line_file`) | One file was one unit, and every crate `examples/` holds says `use vendor/math` or `use vendor/cli`. The unit is now the command line: `karatc a.krt … root.krt`, `\n` between files, `FT` recording each file's first line, and a diagnostic that names `<path>: line N` rather than a line in a concatenation. | fixed |
| R64-02 | `bootstrap/karatc/src/main.krt` (`print_pfx`, `print_mangled_name`, `emit_call`) | One C namespace, several files, and two crates may each have a `pad_left` — the first multi-file attempt died on `redefinition of 'fn_pad_left'`. A name from a non-root file is emitted `f<k>_<name>`; the root keeps the bare name, so a one-file unit emits the same bytes as before and the fixpoint in `8.11` did not move. `FN` gained a fifth word (the file) and `emit_call` asks the *callee's* file, not the caller's. | fixed |
| R64-03 | `bootstrap/karatc/src/main.krt` (`print_i64`) | `fn print_i64(v: i64) { print!("{}", v); }` — a format slot with no argument. It printed nothing wherever the compiler meant to print a number, which is why `println!("  {RULE}")` in `cli-demo` produced five letters and why nobody had noticed: this compiler emits C and reports errors, and neither path had ever printed a number with it. Now a real digit loop, because a slot with no argument is not a printer. | fixed |
| R64-04 | `bootstrap/karatc/src/main.krt` (`fmt_stmt`, `fmt_spec`, `fmt_named`, `emit_named`) | The format string was `{}` and nothing else. `karat run` implements `{}`, `{name}`, `{:>8}`, `{:<12}`, `{:.3}`, `{x:>4}`, `{{` and `}}`, so every table in a demo printed as its own source text. All of it is implemented, in the interpreter's semantics, down to "a key of digits is that argument" and "a name is looked up in the symbol table, then in the constants, and a constant is spelled `C_`". | fixed |
| R64-05 | `bootstrap/karatc/src/main.krt` (`ND_CAST`) | `sum as f64 / count as f64` was emitted as two `int64_t` casts, so `{:.2}` printed `91.00` where the interpreter printed `91.89`, and `300 as u8` printed 300. A cast whose target is `f64` is `((double)(v))`; every other cast goes through the narrow type the *token* names (`ty_narrow`), because `ty_c` has already collapsed `u8` to `int64_t`. | fixed |
| R64-06 | `bootstrap/karatc/src/main.krt` (`emit` for `ND_IF`) | `(c) ? (a) : (b)` printed one parenthesis too many, and `cc` said `expected ';' before ')'` at the end of `fn_classify`. Found by compiling a demo rather than by reading the emitter, which is the argument for gate 13 existing. | fixed |
| R64-07 | `bootstrap/karatc/src/main.krt` (`emit_method`, `ty_of`) | `words.join(" -> ")` was typed `TY_UNK` and emitted through `krt_put_i64`, so `cc` warned "makes integer from pointer"; `is_prime(n).to_string()` on a `bool` went through `krt_i64_str` and printed `1`/`0` where the interpreter printed `true`/`false`. `join`, `to_fixed` and `parse` are typed and lowered, and `to_string` picks its helper from the receiver's type. | fixed |
| R64-08 | `bootstrap/karatn/src/main.krt` (`expr_term`), `12 § 8.19` | `karatn` accepted `*` and `/` and stopped, so `print_i64`'s `v % 10` made `karatc`'s whole source unparseable in the compiler that must compile it: `cannot parse near byte 68994 (check 0)`. `%` is the same `idiv` plus `mov rax, rdx`. Two `if`-expressions in `karatc` became statements, and the deviation is written down: `if` is a value everywhere except in `karatn`'s subset. | fixed |
| R64-09 | `bootstrap/subset.ps1` (new), `AGENTS.md`, `00 § Canonical numbers` | The subset was a claim in prose. Gate 13 assembles a unit per crate, compiles it with `karatc`, links it with `cc`, runs it, and compares with `karat run` — same exit status and the same stdout with wall-clock numbers masked — and asserts that every crate *not* in its table is still refused. 2/2 compiled (`index`, `cli-demo`, 37 lines including every column), 10 refused by name. | fixed |
| R64-10 | `12 § 8.13`–`8.19`, `CHANGELOG`, `README`, `AGENTS`, `00 § Canonical numbers` | Same-change measurements: `karatc` 3,316 lines / 104 fn / 353 KB, its C for itself 325,281 B (`9B04E316039B9192`), for `karatn` 163,148 B; `karatn` 4,860 lines, 263,680 B, image 316,416 B, 52/52; ladder 6/6 with `karatc` as machine code at 216,576 B writing the same 163,148 B; diff 44 files / 82,476 tokens, shape 633 items, census 450 functions / 7,238 statements, check 20 crates / 22 files / 446 functions / 253 goals. | fixed |

The lesson is R64-03, and it is the oldest one in this log wearing a new coat: **a test that only
asks whether the compiler reproduces itself cannot see what the compiler prints**. `print_i64` was
wrong for as long as it existed, through every fixpoint gate, because the emitted C was identical
either way — the compiler's own output was correct C that printed nothing. What found it was
compiling a program whose *output* someone had already written down.
## Pass 65 — two words the backend could not read

Pass 64 ended with "can it compile my program" and answered with two crates. This pass asked the
same question of the other ten and let the *first refusal line* order the work. Ten crates, four
distinct sentences, and the shortest one — ``the `c` backend has no layout for type `&Vec3` `` —
stood in front of `physics` and `http-demo`, the two crates that are the reason the language exists
at all (a three-body orbit and an HTTP request). A borrow is a `*` in the emitted C; that it was
missing is not interesting. What follows is.

| id | file | finding | disposition |
|---|---|---|---|
| R65-01 | `tools/karat/src/cgen.rs` (`Ty::Ref`, `Expr::Unary`, `Expr::Field`, `lvalue`, `ty`, `method`) | `&T` had no layout, no `->`, and no call-site rule. `Ty::Ref(Box<Ty>)` renders as `inner*` and zeros to `0`; `&x` on an lvalue is `&(lvalue)`, on a place already of type `&T` it is the value itself (no second `&`), and on a non-place parameter it opens a temporary. A field of a reference base is read with `->`, and a method on `&Struct` passes the address it already holds instead of `&(&v)`. | fixed |
| R65-02 | `tools/karat/src/cgen.rs` (`ptys`, `arg_for`, `call`, `method`) | The two ends of a call had never been introduced: a parameter declared `&T` receiving a value, and a parameter declared `T` receiving an address. `cc` said so — `expected 'struct S_Vec3 *', but argument 1 has type 'struct S_Vec3'` — on the first `physics` call site that passed `&b`. `arg_for` is the one place that bridges the two, and it needed a parameter type table (`ptys`, keyed `name` for a free function and `T::name` inside an `impl`), which the backend did not have because until now every parameter was a word. | fixed |
| R65-03 | `tools/karat/src/cgen.rs` (`elem_of`, `elems`, `index`, `store_index`, `for_loop`, `push`) | `[T]` meant `[i64]`: `bodies[i].m` was loaded as an eight-byte integer out of a 24-byte element. `elem_of` asks the `elems` table (what `push` taught the binding) and falls back to the declaration; a non-`i64` element reads through `krt_at` and writes through `krt_at_mut`, which carry the element size *and* the same `E-0700` sentence `krt_at`'s sibling emits. A proved index is still `((const T*)b.p)[i]` — the proof was never about the element width, and `12 § 8.7` says so. | fixed |
| R65-04 | `tools/karat/src/cgen.rs` (`push` as a statement, `arrlen`, `env`) | `push` had to be a statement, not an expression, because it invalidates a proof: the length the range analysis proved is not the length after the call. The lowering emits ``{ T tmp = v; krt_arr_push(&lv, &tmp, sizeof T); }`` and, in the same breath, removes the binding from `arrlen` and sets its range to TOP — **`push` revokes the length proof it invalidates**, which is why `physics` reports `index: 0 proved, 29 kept, 1 assumed` where it reported `5 proved` before. Deleting a check needs a proof; adding an element deletes one. | fixed |
| R65-05 | `tools/karat/src/cgen.rs` (`call`, `method`) | `abs` emitted `krt_abs`, the integer absolute value, on a `double`. `physics` prints `max |dE/E|` and printed `0`, because `abs(dE)/abs(e0)` was `(int64_t)0 / (int64_t)e0`. The builtin lowering sees rendered *strings* and no types, so nothing could have caught it there; `call` now asks the argument's type and emits `fabs` for `f64`. An interpreter that prints `1.46e-13` and a binary that prints `0` is the one failure mode `tests/agree.ps1` exists for and could not see, because both engines agreed the program was legal. | fixed |
| R65-06 | `tools/karat/src/cgen.rs` (`macro_call_slots`) | `println!()` with no arguments was refused with ``the first argument of a print macro must be a string literal``. A print with nothing to print is an empty line, and `physics` ends on one. | fixed |
| R65-07 | `tools/karat/src/cgen.rs` (`krt_str_split`, `Ty::Str` method table) | `str.split` had no lowering, which is the only thing standing between `http-demo` and a binary. `krt_str_split` matches Rust's `str::split` on both edges that a hand-written splitter gets wrong: a trailing separator yields a final empty segment, and an empty separator yields `len + 2` segments. `ty()` types it `Ty::Arr(Str)` so the result can be looped over and pushed. | fixed |
| R65-08 | `bootstrap/subset.ps1` | One table became three: 2 crates `karatc` compiles (unchanged), 2 the *Rust* backend now compiles and whose binaries print what `karat run` prints (`physics`, `http-demo`), and 8 refused by name with the reason. A gate that only lists refusals cannot report progress, and the closing line says `2/2 … 2/2 … 8 refused`. | fixed |
| R65-09 | `docs/07-review-log.md` (R64-10), `AGENTS.md`, `README.md`, `00 § Canonical numbers` | R64-10 recorded `stage1.c` as 325,281 B. It is not: with `karatc`'s source byte-identical at v0.40 and v0.41, `bootstrap/selfhost.ps1` reports **118,097 B** on both trees, which a deliberate revert-and-rebuild of `cgen.rs` confirmed. The number was carried forward without being re-measured, which is the failure this log exists to catch, so it is corrected here rather than quietly. v0.41's measurements: `tools/karat` 13,925 lines (`cgen.rs` 4,387); `stage1.c` 118,097 B (`9B04E316039B9192`), stage 2 327,390 B, 4/4; `karatn` 52/52; ladder 6/6 with `karatc` as machine code at 217,600 B writing the same 163,148 B; diff 82,476 tokens, shape 633 items, census 450 functions / 7,238 statements; proofs 8 crates / 110 comparisons; `physics` prints 20 lines from its binary and `http-demo` 33. | fixed |
| R65-10 | `tools/karat/src/cgen.rs`, `bootstrap/karatc/krt_runtime.h` | The runtime is generated (`build --emit-runtime`) and a gate fails if it drifts. `krt_arr` gained a third word and `krt_arr_push` and `krt_str_split` appeared, so the header grew to 41,549 B and every C-route binary grew with it (stage 2 327,390 B against 315,356 B). A generated file that a gate compares is the reason this was a one-command change and not a hunt. | fixed |

The lesson is R65-09, and it is about this log rather than about the compiler. **A number in a
delivery note that nobody re-ran is a rumour with a decimal point in it.** R64-10's `325,281` was
plausible — it was the size of *a* file in *a* fixpoint — and it survived one review because a
reviewer reads a table for consistency, not for truth. The same pass produced R65-05, where a
backend and an interpreter both said "legal" about a program that computed `0` instead of `1.46e-13`;
the number that was wrong there was printed on the terminal, and the number that was wrong here was
printed in a document, and only one of them was being compared against anything.

One method note, because it cost an hour: restoring `cgen.rs` with `Copy-Item` after a revert gives
the file an *older* timestamp, `cargo` decides the tree is fresh, and `cargo build --release -j4`
prints `Finished in 0.06s` and rebuilds nothing. Touch the file (`(Get-Item src\cgen.rs).LastWriteTime
= Get-Date`) before believing any measurement taken after a copy.
## Pass 66 — the window, in the binary

Pass 65 ended with seven crates compiling and four refusing, and the refusal at the front of the
queue was ``the `ui` crate is the window host's; `karat build` has no display``. That sentence was
true and it was the wrong sentence to accept: a language that can print an image but not open a
window has a demo, not a GUI. So this pass did the one thing the refusal named — it lowered `ui` in
the `c` backend — and most of what follows is what that cost in the places nobody was looking:
closures, static initialisation, and the order of two lines in the emitted C.

| id | file | finding | disposition |
|---|---|---|---|
| R66-01 | `tools/karat/src/cgen.rs` (`native_ty`, `native_field`, `ui_static`, `ui_method`, `Ty::c`) | The `ui` crate crosses the backend as four values and one handle: `Color{r,g,b}` and `Rect{x,y,w,h}` are C structs, `App` and `Canvas` are opaque pointers, `Exit` is an `int64_t`. `Ty::Ref` must *not* add a level for a handle type — `&mut Canvas` and `Canvas` are the same `krt_canvas*`, because the handle is already the address — and `Rect::new`, `Color::rgb`, `App::new`, `Exit::Close` are compound literals, not calls. `App::size` is refused by name: it returns a tuple, and a tuple has no layout (`12 § 4`). | fixed |
| R66-02 | `tools/karat/src/cgen.rs` (`deferred`, `on_draw`, `draw_count`, `protos`, `emit`) | `on_draw` takes a closure, and C has no nested functions. Two designs failed before the third worked: a registry keyed by the *address* of the closure AST node (the addresses moved, because `bodies()` cloned each function before walking it), and a pre-pass that emitted every closure up front (a C function definition cannot live inside another function's body, and the parameter aliases landed after a K&R parameter list). What ships emits the draw function **at the call site**, into a side buffer with the indentation reset to zero, and `protos()` emits one `static void krt_draw_K(krt_canvas*);` per closure — `draw_count(prog)` is the only thing that knows how many there are. | fixed |
| R66-03 | `tools/karat/src/cgen.rs` (`free_in_block`, `free_in_stmt`, `free_in_expr`, `caps`, `emit`) | A closure captures what it reads, and the backend had no notion of a free name. `free_in_*` walks the body collecting identifiers, `lookup` resolves each one in the **enclosing** frame while that frame is still open, and the result is `static <ty> krt_cap_N_<name>;` plus an assignment folded into the call — `(krt_cap_1_img = img, krt_cap_1_w = w, krt_app_on_draw(app, krt_draw_1))`. The capture block is spliced in at a `mark` taken before the bodies, because a `static` declared where the closure is *called* is declared after `main` assigns it. | fixed |
| R66-04 | `tools/karat/src/cgen.rs` (`elems`, capture typing) | `let mut img = [];` learns its element type from `push`, not from its declaration, so a captured `img` typed from the declaration is `i64*` and every `img[j]` in the draw function reads eight bytes of a 24-byte `Vec3`. The capture table prefers `elems` when it has an entry, and writes it into the slot as well, so the closure's own indexing agrees with the caller's. This is the single line that made `raytracer` compile *and* draw the right colours. | fixed |
| R66-05 | `tools/karat/src/cgen.rs` (`ty` for `Expr::Index`, `elem_of`) | The same bug one level down: `ty()` typed an index expression from the *declaration* of the base, so `[i64]` won over what `push` had taught. `elem_of` is the one authority now, and both the read and the store path ask it. | fixed |
| R66-06 | `tools/karat/src/cgen.rs` (`Expr::If` as a value) | `if` as an expression initialised its temporary with `= 0`, which is not a valid initialiser for a struct-typed value (`struct S_Vec3 v = 0;`). A struct temporary is now declared without an initialiser; every path assigns it before it is read, because that is what an `if/else` expression is. | fixed |
| R66-07 | `tools/karat/src/main.rs` (the `cc` line) | `-lgdi32 -luser32` must come **after** the source file. The linker resolves left to right and keeps only the libraries that still have unsatisfied symbols when it reaches them; placed before `-o`, every `__imp_*` in the emitted C is undefined and the build fails with 30 lines of linker noise that say nothing about order. | fixed |
| R66-08 | `tools/karat/src/main.rs`, `cgen.rs` (`entry`) | `fn main() -> Exit` is the shape a graphed program has, and the backend accepted only `-> ()`. It now returns `(int)fn_main();`, so the process exit status is `Exit::Close()`'s value. | fixed |
| R66-09 | `tools/karat/src/parse.rs` (`expr_bp`) | `->` as an implication operator inside a contract clause (`ens { a -> b }`) was not in the precedence table, so `karat check` on `hello-os` died at `expected ) found COM1` — a *contract* reported as a syntax error three lines away from where the parser actually stopped. `->` is `(1, 2)`, the loosest binary operator, and `hello-os` now checks. | fixed |
| R66-10 | `bootstrap/gui.ps1` (new, the fourteenth gate) | A feature nobody can run in CI is a claim, not a feature. Ten checks: `gui-demo` writes three PNGs from the binary and from `karat run`, all 1,170,653 B and byte-identical through `[Linq.Enumerable]::SequenceEqual`; `raytracer 240 135 3 ppm` prints 379,621 B from both; `--frames 3` without `--shot` exits 0; a real window opens, and its title is `Karat core runtime`. | fixed |
| R66-11 | `bootstrap/subset.ps1` | The table was dishonest. It listed `raytracer` and `gui-demo` as **refused**, with a reason this author wrote ("the window host lives in the evaluator") that the compiler never said. Both compile. The gate now prints 5 built (physics, http-demo, compute, raytracer, accel), 4 refused, and for each refusal the compiler's **own first line**, quoted — no gloss, no invented reason, because a gate that paraphrases the tool cannot notice when the tool's sentence changes. | fixed |
| R66-12 | `tests/proofs.ps1` | Two drawing crates entered section A and the audit hung: `--frames 2` does **not** make the window offscreen — `--shot` does (`ui.rs` branches on `shot_dir.is_some()` first) — so `karat run examples/gui-demo -- --frames 2` passed the flag as a *program* argument, opened a real window, and waited for a human. The fix is also the stronger test: `gui-demo` renders three frames into one directory from both engines (stdout naming them must match), and `raytracer` prints `96 54 1 ppm` from both, so the comparison is over 60,687 characters of image instead of over a blank frame. Two more first-attempt mistakes on the way: `-lgdi32 -luser32` had to join the `-ftrapv` link, and `ppm` alone is `arg(0)` — the width — which the interpreter refused with
`error: runtime: ppm is not an integer`. | fixed |

The lesson is R66-11, and it is not about code. The gate that reported `raytracer` as refused had
been green for four deliveries while stating something false, because its author wrote the reason
by hand instead of capturing the tool's. **A gate may quote the tool or it may say nothing; it may
not explain the tool.** The same pass produced R66-12, where the audit's own author passed a flag
that would have opened a window and blocked a CI run forever — a gate can be wrong in the direction
of "passes" and wrong in the direction of "hangs", and only one of those two is visible in a log.

## Pass 67 — the compiler written in Karat, drawing

Pass 66 lowered `ui` in the backend written in Rust, and said so in a table. The compiler written
in Karat refused the same crate with 28 errors — which is the honest shape of a self-hosting claim
that has stopped one layer short: the *language* had a window, the *toolchain* did not. This pass
closed it, and then the new ladder rung closed two older holes that nobody had noticed because
nothing had ever built that compiler with the other direct backend.

| id | file | finding | disposition |
|---|---|---|---|
| R67-01 | `bootstrap/karatc/src/main.krt` (`native_named`, `parse_ty`, `struct_index`, `ty_of`, `ty_c`) | The five runtime names needed a type code under `TY_STRUCT`, and the codes were the easy part: `TY_COLOR 8 … TY_EXIT 12`. The line that mattered was `ty_c`'s handle rule — `&mut Canvas` is `krt_canvas*`, not `krt_canvas**`, because a handle is already an address — the same rule R66-01 states for the Rust side, re-derived here because the two emitters share a language and not a type table. | fixed |
| R67-02 | `bootstrap/karatc/src/main.krt` (`primary`, `emit_native_new`, `native_static_ty`) | A constructor on a runtime type had no encoding that could not collide with a source struct's static call, so it is `-(100 + ty)`: negative, therefore outside every `1000 + n` and every function index. `Color::rgb` and `Rect::new` become C compound literals, `App::new` a call, `Exit::Close` the constant `0`. | fixed |
| R67-03 | `bootstrap/karatc/src/main.krt` (`native_method_ty`, `emit_native_method`, `emit_list_k`) | Twenty-one methods, one table. `line` takes five arguments and the runtime takes six — the width defaults to `1` — and `emit_list_k` is how a call site states the difference without inventing an overload. | fixed |
| R67-04 | `bootstrap/karatc/src/main.krt` (`scan_closures`, `cls_find`, `emit_closures`, `ND_CLOSURE`, `CLS`, `S_NCLS`) | `on_draw` is the one closure position this compiler lowers, and finding it does not need a parser: `|` `ident` `:` as a token triple marks a parameter list, the `{` that follows is the body, and the body is written after every function as `static void krt_draw_N(krt_canvas* canvas)`. A capture is *not* lowered — a second parameter is refused by name — which is a narrower claim than the Rust backend's file-scope slots and is written down as such (`12 § 8.24`). | fixed |
| R67-05 | `bootstrap/karatc/src/main.krt` (`primary`, the `::` branch) | The branch stored the **call node** `call_args()` returned where an argument list belonged, so every constructor and every static call carried a trailing `0`: `m_S_Stats_new(1, 2, 3, 0)`. It had been compiling, because `print_params` was wrong in the other direction — see R67-06 — and the two errors cancelled. | fixed |
| R67-06 | `bootstrap/karatc/src/main.krt` (`print_params`, `takes_self`) | Every `impl` function got a `struct S_* self` parameter, whether or not it declared a receiver, so `fn new()` was emitted with an argument nobody passes. `takes_self` reads the declaration (`self`, `&self`, `&mut self`) and the parameter list follows the source. Fixing either of R67-05/R67-06 alone produces `too few arguments` on every method — a pair of defects that is invisible until both are looked at. | fixed |
| R67-07 | `bootstrap/karatc/src/main.krt` (`uses_ui`, `compile`) | `#define KRT_UI 1` has to precede `#include "krt_runtime.h"`, or the emitted C is missing the window half of the runtime entirely and fails with thirty `implicit declaration` warnings `cc` is told to tolerate (`-w`) — a build that "succeeds" into a binary that does not draw. | fixed |
| R67-08 | `tools/karat/src/main.rs` (`native`, the `ui` refusal) | The check was `text.contains("use ui") \|\| text.contains("ui::")`. This delivery's own compiler source contains the sentence "`use ui::{…}` is …" in a **comment**, so `karat native bootstrap/karatc` — a rung of the ladder since v0.24 — began refusing the compiler for documenting the module it now lowers. The test is on the token stream (`lex::lex`, `id("ui")` followed by `::` or `;`), because a comment is not an import and a substring is not a token. | fixed |
| R67-09 | `tools/karat/src/native.rs` (`expr` binary, `ty_of`, `rt_cat`) | `karat native` answered ``the operator `+` on `str` `` while `karatn` had lowered it since v0.36, so the two paths that both call themselves *direct* disagreed about an operator — and `karatc` has said `src = src + one` since v0.41, which is why the ladder's rung 0b found it. `rt_cat` allocates one object of the summed length and copies both bodies; `ty_of`'s `+` arm returns `Str` when both sides are text, without which a format slot printed the new object's address (`122880000`) where the evaluator printed `karat`. | fixed |
| R67-10 | `tests/native/n24-cat` (new fixture) | The operator needs an expectation of its own: two empty strings, a three-term chain, `==` on the result, 40 concatenations in a loop (the shape the compiler's reader has), and two `len`s that would be wrong if the length word were either half. Written from the language before either engine ran, `24/24`. | fixed |
| R67-11 | `bootstrap/ladder.ps1` (rung 0b) | The ladder had exactly one rung that used Rust's **direct** backend and no rung that *checked* it: `karat native bootstrap/karatc` now builds the compiler as 206,336 B of machine code with no C in the path, and that compiler must write the same 163,148 B of C for `karatn` as the C-route one. It is the only check in the repository that a third independent build of `karatc` agrees with the other two, and it is what found R67-08 and R67-09. | fixed |
| R67-12 | `bootstrap/gui.ps1` (section 5), `bootstrap/subset.ps1` (the `gui-demo` row) | "The compiler written in Karat draws" is only a claim until a gate renders it: `karatc` → `cc` → 6 frames every 2 → three PNGs compared byte for byte with the evaluator's, 14/14. `subset.ps1` lists the crate, so the count moved 2/2 → 3/3. | fixed |

The lesson is R67-05/R67-06 and it is the uncomfortable one: two defects that cancel are not one
defect half-fixed, they are a *region* where the compiler's output has been wrong in a way that
happened to compile. Nothing in this repository would have found them — `karatc` compiled its own
source and `stage1.c == stage2.c`, because both stages made the same mistake. What found them was
asking it to compile something *new*: a construct that reaches the same code path and then reads the
result. That is the argument for compiling a *new* crate over reproducing one's own source, and the
reason rung 0b is worth its eight seconds.

## Pass 68 — a struct, an `impl` and `f64`, in a compiler that has no C behind it

Pass 67 gave the Karat-written toolchain a window. This pass gives it the two shapes it still could
not read — and the shapes are the reason it is worth doing at all: a compiler that cannot read a
point cannot compile the physics demo, the raytracer or the compute kernel, so the subset was
narrower than the language for three of the twelve example crates and for no stated reason.

| id | file | finding | disposition |
|---|---|---|---|
| R68-01 | `bootstrap/karatn/src/main.krt` (`f64_bin`, `x_movq_x`, `R_XMM` forms) | An `f64` is one 64-bit word holding a double's bit pattern: `movq` moves it between `rax` and an xmm register, so it passes in the same integer registers as everything else and lives in the same 8-byte array slots. `addsd`/`subsd`/`mulsd`/`divsd` are opcodes 88/92/89/94; comparison is `ucomisd` plus `setcc`, wrapped in `setnp`/`setp` so a NaN answers `false` to `==` and `<` the way the interpreter does. | fixed |
| R68-02 | `bootstrap/karatn/src/main.krt` (`emit_f64_const`, `F64_TEN`) | A float literal is *computed by the image*, not transcribed by the compiler: `mant / 10^p`, where `10^p` is an exact `10.0` multiplied `p` times, and one `divsd` is IEEE correctly rounded. The `f64_bits` builtin written first was deleted — a constant with two representations is a constant that will eventually disagree with itself. | fixed |
| R68-03 | `bootstrap/karatn/src/main.krt` (`emit_kfix`, `LBL_KFIX`) | `{:.N}`: multiply by `10^N`, `cvtsd2si` (round-half-to-even, which is Rust's rule, which is why `sum 15.000` agrees digit for digit), sign from bit 63, `[-]int.frac` assembled in the frame, one `WriteFile`. Three shapes are refused by name instead of approximated — `{}` on an `f64` (needs shortest-round-trip `dtoa`; `%.15g` is a *different answer*), `%` on two doubles, and `{:.N}` with `N > 9` — because this repository's one unpardonable failure is a wrong answer with no diagnostic. | fixed |
| R68-04 | `bootstrap/karatn/src/main.krt` (`stmt_let` struct literal, `LBL_ALLOC` use, `S_SD`/`S_SFLD`/`S_MT`, `mt_find`) | A struct is a pointer and `n` words of eight bytes: `V { x: 1, y: 2 }` allocates `n*8` through the arrays' own `LBL_ALLOC` and writes each field. A field the literal omits is `S_ERR = 69` — a zero-filled field is a silent wrong value. `impl` adds no vtable and no calling convention: a method is a function whose parameter 0 is the receiver, `a.dot(b)` and `dot(a, b)` are the same call, and `V::new(…)` is a static resolved through `mt_find(sd, name, 0)`. | fixed |
| R68-05 | `bootstrap/karatn/src/main.krt` (`cast_end_at` and its three call sites in `is_f64_at`/`f64_scan`) | `cast_end_at` encoded "a float cast ends here" as `b + 1024` and "some other cast" as `b + 2048`, where `b` is a **real byte offset**. Once the source passed 1 KB the two ranges collided, so **every literal in the file was read as an `f64`** and the failure surfaced sixty lines away as `cannot parse near byte 1454 (check 25)` — a miscompile whose trigger was file size. The encoding is signed now: no cast `i` (never negative), float cast `-2*b`, any other cast `-(2*b + 1)`, so "has a cast" is `ck < 0`, "is a float" is `(0 - ck) % 2 == 0` and the type's end is `(0 - ck) / 2`. A field that is an offset and a field that is a tag cannot share a range. | fixed |
| R68-06 | `bootstrap/karatn/src/main.krt` (`expr_term`) | The integer `imul`/`idiv`/`%` sequences were still emitted *after* the `f64` branch, so `x / 2.0` computed `1.5` and then divided it by the bit pattern of `2.0` (`0x4000000000000000`), answering `0`. They moved into the `else` where they belong. | fixed |
| R68-07 | `bootstrap/karatn/src/main.krt` (`expr_term`, the `f64` arm) | The right operand of a term arrives in `rcx` (the integer path does `mov rcx, rax`) while `f64_bin` read `rdx`, so every `f64 x * f64 y` answered `0`. One `mov` before the call. | fixed |
| R68-08 | `bootstrap/karatn/examples/structs.krt` (new fixture), `bootstrap/karatn.ps1` | Nine lines: a three-field value built by an associated function and by a literal, a method that reads `&self`, a method that writes three fields through `&mut self`, a struct inside a struct, a free function taking and answering an `f64`, `{:.1}`/`{:.2}`/`{:.3}`, `as i64`/`as f64`, unary minus, and an accumulator in a `while`. The expectation was written from the language before the tool ran. Gate 9 grew to **55/55**. | fixed |
| R68-09 | `tests/native/n25-f64` (created, then removed) | `karat native` — the Rust direct backend — refuses an `f64` **parameter** by name (`E-0001`, exit 3), so a fixture that uses one cannot live under `tests/native`, which enumerates every crate there and requires all three engines to agree. The crate was written there first, then moved to `bootstrap/karatn/examples/structs.krt` where the engine that can compile it is the engine that is measured. The inversion is now a paragraph in `12 § 8.25` rather than a red gate. | fixed |
| R68-10 | `docs/00-task.md` (`self-hosting fixpoint`, `direct fixpoint`, `the real compiler, built without C`) | The selfhost figures the v0.43 entry carries (`stage1.c` 133,591 B, FNV `5949FDF6E9D6DC07`) do not reproduce on this box: `selfhost.ps1` and `agree.ps1` both say 134,450 B / `AC0C91F7E158B3EB` / stage 2 335,400 B, and they agree with each other, which is the check that matters. The table records today's measurement and this line records that the old one was not re-taken after `karatc`'s last change in that delivery. | fixed |

The lesson is R68-05, and it is a new species for this log: the two earlier classes were a table
sized for one file (Pass 61) and a pair of defects that cancelled (Pass 67). This one is a **tag
that shared a range with the thing it tagged**. Nothing about the arithmetic was wrong — `b + 1024`
is a perfectly good encoding until a file is 1 KB long — and the diagnostic pointed at a byte
offset that had nothing to do with the cause. What found it was the fixture being written the way a
program is written rather than the way a test is written: 1.8 KB of source, nine `println!`s, a
struct and a `{:.2}`. A patch of twenty lines would have compiled at offset 400 and passed.

## Pass 69 — the boundary says its name (v0.45)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R69-01 | `12 § 8.25` | A refusal that hands back a byte offset names nothing: `cannot parse near byte 478 (check 92)` is the first `const` a typed constructor hides behind, and the actual gap is a whole module | **fixed**: `uses_ui` scans line starts, the driver prints one sentence and exits 65; `bootstrap/karatc`, whose comments mention `ui`, is still accepted |
| R69-02 | `00 § Canonical numbers` | The direct-fixpoint and Karat-written rows still carried 55/55, 408,064 B and 206 fn / 81 goals | **fixed**: 56/56, 409,600 B, 346,624 B stage 0, 207 fn / 83 goals, 6,566 lines, 20 crates / 518 fn / 292 goals |
| R69-03 | `CHANGELOG v0.45` | A release note about a refusal could read as a release note about a capability | **fixed**: the three missing layers are a table with a size per row, and the row that says `gui-demo` is compiled by `karatc` is in `00 § Canonical numbers` as well |
| R69-04 | `bootstrap/karatn.ps1` | The gate's argument-form launch used `Start-Process -RedirectStandardOutput` + `WaitForExit`, which deadlocks once the image outgrows one pipe buffer | **fixed**: `cmd /c … > file`, with a "wrote no image" diagnostic instead of a 120 s timeout |
| R69-05 | `bootstrap/karatn.ps1` | A quarantined `stage1.exe` reddens the gate with three different messages, none of which mentions the antivirus | **fixed**: reads open with `FileShare::ReadWrite` and retry for two minutes; `AGENTS.md` records the exclusion the box needs, because the failure is the machine's and not the compiler's |
## Pass 70 — a `const` that holds a struct (v0.46)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R70-01 | `12 § 8.26` | `check 92` said "a constant's value is not a number", which was true of the implementation and false of the language: `const BG_TOP: Color = Color::rgb(…);` is legal Karat and the first line of a real crate | **fixed**: a struct-valued constant is recorded at the item and built at the top of `main`, where a frame exists; the value must build a struct or be refused, and the refusal is `check 93` with a reason in `§ 8.26` |
| R70-02 | `12 § 8.26` | Recorded, not hidden: `const PI: f64 = 3.14;` is still refused, because `const_find` answers one word with no type beside it and an `f64` shares that word with an integer | **kept**: folding a float would be right where a `f64` is expected and wrong where an `i64` is, and that failure mode is the one this repository does not ship. It waits for a typed constant |
| R70-03 | `CHANGELOG v0.46` | A release that removes one of three layers invites the reading that the crate now compiles | **fixed**: the sentence "`gui-demo` still does not compile here" stands in the release note and in `§ 8.26`, with the three-layer table in `§ 8.25` unchanged |
| R70-04 | `00 § Canonical numbers` | The direct-fixpoint row carried 56/56, 409,600 B, 6,566 lines, 207 fn / 83 goals | **fixed**: 59/59, 413,696 B, 350,208 B stage 0, 6,646 lines, 209 fn / 86 goals, 20 crates / 520 fn / 295 goals, ten fixtures |
## Pass 71 — a unit, not a file (v0.47)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R71-01 | `12 § 8.27` | Every crate outside `bootstrap/` is two or three files; a compiler driven by one file could not be handed a single one of them | **fixed**: the driver takes `dep.krt … root.krt out.exe` and compiles them as one buffer, last argument the output, so both older forms keep their meaning |
| R71-02 | `12 § 8.27` | `use …;` was `check 80`, `pub` was consumed one byte at a time, `let b = scaled(a, 2); b.x` was `check 63` and `const G: f64 = 1.0;` was `check 0` — four boundaries, none of them saying what they were | **fixed**: `use` is skipped to its `;` (`ui` still refused first, by name), `pub` is skipped as a word, `expr_struct_kind` asks a plain call's declared answer, and a float constant is `check 93` |
| R71-03 | `bootstrap/karatn.ps1` | The gate checked `Test-Path $exe`, so a 0-byte image passed as an image and `cmd` hung running it — ten minutes of silence with one line in the log | **fixed**: every helper treats a zero-byte file as "the compiler wrote no image" and reports the compiler's own sentence |
| R71-04 | `bootstrap/karatn/src/main.krt` | The first driver used `if` as a *value*, which this compiler refuses by name; self-hosting is what caught it, because stage 1 then compiled stage 0's source into nothing | **fixed**: assignment inside an `if` statement. Recorded here because it is the reason the fixpoint gate exists: the compiler is the only program whose compilation exercises the driver on a unit |
| R71-05 | `12 § 8.27`, `CHANGELOG v0.47` | A release that makes `karatn` read a unit invites the reading that it reads a crate | **kept/fixed**: the section says what is still refused — a lifetime-parameterised struct (`check 60`) and a `.field` on the result of a call — and that `gui-demo` is unchanged, three layers, types first |
## Pass 72 — an array literal is one allocation (v0.48)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R72-01 | `12 § 8.28` | The elements are expressions and an expression may call, so the buffer pointer cannot live in a register across them; and the buffer is one allocation, so the count has to exist before the first element compiles | **fixed**: `lit_count` counts off the source, `zeros(n)` runs once, and the base waits on this compiler's own stack (`push rax` / `pop rax`) while elements evaluate |
| R72-02 | `12 § 8.28` | `["a", "b"]` would answer with an address where the interpreter answers with text — the parity rule in `AGENTS.md` 14, broken silently | **fixed**: `check 94`, and the gate asserts the number, because a boundary only written down is a boundary that moves |
| R72-03 | `bootstrap/karatn/src/main.krt` | Three separate session defects came from editing by byte offset: `mov rcx, [rsp]` was emitted with `0x89` (a store) instead of `0x8B`, `push rax` was emitted as `tb(…, 50)` when `tb` takes decimals (0x32 = 50 = `push` of nothing), and the line `S[S_POS] = p + 1;` was dropped, which made `expr` re-enter the same `[` until the stack ran out | **fixed**, and recorded here because each one was invisible in review and obvious in a hex dump: the opcode table in `§ 8.28` step 3 is what a reader checks against |
| R72-04 | `12 § 8.28` | A release that lowers array literals invites the reading that `examples/index` compiles | **kept**: the section names the two constructs still missing there — `for i in 0..b` (`check 21`) and a body that ends in an expression instead of `return` — and the AGENTS baseline repeats it |
| R72-05 | `00 § Canonical numbers` | The numbers moved: 65/65, 421,376 B, 357,888 B, 524 fn / 299 goals | **fixed**: the row is updated in the same change, and `arrays.krt` / `arrays-str.krt` are counted as fixtures |
## Pass 73 — a range is a counter and a bound (v0.49)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R73-01 | `12 § 8.29` | `for i in 0..len(xs)` is the loop of every crate in this repository; a subset without it could not lower a single crate, and the previous section recorded it as `check 21` — a boundary written down as a number and never attacked | **fixed**: `stmt_for` lowers it to `jmp`/increment/test/`jge`, `lo` and `hi` evaluated once, `continue` to the increment and `break` past the test through the existing `loop_push` |
| R73-02 | `12 § 8.29` | The bound was registered under the loop variable's own name range, on the belief that `sym_find` answers the first declaration; it answers the **last**, so the body read the bound, printed `4 4 4 4` where the interpreter printed `0 1 2 3`, read one element past the end, and the `E-0700` it raised (`index 4 … length 4`) pointed at the comparison | **fixed**: `slot_new` allocates a slot whose name range is `(0, 0)`, which no identifier can match. Recorded because the trap named the wrong instruction — a symptom can be honest and still be wrong about the cause |
| R73-03 | `12 § 8.29` | `req`/`ens` blocks were parsed as if their `{` were the body's, in both `parse_fn_at` and `scan_fns` (`brace_end` was written for the second and not the first) | **fixed**: both step over a contract block. This is safe *because* this backend keeps every check: a contract it ignores cannot make an image disagree with the interpreter, which is the same argument `§ 8` makes for keeping the checks in the first place |
| R73-04 | `01 § 9` | The grammar sketch had `for := "for" pat "in" expr block`, which no parser accepts: the range is two expressions and a `..` between them, and the exclusive end is not a detail of one backend | **fixed**: the sketch says `expr ".." expr`, and the prose under `§ 12` says `lo` inclusive, `hi` exclusive, both read once, and that `xs[i]` inside it is an ordinary index with the second obligation unchanged |
| R73-05 | `00 § Canonical numbers` | The direct-fixpoint row said 65/65, 421,376 B, 357,888 B, 6,829 lines, 213 fn / 92 goals, twelve fixtures — and named `examples/index` as refused | **fixed**: 69/69, 429,056 B, 364,544 B, 6,974 lines, 216 fn, thirteen fixtures, and `examples/index` becomes the first crate under `examples/` that this compiler compiles |
| R73-06 | `bootstrap/karatn.ps1` | The gate compared fixtures only; a fixture proves a construct, not a crate | **fixed**: check 14 compiles `examples/index` with stage 0 and with stage 1 and requires the interpreter's four lines from both, so the crate that asks the *second* obligation is a row and not a remark |
## Pass 74 — `if` is a value, and a cast belongs to its operand (v0.50)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R74-01 | `12 § 8.30` | `fn mean(&self) -> f64 { if c == 0 { 0.0 } else { … } }` is how a function answers a choice, and `if` existed only as a statement. The value form needed no new instruction: three labels, a block per branch, and the block's last expression already leaves its value in `rax` | **fixed**: `expr_if`, dispatched from the top of `expr_prim0`, with `mov rax, 0` for the missing arm — the value of an `if` without `else` is the value the statement form already had |
| R74-02 | `12 § 8.30` | `self.sum / self.count as f64` printed `0.000` where the interpreter printed `2.500`. The bug is a question asked at the wrong end of the operand: `is_f64_at` asked about the *member* `self.count` and never reached the `as f64` after it. A cast that is invisible to the operator is worse than an unsupported cast, because nothing is refused | **fixed**: `member_chain_end` walks `.name` / `.name(args)`, `paren_end` matches a group, and the three sites in `is_f64_at` ask for a trailing cast first. `f(x) as f64` was the same bug from the other side |
| R74-03 | `12 § 8.30` | `self.count += 1;` was `check 20`: `field_store_at` knew `v.x = e` and not `v.x op= e`, so the compound form fell through to expression parsing, where `+` became addition and `= 1` became an operand of nothing. `examples/cli-demo`'s `fn add` was the crate that said so | **fixed**: a read-modify-write in place — receiver parked, right side computed, field loaded, one operator, answer stored — the shape `a[i] op= v` already had |
| R74-04 | `12 § 8.30` | `let m = if n > 5 { 1 } else { 2 };` printed `true`: `cmp_is_bool` found the `>` in the condition and called the whole value a comparison. A kind question about a value has to be asked of the value | **fixed**: `if_branch_open` locates the first branch's `{`, and `expr_is_bool` / `operand_is_str` ask again there |
| R74-05 | `bootstrap/karatn/src/main.krt` | `kw` consumes the token, so a dispatcher that asks `kw(src, S, "if")` and then calls an `expr_if` that opens with its own `expect("if")` fails at `check 70` — the token is already gone. Two readers of one token, one of them wrong | **fixed**: the dispatcher restores `S[S_POS] = p` before the call, and the note is here because the same shape will appear at every `kw`-and-then-parse site |
| R74-06 | `12 § 8.30` | After this release `examples/cli-demo` is still refused, and the reason is now a short named list instead of a byte offset: `str.repeat`, `i64.to_string`, `f64.to_fixed`, `arr.join` — four runtime methods, in `examples/cli-demo/src/main.krt` and `vendor/cli/src/lib.krt` | **recorded**: the next layer is the string and number runtime, not the parser. Named here so the boundary is a sentence and not `check 0` |
| R74-07 | `bootstrap/karatn/src/main.krt` | `deq` answers about a prefix, so `deq(src, p, "if")` said yes to `if_branch_open`, and stage 0 refused its own source at `check 21` — at a call site where nothing looked like an `if`. The defect had been in five callers for six releases and needed a helper named after the syntax to show itself | **fixed**: `kw_at` asks for the word boundary, and the five sites use it. This is the entry that says why the gate compiles the compiler with the compiler |

## Pass 75 — a cast in brackets is still a double (v0.51)

| # | Where | Comment | Disposition |
|---|---|---|---|
| R75-01 | `12 § 8.31` | `let q = (n as f64);` stored the double and recorded an integer, so `{:.3}` printed the bits — `9223372036854775.808` for `100.0`. A wrong kind is the worst failure this compiler can have: it is silent, and the number it prints is a fact about the encoding rather than about the program | **fixed**: `f64_scan` treats a bracket group as one primary and asks inside it; `tail_cast_f64` answers for a cast at the group's end |
| R75-02 | `12 § 8.31` | `f64_scan` walks a `let`'s initializer at bracket depth zero, so a leading `(` raised the depth before the first primary and every byte of the group was skipped. The comment above the function claimed the scan looked "at the text inside brackets one level down" — true of `is_f64_at`, which recurses, and false of the caller that starts at the `(` | **fixed**: the group branch calls `is_f64_at` on the group itself and steps past it |
| R75-03 | `12 § 8.31` | Treating every `(` as a group would make `f(2.5, 3)` a double because the *argument* is one, which the first version of the fix did — the gate's own fixture caught it as a `check 25` refusal on a `{}` that had printed an integer a minute earlier | **fixed**: the byte before the `(` decides — an identifier, `)` or `]` means these parentheses belong to a call |
| R75-04 | `bootstrap/karatn.ps1` | The gate had no fixture that asks a cast in brackets for its type | **added**: `parencast.krt` — at a `let`, on the right of `-`, accumulated in a loop, and answered from a function; **75/75** |
## Pass 76 — "greater" is not "different" (v0.52)

- **R76-01** A fixed-point formatter written in Karat produced `2.501` for `2.5` with three places
  and `-1.09` for `-1.0` with two. Both lands on the round-half-even test, and both were preceded by
  "the integer part and the remainder agree with the interpreter", so the fault was the comparison.
- **R76-02** `f64_cmp` passed the *integer* `setcc` opcode through. `setg` reads `sf` and `of`;
  `ucomisd` leaves both clear, so `>` answered "not equal". `setl` answered "never". Every `if` on a
  double has been taking the wrong branch whenever the two sides were not equal — silent, and in the
  direction that keeps a program running.
- **R76-03** The matrix is now the requirement, not the example: all six operators, on one pair below
  and one pair above, through a function answering `bool` and through two `if` branches.
- **R76-04** `<` and `<=` also needed the unordered guard; otherwise a `NaN` inherits `cf` and answers
  `true` for both, which is the one case where "the interpreter says false" and "the machine says
  true" are both defensible in the literature and only one is defensible here.
- **R76-05** Cost of the miss: the four relational operators had no fixture since doubles arrived at
  v0.44. The lesson is the same as `R74-07`'s — a keyword helper with no caller named after it — one
  level up: an *operator* with no test named after it.
- **R76-06** Measured: `bootstrap/karatn.ps1` 78/78, stage 0 380,416 B, fixpoint 446,976 B, C route
  500,207 B; `karat check examples vendor bootstrap --deny-warnings` 20 crates / 22 files / 533
  functions / 308 goals, 0 error / 0 warning; seventeen fixtures; `karatn` 7,336 lines.

## Pass 77 — four methods, and where a digit may live (v0.53)

- **R77-01** `vendor/cli` is a table formatter and `examples/cli-demo` calls `.to_string()` on numbers,
  `.repeat(n)` on strings and `.to_fixed(n)` on doubles fourteen times between them. `karatn` refused
  all three, so it refused the demo it exists to serve; the refusal was the last item `R74-06` named.
- **R77-02** The first `__i2s` wrote its digits into its own frame — `lea r9, [rsp+88]`, `dec`, `mov
  [r8], dl` — and every image it produced printed `[`, two NUL bytes, `]`. Correct where written,
  zero where read, and no fixture could have said which. The digits live in the object being returned
  now, and the routine copies them down once it knows the length. A routine that writes to the stack
  and then calls the allocator relies on something this backend cannot check.
- **R77-03** `{}` had to learn which pieces answer a string: `rt_is_str` scans at its own bracket depth
  for `.to_string(`, `.to_fixed(` or `.repeat(`, and both `expr_is_str` and the `isf64` test consult
  it. Without that, `println!("{}", 2.5.to_fixed(3))` was refused as `{}` on a double while the value
  in `rax` was a string the format loop had already built.
- **R77-04** A literal receiver has no slot, so `2.5.to_fixed(3)` dispatched on kind 0 and fell through
  to `check 63`. `expr_prim` decides the kind from the first byte and calls the same `rt_method_kind`
  — and then had to learn that `0..4` is a range: the postfix loop took the first `.` of `..` for a
  method call and refused `for.krt` at `check 63`, a fixture that had been green for nine releases.
- **R77-05** The runtime's labels were numbered from 100 and a program's own labels started there too.
  Nothing collided yet; the block is now 20–39 and 100–109 with `LBL_FIRST` at 200, because two names
  sharing a number is a compiler that jumps into the middle of a routine, and that is not a bug a
  fixture can be written for after the fact.
- **R77-06** Measured: `bootstrap/karatn.ps1` **81/81**, stage 0 **412,672 B**, fixpoint **488,448 B**,
  C route **526,321 B**, eighteen fixtures (`methods.krt` 10,752 B of image, 98 B of output);
  `karat check examples vendor bootstrap --deny-warnings` 20 crates / 22 files / **540 functions** /
  **310 goals**, 0 error / 0 warning; `main.krt` **7,843 lines**, 229 fn, 101 goals.

## Pass 78 — cli-demo compiles with no C (v0.54)

- **R78-01** The finding that mattered: a `{}` slot chose its printer from the *text* of the piece,
  and asked "boolean" before "string". `b.to_string()` is a string object whatever `b` is, so the
  word printer was handed a pointer and printed `true` for every `false` — cli-demo's whole
  `is_prime(n)` column. The string test now comes first: a value that is already an object needs no
  conversion. A kind decided from text has to be the *last* question asked, not the first.
- **R78-02** `as` was a relabel: `300 as u8` printed 300 where the interpreter and the `c` backend
  print 44. It narrows now, after the `f64` conversion: a 32-bit `and` for the unsigned widths
  (which zero-extends into `rax` by itself) and `movsx`/`movsxd` for the signed ones. Third release
  in a row in which a type name in the type position was read as a comment on the value.
- **R78-03** `(1 > 2).to_string()` printed `0`: `cmp_is_bool` looks for a comparison at depth zero and
  the piece's own bracket hides it. `expr_is_bool` asks the inside when the piece begins with `(`.
  Same family as R77-02 — a scanner that is right for the common shape and silent for the bracketed
  one.
- **R78-04** `now_ms()` is `GetTickCount64`, the ninth import (`ILT_SIZE` 80, `HN_SIZE` 132). The
  first `HN_SIZE` was 130, one byte short of the name and its NUL, and every image died at startup
  with `0xC0000139` (`STATUS_ENTRYPOINT_NOT_FOUND`) — the loader's answer to a hint/name entry that
  runs into the next. A hand-sized table is verified by running the image, not by reading the sum.
- **R78-05** `match` as a value is in with named bindings, ranges, enums and tuple patterns refused
  by name (`check 96`, `check 97`); `..=` breaks on `CC_G` (`CC_L` was the opposite question and made
  the loop body dead); a `str` constant is found by text, not by offset, which is why `const RULE`
  exists in an image at all.
- **R78-06** Measured: `bootstrap/karatn.ps1` reports **88/88** — twenty fixtures, the last three
  being `slots.krt` (nine lines, expectation taken from `karat run` first), check 15, which compiles
  cli-demo's two-file unit with stage 0 and diffs its masked 36 lines against the interpreter's, and
  `arrays-num.krt`, refused at `check 99`. `karat check bootstrap/karatn --deny-warnings` 238
  functions / 107 goals, 0 error. `karat native bootstrap/karatn` writes a **473,088 B** image; that
  compiler writes a **564,736 B** image from its own 8,800-line source.
- **R78-07** A `[str]` printed its address where the interpreter printed `a` — the *one* failure this
  project treats as a defect rather than a limitation, because both engines exited 0. The array now
  carries the element kind (`KIND_ARRSTR`), `x[i]` reads through the string writer, `.join` accepts
  either array kind, and `{}` on the array itself is the interpreter's `[a, bc, ]` through a fourth
  assembly routine, `__astr`. The old gate check that asserted `check 94` was therefore *wrong the
  moment the answer existed*: a refusal is correct only while the question has none, so the fixture
  moved into the byte-for-byte table. A number array keeps a refusal, now with a number on it
  (`check 99`) and a fixture behind it, because `[1, 2, 3]` as one address is exactly what rule 14
  forbids.

## Pass 79 — v0.55, the last rendering (`12 § 8.37`)

- **R79-01** `{}` on a number array was the last refusal in `karatn`'s own list and it is a rendering
  now: `__anum` (142–150) is `__astr` with eight-byte elements, each one through `__i2s` in both
  passes. Two passes because the length word has to be written before a byte goes into the object and
  cannot be known until every element has been measured — the same reason `__join` and `__astr` are
  two. The cost is a second conversion per element and a dropped object: one arena, and the answer
  does not depend on when the arena hands the memory back.
- **R79-02** `bytes(n)` and `zeros(n)` are the same buffer shape and print differently — `[4 bytes]`
  against `[0, 0, 0]` — so a fifth sharing of `KIND_ARR` would have been a wrong answer for one of
  them. `KIND_BYTES` is the sixth kind, recorded by `bytes_is_buf`, and `__bshow` writes the count
  through `__i2s` and then ` bytes]` as seven immediates. The seven bytes are the point: a routine has
  no source text to intern a literal from, and `strobj` needs source.
- **R79-03** A refusal is only as good as its reach. `whole_arr_kind` answered for a bare name, so
  `println!("{}", zeros(3))` printed `123076608` — an address in the shape of a number, exit 0. Rule
  14's failure again, one level down: not a refusal and not a crash, two engines answering the same
  question differently. `print_slot` now asks `bytes_is_buf`, `str_arr_is_lit` and `let_is_arr` about
  the expression when the slot does not answer.
- **R79-04** A whole **struct** value is refused by name (`check 100`, `examples/struct-print.krt`).
  `karat run` writes `P { x: 1, y: 2 }`; this compiler's struct is a block of one-word fields with no
  names and no field types in the image, so `p.x` prints and `p` does not. The refusal is the honest
  form of "not yet", and the address of the block is not.
- **R79-05** Three bugs, two of which printed a wrong answer rather than dying, and the pattern is
  worth writing down: `__bshow` filled from position zero, so the digits overwrote the `[`
  (`123011072 bytes]` — wrong by one byte reads like a formatting quirk); `__i2s` reads its argument
  in `rcx` and `__bshow` left the count in `rax`, so the number that printed was the buffer's address
  in decimal, and `__anum` only escaped the same bug because it had the element in both registers;
  label 151 was already `LBL_BYTES`, the `bytes(n)` constructor — two `mark` calls for one number sent
  the call to the constructor, which printed a buffer's contents as its own count. A label space with
  a list is what turns the third into a rename instead of an evening.
- **R79-06** Measured: `bootstrap/karatn.ps1` reports **91/91** — `arrays-num.krt` moved from the
  refusal row into the byte-for-byte table (six lines, expectation taken from `karat run` first) and
  `struct-print.krt` is the refusal row; `karat check examples vendor bootstrap --deny-warnings` 20
  crates / 22 files, 550 functions, 316 goals, 0 error; `diff` 58 files / 118,681 tokens / 0;
  `shape` 891 items / 0; `census` 590 functions / 10,809 statements / 0; `karat native
  bootstrap/karatn` **498,688 B**; that compiler writes **599,040 B** from its own 9,180-line source,
  from the pipe, from an argument and from a path it opens itself; `bootstrap/ladder.ps1` **7/7** —
  311,623 B of C for `karatn`, one `cc`, a 599,040 B fixpoint from both stages, and `karatc` as
  machine code at 250,368 B writing the same 311,623 B of C.
- **R79-07** The gate's own text was wrong for a delivery: the comment above `arrays-num` said the
  composition "does not exist" and the assertion said `check 99`. Both changed with the code, which
  is the ordering `AGENTS.md` asks for — a fixture that keeps asserting a refusal after the answer
  exists is a test that pins yesterday.

## Pass 80 — v0.56, the library every example imports (`12 § 8.38`)

- **R80-01** `vendor/math` is imported by every example crate in this repository and `karatn` could
  not read its seventh byte: `#![no_std]` is an item-shaped thing that is not an item, and the item
  loop fell through to `parse_fn` and answered `check 80`. The fix is not the interesting part; the
  first *attempt* is. It called `skip_block`, which searches forward for the first `{` — and the
  first `{` after `#![no_std]` is the body of `struct Vec3`, so the struct was skipped whole and the
  error moved from byte 7 to a later one. An attribute is a bracket, not a brace; `skip_attr` counts
  it.
- **R80-02** The worst bug in this delivery was a first-pass scan, not codegen. `scan_method` went
  from a method's parameter list straight to `skip_block`, and a method carrying `req { … }` or
  `ens { … }` has a brace of its own before its body's. The scan stopped after the clause, the next
  `}` it met was read as the end of the `impl`, and **every method written after `Vec3::scale` was
  missing from the method table**. The symptom appeared one method later and one layer away: `length`
  calling `self.dot(self)` was `check 64`, "no such method", for a method written twenty lines above
  it. A pre-pass that skips a brace it did not mean to skip does not fail where it is wrong; it fails
  where the *consequence* lands, which is why the offsets in this section moved twice.
- **R80-03** `dist(a, b)` is one line — `a.sub(b).length()` — and it was `check 63`, "that is not a
  struct". The postfix loop could continue a *name* and nothing else, so a struct returned by a call
  was a value with no fields. `ret_kind` already records `KIND_STRUCT + sd` for a return type; the
  loop now reads that word back and enters `expr_member` with it, for a plain call, a method call and
  an associated function alike.
- **R80-04** Five builtins, and only one of them needed an argument: `sqrt` is `sqrtsd`, `abs` is
  two shifts (the sign bit is the only bit that moves, on a double and, with `sar`/`xor`/`sub`, on an
  integer), `min`/`max` are `minsd`/`maxsd` or a compare and a `cmov`, and `pow` is x87 — `fyl2x`,
  `frndint`, `f2xm1`, `fscale`, then the stack the expression borrowed below `rsp` is given back
  before anything can call. `pow` is also the one named deviation in the table: the x87 unit and
  libm's `powf` may differ in the last bit, so a `gamma` printed to seventeen places can differ
  between the two engines and one printed with `{:.2}` cannot. Say that out loud or the deviation
  becomes a lie by omission.
- **R80-05** A builtin is in two places or it is in neither. `sqrt(16.0)` printed
  `92233720368547758.08` — the bits of `4.0` read as an integer — because the *printer* asks
  `is_f64_at` what a slot holds and `is_f64_at` knew no `fn sqrt`. `pow` and `sqrt` answer a double
  always; `abs`, `min` and `max` answer one if any argument is one, which is the same question
  `f64_scan` already answers for a bracketed group.
- **R80-06** The new fixture is `bootstrap/karatn/examples/math-shapes.krt`: one file carrying an
  inner attribute, a method with `req` and `ens`, one method calling another on `self`, `dist(a, b)`
  and all five builtins, six lines of output compared byte for byte from stages 0, 1 and 2. The gate
  is **94/94**; the other fourteen gates are green, and `karat check examples vendor bootstrap
  --deny-warnings` still exits 0 over 20 crates.
- **R80-07** What this pass did *not* do is worth writing down beside what it did. `examples/accel`
  now stops in its own source — `.parse()` on a `str` — rather than inside `vendor/math`, and
  `examples/physics` stops on `const G: f64 = 1.0;`, a float constant the constant table cannot hold
  yet (`check 93`, `12 § 8.26`). Both are one construct each, and both are named refusals rather than
  wrong answers, which is the only property this backend has ever promised: the same program prints
  the same bytes, or one engine says in one line why it will not run.

## Pass 81 — v0.57, the number a string names (`12 § 8.39`)

- **R81-01** `vendor/math` compiling (pass 80) left `examples/accel` and `examples/compute` one
  construct short, and it was the second line of each: `arg(1).parse()`. The routine is unremarkable —
  spaces, one `-`, digits, stop — and it is written twice over in this repository already, once in the
  interpreter's `parse::<i64>` and once in `karatc`'s front end.
- **R81-02** The bug it exposed is R79-03's species one level up, and it took a crash rather than a
  wrong number to see it. `expr_is_str` answers `{}` what to print; it scans a *piece* of text for the
  methods that answer a string and, failing that, asks the operand. `"42".parse()` begins with a
  string literal, so the operand answered "string" and the slot printed an `i64` as an object — the
  image dereferenced `7` and exited `0xC0000005` where the interpreter printed `42`. A method's
  answer is not its receiver's kind; `rt_is_num` is the one name that has to be asked first.
- **R81-03** A crash and a wrong number are different failures with the same cause. The wrong number
  would have been caught by a byte comparison in the gate; the crash was caught by running the
  fixture once, by hand, before registering it. The order matters: the expectation was taken from
  `karat run` first (the six lines of `parse.krt`), and only then was the image allowed to be run.
- **R81-04** Two refusals became sentences. `accel` and `compute` cannot be compiled by this file at
  all — `gpu_run` needs a thread pool, `par_run` a thread pool, `cores()` a kernel — so the honest
  outcome is a refusal that names them, at the call site, in the same shape as the `ui` refusal. The
  offset `cannot parse near byte 9408 (check 21)` read like a parser bug in a program that has none.
- **R81-05** What is left inside `examples/`: `physics` on `const G: f64 = 1.0;` — a float constant,
  which needs a third word in a two-word table (`12 § 8.26`) and is the next delivery; `http-demo` on
  a `.` after a call that answers a struct from a *method* chain; and the two service crates whose
  item shapes (`net`/`os` declarations) are outside the item grammar this file accepts. Each is named
  here so that the next pass starts from a list rather than from a probe.

## Pass 82 — v0.58, a named double and the sign bit that was not there (`12 § 8.40`)

- **R82-01** R81-05 said a float constant needs "a third word in a two-word table". It does not: the
  integer row is `(packed name, value)` and a float is `(packed name, mantissa, scale)`, a different
  width and a different reader, so it got its own region (`S_FCONST`, three words) and its own count
  (`S_NFCONST = 27`) rather than a tag bit in a table whose stride every scan assumes. `S_CAP` moved
  from 147008 to 147392 with it; the state allocation is `S_CAP + 64`, so no second size constant had
  to change.
- **R82-02** The first negative expectation was the valuable one. `1.0`, `3.14` and `PI + G` all
  matched `karat run`; `-2.5` printed `429496727.10`. The decimal fold was right and the *immediate
  load* was wrong: `mov64` divided by `2^32`, Karat division truncates toward zero, and a negative
  high word must be `-1`, not `0`. `mov_imm` already did the shift-and-mask extraction correctly; the
  two `mov rax, imm64` encoders now agree. The bug was unreachable while every `mov64` argument was a
  positive mantissa or a runtime address, which is why the self-host fixpoint had not found it.
- **R82-03** A fold that emits code at parse time would have been wrong in the first pass. The first
  pass (`scan_fns`) registers items and emits no function body, so `parse_const` stores data only; the
  `emit_f64_const` sequence is produced at the read in `expr_prim0`, during the second pass, exactly as
  a float literal is. The first pass's second visit finds the row and does not insert a duplicate.
- **R82-04** Type inference is a second reader and had to learn the same name. Printing `G` with
  `{:.2}` asks `is_f64_at`; without the `fconst_find` line the value is correct in `rax` and the slot
  is still formatted as an integer. A constant has no symbol row, so `sym_find` cannot answer for it;
  the question is asked before the local-slot lookup rather than bolted onto its failure path.
- **R82-05** The exponent form is refused, not approximated. `1e-3` has a signed scale and the row
  stores a non-negative fractional count; accepting the mantissa and stopping at `e` would leave the
  parser at the exponent byte and fail later at `;` with a worse diagnostic. It sets `check 93` at the
  item. Recorded as a named gap in `12 § 8.40` and `docs/00-task.md` rather than parsed half way.
- **R82-06** `physics` moved and the next wall is not the one predicted. Past `G`, the compiler stops
  at `fn positions(bodies: [Body]) -> [Vec3]` with `check 83`: the return-type skip consumes one
  identifier and leaves the `[`, so the `{` expectation fails. After the type is skipped, the deeper
  work remains — an array whose element is a struct needs a stride, `bodies[i].m` needs the field
  offset through that stride, and `out.push(Body { … })` needs a struct-valued push. That is one
  delivery (struct-element arrays, task #31), not three hot fixes, and it starts from the type grammar
  rather than from codegen.

## Pass 83 — v0.59, the bracket the return-type scan left behind (`12 § 8.41`)

- **R83-01** R82-06 predicted the `[Body]` type skip and the struct-stride codegen as one delivery;
  they are two. The grammar fix is independent, small and byte-locked by the fixpoint, so it ships
  alone: `type_end` consumes a complete annotation where `ident_end` consumed one name. The codegen
  half — element addresses, index-then-field, struct `push` — still changes how an array value is
  represented and is v0.60.
- **R83-02** `group_end` counts one bracket kind by its matching close and ignores the others. That
  is adequate for type text (`Vec<[i64]>` has no `>` inside its inner group), and it does not try to
  be a lexer: types carry no string or comment in this grammar. An unbalanced annotation returns the
  NUL position instead of walking past the buffer.
- **R83-03** The fixture deliberately tests only what changed and runs in both engines: an identity
  function moves an array pointer and `len` reads the shared length word. It does **not** index a
  struct element or push one, because neither lowers yet; a fixture that reached for `bodies[i].m`
  would have pinned the unimplemented half and failed for the wrong reason. The expectation `0` was
  taken from `karat run` first.
- **R83-04** What is left for `physics`, in order: `out.push(...)` on a growable address-element
  array; `bodies[i].p` with the element kind carried from the parameter annotation through the
  index expression into `expr_member`; a struct-valued argument to `push` (already a pointer from
  the constructor); then nested `Vec3` fields and `f64` arithmetic. Each gets its own fixture and
  the interpreter remains the oracle. `http-demo` is the same `.`-past-a-call family as R80 but on a
  path not covered by v0.56's two continuation sites; the service and GPU crates still need
  lifetimes/generics/trait items/`asm!` and are not narrowed by this change.
## Pass 84 — v0.60, the capacity word and the byte that read the counter (`12 § 8.42`)

- **R84-01** The array object gained a word *in front of* the length, and no reader moved: `len`,
  `a[i]`, `a[i] = v`, a `for` over the array and the E-0700 trap all still address the length word.
  The evidence is the gate, not the diff — 24 native fixtures agree three ways over 319,488 B, where
  the previous run was 23 over 309,760 B; the ten kilobytes are `push.krt`'s image, not a
  re-encoding of the other twenty-three.
- **R84-02** `push` was lowered against the alias stance instead of around it. `12 § 8.7` refuses
  `.push`/`.pop`/`.clear` by name on the C side so that a growing array cannot be legal in one
  engine and illegal in the other; `karat run` and the C backend had accepted `push` for forty
  versions, so the row to close was the direct backend's, and no deviation was added.
- **R84-03** The one bug is recorded with its measurement rather than its diagnosis: modrm `0x44`
  loaded `rax` where the following store wanted `rdx`, the fixture printed `0 1 2 3 104 105`, and
  `objdump -d -M intel` found the store beside the load. A reader who sees an index where an element
  belongs should find this line before re-deriving it.
- **R84-04** What is open for `physics` is named as the next row: `bodies[i].p` needs the element's
  struct id, which `[Body]` already says in the source and the object does not yet carry. `push`
  itself is complete for one-word elements — a number, the bits of a double, the address of a
  string, the address of a struct — and the array of `[str]` in the fixture is what pins the third.
## Pass 85 — v0.61, the element kind, and a printer that was wrong below `rsp` (`12 § 8.43`)

- **R85-01** The element struct id is carried, not guessed. Four producers feed `KIND_ARR_SD` — a
  declared parameter, a literal, a call whose return type is an array of structs, and an element
  that is itself a call or an associated form — and each has a fixture behind the gate: `physics`
  takes the first two, `figure_eight()` the third, `mk(..)`/`V::assoc(..)` the fourth. A reader who
  adds a fifth shape should add it at `arr_lit_sd` or `ty_kind`, which are the two places the id is
  decided, and nowhere else.
- **R85-02** The `.0` rule is the interpreter's rule, quoted: `fmt_float` in `interp.rs` prints
  `{:.1}` when `f == f.trunc() && f.abs() < 1e15`, and `LBL_F2SH` appends the same two bytes below
  the same line. It is not "Rust prints `1`", which is what the drift was: `karat run` prints `1.0`.
  `arrstruct.krt` pins `1.0 0.0 100.0 3.0` beside `dt 0.001`, and both are taken from `karat run`.
- **R85-03** The digit buffer under `rsp` is the finding worth keeping. It was `[rsp + 168]` — the
  bits slot — and sixteen digits overwrote N and the sign, so `2.718281828459045` printed
  `.281828459045`; `to_fixed(15)` had been wrong since it was written and no fixture had asked it
  for more than four places. The buffer is `[rsp + 96]` now, inside the frame. The general lesson
  is written beside it: Windows has no red zone, so a buffer below `rsp` is the allocator's.
- **R85-04** A label id is a claim about the file, and the file is the check. `LBL_F2SH_DONE = 172`
  collided with `LBL_TRIM` and the first `.0` crashed in the trim routine's frame; a grep of
  `^const LBL_` for repeated ids is one command and found exactly one, this one. "172–199 are free"
  was true when it was written and was not true when it was read.
- **R85-05** `karatc`'s tables are sized from the largest file it has compiled, and that file grew:
  `FN` held 1,280 words at five words a function and `karatn` declares 259, so the table ran into
  the const table and stopped at `index 6400 is out of bounds for length 6400` — the end of `S`.
  The layout is enlarged, not the file narrowed, and the check that would catch it next time is the
  ladder: `karatc` writes 375,957 B of C for `karatn` and the compiler built from it writes the same
  728,064 B image as the native one.
- **R85-06** What is still outside `karatn`'s subset is named rather than narrowed: `accel`/`compute`
  (`gpu_run`, `12 § 8.39`), `gui-demo`/`gui-app`/`raytracer` (`ui`, `12 § 8.25`), `gpu-kernel`
  (contracts and `#[logic]`), `net-service` (lifetimes and `usize`), `hello-os` (trait impls and
  `asm!`). Each refuses by name with the sentence in the gate that proves it, and none of them had a
  contract deleted to fit.

## Pass 86 — v0.62, the gate row that has to be bigger than the bug

- **R86-01** The v0.61 table overflow was found by `tests/agree.ps1`'s ladder and not by the karatn
  gate, because section 8 fed the karatn-built `karatc` only a 2 KB fixture and its own 117-function
  source. A capacity sized from the largest input is only exercised by the largest input; the new
  row feeds it `karatn` (259 functions, 375,957 B of C) and compares against the C-built compiler.
- **R86-02** The first red run was the test, not the compiler: the added row reused `$p`, and the
  following cc-fixpoint block compiles `$p` and expects `karatc`'s own C. The symptom was
  "emits the same 375957 B again" against a 134,455 B reference. Distinct names (`$u`/`$v`) fixed it;
  the lesson is that a gate script's temporaries are shared state across what read like separate
  checks, and a new row belongs in its own namespace.
- **R86-03** The `(v0.62)` labels on the physics/http-demo gate output were wrong: both crates landed
  in the v0.61 commit `f1b73b7`. Messages and comments now say v0.61; v0.62 is only the gate row.

## Pass 87 — v0.63, the chain across two builds

- **R87-01** "The fixpoint holds" was proven for one build of one compiler. The new row takes the C
  that a compiler *built without C* wrote for the largest source in the repository, compiles it with
  `cc`, and requires the result to write the same 728,064 B. Nothing in the earlier eight sections
  could catch a defect that only appears in a compiler which has read a 259-function file and is then
  asked to compile it.
- **R87-02** The first attempt at this row compared C against C and failed correctly: `cc` of the C
  for a *compiler* is a compiler, not a `karatc`, and asking it for C got an image. The row is written
  against the image, which is the thing both routes should agree on and the thing `SameBytes` on
  `$s1` already held.
- **R87-03** 156 s against 2 s is a number worth keeping: the C route carries the checks `karatn`
  proves away, so the correct instrument for it is a longer limit, not a fabricated pass. A gate that
  timed out here would have said "the second generation is broken" when it was only slow.
- **R87-04** A redirection mistake of mine, recorded because it is easy to repeat: `> file` on a
  native command in PowerShell re-encodes stdout, so a 728,064-byte image came back starting `00 00`
  instead of `4D 5A` and 648,183 bytes differed. The gate's `Compile` helper uses `cmd /c … > …` and
  `CompileToPath` lets the compiler open its own file, which is why the gate never had this bug.
## Pass 88 — v0.64, the C backend reaches `physics` and `http-demo` (`12 § 8.44`)

- **R88-01** Gate 13 said 3/3 and the two rows that were missing carried their reason in a table,
  which is the right place for a reason and the wrong place for a number: a subset is what a compiler
  *does*, and the only way to move a row is to move the compiler. Five crates now compile, link once
  and match `karat run` line for line — the orbit including `1.46e-13`, the request table including
  every column.
- **R88-02** The first defect was an encoding collision, not a missing feature: `TY_ARR + TY_STRUCT`
  is 3000 and `TY_REF` was 3000, so `[Body]` was read as `&str` and `positions` was declared
  `krt_str* bodies`. An additive type encoding has to keep its reserved bases above the sum of the
  parts, and `TY_REF` is 100000 now. This is the same class of bug as R87-03's table: a constant that
  was right when it was written.
- **R88-03** `&(T){expr}` is not portable C for a struct — gcc reads the brace as one initialiser per
  member and hands a `double` a struct. `&(T[1]){expr}[0]` is, and it is what both the `&` operator
  and a method on a value now emit. The rule was found by a four-line gcc probe, not by reading the
  standard, and the probe is worth repeating before any other compound literal is added.
- **R88-04** Five builtin names a downstream compiler had never emitted were calling functions the
  runtime header does not define (`krt_min`, `krt_max`, `krt_pow`, `krt_contains`,
  `krt_starts_with`). A name in a builtin table is not a lowering; the crate that uses it is. They
  are inlined exactly as `cgen.rs` inlines them.
- **R88-05** `abs` on an `f64` was `krt_abs` — an `int64_t` function — so `abs(dE)/abs(e0)` printed
  `0` for `1.46e-13` and the demo claimed a perfect integrator. A numeric difference of one line in
  twenty is exactly the kind a gate that masks timings still catches, and it did.
- **R88-06** `tests/agree.ps1` compared refusals by their sentences. Two different front ends do not
  share a vocabulary, so a refusal now agrees when both exit 65 and both say why, with the two
  sentences printed; one engine accepting what the other refuses is still red. The change is written
  down here because a gate rule that loosens without a line in this log is a gate rule that rots.

## Pass 89 — v0.65, the compiler reaches `raytracer`, and an image learns a brace (`12 § 8.45`, `§ 8.46`)

- **R89-01** A closure is the one place where a C emitter cannot be a translator: the language has a
  value that names the frame it was written in, and the target has a function pointer and no frame.
  The shape chosen here — a union of every capture type, one static slot per possible capture, a comma
  expression at the call site, a local copy at the top of the body — costs nothing at run time and
  names its own limits in the document instead of in a bug report: a written capture does not write
  back, and a captured reference is refused.
- **R89-02** `let mut img = [];` is typed `[i64]` because an empty literal must have a type, and the
  first `push` is what says otherwise. That is a *sorting* problem, not an inference one: the type is
  already written down, and `learn()` refines the nearest binding in place. A second inference pass
  would have been the wrong answer to a five-line bug.
- **R89-03** Gate 13 was handing the evaluator a `$cases` row's arguments as its own options:
  `raytracer` ran on its defaults (168 × 96) while the binary it was compared against rendered
  240 × 135. A comparison gate that can be satisfied by rendering the wrong picture is worse than no
  gate; `sep = $true` puts `--` in the right place.
- **R89-04** The escape `{{` / `}}` was in `karat run` from the beginning and in an image never. The
  reader met `{{`, noted "text, not a slot", skipped both bytes and copied the pair — the comment was
  true of the slot scanner and false of the piece. The fix is that an escaped brace is the *first
  byte of the pair*, which needs no decoder. This is the third defect in this series that was a
  scanner stopping one byte early or late (R60-02, R62-01), and the lesson is the same each time: the
  state a loop carries (`start`) has to move with the cursor.
- **R89-05** A gate found it, not a reader: `karatc` grew a `}}` in its own source and `gui-demo`'s C
  came out one byte different from the two builds of one compiler. `tests/agree.ps1` exists for
  exactly this, and the run that caught it is the run that would have hidden it if the crate had been
  on the `$built` list instead.

- **R89-06** The three census gates scanned `examples`, `vendor` and `bootstrap` with `Get-ChildItem
  -Recurse`, so every `.krt` a probe or a gate ever wrote into a `target/` directory joined the count:
  65 files was 57 files plus eight leavings, and the token count moved without a source file moving.
  All three filter `\target\` now and report 58 files / 135,613 tokens / 976 items / 624 functions /
  12,465 statements — the count of the repository, which is what a canonical number is supposed to be.
## Pass 90 — v0.66: the accelerator pair enters the subset, and one line says what a check did

- **R90-01** `compute` and `accel` were the whole remaining content of gate 13's `$built` table, and
  the table is the only place in this repository where a crate is measured by an engine that is not
  the one being improved. An empty table is a better artifact than a short one, but only if the
  summary says so: `0/0 built by the c backend` reads like a gate that skipped a step. The clause is
  conditional now, and the gate prints `8/8 crates compiled by karatc and identical to karat run, 4
  refused by name` — every crate the `c` backend accepts, the compiler written in Karat accepts.
- **R90-02** The reason `par_run` and `gpu_run` were missing is that they are the one place where the
  language surface is a *scheduling* claim and not a numeric one, so lowering them badly would not
  show up as a wrong type. `par_run` lowers to `krt_par_run` and `gpu_run` to `krt_gpu_run` with an
  empty program; the runtime's own fallback then runs the chunks on every core. The answer is the
  same integer `accel` demands from all three of its last lines, and `agree` is what says so.
- **R90-03** Writing a Karat kernel to OpenCL from `karatc` was considered and refused, on the
  grounds that a token-level translator cannot type a `let` and would therefore emit a comparison
  that compiles and returns a different number. `12 § 8.47` names the deviation, the crate that
  would have caught it (`accel`'s `agree` line), and the engine that still does the translation
  (`karat build`, `12 § 9`). A missing feature with a sentence beside it is a task; a silently
  approximate one is a defect this project cannot recover from.
- **R90-04** `gpu_device()` is lowered although nothing in the subset needs a device, because it is
  the call that makes a binary tell the truth about the machine it is on: a `karatc` build prints
  `GeForce RTX 3060 Laptop GPU`, and the evaluator prints `none (interpreter)` because it has none.
  That difference is a property of the engines, not a bug, so gate 13's row carries
  `mask = '(?m)^device\s+.*$'` and the reason in the row's comment — a masked line has to be named
  on the row it hides, or the mask is a lie with a regex.

## Pass 91 — v0.67: the accelerator builtins enter an image, and one address becomes a string

- **R91-01** `cores`, `par_run`, `gpu_run` and `gpu_device` were refused by one sentence, and the
  sentence was true: they need a thread pool and an OpenCL loader, and this compiler's runtime is
  instructions. What it was not true about was the *requirement*: `12 § 9` asks the three columns
  for one integer, and the integer is the evaluator's own split — which the evaluator computes
  sequentially, in a program with no threads at all. Closing this gap therefore needed no thread
  pool, only the decomposition, and the crate that measures it (`accel`) already prints whether the
  three answers agree. A refusal that names a host is right until someone notices the host is not
  what the answer depends on.
- **R91-02** The split is emitted as one-operand `imul` (a 128-bit `rdx:rax` product) followed by
  `idiv` on that pair, because that is `chunk_bounds`. The 64-bit `imul`/`div` pair is shorter to
  write and answers a different number once a span near `2^63` is multiplied by `n` — the same
  class of bug as R88's interval arithmetic and R59's overflow, in a place no fixture in this
  repository would reach. The 128-bit form costs three bytes and cannot be wrong.
- **R91-03** `work` stays a name. Resolving it with `fn_find` and emitting `call rel32` inside the
  loop means no function values, no pointer marshalling and nothing to load at run time; a value
  would have needed a type the language does not have, which is exactly why `12 § 9` writes the
  fourth argument as a path rather than as an expression.
- **R91-04** `println!("device   {}", gpu_device())` printed `123404416`. `{}` chooses between
  bytes and a number by scanning the piece, and the scan's list of names that answer a `str` did
  not include the one that had just been added. No diagnostic, no crash, a plausible-looking
  integer — R57-01's species exactly (a `str` parameter printed its address). The list is a static
  one in a compiler with no type pass, and every name added to the language surface has to be added
  to it in the same change or the next `{}` prints a pointer.
- **R91-05** A tenth import means three hand-maintained constants agree: `ILT_SIZE` 96, `HN_SIZE`
  158 and the offsets 16, 28, 42, 56, 68, 82, 96, 114, 132 inside it, where 114 + 17 rounds up to
  the even 132 and 132 + 26 ends at 158. They are a table a reader can add up, which is the only
  reason a hand-built `.rdata` is defensible; `bootstrap/karatn.ps1` would have said so on the
  first row if any of the three were off by four.

## Pass 92 — v0.68: a whole struct prints, and the shape of "the sentence three engines must share"

- **R92-01** `{}` on a struct was answered three ways: `karat run` printed `P { x: 1, y: 2 }`,
  `karatn` refused it with a number, and `karat build` emitted `krt_put_s(p_2, 0, 0)` — a block
  handed to a function that takes a string, i.e. a `cc` error rather than an answer. The refusal was
  the *defensible* one and the third was the defect: a diagnostic a reader can act on beats a
  compiler error in the middle of a build, and both are worse than the rendering, which needed no
  new data at all — the type table already held the field names and the kind of each. A backend's
  "I cannot" should be a sentence, and the sentence should be checked against what the backend
  already knows.
- **R92-02** The first working version printed the right bytes and then died with `0xC0000005`. The
  branch wrote the rendering straight to the stream and fell through into the object path, which
  handed the block to `__wstr` as if it were a string object. `P { x: 7 }` came out perfect and the
  process was dead: a *correct* line is harder to argue with than a wrong one, because the line is
  the only evidence a reader has. What found it was `objdump -d` on a three-line fixture — after the
  last `call __wstr` the code went on into `mov [rbp-16], rax` with `rax` holding a byte count. The
  lesson is mechanical: when a feature "works" and the program dies, disassemble before theorising;
  the emitted code says which path was taken, and the source says which one was meant.
- **R92-03** `ty_kind` recorded `KIND_ARR` for `[str]` and for `bytes`. The first printed element
  *addresses* in the shape of numbers inside a struct field, the second printed a buffer's elements
  where `karat run` prints `[3 bytes]`. A kind is a claim every consumer relies on, and two of them
  were false; the second-order damage is the interesting part — the moment `[str]` told the truth,
  `s.push("ka")` became a parse error (`check 63`) because `sym_arr` had been written against two
  of the three kinds that hold an array. `sym_arr` answers three now, and `bytes` is deliberately
  outside it because its `x[i]` is `byte_at`.
- **R92-04** `{:?}` was refused with the same `check 98` as a fill character or an alignment this
  subset does not carry. It is the form a reader writes first when a struct will not print, and the
  interpreter has no Debug-only rendering at all (`fmt_float`, and `01 § 19` lists none), so the
  refusal was charging a reader for a distinction the language does not make. A width on a struct
  *is* still refused, by number, and gate 9 has the row.
- **R92-05** No example in this repository prints a whole struct, which is why the `c` backend's
  invalid C survived from the day structs were laid out: `check` does not type a `{}` slot against
  the printer, and no gate ever handed one to `cc`. The fix came with the second engine's rendering
  (`krt_show_S_<n>` per struct, `str_of` naming it, `krt_show_*_arr` for the arrays that had the
  same defect) plus the f64 sentence — `{}` on an integral double keeps its `.0` — in one runtime
  function three printers call. That moved `bootstrap/karatc/tests/t03-struct.expected` from
  `len2 25` to `len2 25.0`: the checked-in expectation had been pinning the *old* answer, which is
  the failure mode rule 9 exists for, and the new text was taken from `karat run` before the
  compiler was run.

## Pass 93 — v0.69: the third engine's silence, and what a refusal owes a reader

- **R93-01** v0.68 fixed `{}` on a struct in two engines and this pass found the third still wrong in
  the worst way available: `karatc` exited **0** and wrote 603 bytes of C containing
  `krt_put_i64(p_1, 0, 0)` — a block handed to an `int64_t` parameter, and no print anywhere in the
  output. Not a wrong line, not a refusal: a compiler that reported success and produced a build
  error in `cc`. The mechanism is the one R92-01 named and did not finish: `put_head`'s chain of
  type tests ended in the integer branch, and a fallthrough that has never been reached is a decision
  nobody made. **The rule this pass adds**: when one defect is found in *n* backends, the remaining
  ones are found by *probe*, not by reading — a one-crate probe printing each kind found this in
  under a minute, while reading `put_head` shows only the branches that exist, which is exactly the
  blind spot.
- **R93-02** `karatc` has no diagnostic registry: its refusals are sentences it prints while it
  writes, so "refuse by name" means the emitter must be able to *say* the name — the struct's and the
  field's, at the point where it decides it cannot render them. That is a stricter requirement than
  `cgen`'s, which refuses in Rust with the whole AST in hand. A refusal that reads `check 63` charges
  the reader a lookup; a refusal that reads ``a printed struct field `bg`: a Color or a Rect has no
  rendering here`` is the whole answer, and the price is that the name-mangling tables have to be
  usable from inside the printer.
- **R93-03** No fixture in this repository printed a whole struct until v0.68, which is why the
  third engine's invalid C survived four deliveries: `check` does not type a `{}` slot against the
  printer, and gate 9's four programs never asked. The fixture is part of the feature, not
  documentation of it — `t03-struct.krt` grew to `Tag`, `Row`, a nested value, a width, `{:?}`, an
  `[i64]`, a `[str]` and a `bytes`, and gate 9 now compares six lines of it against three engines at
  once. A feature whose only evidence is a probe in `%TEMP%` is a feature the next delivery can break
  for free.
- **R93-04** `gcc` reported `krt_show_i64_arr` as an implicit declaration while the definition sat in
  the header the `#include` names — because `#include "krt_runtime.h"` searches the *includer's*
  directory first, and `%TEMP%` held a 37,481-byte copy of that header from 12/21. Nothing in the
  repository was wrong. The lesson is about where generated C gets compiled: a scratch directory is
  part of the build after the second time it is used, and a diagnostic that names a symbol the header
  defines is a question about *which* header, never about the symbol.
- **R93-05** A literal brace in `karatc`'s own source is a compile error in `karat build`, because
  the format parser reads ` {` as a slot that never closes (`unterminated { in a format string`).
  This is the second time braces interacted with the self-hosting chain and the *other* direction from
  § 8.46: that one was the runtime reading `{{` from a program's format string, this one is `cgen`
  reading `karatc`'s own source. The renderer writes `print_char(123)` / `print_char(125)` with the
  reason beside them, and the `{{` form used elsewhere in the file could not carry a string that also
  ends in a brace — which is worth writing down, because `{{` looks like the general answer and is
  only half of it.
- **R93-06** `put_tail` decided the closing `)` by asking whether the argument was a `str` — an `if`
  with one arm for the one case that had ever been tried, the same shape as R93-01 one line down.
  Four more kinds make that a predicate (`paren_ty`: bool, bytes, struct, `TY_ARR..TY_REF`), and the
  next rendered kind is one row in it rather than a fifth call site inventing its own opinion. When a
  dispatch and its closing parenthesis are written separately, they drift; one question with one
  answer is cheaper than two questions that must agree.
## Pass 94 — v0.70: one token, four readers, and the test only a pixel could pass

- **R94-01** `examples/gui-app` had never run on any engine, and the first reason was not a language
  feature: its manifest named `ui = { path = "../../vendor/ui" }`, so every loader parsed
  `vendor/ui/src/lib.krt` before the program and stopped at a tuple on line 56. The manifest is part
  of what a crate means (`12 § 8.23` is where the boundary is written), and a dependency copied from
  a crate written before that boundary existed is a defect that reads like a parse error in somebody
  else's file. `check` was green the whole time, because the checker is the whole language and the
  loader is the subset — the two answer different questions, which is exactly why a `check`-clean
  crate can be unrunnable on all three engines at once.
- **R94-02** `Color::rgb_u24` and `Color::gray` existed in the evaluator and in neither C backend:
  `ui_static` and `emit_native_new` each held the four constructors a demo had used. That is the
  third instance of one shape (R93-01 one line down, R93-06 in a parenthesis): a table built from
  what has been tried rather than from what the language defines. Six rows each now, with the arity
  tables beside them, and the runtime functions they name defined once per platform branch.
- **R94-03** `print_num` emitted a numeric literal by copying its *text*, and a text that carries a
  suffix is not a number: `0xff5f57u32` became `0xff5f5732`. Exit 0, legal C, `cc` silent, a frame of
  exactly the right size in exactly the wrong colours. Two lessons, and the second is the general
  one: a literal's text and its value are different objects (the `c` backend parses to an `i64` and
  has never had this bug), and "it compiled and ran" is not evidence that the code says what the
  source says when the difference is a digit.
- **R94-04** `karatn` refused every suffix (`42u32` → `cannot parse near byte 26 (check 32)`). The
  subset's front end is the third reader of a literal in this repository, so the twelve names landed
  in one function (`skip_suffix`) called from both exits of `expr_term`, rather than as a second
  rule at the second call site. `tests/native/n25-sized` is the fixture, and it names what it
  deliberately leaves out, because a fixture that measures four features reports one.
- **R94-05** Only the frame could have caught R94-03: the compiler exited 0, `cc` exited 0, stdout
  was identical, the exit status was identical, the file size was identical to the byte. Gate 13
  compares stdout and gate 14 compares pixels; the bug lived in the gap between them, and the
  section this delivery added to gate 14 is the answer — three engines, two frames, byte for byte.
  A gate whose comparison is text cannot see a colour, and a drawing crate's correctness is a colour.
- **R94-06** `gui-app` had sat in gate 13's refusal table since v0.44 with a reason beside it that was
  not a language gap. The table's purpose is right — the boundary of the subset is a row in a script
  — but a row whose reason is a stale manifest is a promise nobody was keeping, and the delivery that
  moved it out found three real bugs behind it. A refusal row deserves the same review as a claim.

## Pass 95 — v0.71: the third reader's method table, and a predicate renamed before it lied

`str.contains` was specified (`docs/01-language.md`), answered by the evaluator and lowered by the
`c` backend; `karatn` stopped at the call with `check 63`. This pass added the machine-code routine
and reviewed the shape of the gap rather than only the instruction encoding.

- **R95-01** The type predicate was `rt_is_starts_with`, and it matched exactly one method name.
  The moment a second bool-returning string method (`contains`) needed the same answer — "is this
  call a string value or a bool?" — keeping the name would have left a function called
  `starts_with` answering for two methods. It is `rt_is_bool_method` now and matches both names at
  the one place the scanner decides. A predicate named after its first row is a table that has not
  yet admitted it is a table; the second row is the cheap moment to rename it.
- **R95-02** The runtime label space is a fixed budget: labels 183–198 belonged to the string
  routines and `LBL_FIRST = 200` was where user labels began. `contains` needs seven labels
  (entry, two loops, the mismatch step, two answers, done), so `LBL_FIRST` moves to 208 in the same
  change rather than borrowing a number above it that user code would also take. The reset at the
  end of emission (`S[S_NLBL] = LBL_FIRST`) is what makes the move sufficient; the fixpoint and
  every fixture passing is the evidence that no label was shared.
- **R95-03** The edges are the specification, not the loop: an empty needle is found at position 0
  (`str::contains("")` is true), and a needle longer than the hay is false before the first
  compare. Both are rows in `strmeth.krt`, and both expectations were taken from `karat run` before
  the image ran (rule 9) — a hand-written expectation for the empty case is exactly the kind of
  "obvious" answer that differs between substring conventions.
- **R95-04** The fixture is an existing one. `strmeth` is the table of string methods the direct
  backend compiles, so `contains` belongs beside `starts_with` and `split`; a new crate would have
  measured the loader instead of the method. Extending it moved the census (one fn and seven label
  items; 643 functions / 12,986 statements) and the recorded image sizes, and those numbers move in
  `docs/00` and `docs/12 § 8.52` in this same commit.
- **R95-05** `ends_with` and `replace` were considered and not added: neither is in
  `docs/01-language.md` and no example calls either. A backend gap is a reason to implement a
  specified construct; it is not a reason to grow the surface beyond the spec. They stay absent
  until the language names them.

## Pass 96 — v0.72: the mirror method, and the three tables a string method lives in

`str.to_upper` was the last method `docs/12 § 8`'s list named that the direct backend did not
lower, while `to_lower` sat three hundred lines away. This pass reviewed why the pair drifted
and what `+224` costs a reader.

- **R96-01** A string-returning method is one row in *four* places — the dispatch and each of the
  three scanners that answer "is this piece a string?" — and nothing in the language makes those
  four agree. `to_lower` had all four; `to_upper` had none, so the compiler would have accepted
  the call only after the dispatch, and then printed an address. The fix added the row to all
  four in one edit, and the review note is that the four lists should be one list the moment a
  fourth reader appears.
- **R96-02** `+224` instead of `-32` is the encoder's vocabulary showing through the source: there
  is `x_add8` and no `x_sub8`, and `add al, 224` is `add al, -32` in a byte. Writing a one-use
  `x_sub8` would have been a fourth function in the census and a second way to say the same
  thing; writing `-32` through `tb` would have been wrong, because `tb` stores the value it is
  given and the mask happens later. The comment on the line says the arithmetic, so the next
  reader does not have to reconstruct it.
- **R96-03** The mirror is worth keeping as a mirror: `emit_upper` is `emit_lower` byte for byte
  except the range constants and the sign. Two routines that differ in two constants are one
  routine with two parameters in any compiler a person would write next, and the review records
  that the pair is a candidate for a shared body if a third case (`to_title`, say) ever appears —
  not before, because two is not a pattern.
- **R96-04** The fixture line tests all three edges at once, including the empty string, whose
  answer is a trailing space in the output. An expectation written by hand would have dropped
  that space; the rule that the expectation comes from `karat run` first is what kept it.

## Pass 97 — v0.73: the PNG encoder, and a scanner that read `>>` as two comparisons

- **R97-01 — the kind scanner, not the encoder, was the bug.** The evidence that settled it was
  one file printing `y true` from a `let` and `call 4660` from a function call over the same
  shift: the code path was correct, so the defect had to be in the pass that decides what a piece
  *is*. `cmp_is_bool` read the second `>` of a pair against the following space. `fixed` — one
  branch advances two bytes on a pair, and the fixture's four printed numbers are unchanged from
  what the format implies.
- **R97-02 — the gate must not trust the compiler it is testing.** Byte-identity across three
  stages and against `karat run` proves agreement, not correctness; two engines can share a wrong
  CRC. The gate therefore recomputes every chunk CRC, inflates the zlib stream with an outside
  library, recomputes Adler-32 and compares the pixels. `kept` — this is now the shape every
  encoder in this repository is checked in.
- **R97-03 — there is no 256-word CRC table, on purpose.** A table built at run time is a second
  loop and 2 KB of image for 1,040 bytes of data. If a crate ever encodes a megapixel frame the
  trade flips, and the note in `12 § 8.54` is where that would be reopened rather than silently
  reversed.
- **R97-04 — `>>` is still not what the subset has, and this is not the change that adds it.**
  `expr_shift` emits `shl`/`sar` and has for several deliveries; the fixture's halving is written
  `/ 2` because that is what the *previous* fixture could compile, and both spellings are now
  covered by the same file. A reader who takes `12 § 8.54` as "shifts were added in v0.73" is
  reading the section backwards; the defect was in what `{}` called the value.
- **R97-05 — the `ui` refusal is unchanged.** `00 § Open` keeps one item and `uses_ui` still exits
  65 with `docs/12 § 8.25` in the sentence. What v0.73 removes from that item is the *encoding*
  half of a headless frame; the device context, the font, the display list and the message loop are
  still missing, and no document may describe a window as working on `karatn`.

## Pass 98 — v0.74: a fixed-point print, and the control word that outranked the x87

- **R98-01 — the wrong answer was a correct answer about a different number.** `91.895` is stored as
  91.89499999999999602…, and `format!("{:.2}")` rounds *that*; multiplying in `double` first lands on
  exactly 9189.5, and ties-to-even then answers 9190. `fixed` — the print now scales in the x87,
  whose 64-bit significand sees the difference, and the fixture's line is compared against the
  interpreter byte for byte.
- **R98-02 — x87 was not enough, and the reason is inherited state.** The first build printed 9190
  again; `info float` showed `0x027F`, precision control = double. Any precision work done in this
  backend must set the control word and restore it, because the value belongs to the process and
  every `f64` the caller prints afterwards inherits whatever is left behind. `kept` — this is a rule
  now, not a fix.
- **R98-03 — the `disp8` that overwrote a return address.** Slot 160 was written as `0x60`, i.e.
  `[rbp+96]`, and the frame's caller died at `ret`. The bug is in the encoder's willingness to accept
  any offset, so the constraint (1..128) is in the doc comment of `x_fld` where the next encoder will
  read it, not only in the call sites that happen to be right today.
- **R98-04 — the fixture is a formatting file, and that is deliberate.** Every previous fixture in
  `bootstrap/karatn/examples` exercises a *construct*; this one exercises the printer, because the
  printer is where two engines silently disagree — `{}` on `1.0`, `-0.000` from `{:.3}` on a negated
  zero, a struct's `Debug`, `join`, `repeat`, `parse`, `{{ }}`. Sixteen lines, 303 bytes, taken from
  `karat run` before the image existed (rule 9).
- **R98-05 — what this does not do.** No `EndsWith`, no exponent form, no locale, no rounding other
  than half-to-even at the last place: the printer's contract is the interpreter's `{}`/`{:.N}` text
  and nothing wider. And the numbers in every document moved by exactly the eight encoders and the
  two rewritten sites: stage 0 636,928 → 640,000 B, fixpoint 768,512 → 772,608 B, the C route
  685,877 → 688,782 B.
## Pass 99 — v0.75: `to_fixed(0)`, the other half of the same printer

- **R99-01 — two paths for one call is a divergence waiting to be found.** `{:.0}` went through
  `LBL_KFIX`, which tests N before writing the point; `to_fixed(0)` went through `LBL_F2S`, which did
  not. Neither was wrong *about its own case*, and no fixture had ever asked the second one. `fixed`
  — `LBL_F2S` tests N as well, and the fixture now carries the line.
- **R99-02 — the `{}` path was not collateral damage, and that was checked rather than hoped.** Its
  N == 0 branch only ever dropped a trailing point, so a string without one passes through it and
  the `.0` is still appended for an integral double. `fmt.krt` prints `1.0`, `0.0`, `100.0` and
  `-2.5` on a line above the new one, which is the regression this would have caused.
- **R99-03 — `to_fixed` calls `LBL_F2S`, not `LBL_KFIX`, and v0.74's text said otherwise.** The
  sentence "`to_fixed` shares `LBL_KFIX`" was in `docs/12 § 8.55`, `docs/00`, `CHANGELOG` and
  `AGENTS.md`; it now reads "the first of which `to_fixed` calls". A wrong sentence about which
  routine a name reaches is a claim a reader cannot check without already knowing the answer.
- **R99-04 — the probe is the artifact worth keeping, and it leaves three named gaps.** The bug came
  from one file of twenty unrelated shape assertions run through both engines, not from reading the
  printer again. The same run found three shapes `karat run` accepts and an image refuses with a
  byte offset: `{:^5}` (centre alignment, `check 98`), a method called on a method's result
  (`s.repeat(3).len()`, `check 63`), and a method on a float literal (`3.5.to_string()`,
  `check 63`). Each is a parser or runtime addition, so none is in this change; they are the next
  three items rather than a silent `check N`.
- **R99-05 — the numbers moved again, so they were re-recorded in the same commit.** stage 0
  640,000 → 640,512 B, fixpoint 772,608 → 773,120 B, C for `karatn` 397,198 → 397,628 B, tokens
  143,765 → 143,878, items 1,029 → 1,031, statements 13,196 → 13,205. Nothing else moved: the C
  route exe, `selfhost`'s 158,912 B and its FNV, `native`'s 323,584 B and every gate count are the
  same, which is how a reader can tell this was a printer change and not a backend one.
## Pass 100 — v0.76: what a call answers

Five questions against the change that closed the three shapes Pass 99 named.

- **R100-01 — "the pad routine twice" is checked against Rust's odd byte, not assumed.** `[{:^6}]`
  on `ab` and `[{:^7}]` on `abcdef` both put the extra space on the right in the interpreter, and
  both do so in the image now: the centre is `len + (w - len) / 2` with the spaces in front and then
  `w` with them behind, which is the arithmetic that produces that result and not a different one
  that happens to agree on even widths. `[{:^5}]` on `9` — the odd-width case in the other direction
  — is on the same fixture line. `kept`, and the fixture line is the evidence.
- **R100-02 — a kind that leaks between primaries is a misparse, so the slot is reset.** `S[S_MK]`
  is written by `rt_method_kind` and read by the next `.name(..)`; without a reset at the start of
  every primary, a statement whose previous piece ended in a method would make a following `.` look
  like a method on a string. `expr_prim` resets it as its first act. The failure this would have
  produced is not a refusal but a wrong lowering, which is the worse class. `fixed` before it
  shipped.
- **R100-03 — `.len()` was missing in two places, and only one of them said so.** The method itself
  was `check 63`; the *print decision* said nothing at all and printed an empty line, because
  `expr_is_str` sees a `str`-typed name and answers "text" before it looks at what follows. Two
  functions had to learn one name (`rt_method_kind` for the lowering, `rt_is_num` for the print),
  which is the same shape as `parse` and is why `rt_is_num` exists. `fixed`, and the empty line is
  the reason the fixture has a `len` shape rather than the probe.
- **R100-04 — a separator is text, and `rt_is_split` treated it as punctuation.** The scan for
  `.split(` stopped at a `,` at depth 0 without skipping a quoted run, so `split(",")` ended the
  piece and the binding's kind stayed the receiver's. This is the third scanner in this file to
  need the same rule (`lit_count` and `cmp_is_bool` are the others), and the rule is now stated in
  the comment where it bites. `fixed`.
- **R100-05 — the numbers moved for the third delivery running, and the same list was re-recorded.**
  stage 0 640,512 → 645,120 B, fixpoint 773,120 → 778,240 B, C route 688,782 → 691,854 B, C for
  `karatn` 397,628 → 400,607 B, stage 2 446,504 → 447,579 B, `karatn` 11,611 → 11,709 lines, tokens
  143,878 → 144,507, statements 13,205 → 13,274, `fmt.krt` 322 → 2,072 B of source and 425 B of
  output. What did *not* move is as informative: `selfhost`'s 158,912 B and its FNV-1a, `native`'s
  323,584 B, and every gate count — 132/132, 7/7, 25/25, 19/0, 9/9, 21/21, 6/6. A printer-and-parser
  change that moved the C fixpoint would be a backend change wearing a printer's name.
## Pass 101 — v0.77: a number array, and a bracket

Four questions against the change that closed what the nineteen-shape probe found.

- **R101-01 — one routine served two kinds because the caller had only one word to offer.** `LBL_JOIN`
  was right for `[str]` and read `[i64]` as pointers; the defect was not in the routine but in the
  absence of a second one, and the interpreter's `3129` on the same source is what makes it a
  divergence rather than a taste. `fixed` by a caller that converts first (`LBL_JNUM`), not by a
  branch inside `LBL_JOIN`, because the conversion allocates and the join does not.
- **R101-02 — a bracket did not answer, and the `.` after it had nothing to go on.** The `(` branch
  parsed and returned; every other branch of `expr_prim0` that can be followed by a method either
  sets a kind or is a name. The new answer is two questions that already existed rather than a third
  scanner, and `(5).len()` is refused on purpose: a number's "length" would be a load from its own
  value, which is the class of bug this delivery exists to remove. `fixed`.
- **R101-03 — the label band grew, and `LBL_FIRST` moved in the same change.** 212 was the first
  label user code may take; `LBL_JNUM*` takes 212–214 and the base is 215. A band that grows into
  the allocator's numbers fails on the crate that happens to need that many labels — the latest
  possible moment — so the comment beside the constant states the rule. `kept`.
- **R101-04 — the numbers are re-recorded, and the shape of the movement is stated.** stage 0
  645,120 → 650,240 B, fixpoint 778,240 → 784,896 B, C route 691,854 → 696,512 B, `fmt.krt`
  2,072 → 2,451 B of source and 425 → 463 B of output, `karatn` 11,709 → 11,812 lines and 277 → 278
  fn, the crate totals 607 → 608 fn and 356 → 357 goals. `selfhost`'s 158,912 B and its FNV-1a do
  not move: this change touches the direct backend's runtime and parser, not the C emitter.
## Pass 102 — v0.78: an element kind, a repeat literal, an arm without braces

Five questions against the change that closed what the twenty-shape probe found.

- **R102-01 — the array's element kind was one word for two element widths.** `KIND_ARR` meant
  "integers" and every reader took it at its word, so a `[f64]` element printed as the integer its
  bits are — the same defect class as `LBL_JOIN` in v0.77 and the same answer: a kind, not a branch
  inside the printer. `KIND_ARR_F64` is set at three places that can know (a literal whose first
  element is a double, a declared `[f64]`, a `let` that inferred one) and read at one (`is_f64_at`),
  and the conversion is a routine of its own so that `{}` and `.join` cannot drift apart. `fixed`.
- **R102-02 — `[v; n]` is a scan, and the scan has to know what it is not looking at.** A `;` inside
  a string is not the separator, so `arr_repeat_count` skips quoted runs — the same rule
  `rt_is_split` learned in v0.76, applied at the bracket rather than in a runtime helper. The count
  must be a literal because `karat run` says so in one sentence; an expression there is refused with
  the interpreter's own words rather than silently accepted by one engine. `fixed`.
- **R102-03 — two parsers with the same arm grammar, or one dispatcher.** The arm body and the
  function body are the same statement grammar; the first implementation would have been a second
  copy of `compile_body`'s chain. `compile_body` was cut in two — the loop and `one_stmt` — so a
  statement form added later is added once. The `end` word on `stmt_print` is the price: an arm's
  print ends at `,` and a body's at `;`. `fixed`.
- **R102-04 — the census is an oracle, so it has to be wrong in the same direction as the Rust
  walker.** An unbraced arm is one statement to `StC::stmt` (an arm body is a `Block` reached from a
  statement), and the Karat census had been skipping it as a bare expression; the batch caught it as
  the only mismatch in 61 files. Counting it the way the walker counts it — not the way the source
  reads — is the whole point of a second parser that shares no AST. `fixed`.
- **R102-05 — the numbers moved, and what did not move is the audit.** stage 0 650,240 → 664,576 B,
  fixpoint 784,896 → 801,792 B, C route 696,512 → 704,443 B, C for `karatn` 403,770 → 412,496 B,
  stage 2 449,115 → 452,632 B, `karatn` 11,812 → 12,079 lines and 278 → 283 fn, the crate totals
  608 → 613 fn and 357 → 361 goals, tokens 145,258 → 147,166, items 1,036 → 1,046, statements
  13,354 → 13,543. `selfhost`'s 158,912 B and FNV-1a `1DC04031E6BEE7B9` do not move: the C emitter
  was not touched, only its runtime header, regenerated in the same change. `kept`.

## Pass 103 — v0.79: an element kind learned at a `push`, a chain that continues, a field through an element

Five questions against the change that closed what the array probe found.

- **R103-01 — a kind written by `let` is a claim, and the first `push` is the second opinion.**
  `[]` says "integers" because that is the one element this compiler loads without being told, and
  a binding is where that guess is recorded; `push` is where a program says what it meant. The
  upgrade therefore happens in `push_kind` (asked before `expr` moves past the argument's first
  token, which is the only moment the argument's text is still addressable) and is applied after
  the store — and *only* when the slot still carries the plain array kind, so `let mut a: [f64] =
  []; a.push(1.0)` keeps the declared type instead of trading it for an inferred one. `fixed`.
- **R103-02 — a classifier that returns on the first struct mislabels what the whole chain answers.**
  `expr_struct_kind` is asked one question and must answer for the *end* of the chain, not the
  first hop; `b[i].p.sub(&s[i].p).length()` handed back a `Vec3` where the program holds a double,
  and the printer then dereferenced the double's bits into an access violation — the worst shape of
  defect here, because nothing was refused. The walk continues past the matching `)`. The scan
  counts depth over `(`/`)` and does not skip string bodies, which is the same known weakness the
  `[` scans have; it is written down in `12 § 8.59` rather than left for the next probe to find.
  `fixed`.
- **R103-03 — a silent wrong answer belongs on the same list as a refusal.** `operand_is_str` is a
  list of shapes — a slot, `name.field`, a method, an element of `[str]` — and the missing shape
  printed `5368725640` where the interpreter prints `ab`, with no diagnostic at all. The list is
  the design: every shape that can answer "this is text" is one branch, and a branch nobody wrote
  is a program that prints an address. `fixed`.
- **R103-04 — the expectation was written from `karat run` before the image was run.** `arrels`'
  five lines (`p 2.0 3.0`, `d 1.5 -0.25`, `n ab`, `chain 9.0`, `copy 0.0`) were taken from the
  interpreter first, per rule 9, and the gate's two places that name a fixture — `$expected` and the
  `foreach` list — were edited in the same change. A fixture in one place and not the other is a
  check that silently stops running. `fixed`.
- **R103-05 — the numbers moved, and what did not move is the audit.** stage 0 664,576 → 668,160 B,
  fixpoint 801,792 → 805,376 B, C route 704,443 → 705,467 B, C for `karatn` 412,496 → 416,069 B,
  `karatn` 12,079 → 12,183 lines and 283 → 284 fn (135 → 137 goals), the crate totals 613 → 614 fn
  and 361 → 363 goals, tokens 147,166 → 147,908, items 1,046 → 1,051, statements 13,543 → 13,617.
  `selfhost`'s 158,912 B and FNV-1a `1DC04031E6BEE7B9` do not move, because the C emitter was not
  touched and its runtime header was regenerated in the same change. `kept`.

## Pass 104 — v0.80: a clean batch, recorded

Three questions, and the first one is the one this project rarely gets to ask.

- **R104-01 — a probe that finds nothing is a measurement, and it needs a fixture to stay true.**
  Ten shapes that could each have been the next silent disagreement came back identical on the
  first compile. The result is only worth anything if a later change cannot quietly take it away,
  so the ten lines are a fixture (`ops.krt`) with the interpreter's bytes written down first
  (rule 9) and named in both gate places. `fixed`.
- **R104-02 — the two shapes worth naming are the ones where a backend is wrong without failing.**
  Signed division and modulo (`idiv` truncates, the remainder takes the dividend's sign — the same
  answer Rust gives) and a narrowing-then-widening cast chain (`-1 as u8 as i64` is `-1` from both
  engines). Neither is a syntax question; both are questions of whether the image computes the
  value the interpreter computed. `kept`.
- **R104-03 — the counts moved for a reason, and the reason is where a fixture lives.** A `.krt`
  file under `bootstrap/karatn/examples/` is a file the census and the diff walk and is *not* a
  file `karat check` counts, because a crate is its `src/`. So `census` 669 → 672 functions and
  13,617 → 13,646 statements, `diff` 62 → 63 files and 147,908 → 148,220 tokens, `shape` 1,051 →
  1,055 items, while `karat check` stays at 614 fn / 363 goals and every image size stays where it
  was: no compiler code changed. Recording both numbers is how the next reader tells a fixture from
  a feature. `kept`.
## Pass 105 — v0.81: a table where there were five numbers

Four questions about a change whose whole point is that a number stopped being written down.

- **R105-01 — a hand-written table is wrong before it is extended, and the wrongness is invisible
  when the next field is zero.** `VirtualAlloc` is twelve letters, so its hint/name entry needs
  `2 + 12 + 1 = 15` bytes rounded up to 16; the table gave it 14. It worked, for two years of
  deliveries, because the next entry begins with a two-byte ordinal of zero, which supplied the
  missing NUL. Nothing failed, so nothing was measured. `fixed` — and the reason it is `fixed`
  rather than `kept` is that the fix is not a corrected constant: `hn_off(idx)` is a prefix sum, so
  the entry cannot be the wrong size and the block cannot be the wrong total. A constant corrected
  by hand would have been `kept` with a note, because the next row would have broken it again.
- **R105-02 — the plan's number was wrong and the formula's number was right, which is the
  argument for the formula.** `00 § Open` predicted `OBJ_BASE` would become 64 for two DLLs. Two
  descriptors and a terminator is three rows of twenty, so it is 60. The plan was written before
  the code precisely so the discrepancy could be noticed and named, and what it demonstrates is the
  thing it was meant to: a number derived from a layout agrees with the layout, and a number chosen
  from a mental picture does not. `fixed` — the document now records both numbers.
- **R105-03 — where parity is impossible, the gate has to say what it is instead.** `user32` has no
  face in `karat run`, so `GetSystemMetrics` cannot be made to print the interpreter's line. The
  gate therefore asserts the *bytes*: two descriptors and a terminator, both DLL names, eleven
  names in slot order, every ILT slot mirrored in the IAT, ordinal 0 and a NUL on each entry. That
  is weaker than parity in one sense and stronger in another — it is the only check in this tree
  that reads the import table at all — and the second opinion is the loader, because an image that
  names an export its DLL does not have does not start, and every fixture is run. `kept`, with the
  sentence "this is a structural assertion, not a parity check" written into the gate's comment so
  a later reader cannot mistake the one for the other.
- **R105-04 — the numbers moved in the way the shape of the change predicts.** stage 0 668,160 →
  666,112 B (284 → 297 fn), fixpoint 805,376 → 802,816 B, C route 705,467 → 704,506 B, C for
  `karatn` 416,069 → 416,602 B, `karatn` 12,183 → 12,292 lines and 137 → 143 goals, crate totals
  614 → 627 fn and 363 → 369 goals, tokens 148,220 → 148,362, items 1,055 → 1,068, statements
  13,646 → 13,687. `karatc` as machine code stays at 292,864 B and `selfhost` at 158,912 B with FNV-1a
  `1DC04031E6BEE7B9` unmoved, because no C emitter was touched. The fixpoint is **2,560 B smaller**
  while the compiler is 13 functions larger, and that is the shape of what a table replaces: the
  ILT, the IAT and the hint/name block were thirty `h64`/`h16`+`wstr` calls written out in `build()`
  and are three loops now. `.text` is 795,136 B raw (794,665 B of code, ending on a 512-byte
  boundary and `.rdata` beginning at 796,160), so a code change of a few thousand bytes moves the
  whole `.rdata` by whole 512-byte pages — which is why an image can shrink while the source grows.
  `kept`.
## Pass 106 — v0.82: `.len()` in every engine, and three answers for one word

- **R106-01 — the backend that refused every method had refused the one method `§ 4` lists first.**
  `12 § 8.8`'s table row said "structs, methods, closures" and the Rust direct backend put those
  words into one branch: `Expr::Method(_, _, _) => Refused::new("a method call")`. `§ 4`'s list of
  methods the `c` backend knows begins with `len`; the interpreter has answered `s.len()` and
  `a.len()` for longer than `tests/native` has existed; `karatn` reads `a[i].len()`. So the direct
  backend was the only engine in the tree that could not compile a `str` length written as a
  method, and this section's own inversion (`§ 8.25`) is exactly that: the Karat-written compiler
  accepts forms the Rust one refuses. Found by writing `.len()` in `bootstrap/karatn`'s source and
  reading the refusal, then working around it with `len(...)`. `fixed` — one arm, both in `ty_of`
  and in `expr`, and `n26-strlen` is the check.
  
- **R106-02 — two engines answered and two refused, and the layout decided.** `b.len()` on a
  `bytes` was refused by the `c` backend (its table keys on `Ty::Arr(_)`; a `bytes` is
  `Ty::Bytes`) and by the interpreter (`bytes has no method `len` `, as it stood before this change), and accepted by the direct
  backend, which cannot distinguish a `bytes` from a `[i64]` because they are the same value shape.
  `karatn` had answered it since v0.76, so it was not two refusals against one acceptance but two
  against two — and the argument that decides is the layout (`01 § 19`): a byte buffer counts its own
  count word, and `len(b)` has always meant that.
  Fixing it *upward* — `(Ty::Bytes, "len") => krt_bytes_len(..)`, the function the builtin already
  used, plus a `Value::Bytes` arm in the interpreter — makes the one load the answer everywhere.
  `fixed`, and the fixture puts `set_byte(b, 0, 0)` in front of the buffer first, so a `strlen`
  that stopped at the NUL would print `0` where the count is `16`.
  
- **R106-03 — a refusal that names nothing is a refusal a reader has to bisect.** The old message
  was the same four words for `push`, `split`, `to_fixed` and a struct method. `§ 4` says "a refusal
  names the construct, not just the line", and the direct backend was not doing it. It says
  ``the method `push` `` now, and `.len()` on an `i64` says what it needs rather than what it got.
  `fixed`.
  
- **R106-04 — the doc that makes `.len()` legal on a buffer is `12`, not `01`.** `01 § 19` names
  `len(b)`, `byte_at`, `set_byte`, `write_bytes`, `read_bytes` and never a method on a buffer;
  `01` has no method table at all. So the sentence that a `bytes` answers `.len()` had to be
  written where the method tables live — `12 § 8.62` and the `8.8` row — and `01` left alone
  rather than given a new normative claim in passing. `kept`, and recorded here because the next
  method added to three engines will raise the same question: `01` is normative for programs, `12`
  for what the backends lower, and a method that exists only to make one backend total belongs in
  `12` with the parity row that proves it.
  
- **R106-05 — `11 § 2`'s file-size table had three wrong rows and was missing the file the
  backend lives in.** Measured `wc -l` on this checkout: `parse.rs` 978 listed / 1,179 actual,
  `interp.rs` 1,371 / 1,613, `cgen.rs` 2,789 / 5,786 — the `c` backend had doubled since the row
  was written — while `lex.rs` 262, `ui.rs` 675 and `png.rs` 92 were right, and `native.rs` (3,347
  lines) was not a row at all. The same section's "`karat.exe` 839 KB" is also from another
  checkout: 1,155 KB here. `fixed` in the same change — all six rows re-measured, `native.rs`
  added, the binary re-measured, and `AGENTS.md`'s repo map given the same five counts (262 /
  1,613 / 675 / 92 / 5,786, with `native.rs` at 3,347) — because a table corrected where it was
  noticed and left wrong where it was not is the failure this item is about. The measure is
  `wc -l`, the one `bootstrap/karatn`'s own row already uses.

## Pass 107 — v0.83: `ui` answers by name, and the answers are two types and three refusals

- **R107-01 — a module refused whole is a module whose missing part nobody can name.** `§ 8.25`
  ended on `this crate draws with `ui`, which needs the window host`, one sentence for five names
  and for any crate that so much as mentioned one. `12 § 8`'s own rule is that a refusal names the
  construct; the module was the last place in the file that did not. `ui_scan` reads the import as
  syntax now and `ui_code`/`ui_name` answer each name — two of them lowered, the rest refused with
  their own sentence — so `examples/gui-demo`'s answer got shorter (`ui::App`) and a crate that
  imports `ui::{Color, Rect}` compiles. `fixed`, and the cost is one row in the table per name
  added: the table is the inventory, and an inventory is the point.

- **R107-02 — the false refusal came back in the same file it was fixed in.** `Color::WHITE`'s
  check was a `deq` over the whole source, and the fixture that documents the type is a `.krt` file
  whose comment says `Color::WHITE` — so the fixture refused itself. v0.43 hit the same species on
  `ui::App` (`07` Pass 67, R67-08): a scanner that reads documentation as code. `ui_white` walks
  bytes and skips `//`, `/* */` and string literals now, and gate check `ui-comment` compiles a
  file whose comment names the constant and whose code does not, which is a check that can only
  pass for the right reason. `fixed`.

- **R107-03 — `App` is three letters and the matcher asked for two.** `ui_code` decided `ui::App`
  with `b - a == 2`, so every `use ui::{App, …}` fell through to the catch-all "a name this
  compiler does not know" row and `examples/gui-demo` was refused with the wrong sentence — a
  refusal that named a name the crate had not written. Found by asserting the sentence, not the
  exit code. `fixed`.

- **R107-04 — `use ui::*;` passed, because a glob has no name.** The reader skipped `::` and then
  looked for a name; on a `*` the else branch called `ident_end`, which returns the position it was
  given, so the scan reported "no unlowered name" and the crate went on to fail somewhere else, or
  not at all. A glob is the loudest possible claim that a crate wants the whole module, and it was
  the quietest. `byte_at(src, k) == 42` answers `5` before the name loop. `fixed`.

- **R107-05 — the driver ate the "no import" answer.** `ui_scan` returns `8` when a crate does not
  import `ui`, and the driver tested `if ui > 0`, so 8 took the refusal branch: every ordinary crate
  was refused with a `ui` sentence. The gate caught it as thirty refusals in a row, which is the
  shape a wrong predicate has when it is wrong at the boundary rather than in the middle. `ui > 0 &&
  ui < 6` now, and 8 means "compile it". `fixed`.

- **R107-06 — `-like` treats a backtick as a wildcard escape, and six assertions went quiet.** The
  new refusal patterns quote sentences that contain `` ` ``, so `-like "…`ui::App`…"` matched
  nothing and reported `False` for sentences the tool printed verbatim. Measured: `gui`, `bare`
  and `white` were `False` while `glob` (no backtick in its pattern) was `True`. Every assertion
  in the 4b block is `.Contains(...)` now, which is the operator the pattern deserved all along.
  `fixed`.

- **R107-07 — the comment check read the compiler's stdout, not the program's.** `ui-comment` was
  asserted against the `karatn` process output, so a successful compile printed `wrote …` and the
  expectation was a value the program prints at run time; `$null.Trim()` then ended the gate script
  itself with `InvalidOperation`. The check is `Start-Process` on the image with both streams
  redirected, then a file read. `fixed`.

- **R107-08 — the Rust backend is not three refusals short of `ui`, it is two features short of a
  struct.** The `ui` gate in `tools/karat/src/main.rs` was rewritten and every refusal sentence
  matched, and then `karat native` refused the crate for the two things the prelude needs: a
  `Color` parameter (`§ 8.8`, "the parameter type … is not in the direct subset") and `Color::rgb`
  (`the call `rgb(..)` is not in the direct subset yet`). Those are the features, not the gate, so
  the change was reverted whole (`git checkout -- tools/karat/src/main.rs`), the `n27-uitypes`
  fixture was not written, and `12 § 8.63` records the asymmetry — one compiler of three with the
  two types, and `§ 8.25`'s sentence still true of the other. `kept`, with the reason written
  down, because a reverted change that leaves no record is a change someone makes again.

- **R107-09 — `01` gets no sentence for two types.** `Color` and `Rect` are the window module's
  declarations, lowered from `vendor/ui`'s text by the backend, and `01` is normative for programs
  rather than for what each engine lowers. The rules they do follow — a field read is a slot read,
  a whole value prints as `Color { r: 10, g: 20, b: 30 }`, a cast to `u8` truncates the same way
  in three engines — are `12 § 8.63` and `12 § 8.8`'s columns, which is where the method tables
  already live (`07` R106-04). `kept`, and the item exists so the next person to add a `ui` name
  knows the question was asked and answered rather than overlooked.
## Pass 108 — v0.84: a `const` inside an `impl` is a value, and two refusals replace one

- **R108-01 — three engines, three different refusals of one line of `vendor/ui`.** `impl Color {
  pub const WHITE: Color = Color { r: 255, g: 255, b: 255 }; }` is an item by `01 § 3`, and each
  engine disagreed with it differently: the evaluator answered the name from three hardcoded
  strings in `Expr::Path` (and ``undefined name `P::ZERO` `` for a type the crate declared itself),
  `cgen` said ``cannot infer the type of `Color::WHITE` ``, `karatn` refused the name by a scan of
  the source, and `karat native` said a sentence whose second clause was false. Four refusals of
  one shape is not four bugs, it is one missing shape — so the fix is `Type::NAME` **in value
  position** in all three compilers, and `Color::WHITE` became a road test. `fixed`.

- **R108-02 — the false half of a truthful sentence.** ``the name `ZERO` in value position is not
  in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C`` has been printed since
  the direct backend learned `V::assoc(..)`, and for an `impl` *constant* it was false: the `c`
  backend refused the same name one line later with a type-inference error. A help line that
  promises another engine is a claim like any other, and this one is true now, which is the
  cheapest way to fix it. `fixed`, and kept honest by `tests/agree.ps1` running both compilers on
  the same source.

- **R108-03 — the print path was a miscompile that `cc` was reporting.** With `ty()` answering
  `Ty::Struct("Color")` for the constant, `println!("{}", w)` emitted `krt_put_s(w_1, 0, 0)`
  — `krt_put_s` takes a `krt_str` — and the "diagnostic" the author saw was `cc`'s. That bug was
  older than this version: `println!("{}", Color::rgb(1, 2, 3))` did the same thing, because
  `str_of` has a rendering for a struct a *crate* declares (`krt_show_S_…`) and no rendering for a
  runtime type. It is a refusal that names the type now, a row in `§ 8.8`, and the rendering it
  would take is written beside it. `fixed` as a refusal, `moved` as a feature.

- **R108-04 — `S_CURSD` was declared in v0.43 and never written.** The struct-constant table needed
  to know which `impl` declared the name, and the state word for "the struct whose `impl` is being
  compiled" was already there, at index 24, unused since the day it was added — a constant nothing
  sets is a comment. `scan_impl` and `parse_impl` set it on entry and clear it on exit, and the
  owner is the fifth word of the `S_SCONST` entry. `fixed`.

- **R108-05 — a refusal is deleted by closing the gap, not by widening it.** `ui_white` existed to
  find the one name the compiler could not lower, and it was careful work (it skipped comments and
  strings because v0.43 shipped the same false refusal once). With the feature, the scan and its
  fourth refusal code have no subject: keeping either would mean a program refused for a name the
  compiler now understands. Both are gone, and the prelude declares the three constants instead.
  `fixed`, and the gate's `ui-white` check became a positive one so the deletion is asserted, not
  assumed.

- **R108-06 — "twenty-four lines" and "353 B" were measurements, and both moved.** The prelude grew
  three `pub const` lines; `§ 8.63` said 353 B and `§ 8.64` says 535 B, measured by assembling the
  same literals the compiler assembles. A number in this repository is either re-measured in the
  change or stale, and the prelude's length is a byte offset every `ui` crate pays. `fixed`.

- **R108-07 — one shape lowerable and one not is a table, not a silence.** A number-or-string
  constant inside an `impl` still has no lowering in `karatn` (`S_CONST`, `S_TCONST`, `S_FCONST`
  are keyed by name alone), so it is `check 94` at the item — and both engines that read a value
  fold it, so `§ 8.8` and `§ 8.64` carry the row with the sentence it would take (an owner word in
  three tables). `kept`, with the gap named, which is what rule 14 asks for.

- **R108-08 — a fixture is a program, and both halves of a feature need one.** `ui-types` proved the
  two types; nothing proved a constant of a *user's* struct, which is the shape the change is
  actually about. `assoc-const.krt` is the thirty-fifth fixture: two `impl` blocks, five lines,
  an expectation taken from `karat run` first — value, field of the path, method on the value, a
  second type's constant, and a crate-level constant in the same program so the owner word cannot
  become mandatory by accident. `fixed`.
## Pass 109 — v0.85: half of `check 94` moves a row down, and the other half says why

- **R109-01 — the refusal was right about the missing word and wrong about the shape.** `check 94`
  said a constant inside an `impl` would need the name tables keyed by the owner, which is true —
  and it refused all three kinds at once, so a number paid for a string's problem. The number table
  grew the owner word and the number row moved from `check 94` to `yes`; the string and float rows
  did not move, and `§ 8.64`'s table now has one line per shape instead of one line for three.
  `fixed`, half of it.

- **R109-02 — a table indexed by name alone is a table that answers the first of two.** `A::N` and
  `B::N` are one name in two `impl`s, and `S_CONST` was `packed name → value`: the second registration
  would have found the first one and kept its value, silently. That is why the fixture carries one
  name in two `impl`s — the check fails for the right reason only if the owner word is read. `fixed`.

- **R109-03 — `const_find` answered a value, with `-1` for "no such constant".** Adding an owner
  argument made the register call site and the read call site disagree unless both passed the same
  word: the first pass registers with `S_CURSD`, the second visit asks with `S_CURSD`, and a
  crate-level read asks with `0`. Three call sites, one rule, written in the signature instead of
  remembered. `fixed`.

- **R109-04 — a guard deleted in halves is deleted twice.** The old refusal sat before the
  initialiser was classified, so narrowing it to "string and float" left the float branch
  unguarded: `1.5` starts with a digit, would have taken the crate-level float path, and been read
  by a name nobody wrote. The float branch has its own `check 94` now, and so does the string
  branch's opening byte. `fixed`, and the two refusal checks in the gate are a pair for exactly this
  reason.

- **R109-05 — a wider row is fewer rows, and the count belongs in the doc.** Each region keeps its
  span, so `S_CONST` going from two words to three takes 341 entries where it took 256. The other
  two tables are untouched and keep 144 and 128. The numbers are written down because a region that
  overflows silently overwrites its neighbour, and a capacity nobody wrote is a capacity nobody
  checked. `fixed`.

- **R109-06 — the fixture found a gap this version does not close.** `Body { n: 4 }.twice()` —
  a struct literal in receiver position — is `check 63` in `karatn`, while `karat run` and
  `karat build` both accept it. Writing the fixture as a chain would have turned a one-line check
  into a two-feature version, so the fixture binds a local first and the deviation is written in
  `§ 8.65` beside the measurement. `kept`, named, with what it would take.

- **R109-07 — a gate that grew by five checks and a table that grew by one row.** The fixture adds
  the three every fixture adds; the two refusals are new machinery, because no gate before this
  version asserted `check 94` for an `impl` initialiser by number and exit code. The count in
  `AGENTS.md` and `docs/00` moves with them, which is the only thing keeping a gate count honest.
  `fixed`.

- **R110-01 — a `kept` row is the next version's first line.** `§ 8.65` ended with `R109-06`'s gap,
  and the first thing the next version did was compile the program that gap described: `Body { n: 4
  }.twice()` prints `8` from `karat run` and now from an image. `fixed`.

- **R110-02 — the receiver's kind is per primary, not per walk.** `expr_member` looked like the
  right place to keep `S[S_MK]` current, and writing it there made a field read *inside an
  argument* — `len(p.v).to_string()` — announce the argument's kind as the receiver's. `S[S_MK]` is
  one shared word, so the effect was two failing fixtures (`strmeth` 56 B where 71 were expected,
  `http-demo` one table with the wrong bytes) and the whole write was removed rather than guarded.
  `fixed`, and the measurement is the two FAIL lines that made it visible.

- **R110-03 — `expr_struct_kind` read the literal and stopped reading.** `let b = Body { n: 4
  }.twice();` was marked a struct because the initialiser *starts* with one, so `{}` walked the
  answer `8` as a block address and the image took an access violation where the interpreter
  printed `8`. A binding records what the whole chain answers, and `chain_kind` is the walk that
  says so. `fixed`.

- **R110-04 — stepping over `}` needs the string bodies skipped.** `S { name: "}", k: 2 }.k` is one
  line a fixture can be written in, and a scan that counts braces without skipping strings ends the
  literal at the quote inside the field. The scan skips `strbody` and counts nesting, the way
  `lit_count` does. `fixed`.

- **R110-05 — an address printed as a number is worse than a refusal.** `P { x: 4
  }.sum().to_string()` compiled once the walk let it through, and printed `165675072` — the string
  object's address — because `rt_is_str` stops at a `{` and cannot see that the chain ends on text.
  The shape is `check 55` now. `kept`, named, with what it would take: a print-side scan that walks
  a literal's chain instead of stopping at its brace.

- **R110-06 — the walker is the array scan's walker.** `chain_kind` walks `.field` and
  `.method(..)` hops the way `expr_struct_kind`'s array-element branch already walked them, because
  the two answer the same question from different starting points. Two copies of hop logic is one
  copy that will be fixed and one that will not; the array branch keeps its inline copy for now and
  the debt is named here. `kept`.

- **R110-07 — a fixture with a brace inside a string, on purpose.** `literal-receiver.krt` is the
  thirty-seventh fixture, 13,312 B of image and 15 B of output, and one of its six lines exists only
  to keep R110-04 from coming back. The gate moves 163 → 166 and the counts in `AGENTS.md` and
  `docs/00` move with it. `fixed`.

## Pass 111 — v0.87, the import table grows to `gdi32` (2026-12-25)

Scope: `bootstrap/karatn/src/main.krt` (`NDLL`/`NUSER`/`NGDI`/`NIMP`, `imp_dll`, `dll_file`,
`dll_count`, `dll_first`, `imp_name` rows 10–29), `bootstrap/karatn.ps1`'s import section, and
`bootstrap/karatn/examples/imports.krt`. No runtime, no fixture semantics, no Rust.

- **R111-01 — a table's last row is not a default.** The first edit rewrote `imp_name`'s tail and
  deleted the `idx == 9` row, so `GetActiveProcessorCount` fell through to the function's final
  `"SetTextAlign"`. The compiler compiled, the structure check passed (thirty rows, in order,
  mirrored, zero hints), and the process refused to start: `0xC0000139`. `fixed` by putting the row
  back, and the gate now names all thirty rows so a fallthrough cannot be silent again.

- **R111-02 — `NIMP = NK32 + NUSER + NGDI` is written as `30`.** The subset folds a literal, and
  the three counts are each one line above the total with their sum in the comment. A computed
  constant would be better and is not in this compiler's subset; naming the number and the
  arithmetic beside it is the honest alternative. `kept`.

- **R111-03 — the order of the nineteen rows is the C host's order.** `tools/karat/src/ui.rs` declares
  `gdi32` externs in the order it uses them, and `imp_name` follows it row for row. The alternative
  — grouping by object kind (DC, brush, pen, font, text, shape) — reads better in a diff and
  diverges from the file that has to be compared against it. `kept`.

- **R111-04 — nothing calls a `gdi32` slot yet.** The rows are prerequisites: the `Canvas` the
  demo draws through is a value type whose methods are Rust in `karat run` and absent here,
  `App::on_draw` takes a closure, and the window needs `RegisterClassExW` with a callback address
  and a message loop. The import section of the gate therefore asserts the image's directory and
  not a call site; the acceptance for a call site is `docs/00 § Open` layer 2's first data, named
  there. `kept`, and the item stays open.

- **R111-05 — `imports.krt` printed a count that became a lie.** The fixture's second number was
  `11`, the row count at v0.81; it is `30` and the three engines print the same bytes. A fixture
  that prints a number the compiler owns has to move when the compiler moves, which is why the
  gate takes the value from the fixture's own list rather than from a constant in the script. `fixed`.

- **R111-06 — the import directory is 80 bytes and the loader is the second opinion.** Three
  20-byte descriptors and the terminator; `bootstrap/karatn.ps1` reads it out of the image, names
  each DLL, walks each run of ILT slots, compares each IAT entry, and checks every hint is zero.
  The loader's own verdict (`STATUS_ENTRYPOINT_NOT_FOUND` versus a running process) is what turned
  R111-01 from a green gate into a fact. `fixed`.

## Pass 112 — v0.88, an image that draws, and a window it opens itself (2026-12-25)

Fifty-eight versions in, this is the pass that closes the last `00 § Open` item, so the hostile
reader's question is not "does it work" but "what is the smallest thing in this delivery that a
stranger would call a lie". The answer turned out to be a sentence about performance that nobody
had measured and a gate that had been silently unable to finish.

- **R112-01 — the prelude is Karat source, and that is the whole design.** The alternative was a
  second host written in C inside `karatn`, which `§ 8.23`–`§ 8.24` already have in `ui.rs` and
  `karatc` and which would then exist three times. Because `ui_prelude()` returns text that the
  compiler compiles like any other crate in the unit, the `Canvas` methods, the PNG encoder, the
  window procedure and the message loop are *in the language*, reachable by both engines and by a
  reader. `kept` — and the cost is named: 777 lines are prepended to every crate that draws, which
  is why stage 0 grew from 686,080 to 761,856 B.

- **R112-02 — `__poke` wrote a dword into an eight-byte slot.** `WNDCLASSEXW.lpfnWndProc` is a
  pointer; the store truncated `__wndproc`'s address to its low half, `CreateWindowExW` called
  `0x0000xxxx` during `WM_NCCREATE`, and the process died with `0xC000041D`. A white window, no
  output, no exception line — the failure mode of a callback bridge that is wrong by four bytes.
  `__pokeq` is the same store with `REX.W`; eight class fields use it. `fixed`.

- **R112-03 — `ui_rewrite` rewrote the compiler's own source.** The scan looked for `.on_draw(`
  anywhere, including inside a string literal and a comment in `bootstrap/karatn/src/main.krt`,
  cut a hole in it and appended a `__draw0` the rest of the file did not expect: the self-compile
  stopped at byte 521,230 with `check 20` *after* 46 gate checks had already gone green, because
  only the C route compiles that source. Three skips — `//`, nested `/* */`, and `"` through
  `strbody` — and the fixpoint came back. The lesson is the one `§ 8.11` keeps teaching: a
  text-level pass over a compiler's own source has to understand comments and strings. `fixed`.

- **R112-04 — `krt_byte_at` called `strlen` on every read, and the gate had never finished.** A
  lexer reads one byte three or four times per character; a 500 KB source was 10^12 byte
  comparisons. Compiling `bootstrap/karatn/src/main.krt` through the C route took *over five
  minutes and produced nothing*, in v0.87 as well — the gate hung there and the summary line was
  never written, so nothing said so. One static `(pointer, length)` pair is a true answer because
  a `str` is immutable and the arena never frees: **48.3 s, 975,872 bytes**, byte-identical to the
  image `karatn` writes. `fixed`, and recorded in `12 § 8.68` as a property of the runtime, not of
  the gate.

- **R112-05 — three refusal checks had to become acceptance checks, and that is a feature
  moving.** `ui::App`, `use ui;` and `use ui::*` were refused by name since v0.83; layers 2–5 lower
  them, so the old block asked for a refusal of the crate section 20 now compiles and renders. It
  compiles and prints `1`, both shapes, and the gate says so. A gate item that outlives its
  compiler is not diligence; it is a test of the past. `fixed`.

- **R112-06 — `sin`/`cos` answered an integer and were imported from the right DLL the wrong way.**
  Missing from `is_f64_at` (so the answer was an integer, printed `9223372036854775.808`), and the
  cheap fix — x87 `fsin` — is not correctly rounded, so one frame in a thousand would differ from
  the evaluator's in the last bit. They are `ucrtbase.dll` slots 52 and 53, the routines Rust's
  `f64::sin` calls. `fixed`.

- **R112-07 — the host sleeps 14 ms; the image spins.** `Sleep` is not in the import table and
  adding it renumbers all 54 slots, so `__window` busy-waits on `GetTickCount64` between frames.
  A spin holds a core for 14 ms out of every 16 — measurable, and worth a row of its own rather
  than a sentence in a paragraph. `kept` and named in `12 § 8.68`; the fix is one slot and a
  renumber, not a design.

- **R112-08 — the gate script is LF and must stay LF.** Rewriting `bootstrap/karatn.ps1` with
  `WriteAllLines` gave it CRLF inside its own multi-line expected strings while every program it
  runs prints LF, and three checks that had nothing to do with `ui` failed — the failure was in
  the checker's alphabet, not in the compiler. `fixed`, and the file is asserted pure LF.

## Pass 113 — v0.89, a window that stays (2026-12-25)

- **R113-01 — the image drew one frame and returned; the evaluator keeps the window.** `ui.rs`'s
  `RunOpts.frames` is `Option<u64>` and its `None` is documented as *until the window is closed*;
  `__run_body` passed `1` when `--frames` was absent, so the same program left a flash on the
  screen where `karat run` left a window. `fixed`: `__flagnum("--frames", 0)` and `total <= 0`
  meaning no budget, in `12 § 8.68`, with gate 10 now asserting that the process is still alive
  after 3 s. This is rule 14's shape — one engine lowering a shape the other has — and the reason
  it is worth a pass entry: the gate that existed checked *that a window opened*, which both
  answers satisfy.
- **R113-02 — `decreases { 2147483647 - f }` is not a frame ceiling.** An unbounded loop needs a
  variant, and the loop has no bound of its own, so the variant is `INT32_MAX - f`: strictly
  decreasing for any run a machine can finish, and not a number the product enforces (rule 10). A
  reader who sees a large constant inside `decreases` will ask whether Karat caps frames; the
  section says what the number is for. `fixed` in the text, `kept` as a design.
- **R113-03 — the C route's `karatn.exe` had been stale since v0.88.** Every number in the
  canonical table is now from the same build of the same source: `780,462 B`, and the image it
  writes is the 970,752-byte one the direct backend writes. A size that is not rebuilt after a
  source change is a number about the previous version, and `ladder` re-derives it every run so the
  stale copy is only a documentation hazard. `fixed`.
- **R113-04 — `bootstrap/karatn.ps1` reported 168 checks when there were 169.** The gate counts
  what it prints; the new stay-open check is one more, and the canonical row and both `measured:`
  lines in `00 § Canonical numbers` move with it. `fixed`.

## Pass 114 — v0.90, a collection you can empty, and a path to an OS (2026-12-25)

- **R114-01 — every collection could grow and none could be emptied.** `push` doubles a buffer;
  nothing returned it. `clear` is the length word and nothing else, which is exactly right for
  `[capacity][length][elements]`: no pointer moves, no copy, no free (there is no free). `12 § 8.69`
  and a fixture that reads back through the same buffer after the clear, so a lowering that
  allocated a fresh one would fail the gate rather than pass it. `fixed`.
- **R114-02 — `pop` is a language question, not an opcode.** The evaluator answers unit for an
  empty `pop`; an image has no unit kind. Lowering it as 0, as an empty string, or as a trap are
  three different languages, and the repository's rule is to state the decision before taking it.
  Refused by name (`check 64`), named in `12 § 8.69`, and listed as rung A of the new roadmap.
  `kept`, with a decision required — **and decided in v1.30**: a `pop` is the read at `n - 1`, so an empty one answers `error[E-0700]: index -1 is out of bounds for length 0` and status 70 in both engines, and `12 § 8.110` is the section. `fixed`.
- **R114-03 — "any application and an OS" was an ambition, not a document.** It is now
  `00 § Path to applications and an OS`: six rungs, each with today's measured state and the exit
  criterion that would move it, ordered by what buys application capability first and saying
  plainly that an OS wants the last rung — zero imports — which nothing in the repository does.
  A reader can now ask "which rung is this version moving?" instead of "how far along is it?".
  `fixed`.
- **R114-04 — the numbers a gate prints and the numbers a document claims drifted again.** Every
  size in `00 § Canonical numbers`, `12 § 8.68`'s Measured paragraph and this file moved with one
  build of one source: 757,760 B stage 0, 972,288 B fixpoint, 781,486 B C route, 172/172 checks.
  `fixed`.

## Pass 115 — v0.91, a bare image

- **R115-01 — an image could not end by returning.** The first bare epilogue was `leave; ret`, on
  the reasoning that the loader calls the entry point as a thread and a returning thread ends the
  process. Measured on this box it does not: the process stayed alive after the return with four
  threads waiting, so "return from entry" is a rule about the loader, not about the process, and
  any host that injects a DLL breaks it. The epilogue is now `NtTerminateProcess(0, status)`
  (`0x2C`), and the status is `main`'s value. `fixed`.
- **R115-02 — the refusal had to come before a print, not after.** A bare image that names
  `WriteFile` through `println!` would have written a call site into an import directory that is
  not there: a crash with no sentence. `stmt_print` now stops compilation with the reason and
  exit 65, and `emit_runtime` returns before its first routine, so no fixup is ever registered for
  a slot the image does not carry. `fixed`.
- **R115-03 — the prelude was leaking imports into every program.** `ui_prelude()` is Karat source
  and its PNG helper prints one line with `WriteFile`; prepending it to a bare program made every
  bare program the refused kind. A bare image now takes no prelude and no `ui_rewrite`, so `Canvas`
  fails on "no such struct" — which is what a program with no window should be told. `fixed`.
- **R115-04 — two gate harness bugs, both mine.** `WaitForExit($ms)` answers `false` when the
  process already exited before it looks, and this compiler finishes a two-function program in
  milliseconds: the first bare check reported status -1 on a process that had exited 4950. Both
  process checks now poll `HasExited`. And `Remove-Item` on the gate's work directory threw because
  a just-ended image still held a redirected handle; cleanup now retries twenty times instead of
  turning a green run into a red one. `fixed`.
## Pass 116 — v0.92, the fifth DLL

- **R116-01 — a gate expectation that pinned a literal.** `examples/imports` prints `8 54` because
  the fixture says `54`, not because the table has fifty-four slots; changing the slot count broke
  a check that never measured the slot count. The expectation went back to `8 54` and the table is
  asserted structurally instead — where it belongs. `fixed`.
- **R116-02 — fifty-four was written down in four places.** The slot count lived in `imp_name`'s
  row count, in gate 10's `$slotWant`, in its descriptor loop bound and in three sentences of
  documentation. After v0.92 it is `NIMP = 62` in the compiler and `62` in the gate, and the
  documents say sixty-two; any future import is still one line in `imp_name` (`12 § 8.61`).
  `fixed`.
- **R116-03 — tests were run before the claim, not after.** Both gate runs in this version started
  from a rebuilt stage 0 and finished with a full log; the first one failed on the expectation
  above and was not waved through. `kept`.
## Pass 117 — v0.93, the tenth and eleventh socket calls

- **R117-01 — a renumbering is only free while nothing calls the table.** The `ws2_32` block was
  rewritten in place rather than appended to, because all eight earlier slots had no caller in
  the compiler. The check that this was true was the fixpoint: if any fixup had held a slot
  number, stage 0 and stage 1 would have disagreed on the image. They did not — 979,968 B, byte
  for byte, three ways. `kept`.
- **R117-02 — IPv6 was admitted with the address parser, not as a promise.** `inet_pton` takes
  the family and the text and writes 4 or 16 bytes, so the fixture that fills a `sockaddr_in`
  or a `sockaddr_in6` has one code path for both families. The alternative, a hand-written
  parser in Karat, would have been 6,000 bytes of code with no second opinion. `kept`.
- **R117-03 — the gate's row list moved with the table.** `$slotWant` gained `connect` after
  `socket` and `inet_pton` at the end, `$slot -eq 62` became `64`, and the sentence said
  sixty-four. A table assertion that counts rows but reads the old names would have passed
  while the image carried the wrong exports. `kept`.
## Pass 118 — v0.94, the socket table's first caller

- **R118-01 — a builtin that takes a slot must refuse a variable, not guess.** The first run of
  `net.krt` failed at check 61 because the fixture passed the slot through a wrapper `fn
  ws(call: i64, …)`; the slot is part of the instruction and of the fixup, so it can only be a
  literal. The refusal was already in the builtin; the fixture was rewritten to call `__ws`
  directly, and the reason it cannot be a variable is now written in both. `kept`.
- **R118-02 — arguments are parked in the frame, as a user call parks them.** Loading `rcx`
  and then evaluating the next argument would have let the second call clobber the first register.
  The reserved region sits above the shadow space so a nested call's stack arguments cannot
  overwrite a parked value. `kept`.
- **R118-03 — the gate's expectation came before the run.** `'net' = "0 1`n"` was written from the
  fixture's spec — startup status and whether all three steps held — and the first compile of
  `net.krt` printed exactly that, 59,392 B, three stages agreeing. `kept`.
## Pass 119 — v0.95, the conversation, and one wrong pointer

- **R119-01 — a `bytes` value is an object, and Win32 wants its data.** Four fixtures, eight
  calls, and every one after `socket` returned `4294967295`, because the address of the buffer
  went to the API instead of the address of the buffer's *bytes*. The fix is one call —
  `__bptr(obj, 0)` — and the lesson is that `WSAStartup` hid it: a routine that writes four
  hundred bytes and answers a status said 0 while writing over the header. A success status is
  not evidence that the memory was right. `kept`.
- **R119-02 — the handshake carries fixed bytes, not a handle.** `accept` answers a number this
  process does not choose, so printing it would make the expectation unportable. Five bytes
  written down on one side and checked one at a time on the other make the printed line a
  constant: `srv 0 0 0 5 5 1`, `cli 0 5 5 1`. `kept`.
- **R119-03 — IPv6 was a second pair, not a second claim.** `AF_INET6` is 23, the address is 28
  bytes, the sixteen address bytes sit at `[8..23]`, and the port stays at `[2..3]`. The same
  fixture, the same five bytes, the same two lines — and the same gate, run twice. `kept`.
- **R119-04 — the gate waits, then compares.** The client runs 900 ms after the server starts
  and the server gets 15 s to exit before it is killed; a killed server is itself a red check,
  because "it passed while I killed it" is a claim about the kill. `kept`.
## Pass 120 — v0.96, a protocol on one accept loop

- **R120-01 — the read is a loop with a flag, not a `recv`.** A request can arrive in two pieces,
  and a single `recv` that happened to see all 37 bytes on loopback would hide that. `over` goes
  0 → 1 when `header_end` finds the blank line and 0 → 2 when the peer closes or the buffer fills,
  so a half-request ends the round instead of hanging it. `kept`.
- **R120-02 — the router compares bytes, not text.** The path is the run between the request line's
  two spaces, and `run_is` checks it against a sequence of byte values, `n` of them. One function
  answers for `/` and for `/health`, and the comparison is the router rather than a parser that
  would need the interpreter's `str`. `kept`.
- **R120-03 — the sizes were computed before the run.** 37 in, 86/95/101 back; every one of the six
  matched on the first attempt. The point of writing them down first is that a mismatch is a
  finding and not a baseline. `kept`.
- **R120-04 — the client prints what it parsed.** The status comes from bytes 9–11 of the response,
  so the server cannot pass by the client echoing a constant. `kept`.
- **R120-05 — two documents were lying, and the fix is a sentence not a feature.** `http-demo`
  printed "until they exist a service loop would be a promise this crate cannot keep in either
  engine" and `docs/09 § net` implied the same; both now name `http-srv.krt`, one because the claim
  became false and the other because it was a schedule rather than a fact. `kept`.
- **R120-06 — a rewrite of a PowerShell file taught the marker rule twice.** `IndexOf("$hSrvTxt…")`
  interpolated an empty variable and matched at character 10,035, and a block splice there cut a
  1,288-line gate to 191 lines; `git checkout` restored it. The second attempt used single-quoted
  here-strings for both markers, and the third needed them for the replacement text as well —
  `'`, `"` and `` `n `` cannot share a quoting style, and the file is pure LF so a here-string's
  own EOLs must be normalised after the fact. `kept`.
## Pass 121 — v0.97, the address from text

- **R121-01 — an example that writes the answer is not a test of the API.** The four fixtures spelled
  `127.0.0.1` as `set_byte(sa, 4, 127); set_byte(sa, 7, 1)`, and `inet_pton` had been in the table
  since v0.93 with nobody calling it. The bytes it produces are exactly those four, so a
  hand-written address passes every check a parsed one passes — until the text is the input. `kept`.
- **R121-02 — a parser that says yes to everything is not a parser.** The four conversations would
  pass with `inet_pton` hard-wired to 1, so the gate compiles a probe whose second text is
  `256.0.0.1` and asserts `0 1`. That is the cheapest form of the question and the one a byte table
  cannot answer. `kept`.
- **R121-03 — `byte_at` reads a `str`, and `__peek` does not exist here.** The copy loop needed one
  of the two; a two-line probe printed `49` for the first and was refused at check 0 for the second,
  and the probe cost a minute while guessing would have cost a version. `kept`.
- **R121-04 — the gate file cannot hold a here-string inside a here-string.** Two attempts to splice
  a fixture's source into `bootstrap/karatn.ps1` died at parse time — the inner `@'` closed the
  outer one — so the probe is now an array of single-quoted lines joined with a newline, which is
  the form that survives both quote characters. `kept`.
## Pass 122 — v0.98, a second stack

- **R122-01 — a table that stops at 63 does not have to be renumbered.** The next two calls could
  have been numbers 64 and 65 in a sixth row *by shifting every row up*, which is what the first
  sketch did; instead the sixth descriptor names `kernel32.dll` a second time, which a PE image
  allows, and slots 0–63 keep the numbers four fixtures, five sections and one gate already quote.
  The cost is that `kernel32.dll` appears twice in the name block; the benefit is that no offset
  anywhere moved except the ones a prefix sum computes. `kept`.
- **R122-02 — a shape is the ABI, not a slot number.** `CreateThread` wants six values and `__ws`
  carries four, so the honest move was a second builtin with its own frame (`sub rsp, 160`, two
  parked values, two stack arguments) rather than a slot that quietly reads the wrong registers.
  Two builtins that each name one entry of the table is the pattern `__ws` already set. `kept`.
- **R122-03 — the proof of a second stack is an order, not a timing.** The first design printed a
  counter and trusted that a fast machine would show a smaller number before the join; that is a
  race and a gate would have flaked. The fixture now shuts a gate: the worker cannot count until
  `main` opens byte 0, `main` reads byte 1 before opening it and must see 0, then joins and must see
  50. An inline body would have spun for ever, so `th 0 0 0 50` is order. `kept`.
- **R122-04 — 244 was a byte wrapping, and it looks exactly like a broken join.** The first version
  counted to 500 in one `set_byte` cell and printed 244: 500 mod 256, because eight bits hold 256
  and `set_byte` truncates. That number was read as "the thread stopped early" for a minute — the
  cost of a counter that does not fit its cell is a wrong diagnosis, so the fixture counts to 50
  and the arithmetic is written down in `12 § 8.77`. `kept`.
- **R122-05 — `x_mov` is register←register, and zeroing is `x_xor32`.** The emitter has no
  immediate form of `x_mov`; writing `x_mov(S, C, R_AX, 0)` moves `rax` into `rax`, which compiles
  and is a no-op. `xor eax, eax` is `x_xor32(S, C, d, d)` with the same register twice, and the
  `mov [rsp + d], rax` / `mov r8, [rsp + d]` encodings were copied byte for byte from `__ws` rather
  than derived from the modrm rule — the third time that block has paid for itself. `kept`.
- **R122-06 — a 12-minute gate cannot run inside one tool call, and the detached launch needed a
  second try.** `Start-Process pwsh … -RedirectStandardOutput` returned an approval timeout once and
  started on the retry; the gate itself then wrote its log the whole way. The rule that survives:
  launch detached, poll with a read-only `[IO.File]::Open(..., Read, ReadWrite)` handle, and do not
  touch `main.krt` or the gate while it runs. `kept`.
- **R122-07 — one CJK character in a comment, caught before the build.** While typing the `__th1`
  block by hand a stray character landed at the start of a comment line; the repository is English
  only and every file is checked for non-ASCII after a write, so it was one `Edit` away from a parse
  error rather than a version. The check is now part of the routine, not a step taken after a
  failure. `kept`.
- **R122-08 — the ASCII scan found a character from v0.88, not from this version.** One doc comment
  in `main.krt` carried a mojibake byte where `§` belonged since `55d53eca` — a mojibake three versions
  older than this one — and the scan of the files this version touched surfaced it. It is a comment,
  so no image byte moves; it is fixed here because "the repository is English only" is a rule about
  every file rather than about the files a version happens to open. `kept`.
## Pass 123 — v0.99, the arena takes a lock

- **R123-01 — a lock needs a word that is zero, and "where does it live" is the whole problem.**
  The arena header sits at the front of `.rdata` and overlaps the import directory on purpose; a
  lock word had to be both zero on the first call and unused afterwards. The gap that satisfies both
  is the table's own 20-byte terminator, whose second word is byte 124 at six descriptors. A lock
  word that starts non-zero — the descriptor fields, say — would have spun for ever on the first
  allocation, which is a hang no fixture would have attributed to the lock. `kept`.
- **R123-02 — the third release is the one that matters.** Two exits release the lock; the kernel
  fallback is a third, and it is reached from inside the lock. A thread that returned holding it
  would not crash — it would stop every other thread's next allocation and look like a slow
  program. Found by reading the labels rather than by running the fixture. `kept`.
- **R123-03 — a control, not a claim: switch the lock off and see the fixture fail.** One `if` in
  the emitter, a rebuild, twenty runs: the other thread's marker appeared in 18. Without that
  measurement `th2 0 0 0 0 0` would be a line a compiler with no lock also prints two times in ten.
  The control is the difference between "it works" and "this test can tell". `kept`.
- **R123-04 — a raw encoding needs its jump distance counted, not guessed.** The spin loop's
  backward `jne` is `rel8`: five bytes of `mov eax, 1`, six of `xchg`, two of `test`, and the two of
  the jump itself — fifteen, `0xF1`. The first attempt wrote `0xF0`, which jumps one byte short,
  into the middle of the `xchg`. Encoding by arithmetic after the instruction list was written is
  the rule; the hex is the last step, not the first. `kept`.
- **R123-05 — a bare image keeps the old bytes, because nothing there can start a thread.**
  `--bare` imports nothing, so it has neither a terminator word nor `CreateThread`; guarding the
  three lock fragments with `S[S_BARE] == 0` keeps `12 § 8.70`'s measurement intact instead of
  quietly changing it. `kept`.
## Pass 124 — v1.00, `par_run` on the core count

- **R124-01 — a thread can be given one pointer, so the work function travels as an immediate.**
  `CreateThread` passes `lpParameter` and nothing else, and Karat has no function values, so the
  runner cannot take `work` as an argument. `call rax` (`FF D0`) is the only instruction that can
  call a function a routine was not compiled against, and the address has to reach the runner
  through a cell that the runner fills from `r9`. The alternative — emitting the runner per call
  site — would have put a copy of two hundred instructions in every crate that calls `par_run`.
  `kept`.
- **R124-02 — every scratch register belongs to the callee, so the cell is rebuilt after the
  call.** The first draft kept the cell in `r11` across `CreateThread` and stored the handle into
  it. `r11` is caller-saved: the handle would have landed in *some* cell and the cell that owns
  the thread would have kept the zero it was initialised with, so `WaitForSingleObject(0)` would
  have returned at once — a program that printed a smaller sum on a loaded machine and the right
  one when idle, which is the worst shape a defect can have. Found by reading the register use,
  not by running. `kept`.
- **R124-03 — an empty range must answer 0 instead of dividing by `n`.** The worker's first
  instruction would have been `idiv` by `PAR_N`, and `n = 0` is a division fault, not a wrong
  number. The serial loop answered 0 for an empty range, so the runner answers 0 before it starts
  anything, and the only cost is one compare. `kept`.
- **R124-04 — the gate asserts the slower number too.** A section that only compared the threaded
  sum with `seq` would pass on a compiler whose `par_run` is still the loop. The new check reads the
  two figures the crate printed, requires the one-core line to be at least twice the threaded line,
  and prints the ratio so that a later version has to move a number rather than repeat a word.
  `kept`.
- **R124-05 — a placeholder in a document is a claim.** While writing `12 § 8.79` the measurement
  block was first laid out as `seq 750 ms · par 141 ms · gpu 1,024 ms?` — a guess with a question
  mark in a table whose neighbours are measurements. It was caught before the file was written and
  replaced with the figure three runs printed. The rule the version keeps: a number in a table is
  copied from a log, and a number nobody ran does not go in one. `kept`.
- **R124-06 — a line-based rewrite normalises line endings, and that is a diff of its own.**
  `12` and `docs/00` are all CRLF, so reading them into lines and joining with CRLF moved nothing
  but the section that was added. This file is mixed — older passes are LF, the recent ones CRLF —
  and the same splice rewrote 837 lines that nobody touched, which the diff stat showed before the
  commit and `git checkout` undid. The fix is the rule: a file whose endings are mixed is appended
  to as text, never rewritten line by line. `kept`.
## Pass 125 — v1.01, one connection carries four requests

- **R125-01 — "one request per connection" and "no body" were one defect.** `§ 8.75` framed a
  request at the blank line, which is exactly why it could not read a body: without a length a
  request has no end except the socket's, so keep-alive is not a feature that was skipped but a
  thing the framing made impossible. The fix is one change, not two — `Content-Length` gives the
  frame its end, and a frame that ends is a frame that can be followed by another. `kept`.
- **R125-02 — a header that does not begin a line is not a header.** `clen_at` accepts a
  `Content-Length` only at `i == start` or after a `\n`; scanning the whole header block would let
  a request line whose path contains those bytes decide the body's length, and the failure would
  look like a hang rather than a wrong number. The check costs one compare and is the difference
  between a frame and a search. `kept`.
- **R125-03 — `has_close` is a token test, and the document says so.** Parsing `Connection:` into
  its comma-separated tokens is the general answer, and the general answer buys nothing here while
  it costs a parser and its own fixtures. The five bytes `close` inside the headers cannot occur in
  `keep-alive`, and a path called `/close` would close the connection early — a false positive the
  code can afford and the note states, so that a later version inherits a limitation rather than a
  surprise. `kept`.
- **R125-04 — the language has no `break`, so a nested loop has to say what it did.** Each read
  loop exits by setting a flag, and the code below it asks that flag before answering: `stop` for
  "peer gone or buffer full", `full` for "the body is in hand". The first draft set `stop` inside
  the header loop and answered anyway, which would have sent a response to a body that had not
  arrived and framed the next request at a cursor inside it. Every response sits under
  `if stop == 0`. `kept`.
- **R125-05 — a cursor that is about to move is not the cursor to ask about.** The draft read the
  `close` bit twice: once before `pos = need` and again as `has_close(buf, pos - clen, he)` after
  it, undoing the move arithmetically. That works until the body's length is what the headers just
  said it was — and then it is `pos - clen` against a `he` from the *next* frame. The flag is now
  saved once as `last` and both the header choice and the loop exit use it. `kept`.
- **R125-06 — a printed zero that means nothing is the same defect as a guessed number.** The
  client's first draft printed a `big` variable that held `len(q34)` on one path and `len(q2)` on
  the other, and a `let s2 = 0` standing in for a write that path never makes. Both are gone: the
  `conn` line prints the three writes and their sum, and a request that is not sent prints nothing
  rather than a zero. `R124-05` said this about prose; a gate that compares numbers makes it
  stricter, because a placeholder number passes. `kept`.
- **R125-07 — the gate asserts the framing, and refuses to assert the segmentation.** The check is
  an exact match on nine server lines and eight client lines, and the two numbers that make it a
  test rather than a transcript are the cursor at `182` (the fourth request found already in the
  buffer) and the body sum at `532` (the five bytes of `hello`, added up by the server). What it
  does not count is `recv` calls: whether a request arrives in one segment or three is the
  sender's stack's decision, so a check on reads would be green on a fast machine and red on a
  loaded one. `kept`.
- **R125-08 — a here-string does not end with a newline, so splicing it joins two lines.** The
  block that added the gate section was built in a here-string and inserted immediately before
  the cleanup comment; PowerShell strips the newline before the closing `'@`, so the last line of
  the new section and the first line of the old one became one line — syntactically valid,
  because the old line was a `#` comment, and therefore silent. Found by reading the seam after
  the edit (`Select-String` printed both fragments on one line number). The rule: a splice adds
  its separator explicitly and reads the seam afterwards. This entry itself was first appended
  with the same mistake and put R125-08 into the middle of R125-07's paragraph, which is how
  the rule got a second proof inside one hour. `kept`.
- **R125-09 — a native program's stdout arrives with CRLF, so an exact match can print the same
  text and fail.** The keep-alive check failed its first gate run with the server's lines exact
  and the client's lines exact to the eye: `Out-String` handed back `\r\n`, the expectation was
  `-join "`n"`, and `-eq` said no. The blocks above never showed it because they compare a *line
  array*, each element trimmed, instead of the whole text. The fix normalises the client text
  where it is captured, and the message now prints both halves — a check that says `FAIL` and
  shows only the half that passed costs another twelve-minute run to diagnose. `kept`.


## Pass 126 — v1.02, a socket is a number

- **R126-01 — the gap was the builtin table, not the wire.** Ten Win32 calls have been in the
  import table since v0.94 and every networking number in this repository since then came through
  `__ws` — which is a call to an import slot, available to a fixture written in `karatn`'s subset
  and to nothing else. So "Karat can open a socket" was true of the images and false of the
  language, and the honest name for the hole was the builtin table both reference engines share.
  `kept`.
- **R126-02 — four planned names became eight, and the four extra are the ones that make a test
  possible.** `§ 8.75`'s own wording was `tcp_listen`, `tcp_accept`, `tcp_read`, `tcp_write`. A
  listener nobody can connect to cannot be exercised in one process — so `tcp_connect`, and its
  `::1` twin — and a handle nobody can close is a handle table that only grows — so `tcp_close`.
  A plan that named four was a plan written from the server's side of the conversation only. The
  count is eight in `§ 8.81`, eight in `§ 8.8`'s refusal row, and eight in the fixture. `kept`.
- **R126-03 — a handle is a number, and the table is what makes it unforgeable.** The language has
  no pointer, no file descriptor, no lifetime — so a socket had to be an `i64`, and the only thing
  that makes an `i64` a handle is a table that answers "not mine" for everything it did not hand
  out. Handles are `1, 2, 3 …` and are never reused in either runtime, which is why both print
  `handles 1 2 3` and why a closed one is `error: runtime: `99` is not a listening socket`, exit 1,
  in the same words from both engines. The C table doubles rather than being sized: a count of open
  sockets is exactly the kind of number `AGENTS.md` rule 10 forbids the product to decide. `kept`.
- **R126-04 — `tcp_read` is one read, and the fixture says so by asking for more than arrives.**
  The tempting contract is "fill the buffer", which is a `read_exact` and would make every caller's
  loop disappear — and would make the builtin wrong for the one thing sockets are: a stream. The
  answer is what one `recv` returned, `0` for a peer that closed, `-1` for an error, and the line
  `tail 3 got 3` asks for ten bytes and reports three on purpose, so that a later "helpful" change
  to the lowering that loops until `n` is met turns a printed number red. `kept`.
- **R126-05 — `winsock2.h` before `windows.h`, because the wrong order is not a warning.** The
  runtime already includes `windows.h` for the accelerator; `windows.h` pulls in `winsock.h` unless
  `_WINSOCKAPI_` is already defined, and then `WSAStartup` is an undeclared identifier at the
  definition instead of a diagnostic at the call. One line in the `#if defined(_WIN32)` block, and
  `§ 8.81` states the rule with the reason rather than leaving it in the diff. `kept`.
- **R126-06 — a hand build that links less than the shipped binary is auditing another program.**
  `tests/proofs.ps1` rebuilds every accepted crate's C with `-ftrapv` as an opinion independent of
  ours; the first run of this change said `net-talk : cc -ftrapv failed to build the emitted C`,
  because the runtime is emitted with every crate now and reaches `ws2_32`, and the gate's `cc`
  line did not name the library. The fix was in the gate — name `-lws2_32` when the build does —
  and not in the crate, and the failure is recorded here because it is the audit catching an
  omission in the audit. `kept`.
- **R126-07 — `TIME_WAIT` has a direction, and a fixture can choose it.** The first draft closed
  the listener first; the accepted socket then sat in `TIME_WAIT` on the listening port and the
  second run of the same fixture was refused the port it had just released — a failure that looks
  like a code fault and is a kernel state. The side that sends the first `FIN` is the side that
  waits, so the fixture closes the client first, and the listener sets `SO_REUSEADDR` for the same
  reason on the C side. Two facts, both written where a reader will meet them. `kept`.
- **R126-08 — "the edit applied" was believed instead of checked, and the receipt is
  `git diff --stat`.** The `net` field did not make it into `Interp` (a `.Replace` on a CRLF
  pattern against an LF file, silently no-op), and `[IO.File]::WriteAllLines` had already rewritten
  the whole file with CRLF, so the compile error arrived in a diff that claimed 3,392 changed lines
  for a 144-line feature. Both were fixed by reading the seam — the field by line number, the line
  endings by `-replace "`r`n","`n"` — and the rule is now: after touching a tracked text file,
  `git diff --stat` is the receipt, and a diff that is larger than the change is a bug in the edit,
  not in git. `kept`.
- **R126-09 — a baseline paragraph is a claim, and this one was false.** `AGENTS.md` said
  `karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates. It exits 2, with
  four `W-0501`/`W-0502` in `bootstrap/karatn` — the two `__ws` digit-scanning loops at lines 8858
  and 8875 — and they are not this version's: stashing the three Rust files, rebuilding and running
  the same command reproduces them exactly. They came in with `__ws` and the sentence was copied
  forward. Recorded rather than fixed, because adding the two invariants moves stage 0's bytes, the
  census's statement counts, the fixpoint size and every recorded number downstream of them: a
  version of its own, not a footnote to this one. The gate's own command —
  `check examples vendor --deny-warnings`, 18 crates, 0 warnings — is green. `kept`.
- **R126-10 — `vendor/net` stopped saying `Ok(buf.len())`.** `read` answered the buffer's own
  length, which is a read that always succeeds and reads nothing; `is_open` was `true`. Both now
  call the builtins, and `-1` becomes `Err` at the call site instead of being returned as a count.
  Two things are still told and not driven — the constant status head, and a `&[u8]`-slice `parse`
  — and each is named in the crate's header and in `docs/09 § 10`, because a stub that admits it is
  a stub is a different object from a stub that looks like an implementation. `kept`.
- **R126-11 — the subset gate's second table came back from empty, and that is the table's point.**
  `net-talk` is the first crate since v0.66 that `karat build` accepts and `karatc` refuses, so
  `bootstrap/subset.ps1` gets a row in `$built` that asserts *output* equality between the binary
  and `karat run` — not that a build produced a file — and a row in `$refused` that prints the
  compiler's own sentence. A table that is kept in the script, rather than in a paragraph, is how
  the boundary of the subset stays a row somebody chose. `kept`.
- **R126-12 — a new diagnostic code was not worth what it would cost.** The socket faults started
  as `E-0801`, which would have meant a registry entry in `docs/08`, a status in `main.rs`'s table,
  a fixture under `tests/fixtures`, and a code that says less than the sentence does. They are
  `error: runtime: …` with exit 1 instead, and the assertion that matters — the same bytes from
  both engines — is what `tests/proofs.ps1` and the fixture already compare. A code is for a fault
  a program is expected to *handle*; this is a program that asked a number to be a socket. `kept`.
## Pass 127 — v1.03, the serving half

- **R127-01 — moving the wire out of `http-demo` was a decision, not an accident.** The obvious
  version of this change puts four `tcp_*` calls into `examples/http-demo` and deletes a paragraph
  that says "the socket this crate stops at exists in the compiled engine". It is the wrong trade:
  `karatc` and `karatn` both compile that crate today, so its parse, its header count, its
  `Content-Length` decision and its router are measured by three engines; one unknown builtin turns
  all three into one refusal. A second crate keeps both claims — `http-serve` for the wire,
  `http-demo` for the protocol — and each says where the other lives. `kept`.
- **R127-02 — the router compares bytes where they sit, and the length check is the caller's.**
  `tcp_read` answers a count into `bytes`, and the subset has no `&[u8]` → `str`; so `find` takes
  `n` from the read (never a `strlen`) and `eq_at` compares a literal at an offset, while the
  `plen == 7 && eq_at(b, sp + 1, "/health")` shape is what keeps `/he` from matching `/health`.
  The alternative — a `bytes` → `str` builtin — is a language change on rung B, and adding it to
  unblock one example is the tail wagging the dog. `kept`, with the gap recorded in `12 § 8.82`.
  `ADMIT` was not used and no contract moved.
- **R127-03 — the second `tcp_read` per request is a framing assumption, and the crate says so.**
  Four requests, four reads: each request arrives in one `recv` on loopback, so one read per
  request is *true here* and is exactly what `12 § 8.80` says a protocol must not assume. The
  crate's header names it, `12 § 8.82` names it, and the version that frames requests and bodies is
  `keep-srv.krt`, in the subset, where all three engines can measure it. A demo that hides its
  assumption is the thing this repository keeps refusing to ship. `kept`.
- **R127-04 — `201` for `POST /echo` without reading a body is a route, not a lie.** The status is
  what a `POST` to a storing path means; nothing is stored, and the entity is `stored\n`. Rewriting
  it as 501 would be honest and would also throw away the one request in this program whose method
  matters, which is the `POST` arm of the router under test. The body is not read because there is
  no `Content-Length`-driven read here; `http-demo` is the crate that parses that header, and the
  two crates together are the whole picture. `kept`.
- **R127-05 — a `bytes` parameter type is fine; a `bytes` in an array is not used.** The helpers
  take `b: bytes` and it works in both engines because a `bytes` value is a pointer with a count in
  front of it and nothing here stores one in a container. Had the parser needed a table of buffers
  this would have been a different version; it does not, and the crate stays inside what the two
  engines already agree on. `kept`.
- **R127-06 — two rows in gate 13's second table, and the reason each is there.** `net-talk` proves
  the eight builtins agree across engines on the raw wire; `http-serve` proves they carry a
  protocol. Both assert *output* equality between the binary and `karat run`, line for line, which
  is the strongest statement a gate can make about two runtimes without a code diff. `karatc`'s
  own sentence for `http-serve` is `cannot type this let`, at the family choice — a generic refusal
  for a specific cause, and gate 13 prints the tool's words rather than ours. `kept`, and the
  generic sentence is a candidate for a named refusal in a later version (a `tcp_*` name that
  `karatc` could say out loud).
- **R127-07 — `http-demo`'s closing lines changed, so its 32-line table had to be re-checked.**
  A doc sentence inside a program is still a claim that a gate compares: `bootstrap/karatn.ps1`
  compiles `http-demo` and compares its output against `karat run`, and `bootstrap/subset.ps1` does
  the same for the C backend. Both are green after the edit, which is the only reason it is safe to
  edit a printed paragraph. `kept`.

## Pass 128 — v1.04, the evaluator gets its cores

- **R128-01 — `par_run` in `karat run` was a loop, and the parity claim was true of the answer and
  false of the machine.** `12 § 9` said all four calls are lowered by every engine; for `par_run`
  that meant the evaluator computed the same sum by doing the work serially. A repository that
  measures parallelism in the image and assumes it in the interpreter is measuring its own
  intention. The interpreter now spawns `min(cores(), chunks)` threads with a contiguous chunk run
  each and adds the partials after the join, which is the same decomposition as `krt_par_run` and
  as the emitted runner, so the sum is a property of the program. Measured on `examples/parallel`:
  `seq 2999997 in 136 ms` against `par 2999997 in 31 ms`, 4.4×, asserted by gate 13 on the run it
  just made. `fixed`.
- **R128-02 — a worker cannot borrow the program, so the program became an `Arc`.** `run(&mut
  self, prog: &Program)` hands the body a reference with the caller's lifetime; `std::thread::spawn`
  demands `'static`, and the borrow checker refuses the obvious version. The alternatives were a
  deep clone per worker — which makes the cost of parallelism scale with the size of the program
  instead of the size of the job — or a raw pointer and an `unsafe` claim that the program is
  immutable. It *is* immutable after `parse`, so `Arc<Program>` states that in the type system and
  costs one atomic increment per worker. One construction point (`main.rs`) was rewritten, which is
  why the change is eight lines there and not a refactor. `kept`.
- **R128-03 — the constants were the trap, and a crate the gate already ran caught it.** `run()`
  installed the prelude — crate-level `const`s and `impl` associated constants — once, then
  executed `main`. A worker that starts at the body therefore starts without `GRID_W`, and
  `examples/compute` said `error: runtime: undefined name GRID_W` the first time it ran under the
  new path. That crate is in gate 13 and in gate 10, so the defect could not have been shipped
  quietly; the fix is `prelude()` as a step each worker runs, which is O(constants) per worker and
  not O(body), and the failure sentence is written into `12 § 9` so the next person to touch this
  path starts from it. `fixed`, and the diagnosis is the version's most useful paragraph.
- **R128-04 — a worker may print nothing and may not write a global the parent reads back.** Each
  worker builds its own `Interp`, so it owns its frames, its globals and its output. This is a
  *difference* from `krt_par_run`, where the threads share one address space and one `println`
  buffer, and it is named rather than hidden: the language has no atomics, so a shared counter would
  be a data race with a lock in front of it, and the answer a program gets back from `par_run` is
  the sum — which is the interface. A crate that wants to publish more than a sum needs
  `thread::spawn` and a channel, which is the rung's next step and not this version's. `kept`.
- **R128-05 — nesting degrades to the sequential path, by decision.** A `par_run` reached inside a
  worker sees `thread_local! IN_WORKER` and runs the loop. The alternative — a pool that spawns
  pools — multiplies threads by threads and turns a 12-thread machine into 144 contenders on a
  scheduler that has no idea what the chunks are worth. A single-core host takes the same
  sequential path, so the program is correct everywhere and parallel where the host is; `cores()`
  is still the host's number rather than a constant (`AGENTS.md` rule 10). `kept`.
- **R128-06 — the compiled binary prints 1 ms against 2 ms on the same crate, and that row is not
  asserted.** At a million iterations four thread spawns cost more than the work. Asserting a ratio
  there would have forced either a bigger `n` — which makes the gate slow — or a claim that the
  compiled engine is slower than the interpreter, which is a statement about thread creation, not
  about lowering. What the gate asserts is the sum, which all three engines answer identically.
  The general rule this version re-states: a ratio below the size at which the parallelism pays for
  itself measures the job, not the engine. `kept`.
- **R128-07 — the assertion reads the log and its thresholds are chosen to fail loudly.** Gate 13
  greps `seq (\d+)`/`par (\d+)`/`seq \d+ in (\d+) ms`/`par \d+ in (\d+) ms`/`cores (\d+)` out of
  the run's own output and requires equal sums, `msSeq > 50` and `msPar * 2 < msSeq`. On a single-
  core machine the last clause fails, exactly as gate 19b's accelerator clause does, and that is
  the intended behaviour: a machine that cannot show a factor of two cannot certify this claim, and
  a gate that passes anyway would be certifying nothing. `kept`, with the caveat stated where the
  gate lives.
- **R128-08 — adding one fixture crate moved five counters at once.** `examples/parallel` changed
  `karat check examples vendor` from 19 files to 20, `diff`/`shape`/`census` from 83 files to 84,
  `agree` from 21 checks to 22, gate 13 from 9/9 to 10/10 by `karatc` — and every one of those
  numbers is written down in `00 § Canonical` or in a baseline paragraph. Nothing in this
  repository is "just a demo": a fixture is a measurement, and the documentation face of adding
  one is larger than the crate. Recorded here because the next crate will cost the same.
  `kept`.

## Pass 129 — v1.05, a thread is a number the program holds

- **R129-01 — the gap on rung E was not parallelism, it was a thread a program could hold.** `par_run`
  is the library's interface: chunks in, one sum out. A crate can say "use every core" and cannot say
  "start this, keep it, ask it later" — no state handed in, no per-piece answer back, nothing kept.
  Two builtins close that: `thread_start(work, arg)` answers a handle, `thread_join(h)` waits and
  answers what `work(arg)` returned. The shape is `par_run`'s fourth argument, a **path** and one
  `i64`, because the language has no closures and a thread that carried a captured environment would
  be a scheduler inside the language. One number in, one number out is the honest size of the step,
  and it is the whole of what rung E had left. `fixed`.
- **R129-02 — a handle that is never reused is what makes a second join a read, not a defect.** The
  table of slots doubles from 64 (`krt_thr_grow`, rule 10: a capacity a program can exceed, never a
  number written into one), slots are appended and never recycled, and the number `thread_start`
  answers is an index into it. A program that joins one handle twice therefore prints the first
  answer twice instead of `unknown thread handle 1`; the second join reads `Done(v)`. The fixture
  asserts exactly that (`again 200000 200000`) because the alternative — recycling a slot after a
  join — would make a handle a dangling pointer with no way for the program to know. `kept`.
- **R129-03 — a thread the OS refuses runs on the caller's stack instead of failing the program.** A
  program whose answer does not depend on *when* `work` ran must not fail because a machine said no:
  `CreateThread`/`pthread_create` can be refused by stack space, a `ulimit` or a hardening layer, and
  the runtime calls `work(arg)` in place and marks the slot finished when it is. That is the same
  degradation `par_run` already has on a single-core host, one level down, and it is the reason a
  gate cannot measure this path — a box that refuses threads is not a box this repository has.
  `fixed`, and the decision is in `12 § 8.83` where the next person will look.
- **R129-04 — the two engines disagree about where a failing thread's sentence appears, and that is
  written down rather than smoothed over.** A failed `req`/`ens` or a trap inside a thread ends the
  *process* in the `c` engine, because `krt_fatal` is the same routine on every stack. In the
  evaluator the worker's `Result` comes back and `thread_join` reports `error: runtime: …`. The
  alternatives were a trap a `join` could swallow in C — a wrong answer, silently — or an error
  channel in an engine with no thread stack of its own. Naming the difference costs one paragraph and
  keeps both engines honest; pretending it away costs a program's correctness on the one path a gate
  is least likely to reach. `kept`.
- **R129-05 — one layer of nesting, and it is a rule rather than an accident.** A thread a program
  started may itself call `par_run` and see every core — the evaluator clears `IN_WORKER` for it, and
  C never set it — while a `par_run` worker may not start more threads: a nested `par_run` reached
  inside a chunk runs in place. A pool that spawns pools multiplies threads by threads, and a number
  a program asked for must not quietly become the number a scheduler decided. The flag that enforces
  it was already there for `par_run`; this version gives it a second meaning instead of a second
  mechanism. `kept`.
- **R129-06 — the compiled runtime header had drifted, and gate 6 caught it before a commit.** Adding
  the thread runtime to `cgen.rs` changed what `karat build --emit-runtime` writes, and
  `bootstrap/karatc/krt_runtime.h` was still the v1.04 text: `bootstrap/selfhost.ps1` section 1 went
  red with `has drifted from karat build --emit-runtime` (71,098 B on disk, 74,062 B emitted). The
  header is the runtime the `karatc`-built binaries link against, so a drift there is two runtimes
  with one name. Regenerated from the emitter, the gate's first section is green and the fixpoint is
  untouched (158,912 B, 4/4) — which is also the proof that the header is not part of the fixpoint
  and only of what `cc` sees. `fixed`.
- **R129-07 — two sentences this repository shipped in v1.04 were false, and this pass found both.**
  (a) "a worker may print nothing": measured, a four-chunk `par_run` prints its four lines, because
  every `println` locks `std::io::stdout()` for its own line. What is true is narrower and more
  useful — a worker *may* print, and the order **across** workers is the scheduler's, so a chunk
  whose output must appear in order cannot be the one that prints it. (b) "the image's own `par_run`
  in `karatn` is still the serial loop": false since **v1.00**, whose `bootstrap/karatn/src/main.krt`
  emits four moves and `call_l(S, C, LBL_PART)` — the image has spawned since that version, and only
  a stale comment beside the code said otherwise. Both statements are corrected in `12 § 9`, `11 § 4`,
  `09`, `CHANGELOG v1.04` and the v1.04 baseline of `AGENTS.md`; the bookkeeping of a repository is a
  claim like any other and this is what it looks like when one is caught. `fixed`.
- **R129-08 — the two compiled compilers decline the pair, each in its own words, and the gate prints
  the words.** `karatc` stops at the second join: ``line 80: cannot type this `let` (at `;`)`` — and
  `karatc`'s line numbers are zero-based, so that is line 81 of the file, which is the kind of
  detail a quotation in a document has to get right. `karatn` does not reach the type pass:
  `cannot parse near byte 24040 (check 21)` at the first `thread_start`, because a path as a call
  argument is a form its parser does not have — a *different* gap from `par_run`, which the mirror
  does lower. Both are recorded rather than papered over, and `bootstrap/subset.ps1` gains the two
  rows that make them measurements: `threads` in the built table (`3/3` now) and `threads` in the
  refusal table (`6 refused`). `kept`.
- **R129-09 — one fixture moved eight counters, exactly as R128-08 predicted.** `check examples
  vendor` 20 → **21** crates and files; `diff` 84 → **85** files / 173,418 → **173,818** tokens;
  `shape` 84 → **85** / 1,200 → **1,202** items; `census` 84 → **85** / 781 → **783** functions /
  16,513 → **16,546** statements; `agree` 22 → **23** checks; `proofs` 12 → **15** crates / 114 →
  **127** comparisons; `subset` 10/10 + 2/2 + 5 → 10/10 + **3/3** + **6**; `tools/karat` 15,999 →
  **16,215** lines (`cgen.rs` 6,044 → 6,169, `interp.rs` 1,841 → **1,932**). Every one of them is a
  sentence in `00 § Canonical` or in a baseline, and the reason they are written down is that a
  counter nobody re-measured is a document that lies by staying still. `kept`.
- **R129-10 — what the pair is not, said in the same section that ships it.** No channel, no mutex, no
  thread-local storage, no scheduler: a handle is a number and a join is one blocking read. A global
  is per-thread in the evaluator and shared in `c`, so a thread that publishes through a global is a
  trap in one engine and a race in the other — named in `12 § 8.83` rather than discovered later. The
  next step on this rung is a heap two threads can name, and this version does not pretend the
  handle is it. `kept`.
## Pass 130 — v1.06, the rule the runtime did not keep

- **R130-01 — a rule in the prose that no compiled program honoured, found after the push.** `12
  § 8.83` said a `par_run` reached inside a `par_run` chunk runs in place, and the evaluator says so
  with `IN_WORKER`. The C runtime had no such flag: `krt_par_run` saw `t = cores()` and spawned
  regardless of which thread it was on, so a nested run in a binary multiplied threads by threads and
  only happened to print the same numbers — right answer, wrong rule. A rule the compiler's output
  does not keep is a rule the repository does not have, so the runtime now carries it: `krt_in_worker`
  is thread-local, `krt_par_body` sets it for the length of its loop, and a `krt_par_run` that finds
  it set runs `[0, n)` as one job on the caller's own thread. `fixed`.
- **R130-02 — the flag is saved and restored, not cleared, because a chunk can call back in.** The
  nested run goes through `krt_par_body` too, so clearing the flag at the end of the inner loop would
  unmark a thread that is still inside an outer chunk — and the next `par_run` it reaches would spawn.
  `int was_worker = krt_in_worker; … krt_in_worker = was_worker;` keeps the depth instead of the last
  writer's opinion, which is the same discipline `IN_WORKER` gets in the evaluator (a fresh worker
  clears it once, at construction, and never again). `kept`.
- **R130-03 — `__declspec(thread)` on mingw is a warning, and gate 6 printed it.** The first cut put
  `__declspec(thread)` under `_WIN32`; gcc answered `warning: 'thread' attribute directive ignored
  [-Wattributes]` in every C file `bootstrap/selfhost.ps1` compiled — the binaries were still right,
  because a variable gcc ignores is a *single* variable and a nested run is rare, but "right by
  accident" is exactly what this pass was fixing. Now `__thread` wherever the compiler has it and
  `__declspec(thread)` only under `_MSC_VER`; the same gate prints no warning. `fixed`.
- **R130-04 — the rule is counted, not asserted: 19 threads where a spawning pool wants 163.**
  `%TEMP%\kt-layer` asks for 24 chunks that each ask for 12, so a pool that spawned pools would hold
  7 + 12 + 144. `Get-Process` samples **19** — the 7 a serial twin shows plus the outer layer's 12 —
  and the work is still shared: `sum 1439999928` in **182 ms** against the twin's **616 ms**.
  `%TEMP%\kt-nest` has two program threads each call `par_run` inside `work` and prints `nested 99999
  199999` / `flat 99999 199999` from `karat run` and from the binary, which is the other half of the
  rule: the layer above the pool is the program's and still sees every core. `kept`.
- **R130-05 — the runtime header drifted on the first build, caught by the same gate that caught it
  last version, so the CHANGELOG now prints the size.** Adding the flag changed what `karat build
  --emit-runtime` writes (74,062 → 75,431 B) and `bootstrap/selfhost.ps1` section 1 went red before a
  single test ran. That is the second version in a row where forgetting the regeneration is the
  likeliest mistake, so the number is now written in `CHANGELOG v1.06`, `12 § 8.83` and the baseline
  below — a size in the prose is a size the next person can compare. `fixed`.

## Pass 131 — v1.07, the half rung E was missing

- **R131-01 — half a feature is a feature that only one engine has.** The C block for `chan_*` was
  written first and the evaluator second, and at the halfway point `examples/channels` could have been
  made to "pass" by running it on one engine only. The check that mattered was the one that came
  before any claim: the same eight lines, from `karat run` and from the binary, 212 bytes both ways.
  A builtin that exists in one engine is a prelude, not a language. `kept`.
- **R131-02 — the channel table had to be an `Arc`, because a worker is a *new* `Interp`.** `thread_start`
  and `par_run` each build a fresh evaluator over the crate's `Arc<Program>`; an evaluator is
  `Rc`/`RefCell` and cannot cross a thread, so nothing of the caller's can be borrowed into the worker
  — every shared thing has to be cloned in. The first cut had the field but no clone at either spawn,
  which reads correct and behaves as "the handle is unknown inside the thread". Both spawn sites now
  carry `let chans = self.chans.clone(); … it.chans = chans;` before `prelude()`. `fixed`.
- **R131-03 — a condition variable's wait is a loop, in both engines, and the Rust one said so by
  refusing to compile.** `Condvar::wait` returns `LockResult`, and the first draft mapped it with
  `?`, which does not convert `PoisonError` into the evaluator's `Ctl` — the compiler rejected the
  shortcut and the fix became an explicit `match` with the poisoned-lock sentence in one place. C's
  side was written as `while (c->count == 0) krt_cv_wait(...)` from the start; a single `if` there is
  the lost-wakeup bug, and the two engines now agree on the loop as well as the answer. `kept`.
- **R131-04 — `karatn`'s "cannot parse" is a name table, not a syntax gap, and the doc has to say
  which.** The gate prints `cannot parse near byte 24141 (check 21)` for `channels`, which reads like
  the queue is unparsable. A probe outside the tree settles it: `let c = nosuchbuiltin(1, 2);` fails in
  exactly the same shape, so the mirror's front end resolves call names against a closed table and a
  name outside it is not a parse — the same door `thread_start` closed in `§ 8.83`, and one `par_run`
  passes through because it is a name the mirror has. The refusal sentence stays in the record; the
  cause is written next to it rather than guessed. `kept`.
- **R131-05 — growth is the only capacity story, and the demo crosses it.** The ring doubles from 64
  and the table doubles from 64, so 1,000 values cross four doublings and four channels never grow the
  table — both measured by running the crate, not by reading the loop. A bound was never an option
  (rule 10): a queue a program can fill is a queue the program must be able to exceed. `kept`.
- **R131-06 — the runtime header moved again and the gate caught it before a test did.**
  `karat build --emit-runtime` writes to the working directory, and the file it writes is
  `bootstrap/karatc/krt_runtime.h` only after a copy; section 1 of `bootstrap/selfhost.ps1` compared
  75,431 B against 78,978 B and went red on the first run. Third version in a row where the omission is
  the likely mistake, and the third where the size is now printed in the CHANGELOG, in `12 § 8.84` and
  in the baseline. `fixed`.

## Pass 132 — v1.08, a name two threads share and a value they do not

- **R132-01 — a thread-local needs a storage class, and `v1.06` already picked one.** `krt_in_worker`
  was `__thread` / `__declspec(thread)` behind an `#if`; the TLS pair needed the same decision, so the
  `#if` became `KRT_THREAD_LOCAL` and both uses share it. Two thread-locals written by two `#if`
  blocks is how a runtime ends up with two answers to one question — and the second answer is the one
  that gets compiled on the platform nobody tested. `kept`.
- **R132-02 — `tls_new` from two threads at once.** A plain `++` on the slot count is a lost update,
  and a lost update here does not corrupt a value: it hands two callers the same slot, which is
  exactly the promise this feature makes and cannot break. There is no lock to take, so the fix is
  an interlocked increment (`InterlockedIncrement64`, `__atomic_add_fetch`), and the reads of the
  count stay plain loads — the worst a race there can do is answer `unknown thread-local slot` for a
  handle another thread took in the same instant, which is a diagnostic, not a wrong number. The
  evaluator's `AtomicUsize` says the same thing in one line. `kept`.
- **R132-03 — the storage has to grow per thread, not per process.** A fixed 16 slots would be a
  capacity a program cannot exceed — rule 10, and the mistake `v1.07` avoided with the ring. But a
  TLS block cannot be grown under a global lock without making every `tls_get` contend, so the block
  is `krt_alloc`'d on the thread's first write, doubled, and copied forward: the growth cost is paid
  by the thread that asked for it and by no other. `kept`.
- **R132-04 — "unset" had to be distinguishable from "0" only by a sentinel, and that is stated.**
  `tls_get` on a slot this thread never wrote answers `0`. A runtime could return a second value
  saying whether it was set, and that would be a two-value return this language does not have; the
  sentence in `12 § 8.85` says so and `examples/tls` writes a sentinel to show the difference is
  available to a program. Stating the shape is cheaper than a `tls_isset` that every caller ignores.
  `kept`.
- **R132-05 — the header drifted a second time inside one version.** `bootstrap/karatc/krt_runtime.h`
  was regenerated after the first cut (80,658 B), the slot allocation changed afterwards, and the
  header had to be regenerated again (81,153 B) and `selfhost` re-run before the gates could be
  believed. The rule from `v1.07` holds and is worth repeating: the header is a build product of
  `cgen.rs`, so any edit to the runtime text is a header edit plus a `selfhost` run, in that order,
  before a commit. `kept`.
- **R132-06 — `shape` failed on a race, not on a byte.** The `lexer` crate is built by both `shape`
  and `census` from the same path, and run back to back in one chain they collide on
  `bootstrap/lexer/target/c/lexer.exe` — `Permission denied` from `ld.exe`. Re-running `shape` alone
  was 87 files / 1,209 items / 0. The gate chain is serial for a reason the chain itself cannot
  enforce: gates that share a build directory must not overlap with an orphan from the previous gate.
  `noted`.

## Pass 133 — v1.09, a block two threads own

- **R133-01 — a `[i64]` cannot be the shared thing, and the demo says why.** An array belongs to the
  frame that made it, so a second thread's array is a different array; only a handle can name one
  block from two threads. The tempting shortcut was to reuse the arena and call two threads pushing
  into "the heap" — that would have been two blocks with one name, which is the failure the demo's
  sum is designed to catch (124750 + 624750 = 749500 is unreachable by two separate blocks). `kept`.
- **R133-02 — one lock per block, because a global lock is a serialiser with extra steps.** A single
  heap lock would have been simpler to write and would have made every push anywhere wait on every
  other push. Per-block lock, and a spin for the handle table only — the table is touched when a
  block is created and never again. Growth copies under the block's own lock, so two threads that
  both need a bigger buffer cannot both win, and no thread that is only reading pays for it. `kept`.
- **R133-03 — a hash-style demo would have failed the parity claim.** The first cut printed the
  return value of each thread's last `heap_push`, which is the length at that moment: 500 and 1000
  when the threads run one after the other and 747 and 1000 when they interleave. Both are correct
  and only one is byte-identical, so the line now prints a bound (`both pushes landed true`) and the
  first element as a set (`one of 0 and 1000`). A demo that measures a shared block must not print
  what the schedule decides. `kept`.
- **R133-04 — the two engines disagreed on a bad index, and that is not a value to document away.**
  The C runtime called `krt_fatal("heap index out of range")` while the evaluator answered `0` — a
  zero that a later `sum` would happily hide. The evaluator now refuses with `heap index {i} is
  outside a block of {n}`, and the rule is the one `v1.07` set: a diagnostic in one engine is a
  diagnostic in the other, or the gate is measuring two features. The gate chain was stopped five
  minutes in and restarted rather than carrying a documented asymmetry into a tagged version —
  cheaper now than in a version's text. `kept`.
- **R133-05 — `shape` collided with `census` again, and the fix is procedural.** Both build
  `bootstrap/lexer` from the same path; back to back, `ld.exe` answered `Permission denied` on
  `lexer.exe`. Re-running `shape` alone gave 88 files / 1,212 items / 0. The chain runs gates
  serially, and a second run of a gate that shares a build directory has to be serial too. `noted`.
- **R133-06 — the header is not part of this version's numbers twice.** `interp.rs` changed after
  the header was regenerated (the out-of-range fix) and the header did not change at all, because
  the header is `cgen.rs`'s text and only `cgen.rs` moved the first time. Checking with `Get-FileHash`
  before re-running `selfhost` is cheaper than discovering it in `selfhost §1`. `kept`.

## Pass 134 — v1.10, a queue of jobs a program hands over

- **R134-01 — the fourth shape was the one every earlier demo could have used.** `thread_start`,
  `chan_*`, `tls_*` and `heap_*` all require the program to start a thread and to keep its join
  handle; a scheduler asks the program for work and keeps the threads itself. Writing it last was
  right: `sched_submit` needs a heap handle to write an answer into (`v1.09`) and a channel if it
  wants a stream (`v1.07`), so the scheduler is the piece that *uses* the other three rather than
  a fourth alternative to them. `kept`.
- **R134-02 — a job's return value is discarded, deliberately.** The easy shape was to collect
  results per job, which would have needed a future or a handle per submission — a new type in a
  language that has one integer. Discarding the value and pointing at the heap is the same answer
  `v1.07` gave for messages, and it keeps the promise small enough to state: nothing is promised
  before `sched_wait` returns. `kept`.
- **R134-03 — one condition variable would have woken the wrong waiters.** Workers wait for work,
  the waiter waits for emptiness; a single `cv` means a broadcast wakes both kinds, and the
  program either spins or misses. Two variables, `job_cv` and `idle_cv`, plus `live` counted under
  the queue's own lock so "queue empty" and "no job in flight" are the same fact. `kept`.
- **R134-04 — `sched_stop` drains, and the demo shows the consequence.** The first cut set `stop`
  and returned, which loses queued jobs — a "stop" that silently drops 200 submissions is a
  scheduler that cannot be stopped safely at the end of a program. The loop condition became
  `count == 0 && stop`, the workers drain, and the demo then submits once more to show the inline
  rule from the other side. `kept`.
- **R134-05 — the evaluator runs the jobs on the calling thread, and that is a value claim only.**
  An `Interp` is `Rc`/`RefCell` and cannot cross a thread, so `sched_wait` pops and calls on this
  thread. The temptation was to fake timing or to skip the queue entirely and answer 200 without
  running anything — both would have made the demo's sum untestable in the evaluator. The counts
  and the sums are real in both engines; the wall clock is not claimed anywhere. `kept`.
- **R134-06 — the demo prints no scheduling fact.** 200 jobs into a block: the wait answers a
  count, the heap answers a length, and the sum is a sum. Nothing prints which worker took which
  job, the worker count, or the return value of a `heap_push`. Five runs of the binary were
  byte-identical before the gate chain started, which is the check that the demo measures the
  feature and not the schedule. `kept`.
- **R134-07 — a two-line anchor cost one failed edit, and the lesson is mechanical.**
  `[regex]::Escape` matches a substring, so `        let heaps = self.heaps.clone();` with no
  leading newline also matched the twenty-space copy in `par_run` — the evaluator then would have
  had a `scheds` cloned in one worker shape and not the other. Every anchor now carries a leading
  newline or its neighbour line, and a `count != 1` throw before any write. `kept`.
## Pass 135 — v1.11, an image that imports nothing

- **R135-01 — `--no-os` is a construction, not a subtraction.** The first cut emitted the ordinary
  image and then removed the import table; the import guard (added at the same time) immediately
  named four imports — `GetStdHandle`, `WriteFile`, `VirtualAlloc`, `ExitProcess` — and none of them
  came from the program. Two of them came from `runtime()`'s eight routines, one from the entry
  point's `ExitProcess`, and the fix was structural: `import_prefix` became 0 and `build_pe` took
  the directory as an argument, so `.rdata` starts at the first string and nothing is patched
  against a descriptor that is not there. An image that never had an import table is a different
  construction, not the ordinary one with a hole in it. `kept`.
- **R135-02 — the runtime a freestanding image keeps is the part that reaches no import.** Returning
  early from `runtime()` failed with `unfixed label err_ovf_add`, then `rt_div`: the arithmetic still
  jumps to the eight trap labels, and `/`/`%` by a variable still calls `rt_div`/`rt_rem`. Dropping
  them would have silently removed the overflow checks — a different language under a flag. So the
  eight labels are emitted as `ud2` (the fault *is* the message on a machine with no console) and the
  two division routines were lifted into `rt_div_rem()` so both runtimes call one copy. `kept`.
- **R135-03 — an address is the claim, and the evaluator's window is the same address.** The
  intrinsic takes an `addr` rather than a buffer handle because there is no allocator to hand a
  program memory; the evaluator has no address space at all, so it keeps one MiB at the same base
  (`0x0000_2000_0000_0000`) as a `Vec<u8>`. Out of range is a diagnostic there and a fault in the
  image, and the asymmetry is written down rather than smoothed over — a buffer can be checked for
  free, a page cannot. `kept`.
- **R135-04 — the gate had to become the machine.** There is no loader here to be the other half of
  the contract, so `bootstrap/no-os.ps1` maps the image at its preferred base, maps the window,
  copies the sections, and calls the entry point through `GetDelegateForFunctionPointer`.
  `VirtualAlloc` at a requested address fails rather than moves, which is exactly what a
  reloc-stripped image needs, and the gate asserts the returned address *equals* `0x140000000` rather
  than trusting it. `kept`.
- **R135-05 — two bugs, one byte each, and the read-back found both.** The first run compared
  `no os, one image1424 ok` (23 bytes) with an expectation of 25: the program had written the digits
  immediately after the text, and the gate's `TrimEnd("`n")` had been broken by the bulk edit that
  replaced markdown quotes with apostrophes — it had become `TrimEnd("'n")`, trimming an apostrophe
  and an `n`. The program gained a space and the gate's trim became `[char]10, [char]13`. A product
  of 24 bytes is small enough that a wrong one is obvious, which is the reason the demo writes to
  memory at all. `kept`.
- **R135-06 — the by-name refusal moved to where it can be measured.** `no-os` looked like the
  eleventh row of gate 13's refused table; it was not, because `karatc` *accepts* the crate and
  writes `fn___store8(...)` — a C call to a function no unit declared — so the row went red with an
  empty diagnostic. The gate now says what happens instead, in gate 15: `karat build` refuses by
  name (`__store8`) and `karat native` without `--no-os` gives the operating system as the reason,
  and `12 § 8.88` names the hole in the two bootstrapped compilers as the first item after this
  version rather than hiding it behind a green row. `kept`.
- **R135-07 — `Marshal.Copy` has no five-argument overload.** Reading one byte *past* the message
  needed a pointer at `window + 24`, not an index into a byte array: the five-argument form does not
  exist, and the four-argument forms take either an `IntPtr` or a `byte[]` as the source, never a
  start index on the pointer side. One `$tailAt = [IntPtr]([int64]($dev + $expectedBytes.Length))`
  and the four-argument form. A gate is code too, and its bugs look like measurements. `kept`.
## Pass 136 — v1.12, the name with nothing behind it

- **R136-01 — the hole was closed where it was opened, in the shared front end.** v1.11 named it
  (`fn___store8` written against no declaration, exit 0) and put it first on the list; the obvious
  alternative was to fix it in the C emitter, which would have left `karatn` — a compiler with no C
  emitter — writing its own bare symbol one arm later. Both compilers now refuse at the point where
  each of them knows a name has no declaration: `karatc`'s `emit_call`/`emit_fn_ref` fallbacks
  (`call_refuse`) and `karatn`'s last arm in `expr_prim0` (`fail_name`). Same sentence, same
  status, two readers. `fixed`.
- **R136-02 — the emitter still prints the symbol, and the status still says no.** `call_refuse`
  does not suppress the `fn_<name>` it used to print, because the C already written must stay
  parseable while the diagnostic is printed once per call; what changed is that `compile` now reads
  `S_NERR` and refuses to finish — *2 error(s) — no C written*, exit 65. A partial unit behind a
  nonzero status is honest; a partial unit behind 0 was not. `kept`.
- **R136-03 — `check 21` named a byte when the complaint was about a word.** `karatn` refused a
  genuinely undeclared identifier already, but with `cannot parse near byte N (check 21)` —
  a sentence whose only specific part is a parse offset the reader cannot map to a line. `fail_name`
  prints the identifier as the source spelled it and points at `12 § 8.13`, which is the same
  apparatus the Rust front end uses for the same mistake. `fixed`.
- **R136-04 — the gate moved 12/12 to 9/15, and that is the gate getting truer.** `agree` counts
  crates both compilers accept; three of its twelve were `http-demo`, `lexer` and `no-os`, and all
  three were accepted only because a name in the output happened to exist. Before believing the
  count had fallen for a good reason, `karatc` was rebuilt from `HEAD` and pointed at the same
  crates: it refuses `examples/physics` too (`cannot type this let`), so the three rows are not
  collateral from this change. And `subset` — which assembles units with their dependencies, the
  case where the names *do* exist — is still 10/10 built, linked, run and compared. Written down
  because a gate whose number improves when a hole closes is a gate that was measuring hole.
  `fixed`.
- **R136-05 — a literal the second compiler could not read, under the same refusal.** `no-os` was
  refused by `karatn` at `check 93`, a semicolon, for `const DEV: i64 = 0x0000_2000_0000_0000;`:
  the `const` reader took the `0`, stopped at `x`, and read what followed as a struct constructor,
  so the complaint landed on the wrong token three lines later. `const` now reads `0x`/`0X` with `_`
  between digits, and the expression reader takes `_` in both bases. Two refusals, one sentence
  each, and the one about the name is the one that survives. `fixed`.
- **R136-06 — `[regex]::Replace` will not take a scriptblock, and CRLF will not stay put.** The
  first edit passed a scriptblock as the replacement delegate; PowerShell stringified it, the
  newlines were swallowed, and two fallbacks collapsed into `print!("fn_");print!("fn_");` with a
  misplaced `} else {`. Rebuilt from `[regex]::Matches` groups plus exact string splicing.
  Separately, `bootstrap/karatc/src/main.krt` is CRLF and `bootstrap/karatn/src/main.krt` is LF: one
  whole-file rewrite showed as 9,119 changed lines for an 11-line change. Both are now checked with
  `git diff --stat` after every edit rather than trusted. `kept`.
- **R136-07 — every number that had to move, moved together.** The fixpoint is now 159,399 B /
  `D53FB452B7EE1D43`, stage 2 is 353,074 B, `karatn` is 798,208 B, the image it writes is 1,026,048
  B, `karatc` as machine code is 341,504 B, and `karatn`'s C route is 813,195 B — and `00`'s
  census lines moved to 175,863 tokens, 1,221 items, 801 functions / 16,743 statements. Two stale
  counts were found while doing it and were wrong before this version: `00` said `karatn`'s source
  was 14,221 lines (it was 14,763 before this pass) and 309 functions (it was 324), and the
  document line count said 8,574 (10,885 is measured). Stale numbers are not "close enough": they
  are the reason the measurement, not the paragraph, is the authority. `fixed`.
## Pass 137 — v1.13, the image that called its own first instruction

- **R137-01 — the empty runtime was a call to offset 0, and only a mapping could see it.** `--bare`
  skipped `emit_runtime` wholesale (`12 § 8.70`), so any program that reached a runtime label got a
  `call` to a label nobody had marked — offset 0, the image's first instruction. The headers were
  right, `.rdata` held the object, the code around the call was correct, and the file's own bytes
  said nothing about it: what found it was mapping `examples/no-os` and calling its entry point
  (stack overflow, then `objdump` showing `call 0x140001000`). A defect whose evidence is a machine
  instruction the compiler wrote is not found by re-reading the compiler. `fixed`.
- **R137-02 — the whitelist has to include this program's own functions.** The first guard refused
  every label `bare_carries` did not name, and user functions are labels too — they start at
  `LBL_FIRST` (230) and are marked by the program's own emission rather than by `emit_runtime`.
  Caught by reading the four `call_l` sites that take a variable label (7319, 7596, 7757, 9865)
  before a byte existed: a guard that had shipped as first written would have refused every
  function call in every bare image. `fixed`.
- **R137-03 — one patched site, and it is named in the gate.** A bare image's epilogue is
  `NtTerminateProcess` by `syscall`, which is right when the image *is* the process and wrong when
  the entry point is a call from a harness. The gate turns those two bytes (`0F 05` before
  `leave; ret`) into two `NOP`s, asserts exactly one such site, and says so in its header and in
  `12 § 8.90`. Running the image as a process instead would leave the window in another address
  space; changing the compiler's epilogue would trade a real behaviour for a test's convenience.
  `kept`.
- **R137-04 — the new sentence follows the old one, and the flag has two names.** The print refusal
  already read `karatn: bare: a print needs WriteFile, and a bare image has no import table`; the
  new refusals read `karatn: bare: this program needs <feature>, and a bare image has no import
  table (12 § 8.90)` rather than inventing a second shape for the same fact. And because the Rust
  backend calls this construct `--no-os`, `karatn` accepts that spelling too — the gate asserts the
  two spellings write the same bytes, so a crate's build line does not have to know which compiler
  builds it. `fixed`.
- **R137-05 — the fixpoint did not move, and that is the interesting part.** `karatc` is untouched
  this version, so `stage1.c` is still 159,399 B with FNV-1a `D53FB452B7EE1D43` and stage 2 still
  353,074 B — while `karatn`'s own image moved 1,026,048 → **1,033,728 B** and its C route
  813,195 → **816,876 B**. Two fixpoints, two compilers: the one that changed moved, the one that
  did not change did not. `fixed`.
- **R137-06 — the four warnings are still there, and were not silenced to make a gate green.**
  `karat check examples vendor bootstrap --deny-warnings` reports 0 errors and the same four
  `W-0501`/`W-0502` pairs in `bootstrap/karatn/src/main.krt` that v1.12 reported (two loops without
  an `invariant`/`decreases` measure), so the flag exits 2 on them. Rule 1 forbids the short route:
  the loops stay as they are, the count is written down here and in `00 § Canonical numbers`, and
  the tree is reported as "0 errors, 4 warnings" exactly as v1.12 reported it. `kept`.

## Pass 138 — v1.14, a heap that is a section

Review of the release that gives a bare image its own arena. The comments below are the ones
that changed something; each names the claim and its verdict.

- **R138-01 — the gate's section bits were the wrong three bits, and the failure was loud.**
  `bootstrap/no-os.ps1` first asserted "readable and writable" as `flags -band 0x80000000` **and**
  `flags -band 0x00000004`. In a `PE32+` section header read is `0x40000000`, write is
  `0x80000000`, and `0x00000004` is not a section bit at all; `0xC0000080` has no bit 2, so the
  second half never held. Two images failed a check the images satisfied, and the honest reading is
  that the test was wrong, not the code: the mask is `0x40000000` / `0x80000000` / `0x00000080`
  (uninitialised data) now, and each of the three names what it means in a comment. `fixed`.
- **R138-02 — the arena belongs to the image, not to the program.** The gate also asserted that
  `no-os` — a crate that allocates nothing — carries *no* `.bss`, which v1.14 makes false on
  purpose: the section is declared by `build()` whenever `S_BARE` is set, because a program that
  might allocate cannot be given its arena at the first `zeros`. The assertion that is true and
  worth having is the pair: the section is there, and the bump pointer is exactly `0` after the
  call — an arena nobody asks for is an arena nobody touches. The block-usage, alignment and
  first-object assertions moved under a third argument (`$usesHeap`) so the two shapes are
  distinguished by the call and not by hoping. `fixed`.
- **R138-03 — a fixup kind is a range, and the range has two ends.** `build`'s fixup loop read
  `if kind >= FIX_CALL { target = 4096 + S[S_LBL + arg]; }`. `FIX_BSS` is 9, one past `FIX_JNZ`
  (8), so an arena size of 1,048,576 was used as a label id: `error[E-0700]: index 1163328 is out
  of bounds for length 147456`, exit 70, and the image never written. The condition is
  `kind >= FIX_CALL && kind <= FIX_JNZ`. This one is not a documentation defect — it is the reason
  the release took the time it took, and it is written into `12 § 8.91` so the next kind added to
  that enum is added with its upper bound. `fixed`.
- **R138-04 — the allocator was built without labels, because there are none left.** The obvious
  shape — mark a block, branch on exhaustion, emit `ud2` in the slow path — needs two label ids,
  and 1..230 are spent with `LBL_FIRST = 230` being where user functions begin; moving it would
   collide with the internal ids rather than with the user's. So `emit_balloc` picks with `cmovz`
  and jumps its own two bytes with `jbe +2` (`76 02`), and the sixteen instruction bytes are
  printed in `12 § 8.91` so the claim "it marks nothing" is checkable with `objdump` instead of
  taken on trust. The alternative was refused for a reason, not for a shortage of time. `kept`.
- **R138-05 — the capacity is the build's, and the gate builds two of them.** `ARENA_BSS` defaulting
  to 1 MiB would have been a constant in a product, which rule 10 forbids; `--arena=BYTES` is the
  override, `S[S_ARENA] = align(max(arena, 4096), 4096)`, and the gate builds the same source at
  1 MiB and at 64 KiB and asserts two different `SizeOfImage`s and two different hashes. Without
  that second build, "the caller decides" would be a sentence rather than a measurement. `fixed`.
- **R138-06 — the Rust backend refuses the new crate by name, and that is one line.**
  `karat native examples/no-os-heap --no-os` exits 3: ``direct backend: `zeros` needs an operating
  system, and `--no-os` builds an image with none (docs/12 § 8.88)``. `tests/agree.ps1` records it
  as the 29th check — both engines refuse, each in its own words — and `bootstrap/subset.ps1`
  records it as the eleventh refusal with `karatc`'s sentence, `a call to __store8: this unit
  declares no function of that name`. Two named differences, one line each, no fourth table. `kept`.
- **R138-07 — the third opinion needed a surface, and it is a knob rather than a builtin.**
  A 16-byte answer agreed by the evaluator and by the mapped image is not three ways unless
  something can read the evaluator's window. `interp.rs` gained ten lines: `run()` calls
  `dump_machine()`, which writes `self.machine` to the path named by `KARAT_MACHINE_DUMP` when that variable is set,
  and does nothing when it is not. It is not a language name, it adds no diagnostic code, and
  `karat check` is unaffected — a test surface, named as one in `12 § 8.91`, rather than a
  builtin the language would then have to specify and refuse elsewhere. `fixed`.
- **R138-08 — a new crate moves five counts and one refusal number, in the same commit.**
  `examples/no-os-heap` makes `check` 30 crates / 32 files, `agree` 29 checks, `subset` 11
  refusals, and `diff`/`shape`/`census` 91 files / 178,027 tokens / 1,235 items / 810 functions /
  16,985 statements. All five are updated in `00 § Canonical numbers`, the gate's own summary lines
  and this log together — a count that is right in one file and stale in another is the failure
  mode this pass exists to catch. `fixed`.
## Pass 139 — v1.15, an image begins where the caller says

Review of the release that moves `AddressOfEntryPoint` from a name the driver looked for to a name
the caller gives. The comments below are the ones that changed something.

- **R139-01 — `substr` is `(start, end)`, and the release was spent learning it.** The flag was
  written as `en = substr(arg(a), 8, len(arg(a)) - 8)` — start plus a count — and the helper takes
  two *positions*. `substr("--entry=alt", 8, 3)` therefore asked for an end before its start and
  answered the empty string, which is the value the code reads as "no flag": `--entry=alt` wrote the
  image `main` writes, and `--entry=nope` wrote an image instead of refusing. Two probes narrowed
  it — `entry_of("--entry=alt")` was `true` while `substr` was empty — and the fix is one argument:
  `substr(arg(a), 8, len(arg(a)))`. The episode is written into `12 § 8.92` rather than deleted,
  because "a helper whose contract is assumed fails by returning nothing" is the failure mode this
  tree keeps meeting, and "nothing" is the one answer that also means "the default". `fixed`.
- **R139-02 — the default is a fallback, not a branch.** `en` empty is the old predicate
  (`b - a == 4 && deq(src, a, "main")`), so an image built without the flag is byte for byte what
  v1.14 wrote: the fixpoint is still 1,047,552 bytes with `main` at `14FE`, and `selfhost` still
  hashes `D53FB452B7EE1D43`, because neither `karatc` nor `cgen.rs` moved. A version that made the
  flag change the default would have had to explain a diff in every image in the tree; it has none.
  `kept`.
- **R139-03 — a method is never an entry, and the predicate says which half is why.** `sd == 0`
  sits in front of the name comparison: a method's address is reachable only through a receiver,
  and the loader calls with no arguments and no receiver. Writing the test as `same(...)` alone
  would have let `--entry=put` resolve to `Canvas::put`-like names in crates that have one, and the
  refusal for parameters (`S[S_EBAD]`) would then have been reachable only by accident. The order
  is the rule, not an optimization. `kept`.
- **R139-04 — a function that is not the entry has to be a function.** `main` under
  `--entry=alt` must not terminate the process when some other function called it, and it must not
  treat `return` as the end of the image: it gets `leave; ret` from the epilogue path, and
  `S[S_INMAIN]` is cleared for its body. This is the one place where the flag touches emission
  rather than naming, and the gate proves it indirectly — the `alt` image writes `ALT!` and returns,
  which is only possible if the site the header names is the one that ends the process. `kept`.
- **R139-05 — the second image has no second opinion, and the gate says so.** The `main` image is
  checked against `karat run` through `KARAT_MACHINE_DUMP`; `alt` cannot be, because an evaluator
  has one entry point (`11 § 1`). Rather than invent a fourth engine, the gate asserts what is
  observable: two entries out of two optional headers, two different hashes, the same
  `SizeOfImage`, the same section count, and the four bytes each image writes. The alternative —
  running the `alt` image under the evaluator by patching its header — would have measured the
  patcher. `fixed`.
- **R139-06 — two refusals, and the gate asks for the absence of the file.** `--entry=nope` and
  `--entry=put` both exit 65 with a sentence that names the name, and both are checked *and* the
  image path is checked to be absent, because a writer that refuses after opening the file leaves a
  zero-length artefact that a "did it fail" test on the message alone would miss. This is the same
  shape `12 § 8.89` uses for `karatc`'s refusal, kept deliberately parallel. `kept`.
- **R139-07 — the Rust backend does not take the flag, and that is a row rather than a gap.** Its
  `--no-os` writer still lands at `main`, and `karat native examples/no-os-entry --no-os` builds
  2,048 B of image with `main` as the entry. Nothing in this release needs that moved; the
  asymmetry is named in `12 § 8.92` and in the gate's comment, so a reader who wonders why two
  engines disagree about a flag finds the sentence where the flag is described. `kept`.
- **R139-08 — a new crate moves five counts and one refusal number, in the same commit.**
  `examples/no-os-entry` makes `check` 31 crates / 33 files, `agree` 30 checks, `subset` 12
  refusals, and `diff`/`shape`/`census` 92 files / 178,405 tokens / 1,242 items / 815 functions /
  17,014 statements; `karatn`'s own numbers move with its source (stage 0 814,080 B, image
  1,047,552 B, the `c` route 824,793 B, `ladder` 531,009 and 543,576 in the middle), and every one
  of them is in `00 § Canonical numbers`, the gate summaries and this log. A count right in one
  file and stale in another is the failure this pass exists to catch. `fixed`.
## Pass 140 — v1.16, the image that can say what it computed

Review of the release that gives an image with no operating system a console. The comments below
are the ones that changed something.

- **R140-01 — the ninth argument of a nine-argument syscall is not where a stub would put it.**
  `NtWriteFile` takes `FileHandle, Event, ApcRoutine, ApcContext, IoStatusBlock, Buffer, Length,
  ByteOffset, Key`, and the compiler's stubs were all reached by `call`, so their stack parameters
  start at `[rsp+0x28]`. An inlined `syscall` does not push a return address, so `[rsp+0x20]` is the
  slot a callee's first stack parameter would occupy — the emitter left it empty for the return
  address it never had and started the arguments at `[rsp+0x28]`, which is one slot *above*
  `IoStatusBlock`. The first version put `IoStatusBlock` in `[rsp+0x20]`, one slot low: the kernel
  read the buffer pointer as the status block, the length as zero, and the process exited 0 having
  written nothing. There was no error, no message, no partial output — which is why the rule is
  written into `12 § 8.93` in terms of which slot is empty, not in terms of "offset by 8". `fixed`.
- **R140-02 — a cache that is skipped is a cache that is read uninitialised.** `emit_fn` still
  guarded the stdout cache with `if S[S_BARE] == 0 { getstdout(...) }`, and `write_obj` reads
  `[rbp-8]` unconditionally, so a bare image that printed a literal wrote to handle 0 and hung. The
  guard came out rather than gaining an `else`: in a bare image `getstdout` has work to do now
  (R140-03), and "the same prologue in both modes" is the reason the two-mode emitter stayed
  readable. `fixed`.
- **R140-03 — the handle was never the runtime's to give.** `GetStdHandle` is a lookup over the
  PEB: `gs:[0x60]`, `[+0x20]`, `+0x20`/`+0x28`/`+0x30`. Reading it directly is not a trick, it is
  the same data one call earlier, and it keeps the image at an import directory of `0/0`. `kept`.
- **R140-04 — `r10` must carry `rcx` across the syscall.** `syscall` overwrites `rcx` with the return
  address, so the first argument is gone by the time the kernel looks. Every argument register the
  syscall convention moves (`rcx` → `r10`) is mirrored before `0F 05`, and the exit path already
  did this; the write path now does too. `kept`.
- **R140-05 — what is still refused is refused by name, with the reason in the same sentence.**
  Printing a `number` exits 65 with no image written and the words "which writes one byte at a time
  through `WriteFile`" — the byte writer and the digit conversion are the parts with an import
  behind them. Emitting an image that would have hung would have been worse than a refusal, and a
  refusal that says which routine is missing is worth more than one that says "unsupported". `kept`.
- **R140-06 — the crate is `fn main()`, not `-> i64`, because the three engines have to be
  comparable.** `examples/no-os-print` returns nothing: the `c` backend requires `main` to return
  nothing or `Exit` (`12 § 8.23`), and the whole point of the crate is that one source is an
  evaluator program, a `karat build` binary and a bare image at once. Writing it `-> i64` would have
  made the third engine measurable and the second one a compile error. `kept`.
- **R140-07 — the third engine found a divergence in the second, on the first comparison.**
  `krt_binary_stdout()` set `stdout` to `_O_BINARY` and left `stderr` in text mode, so the same
  `eprintln!` was 29 bytes in a built binary and 28 in the evaluator and in the image. The function
  now sets both, `krt_runtime.h` was regenerated from it (91,146 → 91,653 B), and `selfhost` still
  hashes `D53FB452B7EE1D43` because `karatc` itself did not change. A comparison that only looked at
  stdout would have left this in place for another version. `fixed`.
- **R140-08 — a gate that counted syscalls had to stop counting them.** Gate 3 patched `0F 05 C9
  C3` by occurrence and expected one; a printing image has two (the write and the exit). Patching
  the write would have made a working image into a faulting one, so the patch now keys on the
  `B8 2C 00 00 00` that loads `NtTerminateProcess`, and the count assertion became an assertion
  about which one was patched. `fixed`.
- **R140-09 — the Rust backend's refusal leaked an internal sentence.** `karat native
  examples/no-os-print --no-os` answered `direct backend: internal: unfixed label rt_write`, which
  is a message about the emitter's bookkeeping shown to a person writing a program. `macro_call` now
  refuses `print` under `--no-os` with its own sentence citing `12 § 8.88`, the same shape every
  other by-name refusal in that backend uses. `fixed`.
- **R140-10 — every count that moved moved in the same commit.** `check` 32 crates / 34 files, `agree`
  31, `subset` 10/10 and 8/8 with 12 refusals, `karatn` 191/191 (stage 0 822,784 B, its image
  1,058,816 B, the `c` route 833,035 B, the C it writes for itself 535,153 B), `proofs` 20 crates /
  152 comparisons at `-Fuzz 60`, `diff`/`shape`/`census` 93 files / 179,551 tokens / 1,244 items /
  817 functions / 17,144 statements, and `12 § 8.93` plus `00`'s second table, `09 § 2`, `CHANGELOG`
  and the baseline below. The two checks in `karatn.ps1` that replaced v1.15's stale
  "a bare print is refused by name" are the reason that gate reads 191 and not 190. `fixed`.
## Pass 141 — v1.17, a header of our own

Read against `12 § 8.94`, `00 § Path` rung F, and the sixth section of gate 15.

- **R141-01 — a format is a list of questions, not a list of fields.** The 64 bytes answer four
  things a loader has to know: where the bytes go, where control starts, how long each part is, and
  how much address space is not in the file. Everything a PE carries that is not one of those —
  timestamp, subsystem, DLL names, hint/name table — exists for a reader this repository does not
  control. Writing them into a format meant for a loader that is itself a Karat program would have
  been copying a header, not defining one. `kept`.
- **R141-02 — "file offset equals offset from the base" is the whole format, and it costs one
  decision elsewhere.** For the identity to hold for `.rdata` too, `.text` must be padded to a page
  in a flat image (`64 + align(text, 4096)`), while a PE keeps 512 because its section table already
  says where the writer put the bytes; changing the PE's padding would have made the table and the
  file disagree, which is a loader's job to notice and nobody's to test here. Two numbers, two
  formats, both asserted by the gate. `kept`.
- **R141-03 — `tva` and `tfo` had to become separate names before a second format could exist.**
  `1024 + site`, `4096 + label`, `1024 + text_raw`, `4096 + S[S_MAIN]` and `target - 4096 - site - 4`
  were each one number doing two jobs, and none of them could be a flat offset while the other
  stayed a PE one. The five `5368709120` sites became `S[S_BASE]` with `0x140000000` as its default,
  so the flag's absence is the old constant rather than a branch — verified by rebuilding v1.16's
  two images byte for byte (9,728 B and 58,368 B) with the v1.17 compiler. `kept`.
- **R141-04 — a header with no import table cannot be the format for a crate that imports.**
  `--image=flat` without `--bare` exits 65 with the sentence that names the missing flag, and writes
  no file. The alternative — a flat image whose IAT is a table of zeros — is not a program that
  runs, it is one that faults inside a loader nobody wrote yet, and a refusal that names the flag is
  worth more than an image that names nothing. `kept`.
- **R141-05 — one writer with two headers, or the next fixup drifts.** The PE header block sits
  under `if flat == 0` and the 64-byte header under `if flat == 1`; every other line of `build()`
  is shared, including the fixup pass, the string table, the import tables and the code copy. A
  second writer would have been green today and wrong the first time an `imm64` site was added, and
  nothing in the gate would have said so. `kept`.
- **R141-06 — the identity mapping is asserted on two named bytes, because a copying loader would
  otherwise be right by tautology.** Gate 15 reads the byte at `base + 64` and the byte at
  `base + entry` back out of the mapped image and compares them with the file's bytes at the same
  offsets. A loader that copied the file somewhere else and called the entry would pass every other
  check in that function. `kept`.
- **R141-07 — a 64-bit base needs a test above four gigabytes or the field could be `u32`.** The
  third image is built at `0x100000000`; the header writes a `u64` and the fixup pass adds it to
  `i64` offsets, so the only way to know is to build one and map it. `kept`.
- **R141-08 — the difference between two bases is a claim with a number.** The default image and
  the `0x400000` one are 8,768 B each and differ in 15 bytes: 3 in the header's base field and 12
  in the code's absolute immediates, with no byte before the code differing outside that field.
  "Identical except where the base is written" is what a moving image means, and it is the check
  that would catch a fixup that forgot the base rather than the one that remembered it. `kept`.
- **R141-09 — the dialect the compiler is written in constrains how it is written.** `karatn`'s
  subset has no `if` as a value (`12 § 8.19`), so `tva`/`tfo`/`text_raw` are `let mut` bindings
  reassigned under `if flat == 1` rather than one expression. That is not a wart in this version;
  it is the same rule that makes the compiler able to compile itself, and it is worth writing down
  every time it decides the shape of a change. `kept`.
- **R141-10 — every count that moved moved in the same commit.** `check` 32 crates / 34 files / 0
  errors / 4 warnings, `run` 6/6, `agree` 31 checks / 0 failures, `diff` 93 files / 180,129 tokens,
  `shape` 93 / 1,249 items, `census` 93 files / 819 functions / 17,204 statements, `selfhost` the
  fixpoint at 159,399 B (`D53FB452B7EE1D43`) and 4/4, `native` 26/26 over 328,704 B, `proofs` 20
  crates / 152 comparisons at `-Fuzz 60`, `karatn` 191/191 (stage 0 826,880 B, its image 1,064,960
  B, the `c` route 834,235 B, the C it writes for itself 538,483 B), `ladder` 7/7, `subset` 10/10
  and 8/8 with 12 refusals, `gui` 21/21, `bench` inside its ceilings, and gate 15's new row
  `flat: 8,768 B at three addresses (0x140000000, 0x400000, 0x100000000), entry 0x605, 12 byte(s)
  of code carry the base`. `00`'s second table, `09 § 2`, `CHANGELOG` and `AGENTS.md`'s baseline
  moved with them. `fixed`.

## Pass 142 — v1.18, the six instructions a kernel starts with

Read against `12 § 8.95`, `00 § Path` rung F, and the seventh section of gate 15.

- **R142-01 — an instruction is not a function, and the table that admits functions cannot admit it.**
  `bare_carries` answers "may a bare image call this *label*", which is the right question for `len`
  or `push` and the wrong one for `hlt`, because `hlt` has no label to call: it is a byte in the
  instruction stream at the place the source wrote it. So the six are intercepted in `expr_prim`
  beside `__store8` (`§ 8.88`), before any lookup, and the only flag they read is `S[S_BARE]`. Had
  they gone through `bare_carries`, the writer would have had to invent a label for each and the
  reader would have had to find it, and the failure mode would be "the call went to an address where
  nothing was written". `kept`.
- **R142-02 — `out dx, al` has an order, and getting it wrong is silent.** The port must be in `dx`
  and the byte in `al`, both arguments may be calls, and calls clobber registers. `outb` therefore
  stages the port in the frame slot first, computes the byte second, and only then moves them into
  place — the order `__store8` already uses for its address, for the same reason (`§ 8.88`). Swapped,
  `out` writes the low half of the port number to the port that is the byte: no fault, no diagnostic,
  a device that behaves strangely at a distance. This is the one instruction of the six whose bytes
  cannot be read off the arguments, which is why it is the one with a paragraph of its own. `kept`.
- **R142-03 — "the name exists and the machine will not allow it" is a fourth kind of refusal.**
  `fail_name` says this unit declares no such function; `fail_os` says the image has an operating
  system, so it cannot write to an address. Neither is true here: the name is in the language and
  nothing is being written. What is missing is privilege, and a reader told "not a name" goes looking
  for a typo. So `karatn` gets `fail_machine` and one sentence that names the instruction and
  `12 § 8.95`, exit 65, no file written, while the three hosted engines keep their own sentences
  beside it. Four engines, four sentences, one name. `kept`.
- **R142-04 — `#[allow]` is specified and not implemented; `#[spin]` is both.** `08 § 5` defines
  `#[allow(W-0501)]` and `#[allow(E-0301, reason: "…")]`, and neither suppresses anything today:
  measured on a draft crate, an `allow` on the `fn` and an `allow` on the `while` both leave the two
  loop warnings in place, while `#[spin]` on the same function removes them. `hello-os` reads as
  clean only because it writes `loop {}`, which is not a `while` and raises nothing. The halt crate
  therefore carries `#[spin]` on both of its waits and is 0 errors and 0 warnings on its own merits,
  and `08 § 5` now ends with a paragraph that says which of the specified suppressions is real. A
  spec silent about its own status is how a suppression becomes a comment. Implementing `allow` is a
  separate version. `fixed`.
- **R142-05 — a wait check that passes at zero is not a check.** The first version asserted that the
  byte after `hlt` was `EB` or `E9`, which is false: `65d: F4` is followed by `65e: 48 b8 00 …`, the
  `movabs` of the unit answer, and the jump is at `668: e9 b8 ff ff ff`, which goes to `0x625`.
  Worse, the test that replaced it was `$back -le 0 -and $back -ge -1048576`, which is *true* when
  `$back` is zero — a jump to nowhere would have passed. What is asserted now is the property that
  matters: the first jump after the `hlt` targets an address at or below the `hlt` itself, so the
  machine cannot leave the wait. `fixed`.
- **R142-06 — objdump's columns cannot be split by a pattern; they have to be split by the tab.** The
  byte column is hexadecimal, so `e9 d9 ff ff ff` matched a lazy `[0-9a-f ]+?` and handed `d9` to the
  mnemonic group: the gate counted four `jmp` where the listing has twelve, and a count that comes out
  too small passes any comparison nobody thought to write. The parser now splits on the tab, takes
  only lines with three columns (a two-column line is objdump's wrapped tail), and reads the address
  from the first column with the colon removed. `fixed`.
- **R142-07 — an output file and `Select-Object -First` do not mix.** `& $kc file.krt out.c |
  Select-Object -First 3` truncates the pipeline, so the compiler is killed while writing its C, and
  the file the next step reads is the *previous* run's `%TEMP%\c1.c` — a stale green. The gate now
  deletes the target, runs the compiler once with `*>` into a log, and reads the file afterwards; the
  one `Select-Object -First` left in the script is on `Get-Command`, where there is no file to
  truncate. `fixed`.
- **R142-08 — every count that moved moved in the same commit.** `check` 34 crates / 36 files / 0
  errors / 4 warnings, `run` 6/6, `diff` 95 files / 181,205 tokens, `shape` 95 / 1,260 items,
  `census` 95 files / 828 functions / 17,315 statements, `selfhost` the fixpoint unchanged at 159,399
  B (`D53FB452B7EE1D43`) with 4/4, `native` 26/26 over 328,704 B, `proofs` 20 crates / 152
  comparisons at `-Fuzz 60`, `karatn` 191/191 (stage 0 833,536 B, its image 1,072,128 B, the `c`
  route 837,878 B), and gate 15's new row `machine: 8,256 B and 8,256 B — the clock read 'rdtsc'
  twice and wrote '15428' at ring 3; the halt image carries one each of 'hlt', 'cli', 'sti', 'out',
  'in'`. `00`'s second table, `12 § 8.95`, `CHANGELOG` and `AGENTS.md`'s baseline moved with them.
  `fixed`.
## Pass 143 — v1.19, and the table that was 341 rows

- **R143-01 — the feature is `free` and `arena_used`, and the delivery is a table bound.** `§ 8.96`
  is written as the allocator's chapter; the chapter that mattered came out of the gate: `karatn`
  refused its own source at prelude byte 88 because `S_CONST` held 341 rows and the file had 349
  constants, so the 342nd landed in the struct table and `impl Color { const WHITE: Color = Color {
  .. } }` resolved through a constant's packed name. `§ 8.97` records both, and the layout comment
  that claimed an `S_LIMIT` guard since v0.52 — there was none — is now a `room` guard at nine
  sites, `check 99` when it answers no. `fixed`.
- **R143-02 — the loop that had never run, twice.** `emit_kzeros` jumped past its own zeroing loop
  from v1.14 to v1.18, so `zeros` inherited whatever the bytes held; the kernel's zeroed pages hid
  it, and one reusable block exposed it. `emit_kbytes` had the same shape, and its bound read the
  request (`n + 16`) where the count (`n`) was in the slot beside it, which is why the first fixed
  compiler wrote images that exited 77 at `LBL_ALLOC_BAD` on their first allocation. Both are one
  instruction changed, both are measured by the eight-section `no-os` gate. `fixed`.
- **R143-03 — four facts that had to be established before the diagnosis was allowed to stand.**
  The prelude precedes the crate, so a failure at its first constant cannot depend on what follows;
  `git show HEAD:` of the same source parses with exit 0; four hundred blank lines appended to it
  parse; and the arithmetic `S_SD - S_CONST` over three words is 341, not 349. The gate that failed
  is 495 s long, which is why three wrong hypotheses (size sensitivity, a label-id collision, a
  `const` in the prelude being new) were recorded and dropped in that order rather than acted on.
  `kept` — the fourth pass over a 495-second gate should start by dividing the numbers the source
  writes down.
- **R143-04 — the counts, in one place.** `check` 35 crates / 37 files / 0 errors / 4 warnings,
  `run` 6/6, `native` 26/26 over 328,704 B, `selfhost` the C fixpoint at 95,478 B (`981B1AB0E4359A36`)
  with 4/4, `diff` 96 files / 183,554 tokens, `shape` 96 / 1,279 items, `census` 96 files / 834
  functions / 17,548 statements, `gui` 21/21, `subset` 10/10 + 8/8 with 15 refused (the new row is
  `no-os-free`), `bench` inside every ceiling, `agree` 19 checks / 0 failures, `ladder` 6/6,
  `karatn` 52/52 with stage 0 at 849,408 B (341 fn) and the fixpoint at 1,092,608 B, and `no-os`
  eight sections. `00`'s second table, `12 § 8.96`–`§ 8.97`, `CHANGELOG` and `AGENTS.md`'s baseline
  moved with them. `fixed`.
- **R143-05 — `subset.ps1` reported 14 refused while `00` said 15, and the row was the crate's.**
  The count in the document was written for a table that had not gained its row; the table has it
  now, and the pass that notices a count moving without its script is the reason the two are read
  side by side. `fixed`.
- **R143-06 — the gate that hung was hung on its own pipe.** `no-os` reached the free image's
  disassembly and never returned; eight `objdump.exe` children all read the same
  `…no-os-free-flat.bin.text.bin`, and the same command writing to a file exits in 0.5 s over 65,039
  bytes of text. `& $objdump ... 2>&1` is a pipe the caller drains only after the child exits, and
  5,769 bytes of `.text` is enough text to fill it. `Disasm` writes to a file now; the two hosted
  refusals go through `Run-Say`, which writes to a file too. `fixed`.
- **R143-07 — a count that could not count.** `Disasm-Lines` parsed mnemonics with `[a-z.]`, so
  `ud2` was `ud` plus the operand `2` and the free image "carried 0" over an image that carries three
  (0x8A, 0x127, 0x575). The class is `[a-z.0-9]`, and the lesson is the one `07` keeps repeating: an
  assertion that counts something is only as honest as its parser, and a false zero looks exactly
  like a missing feature. `fixed`. `12 § 8.98`.
- **R143-08 — the fifteen, after both.** `check` 0, `no-os` 0 (300 checks, 0 failures, ~18 s),
  `karatn` 0 (307 s), `agree` 0 (228 s), `proofs -Fuzz 60` 0 (322 s), `ladder` 0 (179 s), `selfhost`
  0 (20 s), `subset` 0 (50 s), `gui` 0 (22 s), `diff` 0 (7 s), `shape` 0 (34 s), `census` 0 (46 s),
  `bench` 0 (8 s), `run` 0 (1 s), `native` 0 (5 s). `shape` failed once at 3 s because `diff` still
  held `bootstrap/lexer/target/c/lexer.exe`; the two share that image and must not overlap. `fixed`.

## Pass 144 — two absences, written where a reader looks (2026-12-27, v1.19.1)

- **R144-01 — `docs/11` did not say what the hosted engines do with `free`/`arena_used`.** The
  runtime document described the no-OS machine window and then stopped, so a reader could believe the
  arena existed in `karat run` too. It does not: `karat run examples/no-os-free` exits 1 with
  `error: runtime: unknown function arena_used`, and `karat build` refuses the crate at check time
  with `E-0001` and exit 3. Both sentences are asserted by `bootstrap/no-os.ps1` § 8, and the
  paragraph now quotes them with the reason they are sentences rather than a second implementation:
  an arena the interpreter invented would answer a number no image agrees with. `fixed`.
- **R144-02 — `docs/08` had no record of the compiler's own `check N`.** The number in
  `cannot parse near byte N (check K)` is `S[S_ERR]`, and three values had already been misread:
  `21` (no primary, which an out-of-order `const` reads as), `60` (a struct item that could not be
  read to its brace, which is how the constant-table overflow presented itself), and `99` (a table is
  full — `fn room` guards the fixup, symbol, label, function, struct, field and method tables). The
  document says what each means and what its cure is, with the sentence that mattered: the failure
  the guard replaces was reported as `60`, not as `99`. `fixed`.
Pass 145 — the two names a regression test needs, and the two facts a gate found (2026-12-27, v1.20)

- **R145-01 — the obligation table had no row for "a release forgets the blocks freed before it".**
  `12 § 8.99` left the emptying of the list as an implementation detail beside `free`, which is where
  a reader would look for it and not where a kernel author would. It is now the contract the section
  states in one sentence, with the reason: a list entry may point below the mark, and one that kept
  it would hand out memory the release has already taken back. `fixed`.
- **R145-02 — the crate's `expected` was written from the bump pointer, not from the count.** The
  first version said byte 7 was `'N'` (count 464); the tool said `'V'` (count 448, because
  `arena_used` is the pointer minus the sixteen bytes of head and word). The crate, the gate and
  `12 § 8.99` now carry 448 and `'V'`, and `CHANGELOG.md` keeps the episode because it is the rule
  "write the expectation before you run the tool" being tested rather than quoted. `fixed`.
- **R145-03 — the gate could not be made to fail on the thing it was written to check, for reasons
  that are not the gate's.** Section 9 was stuck, not wrong: a host that has mapped and unmapped an
  image at a base cannot map a second one at that base (measured, three base orders), and a host that
  has called any image cannot shut down (`GC.Collect` and the exit both wait for a thread that never
  reaches a safepoint). `12 § 8.99` records both with the shape the gate uses instead — a base of its
  own (`0x150000000`), a child process (`-FlatProbe`), and `TerminateProcess(GetCurrentProcess(),
  status)` for the ending — and the whole gate is 21.5 s with exit 0. `fixed`.
- **R145-04 — `docs/00` was a version behind.** Its "example crates" row said 26 and knew nothing of
  `no-os-free`, and its `karatc` row said "10 of 27" while 28 crates sat in `examples/`. Both rows
  now carry 27 and 28, the two arena crates, and `12 § 8.96`/`§ 8.99` beside them; the freestanding
  row's gap sentence ("a bump allocator with no free or realloc above it") was already false when it
  was written and now names what exists instead. `fixed`.


## Pass 146 — a mark is a place, and the counts around it (2026-12-28, v1.21)

- **R146-01 — `12 § 8.99` described a mark as "the address the next object will start at" and then
  measured `arena_used()` everywhere, so a reader could carry away the impression that a mark is a
  count.** It is not: it is `base + bump`, which is 0x400090 in an image built for `0x400000` and
  0x160000090 in one built for `0x160000000`. `12 § 8.100` states both halves — a count that does not
  move when the image moves, a place that does — and names the only form a program can reason with:
  the difference of two marks. The crate's first `expected` was wrong for exactly this reason, which
  is why the episode is in the section and in `CHANGELOG.md`. `fixed`.
- **R146-02 — the canonical numbers had no row for the pair-in-a-loop crate.** `00 § Canonical
  numbers` said 28 example crates, 10 of 28 compiled by `karatc`, 18 refused and a `subset.ps1`
  count of 15 refusals; the tree is 29 crates, 10 of 29, 19 refused and 17 rows in the gate. All
  four numbers are measured in this change, not copied: `karat check examples`, the gate's own
  summary line, and the refusal table. `fixed`.
- **R146-03 — the one-base-per-host fact lived only in a code comment.** It was found twice now
  (`§ 8.99` and this section), and twice the cure was "start a child process". `12 § 8.100` says it
  once, with the consequence a gate author needs: compile every image before any image runs, because
  a child started after one has run in this host does not come back. `fixed`.
- **R146-04 — the section did not say what the crate is *not*.** A loop that calls `request(t, r)`
  looks like a scheduler and is not a context switch: no register is saved, no stack is swapped.
  `12 § 8.100` ends by saying so and names `§ 8.101` as where a second context would have to start,
  which is the honest horizon for the kernel line rather than a word a reader has to supply. `fixed`.
## Pass 147 — a number, and a claim that had to be withdrawn (2026-12-28, v1.22)

- **R147-01 — a delivery note said a bare image "prints and then keeps running", and the measurement
  did not support it.** Two things produced that reading: the bytes were read through a pipe, and the
  probe's entry point *returned* `i64`. `examples/no-os-num`'s entry returns nothing and its image
  **ends itself with status 0** — measured by `Start-Process` with file redirection, which is now the
  only shape `Run-Bytes` uses. `12 § 8.101` withdraws the old sentence in its own words, and what
  remains — an entry that returns a value returns to the loader — is the single item `00 § Open`
  carries, with the two options and their costs. A claim that a tool is broken is as falsifiable as a
  claim that it works, and it is the more expensive one to leave standing. `fixed`.
- **R147-02 — the reason a bare image could not print a number was wrong, and `12 § 8.93` was the
  document that made it plausible.** The printer does not need `LocalAlloc` to put digits on the
  console: `i2s` assembles them and `LBL_KPUT` writes the finished string in one call. What a bare
  number needed was a buffer in the frame and a write that is the syscall — both of which the string
  path already had. `§ 8.101` states that first, because a reader who believed the old reason would
  look in the wrong file. `fixed`.
- **R147-03 — `00 § Canonical numbers` was a version behind again, in three rows.** 29 → 30 example
  crates, "10 of 29" → "11 of 30" for `karatc`, and the `karatn` source line count (15,873 → 16,059).
  The refusal count stays 19, because the thirtieth crate is *compiled* by `karatc` rather than
  refused by it — which is the interesting half: `write_byte`, `println!` over an integer, a boolean
  and `i64::MIN` were all inside the subset already, and nobody had asked. `fixed`.
- **R147-04 — a gate row printed a sentence that was false about its own image.** The section-11
  comment said "two `syscall`s — one write, one exit" while `objdump` counted four (three writes, one
  exit, one per printed message); the row that reported the exit's opcode interpolated `$0x2c` into
  the *text* of a double-quoted string and printed `mov ,%eax`. Both are fixed, and the second is the
  more instructive: a `$` in a message is a variable until proven otherwise, and only printing the
  row found it. `fixed`.
- **R147-05 — one section described a cap as history while the delivery was crossing it a second
  time.** `tb` wrote into `zeros(1048576)`; `karatn`'s own `.text` is 1,054,347 B, so the write landed
  at `index 1048576` and only the ladder said so — `error[E-0700]`, and no image written. The buffer
  is sized from the input now, and the section that records it (`12 § 8.101`, "A cap that this
  delivery crossed") says which delivery hit which number, because "v0.54 hit 512 KB" read as
  *closed* when it was *open*. `fixed`.
- **R147-06 — a gate found a runtime that did not mean what `01 § 19` says, and the section that
  explains it had to be written after the fix.** `krt_bytes_new` returned the allocator's memory
  without zeroing it, so `bytes(n)` was "n bytes of whatever was there" in the C backend — invisible
  while the compiler's image buffer came from freshly committed pages, and visible as soon as the
  buffer was sized from a 579 KB source and the allocator answered from a freed one. Two builds of
  one crate differed at byte 2 of the PE header. `no-os.ps1` § 0a had been asserting the two
  spellings of one flag agree byte for byte and it failed; the row it became —
  "the same source built twice is the same image" — is the property the alias was standing in for.
  `12 § 8.102`, the runtime header regenerated, and the direct backend's `VirtualAlloc` zeroing
  written down as the operating system's promise rather than as luck. `fixed`.
- **R147-07 — the only `00 § Open` item was a property of the measurement, not of the compiler, and
  the gate had been recording it as a known defect.** The probe that declares `fn main() -> i64` was
  reported "never exits". It exits, with the returned value as the process status — 41 → 41, and 7 → 7
  and 0 → 0 measured separately. The false negative was `WaitForExit(ms)` answering false over a
  redirected stream for a process that had already exited; the gate's own runner believed it, so the
  row said `Known` on every run. `Run-Bytes` asks `HasExited` after the timeout, the two `Known`
  rows are `Check`s that assert the status, `12 § 8.101` states the rule, and `00`'s item is closed
  with what was believed, what was measured, and what it is now. A gate that records a defect it has
  not measured is a gate that has stopped measuring — and this one had, for a whole version, on the
  one item the repository said was open. `fixed`.

## Pass 148 — a second context, and two claims the machine had been contradicting (2026-12-28, v1.23)

- **R148-01 — the record said a bare image ends itself with a syscall, and the syscall never ran.**
  `§ 8.70`'s epilogue passes handle `0` and calls it "the calling process"; this box answers
  `STATUS_INVALID_HANDLE`, the syscall returns, and the `leave; ret` two bytes below it is what has
  always ended a bare image. So `§ 8.101`'s measured claim — the returned value *is* the status — was
  right and its explanation was wrong: the status arrived through `rax` at thread exit. Corrected in
  place in `§ 8.70` and `§ 8.90`, and stated with the handle that works (`-1`) where the new
  trampoline needs one, because a trampoline has no frame to `leave` and a `ret` into `0` is a `ud2`.
  `fixed`.
- **R148-02 — an instruction's comment described the opposite of the bytes it emitted.** `mov rax,
  r13` was assembled `tb(76); tb(139); …`: `0x8B` with `ModRM.reg = 5` *loads* `r13`, so the bytes
  said `mov r13, rax`, the trampoline `call`ed a garbage address, and the image died with
  `0xC0000005`. One number in `tb` (`137`, the `0x89` form) is the fix. A hand-written comment
  beside a hand-written encoding is a claim, and nothing in the tree was checking it; `objdump` does,
  and `no-os.ps1` § 12 now reads the two absolute code addresses out of `.text` instead of trusting
  the emitter. `fixed`.
- **R148-03 — a builtin's name shadowed a local's, and the language says a name is a name.**
  `operand_is_str` asked whether a *name* was one of the string-returning builtins before asking
  whether a local had that name, so a parameter spelled `arg` — every Karat program is entitled to
  that spelling — was printed as a pointer to `4` and the image died with an access violation. The
  guard is `sym_find(src, S, q, e) < 0` around the builtin test, and `examples/no-os-ctx` keeps the
  parameter named `arg` on purpose, as a nail this delivery can be held to. `fixed`.
- **R148-04 — `00 § Canonical numbers` and the `AGENTS.md` baseline were a version behind, in six
  rows.** Thirty example crates → thirty-one; "11 of 30" → "11 of 31" for `karatc`, and its refusals
  19 → 20 (`no-os-ctx` is refused by name, with its own first line quoted); `karatn`'s source
  16,059 → 16,462 lines, 341 → 350 functions, 166 → 167 goals; the direct fixpoint 859,648 → 879,616
  B and its image 1,105,408 → 1,131,008 B; the token, item and statement censuses read 100 files /
  189,128 tokens / 859 functions / 18,094 statements, which is what the three gates printed today.
  The instructions are unchanged — `no-os-ctx` is not in the subset, and `karatc` refuses it — so
  what moved is the count of what exists, which is the only thing this table is for. `fixed`.
- **R148-05 — a gate row asserted a necessity that the machine does not have.** `no-os.ps1` has
  patched `0F 05` into two `NOP`s since v1.0 of that gate, and the comment said a called image needs
  it "because a bare image *is* the process and ends itself". With handle `0` the syscall never
  succeeds, so the patch has never mattered; what matters is which two bytes are in question. It
  stays — a kernel that honoured `0` would need it — and `§ 8.90` now says what it is instead of why
  it is required. The corollary is the new rule in `§ 8.103`: an image that is *called* keeps handle
  `0`, an image that is its own process passes `-1`, and the difference is a protocol, not a fix. `fixed`.
- **R148-06 — a section that adds a feature to images had to prove that images without it did not
  grow.** A second context is emitted only when the source names `__ctx_new` or `__ctx_switch`
  (`names_ctx`, before `emit_runtime`), and the delivery's own proof of that is two images that did
  not change: `examples/no-os` 10,752 B and `examples/no-os-num` 8,704 B, the sizes v1.22 wrote, while
  the crate that asks is 9,216 B. Written down in `§ 8.103` because "on demand" is a claim about
  every other crate in the repository, and the only way to make it falsifiable is to name the two
  numbers a reader can re-measure. `fixed`.
- **R148-07 — "the first thing in this repository that changes stacks" was true only with a
  qualifier.** `thread_start`, `par_run` and the scheduler all change stacks; what they have in
  common is that the kernel does it. `§ 8.103` and the changelog say "with no operating system in the
  way", which is the claim that survives a hostile reader — and the one that matters, because a
  second context in a bare image is the first step of a kernel that schedules. `fixed`.
- **R148-08 — a new section said the trampoline was "eight words", which was a number nobody had
  counted.** `objdump` says fifteen instructions from `push %rbp` to `ud2`, at `0x14000183c` through
  `0x140001866`; the count is in the section now because it was measured, and the eight was the
  frame's word count borrowed for a sentence about code. The same disassembly is what shows the two
  absolute addresses `no-os.ps1` asserts — the trampoline at `0x14000183c` and `worker` at
  `0x140001868` — so the row and the sentence describe the same fifteen instructions. `fixed`.

## Pass 149 — a context that finishes, and two words a switch must read (2026-12-28, v1.24)

- **R149-01 — the hole this delivery fills was named by the last one, and naming it was the whole
  fix.** `§ 8.103` ended with "a context that returns ends the process, so a program that wants
  scheduling has to be its own scheduler and never return", and called a timer and an interrupt
  table "the next delivery's problem". v1.24 spent itself on the other half of the ending instead:
  `__ctx_exit` marks a context finished and hands control to its parent, so a context can end
  without ending the machine, and root → mid → leaf works. The correction is written in place
  (`§ 8.103`'s closing paragraph) and the feature in `§ 8.104`; the timer is still owed, and
  `§ 8.103` now says so rather than promising it. `fixed`.
- **R149-02 — a store of a small constant to memory is two instructions, and one instruction
  produced a state word of `0xffffffffc18b4801`.** `mov qword [rcx+24], 1` was emitted as `48 C7
  41 18 01`: `C7 /0` takes a **sign-extended imm32** and there is no imm8 form of `mov r/m64`, so
  the bytes that followed (`48 8b c1`, `mov rax, rcx`) were decoded as the immediate and the
  context's state word became a negative number with a `mov` opcode in it. The crate printed
  `mid sees leaf state -1047836671` — the encoding, printed — and `objdump` is what found it. The
  fix is `mov $0x1,%eax; mov %rax,0x18(%rcx)`, and `§ 8.104` writes the encoding rule down beside
  the routine, because this is the second delivery in a row where a hand-written encoding and a
  hand-written comment disagreed (R148-02 was the first). `fixed`.
- **R149-03 — the parent came out of `%r15`, which is a promise to the caller and not a fact about
  the callee.** `§ 8.103`'s trampoline leaves the handle in `%r14` and the parent in `%r15`,
  and a context body is entitled to use both: callee-saved says what a function preserves for
  whoever called it, not what it may keep for itself. So `__ctx_exit` reads element 1 out of the
  handle it was handed, at the cost of one load, and `§ 8.104` states the reason rather than
  leaving a reader to infer that registers are a protocol. `fixed`.
- **R149-04 — "the two ways a switch cannot resume" was a count nobody had exercised.**
  `__ctx_switch`'s guard refuses two different blocks — one whose state word says finished, one
  whose stack pointer was never saved — and the gate had a program for the first and none for the
  second, so the arm was a branch with a comment. A third program (`__ctx_switch(root, zeros(3))`)
  was built and run: **status 72, zero bytes on stdout, zero on stderr**. The gate's comment,
  its claim line in the header and its summary row all said "two" and now say three, and `§ 8.104`
  names each of the three in one sentence. `fixed`.
- **R149-05 — a guard that reads a third element breaks a crate whose handle had one.** The v1.23
  crate `examples/no-os-ctx` hands its root to a worker with `__ctx_switch(me, root)`, so the
  worker's switch reads `root[2]` — and the root was `zeros(1)`, which is an out-of-bounds read
  that happens to land on the next block's head, and the run ended with status 72 where the
  crate's own `expected` says 3. The root is `zeros(3)` now, with the reason written in the crate
  and in `§ 8.104` (a root a context hands control back to is switched *into* as well), and the
  34 bytes on stdout and the status 3 did not change — which is the point: the fix was in the
  program, not in what the program proves. `fixed`.
- **R149-06 — the "nothing is paid for by crates that do not ask" claim had to be re-measured,
  because two routines and a third scanned name were added.** `names_ctx` looks for `__ctx_exit`
  beside `__ctx_new` and `__ctx_switch`, and `emit_ctx_exit`/`emit_ctx_bad` are emitted only
  inside `if S[S_CTX] == 1`. `examples/no-os` is still **10,752 B** and `examples/no-os-num`
  still **8,704 B** — the sizes v1.22 wrote — while the crate that asks is 9,728 B and the one
  from v1.23 is 9,216 B. Two numbers a reader can re-measure, in `§ 8.104` and in the changelog. `fixed`.
- **R149-07 — a new label is a new number in two places, and the second one is the one that gets
  forgotten.** `LBL_CTX_EXIT` and `LBL_CTX_BAD` are 242 and 243, so `LBL_FIRST` moved 242 → 244,
  and `bare_carries` has to name both or a bare image's call to `__ctx_exit` is refused as a call
  to a routine it does not have. The two places are stated in `§ 8.104` by name (`bare_carries`
  and the `emit_runtime` block), so a reader adding a fourth name knows there are two lists and
  both are checked by section 13 of the freestanding gate, which builds the crate that calls all
  three. `fixed`.
- **R149-08 — `00 § Canonical numbers` was a version behind in nine rows, and four of them had
  been behind since v1.16.** Thirty-one example crates → **thirty-two**; the row that read
  "11 of 31" reads "11 of **32**" and the remaining 20 is **21**; the subset gate's tail read
  17 refused → **19**; `39 crates (41 files)` → **40 (42)**; the direct fixpoint 879,616 → **887,808**
  B and its image 1,131,008 → **1,141,248**; karatn's source 16,462 → **16,620** lines and 350 →
  **353** functions; the three censuses 100 files / 189,128 tokens / 859 functions / 18,094
  statements → **101 / 190,379 / 865 / 18,220** with **1,323** items on the shape side; and
  `karatn`'s C for itself 538,483 → **571,989** B, while the `karat build` binary that writes
  `karatn-c.exe` is **881,892** B and writes the same **1,141,248** bytes as the native one. The
  instructions did not move; the count of what exists did, and that is what the table is for. `fixed`.
- **R149-09 — four rows of the canonical table were measured at the version that wrote them
  and never re-measured, so three claims in it were false.** `00 § Canonical numbers` said
  `no-os-heap` is a **10,240**-byte image with **256 B** of its arena used and `no-os-print` a
  **7,168**-byte image, and that `no-os-entry`'s two images start at entries `14FE` and `1623`.
  Built again today: **10,752 B** with **320 B** used (`12 § 8.91`'s own gate row prints both
  numbers), **8,192 B**, and entries **`17F5`** and **`192F`**. The sizes moved when the crates
  did — `no-os-heap` grew a `free` list in v1.19 and `no-os-print` grew a number printer in v1.22
  — and nobody re-read the row. The four rows now carry what the gate prints, and `§ 8.91`,
  `§ 8.92` and the changelog keep the numbers of the version that measured them, because a dated
  record is a record and the canonical table is not. `fixed`.
- **R149-10 — the freestanding gate's row count was written down as 391 and the gate printed
  394.** The same delivery's `§ 8.104` said "391 ok" and "22 rows more than v1.23's 369"; two
  numbers that cannot both be right (394 − 369 = 25), and the gate prints 394. The sentence now
  reads **394** and **25**, and the three census rows in `00` — 101 files / 190,379 tokens /
  1,323 items / 865 functions / 18,220 statements — carry what `diff`, `shape` and `census`
  printed, which is what `R149-08` claimed for them before the file had been changed. The rule
  this pass keeps re-learning: a number that appears in two places is two chances to be wrong,
  and the one that is checked by a gate is the one to copy from. `fixed`.

## Pass 150 — a queue, a quantum, and the status a privileged instruction returns (2026-12-28, v1.25)

- **R150-01 — the ending `v1.24` built had no program that used it for the thing an ending is
  for.** `§ 8.104` gave a context a way to finish and hand control back, and every crate that
  called `__ctx_exit` called it once, at the end of a straight line: nothing scheduled anything.
  A mechanism with no user is a claim about a shape of code, not about a machine. `v1.25` is the
  user: `examples/no-os-slice` walks three contexts in a queue the root owns, reads each handle's
  state word to decide whether to hand it a turn, and counts the switches — the state word
  `8.104` writes, read by the program that scheduled the context rather than by a gate. `fixed`.
- **R150-02 — the quantum is a budget of work and not of time, and the reason is the gate's need
  for identical bytes.** A slice that ended on a clock would end at a different instruction on
  every machine, so a slice is eight units of a forty-turn loop and a task gives the machine back
  after eight of them; `rdtsc` is read at each task's entry and exit and printed as `clock 1`, a
  witness that the slice cost time and not the thing that ends it. `§ 8.105` states the limit
  plainly — a real-time scheduler would call this quantum unacceptable — instead of presenting an
  implementation constraint as a design choice. `fixed`.
- **R150-03 — the handle is three elements, and a scheduler's counters are not in it.**
  The crate's first draft kept `slices`, `work` and `cycles` in `me[3]`, `me[4]` and `me[6]`; the
  image started and was gone with **0xC000001D** and nothing on either stream, because `__ctx_new`
  builds `zeros(3)` and `me[3]` is an index off the end that the index check turns into `ud2`.
  Five probes narrowed it in the order a reader would (print, then one switch and one exit, then
  three handles in a loop, then a write and a read of `me[3]`, then a `while` on `me[3]`), and the
  rule is now written in the crate's header and in `§ 8.105`: the handle belongs to the routines
  and a program reads it, it does not live in it. `fixed`.
- **R150-04 — the ring boundary `§ 8.95` asserted since v1.18 is now measured, and the number is
  0xC0000096.** Three one-instruction programs — `cli()`, `hlt()`, `sti()` — each **7,168 B**,
  `PE32+`, no import table, each run as a process: **`STATUS_PRIVILEGED_INSTRUCTION`, nothing on
  either stream**. Section 9 of `bootstrap/no-os.ps1` proves the bytes are `FA`, `F4` and `FB`,
  so the fault is the machine's and not an encoding's, and `lidt` — the instruction that would
  install an interrupt table — is the same class. `§ 8.95` keeps its paragraph and gains the
  measurement where it used to reason; `§ 8.105` uses the number as the definition of the
  boundary a preemptive slice would have to cross. `fixed`.
- **R150-05 — a string replace into a 1,765-line gate script landed inside a helper.**
  The block for the new section was inserted at every match of a line the file contains twice:
  `Finish 0`, once in the summary and once inside `FlatProbe`. The second insertion was inside a
  function body and swallowed the newline that separated it from the next statement, which the
  PowerShell parser reports as an unexpected token 40 lines from the real damage. The fix was
  two reverts and one insertion anchored on the `super:` line plus `Finish 0`, and
  `Parser::ParseFile` over the file is what said the script parsed again. An anchor for an
  edit is a string that occurs once, and `Select-String -SimpleMatch` is what counts it before
  the edit rather than after. `fixed`.
- **R150-06 — an assertion on a diagnostic failed on punctuation.** The gate matched
  ``cannot infer the type of `rdtsc` `` and the compiler writes ``cannot infer the type of
  `rdtsc()` `` — the name with its parentheses, because the message quotes the call. The regex
  now includes `\(\)`, and the row that asserts `karat build`'s refusal passes. A diagnostic
  quoted in a test is a substring of a sentence someone can change; the quote is the whole
  clause, not the name. `fixed`.
- **R150-07 — a pipeline reports the last command's status, not the program's.**
  `karat build` on the new crate exits **3** and `karatn` without `--bare` exits **65**, and both
  read as **1** when their output goes through `Select-Object`/`2>&1` into a variable: the
  pipeline's `$LASTEXITCODE` is the tail's. The gate reads `Start-Process -PassThru`'s `ExitCode`
  instead, which is the process's own status; this is the third version in a row where a claim
  about a status had to be re-measured because the shell answered a different question. `fixed`.
- **R150-08 — one new file moves the censuses, the document count and the canonical table.**
  `diff` **102 files / 190,827 tokens / 0**; `shape` **1,330 items**, 1 skipped form, **0**;
  `census` **868 functions / 18,263 statements / 0**; `docs/` **13 files, 12,728 lines**; and
  `00 § Canonical numbers` carries 33 example crates, 11 of 33 compiled by `karatc`, 22 refused,
  20 in the subset gate's tail, **41 crates (43 files)** checked, and the slice crate's own row.
  The shape gate also failed once with `lexer.exe: Permission denied` when it ran in the same
  second as `diff` had finished, and passed alone — a file lock between two gates, not a defect
  in either, and the row is recorded here so the next person does not look for a bad byte. `fixed`.
- **R150-09 — two shapes `karatn`'s front end still does not parse, found by writing probes and
  never written down until now.** A function body that is empty fails `cannot parse near byte 10
  (check 60)`, and a body that ends in `return 0` with no tail expression fails `cannot parse near
  byte 65 (check 0)` — both were hit while narrowing R150-03 and both cost time that a sentence
  here would have saved. They are limits of the subset and not of the language, and neither is a
  defect this delivery is entitled to fix; they are recorded so the next delivery that writes a
  probe crate does not read its own prologue as a fault. `fixed` (documented).


## Pass 151 — v1.26, an interrupt table a process can build and cannot install

Nine comments, four of them about a measurement this delivery had to change its mind about, and one
about a mistake in the *editing* that cost more time than the code did.

- **R151-01 — a half-applied patch reads as a compiler defect.** `machine_name` gained two names and
  an emission block in two edits; the first edit (two `let`s and an extended guard) did not reach
  disk, and the second did. `karat build bootstrap/karatn` then failed with
  ``error[E-0001]: `c` backend: undefined name `is_lidt` `` — and the C backend was right, because
  the block used two names the file never declared. Hours went into bisecting `cgen.rs` (which has
  no name table, no capacity, nothing to bisect) before reading the *file* showed the missing
  `let`s. The rule: after every write, read the file back and assert the new line is there; and
  when a backend rejects a name you believe you declared, check the file before the backend. `fixed`.
- **R151-02 — `WriteAllText` with a relative path is a write to somewhere else.** `[IO.File]::WriteAllText('bootstrap\\karatn\\src\\main.krt', ...)` resolves against the *tool's* working directory, not the shell's, and the two differ after a `Push-Location`. Every write in this delivery that mattered went through an absolute path afterwards. A path that is right in the editor and wrong in the writer is the worst kind of path. `fixed`.
- **R151-03 — `sidt` at ring 3 does not end with 0xC0000096, and the sentence that implied it did was wrong.** The assembly was right and its status was not what `8.95`'s prose would have predicted: `lidt` gives **0xC0000096** (`STATUS_PRIVILEGED_INSTRUCTION`) and `sidt` gives **0xC0000005** (`STATUS_ACCESS_VIOLATION`), which means the instruction *executed* and its store faulted — this machine does not enforce UMIP, so a ring-3 process may read the table it may not replace. `12 § 8.95` gained a "Measured at v1.26" paragraph and `12 § 8.106` states both; nothing in the docs now says "would fault exactly as the three above do" without the second number beside it. `fixed`.
- **R151-04 — the encoding is one field, and the bytes say so.** `lidt` is `0F 01 18` and `sidt` is `0F 01 08`; the `/3` and `/1` fields are the difference, and `objdump` prints `lidt [rax]` and `sidt [rax]`. The gate asserts the byte string, not the mnemonic, because the mnemonic is `objdump`'s opinion and the byte is the compiler's. `fixed`.
- **R151-05 — a crate that needs an address has no way to name one, and that is a limit worth writing down.** The table would naturally be `zeros(512)`, and `lidt`/`sidt` need its *address* as an integer. `[i64]` is an address and a length at run time and the language has no cast from an array to a number, so the crate pins **4,096** — a page the loader reserves and never maps — and the fault becomes a fact about the instruction rather than about the crate. `12 § 8.106` says this in the open; a `__addr(x)` builtin is a real piece of work and not this delivery's. `fixed` (documented).
- **R151-06 — four engines, four refusals, and one of them prints first.** `karat check` passes (0 error), `karat build` exits 3 (``error[E-0001]: `c` backend: `sidt` is not a builtin the `c` backend implements``), `karat run` prints the crate's three lines and then ``error: runtime: unknown function `sidt` ``, `karatn` without `--bare` exits 65 and writes no image, `karatc` exits 65 with ``a call to `sidt`: this unit declares no function of that name (12 § 8.13)``. The evaluator printing before refusing is the program's order, not a defect; the crate has no row in `8.8` and `bootstrap/subset.ps1` lists it refused with that sentence beside the name. `fixed`.
- **R151-07 — one new file moves five numbers, and four of them are in this repository's prose.** `diff` **103 files / 191,042 tokens / 0**; `shape` **103 files / 1,332 items / 0**; `census` **103 files / 869 functions / 18,286 statements / 0**; `check` **42 crates / 44 files, 0 error, 4 warning**; `00 § Canonical numbers` now says 34 example crates, 11 of 34 compiled by `karatc`, 23 refused, **42 crates (44 files)**. `fixed`.
- **R151-08 — the two compilers grew and the fixpoint held.** `karat build` **881,892 → 882,404 B**; `karat native` **887,808 → 888,832 B** (353 fns, 854,958 B of x86-64, 772 strings); the self-compiled image **1,141,248 → 1,142,784 B**, identical from the pipe, from a filename argument and from the compiler's own `write_bytes`. The new instruction is inside the fixpoint's own rule: both compilers in the tree write the same 8,192 bytes for `examples/no-os-idt`. `fixed`.
- **R151-09 — a gate section is the only place a status can be asserted.** The two one-instruction programs are 7,168 B each with import directory `(0, 0)` and both streams empty; §16 of `no-os.ps1` asserts the image size, the absent import table, the status and the emptiness separately, because a status read through a pipeline is the pipeline's. The section adds 25 checks and the gate reports **451 ok / 0 fail**, up from 426. `fixed`.

## Pass 152 — v1.27, a gate written into the table out of the crate's own buffer

Seven comments: one sentence this delivery had to take back, one measurement that had to come
before the feature could be described, and one mistake in the *editing* that cost a gate run its
last four rows.

- **R152-01 — v1.26 wrote down a limit that was not one.** `examples/no-os-idt`'s header said the
  address had to be a literal "because an image has no way to name one of its own buffers", and
  `12 § 8.106` repeated it as a limit. It is false: `__bptr(b)` has answered a block's first
  payload byte since `8.68` and carries no bare-image gate, so `zeros(512)` was always an address a
  crate could hand to `lidt`. The header now says so in the same paragraph it takes back, `8.106`
  points forward, and `examples/no-os-gate` is the crate that proves it. A "capability does not
  exist" sentence is the kind that survives longest, because nothing tests it. `fixed`.
- **R152-02 — an address is a claim, and a byte probe is what makes it one.** Writing sixteen
  bytes through `__bptr` and reading them back proves the *writes*; it does not prove that the
  address names the array the source declared. So the crate spends its first line on identity:
  `probe = zeros(1)`, `pbase = __bptr(probe)`, `probe[0] = 0x00088E0000000010`, then eight
  `__load8` — and prints `probe bytes 16 0 0 0 0 142 8 0`, the little-endian bytes of the constant
  through an address the program computed. A base that named the loader's page or a stale frame
  cannot return those bytes. `fixed`.
- **R152-03 — the gate's sixteen bytes are a table in the doc, and a check in the gate.** Selector
  8 at 2–3, type `0x8E` at 5 (P=1, DPL 0, 64-bit interrupt gate), the offset split 0–1 / 6–7 /
  8–9, bytes 4 and 10–15 zero; the handler's address comes from `__caddr(handler)` and not from a
  constant. Every field is read back with `__load8` and compared, so `offset ok / selector ok /
  type ok / reserved ok` are four `true`s that would be `false` if a byte had not landed. The
  reserved span is checked apart from the offset's high half deliberately: `off_hi` is true on
  bytes 10 and 11 being anything, and a dirty reserved field is a table a processor refuses. `fixed`.
- **R152-04 — the refusal is one name earlier than the instruction, and that is the finding.**
  All four engines refuse this crate at an *address* builtin, not at `lidt`: `karat build` exits 3
  with ``cannot infer the type of `__bptr()` ``, `karat run` exits 1 with ``unknown function
  `__bptr` ``, `karatn` without `--bare` exits 65 with "`__store8`/`__load8` writes to an address,
  and this image has an operating system" — *which* of the two it names depends on the order the
  lowering meets them, so §17 of the gate matches the sentence's half and not the builtin's name —
  and `karatc` exits 65 on a type error at the `let` that would hold the address, then one error
  per name. A crate that passed `lidt` a literal (`8.106`) got a refusal naming `lidt`; the
  boundary moved one name earlier as soon as the crate had an address of its own. `fixed`.
- **R152-05 — one crate and one script move seven numbers, and they are all in prose.**
  `check` **43 crates / 45 files, 0 error, 4 warning**; `diff` **104 files / 191,696 tokens / 0**;
  `shape` **104 files / 1,337 items / 0**; `census` **104 files / 871 functions / 18,332
  statements / 0**; `subset` **11/11 + 8/8 + 22 refused** (was 21); `agree` **42 checks / 0
  failures, 11 within `karatc`'s subset, 27 refused**; `00 § Canonical numbers` says 35 example
  crates, 11 of 35 compiled by `karatc`, 24 refused, and 43 crates (45 files). `fixed`.
- **R152-06 — a gate section that runs the image has to know where the second compiler is.**
  §17 takes `-KaratnNative` (default `bootstrap/karatn/target/exe/karatn.exe`) and prints a
  `Known` row when it is absent instead of failing, so a fresh clone can run the gate before
  `karat native bootstrap/karatn` has ever been built. It also asserts what §16 could not: the
  image is 13,824 B, its import directory is `(0, 0)`, `kernel32` does not appear in the bytes,
  `lidt returned` is absent, `0f 01 18` occurs once and `0f 01 08` never, the sixteen bytes are
  sixteen one-byte stores, and both compilers write the same 13,824 bytes. The gate reports
  **470 ok / 0 fail**, up from 451. `fixed`.
- **R152-07 — `.Replace` with a short anchor edited the wrong copy, and the script died silently.**
  Adding a cleanup line, the anchor `Remove-Item $idtImage -ErrorAction SilentlyContinue` matched
  an *earlier* occurrence inside §16, where `$gtImage` was still `$null`; `Remove-Item $null, ...`
  is a parameter-binding error that `-ErrorAction SilentlyContinue` does not suppress, so the gate
  stopped at that line with exit 0, an empty stderr and a `rows.log` fourteen rows shorter than
  the run before it. The tell was a run that ended green-ish at 437 rows. Every `.Replace` in this
  delivery goes through a unique multi-line anchor, and the landing line is checked with `git diff` before a gate
  is trusted. `fixed`.


## Pass 153 — v1.28, `iretq` pops a frame a crate writes

- **R153-01 — the instruction is two bytes, and the `REX.W` in front of it is the whole point.**
  `CF` alone pops a sixteen-bit frame, `CF` with `0x66` a thirty-two-bit one; in 64-bit mode the
  sixty-four-bit return is `48 CF`, which is why the emitter writes `tb(S, C, 72)` and then
  `tb(S, C, 207)` rather than the one byte the three previous instructions needed. `machine_name`
  reads nine names now (`hlt`, `cli`, `sti`, `outb`, `inb`, `rdtsc`, `lidt`, `sidt`, `iretq`), the
  guard against the two-operand forms grew `&& !is_iretq`, and the operand-less path that already
  emits `sti` emits it one `if` later — so no new reading of the operand is needed to add the
  instruction. It is bare-only: with an operating system present `fail_machine` answers
  ``karatn: `iretq` is a machine instruction, and this image has an operating system (12 § 8.95)``
  and exits 65. `12 § 8.108`. `fixed`.
- **R153-02 — the frame is arithmetic a crate can do, and it prints the arithmetic before it
  switches.** `zeros(2048)` is 16 KB of block; `sa = __bptr(stk)` is its first payload byte;
  `h0 = sa + 8184` is the top word the handoff will use; the return slot is word
  `(h0 + 48 - sa) / 8` — **1029**, because `__ctx_switch` pushes six registers and then returns
  into the slot at `+48` — and the five-word frame starts at word `(h0 - 976 - sa) / 8` — **901**,
  because `hop`'s prologue reserves 1,024 bytes and the frame's last word is at `h0 - 8`. The five
  words are `__caddr(landed)`, `51`, `2`, `sa + 12288`, `43`: a live code address, the two
  selectors the processor will load, flags with bit 1 set, and a stack the crate chose. Every one
  is either an index into the block or a pointer the crate computed, and the eight lines printed
  before `switch now` are those two indexes and four read-backs:
  `h0 sixteen 0 / ret word 1029 / frame word 901 / rip ok true / cs 51 / ss 43 / flags 2 / rsp ok
  true`. The compiler contributes the instruction and nothing else. `fixed`.
- **R153-03 — one word off in the frame's address, and the same instruction faults on a zero
  selector.** `__bptr` returns the payload, and the payload sits eight bytes past a sixty-four-byte
  aligned header, so `sa ≡ 8 (mod 16)`. Taking `h0 = sa + 8192` therefore made `h0 ≡ 8 (mod 16)`,
  and the `and rsp, -16` inside `hop` moved `rsp` from `h0 + 48` to `h0 + 40`: the frame the crate
  wrote at 901 was popped from 900, `rip` became zeros and the selector became 0, and the machine
  answered `0xC0000005` on a frame that was, by every number the crate printed, correct. `gdb
  -batch` stopped the fault at `0x14000198f  iretq` with `rsp = 0x140005c50` — that is
  `h0 + 40 - 1024` — and `x/8gx $rsp-8` showed the frame one word low, which is the difference
  between a wrong address and a wrong *alignment*. `h0 = sa + 8184` makes `h0 ≡ 0 (mod 16)` and the
  instruction lands on the crate's words. A second off-by-one sat in the same crate: the return
  slot was written at 1030 first, and the machine jumped to address 0 instead — invisible until a
  status was read, since the image prints the same twelve lines either way. `fixed`.
- **R153-04 — the status is the last function's `hlt`, and the claim is the two lines that are
  absent.** **10,752 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the bytes, **112
  bytes** on stdout equal to `expected` byte for byte, nothing on stderr, status
  **0xC0000096** — which is `fin`'s `hlt`, the last thing that runs, and not a fault. `hop
  returned` and `switch returned` are never printed: a delivery that goes *into* the frame and
  never comes back is told apart from one that faults by the lines that do not appear. The
  transcript is twelve lines, `switch now / hop / landed / fin` being the four that matter.
  `objdump` finds exactly one `48 cf` and no other `iretd`/`iret` form, and both compilers in this
  tree write the same 10,752 bytes, byte for byte. `fixed`.
- **R153-05 — the instruction alone answers a different status, and that is the finding.** A
  one-instruction probe, `fn main() -> i64 { iretq(); 0 }`, `--bare`: **7,168 B**,
  **0xC0000005**, nothing on either stream, no import directory. It faults because there is no
  frame — the instruction reads a stack the image never wrote — and the pair of statuses is what a
  kernel author needs to keep apart: `0xC0000096` says the machine was asked for something only
  ring 0 may do, `0xC0000005` says the memory was not there. Hosted `karatn` refuses it and names
  `iretq`; `karatc` answers ``a call to `iretq`: this unit declares no function of that name (12 §
  8.13)``, `1 error(s) - no C written`, exit 65. `fixed`.
- **R153-06 — five engines, five different first sentences, and four of them are about something
  else.** `karat check` exits 0 (`1 crate(s), 1 file(s): 0 error(s), 0 warning(s)`); `karat build`
  exits 3 with ``error[E-0001]: `c` backend: `hlt` is not a builtin the `c` backend implements``;
  `karat native --no-os` exits 3 with ``direct backend: `print` needs an operating system``;
  `karat run` exits 1 with ``unknown function `__bptr` ``; `karatn` without `--bare` exits 65 naming
  `hlt`; `karatc` exits 65 on five names — `hlt`, then `iretq`, then ``line 78: cannot type this
  `let' (at `;')`` — while still writing **2,643 B** of half-built C to stdout. The crate that
  runs furthest into a kernel is refused by four of the six at a `print` or at `hlt`, and only the
  two compilers that read the source name the instruction. A boundary expressed as "the first
  thing that cannot be lowered" is always a boundary about a *different* name than the one the
  author added. `fixed`.
- **R153-07 — one crate and one script move nine numbers.** `check` **44 crates / 46 files, 0
  error, 4 warning**; `diff` **105 files / 192,077 tokens / 0**; `shape` **105 files / 1,344 items
  / 0** (one declaration form skipped); `census` **105 files / 875 functions / 18,370 statements /
  0**; `subset` **11/11 + 8/8 + 23 refused** (was 22); `agree` **43 checks / 0 failures, 11 within
  `karatc`'s subset, 28 refused** (was 42 and 27); `no-os` **497 ok / 0 fail** (was 470); `00 §
  Canonical numbers` says **36** example crates, **11 of 36** compiled by `karatc`, **25** refused,
  and 44 crates (46 files). Nine numbers, one crate of 125 lines. `fixed`.
- **R153-08 — the summary block prints its `gate:` line twice.** The new `iret:` row had to follow
  the last `gate:` line, and there are two of them — the `FlatProbe` early-exit block prints one
  too — so `.Replace` would have decorated the wrong copy and left the summary without its row.
  The line is located by taking the *last* index of the anchor and splicing there instead of
  replacing by text. This is R152-07's species exactly, in a script where the previous delivery
  already paid for it, which makes the short anchor a habit and not an accident: in
  `no-os.ps1`, `gate: {0:N0}` is not a unique string. `fixed`.
## Pass 154 — v1.29, `lgdt` loads a table a crate builds

- **R154-01 — the third register of one family is a nibble, and the code path was already there.**
  `0F 01` is one opcode byte and one ModRM byte whose `reg` field picks the register: `/1` is `sidt`
  (`08`), `/2` is `lgdt` (`10`), `/3` is `lidt` (`18`). The emitter writes `tb 15; tb 1` once and
  then one `tb` per name — `lidt`'s `else` became three independent `if`s, and the shared block is
  what makes a new member of the family a number rather than a path. `machine_name` reads ten names
  now (`hlt`, `cli`, `sti`, `outb`, `inb`, `rdtsc`, `lidt`, `sidt`, `iretq`, `lgdt`), the
  two-operand guard grew `&& !is_lgdt`, and `fail_machine` refuses it with an operating system
  present: ``karatn: `lgdt` is a machine instruction, and this image has an operating system (12 §
  8.95)``, exit 65, no image written. `12 § 8.109`. `fixed`.
- **R154-02 — the first draft's table was not the table its own comment described, and the
  selectors are what say so.** Draft one wrote five descriptors — null, ring-0 code, ring-0 data, a
  ring-3 code, a ring-3 data — and put the TSS descriptor at `sa + 40`, while its header said
  "`CS` = `0x33` is index 6 of somebody's table, `SS` = `0x2B` index 5". Both statements can be true
  at once only because the table was a demonstration: descriptor 4 selects `0x23`, not `0x2B`, and
  a comment that reads "index 5 as a selector is `0x2B`, so the descriptor at index 4 carries
  `0xF2`" is a sentence about a table the crate did not write. The layout was rewritten to the one
  the machine is actually using: ten descriptors, ring-3 code at 6 and ring-3 data at 5 (a selector
  is an index times eight, and `8.108` read `0x33`/`0x2B` out of a real frame), ring-0 pair at 1 and
  2, zero at 0, 3 and 4, and the sixteen-byte TSS descriptor at 8 and 9. The transcript changed by
  six lines and the claim changed with it: the descriptors a kernel keeps are now written at the
  indices the live `CS` and `SS` already name, which is a fact a reader can check by shifting, not a
  demonstration. `fixed`.
- **R154-03 — sixteen bytes because the base is sixty-four bits, and the halves are summed
  apart.** A 64-bit TSS descriptor is limit `15:0`, base `15:0`, base `23:16`, type, limit `19:16`
  with flags, base `31:24`, then a second word: base `63:32` and four reserved bytes. Eight of the
  sixteen are an address the crate computed, so all sixteen are `__store8` — `0x89` at byte 5 (137:
  present, type 9, available), `0x67` (103) split across bytes 0 and 1, and the base split into four
  byte-pairs. Reading it back is not a sum: `t0` takes bytes 2, 3, 4 and 7 (the low 32 bits) and
  `t1` takes bytes 8–11 (the high 32), and `tback = t0 + t1 * 4294967296` — a high word that landed
  in the low half would then be added as a *low* word and the comparison would print `false`. The
  same discipline for the GDTR operand's eight-byte base (`g0`, `g1`, `gback`). Two `true`s in the
  transcript are therefore two addresses verified byte by byte. `fixed`.
- **R154-04 — two limits in the crate were wrong before the first run, and both were arithmetic
  about `len`.** Draft one printed `limit 47` — `(bytes - 16) - 1` over a fifty-six-byte table whose
  sixteen-byte tail was subtracted twice, once by the descriptor count and once by the limit — where
  the table is *eighty* bytes now and the limit is `79 = bytes - 1`; and the GDTR operand carried
  the same `47` in its two limit bytes. The rule is one line: a limit is the table's length minus
  one, and the length comes from `len(g) * 8`, not from a literal a reader has to trust. Changing it
  changed three lines of the crate and one line of `expected`, which is the size of an error that a
  length-derived limit makes impossible to repeat. `fixed`.
- **R154-05 — the crate and the probe answer the same status, and `8.108`'s probe did not.**
  `examples/no-os-gdt` ends at **0xC0000096** after `lgdt now` — `#GP`, the privilege — and its
  one-instruction probe, `fn main() -> i64 { lgdt(0); 0 }` at **7,168 B**, ends at the *same*
  `0xC0000096` with nothing on either stream. Address zero is not mapped, and the status is not
  `0xC0000005`: the operand is never read. `8.108`'s `iretq` probe answered `0xC0000005` because
  that instruction *is* permitted at ring 3 and faulted on the frame it found. The pair is the
  delivery's cleanest fact — `iretq`'s faults are about memory, `lgdt`'s are about permission, and
  an author who sees the wrong one of the two has the wrong model of which side of the wall the
  instruction is on. `fixed`.
- **R154-06 — four engines refuse at a name four words before `lgdt`, and one counts to 86.**
  `karat check` exits 0 (`1 crate(s), 1 file(s): 0 error(s), 0 warning(s)`); `karat build` exits 3
  with ``error[E-0001]: `c` backend: cannot infer the type of `__bptr()` ``; `karat native --no-os`
  exits 3 with ``direct backend: `zeros` needs an operating system, and `--no-os` builds an image
  with none (12 § 8.88)`` — a *different* first refusal than `8.108`'s crate, which stopped at
  `print`, because this crate asks `zeros` for a block before it prints anything; `karat run` exits
  1 with ``unknown function `__bptr` ``; hosted `karatn` exits 65 naming `lgdt`; and `karatc` exits
  65 with **86 errors**, the first being ``line 54: cannot type this `let' (at `;')`` and the last a
  call to `lgdt` at line 86, having written **8,080 B** of half-built C to stdout. The order is the
  interesting part: the instruction an author added is the *last* name refused, because every
  refusal before it is about the crate around it. `fixed`.
- **R154-07 — the new section's first run died in fifty seconds and left no evidence.** The insertion
  built its cleanup line by string concatenation inside a double-quoted PowerShell literal, so the
  four `$gd…` variables expanded to nothing and the script contained `Remove-Item , , ,` — three
  parse errors, no temp directory, no rows, a process gone before the first poll. Nothing in the
  transcript said "parse": the gate's own `Row` had not run yet, which is why a script that writes
  its failures to a log needs a second opinion — `[Parser]::ParseFile` — before it is believed. It
  was found that way, fixed in one line, and the next run produced **525 rows, 0 failures**. This is
  R152-07's and R153-08's species again (a quoted string eating a variable, an anchor matching
  twice) and the reason the log's first entry in every delivery is "parse it before you run it".
  `fixed`.
- **R154-08 — one crate and one script move twelve numbers.** `check` **45 crates / 47 files, 0
  error, 4 warning**; `diff` **106 files / 193,120 tokens / 0**; `shape` **106 files / 1,351 items /
  0** (one declaration form skipped); `census` **106 files / 876 functions / 18,433 statements / 0**;
  `native` **26/26 over 328,704 B**; `proofs -Fuzz 30` **21 crates / 123 comparisons / 0**; `gui`
  **21/21**; `subset` **11/11 + 8/8 + 24 refused** (was 23); `agree` **44 checks / 0 failures, 11
  within `karatc`'s subset, 29 refused** (was 43 and 28); `no-os` **525 ok / 0 fail** (was 497);
  `karatn` and `ladder` re-measured because the compiler's own source moved; `00 § Canonical
  numbers` says **37** example crates, **11 of 37** compiled by `karatc`, **26** refused, and 45
  crates (47 files). Twelve numbers, one crate of 132 lines and ten lines in a compiler.
  `fixed`.
## Pass 155 — v1.30, a vector that shrinks, and one statement with two orders (2026-12-29)

- **R155-01 — the question `R114-02` left open is now answered, and the answer cost no new code.**
  "What does `pop` answer on an empty vector?" had three defensible answers (`0`, a zero of the
  element type, a trap) and the repository's rule is to state the decision before taking it. The
  decision is the trap, because `pop` on a vector of length `n` *is* `a[i]` with `i = n - 1`, so an
  empty one is `i = -1` — the obligation `12 § 8.7` already defines, with the sentence and the status
  already written down. A total `pop` would have put a total read beside `byte_at`, the one read this
  language deliberately makes total (`01 § 19`), and made "which reads are questions" a property of a
  method's name. `12 § 8.110`. `fixed`.
- **R155-02 — the crate that closed `pop` found a defect of a worse kind, in its own first line.**
  `println!("{} {}", v.len(), v.pop())` printed `len 4` from the evaluator and `len 3` from the
  image: the emitter hoists anything with side effects onto `pre`, and `pre` is flushed above the
  *whole statement*, so the mutation ran before the argument that read what it was changing. No
  crash, no assertion, no status difference — two answers to one program, and the compiled side was
  the wrong one. Three fixes, one per shape: format slots splice their statements at their own
  position and read their value there; call and method arguments record the `pre` index before each
  one and, walking backwards, capture any argument that a later one emitted statements under; binary
  operators insert the left capture at the mark taken before the right operand. `12 § 8.111`. `fixed`.
- **R155-03 — `krt_runtime.h` drifted by 19 lines, and the gate said so before it said anything
  else.** `bootstrap/selfhost.ps1`'s first check compares the checked-in header against
  `karat build --emit-runtime`, and the first run of this delivery failed exactly there — *not* at
  the fixpoint, which was still byte-identical at 159,399 B. Regenerating the header (92,011 →
  92,892 B) turned the gate green with no other change. This is the gate working as designed: a
  runtime function added to `cgen.rs` is a claim about a file in the repository, not only about code.
  `fixed`.
- **R155-04 — `00 § Canonical numbers` was carrying four numbers one version stale, and nothing had
  noticed.** Rows 64 and 65 still said 888,832 B / 1,142,784 B / 882,404 B / 572,675 B, all measured
  before v1.29 added `lgdt` to `karatn`'s source; the current measurements are 889,856 / 1,143,296 /
  882,916 / 573,042. The lesson is about the cadence, not the arithmetic: a version that changes a
  compiler's *source* invalidates the sizes derived from it even when that version's own text is
  about something else, so those rows have to be re-read at every delivery, not only at the one that
  moved them. `fixed`.
- **R155-05 — a claim was withdrawn after one probe, not after an argument.** The first draft of
  `12 § 8.111` was going to name `&&`/`||` as a remaining gap: the right operand's statements are
  hoisted, so it would run unconditionally. The probe — a right operand that prints, guarded by a
  false left one — printed `called` from `karat run` *and* from the image, in that order, in both
  engines. Both engines are eager, so there is no short-circuit to preserve and the plain
  `(l && r)` the emitter writes is the semantics this language has. The paragraph now says that,
  with the measurement beside it. A gap that does not exist is a worse document than a gap that
  does. `fixed`.
- **R155-06 — the trap's transcript differs by ten bytes before the sentence, and the difference is
  named rather than smoothed.** On `--empty` both engines print `len 0` and both end at
  `error[E-0700]: index -1 is out of bounds for length 0` with status 70 — and the image has already
  written `top ` when it gets there, because it writes the literal before the slot, while the
  evaluator writes a formatted line whole. `12 § 8.110` says so, and the gate asserts the sentence
  and the status rather than the partial line, which is the same fact `12 § 8.93` records about
  `println!` in a bare image. `fixed`.
- **R155-07 — one crate and one script move twelve numbers, again.** `check` **46 crates / 48 files,
  0 error, 4 warning**; `diff` **107 files / 193,451 tokens / 0**; `shape` **107 files / 1,354 items /
  0** (one declaration form skipped); `census` **107 files / 878 functions / 18,463 statements / 0**;
  `native` **26/26 over 328,704 B**; `proofs -Fuzz 30` **22 crates / 133 comparisons / 0** (was 21 and
  123); `gui` **21/21**; `subset` **11/11 + 9/9 + 25 refused** (was 8/8 and 24 — `vec` is the ninth
  *built* row, so the feature is compared byte for byte against the evaluator, and the twenty-fifth
  refused); `agree` **45 checks / 0 failures, 11 within `karatc`'s subset, 30 refused** (was 44 and
  29); `selfhost` fixpoint **159,399 B / FNV `D53FB452B7EE1D43`**, 4/4; `ladder` **7/7**; `karatn`
  **191/191**; `no-os` **525 ok / 0 fail**; `docs` is **13,643 lines**. `00 § Canonical numbers` says
  **38** example crates, **11 of 38** compiled by `karatc`, **27** refused, 46 crates (48 files).
  `fixed`.
## Pass 156 — v1.31, a vector edited in the middle, and the table that grew with it (2026-12-29)

- **R156-01 — `insert`/`remove` are not a gap in the `c` backend; they were missing from the
  language.** Rung A's last row said "the sequence cannot be edited in place", and the reading that
  made it a *backend* item was wrong: `Value::Arr` in the evaluator answered eight names and neither
  of these two was among them, so there was nothing to lower. One version extends both engines,
  and the semantics are stated before they are tested: `0 <= i <= n` for `insert` (so `i == n` is
  an append and needs no second rule), `0 <= i < n` for `remove`, and the out-of-range answer is the
  `E-0700` sentence and status 70 already in use — a new code for "this index is out of bounds"
  would have made the same obligation answer in two voices. `12 § 8.112`. `fixed`.
- **R156-02 — `remove` cannot return a pointer, and the reason is not width.** `pop` answers a
  pointer into the buffer because nothing moves afterwards; `remove` shifts the tail down over the
  slot it is about to answer with, so a returned pointer is a pointer to the neighbour by the time
  the caller reads it. The copy therefore has to happen *before* the shift, into a slot the caller
  owns: `krt_arr_remove(arr, i, out, esz)` writes `i*esz` bytes out, then `memmove`s, then
  decrements. That is also what makes it work for any element width rather than only for words —
  `vec-middle-struct` pops a struct out of the middle and gets all of its fields back. `fixed`.
- **R156-03 — the growth rule now has one home, and `push` was made to share it rather than keep
  its own copy.** `krt_arr_grow` (`cap = c > 0 ? c*2 : 4`) was lifted out of `krt_arr_push`; `push`
  calls it, `insert` calls it. Nothing about `push` was supposed to move, and the way that was
  checked was not "the diff is small": `tests/bench.ps1`'s four kernels are inside the same ceilings
  (`calls` 17 ms / `karat native` 23 ms, `matmul` 16/22 ms), and the sixteen-line table this crate
  prints is byte-identical from both engines. A refactor that claims to be a refactor owes a
  measurement that would have failed if it were not. `fixed`.
- **R156-04 — the crate's own numbers moved, so the section that describes it had to be re-measured,
  not edited.** `12 § 8.110` quoted `vec` at 11 output lines, 267,785 B of exe, 77,525 B of C, `index:
  0 proved, 1 kept, 1 assumed`, and `karatc` refusing it in 12 errors at line 34 with 3,496 B of
  half-written C. The crate is now 111 lines including its 29-line header and prints 16 lines;
  everything derived from it was re-measured rather than adjusted: 270,989 B, 82,095 B, `0 proved,
  5 kept, 5 assumed`, and **20 errors at line 39 with 5,154 B** of C. This is R155-04's lesson
  arriving from the other direction: there the compiler's source moved under a table, here the
  *example's* source did, and in both cases the number in the document is a measurement of a file
  rather than a property of a feature. `fixed`.
- **R156-05 — the argument-order defect reaches inside a call, so the fix had to as well.** `insert`
  has two arguments and the first one can read the length the second one changes: the probe
  `v.insert(v.len() - 1, v.pop())` printed `len 3 v0 1 v1 2 v2 3` from a correct engine and, from a
  value-first one, the same length with `1 3 2` — two answers, no crash. Both engines now print the
  first, because `insert` routes its arguments through the same `args_ordered` walk the ordinary
  calls use (`12 § 8.111`), and `vec-middle-order` is the gate case that would notice if it stopped.
  The general statement is worth keeping: an order rule is a property of the expression grammar, so
  every construct added later inherits an obligation to be walked the same way. `fixed`.
- **R156-06 — the vector's method table is now eight names, so `11 § 4` splits into three
  paragraphs.** One sentence that said "`pop` and `clear` shrink it" could not also say "`insert`
  and `remove` edit the middle" without a reader counting to four and finding two verbs. The table
  lists `len push pop clear get join insert remove`, and each change has its own paragraph naming
  what it does to the length and what it answers. `fixed`.
- **R156-07 — one crate and one script move seven numbers, and every one was re-measured.** `check`
  **46 crates / 48 files, 0 error, 4 warning**; `diff` **107 files / 193,653 tokens / 0**
  (193,451 → +202); `shape` **107 files / 1,355 items / 0** (1,354 → +1, the crate still one
  `fn`-per-item); `census` **107 files / 879 functions / 18,480 statements / 0** (878 / 18,463 →
  +1 / +17 for the one new function and its seventeen statements); `proofs -Fuzz 30` **22 crates /
  141 comparisons / 0** (139 → +2); `native` **26/26 over 328,704 B**; `selfhost` fixpoint
  **159,399 B / FNV `D53FB452B7EE1D43`** and `krt_runtime.h` **94,980 B / 2,458 lines** (92,892 →
  +2,088, which the gate checks first); `karatn` **191/191** with 889,856 / 882,916 / 573,042 /
  1,143,296 B unchanged; `ladder` **7/7**; `subset` **11/11 + 9/9 + 25 refused**, with `vec` now
  `same stdout, 17 lines` and still refused at line 39; `gui` **21/21**; `no-os` **525 ok / 0 fail**;
  `docs` is **13,768 lines** over 13 files. `00 § Canonical numbers` says **38** example crates,
  **11 of 38** compiled by `karatc`, **27** refused, 46 crates (48 files). `fixed`.- **R156-08 — four comments in the emitted runtime cited the wrong section, and the header had been
  shipping them.** `krt_arr_push`'s comment on the doubling, the paragraph that says where the
  element type of an empty vector is learned, and `krt_str_split`'s note on the two cases all named
  `12 § 8.17` — which is *String methods and the one place `+` is not addition*. The arrays are
  `§ 8.21` and `split` is `§ 8.22`. A reader following a comment in `bootstrap/karatc/krt_runtime.h`
  lands in a section about string concatenation, and nothing in the gates would have noticed, because
  a section number is not a token the census counts. Found while writing this section, fixed in the
  same version, header regenerated: 94,980 B in 2,458 lines before and after, with the digits
  corrected. `fixed`.

## Pass 157 — v1.32, a `Color` is a value, and a builder that declares last (2026-12-29)

- **R157-01 — the row said "no rendering", and the defect was "no declaration".** `12 § 8.8` listed
  `{}` on a runtime value (`Color`, `Rect`) as refused, with the fix named in the same line: a
  `krt_show_N_Color` per runtime type. A probe found the evaluator already prints both, as ordinary
  struct values with field names, so the refusal was not the missing printer — it was that
  `krt_color` and `krt_rect` were typedef'd inside the window runtime, which only a `use ui` crate
  compiles. `Color::WHITE.r` in a console crate emitted C naming a type nothing defined, `cc` said
  `'krt_color' undeclared`, and `karat build` reported **a bug in the backend** with exit 1. The fix
  was to move two typedefs into the base runtime, and only then to add the printers. Four lines
  reproduce it, which is why the section `12 § 8.113` exists. `fixed`.
- **R157-02 — three paths reach a runtime value, and all three were measured separately.** A slot
  (`krt_put_s(krt_show_nv_Color(c), width, align)`), a field inside a crate's own struct
  (`show_add` → `krt_buf_str(&b, krt_show_nv_Color(v))`), and a builder (`format!` through
  `krt_buf_pad`). The width and alignment question was open in my head and is closed by
  measurement: `{:>30}`, `{:<30}` and `{:^30}` on a `Color` pad identically in both engines, and a
  struct slot with a width pads too — the earlier reading that "a struct ignores a field width" was
  10 characters of content against a width of 10, which is the shape of a wrong conclusion that
  looks like a measurement. `fixed`.
- **R157-03 — the row that survives names a handle, not a runtime type.** `App` and `Canvas` are
  the other two `ui` types: `native_ty` maps them to `krt_app*` and `krt_canvas*`, the value *is* an
  address, and `karat run` prints `<app title>` and `<canvas>`. A rendering of an address is not a
  rendering of a value, and a crate that holds one is a `ui` crate that `karat build` refuses before
  the slot is reached — so the sentence now says handle, and `macro_call_slots` refuses exactly
  `App` and `Canvas` rather than every native type. `fixed`.
- **R157-04 — `format!` has been emitting its declaration below its text since v1.30, and nothing
  in the repository wrote that shape.** `§ 8.111` made a slot's statements run at the slot's
  position by draining `pre`; `format!` pushed `krt_buf buf; krt_buf_init(&buf);` into `pre` and
  built its lines before the first drain, so the declaration landed under the literal:
  `krt_buf_str(&buf_3, "in a format! ");` then `krt_buf buf_3;` — `'buf_3' undeclared`. It took a
  colour (`format!("in a format! {}", c)`) to write it. The demos build tables with `println!` and
  the two `format!` uses under `examples/` start with a slot, so "no crate does that" was true and
  irrelevant. The rule written down is that a builder declares after it knows where the statements
  go (`12 § 8.114`), and `format-text-before-slot` is the gate case. `fixed`.
- **R157-05 — my own first cut of `krt_show_nv_Rect` passed `11` for a ten-byte literal.** The
  printer wrote `Rect { x:           ]` — one byte past `"Rect { x: "`, the tail of the next
  string — because `krt_buf_add(&b, s, len)` takes a length a person counts. `krt_buf_lit(&b, s)`
  now `strlen`s the literal, so the count is the compiler's. Two consequences are recorded: the
  section was already arguing for measured lengths while carrying an unmeasured one, and no gate
  could have caught it until a human read the digits — which is the argument for taking the number
  out of the call at all. `fixed`.
- **R157-06 — one version, six numbers, and five of them did not move.** `check` **46 crates / 48
  files, 0 error, 4 warning**; `diff` **107 / 193,653 / 0**; `shape` **107 / 1,355 / 0**; `census`
  **107 / 879 functions / 18,480 statements / 0**; `tests/run.ps1` **6/6** — all unchanged,
  because this version added no Karat source, only runtime text and emitter paths. `proofs -Fuzz 30`
  moves **141 → 149 comparisons / 0 failures** for the four new cases (`color-print`, `rect-print`,
  `color-in-struct`, `format-text-before-slot`, each compared against `-ftrapv` and the evaluator),
  and `krt_runtime.h` moves **94,980 → 97,093 B / 2,458 → 2,502 lines**, which `selfhost.ps1` reads
  first. `native` **26/26 over 328,704 B**, `selfhost` fixpoint **159,399 B / FNV
  `D53FB452B7EE1D43`**, `ladder` **7/7**, `karatn` **191/191**, `subset` **11/11 + 9/9 + 25
  refused**, `gui` **21/21**, `agree` **45 checks / 0 failures**, `bench` inside its ceilings,
  `no-os` **525 ok / 0 fail** — every one unchanged, which is what "the runtime gained two printers
  and nothing else" should look like. `fixed`.
- **R157-07 — four documents and one table row, each saying the same thing in its own place.**
  `01 § 14` gains the coverage row for `{}` on a `Color` or a `Rect`; `11 § 4` gains the paragraph
  that says the two are values and the two handles are addresses; `12 § 8.8` narrows the refusal to
  handles; `12 § 8.64`'s last row moves to `yes, since v1.32 (§ 8.113)`; and `§ 8.113` / `§ 8.114`
  are the two sections. A row that moves from refused to refused-with-a-different-reason is still a
  row that has to change, or the next reader looks for a printer that exists. `fixed`.
- **R157-08 — both defects of this version are the same species: a shape no program in the tree
  writes.** No crate printed a colour; no crate put text before a `format!` slot; and no gate reads
  a literal's length. `§ 8.114` states the rule this pass adds to the loop: every new emitter path
  owes a case whose output differs if the path is wrong, and every call that takes a length beside
  a literal owes a helper that computes it. The 11-for-10 showed what happens when the two rules
  are stated in prose and not applied to the code being written in the same commit. `fixed`.
## Pass 158 — v1.33, three questions a text program asks, and a table that answered first (2026-12-29)

- **R158-01 — the table was right, the method did not exist, and `check` agreed with the table.**
  `cgen::expr_ty` had mapped `ends_with` to `Ty::Bool` since the `str` methods were written, and the
  lowering had no arm for it, so `karat build` printed `` `ends_with` is not a method the `c`
  backend implements ``; the evaluator had no arm at all (`error: runtime: strings have no
  method`); and `scan.rs` types calls without resolving method names, so `karat check` reported
  `0 error(s)` for a program neither engine would run. This is `§ 8.113`'s species one level over:
  a table is an answer, so a name in it is a claim that the feature exists. `fixed` — `ends_with`,
  `find` and `replace` land in the evaluator and the `c` backend in one version (`§ 8.115`).
- **R158-02 — `find` answers a number, because the language already answers numbers.** Two shapes
  were available, `Option<i64>` and `-1`. `byte_at` out of range and a failed `parse` both answer a
  number, so `find` answers a byte offset or `-1`, and `strstr`'s pointer difference *is* that
  offset because `len` counts bytes (`§ 2`) — the offset a `substr` can use without conversion.
  `fixed`.
- **R158-03 — the empty needle is a rule, not an absence.** `replace` follows `str::replace`, so
  `"abc".replace("", "-")` is `-a-b-c-`; `ends_with("")` is `true` and `find("")` is `0` by the same
  reading. The three are pinned in the gate case rather than left to a paragraph, which is why the
  case prints ten lines and not six. `fixed`.
- **R158-04 — the runtime is one translation unit, so a definition has a position.**
  `krt_str_replace` calls `krt_buf` and `krt_buf_take`. Placed before the buffer section, `cc` said
  `unknown type name 'krt_buf'`; moved below `krt_buf` and above `krt_buf_take`, it said
  `implicit declaration of function 'krt_buf_take'`. It now sits after `krt_buf_take`, where a
  reader of the header would put it; the header is emitted in one order and that order is the
  dependency graph. Two of those moves also cut the function at its first `}` and produced
  `expected identifier or '(' before 'while'` — a function is not a brace, and the tail has to be
  matched as text. `fixed`.
- **R158-05 — what this version did not do, said where a reader will look for it.** `karat check`
  still types a method call without checking that any engine implements it, and `karatn` and
  `karatc` still refuse the three by name (`subset.ps1` refuses `vec` at line 39 on `.pop()`, the
  surface `§ 8.8` lists). Both are named in `12 § 8.8`'s "Everything else" paragraph and in the
  subset's refusal list, so the gap is a stated boundary rather than a surprise in a build log.
  `open`.
## Pass 159 — v1.34, a closure is a function pointer, and the draw walk was counting all of them (2026-12-29)

- **R159-01 — the annotation on `8.8` ordered the application gaps first, and the closure was the
  first of them.** The refusal table said "a closure anywhere but the one `on_draw` argument", which
  meant the one form an application writes constantly — `let twice = |x: i64| -> i64 { x * 2 };`
  then `twice(21)` — had no lowering at all while the callback form did. The capture half is a real
  difference between engines (the evaluator's closures share the frame that wrote them, `11 § 4`;
  a C function pointer has no frame), but the *non-capturing* half is just a function pointer, and
  refusing it was a gap, not a design. `fixed` — `§ 8.116`.
- **R159-02 — a `Ty` variant is a signature the compiler keeps, so its shape is a decision.**
  `Ty::Fn(String)` holding a C declarator was the first cut: it works, and it makes the type
  unparseable for anyone who needs the return type — `ty()` on a call through the value has to answer
  the callee's return type, and the only reader of `int64_t (*)(int64_t)` would be a string scan.
  `Ty::Fn(Box<Ty>, Vec<Ty>)` keeps the shape and spells the declarator in `c()`/`decl()` on demand.
  The cost was three `E0023`s (three lone `Fn(_)` patterns), which is the cheap direction of the
  choice. `fixed`.
- **R159-03 — a walk that counts "all closures" counts the wrong thing once a second kind exists.**
  `find_draws_block` pushed *every* closure into the draw list, so six general closures in a crate
  with no `ui` produced six `static void krt_draw_N(krt_canvas*)` prototypes — and `krt_canvas` is
  not a type in that translation unit. `cc` said `unknown type name 'krt_canvas'; did you mean
  'krt_chan'?`, which is the compiler telling the backend that a prototype exists for a function
  that does not. The walk now counts only a closure written as the argument of `on_draw`, which is
  the only closure that becomes a draw function. `fixed`.
- **R159-04 — a definition beside the crate needs a prototype, and one was missing.** Closures are
  emitted into `side`, which is appended *after* every body, so a function written above them
  referenced `krt_clo_6` before it existed and `cc` suggested `krt_color`. Each closure now contributes
  one `static …;` line, spliced in front of the bodies at the same point the draw capture slots already
  were — the same reason, one declaration list. `fixed`.
- **R159-05 — "cannot infer" was two sentences wearing one coat.** An unannotated parameter, an
  unannotated return and an annotation the backend has no value for (`-> P`) all printed
  "annotate its return type", which is wrong for the first and unhelpful for the third. They are
  three refusals now: `annotate `x`'s type`, `annotate its return type`, and `a closure returning
  `P`: the backend knows `i64`, `f64`, `bool`, `str` and `()`. A refusal that names the wrong cause
  costs a reader a debugging session. `fixed`.
- **R159-06 — what this version did not do, said where a reader will look.** A closure as a parameter
  or a return type of a named function (there is no `fn(i64) -> i64` in a signature), a closure in a
  struct field or an array, and any capture stay refused by name, and `karat native` and `karatc`
  take the `on_draw` callback only. The application list's last item is the tuple — `App::size` is
  the one construct `examples/gui-app` cannot pass — and that is a front-end expression plus a
  layout. Both are written down in `§ 8.116` and in the two refusal tables, so the boundary is
  stated rather than discovered in a build log. `open`.
