# 01 — The language

Extension `.krt`. Manifest `Karat.toml`. This document is normative for `examples/`.

Karat has two names for the same thing: `karat safety` and `karat proved`. A *safety*
crate is Rust: ownership is checked, contracts are absent or advisory. A *proved* crate
adds contracts and discharges them. A proved crate may depend on a safety crate only
through an explicit `axiom`, and the trust report says so.

## 1. Items

```karat
mod net;                 // file or directory
use core::mem;
pub const MAX: usize = 4096;
pub type Handle = u64;

pub struct Frame { id: u32, data: Vec<u8> }   // fields private outside the module

pub trait Sink {
    fn put(&mut self, bytes: &[u8]) -> Result<(), Error>;
}

impl Sink for Frame { fn put(&mut self, bytes: &[u8]) -> Result<(), Error> { .. } }
```

Visibility is two-valued: an item is `pub` or module-private, and struct fields are private
to their module unless marked `pub`. There is no `friend`, no `protected`, and no
"everything is public by default". Traits are the only inheritance, and named impls let one
type satisfy a trait in more than one way (from Rattle):

```karat
impl Ord for Point as ByX { .. }
```

Closures are ordinary values of the `Fn`/`FnMut`/`FnOnce` traits, non-escaping by default
(the borrow checker proves the capture region outlives the closure), and a closure that
outlives its frame needs `Box<dyn Fn(..)>` or a named `#[monomorphize]` generic — which is
why `App::on_draw(|canvas: &mut Canvas| …)` is a generic parameter, not a boxed callback, in
the `gui-app` example.

**What the two engines take today** is narrower than that sentence, and each says which shape it
takes. `karat run` evaluates a closure with captures, because its closures share the frame that
wrote them (`11 § 4`). `karat build` compiles a closure into a C function pointer — `let twice =
|x: i64| -> i64 { x * 2 };` becomes one `static` function and a pointer to it — so the shapes it
takes are *non-capturing, every parameter and the return annotated, types among `i64`, `f64`,
`bool`, `str`, `()`*, and a capture is a named refusal rather than a silently dropped environment
(`12 § 8.116`).

```karat
impl Ord for Point as ByX { .. }
```

## 2. Ownership

Rust's rules, with Rattle's linear types as the default for values that own a resource.

- Every value has one owner. `&T` borrows shared, `&mut T` borrows exclusively.
- Types are **linear** by default: a value must be consumed exactly once, so a leak is a
  type error. `#[derive(Drop)]` makes a type affine (Rust-like); `#[derive(Copy)]` makes
  it duplicable.
- Type parameters are linear by default too: a generic function that consumes a `T` must say
  `T: Drop` (or `T: Copy`) in its bounds, because dropping an unknown `T` is exactly the
  operation linearity forbids. That bound is the only place the two rules meet, and it is
  why `Vec<T>` in `core` carries `T: Drop` rather than assuming it.
- There is no safe `mem::forget`. Leaking is `drop`-shaped or it does not happen: the only
  way to keep a resource alive past its owner is `ManuallyDrop` inside an
  `unsafe(reason: "…")` block, which is visible in the report.
- Lifetimes are inferred (NLL + Polonius-style loans). A returned borrow is tracked per
  path, so returning from one branch does not borrow the others.
- Pinning is part of the type system: `&pin mut T`, `Pin<&mut T>`, `PinBox<T>`. Moving out
  of a pinned field is an error.

Why linear-by-default: for kernels and services the leak *is* the bug (a dropped lock
guard that never unlocks, a `File` left in a table). Rust makes that a runtime smell;
Karat makes it a compile error, and `#[derive(Drop)]` is the one-line opt-out.

## 3. Contracts

```karat
#[total]
pub fn area(r: Rect) -> u32
    req { r.w as u64 * r.h as u64 <= u32::MAX as u64 }
    ens { result as u64 == r.w as u64 * r.h as u64 }
{
    r.w * r.h
}
```

Clauses are expressions in **CL** (Karat Logic), a small first-order logic with:

