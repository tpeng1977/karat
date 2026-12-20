# 06 — Glossary

Terms used across `docs/`, defined once. If a document uses one of these words in a
different sense, that document is wrong; the word list is short on purpose.

| Term | Means | Not to be confused with |
|---|---|---|
| **Karat** | the language, the toolchain, and the CLI (`karat`), collectively | a build system |
| **crate** | one `Karat.toml` plus `src/main.krt` or `src/lib.krt` | a *package* in cargo's sense; Karat has no separate package/workspace layer |
| **cor** | Karat Ownership Representation: typed CFG IR with explicit drops, borrows and places, where contracts attach | the AST, which is not trusted |
| **cl** | Karat Logic: the first-order logic contracts are written in | a proof assistant; CL is small enough to trust, not rich enough to program in |
| **goal** | one obligation generated from a `req`, `ens`, `invariant` or `decreases` | a diagnostic; goals are what diagnostics are *about* |
| **goal ID** | the stable name, `crate::fn::ens#2` (`01 §3.1`) | a line number, which moves |
| **obligation class** | one of eleven categories of proof obligation (`02 §2`) | a diagnostic code, though each class owns one |
| **discharge** | proving a goal, at one of three tiers (`02 §3`) | checking that the proof checked; that is the CL kernel's job |
| **verdict** | one of `inventory`, `partial`, `assumed`, `proved` (`02 §5`) | "verified", which Karat never prints |
| **receipt** | the trust report: what was proved, assumed, and about which machine | a log; a log is not gated on |
| **trusted base** | the frontend, the platform model, listed axioms, listed `unsafe` blocks | "things we believe", which is not a list |
| **axiom** | a stated assumption about a whole dependency (`[[axiom]]`) | `unsafe`, which is local to a block, and `admit`, which is local to a goal |
| **admit** | leaving one goal open on purpose, downgrading the verdict to `assumed` | `by proof`, which closes it |
| **mode** | `safety` or `proved`: checking strength, per crate | **dialect**, which is about where a file came from |
| **dialect** | `safety`, `proved`, `bridge`: source provenance, per file | mode |
| **profile** | `freestanding` or `host`, per target | build profile (`dev`/`release`), which is M3 |
| **target** | `(arch, os, env, abi, features)` plus a platform model, one of nine | a backend |
| **backend** | a code generator: `llvm`, `karatver`, `cranelift`; GPU emitters are SPIR-V and PTX | a target |
| **platform model** | the machine a proof is relative to, versioned and hashed | the hardware, which is only ever approximated |
| **effect** | a declared property (`#[no_alloc]`, `#[irq_safe]`, …) that is checked transitively | a lint |
| **escape** | `unsafe(reason: "…")`, the only way out of the checked region | `admit`, which is about goals |
| **COR** / **LLVM** / **CL** | capitalised as proper names in prose; lowercase in code and IDs | — |
| **dev-box budget** | a resource number that describes the 4-thread / 8 GB / 128 GB machine this repo is gated on (`00 § Budget`) | **hard limit**, which is a promise about any machine |
| **product ceiling** | what the user's own hardware allows; by construction there is no table of these | dev-box budget |
| **(M8)** | a parity row that is a design commitment with a milestone, not a shipped mechanism | native, with no tag |
| **edition** | a manifest-level pin on grammar and meaning (`04 § 2`); additive, opt-in per crate | a version number, which says nothing about meaning |
| **feature** | a declared, additive toggle in `[features]`, enabled by a dependent crate only | `#ifdef`, which can change anything |
| **machine form** | the `--json` rendering of a diagnostic (`08 § 2`), the primary interface | the terminal form, which is a rendering of it |
| **niche** | unused bit patterns that a type's layout exploits; documented, never an ABI promise | a stable layout, which only `#[repr(C)]` gives |
| **reserved command** | a CLI verb that exists in the grammar of the tool but exits 3 with `E-0001` until its milestone (`10 § 8`) | a stub that pretends to work |
| **edition vs dialect** | edition = grammar over time; dialect = provenance of a file (`01 § 10`) | — |
| **versatility parity** | every C++ capability is reachable natively or through a named bridge; a gap is a defect | feature parity, which would mean identical syntax |

## Reading order

New reader: `README.md` → this file → `00-task.md` → `01-language.md` → `03-targets.md` →
`02-verification.md` → `09-stdlib.md` → `04-tooling.md` → `08-diagnostics.md` → `10-development.md` → `05-evidence.md` → `07-review-log.md`.

Contributor or agent: `AGENTS.md` first, then `00`, then the document you are about to
change. The review log is last on purpose — it records arguments, and arguments are only
useful once you know what they are about.

