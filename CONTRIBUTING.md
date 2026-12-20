# Contributing

`AGENTS.md` is the operating contract for automated contributors; this file is the same
contract for people, and shorter. Everything here is enforced by a gate, not by taste.

## The two gates

```
cd tools/karat && cargo build --release -j4
cargo run --release -- check ../../examples ../../vendor --deny-warnings    # exit 0
pwsh ../../tests/run.ps1                                                   # exit 0
cd ../.. && pwsh tests/run.ps1                                             # exit 0
```

If either gate is red, nothing else matters. A change that turns a fixture green, or makes a
diagnostic move to a different line without the expectation moving too, is a regression.

## What a change must carry

1. **The document and the code in one commit.** `AGENTS.md` rule 6: syntax or diagnostic
   changes update `docs/` and the examples in the same change.
2. **A fixture for every new error code** (`AGENTS.md` rule 8). A code with no fixture is a
   code nobody has run since it was written.
3. **The expectation written before the run** (`AGENTS.md` rule 9). An expectation copied
   from output pins today's behaviour; one written from the spec pins the intended one.
4. **A line in `docs/07-review-log.md`** when you change a document, and a `CHANGELOG.md`
   entry when you change behaviour.
5. **No new dependencies in `tools/karat`** (`AGENTS.md` rule 5). It is std-only so it can be
   vendored into the OS it compiles.

## What will get a change rejected

- Weakening a claim so a check passes: deleting an `ens`, relaxing a `req`, adding `#[spin]`,
  using `admit` (`AGENTS.md` rule 1).
- A resource number in `docs/` without a *dev-box* or *hard* label, or the 4-thread quota
  compiled into behaviour (`AGENTS.md` rule 10).
- A C++ capability quietly dropped from `docs/03 § 6`, or an `(M8)` row removed without the
  public rewrite to bridge/refuse (`AGENTS.md` rule 11).
- A test expectation captured from the tool's output rather than from the spec.

## Review cadence

One full pass over `docs/` per milestone, attacking a different failure mode each time:
counts, then spec holes, then examples-vs-spec, then claims, then the manifest, then the
contract language, then `AGENTS.md`, then falsifiability, then coherence, then a hostile
reader, then scope (`docs/07`). The order is not arbitrary: each pass assumes the previous
one left the text true enough to be attacked on the next axis.

## Filing a defect

The template is in `AGENTS.md § When you are stuck`. Short version: the command you ran, the
exit code, what you expected from which section of which document, and whether the tool or
the document is wrong. "Both, and here is which one first" is an acceptable answer — it has
been the right one several times.

## License of a contribution

By opening a pull request you offer the change under `MITNC-1.0`, the licence in `LICENSE`: the
same MIT-style terms you received, including the exclusion in its Section 2. No sign-off, no
contributor agreement, no copyright assignment. Do not paste code you cannot relicense this
way, and do not strip an upstream MIT/Apache/BSD notice from a vendored file.