| Form | Meaning |
|---|---|
| `result`, `old(x)`, `unchanged(x)` | return value; value before the call; "not written" — `old` and `unchanged` take the receiver too (`old(*self)`, `unchanged(self)`) |
| `x as u64`, `==`, `<`, `&&`, `||`, `+ - * / %` | mathematical arithmetic — **not** machine arithmetic |
| `!p` | logical negation (never bitwise; there is no `~` in CL) |
| `forall i: usize. i < n -> a[i] == 0` | quantifiers over integers, indices, and sequences |
| `a[i]`, `len(a)`, `a ++ b`, `a[i..j]` | sequences; `a` is a `Vec`, slice, array or string |
| `p -> q` | implication (ASCII for `→`); `ens { result.is_ok() -> P }` is the idiom for "only when it returns like this" |
| `pts_to(p, v)`, `*`, `-*` | separation logic for raw pointers and ownership transfer |
| `call(f, x)`, `T::f(x)`, `x.f()`, `x.f()` on `result` | a pure function marked `#[logic]`, however it is spelled; method syntax is sugar for the same call |

`req` is a caller obligation, never checked at run time: it must hold at every call site,
and `karat check` will require it there (M2), not merely at the definition. `ens` holds if
the function returns — so an `ens` says nothing about a function that diverges or panics,
which is why `#[no_panic]` is a separate, checkable claim and not a footnote. Clauses may
call only `#[logic]` functions, so a contract can never run code that its own callers have
not proven safe; `assert!` and `debug_assert!` are not available in CL for the same reason.

Trait methods may carry contracts. An `impl` inherits them and may not weaken them: a trait's
`ens` is part of the trait, and an implementation that cannot discharge it is an error rather
than a documentation bug.

**Loops** state an invariant and a measure:

```karat
while i < n
    invariant { 0 <= i && i <= n && forall j: usize. j < i -> a[j] == b[j] }
    decreases { n - i }
{ i += 1 }
```

A `loop` needs both. A `for x in xs` over a slice gets `xs[i..]` for free in the invariant
scope, together with the index being in range; `decreases` measures are natural numbers or
lexicographic tuples of them (`decreases { (n - i, m) }`), and anything else is rejected
rather than interpreted. A `#[logic]` function that recurses must state one too, or it is
not total and cannot be used in a clause.

`for i in lo..hi` is the counted form: `lo` inclusive, `hi` exclusive, both read once when the
loop is entered, and `i` a binding of the body the way a `let` would make one — so `xs[i]` inside
it is an ordinary index and the second obligation (`02 § 2`) applies to it unchanged. There is
no step, no direction and no container protocol: a range over anything but two numbers is a type
error, and a loop that walks a container walks its indices.

### 3.1 Goal IDs

Every clause becomes a goal with a stable ID, and the ID is the API (it appears in
diagnostics, in the receipt, and in CI policy):

```
<ident>::<item>::req#<n>          nth `req`, counting from 1, in source order
<ident>::<item>::ens#<n>          nth `ens`
<ident>::<item>::loop#<k>/invariant   invariant of the kth loop in the body
<ident>::<item>::loop#<k>/decreases   its measure
```

`<ident>` is the crate name with `-` replaced by `_`. IDs are stable across refactors that
do not reorder clauses, which is the point: a suppression file or a bug report that names
`net_service::parse::ens#2` keeps meaning the same thing.

### 3.1 Where contracts attach

Contracts are lowered to goals over **COR**, the ownership IR — not over source. That is
Rattle's key structural choice and Karat keeps it: the frontend is trusted once, and every
backend is required to preserve COR semantics, so a theorem about COR is a theorem about
every artifact that backend can emit. Source-level clauses that cannot be expressed in COR
are rejected with `E-0103` rather than silently dropped — a contract the tool cannot see is
worse than an absent one, because the receipt would still claim it.

## 4. Effects

Effects are declared, checked, and *reported*. They are what an OS actually needs to know
about a function:

```karat
#[total]           // terminates, no panic, no IO, no unbounded allocation
#[no_panic]        // may loop or block, never panics
#[no_alloc]        // never allocates (kernel, interrupt, realtime paths)
#[no_block]        // never blocks or awaits (lock-held, IRQ, GPU host path)
#[irq_safe]        // no blocking, no locks, no allocation, no fp state assumptions
#[thread_safe]     // callable on any thread; implies no thread-locals, no Rc
#[unconfined]      // may exit, may do any IO; main() using println! is this
#[spin]            // loop progress is a hardware fact, not a program fact
```

A call from a `#[no_alloc]` function into an allocating one is an error at compile time.
This is the one place Karat is strictly more useful than both parents: Rust has no such
axis, and C++ has no such axis and no way to add one.

`#[spin]` exists because a UART handshake loop (`while inbound() & 0x20 == 0 {}`) does not
terminate for a reason the prover can see: the transmitter drains because the hardware
does. Rather than make that loop unverifiable noise, the function declares that its loops
progress by hardware, and every such declaration is listed under `assumed` in the trust
report. A function whose return type is `!` needs no `#[spin]`: divergence is its contract,
so loop obligations do not apply.

Effects are transitive and the tool enforces it: `#[no_alloc]` on a function is a claim about
everything it can reach, so a call into a function without the effect — including through
`dyn Trait`, where the effect is part of the trait's method signature — is a diagnostic, not
a note. `#[entry]` is implicitly divergent and `#[unconfined]`; `#[interrupt]` marks a
handler whose body must be `#[irq_safe]`, and that is how the compiler knows an interrupt
context exists at all (`03 § 2`).

Attribute arguments are deliberately boring — four shapes, all literal except the last:

| Shape | Example | Used by |
|---|---|---|
| bare | `#[total]` | effects |
| `name = literal` | `#[kernel(block = 256)]`, `#[repr(align(16))]` | layout, launch config |
| `name = closure` | `#[kernel(grid = \|n\| (n + 255) / 256)]` | launch config, proved as a `#[logic]` function |
| `name = "string"` | `unsafe(reason: "…")`, `#[link_section(".boot")]` | escapes, linking |

Anything else is `E-0303` (unknown attribute) or `E-0101` (bad argument), and an attribute
argument is evaluated at comptime, never at run time.

## 5. `unsafe` with a reason

There is no bare `unsafe`. Every escape carries the reason it is sound, and that string is
data that reaches the trust report and the binary's manifest:

```karat
unsafe(reason: "COM1 is mapped at 0x3F8 on this board; see board/pc98.md")
fn outb(port: u16, value: u8) { asm!("out dx, al", in("dx") port, in("al") value) }
```

- `unsafe(reason: "..") fn` — an unsafe API; callers must repeat the obligation.
- `unsafe(reason: "..") { .. }` — a block.
- `unsafe(reason: "..") by proof { .. }` — discharged by a CL proof instead of a promise.
  The trust report then lists a *proof*, not an assumption, for that block. `by { }` is the
  same thing with the word `proof` elided; `by proof` is the normative spelling, and
  `docs/02 § 3` uses the short form.

Unreasoned `unsafe` is `E-0301`. `unsafe` inside a `#![no_unsafe]` crate is `E-0302`.

`unsafe(reason:) by proof` is not a promise: the block must be shown to refine its
specification (the surrounding contract, or the block's own `ens`), and the receipt then
lists a *certificate*, not an assumption.

### 5.1 Three ways to assume something, and why three

Karat has exactly three assumption mechanisms, and they are not interchangeable:

| Mechanism | Where | Scope | What the receipt says |
|---|---|---|---|
| `unsafe(reason: "…")` | source, block or `fn` | one escape the author states | listed with its reason, `proved: false` |
| `admit` | source, inside a proof | one goal left open | verdict downgraded to `assumed`, `E-0401` unless allowed |
| `[[axiom]]` | manifest | a whole dependency or library fact | named in every report that touches it |

The rule that makes them useful: **none of them is silent**. A reader of the receipt can
enumerate every reason the artifact might be wrong, and a CI policy can refuse any of the
three by name.

Typed `asm!` lives inside the same escape, so its operands are part of what the reason
justifies: `asm!("out dx, al", in("dx") port, in("al") value)` names every register it
touches, and a block that clobbers something it did not declare is a diagnostic rather than
a surprise. An `asm` block with a contract is verified against that contract (`03 § 2`);
without one it is an axiom in the report, listed like any other.

## 6. Generics, and when they are monomorphized

```karat
#[total]
pub fn find<T: Eq>(items: &[T], key: &T) -> Option<usize>
    ens { forall i: usize. i < len(items) ->
            (result == Some(i)) == (items[i] == *key) }
{ .. }
```

Bounds are where-clauses; there is no SFINAE, no ADL, no template metaprogramming. Two
code-generation strategies, chosen per item:

- `#[monomorphize]` — specialize, like Rust/C++, for hot paths and no-dictionary builds.
- default — compile once, pass a dictionary (size, alignment, method table) at run time,
  like Swift. This is what lets a kernel keep `Vec` without a 40× binary blowup, and it is
  Rattle's design too.

A generic item only accepts `&[T]`, `Box<dyn T>`-style unsized arguments if it says so;
`str`, `[T]` and `dyn Trait` are not types, they are two-word library structs.

## 7. Comptime

`const fn` and `comptime { }` cover what C++ uses `constexpr` and `template` for, without a
separate template language:

```karat
const fn page_count(bytes: usize) -> usize { (bytes + 4095) / 4096 }

comptime {
    assert!(size_of::<Header>() == 64, "ABI header must be one cache line");
    let table = build_dispatch_table(include!("ops.txt"));
    emit(table);
}
```

`comptime` may do IO **at build time only**, is sandboxed to the crate's directory, and its
output is hashed into the artifact so a build is reproducible.

## 8. Modules, crates, workspaces

A crate is a `Karat.toml` plus `src/lib.krt` or `src/main.krt`; sibling `.krt` files in
`src/` are modules of the same crate. A workspace is a directory tree that contains several
crates — there is no `[workspace]` table in v0.1, so a workspace needs no manifest of its
own and `karat check` finds the crates by walking (`04 § 2`, `04 § 9`). Dependencies are
path, git+rev, or a `registry/` directory that is itself a git repository with content
hashes; there is no floating version range that can change under a lock.

```toml
[package]
name = "net-service"
version = "0.1.0"
edition = "2027"
mode = "proved"                 # safety | proved

[lib]
crate-type = ["bin"]

[deps]
core = { path = "../core" }

[target.x86_64-unknown-linux]
backend = "llvm"
features = ["avx2"]

[target.aarch64-none-elf]
backend = "karatver"
profile = "freestanding"

[[axiom]]
name = "smoltcp-compat"
why = "vendored parser, verified upstream, hash pinned in Karat.lock"
```

## 9. Grammar sketch

```
item      := attr* vis? (fn | struct | enum | trait | impl | mod | use | const | type
                        | macro | extern | axiom)
fn        := fnhead (";" | block)
fnhead    := "fn" ident generics? "(" params ")" ("->" type)? where? clause*
clause    := ("req" | "ens") "{" logic "}"
loop      := ("while" expr | "loop") ("invariant" "{" logic "}")* ("decreases" "{" logic "}")? block
for       := "for" pat "in" expr ".." expr block
unsafe    := "unsafe" "(" "reason" ":" string ")" ("by" "proof" block | block)
unsafe_fn := "unsafe" "(" "reason" ":" string ")" fn
attr      := "#[" ident ("(" attrargs ")")? "]" | "#![" ident ("(" attrargs ")")? "]"
macro     := "macro" ident "(" params ")" "{" macro_rule+ "}"
extern    := "extern" string (block | fnhead)
```

The grammar is a sketch: it fixes the *shape* of the syntax the examples use, not a
parser. `attrargs` and `macro_rule` are elided because they are the two places where
writing the real grammar matters and a sketch would mislead — `docs/01` is normative for
what a construct means, and `tools/karat/src/scan.rs` is the executable opinion about what
is well-formed at v0.1 (delimiters, items, attributes, clauses), with `E-0201`/`E-0202`/
`E-0303` as its whole diagnostic surface.

## 10. Modes and dialects

Two axes that are easy to confuse and must not be:

- **`mode`** is a *manifest-level* choice of checking strength: `safety` (ownership only, no
  contracts required) or `proved` (contracts on every `pub` item, and goals discharged). It
  is one per crate, and it is what the receipt's verdict is relative to.
- **`dialect`** is a *file-level* statement about where the source came from: `safety`
  (native Karat, the default), `proved`, or `bridge` (`.rs`/`.cpp` files reached through the
  C/C++ ABI). It is what lets one crate hold native code and foreign code without pretending
  they are the same thing.

An edition pins the grammar for both. Three dialects exist so the language is adoptable
incrementally — Rattle's single best adoption idea:

- `safety` — Rust-compatible enough that `.rs` files compile unchanged for the common
  subset; no contracts required. This is the default for new code.
- `proved` — contracts required on every `pub` item.
- `bridge` — files that declare `extern "C++"` / `extern "C"` items; everything here is an
  axiom in the trust report, and nothing here is proved.

`.rs` and `.cpp` files are first-class members of a crate in the `bridge` dialect. That is
how Karat "can do all things C++ can do": by making the C++ boundary explicit, typed, and
visible in the receipt, instead of pretending it is not there.

## 11. Numeric and memory model

This section exists because "no undefined behaviour" is a claim about a model, and a model
that is not written down is a slogan.

**Integers.** `u8..u128`, `i8..i128`, `usize`, `isize`. Two's complement, no trap
representations, no padding bits. Every arithmetic operation is an *obligation*, not a
behaviour: `a + b` must be proved not to overflow (`overflow` class), and a failure to prove
it is a diagnostic, never a silent wrap.

```karat
let s = a + b;                    // obligation: a + b <= u32::MAX
let s = a.wrapping_add(b);        // explicit wrap, no obligation
let s = a.saturating_add(b);      // explicit clamp
let s = a.checked_add(b)?;        // explicit Option
```

**Casts.** No implicit numeric conversion, ever — not in arguments, not in returns, not in
comparisons. `as` is a checked cast: it requires a proof that the value is representable, and
the explicit escape is spelled out (`wrapping as`, `truncating as`, `bits as`), so a reader
can grep for the lossy ones. Float→int additionally needs a range proof; there is no
"happens to be in range" path.

**Floats.** IEEE-754 binary32/binary64, round-to-nearest-even, no fast-math, no fused
reassociation unless the crate opts in with `#[fma]`. `f32` and `f64` are the same in a
kernel and on the host; the GPU emitters document their own rounding (see `03 § 5`), which
is why device numerics are marked unproved rather than "approximately right".

**Pointers and provenance.** A pointer carries the allocation it came from; `p as usize`
requires `unsafe(reason: "…")`, and casting back is only valid within the same provenance.
There is no strict-aliasing rule to violate: aliasing is tracked by the borrow checker and
the `alias` obligation, so the optimizer is never handed a licence that source cannot see.

**Uninitialised memory.** `MaybeUninit<T>` is the only way to name it, reads are `init`
obligations, and `assume_init` is the only conversion — proved, or unsafe with a reason.

**Layout.** `#[repr(C)]` means the platform ABI's layout, byte for byte. Also:
`#[repr(transparent)]`, `#[repr(align(N))]`, `#[repr(packed)]` (field access copies),
`#[repr(u8)]` for enums, and `#[repr(bitfields)]` for C-compatible bitfields, whose
allocation order is the target's, stated per target in `03 § 1`. A `#[repr]` that the
target's model does not define is `E-0102`.

**Allocation.** `Allocator` is a trait; allocation failure is a value (`Option`, or
`handle_alloc_error` in a profile that says so), never a null pointer. `#[no_alloc]`
functions cannot reach an allocating API at all, which is the strongest sentence in this
document.

## 12. Concurrency and the memory model

- `Atomic<T>` for `T: AtomicInt`, with `Ordering::{Relaxed, Acquire, Release, AcqRel, SeqCst}`
  and `fence(Ordering)`. Every atomic access states its ordering; there is no default.
- Data-race freedom is the `race` obligation, discharged from `Send`/`Sync`-style
  capabilities. `Mutex<T>` carries a lock level, and acquiring in the wrong order is the
  `deadlock` obligation, mirroring Rattle's `Leveled` mutex.
- `#[thread_safe]` means `Sync` plus no thread-locals; `#[thread_local]` is the only way to
  get one, and it makes the item `!ThreadSafe`.
- **No `async`/`await` in v1, but it is not refused.** Services in v1 are threads plus
  readiness callbacks (`Poll`-style), which is what a kernel, an io_uring loop and a GUI event
  loop all actually use. `async` needs a state-machine lowering in every backend before any
  backend is trustworthy, so it is sequenced rather than dropped — M8, `03 § 6`:
  `#[coroutine]` with explicit `suspend` points, one lowering shared by `llvm` and `karatver`,
  the executor in a library, and no allocation inside a coroutine unless it is `#[alloc]`.
  Refusing it permanently would make "as versatile as C++" false, since C++ has `co_await`.
  `03 § 3` describes the v1 callback loop rather than promising a work-stealing executor.

## 13. Macros, `cfg`, and error handling

**Macros** are hygienic and declarative in v1 — `macro name($x: expr) { … }`, pattern-based,
no procedural macros, no textual `#include`. Expansion is textual for the *typechecker* and
structural for the *verifier*: a contract written inside a macro is checked after expansion,
against the expanded body, so a macro cannot smuggle an unchecked claim into a proof.

`core` supplies the macros the examples use, and nothing else is magic: `klog!` (freestanding
logging through the crate's `Sink`), `assert!`, `assert_eq!`, `include!` (comptime only, see
`§ 7`), `format!` (alloc crates only), `vec!` (alloc crates only), `panic!` (requires a
`#[panic_handler]` in a freestanding crate).

**Conditional compilation** is part of the manifest, not the preprocessor:

```karat
#[cfg(target_os = "windows")]
fn present() { win32::present() }

#[cfg(any(target_os = "linux", target_arch = "riscv64gc"))]
fn present() { framebuffer::present() }
```

`cfg` predicates are `target_os`, `target_arch`, `target_env`, `feature`, `mode`,
`profile`, combined with `any`/`all`/`not`; `cfg!(…)` is the expression form. An unknown
predicate is `E-0304`, because a typo that silently disables a function is the worst class
of bug in a multi-target crate.

**Errors.** `Result<T, E>` and `?`: `?` desugars to a `match` plus `From::from`, may appear
only in a function returning `Result` (or `Option`), and is allowed in `#[no_panic]` code
because it never panics. `panic!` in a `#[no_panic]` function is a `panic` obligation;
in a freestanding crate it requires a `#[panic_handler]`, which is an ordinary item.

## 14. Construct index

`examples/` is normative, so every construct it uses must appear here. This table is the
mechanical form of D2: if a construct is in the left column, the right column must exist.

| Construct in `examples/` | Specified in |
|---|---|
| `#![no_std]`, `#![no_main]`, `#![no_unsafe]` | § 8, `03 § 2` |
| `#[entry]`, `#[panic_handler]`, `#[global_allocator]` | `03 § 2` |
| `#[total]`, `#[no_alloc]`, `#[no_panic]`, `#[irq_safe]`, `#[spin]`, `#[kernel]`, `#[logic]` | § 4, § 5 |
| `req { }`, `ens { }`, `invariant { }`, `decreases { }` | § 3 |
| `unsafe(reason: "…") { }`, `unsafe(reason: "…") fn` | § 5 |
| `klog!`, `vec!`, `assert!` | § 13 |
| `match`, `for x in [..]`, `while`, `loop`, `?`, `if let` | § 1, § 3, § 13 |
| `a[i]`, `a[i] = v`, `a.push(x)`, `a.pop()`, `a.clear()`, `a.insert(i, x)`, `a.remove(i)`, `a.len()` | § 2, `11 § 4`, `12 § 8.7`, `12 § 8.110`, `12 § 8.112` |
| `{}` on a `Color` or a `Rect` (a runtime value) | `11 § 4`, `12 § 8.113` |
| `s.ends_with(x)`, `s.find(x)`, `s.replace(x, y)` | `11 § 4`, `12 § 8.115` |
| integer arithmetic and `as` | § 11 |
| `#[repr(C)]`, `#[repr(bitfields)]` | § 11 |
| `mode = "proved"`, `backend = …`, `profile = …`, `[[axiom]]` | § 8, `04 § 2` |

One row of that table is not in `examples/` and says so rather than being counted as covered:
`bytes(n)`, `len`, `byte_at`, `set_byte`, `write_bytes`, `read_bytes`, and `bytes` as a parameter
type (`§ 19`) appear in `tests/native/n19-bytes` and in `bootstrap/karatn/src/main.krt`, which
writes its own image — the second is a whole compiler built on them, so the construct is exercised
at a scale no demo would reach, but no crate under `examples/` uses it yet. That is the coverage
gap this section exists to name.

## 15. Lexicon

A grammar sketch is useless without the tokens it is made of, and "obvious" lexical rules are
where compilers disagree most. This section is normative.

**Encoding.** Source is UTF-8, no BOM, LF or CRLF (both accepted, CRLF normalised before
lexing, so line numbers count lines and not carriage returns). A file that is not valid UTF-8
is `E-0203`. Tabs are legal and are not expanded: a caret column counts characters, and a tab
is one character for that purpose — which is why the canonical style (`10 § 3`) uses spaces.

**Identifiers.** `[A-Za-z_][A-Za-z0-9_]*`, ASCII only. Non-ASCII identifiers are refused on
purpose: they invite homoglyph bugs in review, and a language whose safety story rests on
reading code carefully cannot also have `а` (Cyrillic) look like `a`. Types are
`UpperCamelCase`, values `snake_case`, constants `SCREAMING_SNAKE`; `fmt` enforces it and
`karat check` warns otherwise (`W-0802`). A leading `_` means "intentionally unused" and
suppresses the unused warning.

**Keywords.** Reserved and not usable as identifiers:
`as break const continue crate dyn else enum extern false fn for if impl in let loop macro
match mod move mut pub ref return self Self static struct super trait true type unsafe use
where while`. Contextual (usable as identifiers): `req ens invariant decreases by proof
admit kernel logic axiom attr when`. Reserved for future use, and an error today: `async await
yield virtual override`. Reserving `async`/`await` before M8 is deliberate: it costs nothing
now and prevents a breaking rename later.

**Literals.** Integer literals may carry `_` separators and a suffix (`0xFF_FFu16`, `1_000`,
`0b1010`, `0o755`). A literal with no suffix is polymorphic and is fixed by inference; if it
is still unsuffixed at the end of type checking it defaults to `i32` (an unsuffixed float
defaults to `f64`), and that defaulting is a documented rule rather than a surprise. A
literal that does not fit its type is `E-0701`'s `overflow` obligation discharged at compile
time — not a wrap.

Strings are `"…"` with escapes `\n \r \t \\ \" \0 \xNN \u{…}` and no implicit concatenation;
raw strings are `r"…"` and `r#"…"#` (any number of `#`, so a raw string can contain quotes).
Byte strings are `b"…"` and produce `&[u8; N]`. Character literals are `'a'`, `'\u{1F600}'`,
and a `char` is exactly one Unicode scalar value — a surrogate is not a `char`.

**Comments.** `//` to end of line; `///` is a doc comment on the following item; `//!` is a
module doc comment; `/* … */` nests (unlike C), which is what makes commenting out a block
that already contains a comment safe. `/** … */` and `/*! … */` are the multi-line doc forms.
An unterminated block comment is `E-0202`.

**Automatic semicolons.** Statements end with `;`. A block's value is its final expression
with no `;`. There is no automatic semicolon insertion: a missing `;` is `E-0204` at the
start of the next line, because the alternative is a parser that guesses and a language where
a line break changes meaning.

## 16. Patterns and exhaustiveness

`match` is exhaustive or it does not compile (`E-0207`), and exhaustiveness is
computed by the standard usefulness algorithm (Maranget), not by a heuristic. The constructs:

- Literals, ranges (`1..=9`), tuples, structs (`Point { x, y: 0 }`), enum variants, `_`,
  bindings, `ref`/`mut` bindings, or-patterns (`A | B`), and guards (`if cond`).
- `let` takes irrefutable patterns only; a refutable pattern in `let` is `E-0205` and the fix
  is `if let` or `match`.
- A guard does not contribute to exhaustiveness: `Some(x) if x > 0` does not make `Some`
  covered, because the compiler will not reason about `>`.
- `#[non_exhaustive]` on an enum from another crate makes a wildcard arm mandatory, and
  adding a variant is then not a breaking change (`04 § 3`).
- Unreachable arms are `W-0803`, not errors: code that becomes dead after a refactor is worth
  a warning, and a warning that blocks a build is a warning people disable.

## 17. What this language does not have

Stated once, so nobody hunts for it: no `goto`, no `switch` (use `match`), no implicit
integer conversions, no operator precedence surprises beyond the table in § 9 (comparison
non-associative, so `a < b < c` is `E-0206` rather than a typo that compiles), no exceptions,
no `null` (use `Option`), no global mutable state without `unsafe` or a `static mut` with a
reason, no `union` outside `unsafe`, no implicit `Copy`, no default arguments, no function
overloading by arity (use distinct names or a trait), no `friend`, and no textual includes.
Each absence is either a proof obligation made impossible or a C++ feature whose use case a
listed construct covers — `03 § 6` is where each one is accounted for.

A construct that appears in an example but not in this table is a documentation bug; a
construct in the table with no example is a coverage gap, tracked in `docs/07-review-log.md`.

## 18. Type system: what is pinned, what is pending

Ownership is specified (§ 2), the numeric and memory model is specified (§ 11), and the rest
of the type system is mostly "understood" rather than written down. That gap is the single
biggest reason M1 is the milestone where the documents will change again, so it is tabulated
here instead of being left implicit. **"Pinned" means a reader can decide a program's fate
from this document; "pending" means the rule is intended but a document cannot yet settle it.**

| Rule | Status | Where / when |
|---|---|---|
| Integer literal default (`i32`, `f64`) | pinned | § 15 |
| No implicit numeric conversion; `as` is checked | pinned | § 11 |
| `Option`/`Result` layout niches | representation only, no ABI promise | § 11, `03 § 7.1` |
| Inference: local, no inference across function boundaries except return type | pinned (that is the whole rule) | § 1 |
| Coercions: none except `&mut T`→`&T`, unsized coercion (`&[T; N]`→`&[T]`), and `fn` item→pointer | pinned list, closed | here |
| Variance: covariant in `&`, invariant in `&mut` and `Cell`-like, contravariant in `fn` arguments | pinned | here |
| Trait coherence: one impl per (trait, type) in the crate graph; orphan rule = the trait or the type must be local | pinned; the *algorithm* is M1 | here |
| Associated types: one per impl, no GATs in v1 | pinned | § 3 |
| Drop order: declaration order for fields, reverse declaration for locals, `Drop` runs before fields | pinned | § 2 |
| `#[repr]` set and their guarantees | pinned | § 11 |
| Const evaluation: total, no loops without `decreases`, no allocation, no I/O except the sandboxed `include!` | pinned | § 7 |
| Trait object layout / vtable order | **pending** — deliberately unspecified until M1 fixes it, because once it is an ABI it cannot be changed | M1 |
| Generic monomorphisation vs. shared generics | **pending** — `#[monomorphize]` exists, the default is M1's decision | M1 |
| Auto-trait inference (`Send`/`Sync`/`ThreadSafe`) for closures and structs | **pending** — the intent is "structural, like Rust", the rule table is M1 | M1 |
| Integer/array `const` generics evaluation order | **pending** | M1 |

Two rules of hygiene for this table. A row may move from *pending* to *pinned* without notice,
because pinning is always compatible. A row may never move the other way without an edition
bump, because a program that compiled on a pinned rule must keep compiling.

## 19. Byte buffers: `bytes`

§ 11 answers what a number is and § 2 answers who may write a place. Neither answers a simpler
question a compiler asks on its first day: how does a program hold *n* bytes it intends to fill?
`zeros(n)` gives an `[i64]` of *n words* — eight bytes per element, one byte per eight, and no
way to write the other seven. A `str` is immutable and measured with `strlen`, so it stops at the
first NUL. An image is binary, so it contains NULs, and a linker writes it one byte at a time.

`bytes` is that type. It is a first-class type name, not only a constructor, so a function that
fills a buffer can take one:

```karat
fn emit(out: bytes) {
    set_byte(out, 0, 77);      // 'M'
    set_byte(out, 1, 90);      // 'Z'
}

fn main() {
    let buf = bytes(4);        // four zero bytes
    emit(buf);
    println!("{} {} {}", len(buf), byte_at(buf, 0), byte_at(buf, 3));   // 4 77 0
    let n = write_bytes("out.bin", buf, 2);                             // 2
}
```

The six operations, and nothing else:

| Form | Answer | Off the end |
|---|---|---|
| `bytes(n)` | a buffer of `n` zero bytes; `n < 0` is no bytes | — |
| `len(b)` | how many bytes it holds | — |
| `byte_at(b, i)` | byte `i`, as a number | `0`, the answer `byte_at` gives on a `str` |
| `set_byte(b, i, v)` | `()`, storing `v & 255` | `E-0700`, status 70 — the `a[i] = v` rule |
| `write_bytes(path, b, n)` | bytes written, or `0` if the path cannot be created | `n` is clamped to `len(b)` |
| `read_bytes(path)` | the whole file as a buffer; `0` bytes if it cannot be opened | — |

Four decisions worth stating, because each one could have gone the other way.

**A read is total, a write is checked.** `byte_at` answers `0` outside the buffer for the same
reason it does on a `str`: a scanner looking for the end of its data must not have to check
first, and `0` is the byte that ends every text file. A store cannot be total — there is no
"the value you meant to write, approximately" — so it is the same obligation `a[i] = v` carries,
with the same message and the same status.

**Nothing grows.** `bytes(n)` fixes the length for the life of the buffer, exactly as `zeros(n)`
does and for the same reason (`12 § 8.7`): a length that can change is a length no bounds proof
may rely on. A buffer that needs to grow is a second buffer.

**`v` is masked, not trapped.** `set_byte(b, i, 300)` writes 44. The value is a *byte*, and the
mask is how the whole language says "the low eight bits"; a trap here would make every caller
prove a bound the type already states.

**The count is the caller's, not the buffer's.** `write_bytes` takes `n` because the thing that
fills a buffer knows how much of it is real: an image is written into a reservation larger than
itself, and the reservation's length is not its length. Asking for more than is there is not an
error — it writes what is there and says so in the answer, which is the same stance `write_file`
takes on a path it cannot open.

**One more builtin belongs to this section because it is how a program that writes a buffer
answers for itself:** `exit(code)` stops the process with that status, after both streams are
flushed, and evaluates to `i64` so that `return exit(65);` typechecks in a function that returns a
number. It is the only way a program can say "no" in the middle — `fn main() -> i64` answers a
status when it returns, and a compiler that has already printed why it is refusing a program has
to answer then, not at the end (`12 § 8.11`). The status is passed through unchanged and the
platform keeps its low eight bits, in all three engines; nothing here clamps it, because a status
is a byte wherever a build system reads it.
The layout is not specified in this document, because no program may depend on it. In both
engines it is `[i64 count][bytes]`, the pointer aimed at the count, which is why `len` and
`byte_at` are one load and one byte load in each and why `write_bytes` hands the same pointer to
`fwrite` or to `WriteFile` without a copy (`12 § 3`).


