# 12 — The `c` backend

`karat build` produces a native executable. The path is: AST → C → `cc` → exe. This document
is the contract for that path: what it lowers, what it refuses, what the emitted C guarantees,
and how fast it is. It is normative for `tools/karat/src/cgen.rs`.

The reason the backend exists in this shape is rule 5 of `AGENTS.md`: `tools/karat` has no
Cargo dependencies, so it cannot link LLVM. A C emitter plus the system compiler gets the same
machine code with a code generator a person can read. `karat build --emit c` writes the file
and stops, so the output can be reviewed instead of trusted.

---

## 1. Command surface

```
karat build [path] [--emit c] [--out FILE] [--cc PATH] [--native] [--run] [-- args…]
karat build --emit-runtime [FILE]
karat native [path] [--out FILE] [--run]
```

`karat native` is the *other* backend: no C, no `cc` — it emits x86-64 and writes the PE itself
(§ 8.9). It shares the parser, so the two backends read one AST and disagree only where the
subset ends, by name.

`--emit-runtime` writes the fixed C runtime — the text every emitted translation unit starts
with — to `FILE` (default `<crate>/target/c/krt_runtime.h`) and exits without compiling
anything. It exists for stage 3 (§ 7.3): a compiler written in Karat emits `#include
"krt_runtime.h"`, and the only way for the two backends to share one runtime is for the runtime
to be a file the backend prints. The gate hashes it, so the copy cannot drift.

`karat tokens <file>` is the companion command that belongs to this section: it prints the
census of one file in the same five-class form the Karat-written lexer prints (`§ 6`), which is
how the two front ends are diffed. It reads, it does not compile.

| step | what happens |
|---|---|
| parse | `parse.rs` builds the same AST `karat run` uses (`11 § 1`) |
| lower | `cgen.rs` emits one translation unit with a fixed C runtime at the top |
| write | `<crate>/target/c/<name>.c` |
| link | `cc -std=c11 -O2 -o <crate>/target/c/<name>.exe <crate>/target/c/<name>.c` |
| run | with `--run`, the executable is started and its exit status becomes `karat`'s |

`--emit c` stops after *write*. `--cc` (or `KARAT_CC`) overrides the compiler; the search order
is `cc`, `gcc`, `clang` on `PATH`. `--out` overrides the executable path. `--native` compiles
with `-O3 -march=native -fno-math-errno` instead of `-O2`, which produces a binary for the
machine that built it — off by default for that reason, and explained in § 9.

Exit codes: `0` built, `1` parse error or the C compiler rejected the output (a backend bug, and
the message says so and names the `.c` file), `3` the program uses a construct the backend
refuses (`E-0001` plus a `help:` line), `4` no crate / more than one crate.

On Windows the exe also depends on the toolchain that produced it: `C:\msys64\ucrt64\bin\cc.exe`
statically links the mingw runtime, so the resulting `.exe` runs without msys64 on `PATH`.

## 2. What is lowered

Types. `i8 i16 i32 i64 u8 u16 u32 u64 usize isize` → `int64_t` (one machine width, so the
semantics stay checked, § 3); `f32 f64` → `double`; `bool` → `bool`; `str` → `const char*`;
`()` → `void`; `struct S` → `struct S_S`; an array literal → `krt_arr { const void* p; int64_t n; }`.

An array is a type in three places, not one: `[T]` is a struct field, a parameter and a return
type, lowered to `krt_arr` in all three (`ty_text` in `cgen.rs` is the single decision point).
This is what stage 3 needs — a compiler that keeps its token stream in an array cannot pass it
around otherwise — and it was `E-0001 no layout` before `§ 7.3` existed. A literal array is
`krt_arr_lit(src, n, esz)`, which copies, so returning one from a function is not a dangling
pointer to a compound literal on the frame that just returned; `[v; n]` is expanded at parse time
into `n` copies of `v` (`n` must be an integer literal), and `zeros(n)` allocates n `i64` zeroes
on the heap. `[0; 98304]` would be a 768 KB object on the stack — the compiler's four tables are
`zeros`, and `fn_main`'s frame is why.

Items. `fn`, `impl` blocks (methods and associated functions), `struct`, `const`, `use`
(skipped — a flat namespace), attributes (skipped: they are `check`'s job, not a lowering
decision).

Statements. `let`, assignment and all compound assignments (`+= -= *= /= %=`), `if`/`else if`/
`else`, `while` (with `invariant`/`decreases` clauses parsed and ignored at run time — they are
`check`'s contract, and `prove`'s), `loop`, `for x in a..=b`, `for x in <array>`, `match`,
`return`, `break`, `continue`, a bare block, `unsafe(reason: "…") { … }` (a block, no runtime
meaning).

Expressions. literals, paths, calls, methods, fields, struct literals, array literals, `if` as
a value, `match` as a value, casts (`as u8` truncates like the interpreter), unary `- !`,
`&& ||`, all comparisons, `+ - * / %`, `& | ^ << >>`, string `+` (concat), and the macros
`println! print! eprintln! format! vec! assert! assert_eq! panic!`.

Methods the backend knows: `str` → `len to_string to_upper to_lower trim repeat contains
starts_with ends_with find replace parse join`; `i64` → `to_string abs`; `f64` → `to_string to_fixed abs
floor`; `bool` → `to_string`; arrays → `join len`. Builtins: `len abs min max sqrt sin cos tan
atan2 floor ceil round pow now_ms sleep_ms read_file write_file byte_at substr args arg cores
par_run gpu_run gpu_device zeros bytes set_byte write_bytes read_bytes exit thread_start thread_join`.

`read_file(path) -> str` reads a whole file and dies with a diagnostic if it cannot;
`write_file(path, s) -> i64` puts `s` at `path` and answers the byte count, or `0` when the path
cannot be written — the two halves of what a driver does with its output, and the reason a
failure here is a number rather than a trap: a compiler that cannot write `out.exe` has to say so
and decide, not die in a place with no handler (`§ 8.11`); `byte_at(s,
i) -> i64` is the byte at `i`, and `0` on a negative or past-the-end index; `substr(s, from, to)
-> str` is the bytes `[from, to)`, clamped to the string, added because a front end written in
Karat has to print the name it just found (`§ 7.1`); `args() -> [str]` is
the program's own arguments (`argv[1..]`, so `--` in `karat run`/`karat build --run` passes
everything after it through), and `arg(i) -> str` is one of them without indexing the array
(`""` past the end), which is what a program that wants a number on the command line needs while
`a[i]` is still refused. These exist because a lexer needs exactly them: bytes, a file, and a
path. `len(str)` counts **bytes**, in the interpreter and here, so an offset computed from `len`
indexes the same byte in both runtimes.

`par_run`, `gpu_run`, `cores` and `gpu_device` are § 9; `thread_start` and `thread_join` — a thread a program holds — are § 8.83.

**`bytes`**, the fifth type the `c` backend lowers (`01 § 19`): `bytes(n) -> bytes`,
`len(b)`, `byte_at(b, i)`, `set_byte(b, i, v)`, `write_bytes(path, b, n) -> i64`,
`read_bytes(path) -> bytes`. The C type is `typedef void* krt_bytes` and the object is
`[int64_t count][bytes]`, the pointer aimed at the count — the layout the direct backend uses for
every object. That is not a coincidence to be tidied later: it is why `len` and `byte_at` needed
no new code in `native.rs` (one word load and one byte load, the same instructions that serve a
`str`) and why `write_bytes` hands `fwrite`/`WriteFile` the same pointer with no copy. `len(x)`
dispatches on the argument's type in `call()` — array → `.n`, `bytes` → `krt_bytes_len`, `str` →
`strlen` — which is the same place the array form was already decided, and for the same reason:
the C differs, so the choice has to be made where a type is still known. `set_byte` past the end
prints the `E-0700` line and exits 70, the same message and status `a[i] = v` uses. `read_bytes`
exists because `read_file` returns a `krt_str`, which this engine measures with `strlen`: a file
containing a NUL comes back shorter, and a binary file always contains one.

`for` over an array is bounds-checked by construction: it iterates `0..n` off the `krt_arr`
header, so an empty array runs zero times instead of reading a null pointer.

## 3. Semantics the C carries

- **Integers are checked, unless the check is proved redundant.** `a + b` becomes
  `krt_add(a, b)`, which uses `__builtin_add_overflow` and calls
  `krt_fatal("integer overflow in `+`")` on overflow. Same for `-`, `*`; `/` and `%` check zero
  first. When range analysis (§ 8) can show that the operands and the result lie inside `i64`,
  the emitter writes the plain C operator instead and the check leaves the program: on
  `examples/cli-demo` that is 12 proved, 6 kept; on `bootstrap/lexer` 23 proved, 31 kept. The
  *semantics* do not change — a program that would have trapped still traps, because a proof
  is only accepted when it covers every input the interval domain admits. This is the
  interpreter's semantics, so `run` and `build` agree on every edge case, and it is why the
  backend's `-O2` output is not bit-for-bit C's `-O2` output (§ 5).
- **`str` is `const char*`.** No ownership, no small-string optimisation, no hidden allocation
  except where the operation must allocate (`+`, `repeat`, `format!`, `to_string`). A string
  that outlives its frame leaks; that is documented, not silently collected.
- **Format strings are compiled, not interpreted.** `println!("{:<12}{:>10}", a, b)` becomes a
  sequence of `fputs`, `krt_put_i64`, `krt_put_s` calls with the width, alignment and precision
  as constants. There is no varargs formatter and no run-time format parser in the output.
  `eprintln!` is the same sequence against `stderr` (`krt_put_*_f`), which was a bug until stage 3
  needed it: the first version sent the text to stdout and only the `\n` to stderr.
- **No `main` → no exe.** A crate with no `fn main()` is refused (`E-0001`), and a `main` whose
  return type is neither nothing nor `Exit` is refused too: `main() -> Exit` is the shape a crate
  that draws has, and the status it answers is the process status (`12 § 8.23`).

## 4. What is refused

Each refusal is `error[E-0001]: \`c\` backend: …` plus `help: docs/12 § 4 …`, exit 3. The
backend fails loudly instead of emitting something that compiles and means something else.

| refused | why it is refused rather than approximated |
|---|---|
| traits, generics | monomorphisation, and the backend has no type variables |
| a closure that captures a name, or one whose parameters and return are not annotated `i64`/`f64`/`bool`/`str`/`()` | a C function pointer is an address: it carries no environment, so a capture has nowhere to go, and it carries no inferred signature, so the parameter list has to be written down. The non-capturing, fully annotated shape **is** lowered (§ 8.116); the two others are refused by name |
| a store of a non-`i64` element, or a store inside a `gpu_run` kernel | `a[i] = v` on an `i64` array *is* lowered (§ 8.7). Another element type would need the buffer laid out per type, and the device has no bounds check to fall back on, so a device store must be proved and is refused when it is not (§ 9) |
| `App::size`, and a tuple anywhere else | a tuple has no layout here: it would need a struct per arity and `.0`/`.1` in the field rule (§ 8.8) |
| `asm!(…)` and unknown macros | there is no lowering, and guessing one is how a compiler lies |
| an expression whose type cannot be inferred | the emitted C must be types-first; guessing silently changes results |
| `?`, `try`, `resume` | effect handlers are `02 § 5`; not lowered |
| a recursive `gpu_run` kernel | OpenCL has no recursion, and a device program that recurses does not build (§ 9) |
| a chunk function that touches the runtime — `println!`, any other macro, a method such as `to_string`, `parse`, `len`, `now_ms`, allocation | the device has no stdio, clock or heap. The device keeps `abs`/`min`/`max` and the operators, and nothing else (§ 9). A method or macro that slipped through would emit a call the device compiler rejects, and a rejected device program is a *silent* CPU fallback — so it is refused at the call site instead |
| a chunk function whose signature is not `(i64, i64) -> i64`, or any struct type inside one | the kernel wrapper calls it with two `long`s and stores a `long`; the device translation unit carries no struct declarations, so a struct is an undeclared type there |

A refusal names the construct, not just the line, so a reader can tell the difference between
"not yet" and "never".

## 5. Measured

One box: Windows 11, x86-64, 4 threads, 8 GB. `cc` = mingw-w64 gcc 16.1 in
`C:\msys64\ucrt64\bin\`. Nine runs each; the range, and the median in parentheses.

**Same source, five toolchains** — a 100,000,000-iteration loop whose body is
`x = (x * 3) % 1000000007` plus an index increment. Chosen because it cannot be folded to a
closed form by any of these compilers, because every operation in it has a provable range, and
because the Karat, C and Rust sources are line-for-line the same arithmetic.

| | 100M-iteration loop | note |
|---|---|---|
| `karat build` (cc -O2), `0 check(s) kept` | 259–300 ms (268) | § 8 elided every overflow check in the loop |
| C, `gcc -O2` | 261–275 ms (269) | unchecked |
| C, `gcc -O2` + hand-written `__builtin_*_overflow` guards | 267–276 ms (270) | what Karat emitted before § 8, from the same source |
| Rust, `-O` | 321–339 ms (331) | unchecked |
| C, `gcc -O2 -ftrapv` | 301–334 ms (314) | C's own checked integers |

Read this honestly. On a loop where the checks can all be proved redundant, Karat's `-O2`
output **is** `-O2` C: 268 ms median against 269 ms, inside run-to-run noise, because the
emitted arithmetic is now the same arithmetic — the emitted body is literally
`x_2 = ((x_2 * 3LL) % 1000000007LL);`. The distance that remains on this shape is the one between `gcc`
and `rustc` (Rust 331 ms), not between Karat and C. A second session, 15 runs each after the
§ 8.6 changes, found the same thing with the sign flipped by noise: Karat 261–303 ms (272), C
261–292 ms (270) — a 2 ms difference on 270 ms, smaller than either spread. Two sessions
disagreeing about which side is 1% ahead is the measurement saying "this is the same program",
and the emitted loop above is why.

**The accumulation loop, and what the proof bought.** `acc += i` over 0..100,000,000 has no
closed form; it grew every iteration and, before the trip-count rule of § 8.3, ended at `TOP`
with its check kept, costing 48 ms against C's 36–48. With the loop's trip count proved, the
add is plain, gcc folds the loop, and all three languages finish in 0 ms:
`karat` 0 ms, `gcc -O2` 0 ms, `rustc -O` 0 ms. That is a 48 ms → 0 ms change bought by a
compile-time proof and nothing else; it also shows what the flip side of a kept check really is
— not a 3% tax, but the loss of every optimisation that needs "this arithmetic is defined".

**What is not claimed.** Recursion is not in this table. `fib(n)` compiled from Karat and
`fib(n)` written by hand in C are both `-O2` input to the same gcc, and gcc's inliner treats
the two source shapes so differently — 12× on `fib(42)`, in Karat's favour — that comparing
them would be a claim about brace placement, not about Karat. The loop above is the
measurement where the four sources really are the same program. **Karat does not beat `-O2` C,
C++, or Rust on peak speed, and no language with the same algorithm and the same optimiser
can.** What § 8 removes is the *reason* Karat used to be slower than C: the safety tax is now
paid once, in the proof, at compile time, instead of once per operation at run time.

**Toolchain cost** — the axis where the numbers are not close:

| | compile a 30-line program | from scratch | toolchain size |
|---|---|---|---|
| `karat build` | 0.44–0.67 s (0.054 s with `--emit c`) | same (no bootstrap) | `karat.exe` 839 KB, 0 dependencies |
| `gcc -O2` | 0.62 s | — | ~1 GB toolchain |
| `g++ -O2` | 0.75 s | — | same tree |
| `cargo build --release` | — | 3.5 s for a 12-line crate | ~1.4 GB toolchain |

`karat build`'s wall time is `cc`'s wall time plus ~50 ms; the tool itself has nothing to
bootstrap and no dependency graph to resolve.

**Equivalence.** `karat build examples/cli-demo && examples/cli-demo/target/c/cli-demo.exe`
prints the same 32 lines as `karat run examples/cli-demo`, byte for byte, except the three
timing numbers inside the text (`fib(25)` = 0 ms native vs 289 ms interpreted; the 5M loop =
0 ms vs 950 ms). Output equality is the regression test the backend is held to; the timings are
what change.

Binary sizes: `cli-demo.exe` 265 KB, plain C 138 KB, C++ 255 KB, Rust 120 KB. A Karat exe is the
size of a C++ one, not a C one, because it carries the checked-arithmetic runtime (still used by
the operations § 8 could not prove) and a formatter.

## 6. Known limits of this backend

1. Every integer is `int64_t`; `u64` values above `i64::MAX` cannot be represented, and widths
   narrower than 64 bits are range-checked only by explicit `as` casts.
2. `match` lowers to an `if`/`else if` chain, not a jump table. Fine for tens of arms, wrong for
   thousands; a `switch` lowering belongs in the same change as `match` on enums.
3. Strings leak. There is no arena, and `krt_str_concat` calls `malloc` per concatenation.
   `#[no_alloc]` is a `check` claim, not yet a backend constraint.
4. The runtime is a string constant inside `cgen.rs`; it is compiled into every exe, which is
   why a hello-world is 260 KB. Deduplicating it is a link-time concern the toolchain does not
   have yet.
5. `karat build` reads contracts as *optimisation assumptions*, not as obligations. `req` and
   `invariant` are parsed and may be used to narrow an interval (§ 8); `ens` and `decreases` are
   still dropped. `check` does not verify them and `prove` still reports `inventory`, so a
   contract that is false makes the emitted program wrong rather than rejected — the trust
   boundary is stated in § 8.4 and is the reason this is a documented assumption and not a
   hidden one.
6. The range analysis is per function, flow-sensitive, and does not run across calls: a value
   returned by another function is `TOP` unless the callee's `ens` says otherwise (it cannot,
   today). Loops need an explicit `invariant` to keep a useful interval; without one the body
   is analysed with everything the body assigns widened to `TOP`, and the checks stay.
7. A side effect inside a `println!` argument interleaves differently in the two runtimes. In
   `run` the prefix is written first, so `println!("shadow {}", f())` where `f` prints yields
   `shadow inner 5`; compiled, the argument is evaluated first, so the same line yields
   `inner 5` then `shadow 1`. Both are defensible; they are not the same, and only the
   `cli-demo` shape (no side effects in argument position) is claimed byte-identical.
8. A `gpu_run` kernel is emitted unchecked and unproved (§ 9). Every check `12 § 8` removed from
   the host program is *absent* on the device, where there is no trap to keep. A kernel whose
   arithmetic overflows wraps there and wraps differently from the interpreter.
9. `par_run` and `gpu_run` return the sum of the chunk results, so a per-chunk `%` inside `work`
   makes the parallel answer a different number from the sequential one. That is arithmetic, not
   a defect: the reduction is `i64` addition and the chunk function is the program's own.
10. The thread count comes from `cores()`, never from a constant, and a thread the OS refuses has
    its slice run inline by the calling thread — a failed `CreateThread` costs parallelism, not
    correctness. A chunk count whose bound array cannot be expressed (`16 * chunks` bytes) is
    refused at run time instead of being truncated; there is no other ceiling. On the device the
    full chunk count is launched as one grid first, and a grid the driver refuses is retried at
    `CL_DEVICE_MAX_WORK_ITEM_SIZES` with the kernel's stride covering the rest.

## 7. Stages 0, 1, 2 and 3 of self-hosting: a lexer, two grammars, and the compiler

`bootstrap/lexer/src/main.krt` (385 lines) is the first compiler stage that is Karat source
rather than Rust. `karat build bootstrap/lexer` turns it into `bootstrap/lexer/target/c/lexer.exe`
(283 KB), and that executable reads a `.krt` file and prints the same census `karat tokens`
prints:

```
$ bootstrap/lexer/target/c/lexer.exe examples/gui-demo/src/main.krt
tokens  1300  idents  429  ints  170  floats  7  strings  15  punct  679
examples/gui-demo/src/main.krt: 113 line(s), lexed in 1 ms
```

**The gate is a differential test, not a smoke test.** `pwsh bootstrap/diff.ps1` builds the
crate, runs both front ends over every `.krt` file under `examples/`, `vendor/` and `bootstrap/`,
and requires the two census lines to be equal — 28 files, 41,576 tokens, 0 mismatches. If the
Karat lexer and the Rust lexer ever disagree, that script exits 1 and names the file.

| source | tokens | idents | ints | floats | strings | punct |
|---|---:|---:|---:|---:|---:|---:|
| `bootstrap/lexer/src/main.krt` | 2,015 | 770 | 164 | 0 | 9 | 1,072 |
| `examples/cli-demo/src/main.krt` | 735 | 262 | 38 | 1 | 39 | 395 |
| `examples/gpu-kernel/src/main.krt` | 391 | 167 | 6 | 5 | 0 | 213 |
| `examples/gui-app/src/main.krt` | 383 | 142 | 34 | 2 | 3 | 202 |
| `examples/gui-demo/src/main.krt` | 1,300 | 429 | 170 | 7 | 15 | 679 |
| `examples/hello-os/src/main.krt` | 538 | 218 | 10 | 0 | 9 | 301 |
| `examples/net-service/src/main.krt` | 422 | 169 | 10 | 0 | 1 | 242 |
| `vendor/core/src/lib.krt` | 141 | 63 | 1 | 0 | 0 | 77 |
| `vendor/net/src/lib.krt` | 288 | 123 | 0 | 0 | 3 | 162 |
| `vendor/ui/src/lib.krt` | 320 | 155 | 5 | 0 | 0 | 160 |

Cost: `karat build` on this crate is ~0.7 s (C emitted and linked), the lex itself is 1 ms for a
113-line file, and a cold process start plus read plus lex plus print is ~47 ms per run in a
200-run loop (`karat tokens`, which additionally parses, is ~109 ms per run in the same loop —
most of that difference is process start, not lexical work).

**Three findings the diff produced, each now a language fact rather than a lexer quirk.**

1. `'` is punctuation. The Rust front end has no `Char` token, so `'x'` is three tokens; the
   first version of this lexer read a char literal and was 20 tokens off on `cli-demo`. The
   language has no char literal, both lexers agree, and `01` is the place that would change if
   one is ever added.
2. `len(str)` is bytes, in both runtimes. It was characters in the interpreter and `strlen` in
   C; a `───` string literal made the two lexers disagree by one punctuation mark.
3. A type suffix belongs to the literal on every radix: `0xff5f57u32` is one token, and the
   binary/hex/octal paths were returning before the suffix loop ran. Found by bisecting
   `gui-app` line by line against `karat tokens`.

### 7.1 Stage 1: the item census, and the gate that compares two parsers

`bootstrap/lexer/src/shape.krt` (490 lines, same crate, merged by `Manifest::sources`) is the
second stage: it turns bytes into the *item census* a front end has after parsing — one line per
top-level item, `kind name line`, in source order, where `kind` is one of `fn`, `struct`, `impl`,
`const`.

```
$ karat shape bootstrap/lexer/src/main.krt      # the Rust front end's census
fn is_space 23
fn is_digit 27
struct Census 51
impl Census 60
fn self_test 292
fn main 334
items 10
$ bootstrap/lexer/target/c/lexer.exe --shape bootstrap/lexer/src/main.krt   # same ten lines
```

`pwsh bootstrap/shape.ps1` is the gate: it builds the crate with `karat build`, runs both front
ends over the same 28 files, and requires the two censuses to be equal line for line — **304
items across 28 files, 0 mismatches**, with 1 declaration form (`enum`/`trait`/`extern`/
`macro_rules!`) counted outside the census because neither side lowers it yet. A disagreement
prints the file, the first differing line, and both versions of it.

Both sides implement the same grammar, and the shapes that make that non-trivial are the ones
the diff exercised: `req { .. }`/`ens { .. }` clauses come *before* a function body, so the body
is the first `{` that is not a clause; `impl<'a> Foo` names its type, not its lifetime;
`>>` counts as two closers so `Vec<Vec<T>>` cannot leave a depth at one; attributes nest and are
not items. Item bodies are skipped by brace balance, not parsed — this is an item census, not a
check.

Two language facts came out of writing it, both now in the toolchain:

1. **`substr(s, from, to)`** — byte offsets, clamped, `01 § 14`. A front end that reports a name
   needs the bytes it saw, and there was no way to get them: `byte_at` reads one byte and
   `split` needs a separator. It is the one builtin added *for* self-hosting rather than for a
   demo (`§ 2`).
2. **`len(str)` really is bytes now.** The interpreter counted characters while the `c` backend
   used `strlen`, which the lexer diff had already flagged (`§ 7`, finding 2). Stage 1 could not
   be made to agree on a file containing `—` until the interpreter was fixed rather than the
   test.

### 7.2 Stage 2: the statement grammar, and the census that proves two parsers walked one tree

`bootstrap/lexer/src/census.krt` (751 lines) walks the *statements* inside every function body
and prints what the Rust AST walk produces, per function:

```
fn route 142 11 0 5 0 0 0 0 5 0 1 5
```

— `fn name line stmts lets ifs whiles fors loops matches returns blocks assigns exprs`, then
`stmts <total>` for the file. `karat census <file>` is the Rust side; `pwsh
bootstrap/census.ps1` is the gate: **28 files, 260 functions, 3,234 statements counted the same
way, 0 mismatches**, with `bootstrap/lexer`'s own three stages counted as three more functions
than stage 1 could see.

Why counts and not an AST dump: the language cannot *hold* a tree — no `enum`, no arrays of
structs in the `c` backend (`§ 4`, `§ 6`) — but it can walk one. Two parsers that agree on the
class-by-class statement census of every function in every file in the repository have walked
the same tree; a disagreement names the function and the class that moved.

The grammar this stage has to get right, all of it exercised by the diff:

- **`else` is a statement in this AST.** `else if` is one more `Stmt::If`; `else { .. }` is a
  `Stmt::Block`, so the block *is* a statement and its contents are separate ones. A census
  that counts `else` branches as part of the `if` is off by one per branch.
- **A `match` arm's block is not a statement.** Its inner statements are. `else { }` is the
  other way round, and both are counted the way the tree is shaped rather than the way the
  source reads.
- **`while c invariant { .. } decreases { .. } { .. }`** puts a brace before the body. The head
  scan therefore stops for a clause keyword, and `clauses()` consumes each `keyword { .. }`
  pair. Stopping only at `{` reads the `invariant` as the body.
- **A contract clause precedes a function's body** — `fn f() -> T req { .. } ens { .. } { .. }` —
  so the same rule applies one level up, which is how the first version of this stage counted
  every function with an `ens` as a one-statement body.
- **A parameter named `req` is not a `req` clause.** `if req.bad != 0 { .. }` broke the stage
  until the head scan looked at the *next* token: a clause keyword is one followed by a brace
  (`peek_p("{")`). This is the kind of bug a differential test finds and a smoke test does not.
- **`a[i] = v` is a statement and `a[i] == v` is an expression**, and the lexer makes `==` one
  token, so a bare `=`/`+=`/… at depth 0 is exactly the `Stmt::Assign` / `Stmt::Expr` line.

Expressions are not descended into, on either side: a closure body, an `if` in expression
position, a `match` inside a `let` are one expression each. That is where stage 2 stops, and it
is stated in both files rather than implied.

**What this does not prove.** Until stage 3 (§ 7.3) none of these three stages compiled anything:
they walked a tree and printed a census. A census can be right about a grammar whose lowering is
wrong. Stage 3 is the answer to that, and it is a compiler that emits C — not a counter.

### 7.3 Stage 3: `karatc`, a Karat compiler written in Karat, and the fixpoint gate

`bootstrap/karatc/src/main.krt` (2,419 lines, 89 functions, 44 `inventory` goals, 0 errors and 0
warnings under `--deny-warnings`) reads one `.krt` file and prints C on stdout. It is a whole
front end and a whole emitter: lexer, three passes over the token stream (declarations, prototypes,
bodies), a Pratt expression parser with the precedence table, a type inference pass over its own
node kinds, lvalue emission, format-string lowering, and the C naming scheme (`fn_<name>`,
`m_S_<Type>_<name>`, `struct S_<Type>`, `C_<const>`). It is written in the subset the `c`
backend lowers (`§ 8.8`), so the Rust toolchain can compile it — and it can compile itself. Since v0.26 the
direct backend can compile it too: `karat native bootstrap/karatc` builds this compiler with no C
compiler in the chain (141,824 bytes), and the `karatc` it produces with `karatn` writes byte for
byte the C this section describes (`§ 8.11`).

The state it keeps lives in four `[i64]` arrays created by `main` and passed by value to every
function: tokens (4 words each), nodes (4 words each), a `S` state array of counters and five
symbol tables, and the format-argument stack. There is no global mutable state in the language, so
this is the shape a compiler has here: arrays whose `p` is shared, so a callee's `T[i] = v` is
visible to its caller, with every write bounds-checked by `§ 8.7`'s second obligation (154 checks
kept, 56 assumed, 0 proved — a compiler's indices are not provable from its own text, and the
counter says so rather than the prose).

`bootstrap/karatc/krt_runtime.h` (937 lines) is not a copy of the runtime: it is what
`karat build --emit-runtime FILE` prints, so the C that `karatc` emits and the C that `karat build`
emits share one runtime text, and the gate below fails if the checked-in header has drifted.

**The gate is a fixpoint, not an output comparison.** `pwsh bootstrap/selfhost.ps1`:

1. `karat build --emit-runtime` and hash the result against the checked-in `krt_runtime.h`;
2. `karat build bootstrap/karatc` → stage 1, a `karatc` binary produced by the Rust backend;
3. stage 1 compiles `bootstrap/karatc/src/main.krt` → `stage1.c` (90,734 bytes, exit 0, empty
   stderr — the compiler has no diagnostics on its own source);
4. `cc -std=c11 -O2` → stage 2, and stage 2 compiles the same source → `stage2.c`;
5. **`stage2.c` must equal `stage1.c` byte for byte.** Then the compiler compiled by itself
   produces, from the same input, the same compiler it was built from: a fixpoint. That is the
   definition of self-hosting, and it is checkable without trusting either binary's prose;
6. stage 2 compiles every `bootstrap/karatc/tests/*.krt`, `cc` builds each, and the output must
   equal the `.expected` file beside it — four programs today: arithmetic and format strings
   (`sum 42 / negative -7 / float 1.5`), constants and an array store (`false / 7`), a struct, a
   method and a field (`len2 25 / n 4`), and a loop that writes and reads an array
   (`sum 140`).

Measured on the dev box, one run: `krt_runtime.h` 31,483 bytes and unchanged; stage 1 343,159
bytes; `stage1.c` 93,804 bytes; stage 2 312,937 bytes; `stage2.c` identical
(`89F32D65D06A7EDA…`); **4/4 test programs agree with their `.expected`**. The whole gate takes
~9 s, of which ~5 s is two `cc` runs over 94 KB of C.

**What it does not cover, stated as a list rather than a hope.** `karatc` compiles the subset it is
written in: `i64`/`f64`/`bool`/`str`, arrays of `i64` (read, write, `zeros`), structs and methods,
`const`, `if`/`else`, `while` with clauses, `for x in a`, `return`, assignments and compound
assignments, calls, methods, fields, casts, the operators of `§ 2`, and the format macros. It does
not compile `match`, closures, traits, generics, `impl Trait for Type`, `enum`, or the `ui`
module — it refuses them with a line number instead of emitting something wrong, which is the same
rule the Rust backend follows. Neither the trivia (`//!` doc comments, `///`) nor the contracts
(`req`/`ens`/`invariant` clauses) reach the C: they are scanned and dropped, because a contract is
`check`'s business, not an emitter's.

**What the fixpoint does and does not say.** It says the two compilers agree on one input — the
compiler's own source — and that agreement is exact, not statistical. It does not say `karatc` is
correct: a compiler can be consistently wrong, and a fixed point would survive it. What stops that
is the second half of the gate (each `tests/*.krt` is a program whose output was written down
before the tool ran, `§ 00`'s rule 9) and `karat check`, which type-checks the compiler's own source
with the Rust front end on every run. `karatc` is also itself compiled by the Rust backend at step
2, so a construct that `karatc` emits but the Rust backend would refuse cannot hide: the artifact
stage 2 links would not exist.


## 8. Proving the overflow away instead of checking for it

Karat's integers are checked (§ 3), and the expensive way to keep that promise is to test every
operation at run time. This section is the cheap way: **walk the tightrope precisely instead of
pausing to check whether you are still on it.** If the compiler can *prove* that an operation's
result fits in `i64` for every input the program can supply, the operation is emitted as plain
C — `a + b`, `a * b` — and there is nothing left to test. If it cannot, the check stays. Both
outcomes are correct; only one of them costs cycles, so the design goal is to make the second
outcome rare, and to make the first outcome *sound*, never merely plausible.

### 8.1 The domain

Intervals over `i128`, so that a transfer function can compute `lo + hi` of two `i64` values
without itself overflowing: `struct Rg { lo: i128, hi: i128 }`. `Rg::TOP` is
`[i64::MIN, i64::MAX]` — the entire representable range — and it means *nothing is known*.

`TOP` is deliberately **not** a proof that a value fits: it fits by definition, and that is
exactly the trap. `fits_i64` returns false for `TOP`, which is the difference between eliding a
check and deleting one. (The first version of this code got that wrong, and a probe that
doubled `9_000_000_000_000_000_000` wrapped silently instead of trapping. It is now the third
line of `fits_i64`.)

Transfer functions, all total and all widening to `TOP` on overflow rather than panicking:

| operation | result interval |
|---|---|
| `a + b` | `[a.lo + b.lo, a.hi + b.hi]`, then `clamp` |
| `a - b` | `[a.lo - b.hi, a.hi - b.lo]`, then `clamp` |
| `a * b` | the min/max of the four corner products, then `clamp` |
| `a / c` (`c` a known non-zero constant) | truncating division of the two endpoints, exact: it is monotone for `c > 0` and antitone for `c < 0`, so no widening is needed |
| `a % c` (`c > 0`) | `[-m, m]` with `m = min(|a|, c - 1)` — a residue cannot exceed its dividend |
| `x as uN` / `x as iN` | the operand intersected with the target's range |
| `min(a, b)`, `max(a, b)`, `len(s) >= 0`, `abs(a)` | the obvious, with `abs` widened for `MIN` |
| `x << n`, `x >> n` | `TOP` — and that is not a loss: a shift is defined as wrapping, so it never needs a check and is emitted exactly (`§ 8.6`, item 5) |
| `x & y` (`y >= 0`) | `[0, y.hi]` — a mask clears every bit above its top bit, so `x & 0x7FFFFFFF` is in `[0, 0x7FFFFFFF]` whatever `x` is. This is the rule that makes the round *after* a mask provable, and it is why `examples/accel`'s three mask rounds cost 1 kept check instead of 5 |
| `x & y` (no non-negative side) | `TOP` — and emitted as a plain C operator, because bitwise arithmetic cannot overflow |
| anything else — a call, an index, `parse_i64` | `TOP` |

### 8.2 The environment and the assume rules

The analysis carries one map, `env: name → Rg`, keyed by **source** name (the emitter renames
locals to `x_6`, and the analysis must not have to know that). A block records the names it
declared and restores the outer intervals when it ends, so `{ let x = 5; }` cannot leak a bound
onto an outer `x` — that shape has its own probe, and shadowing is where a naive analysis
produces a wrong program rather than a slow one.

`assume(cond, truth, env)` narrows the environment it is *given* by the condition, and it is the
only place a branch teaches the analysis anything. The operands are read in that same
environment: `y < n` is narrowed with the `n` of the candidate state, never with the emitter's
current `n`. (Reading the emitter's map here was a real bug — a stale `[5, 5]` for `n` could
justify `y <= 4` in a state where `n` was `[0, 1000]` — and the audit of § 8.6 is what found it.)

- `a < b`, `a <= b`, `a > b`, `a >= b`, `a == b`, `a != b` on tracked locals or constants;
- `c1 && c2` applies both with `truth`, and with `!truth` applies the disjunction of the two
  negations (held as `join`, so it only ever loses precision);
- `!c` flips; anything else changes nothing.

A refinement that comes out *empty* is not a refinement: `meet` widens to `TOP`, so the
narrowing paths use a local intersection that **keeps what was known** instead. An empty
intersection means the branch cannot happen, not that the name is unbounded, and answering
`TOP` there throws away a sound bound and keeps a check in every loop that exits by failing its
own test.

`if`/`else` are analysed as two branches from `assume(true)` and `assume(false)` of the
condition, and the merge is `join_env`: per-name union of intervals, `TOP` when a name exists on
one side only. Union is the correct merge — it is what makes the analysis sound in the presence
of a path that did not run. `match` merges the same way, arm by arm; a plain assignment rebinds
the written name to the interval of its right-hand side; and a write the walk cannot follow —
`x.f = …`, `a[i] = …`, anything whose base is not a plain local — widens the name it is rooted
at to `TOP`. Every one of those three rules is a place where the first implementation was
silently *stale* instead, and every one of them is now a probe in `tests/proofs.ps1`.

### 8.3 Loops: widening, narrowing, and the trip count

A `while` body's entry state cannot be computed from the test alone, so:

1. assume the test true and every `invariant { … }` expression true (this is the *only* use
   karat makes of a contract, and § 8.4 is honest about what that costs);
2. analyse the body without emitting, then re-enter with the join of the entry state and the
   body's exit state — twelve rounds of this fixed point, `join` only, so the sequence is
   monotone;
3. at round six, widen: a name whose upper bound moved gets `i64::MAX` as its upper bound and
   keeps its lower one (and symmetrically for a lower bound that moved). Widening **the side
   that moved** instead of both is what leaves a counter's floor intact, and the floor is what
   the trip count needs;
4. **narrow**: from the widened state, run up to eight more rounds of
   `e' = e ∩ F(e)` (the body transfer, then the test's own assumption). `F` is monotone, so an
   intersection with one more round of an invariant is still an invariant — this is the textbook
   descending iteration, and it is what recovers a bound the widening gave up on.
   `x = (x * 3) % 1000000007` grows by 3× per round and loses its ceiling at round six; one
   descending round gets `|x| ≤ 1000000006` back from the residue rule alone, which is the
   difference between `krt_mul` and `*` in the emitted loop;
5. emit the body under that state, and emit the code after the loop under the test *false*;
6. if the body contains `break`, `continue` or `return`, every name the body assigns is widened
   to `TOP` on the way out — a path that skips the test has not earned the test's conclusion.

**The trip-count rule.** A fixed point of the body can never bound an accumulator: `acc += i`
grows every round, so it ends at `TOP` however many rounds are run. The trip count can. If the
body contains a counter `c` that

- is written exactly once, at a place the iteration always reaches (`c = c + k` or `c += k` for a
  positive constant `k`), and
- has a finite interval `[lo, hi]` at the loop head, and the body has no `continue` that belongs
  to this loop (a `continue` can skip the increment, and then the head can be visited more times
  than the interval allows),

then the head is visited at most `n = (hi - lo) / k + 1` times. With that, an accumulator `a`
written once per iteration as `a = a + e`, where `e` reads nothing the body writes except the
counters, satisfies

  `a ∈ [a₀.lo + n·e.lo, a₀.hi + n·e.hi]`  (each side only when it moves — `e.lo < 0`, `e.hi > 0`)

with `a₀` the value at loop entry, and `n·e` computed in `i128` with `checked_mul`: an
overflowing product means *no bound*, not a wrapped one. `break` and `return` are fine — they
only cut the trip count short. `i = i + 1` inside the loop does **not** make `i` its own
accumulator; counters are excluded, or the rule would be circular.

The consequence is a rule a Karat programmer can rely on: **a loop that should be check-free
keeps a useful interval through the back edge by itself.** `i = i + 1` under `i < n` no longer
needs an `invariant` to stay finite; `acc += i` needs no invariant to be bounded either. What an
`invariant` still buys is the relational fact the interval domain cannot discover on its own —
`0 <= i && i <= n` on a body that also writes `i` in ways the test does not describe.

```
$ KARAT_RG_TRACE=1 karat build examples/cli-demo --emit c
rg head: [("acc", Rg { lo: 0, hi: 24999955000008 }), ("i", Rg { lo: 0, hi: 4999999 }), …]
```

`acc`'s ceiling is `5,000,000 × 4,999,999`: the trip count times the largest addend, which is
exactly the bound that lets the 100M iteration of § 5 collapse.

`KARAT_RG_TRACE=1` prints the invariant the analysis settled on at each loop head. It is the only
window into the proof, and it exists so that a claim in this section can be checked against the
compiler's actual answer instead of being taken on faith.

`for x in a..=b` needs none of this: the induction variable is set to `[lo(a), hi(b)]` at the top
of the body, and the bounds are evaluated once, which is why `for` loops in the examples are
uniformly check-free.

### 8.4 The one decision point
Every integer operation funnels through `fn int_op(&mut self, op, ra, rb, l, r)` — binary
operators and compound assignments alike. It computes the result interval; if that interval
`fits_i64`, it returns the plain C operator and increments `proved`; otherwise it returns the
`krt_*` call and increments `kept`. `/` and `%` have two extra obligations: the divisor's
interval must exclude `0`, and the pair `(i64::MIN, -1)` must be impossible. Only then does the
plain operator appear.

`karat build` and `karat build --emit c` report the tally:

```
arithmetic: 12 op(s) proved in range, 6 check(s) kept · index: 0 proved, 0 kept, 0 assumed
(docs/12 § 8, § 8.7)
```

The `index` half is § 8.7's tally, and it appears on every build because a build that proves no
bounds should say so rather than stay silent.

The number is a receipt: it says how much of the program's safety moved from run time to compile
time, per program, and it moves when the analysis or the source changes. Current receipts:
`examples/cli-demo` 12 proved / 6 kept · 0 index, `bootstrap/lexer` 23 / 31 · 0 index, `examples/index` 1 / 7 · 5 index proved / 1 kept / 1 assumed, the § 5 loop 4 / 0, the
§ 5 accumulation loop 6 / 1, `examples/accel` 10 / 1 (the one kept check is the sum accumulator,
which grows with the chunk bounds; the device copy of the same function has no checks at all —
§ 9).

**What is trusted.** `req` and `invariant` are taken as true. Neither `check` nor `build` proves
them, so a *false* contract makes the emitted program wrong — this is the trust boundary of the
optimisation, and it is the same boundary `prove` already lives inside. The alternative, running
the prover on every build, is the right end state and is not this milestone. Until then: a
contract in Karat is an assertion that the compiler may *use*, not one it has *checked*, and the
programmer who writes a false one gets a faster wrong program rather than a diagnostic.

### 8.5 What it does not do

Interprocedural. `fib(n - 1)` returns `TOP`. No path-sensitivity beyond what `assume` encodes,
no relational facts (`i < n` is not remembered as a relation, only as two bounds), no `ens` as a
postcondition, no `assert` as a narrowing point, and no proof across `break` beyond dropping to
`TOP`. Each of those is a place where a later pass can raise `proved` without touching
`int_op`, because the emitter's contract — *emit the plain operator only when `fits_i64` holds*
— is the only thing that has to stay true.

### 8.6 How this was checked: the fourth gate

Not by reading the diff, and not by trusting the analysis to audit itself. Section 8 is checked
by `pwsh tests/proofs.ps1 [-Fuzz 60] [-Seed 20261220]`, a fourth repository gate that holds the
analysis to a second opinion:

**A. Every crate the backend accepts, rebuilt with `-ftrapv`.** `gcc -O2 -ftrapv` traps on every
signed overflow, including the ones this analysis claimed away. So the emitted C of
`examples/cli-demo` and `bootstrap/lexer` is compiled that way and run: if a single elided check
was load-bearing, the process dies where the shipped binary would have wrapped. The output is
also diffed against `karat run`, timings normalised, and the lexer is put through the § 7 census
under `-ftrapv` as well — 11 files, 0 mismatches. (UBSan would be the sharper tool; this
mingw-w64 has no `libubsan`, so `-ftrapv` is the available witness. Division is not covered by
it, which is why § C exists.)

**B. Random programs, interpreted and compiled.** 60 generated programs, four of five of them
started at magnitudes one step from the `i64` edge (`4611686018427387904`,
`-9223372036854775807`, `3037000499`, …), in eight shapes: plain assignment, `if`/`else`,
`while` with an invariant, `for`, `(v*k) % m`, a shadowed block, a `while` left by `break`, and a
narrowing `as u8` / `as i32`. The rule is: both runtimes print the same thing, or both fail.
"Interpreter said overflow, binary said a number" is exactly the bug this catches.

**C. Named shapes.** Thirty-eight cases, one per rule the analysis claims, each declared `trap`
or `agree`: seven trap cases (`9e18+9e18`, `4e9*4e9`, zero divisor twice, a doubling loop under an
invariant, a doubling loop driven by a parameter inside a function, and an add that overflows
only on its second write); eight edge values (`MAX-1+1` allowed and one
more step not, `MIN/-1`, `(-2^62)*2`, a negative divisor, `MIN % -1`, two narrowing casts);
eight shapes (`if`/`else` join, block shadowing, `break`, `for`, invariant, tight bound, nested
loops, `continue`); seven for the trip-count rule of § 8.3 — the two that must be proved (`s += i`
up and down) and the five places the rule must refuse (a huge addend, an addend that reads
something the body writes, a counter written twice, `s = s + s`, a start one step from `MAX`);
five for the operators `-ftrapv` cannot watch (`1 << 63`, `1 << 70`, `-8 >> 65`, `-MIN`,
`abs(MIN)`, which wrap in both runtimes and are undefined in C); and three for the mask rule of
§ 8.1 — arithmetic after `a & 1023` must agree, `& -1` must **not** be proved (it is a no-op, and
`keep + keep` on `MAX` has to trap), and a 32-bit mask must keep the result inside 32 bits.
Every case is also rebuilt with `-ftrapv`: if that traps where the shipped binary printed a
number, the case fails.

**The gate has caught five real miscompiles, all of them silent:**

1. a plain `x = …` never rebound the analysed name, so every interval downstream was stale.
   `v = 9e18; v = v + v;` was "proved" from `v`'s old bound and wrapped silently;
2. `match` leaked the interval of its last arm into the environment after the `match`, so an arm
   that widened a name left a stale narrow bound behind it;
3. `krt_div` / `krt_rem` checked only for a zero divisor. `i64::MIN / -1` is the one quotient
   `i64` cannot hold, gcc lowers `a / -1` to a negation, and it wrapped instead of trapping —
   a *runtime* bug, not an analysis bug, found because C's own `-ftrapv` build trapped there;
4. `assume` read the emitter's current environment instead of the candidate one it was refining
   (§ 8.2), which let a stale operand justify a bound in a state where that operand was wider;
5. `<<` was emitted raw. § 2 says a shift masks its count to 63 (it is `wrapping_shl`), and C
   says a shift whose count or result is out of range is *undefined* — so `1 << 70` printed `0`
   from the binary and `64` from `karat run`, and no sanitizer covers shifts, which is why this
   one was invisible to A and B until C named it. It is now `((int64_t)((uint64_t)a << (b & 63)))`;
   unary `-` and `abs` got the same treatment (`0 - (uint64_t)x`), because `-INT64_MIN` was
   equally undefined and only agreed with the interpreter by accident.

Each one is now a named case in § C, and each one would have shipped a program that printed a
wrong number instead of trapping. That is the argument for the gate: the analysis is 1,000 lines
of monotone maps, every rule in it is plausible, and plausibility is not a proof. Current state:
**137 comparisons, 0 failures** at `-Fuzz 60` (117 at `-Fuzz 40`), plus the other three gates unchanged (`check examples vendor
--deny-warnings` 11 crates / 0 warnings; `tests/run.ps1` 6 fixtures; `bootstrap/diff.ps1` 12
files / 7,296 tokens / 0 mismatches).

What the gate does *not* prove: that every elided check is safe on paths no test exercised. It
proves that on the paths it *did* exercise — every line of two real crates, 60 random programs
built from the shapes that break analysers, the six accelerator shapes, four index reads and three index writes — an independent opinion agrees
with ours. The undecided residue is stated in § 8.5.

### 8.7 Index bounds: the second obligation

Overflow is not the only check a compiler can prove away. `a[i]` is the other one, and in Rust
it is the one you actually pay for: every slice access is a branch until the optimiser can rule
it out. This backend discharges it the same way it discharges `+` — one decision point, a proof
where there is one, a branch where there is not, and a count printed either way.

**What is lowered.** `a[i]` where `a` is a fixed array of `i64`. The array is `krt_arr
{ const void* p; int64_t n; }`, built from a literal, and its length is *static*: the language
has no growable array in this backend, so nothing can change `n` after the `let`. Reading is
`krt_get_i64(a, i)` — one branch, and a message that names both numbers:

```
error[E-0700]: index 3 is out of bounds for length 3
```

Writing is `a[i] = v`, and it is the *same* decision on the other side: a plain store when
`0 <= i < n` is proved, `krt_set_i64(a, i, v)` when it is not, with the same code, the same
sentence and the same exit status 70. A store changes an element and never the length, so it does
not disturb the premise the proof rests on — which is why the array is writable and `n` is not.
`a[i] += v` is a read at the same decision point followed by a write at it.

The one thing the representation does not give is an lvalue in C: `p` is `const void*`, so a
store is emitted as a statement (`(*((int64_t*)(uintptr_t)(a).p + (i))) = v;`) rather than as
something `=` can be applied to by the host emitter. The buffer itself is *not* const — the
literal is an ordinary `(int64_t[]){…}` object — so casting the constness off at the one place
that writes is defined behaviour, not a lie told to the compiler.

**The cast goes on the pointer, not on the sum.** `p` has type `const void*`, and arithmetic on
a `void*` in GCC is byte arithmetic (a GNU extension, absent from C11). So `(*(int64_t*)(a).p +
(i))` — cast the *result*, which is what stage 3's first emitter did — addresses byte `i` of the
array and reads an unaligned `int64_t` across it. It compiled, and it was wrong: on the compiler's
own source it wrote `S[0]` where it meant `S[3]`, and the symptom was every token index past 200
turning into garbage. The form above casts first and adds second, so the scaling is by
`sizeof(int64_t)`. Recorded here because the compiler that emits C has to know this about C, and
because a fixpoint gate would not have caught it — both `karatc` stages would have been equally
wrong, and only the test programs with a `.expected` line caught it.

**What the analysis proves.** `0 <= i < len`, in the same interval domain as § 8.1. The length
is known in two shapes only: an array literal, and a binding whose initialiser was one
(`let ys = xs` carries it; `let ys = f()` does not). The length map is keyed by the *declared* C
name, so a shadowed binding cannot inherit its neighbour's length, and an assignment to the
name drops the entry — a rebind the walk cannot follow is a length it will not claim.

The canonical case therefore works with no new theory at all: `for i in 0..len(xs) { xs[i] }`
knows `i ∈ [0, len)`, which is the trip count § 8.3 already computes, and `len(xs)` on a known
array is a constant. `examples/index` sums one array three ways and prints the receipt:

```
arithmetic: 1 op(s) proved in range, 7 check(s) kept · index: 5 proved, 1 kept, 1 assumed
```

**The assume half.** When the lower bound is proved and the upper bound is not — the common
case for an index that came from anywhere but a counted loop — the check stays, but the fact
that was established does not get thrown away:

```c
(krt_assume((i) >= 0), krt_get_i64(t, i))
```

`krt_assume(c)` is `((c) ? (void)0 : (__builtin_unreachable(), (void)0))`. It is the one place
this backend hands a proof to gcc's optimiser instead of consuming it, and it is why § 8.4's
tally has a third column: a proof the optimiser cannot see is a proof that buys nothing. The
risk is stated there and it is unchanged — the fact being asserted is one the analysis
established, and the analysis trusts `req`.

**Why the length cannot move.** A bounds proof is only as good as the premise that `len` did not
change between the proof and the access. In this backend the premise is structural rather than
proven: `n` is written once at construction, and the three operations that would move it — `.push`,
`.pop`, `.clear` — are lowered *as statements that revoke the proof* rather than as expressions
inside one (`§ 8.21`, `§ 8.110`). After any of them the length fact on that array is gone and the
next `a[i]` is a checked read again, which is why `examples/physics` reports `index: 0 proved, 29
kept, 1 assumed` where `examples/index`, which never grows or shrinks, reports `5 proved`. Note the
asymmetry and why it is the right one: writing `a[i]` does not touch `n` and is free of the
reread; moving `n` costs exactly one revocation, and that is the price of `push`/`pop`/`clear` being
available at all.

What that rule is *not*: a borrow checker. A real one would let the proof survive a mutable
borrow, because it could say "this slice is exclusively yours until the loop ends"; with no
aliasing model, the honest move is to keep the *length* out of the language surface of the emitted
backend and refuse the rest. When a length-mutating API enters the subset, the index proof has to
become conditional on a borrow fact first, and this section is where that argument gets written.

**Checked by.** `tests/proofs.ps1` section D, which asserts on the *emitted C* rather than on
output, because "it printed 36" cannot tell a plain load from a checked one: a proved access must
contain no `krt_get_i64`, a kept access must contain one, a kept access with a proved lower bound
must contain `krt_assume`, a proved store must contain no `krt_set_i64`, and an out-of-range index
— read or written — must exit `70` in both engines with `E-0700` on stderr: the same code, the
same sentence, the same status, because a harness that reads `$?` must not be able to tell which
engine it ran (`11 § 3`, `08 § Bands`). Plus the whole `examples/index` crate, rebuilt under
`-ftrapv` and diffed against `karat run` by section A like every other crate.

### 8.8 What the compiler still cannot do, and why each one is a line not a promise

The question "is the compiler as strong as the interpreter" deserves a list rather than a claim.
What is left, all refused **by name with a file and a line**, none of them silently approximated:

| `karat run` accepts | `karat build` says | what it would take |
|---|---|---|
| a closure that captures a name | a closure that captures `n` has no lowering in the `c` backend: a closure value there is a function pointer, so it captures nothing | an environment struct per closure type and an indirect-call ABI that passes it — § 8.23 does the `on_draw` half with file-scope slots, which is enough because there is exactly one callback and it lives as long as the process |
| a closure as a parameter or return type of a named function, in a struct field, an array element, or with an unannotated parameter | cannot infer the type of this closure: annotate `x`'s type | a function type written in a signature (fn(i64) -> i64), a layout for it in a field or an array, and a signature inferred from the uses — three front-end questions, not one lowering. The shape that needs none of them is lowered (§ 8.116) |
| `App::size` (a tuple) | `` `App::size` answers a tuple, which the c backend has no layout for `` | a struct for every tuple arity and `.0`/`.1` in the field rule — the front end already needs a tuple *expression* before the backend can be asked |
| `{}` on an `App` or a `Canvas` | `` `{}` on an `App`: this runtime type is a handle, and a handle has no rendering in the `c` backend; `karat run` prints it as a `<…>` form `` | nothing a rendering could be added to: `App` is `krt_app*` and `Canvas` is `krt_canvas*`, so the value is an address, and a crate that holds one is a `ui` crate this backend refuses before it reaches the slot (`§ 8.23`). `Color` and `Rect` **are** values and print since v1.32 (`§ 8.113`) |
| `asm!`, effect handlers, the OS and socket half of `vendor/core` and `vendor/net` | one line each (`§ 4`) | an assembler, a runtime for effects, and syscall bodies — none of them is a compiler question |
| `__th0`/`__th1` — a thread a program starts and joins | `error[E-0001]: cannot infer the type of __th0()`, and `runtime: unknown function __th0` from the evaluator | a thread is a second stack and neither engine has one; the direct backend's half is `§ 8.77`, and what is still missing on both sides is a per-thread arena before a thread that allocates may exist. What changed in v1.05 is the pair a *program* can name: `thread_start`/`thread_join` are lowered by `karat run` and `karat build` and refused by `karatc` and `karatn` (§ 8.83), so this row is now about the private two only |
| `tcp_listen`, `tcp_listen6`, `tcp_connect`, `tcp_connect6`, `tcp_accept`, `tcp_read`, `tcp_write`, `tcp_close` | ``direct backend: the call `tcp_listen(..)` is not in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C``, exit 3 | the direct backend writes PE32+ with three kernel32 imports and no loader of its own; a socket would mean naming `ws2_32.dll` in the import table and calling `WSAStartup` before anything else, which is a second DLL with its own initialisation order (`§ 8.71` did exactly that for one DLL, and the reason it worked is that the CLI, not an initialisation, decided when to call it). `karat build` lowers all eight — `§ 8.81` |

Everything else in `01`'s executable subset is lowered: `i64`/`f64`/`bool`/`str` values, arrays of
any element type the backend has a layout for — `i64`, `f64`, `bool`, `str`, a struct — read,
written, allocated with `zeros`, grown with `push`, **shrunk with `pop` and `clear` since v1.30**
(`§ 8.110`, including the decision that an empty `pop` is the index obligation), **edited in the
middle with `insert` and `remove` since v1.31** (`§ 8.112`), **a `Color` and a `Rect` as values —
computed without a window, held in a struct, printed — since v1.32** (`§ 8.113`), **`str.ends_with`,
`find` and `replace` since v1.33** (`§ 8.115`), **a closure written where it is used — non-capturing,
every parameter and the return annotated — since v1.34** (`§ 8.116`), in a field, in a'
parameter, in a return type,
`&T`/`&mut T` parameters with the borrow the emitter adds at each call site (§ 8.20), `str.split`
(§ 8.22), structs, field read and write, `if`/`match`/`while`/`loop`/`for`, `break`,
`continue`, `return`, recursion, methods on structs, `req`/`ens`/`invariant`, and every builtin in
`11 § 4` — including `rand`, which was missing until the audit that produced this section (it now
shares the evaluator's xorshift64\* and constant seed, so the same program prints the same four
numbers from both engines, which is what makes it fuzzable).

Verification is differential, not assertional: section A rebuilds each crate with `gcc -ftrapv`
and compares the binary against `karat run`, and section D asserts on the emitted C. A feature that
one engine accepts and the other refuses turns a gate red in the same run — which is how the two
gaps above stayed visible, and how `rand` and the array store stopped being gaps. The sixth gate
(`bootstrap/selfhost.ps1`, § 7.3) is the same idea one level up: the compiler this section
describes compiles a compiler, and the two agree byte for byte.

### 8.9 The direct backend: bytes, not C

`karat native` exists because of a question the `c` backend cannot answer: *what does Karat
compile to, when the thing doing the compiling is Karat?* `karat build` answers it one level
removed — the real code generator is `gcc`, and the honest description of `cgen.rs` is "a
front end that emits a program in a language whose back end someone else wrote and someone
else proved". That is a good way to ship a compiler. It is a poor way to know what a compiler
is, and it is no way at all to self-host, because self-hosting through C means shipping a C
compiler with the compiler.

So: AST → x86-64 → PE32+, with `tools/karat/src/native.rs` as the whole of it — the encoder,
the code generator, the image writer, and a runtime made of instructions rather than of C
functions. No `cc`, no assembler, no linker, no object files, no libc. The image calls three
kernel32 imports (`GetStdHandle`, `WriteFile`, `ExitProcess`) and nothing else.

**Measured** (this machine, `--release`, 24 fixtures in `tests/native`):

| | |
|---|---|
| images | 3,584 B … 205,312 B; 319,488 B for all twenty-four |
| runtime | emitted per routine: a program pays only for `rt_str`/`rt_read_file`/`rt_zeros`/`rt_arg`/`rt_write_bytes` that it reaches, plus one copy of the bounds trap (`err_bounds`) however many indexed accesses it has, so `hello` carries one writer and a number printer and nothing else |
| imports | 3 (`GetStdHandle`, `WriteFile`, `ExitProcess`) … 8, added on first use |
| encode + write | 0.1 … 0.3 ms per crate; parse 0.2 … 0.6 ms (30.3 ms to parse and 13.8 ms to encode `bootstrap/karatc`, 117 functions) |

For scale: the same `hello` through `karat build` and `cc` is 93,804 B of C and a 343,159 B
executable. The direct backend is two orders of magnitude smaller because it carries no libc,
no unwind tables, no debug sections — and, correspondingly, has none of them.

What that size and that directness cost in speed, what has been done about it, and what the
remaining gap to a C compiler is made of, is `§ 10`. It is the half of this backend that no
fixture can check: every fixture here asks whether the answer is right, and none of them asks
how long it took.

**What it lowers** — the third column is the answer, and it is a column, not a claim:

| construct | `karat run` | `karat native` |
|---|---|---|
| `i64` `+ - * / %`, `& \| ^ << >>`, unary `-`, `!` | yes | yes, with `& 63` on the shift count and arithmetic `>>` |
| comparisons, `&&`, `\|\|` (short-circuit) | yes | yes |
| `let`, assignment, `+= -= *= /= %= &= \|= ^=` | yes | yes |
| `if`/`else` (statement and value), `return` | yes | yes |
| `while` (+ `invariant`/`decreases`), `loop`, `for` over `a..b` and `a..=b`, `break`, `continue` | yes | yes; the two proof clauses are parsed and ignored, exactly as `karat run` ignores them |
| functions, recursion, any number of parameters | yes | yes; the fifth and later go on the stack — the caller writes `[rsp+32+8(i-4)]`, the callee reads `[rbp+48+8(i-4)]`: the 8-byte return address, the 32-byte shadow space, the pushed `rbp` |
| `print!`/`println!`/`eprintln!` with `{}`, literal or `const` format string, `{{`/`}}` | yes | yes |
| `str` values: literals, parameters, returns, `==`/`!=` by content, `+` on two of them, `{}` of any of them | yes | yes; `rt_cat` allocates one object whose length word is the sum and copies both bodies, which is also the operator that made `bootstrap/karatc` buildable again once it read a unit (`src = src + one`, § 8.24) |
| `[i64]`: `zeros(n)`, `a[i]`, `a[i] = v`, `a[i] op= v` for all five operators, as a parameter and a return type | yes | yes; the compound form reads through the same bounds check as `a[i]`, applies `rt_add`/`rt_sub`/`rt_mul`/`rt_div`/`rt_rem`, and stores through `rt_store`, so an index off the end traps before anything is written |
| `len(x)` for a `str`, a `[i64]` or a `bytes`, the same question spelled `.len()`, `byte_at` with its `0` outside the string | yes | yes; one load of the length word in front of the data, and the receiver's *declared* type is what makes that word a length, so `.len()` on an `i64` is refused at the call site rather than compiled into a read of whatever the number was (§ 8.62) |
| `read_file(path)` | yes | yes, through `CreateFileA`/`ReadFile` on a `VirtualAlloc` buffer |
| `read_stdin()` | yes | yes, `GetStdHandle(-10)` + `ReadFile`, one megabyte and a short read is the length |
| `write_file(path, s)`, the byte count or `0` | yes | yes, `CreateFileA`/`WriteFile`/`CloseHandle`; a path that will not open is `0`, not a trap |
| `arg(i)` | yes | yes, a quote-aware split of `GetCommandLineA`; `arg(0)` is the first argument a user typed, not the program's path |
| `exit(code)`, the process status, both streams flushed | yes | yes, `ExitProcess` with the caller's value in `rcx`; nothing is buffered in this engine, so "printed before it exited" means the same thing in all three |
| `bytes(n)`, `len(b)`, `byte_at(b, i)`, `set_byte(b, i, v)` | yes | yes; `rt_bytes_new` allocates, `rt_set_byte` traps off the end with `E-0700`, and `len`/`byte_at` are the same instructions they are for a `str` because the layout is the same (`docs/01 § 19`) |
| `write_bytes(path, b, n)`, `read_bytes(path)` | yes | yes; `CreateFileA`/`WriteFile`/`CloseHandle` and the `rt_read_file` object read as a buffer. The first is what lets a Karat program put a 200 KB image on the disk with no shell in the chain |
| `substr(s, a, b)`, both ends clamped, a copy | yes | yes |
| `write_byte(b)`, the low eight bits, one raw byte to stdout | yes | yes; `rt_write` with a length of one. It is the only way a program can produce bytes that are not UTF-8, and it is what a code generator writes an image with (`07` Pass 36) |
| integer overflow, division by zero, `MIN / -1` | trap, exit 1 | same text, same status |
| an index outside a table | trap, exit 70, `E-0700` | same text, same status |
| `f64`, arrays of anything but `i64`, literals with `[1, 2]`, `push`/`pop`, structs, methods other than `.len()`, closures, `match`, `format!`, width/precision | yes | refused by name (`E-0001` + `docs/12 § 8.8`) — and the refusal names the method (``the method `push` ``) rather than calling every method "a method call", which is what it said until v0.82 (§ 8.62) |
| `ui`, `asm!` | yes | refused by name |
| `rand`, `cores`, `par_run`, `gpu_run` | yes | refused by name (a runtime library, not a construct) |
| `thread_start`, `thread_join` | yes | refused by name: ``direct backend: the call `thread_start(..)` is not in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C``, exit 3. The image starts `par_run`'s threads itself and carries `CreateThread` in its import table (§ 8.79), so this is a lowering not yet written rather than one the image cannot express — `karat build` lowers both (§ 8.83) |
| `tcp_listen`, `tcp_listen6`, `tcp_connect`, `tcp_connect6`, `tcp_accept`, `tcp_read`, `tcp_write`, `tcp_close` | yes | refused by name, with the file and the line and a pointer to this section (§ 8.81): a socket in this engine would be a second import DLL and its start-up order, not a convention |

Two decisions inside that table are worth stating rather than leaving to be discovered:

1. **The exit status is `karat run`'s, not C's.** `fn main() -> i64 { 7 }` exits 0 from both
   `karat run` and `karat native`; `karat build` keeps C's `int main` rule and exits 7. The
   direct backend follows the interpreter because the two engines a reader can compare are the
   interpreter and the machine code (`tests/native.ps1` compares exactly those). That the C
   path differs is an older divergence, recorded here rather than fixed in passing; `n07-exit`
   is the fixture that will notice when it is fixed.
2. **A trap is a message and an exit status, not a signal.** ``error: runtime: integer overflow
   in `+` `` is `WriteFile`'d to stderr and followed by `ExitProcess(1)`, because that is what
   `karat run` does. The wording is copied from `interp.rs` on purpose: a backend with its own
   dialect of error messages is a second language.

**Four things about PE that cost a day, in case they cost someone else an hour.** Every one of
them presented identically — `CreateProcess` answered 193, *"not a valid application for this
OS platform"* — and only `objdump -p` plus bisection told them apart:

| symptom | cause |
|---|---|
| 193, imports unresolvable at load | the import thunk had bit 63 set. By name a thunk is a bare RVA; bit 63 means "import by ordinal", so the loader went looking for `kernel32.dll`'s ordinal 0x218E |
| 193 | `IMAGE_FILE_RELOCS_STRIPPED` written into `DllCharacteristics` instead of the COFF `Characteristics` — a reserved bit there, and the loader refuses the image |
| 193 | a `.bss` section with `VirtualSize == 0` (nothing lives there: every local and temporary is in the frame). Deleted, not resized — an empty section is a lie about the image |
| 193 | the IAT inside a read-only `.rdata`. The loader *writes* resolved addresses into the IAT, so the section holding it must be `MEM_READ\|MEM_WRITE`. `karat native` puts strings, import tables and IAT in one writable `.rdata` and says so here |

### 8.10 A compiler written in Karat: `bootstrap/karatn`

`bootstrap/karatn` is a compiler for a small language, written in Karat, emitting x86-64 and a
PE32+ image with no C in the path. It is the first program in this repository that writes machine
code from inside the language, and the point of it is the second bootstrap: once it accepts the
language it is written in, the Rust backend is no longer on the critical path.

The language it accepts today is stated exactly, because a compiler that "roughly" parses is not
reviewable:

```
program := "fn" "main" "(" ")" block
block   := "{" (print | println)* "}"
print   := ("print" | "println") "!" "(" string ")" ";"
```

Three constraints shaped the implementation, and all three are properties of the dialect rather
than choices:

1. **No globals, no structs.** The compiler's state is one `[i64]` array (`S`) passed to every
   function: code length, string and fixup counts, the scan position, then tables of string
   bodies and fixups at fixed slots inside the same array (`S_STR = 64`, `S_FIX = 1024`).
   Registers get names only in the comments. The image under construction is a second one,
   `M: bytes`, and it is why `bytes` exists (`§ 8.11`, `01 § 19`).
2. **Four parameters, because a call has four registers.** A function that needs a fifth packs it:
   `pack(a, b) = a * 16777216 + b` carries a source range in one word.
3. **No `write_file` for an image.** The image used to leave through `write_byte`, one byte at a
   time; it now leaves through `write_bytes(path, M, total)`, which is the same image with one
   `WriteFile` behind it. `karatn src out.exe` is the whole interface, and
   `karatn src > out.exe` still works because the pipe form is the fallback when no second
   argument is given.

The image it emits is fixed in shape: header `0x400`, `.text` at RVA `0x1000`, `.rdata` at
`0x1000 + align(code, 0x1000)`, one import descriptor for `kernel32.dll`, string objects
`[u64 len][bytes][NUL][pad]`, and RIP displacements
patched as `target − (0x1000 + site + 4)`. The descriptor's thunks are added on first use, in a
fixed order: `GetStdHandle`, `WriteFile` and `ExitProcess` for a program that prints, then
`VirtualAlloc`, `ReadFile`, `CreateFileA`, `CloseHandle` and `GetCommandLineA` as the program
asks for memory, for the pipe, for a file or for its own arguments. `bootstrap/karatn.ps1` is the
gate: build, compile the fixtures, check each image is PE32+ with `.text` at `0x1000` and the
console subsystem, run them, compare bytes, and refuse source it cannot parse. **29/29.**

Four more PE facts, from `07` Pass 36, that cost a day the same way the earlier four did — each
of them produced one of two symptoms, and neither symptom names the field:

| symptom | cause |
|---|---|
| loader refuses the file (`objdump`: *file format not recognized*) | `Machine` written as `0x8674` instead of `0x8664` |
| crash at exactly `ImageBase`, `rbp = 0`, `rax = ImageBase` | `AddressOfEntryPoint` written as `0` instead of the RVA `0x1000`, so execution began in the DOS header |
| `STATUS_DLL_NOT_FOUND` (`0xC0000135`) | hint/name entries chained instead of placed at fixed offsets: `GetStdHandle` is twelve letters, so the DLL name landed one byte early and the loader looked for `ernel32.dll` |
| prints part of its output, exits `0` | a frame of 32 bytes with locals at `[rbp-8]`/`[rbp-16]` — the shadow space belongs to the callee, which zeroed them on the first call. The frame must be larger than 32 bytes, or the locals must live above it |

The last row is the one to remember: it is the only bug in this repository that produced a
*successful* run with *wrong* output and no diagnostic. `tests/native.ps1` cannot see it, because
it is not a code generation mistake in the backend — it is a calling-convention mistake in a
program the backend compiled, which is exactly the class of bug a self-hosted compiler will meet
every day.

There is no `.reloc`, so the image must load at its preferred base (`0x140000000`); every
reference in the code is `rip`-relative and every pointer in the data is written by the loader,
so there is nothing to relocate. That is a real constraint, not an oversight: a relocation
table that nothing tests is worse than a fixed base that always works.

**A `str` is one word, and that is a design decision, not an accident.** In `.rdata` a string is
`[u64 length][bytes…][NUL][pad]`, and a `str` value is the address of that object — the same shape
a `[i64]` has. Three things fall out of it: `len(s)` is one load, `byte_at(s, i)` is one load with
a bounds test that answers `0` outside the string exactly where the interpreter does, and passing
or returning a `str` needs no copying, no ownership rule and no signature convention beyond "one
register, like any other value". The NUL after the bytes costs one byte per literal and is what
lets the same object be handed to `CreateFileA`.

**A `[i64]` is `[u64 length][words…]`** from `VirtualAlloc`, so it is zeroed by the OS and never
freed. `a[i]` reads `arr + 8 + 8*i` after comparing `i` against the length word, and `a[i] = v`
does the same check before the store; an index outside the table prints
``error[E-0700]: index 3 is out of bounds for length 3`` and exits 70, which is `karat run`'s
message and status byte for byte (`n16-bounds` is the fixture that holds it there). Bounds checks
are not optional here the way they are in C: a `[i64]` in this backend sits next to other heap
objects with nothing between them, so an unchecked store would corrupt the compiler's own tables.

**What self-hosting would still need.** This section is a backend, not a bootstrap. To compile
`native.rs` itself — a compiler with string formatting, hash maps, vectors, enums and error types
— the direct backend would still need owned `str` with concatenation, `Vec`-like growth, struct
field layout with alignment, enums with payloads, methods, generics or monomorphisation of the
map, and a `Result`-shaped error path. The subset above is chosen the other way round: it is
exactly what a compiler written **in the subset** needs to read its own source, so the next stage
of the bootstrap (`bootstrap/karatn`, `§ 7.4`) is written to it rather than the backend being
grown to fit a Rust program's shape. The honest statement is: **Karat compiles itself through C
byte-for-byte (§ 7.3), and it compiles a program-shaped subset to machine code directly — the
Karat-written compiler for that subset is a third claim, and it is what makes the first claim
stop being necessary.**

**The gate** is `tests/native.ps1`: for every crate under `tests/native` it builds with
`karat native`, runs the binary, runs `karat run`, and compares **three** things — interpreter
stdout/stderr/status, machine-code stdout/stderr/status, and the reviewed expectation in
`tests/native/expected/<name>.{out,err,exit}`. All three, because any two can agree by sharing
a mistake: the interpreter and the backend are separate code, and the expectation is what stops
a shared misreading of the language from passing both. It is the eighth gate; it prints one row
per fixture with the image size, which is also how the table above was measured.

### 8.11 The fixpoint: `karatn` compiles `karatn`

A compiler that compiles a subset is a curiosity until it compiles itself. Measured on
2026-12-21, on the development laptop, with no C compiler in the chain:

```
karat native bootstrap/karatn                    -> 262,656 B, 148 fn, 258,993 B of x86-64, 77 strings
karatn        src/main.krt s1.exe                -> 315,904 B, stderr empty, exit 0
s1.exe        src/main.krt s2.exe                -> 315,904 B, stderr empty, exit 0
s1.exe        src/main.krt s3.exe                -> 315,904 B, written by itself, no shell
s1.exe == s2.exe == s3.exe == karat build karatn -> byte for byte, all 315,904
```

The source is 4,847 lines of Karat, written in the subset the compiler accepts, and the three
stage binaries are the same file — the third one written by `karatn` itself, through
`write_bytes`, with no shell anywhere in the chain (`01 § 19`). `bootstrap/karatn.ps1` is the gate: it builds stage 0 with
`karat native` **and again with `karat build`** (C, then `cc`), requires that both builds of the
compiler write the *same* image for the same source, takes the fixpoint, then compiles **eight**
fixtures and requires that stage 0, stage 1 and stage 2 produce the *same image* for each —
`empty` 3,072 B, `strings` 3,584 B, `expr` 3,584 B, `control` 4,608 B, `memory` 4,096 B,
`shapes` 5,120 B, `bool` 6,144 B, `consts` 5,120 B — that every image is PE32+ with `.text` at `0x1000`, that each runs and prints
exactly the bytes written down in the script, and that two pieces of bad source are refused at
both stages. A further fixture, `stdin-echo`, is then compiled and run with five bytes on the
pipe (`a\nbc\n`) and must print `len 5` and `newlines 2` — the fixpoint rests on `karatn` reading
its own source from stdin, and that is the same mechanism seen from the generated side. A further
one, `args-file`, is run with two arguments (`data.txt`, `two words`) and must print
`a0 data.txt` / `a1 two words` / `len 14` / `missing 0`: the driver path, seen from the generated
side, including the quote-aware split and the empty answer for a path that names nothing.
**52/52.** The expectations were taken from `karat run` first, so the gate is "the
three engines agree" rather than "the bytes are whatever we emitted".

**The two-backend check is not ceremony.** Before it existed, `karat build bootstrap/karatn`
produced a compiler that wrote `empty.krt`'s image as 2,049 bytes instead of 2,048, and the
image's `.text` had a `0x0D` before every `0x0A` — the C runtime's `write_byte` used `fputc` on
`stdout`, and on Windows a text-mode stream inserts a carriage return before every newline. The
fixpoint held perfectly in the native chain throughout, because the native backend writes with
`WriteFile` and never translated anything: a fixpoint is a statement about *one* compiler
reproducing itself, and it cannot see a backend that corrupts the bytes on the way out. What
caught it was compiling the same compiler twice, with two backends, and comparing the images.
`main` now calls `krt_binary_stdout()` and both builds write 198,656 bytes, identical. The
general lesson is in `§ 8.6`'s shape: a deleted check is only safe if something independent says
so, and a fixpoint is only interesting if the bytes it fixes are the bytes another path also
produces.

Four bugs stood between 8.10 and that table, and all four were found the same way — plant an
`eprintln!` in the compiler's own source, rebuild with `karat native`, run the same input, and see
which line was the last to print. The subset is too small for a debugger to be worth the trouble;
a print statement is a one-line change and it survives into the image.

| bug | symptom | what it was |
|---|---|---|
| the index scale | a constant index worked, a named one read the wrong word | `index_read` emitted `[base + index*1 + 8]` for a `[i64]`: the scale byte was `0x10` for both `str` (1-byte elements) and `[i64]` (8-byte). `0xD0` when the array is wide, `0x10` when it is a string; the store path the same |
| `return` from `main` | the process hung with no output and 0% CPU | `return` in `main` emitted `leave; ret`, i.e. returned into the PE entry stub. This box's sandbox injects a DLL into new processes and blocks inside it on that path. `S_INMAIN` is set by `parse_fn`, and `main`'s `return` now emits `xor ecx,ecx; call ExitProcess(0)` |
| `a[0]` as a tail expression | `check 44` on `a[0] & 255` | statement dispatch treated any `[` as the start of `a[i] = v`. `index_store_at` now walks the brackets and requires a single `=` after them — `==` is not one |
| a shadowed `let` | a block's own variable read the outer one's slot | `sym_find` scanned forward, so the *first* declaration of a name won. It scans from newest to oldest now, which is what a scope does |

Two of those are the reason the fixpoint is worth having: bug 1 is silent (wrong data), and bug 3
is a parse-level mistake that only appears once the language being compiled uses array indexing in
expression position — which the compiler's own source does, and the six fixtures did not until
`shapes` was written to. A bootstrap catches the class of bug that a test suite written by the same
author does not.

A fifth defect belongs on that list even though it is not in `karatn`: the source declared
`const S_CONST` and `const S_CAP` twice, which `karat check` accepted and C rejected with two
`C_S_CONST` definitions. It is why `karat build bootstrap/karatn` had never been tried, and trying
that is what produced the two-backend check above — and, through it, the CRLF bug in the `c`
runtime. A build path nobody has taken is a build path with an unknown number of bugs in it.

**The compiler writes its own file.** Until `01 § 19` gave the language a mutable byte buffer,
`karatn` could only put an image on stdout and let a shell redirect it, and that was not a
lowering gap — it was a gap in the language. `[i64]` is eight bytes per byte and cannot be handed
to `WriteFile`; `str` is a `krt_str` the `c` engine measures with `strlen` and appends to with
`memcpy` from a NUL-terminated source, so a 200 KB image full of `0x00` cannot travel through one.
`bytes` closes it: `bytes(n)`, `set_byte`, `len`, `byte_at`, `write_bytes`, `read_bytes` in all
three engines, and `M = zeros(2097152)` became `M = bytes(2097152)` in `karatn`'s `main`, with the
fourteen `M[i] = v` in `wtext`/`wstr`/`h8`/`h16`/`h32`/`h64`/`build` becoming `set_byte(M, i, v)`.
The image is then one `write_bytes(out, M, total)` and the shell is gone:
`karatn src\main.krt out.exe` writes 246,272 bytes, and the compiler built from *that* file writes
the same 246,272 bytes again. `bootstrap/karatn.ps1` checks both forms and compares them with the
pipe: **35/35**. The image was 182,784 bytes before that batch of lowerings and grew to 198,656
because the six new routines are emitted unconditionally, not on first use — the same trade the
descriptor makes, taken once because a compiler that writes its own output is the point of the
stage — and to 246,272 in v0.26, for the reason `§ 8.11` gives below: a frame that can hold stack
parameters is wider for every function, and this compiler has 129 of them.

Three bugs came with those lowerings, and all three are worth naming because each one is a class:

| symptom | cause |
|---|---|
| `stage 1` printed nothing and exited `-1073741795` (`SIGILL`); `gdb` put `rip` on `ff ff ff` inside `.text` | `mov r, [rbp+disp]` was encoded with `mod=01` — a one-byte displacement — while the frame slot was 128 bytes or more away. The three bytes that should have been the displacement were decoded as the next instruction. `mov_load_r` uses `133 + (r&7)*8` (`mod=10`), and the lesson is that a ModRM byte has no error path: it either addresses the right word or it executes whatever follows |
| the emitted `n <= len` test never fired | it was written with a `CC_LE` that does not exist in the encoder; the form the code has is `x_cmp(S, C, R_9, R_8)` with `CC_GE`, `len >= n` |
| `bytes(0)` returned a pointer to nothing and `set_byte` on it crashed | `rt_bytes_new` computed `n + 16` in `RAX` while `VirtualAlloc` reads `RDX`, so every allocation asked for zero bytes. Only `bytes(0)` reached it — with `n > 0` the `n + 16` line happened to leave something in `RDX`. The fixture tests an empty buffer because of this bug |

`karatn` also needs one label id per `mark`, and the first version wrote the second new label as
`LBL_SB_IN + 1`, which is `LBL_WB_NOK`: one `mark` overwrote the other's address and the branch
went to the wrong body. A table of ids is a table; arithmetic on it is not.
**A status is part of the interface.** Until `exit(code)` existed, `karatn` could refuse a program
and still exit 0: `make` would have read a failed compilation as a success that produced no file,
and `bootstrap/karatn.ps1` could only check "wrote no image", not "said no". The builtin is one
`mov rcx, rax` and one `ExitProcess`, and it turned three silent successes into three statuses:
**65** (data error) for source it cannot parse and for source with no `main`, **73** (cannot
create) for a path the image cannot be written to, and 0 only when an image was written and
verified. The gate asserts the first and the third, at stage 0 and at stage 1, because a status
that is not checked is a status that drifts.
**The trap says what it is.** Until v0.27 `karatn`'s images refused an index off the end with a
status and no words: `set_byte` called `ExitProcess(70)` and printed nothing, and `a[i] = v` did not
check at all, so a store past the end wrote into whatever followed the object. This section named
that as a deviation and called it one a program that read both would notice. It is gone.

The message is not a constant in the compiler. `karatn` has no string it can hand to a program —
its literals index the *source it is reading* — so the trap routine builds the line in its own frame
at run time: three literal stretches assembled byte by byte (`error[E-0700]: index `, ` is out of
bounds for length `, a newline) and two calls to the same decimal printer `{}` uses, one `WriteFile`
per stretch, `GetStdHandle(-12)` for the stream. The words are the interpreter's, the status is 70,
and the gate runs one program three ways — `karat run`, an image from stage 0, an image from stage 1
— and asserts that all three print `error[E-0700]: index 3 is out of bounds for length 3` and exit
70, then does it again for `set_byte`.

Two details were earned rather than designed. The check is one routine called with `rcx` = index
and `rdx` = length, compared as *unsigned* (`jb`), so a negative index fails the same test a
too-large one does and no store site needs a second pair of labels. The trap routine opens with its
own `and rsp, -16`, because it is entered by `call` from a store and by `jmp` from the check, and
those two arrive at different alignments.
The third was a bug the new caller exposed: the number printer had always loaded the stream from
`rax` while its comment said `rdx`, and nobody noticed because every existing caller held the same
handle in both registers. The trap printer is the first caller that does not — its digits went to a
wild handle, which one engine survived as a blank line and the other did not survive at all.

**Reads are checked too, and `byte_at` is the one read that is not.** `a[i]` is lowered as the
same test as a store — index in `rcx`, length word in `rdx`, unsigned `jb`, the same `E-0700`
routine — so a read off the end refuses in karatn exactly as it refuses in `karat run` and in
`karat native`, which both always checked it. `byte_at` stays total, because `docs/01 § 19` makes
it total on a `bytes` *and* on a `str`: a byte outside the buffer is 0, on both ends, which is what
lets a scanner look for the end of its data without testing first. That is not an exception carved
for convenience — it is the one place where the language deliberately answers a question instead of
refusing it, and the compiler is the program that most needs it: this file's own parser ends every
loop on `byte_at(src, len(src)) == 0`.

Which is also why the read check was the last thing to land, and what it cost: enabling it meant
the parser could no longer rely on reading one byte past its data, so the emitted reader had to
learn the difference between the two forms instead of emitting the same load for both. The gate
holds both halves — a read at 3 of a `zeros(3)` prints `error[E-0700]: index 3 is out of bounds for
length 3` and exits 70 from the interpreter and from an image, after printing the line before it,
and `byte_at("abc", 0)`, `(…, 3)` and `(…, -2)` print `97 0 0` from the interpreter and from an
image. 39/39.

**`+` is two operators, and an image now knows which one it has.** A one-line probe — `let s = a +
b;` with two string variables — printed from the interpreter and died in an access violation from
an image `karatn` wrote. The backend had one `+`: `add rax, rdx`. On two objects that adds two
pointers, and the "length" of the result is an address, so the first `{}` that tried to write it
handed `WriteFile` a garbage count. Every program that assembles a path or a message out of more
than one piece of text went through that instruction.

The fix is one routine (`LBL_CAT`, `8 + n1 + n2 + 1` bytes from `VirtualAlloc`, count word, both
ranges copied in order) and one decision in `expr_sum`: the left side's kind is read once from the
text of the chain, each right operand is asked the same question, and two strings meet through `+`
as a concatenation while everything else stays arithmetic. Nothing new had to be tracked to make
that decision — `sym_str` already holds one word per variable, because `{}` has to know whether to
call the number printer or the string writer. What the compiler lacked was not a type system, it
was using the one bit it had at the second place that needed it. Gate: `"ka" + "rat"`, a
three-term chain, an empty string, and `arg(0) + "/" + arg(1)` print from stage 0, stage 1 and the
interpreter the same two lines, word for word. 41/41.

**`==` is the same routine's business.** `a == b` on two strings compared the two pointers, so the
same text spelled twice answered `false` in an image and `true` in the interpreter. `LBL_SEQ` asks
the length words first and then walks the bytes, `!=` flips the answer, and `expr_cmp` decides with
the same operand question `expr_sum` uses. Doing that made the second half of the bug visible:
`expr_is_str` was answering two different questions with one word — *is this operand a string?*
and *is this whole expression a string?* — and `println!("{}", a == b)` needed the second, not the
first. The two are now two functions: the operators ask the operand question, `{}` asks the
whole-expression one, and that one also looks at the operator that follows the identifier. Gate:
four comparisons folded into the number `1101` print from stage 0, stage 1 and the interpreter.

**A kind, not a yes/no — and a table that had been lying across function boundaries.** `s[i]` on a
`str` is one byte as a string of length 1, and an index off either end is `E-0700` and status 70. The
direct backend used to read eight bytes there, which is right for an element of a `[i64]` and wrong
for a byte of a string. The branch that fixes it is 24 bytes — park the index in `r9`, `call
LBL_ICHK` with the index where a store puts it, `call LBL_SUBSTR` on `[rdx, rdx+1)` — but it has to
ask *first* whether the object is a `[i64]` or a `str`, and that question has one word per variable to
answer it. Shipping the branch exposed the answer as wrong: stage 0 compiled `bootstrap/karatc` to
168,448 B and the product trapped at run time with `index 5776 is out of bounds for length 5776`.

The compiler says which read it was, if the read is refused instead of lowered. With `S[S_ERR] = 45`
it answered `cannot parse near byte 13779`, `bootstrap/karatc/src/main.krt:490`, where the object is
the *array* parameter `S`:

```
fn struct_index(src: str, S: [i64], name: str) -> i64 {
    let n = S[S_NSTRUCT];          // kind word for slot 1 says "str"
```

A function's symbols start at slot 0 (`S[S_NSYM] = 0` at the top of each definition), but the kind
words were never cleared, so slot 1 of this function read the kind of slot 1 of the function above it
— `fn out_line(S: [i64], s: str)`, whose slot 1 is the string `s`. `sym_add` now writes `KIND_UNKNOWN`
into the slot it hands out, so a declaration cannot inherit a kind from the function before it. The
table is a *kind* rather than a bit: `KIND_STR`, `KIND_ARR` for a `zeros(n)` or `bytes(n)` buffer
(`let_is_arr`), `0` for a number. Gate: `"abcdef"` read at 0 and 3 and `len(s[0])` print `a d 1`, a
loop that rebuilds the string prints `same 6`, and `s[3]` on `"abc"` prints the interpreter's own
`error[E-0700]: index 3 is out of bounds for length 3` and exits 70 — from stage 0, stage 1 and the
interpreter. 46/46.

**The type of a parameter is read, and it decides what the value is.** With the table honest, marking
a parameter became possible, and `params` writes `KIND_STR` for `str`, `KIND_ARR` for `[i64]` and
`bytes`, and nothing for a number. The kind is not a width — every value is an `i64` — it is the
answer to "what is this", and three lowerings ask that question: `{}` writes a `str` as text and a
number as a number, `x[i]` on a `str` is a one-byte string and on an array an eight-byte element, and
`+` concatenates two `str`s and does not add two numbers. Gate: one probe through stage 0, stage 1
and the interpreter,

```karat
fn g(xs: [i64], i: i64) -> i64 { xs[i] }
fn say(x: str) -> i64 { println!("{}", x); len(x) }
fn bang(x: str) -> str { x + "!" }
fn first(x: str) -> str { x[0] }
```

printing `9 4`, `param`, `hi! x` from all three, 46/46.

**The `str` half was off for one delivery, and the reason given for it was wrong.** With the word
unwritten, a `str` parameter was a number to `{}`, so `fn show(x: str) { println!("{}", x); }` printed
the address of the argument's first byte (`5368717368`) instead of the argument. That is one bug, and
it was blamed for another: the `karatn`-built `karatc` crashed on four example crates with the
marking off and three with it on, so the set moved and the marking looked like the cause. It was not
— the difference was that `karatc`'s own `fail` printed an address where its message should be. With
the word written, nine of twelve example crates are byte-identical on stdout and stderr between the
`karatn`-built `karatc` and the `karat build`-built one (gui-demo 6,054 B, physics 7,696 B,
raytracer 9,854 B among them), and the fixpoint is still 303,104 B byte-identical from stage 1 and
stage 2 (`00 § Closed in v0.35`).
**What is still not self-hosted.** It has no way to report a *warning*, only `S[S_ERR]` and a
message; no separate compilation; no `bootstrap/karatn`-written linker; no type pass. And it is
not the last stage: `tools/karat` is still written in Rust, and it is still what builds `karatn`
in the first place. What changed in v0.26 is the middle of the chain: `bootstrap/karatc` — the
compiler the C path uses — is now also built by `karatn`, and the C it writes is byte-identical to
the C the `karat build`-built `karatc` writes, so the C fixpoint closes through a compiler no C
compiler ever built (the subsection below has the measurement). The claim this section makes is
narrow and measured:
**the language can compile itself to machine code, directly, and the result is a fixed point
after one stage — a fixpoint that two different backends reach from the same source, byte for
byte, that the same driver reaches whether the source arrives on the pipe or is named by an
argument, that the compiler now writes to a file it opens itself, and that the same compiler
compiles the rest of the toolchain.**

**Three imports, a table re-laid, and the compiler stopped being a filter.** The driver form
cost exactly three `kernel32` imports — `CreateFileA`, `CloseHandle`, `GetCommandLineA` — and
one re-lay of the four tables that describe them: the import lookup table and the IAT each grew
from 5 entries to 8 (`ILT_SIZE` 48 → 72, three more eight-byte thunks on both sides), and the
hint/name block from 68 to 114 bytes, because every `IMAGE_IMPORT_BY_NAME` must start at an even
offset and the three new names are 12, 14 and 18 bytes wide. Three runtime routines in the image
were written the same way as the rest of it — as instructions `karatn` emits for itself:
`kreadfile` (allocate a 1 MB string object, `CreateFileA` with `GENERIC_READ`, `FILE_SHARE_READ|WRITE`,
`OPEN_EXISTING`; a `-1` handle answers an empty string, which is how a failed open stops being an
exception and becomes `len(s) == 0`), `karg` (a quote-aware split of `GetCommandLineA`, the same
algorithm as `tools/karat/src/native.rs`'s `rt_arg`, so the two engines agree about what an
argument is), and `kwstr` (write a string object's bytes with its own length word).

The last one is what made `{}` work on a string at all, and it needed a fact `karatn` did not
have: whether the value in a slot is a string or a number. `karatn` has no type pass, so
`S_SFLAG` is one word per variable beside the name and the slot, written at every `let` and
every plain `=` from the shape of the right-hand side (`expr_is_str`: a literal, `read_stdin`,
`read_file`, `arg`, or a variable already holding one) and read once, in `stmt_print`, to choose
`kwstr` or `kput`. That flag cannot go stale: `S_NSYM` never falls, so a slot is never reused and every
binding writes its own flag before anything can read it — the same reason a block's variables
stay in the table after the block ends, which is what `sym_find` scanning newest-first already
relies on.

**The next stage: `karatn` compiles `karatc`.** A compiler that reproduces itself proves the
language can describe *a* compiler. It does not prove the language can describe *this* compiler —
`bootstrap/karatc` is 2,419 lines with three passes, a Pratt expression parser, a type pass and an
emitter, and until v0.26 only the C backend could build it, which made "Karat compiles Karat" true
of the subset compiler and not of the real one. Measured on 2026-12-21:

```
karat native bootstrap/karatc              -> 141,824 B, 89 fn, 132,122 B of x86-64, 273 strings
karat native bootstrap/karatn              -> 205,824 B, 129 fn
karatn karatc/src/main.krt kc.exe          -> 164,352 B, exit 0, no C and no cc in the build
kc.exe n10-primes/src/main.krt             -> the C the C-built karatc writes, 2,044 B, identical
kc.exe karatc/src/main.krt                 -> 90,734 B, identical to the C-built karatc's output
cc -std=c11 -O2 (that C) | the program it makes on the same source -> the same 90,734 B again
```

So the chain is Karat source → a compiler written in Karat, built by a compiler written in Karat
with no C compiler anywhere → C → `cc` → the same C, byte for byte. The gate is
`bootstrap/karatn.ps1`, which grew from 30 checks to **35**.

Six defects stood in the way, and they are worth naming because each is a class rather than an
instance:

| symptom | what it was | class |
|---|---|---|
| `cannot parse near byte N` at `const SYM: i64 = 16;` | `parse_const` only accepted `const NAME = v`, so a type annotation left the parser at `:` | the subset compiler had never met a **typed const**, because its own source only uses untyped ones |
| `a == b` at the start of a statement was parsed as `a = b` | `compile_body` recognised an assignment by seeing `=` — and the first byte of `==` is `=` | a **parse-level** bug that no fixture could reach: `==` as the first thing in a statement only happens in code written by someone who does not use `if` for everything. `karatc` writes `if c1 == 61` — and, at the top of a loop body, `c == 32` |
| `a[i] += v` — `check 98` | neither engine's lowering had it; the evaluator and the `c` backend did | an **agreement gap**: the two reference engines accepted what the direct path could not compile, which is exactly the row `§ 8.8` exists to keep visible |
| a fifth parameter produced garbage (`1234000` for `1234567`) | `karatn` and `native.rs` both passed at most four arguments in registers. Win64 also passes the fifth and later on the stack: the caller writes `[rsp+32+8(i-4)]`, the callee reads `[rbp+48+8(i-4)]`. The first attempt used `+16` and read the shadow space back | a **calling-convention** gap, and the one that had been "worked around" by refusing the case by name |
| the emitted `.c` was full of `fn_126222336` | `{}` printed a string-returning call's *pointer*: `karatn` decides string-vs-number from a flag (`S_SFLAG`) and had no way to know that a function returns a `str`. `S_FN` is four words per function now, the fourth being "returns a `str`", and `expr_is_str` asks it when a name it cannot find is followed by `(` | a **type-information** gap in a compiler that has no type pass |
| `substr(s, from, to)` was unknown | `emit_ksubstr`: three arguments in `rcx`/`rdx`/`r8`, three clamps, one `VirtualAlloc(m + 16)`, a byte copy, a NUL | a **missing builtin** — the evaluator and `cgen.rs` had it since v0.13 (`11 § 4`) |

The general lesson is the one `§ 8.11`'s first table already taught, one stage further out: a
bootstrap finds the bugs a test suite written by the same author does not, and it finds them in
order, one `cannot parse near byte N` at a time. Two of the six (the `==` statement and the
string-returning call) are silent-data bugs in the *compiler*, not the compiled program.

**`{}` writes a boolean as a word, and the kind table had no entry for one.** `println!("{}", a == b)`
printed `true` from `karat run` and from `karat build`, and `1` from an image `karatn` wrote. It was
the last open item of its class: an image has one value width and, until v0.39, one printer for
numbers, while the interpreter keeps a bool and the `c` backend prints it through `krt_bool_str`.
The fix is a third kind (`KIND_BOOL`), a routine `LBL_KBOOL` that builds `true` or `false` in its own
frame — four or five bytes at `[rbp-64]` and a length, so it needs no string object and no fixup —
and one question asked at the one place that prints: *is this piece a boolean?* The answer has four
sources, and each one was a separate way to be wrong:

* the literal, and `!x` — `expr_is_bool`'s first two lines;
* a name whose `let` bound a boolean — the kind is recorded at the declaration, which is how
  `let ok = a < b;` and then `{}` of `ok` works at all;
* a call to a function declared `-> bool` — `S_FN`'s fourth word was "returns a `str`" and is now
  `1` for `str`, `2` for `bool`, `ret_kind` decides it from the declaration, and `fn_ret_bool` asks
  it. Without that, `bigger(b, a)` printed `1`;
* a comparison written where it is printed, found by scanning the piece for `==`, `!=`, `<`, `>`,
  `<=`, `>=` at bracket depth zero — `<<` and `>>` excluded because a shift answers a number.

The scanner's stop set is where the bug was. It stopped at the comma that ends the slot and at the
closing bracket, and it did **not** stop at `;`, so `let a = 3;` read on into the next line, found the
`<` of `let ok = a < 5;`, and marked `a` as a boolean: every later `{}` of `a` printed `true`, and a
program with no boolean in it at all printed `true true` for `10 3`. Two probes found it — one
printing `a + b` after a `let` of a boolean, one printing the same expression without it — and the
lesson is that a scan over source text is a parser and needs the parser's terminators, not the ones
the first test happened to hit.

**`0x` was a literal the compiler could not read.** The new printer writes its two words as
`t32(S, C, 0x65757274)` and `t32(S, C, 0x736C6166)`, and `karatn` refused its own source at that
byte with `check 61` — the argument-list parser — because `expr_term` read the leading `0` as a
complete number and then met `x`. The language has radix prefixes (`01 § 3`), `karatc` has had them
since v0.27 (`8.12`'s `prec_of` table is the same vintage), and the Rust lexer has had them from the
start: this compiler was the one that did not. `expr_term` now reads `0x`/`0X` as hexadecimal, which
is a five-line loop and the difference between a compiler that can read the language and one that
can read the language minus a literal form. `bootstrap/karatn/examples/bool.krt` is the fixture:
four ways to reach a boolean, printed from stage 0, stage 1 and stage 2, byte for byte, and the
gate is `52/52`.

### 8.12 Two compilers, each compiling the other, and one `cc` between them and self-reproduction

The two compilers in this repository are written in the language they compile and emit different
things — `bootstrap/karatc` emits C, `bootstrap/karatn` emits machine code — and until v0.37 only
one direction worked: `karatn` read `karatc`'s source and printed 95,478 bytes of C for it, while
`karatc` **trapped** on `karatn`'s 32,660-token source with `E-0700` and no line number. Both
directions are open now, and the number that matters is not either compiler's size:

```
karatc karatn/src/main.krt            -> 162,788 B of C, exit 0
cc -O2 (that C)                       -> a working karatn, 345,856 B
that karatn karatn/src/main.krt out   -> 315,904 B, equal to the native karatn's image
out out/src/main.krt out2             -> 315,904 B again, equal to the first
that karatn karatc/src/main.krt k     -> 179,200 B of machine-code karatc
k karatn/src/main.krt                 -> the same 162,788 B of C as the first line
```

So one C compile is enough to get from a compiler written in Karat to a compiler written in Karat
that reproduces itself. The Rust backend is needed to build the *first* `karatc` — it is not needed
to build anything after it. `tests/agree.ps1` runs the middle two lines as its "ladder" checks, so
the claim is a gate and not a paragraph.

The sixth line above is the one that took until v0.38. `karatn` compiles `karatc` to 179,200 B of
machine code, and that binary writes C for `karatn` — the same 162,788 B the C route writes. Until
R61-01 it wrote the right bytes and then died, because the arena's magic word was emitted as
`mov dword [rax]` (`C7 00`) where the comment said `[rcx]`; the one-byte finding and the
thirteen-line Python debugger that produced it are in `07` Pass 61.

**What the trap was.** Five defects, and four of them are the same species: a table sized from the
only file that had ever been put through it.

| what | how it failed | why it read as `E-0700` |
|---|---|---|
| `T`, the token table | 24,576 tokens; `push_tok` **stopped storing at the cap and counted a silent error**, so no EOF token was ever pushed | the parser advanced past the last stored token and `tk_k` read one word past the end of the table. `karatn`'s source is 32,660 tokens: three quarters of it was never lexed, and every later message was about the missing quarter |
| `N`, the node table | 32,768 nodes; `node()` **returned 0** — a node index that does not exist — and parsing continued | the two `let`s at the end of the file reported `cannot type this let`, because their initialisers had been built from node 0 |
| `const` | `const CC_B = 130;` did not parse: `karatc` demanded `: type` and then never used it | `const_ty_of` reads the literal instead — float, string, `true`/`false`, else `i64` |
| `prec_of` | the five bitwise operators were absent from the precedence table | a bitwise expression in a condition was two errors and a lost statement. Added at Rust's precedence with every level doubled, so the next insertion does not renumber the others; `emit_bin`'s fallback already printed the operator and the enclosing parentheses keep the meaning |
| `bytes` and the runtime names | `m: bytes` was `struct S_` + garbage; `krt_bytes_new`/`krt_bytes_len`/`krt_write_bytes` had no lowering; and **every free builtin came out as `fn_<name>`** | `cc` said "implicit declaration of `fn_write_byte`, did you mean `krt_write_byte`". `TY_BYTES = 7` sits below the aggregate ranges so `>= TY_ARR` keeps meaning "known layout", and `krt_builtin_p` decides the prefix |

The general lesson is the one this section keeps relearning: **a cap that silently truncates is
worse than a cap that refuses**, because the diagnostic it produces is about something else. Two of
the five were invisible for exactly that reason — the cap counted an error nobody printed, and the
node table handed back a zero that every consumer treated as a node.

A sixth change is the error cap itself: `fail` stops at 25 errors with `karatc: too many errors,
stopping` and exit 65, because a parser that keeps going after the first error fills every table it
owns with nodes for tokens it cannot place. That is also why `gpu-kernel` and `net-service` left
`agree.ps1`'s "too slow to compare" list: they are refused early now, and a refusal is a result.

### 8.13 One unit, several files: what `karatc` learned in v0.40

`karatc` used to read one file. A crate is not one file: every crate outside `bootstrap/` says
`use vendor/math` or `use vendor/cli`, so a compiler that cannot put two files in one translation
unit cannot compile a single example it was written to serve. The command is the unit, in dependency
order, root last:

```
karatc vendor/math/src/lib.krt vendor/cli/src/lib.krt examples/physics/src/main.krt
```

Inside the compiler this cost five things that are each small and each load-bearing:

| what | how |
|---|---|
| the text | `src = src + one + "\n"` per file, so one string is one unit and every existing scanner reads it unchanged |
| per-file line numbers | `FT[k]` is the first line of file `k`, `S[S_NFILE]` the count, and `line_file`/`line_in` turn a line back into `<path>: line N` — a diagnostic in the wrong file reads as a bug in the other one |
| one C namespace | `print_pfx`: a name written in a non-root file is emitted `f<k>_<name>`, and the root file keeps the bare name, so **a one-file unit emits exactly the bytes it emitted before**. That is why the fixpoint in `8.11` still holds byte for byte |
| the file of a declaration | `FN` grew from four words to five (the fifth is the file), `SF`'s fourth word stopped being a placeholder and became the file, and `emit_call` looks up the *callee's* file to decide its prefix — not the caller's |
| capacity | the tables are sized for the unit rather than for the file: 196,608 tokens, 393,216 nodes, 16 files |

The measured result is gate 13 (`bootstrap/subset.ps1`): `examples/index` and `examples/cli-demo`
are compiled by `karatc`, linked by `cc`, run, and compared with `karat run` — identical exit
status, and identical stdout once the wall-clock numbers are masked, including the width of every
column in the table the demo prints. Ten other crates are refused by name with the reason, and the
gate checks that each is still refused: a boundary that is a row in a script cannot quietly move.

**One name, and no declaration behind it (v1.12).** The prefix rule above has a consequence that
took two versions to admit: a call whose callee the unit never declares cannot be given a prefix,
because there is no file to take it from, and `karatc` printed the bare name and exited 0. In a
unit assembled with its dependencies that was invisible — `fn_rule` was a function `vendor/cli`
had written — and in a unit of one file it was a C file naming a function nobody had declared.
Both compilers now refuse the name (`12 § 8.89`): `karatc` counts it and writes no unit, `karatn`
names the identifier instead of naming the byte its parse had reached. The same paragraph reads a
literal it used to refuse: `0x0000_2000_0000_0000` is a hexadecimal `const` with `_` separators,
which `karatn` had been reading as the number `0` and then as a struct constructor.

### 8.14 `&T`, `&mut T`, and a receiver that is already an address

The static pass reads a reference as `TY_REF + inner` — a distinct tag above `TY_ARR` so that
`>= TY_ARR` keeps meaning "has a layout" and `is_struct` stays a test on the underlying type. Three
consequences reach the emitted C: `&x` is emitted as `&(x)` rather than dropped; a field of a
reference is `o->f` and not `(*o).f`; and a method called on a reference does not take the address
again (`&(n)` would be a `struct S_Vec3**`). Fields of a parameter are declared into the symbol
table by `print_params(..., decl)` so that `self.x` and `v.x` agree on whether `x` exists.

### 8.15 `Type::name(...)`: a path with an owner

`Vec3::zero()` and `Rng::zero()` are two functions with one name. `primary` recognises
`ident :: ident (`, resolves the owner to a struct index, and stores `owner + 1` in the call node's
`c` — `0` means "a plain call", `-1` means "a path this compiler has no type for", and the emitter
says so in one line instead of guessing. `fn_index_owned(src, S, name, owner)` is the lookup, and the
emitted name is `m_S_<Type>_<name>`.

### 8.16 `if` and `match` as values

`if c { a } else { b }` becomes `(c) ? (a) : (b)` and an `else if` chain nests, which is why the
closing parenthesis is printed once — the first version printed two and `cc` reported `expected ';'
before ')'` at the end of `fn_classify`. A `match` is a chain of conditional expressions: the arms
are linked in source order, `_` is recorded as pattern `-1`, and an arm with no pattern ends the
chain. A `match` the parser accepts always has a `_`, so the chain always terminates; one without
it is refused where it is written rather than emitted as a `0` that would be a number in some other
type's clothing.

### 8.17 String methods, and the one place `+` is not addition

`.repeat(n)` is `krt_str_repeat`, `.join(sep)` is `krt_join` over the array's pointer and length,
`.to_string()` picks `krt_i64_str`, `krt_f64_str` or `krt_bool_str` from the receiver's type, and
`.to_fixed(n)` is `krt_f64_fixed`. `+` on two strings is `krt_str_concat`: the first version emitted
`krt_add(char*, char*)` because `emit_bin` had one `+` for every type, and `cc`'s complaint was the
only thing that noticed.

### 8.18 A format slot is a small language, and it has to agree with the interpreter

`{}`, `{name}`, `{:>8}`, `{:<12}`, `{:.3}`, `{x:>4}`, `{{` and `}}` are what `karat run`
implements (`11`), so they are what `karatc` must implement, or a demo prints two different tables
from two engines. The rules, each of which was a wrong column before it was a rule:

- the body splits at the first `:` into a *key* and a *spec*; an empty key means the next argument,
  a key of digits means that argument, and a key that is all letters, digits and `_` (and does not
  start with a digit) is a **name**, read from the symbol table or from the unit's constants and
  emitted `C_<name>` for a constant.
- the spec is `align` (`<` 1, `>` 2, `^` 3, else the type's own default), then `width`, then `.prec`.
  They are printed as literal numbers, which is why `print_i64` exists and why it used to be
  `print!("{}", v)` — a slot with no argument, printing nothing where a number was meant. That one
  line is why `{RULE}` came out as four letters in `cli-demo`'s table before it was fixed.
- `{:.2}` needs the *value* to be a `double`. `sum as f64 / count as f64` was emitted as
  `((int64_t)(int64_t)(sum)) / ...` and printed `91.00` where the interpreter printed `91.89`, so a
  cast whose target is `f64` is emitted `((double)(v))` and every other cast goes through the narrow
  type the source wrote: `300 as u8` is `((int64_t)(uint8_t)(300))` and is 44, which is what the
  demo's `cast 300 as u8 = 44` line is for.

### 8.19 What `karatn` gained so that this file could stay in its subset

`karatc`'s own source is compiled by `karatn` (`8.11`), so a new construct in `karatc` is a
requirement on `karatn`. v0.40 added exactly one: `%`. `expr_term` accepted `*` and `/` and stopped,
and `print_i64`'s `v % 10` — which exists because `print_i64` may not print a number with a format
slot — made the whole file unparseable in the compiler that has to compile it, at byte 68,994, with
`cannot parse near byte N (check 0)`. The lowering is the `idiv` the `/` branch already emits plus
`mov rax, rdx`: the remainder is the half a quotient throws away.

Two if-expressions in `karatc` were rewritten as statements for the same reason, and the reason is
the rule: `karatn`'s subset has no `if` used as a value, so a file that must be inside that subset
may not use one. That is a *deviation*, named here rather than hidden — `if` is a value in the
language (`01`), in `karat run`, in `karat build` and in `karatc`; it is not a value in `karatn`.

### 8.20 A borrow is a level the backend adds, not a level the program writes

`&T`, `&mut T` and `&'a T` are one layout — `T*` — and the section that follows is what makes the
other two `examples/` crates (`physics`, `http-demo`) compile: a 24-byte `Vec3` passed by address,
not copied into every frame that touches it.

Three things had to be true at once, and each one is a place where the naive lowering is wrong.

**The type.** `ty_text` strips `&`, then `mut`, then a lifetime, and what is left is the inner type;
`Ty::Ref(inner)` prints `inner*`. A lifetime is dropped because the machine never sees one, and
because a type that carries a lifetime it cannot check is a promise this backend would be making
for someone else.

**The borrow at the call site.** `fn sub(&self, o: &Vec3) -> Vec3` is called as `a.sub(b)` — the
language auto-borrows, `01 § 12` — so the emitter has to add the `&` the source did not write. That
needs the *declared* parameter types, which is why `collect` fills a `ptys` table for every free
function and every method, and why `arg_for` exists: given a declared `&T` and an argument that is a
value, it emits `&(lvalue)`, or a temporary for an argument that is not a place. Given a declared
`T` and an argument that is already an address, it emits `(*x)`. Nothing else changes an argument.

**The read through it.** `v.x` where `v: &Vec3` is `v->x`, and `v.len()` where `v` is `&Vec3` is
`Vec3`'s method with `v` as its receiver — already an address, so it is not borrowed twice, which is
what `&(&v)` would be. `Expr::Field` and `method()` each ask the type before choosing `.` or `->`.

What this is not: a borrow checker. `12 § 8.7` says the array proofs rest on the *structure* of the
emitted C, and the same sentence covers a reference: a `&T` parameter is a pointer the callee may
read, and `&mut T` is a pointer it may write, and which one it is is enforced by the reader, not by
this backend. The reason the language can get away with that is the same reason it can get away with
the array premise — the subset has no aliasing feature that would make it a lie.

### 8.21 A growable array, and the proof that is withdrawn when the length changes

`let mut out = []; … out.push(v);` is how a physics demo collects a trajectory and how a raytracer
collects pixels, and it was refused by name for eleven releases because `8.7`'s premise is "the
length of an array is written once". The premise is not abandoned; it is *localised*.

The runtime's array is `krt_arr { const void* p; int64_t n; int64_t c; }` — the third word is the
capacity, `push` doubles it, and `n` pushes therefore cost `n` copies rather than `n²`. A binding
whose initialiser is `[]` records its element type at the moment the program says what it holds: the
first `push` into it. That is why `elems` exists next to `arrlen` — `[]` has no element to inspect,
so `Ty::Arr(I64)` would be a guess, and a guess here is a struct read as an integer.

The proof rule, stated as a sentence a reader can check against the code: **`push` removes the
binding from `arrlen` and sets its range to `TOP` in the same statement it is emitted.** Every later
`v[i]` in that function is therefore checked, and every earlier one was proved against a length that
was still true when it was used. A proof is not deleted when the thing it assumed changes; it stops
being available, which is what `12 § 8.7` means by "a length is written once".

Element types other than `i64` are the same obligation with a stride: `krt_at(a, i, sizeof(T))`
answers a pointer after the same `E-0700` check, and a proved index is a plain `((const T*)a.p)[i]`.
`physics` reports `index: 0 proved, 29 kept, 1 assumed` — the 29 are the reads after a `push`, and
that number is the price of the feature, paid in branches, not in a claim.

### 8.22 `str.split`, and the two cases nothing else would agree on

`http-demo`'s first line is `buf.split("\r\n\r\n")` — a request head, a header block, a body — and
the evaluator has had `split` since v0.1 while neither C backend lowered it. `krt_str_split` now
does, following Rust's `str::split` to the letter: a string that ends with the separator has an empty
last part, and an empty separator yields `len + 2` parts (an empty head, one part per byte, an empty
tail). Those two cases are not decoration. They are the two a second implementation gets wrong, and
two engines that disagree about how many words a header has disagree about the header.

`http-demo` compiles now, and prints 33 lines that are `karat run`'s 33 lines — the request, the
route, the status line, the header block, all of it.

### 8.23 The window: a compiled binary that draws

`gui-demo` and `raytracer` were the two crates the `c` backend refused at the crate level: their
`main` returns `Exit`, their bodies name `Color`, `Rect`, `Canvas` and `App`, and the only thing
that had ever executed them was the evaluator's window host (`11 § 4`). A capability that exists in
one engine and not the other is not a capability, it is a difference — so the host is C now, and
this section is what that cost.

**The type map.** Five names in `vendor/ui` are the runtime's, not the crate's: `vendor/ui`
declares them and spells no fields (`09 § 10`), so there is nothing to emit for them and the
emitter has to know what each one is.

| Karat | C | why |
|---|---|---|
| `Color` | `krt_color {r,g,b}` | three `i64`, by value, a compound literal |
| `Rect` | `krt_rect {x,y,w,h}` | four `i64`, by value |
| `Canvas` | `krt_canvas*` | a handle — a surface, a DC, a frame counter |
| `App` | `krt_app*` | a handle — a title, a size, a draw callback |
| `Exit` | `int64_t` | "the window closed" is a process status |

A *borrow* of a handle is the handle: `&mut Canvas` is `krt_canvas*`, not `krt_canvas**`, because
a canvas already is an address. That is the one place `Ty::Ref` does not add a level, and it is
written down here because `8.7`'s index proof counts levels.

**The four constructors** are compound literals or one allocation: `Color::rgb` and `Rect::new` are
`((krt_color){…})`, `App::new` is `krt_app_new`, `Exit::Close()` is `0`. The canvas methods are one
call each (`krt_canvas_fill`, `…_fill_rect`, `…_vgrad`, `…_round_rect`, `…_circle`, `…_ring`,
`…_line`, `…_text`, `…_text_centered`, `…_text_at`), `line`'s sixth argument defaults to 1 exactly
as it does in the evaluator, and `width`/`height`/`frame`/`fps`/`bounds` are reads.

**`on_draw` is the one closure the backend *registers* as a callback.** In C a callback is a function
pointer, so the closure becomes `static void krt_draw_N(krt_canvas* canvas)` and the call site becomes
`krt_app_on_draw(app, krt_draw_N)`. It is emitted *beside* the crate — a C function definition
cannot sit inside another function — with a prototype in the crate's own declaration list, and it
is numbered in the order emission reaches the `on_draw` sites. A closure anywhere else is a plain
function pointer with no captures, which is a different lowering for a different job (§ 8.116).

What it captures is the interesting half. The frame that wrote the closure is gone by the second
frame, so a captured name cannot be a pointer into it: everything the body reads from outside
itself is copied into a file-scope slot at the call site, and the call becomes

```c
(krt_cap_1_img = img, krt_cap_1_w = w, krt_app_on_draw(app, krt_draw_1))
```

— a comma expression, because `on_draw` is written as a method call and not as a statement. The
slots are declared *before* the bodies that read them (the header is spliced in at the point the
bodies begin, once the walk has said what the slots are), the element type of a captured array is
the one `push` taught the emitter (`8.21`), and a name that is a constant or a function is not a
capture at all. `raytracer` is the crate this exists for: its `on_draw` reads `img`, `w` and
`canvas_h`, and all three are arrays and numbers, not borrows.

**`main() -> Exit`** is a shape, not a special case: `return (int)fn_main();`.

**Two libraries.** A crate that draws links `-lgdi32` and `-luser32`, after the source file,
because a linker reads its libraries left to right and keeps only the symbols it has already
missed. Every other crate's command line is what it was.

**The pixels.** `krt_surf` is a 32-bit top-down DIB and a memory DC; the drawing operations are the
`Cmd` variants of `ui.rs`, in the same order, with the same arithmetic — `vgrad` interpolates in
`float` and not `double` for the same reason `ui.rs` does, and the PNG writer is a port of `png.rs`
(stored deflate, filter 0, CRC-32, Adler-32) because a byte-identical file is the only comparison
that does not need a tolerance. `bootstrap/gui.ps1` is the gate: it builds `gui-demo`, asks both
engines for 6 frames every 2, and requires the three `frame_*.png` files to be byte-identical —
1,170,653 bytes each — then asks both engines for `raytracer` at 240×135×3 and requires the
379,621 bytes of P3 to be identical too, and finally that a binary with `--frames` and no `--shot`
renders offscreen and exits 0, which is the path a machine with no desktop takes.

**What is still refused, by name.** A named function where a closure is expected (`on_draw` takes
the closure written where it is used); a closure whose parameter list is not one `&mut Canvas`; a
closure that captures anything (§ 8.116 — the callback's own free names go to file-scope slots, and
that is the only capture the backend performs); `App::size`, which answers a tuple and a tuple has no
layout here. `examples/gui-app` still does not build, and the reason is one construct: `(self.w,
self.h)` — a tuple expression inside `vendor/ui`'s own `App::size` body, which the subset parser does
not read. That is a front-end line, not a window one.

### 8.24 The window host, when the compiler is the one written in Karat

`8.23` made the `c` backend lower the window. That left the other compiler — `bootstrap/karatc`,
which is written in Karat and emits C — refusing the same crate, so `examples/gui-demo` was a
program the *product* could build and the *self-hosted* toolchain could not. This section is the
difference closed: `karatc` now accepts `gui-demo`, `cc` links its 6,062 bytes of C, and the binary
that comes out writes the same three frames as `karat run` — 1,170,653 bytes each, compared with
`[Linq.Enumerable]::SequenceEqual` and nothing else.

Five things had to enter the subset, and each one is a row here because the boundary of a subset is
a row in this document and not a sentence in a commit message.

**The five names are the runtime's.** `use ui::{App, Canvas, Color, Rect, Exit}` is a line `karatc`
skips, and `vendor/ui` declares no fields (`09 § 10`), so `struct_index` finds nothing. They are
types `8.23`'s table already names, and `karatc` carries the same table as five type codes below
`TY_STRUCT` (`TY_COLOR 8`, `TY_RECT 9`, `TY_CANVAS 10`, `TY_APP 11`, `TY_EXIT 12`), recognised by
`native_named` in `parse_ty`, `struct_index`'s place and `ty_of`. `ty_c` prints the same C `8.23`
prints, including the one rule that matters for the closure: a *borrow* of a handle is the handle,
so `&mut Canvas` is `krt_canvas*` and `ty_c` does not add a `*` for it.

**The four constructors** arrive as `ND_CALL` with a new owner code: `c == -(100 + ty)` is a
constructor on a runtime type, `c > 0` is a static call on a struct the unit declared, and `c == -1`
is still "a path this compiler has no type for". The emitter's three cases are one `emit_native_new`:
`Color::rgb`/`Rect::new` are compound literals, `App::new` is `krt_app_new`, `Exit::Close` is `0`.
A `const BG_TOP: Color = Color::rgb(19, 26, 43)` is a *constant*, not an expression, so it never
became a node: `emit_native_const` reads the three numbers off the token stream and prints the same
compound literal, which is why the nine `Color` constants at the top of `gui-demo` are nine lines of
`static const krt_color C_… = ((krt_color){…});`.

**The canvas and the app** are one method table (`native_method_ty` and `emit_native_method`), keyed
by the receiver's type, returning the types `8.23` says and printing the calls `8.23` prints —
`krt_canvas_fill`, `…_fill_rect`, `…_vgrad`, `…_round_rect`, `…_circle`, `…_ring`, `…_line`,
`…_text`, `…_text_centered`, `…_text_at`, and the reads. `clear` is `fill`, `line`'s sixth argument
defaults to 1, and `Rect`'s four fields are the runtime's, so `bar.x` is `(bar).x` with `TY_I64` and
no field table anywhere.

**The closure** is where the two compilers differ mechanically, because `karatc` parses and emits in
one interleaved walk and C will not put a function definition inside a function. `cgen` numbers the
draw functions in the order emission reaches them; `karatc` cannot, because the numbers have to be
known before the prototypes are printed and the `on_draw` site is inside a body. So a separate pass
reads the *tokens* before the prototypes: a `|` followed by an identifier followed by a `:` is a
closure parameter list — nothing else in this language writes those three in a row — and the `{`
after the closing `|` is registered with its parameter. The prototypes come out with the functions,
`primary` reads `|canvas: &mut Canvas| { .. }` as `ND_CLOSURE` (body skipped), `on_draw` lowers to
`krt_app_on_draw(app, krt_draw_N)`, and `emit_closures` emits the bodies after every function of the
unit by seeking the token cursor back to the recorded `{`. `gui-demo`'s closure captures nothing, so
the capture slots `8.23` needs do not exist here yet — a closure that reads an outer name is still
refused, by name, and that refusal is the honest half of this paragraph.

**And `#define KRT_UI 1`.** The header is `karat build --emit-runtime`'s output, and the window host
inside it is behind that macro, so the emitter asks whether the unit names `Canvas`, `App` or `Color`
and prints the define in front of the include. A unit that does not is the byte-identical C it was.

**Two defects this found, both older than this section.** The first: a `Type::name(..)` call used to
push `call_args`'s *node* as the argument list, so every constructor and every static call emitted
one extra `0` — `m_S_Stats_new(1, 2, 3, 0)` against a three-parameter declaration. The second: every
function written in an `impl` was given a `struct S_* self` parameter even when it declares none, so
`Stats::new` — a static — expected one argument, and the stray `0` above was exactly the argument
that made it link. Neither could be seen until one of them was removed: `gc` said `too few arguments`
the moment the `, 0` was fixed. `takes_self` now reads the parameter list, and the two rules agree
in both directions, which is what `subset.ps1`'s third row measures.

**What this is worth.** `bootstrap/gui.ps1` grew a fifth section: `karatc` compiles `gui-demo`,
`cc -lgdi32 -luser32` links it, the binary draws 6 frames every 2, and the three PNGs must equal
`karat run`'s three byte for byte. `bootstrap/subset.ps1` grew the same crate as a row, so the
subset lists `index`, `cli-demo` and `gui-demo` as *inside* it and prints `karatc`'s own sentence for
the four it still refuses.

### 8.25 A struct, its `impl`, and `f64`: the shapes the compiler is written in

`8.24` closed the window. This section closes the two data shapes, and it is the same argument one
level down: until v0.44 `karatn` had no struct and no floating point, so the compiler that is
supposed to replace the Rust backend could not compile a crate that carries a point, a ratio or a
field — `examples/raytracer`, `examples/physics` and `examples/compute` were all outside the
subset for the same two reasons. A subset that excludes the types a program is *written in* is a
subset that only accepts programs shaped to flatter it, so the fix belongs in the compiler and not
in the examples.

**`f64` is a 64-bit word holding a double's bit pattern.** No tagging, no boxing, no separate
stack: an `f64` is what `movq` moves between `rax` and an xmm register, so it passes in the same
integer registers as everything else and lives in the same 8-byte array slots. Four opcodes do the
arithmetic — `addsd` 88, `subsd` 92, `mulsd` 89, `divsd` 94 — and comparison is `ucomisd` plus a
`setcc`, with `setnp`/`setp` around it so that a NaN answers `false` to `==`, `<`, `<=` the way the
interpreter does instead of the way `sete` alone would.

**A float literal is computed, not transcribed.** The emitter sees `2.25` as text; it splits the
mantissa and the exponent and emits `mant / 10^p`, where `10^p` is built at run time by multiplying
the exact `10.0` (`F64_TEN`, `4621819117588971520`) `p` times. One `divsd` is IEEE correctly
rounded, so the bits in the image are the bits `strtod` and Rust's parser produce — the same answer
the interpreter has, from arithmetic the image performs on itself. A `f64_bits` builtin was written
first and deleted: a constant that has to be serialised as an integer is a constant with two
representations, and one of them is eventually wrong.

**The formatter is the hard half, and it is a deviation wherever it cannot be right.** `{:.N}`
multiplies by `10^N`, converts with `cvtsd2si` — round-half-to-even, which is what Rust's `{:.N}`
does, and the reason `sum 15.000` and `pair 7 1.50` agree digit for digit — takes the sign from bit
63, and assembles `[-]int.frac` in the frame before one `WriteFile`. Three things are refused by
name instead of approximated, and they are rows, not footnotes:

| shape | why it is refused |
|---|---|
| `{}` on an `f64` | shortest-round-trip `dtoa` is a program of its own; a fixed `%.15g` is a *different answer* from the interpreter's (`2.0` against `2`), and this backend's rule is that a wrong answer with no diagnostic is the one failure it will not ship |
| `%` on two doubles | the remainder of two doubles has no instruction and no demand: `fmod` is a library, and nothing in this repository's sources wants it |
| `{:.N}` with `N > 9` | the fixed-point buffer is 32 bytes and `10^9` already needs nineteen digits of headroom; ten was never needed by any program here, and a silent truncation would be worse than the refusal (`check 25`) |

**A struct is a pointer and `n` words of eight bytes.** `V { x: 1, y: 2 }` allocates `n*8` through
the same `LBL_ALLOC` the arrays use and writes each field at `base + 8*i`; a field the literal
omits is `S_ERR = 69` and a diagnostic, because a zero-filled field is a silent wrong value. A
method is an ordinary function whose parameter 0 is the receiver — `impl` blocks add no calling
convention and no vtable, so `a.dot(b)` and `dot(a, b)` are the same call, and `V::new(…)` is a
static resolved through `mt_find(sd, name, 0)`. Three tables hold it: `S_SD` (a struct's name and
its field range), `S_SFLD` (a field's name and kind) and `S_MT` (a method's struct, name, label and
whether it takes a receiver). 5 words, 4 words and 5 words per row, in the same `S` array
everything else lives in.

**The type is decided by scanning the text, and that is a debt this section names.** The compiler
keeps one bit of type state per symbol (`sym_str`) and no type per expression, so "is this term an
`f64`" is answered by looking at the source: `is_f64_at` for a literal, a name or a cast;
`operand_is_f64` and `primary_is_f64` for the two sides of an operator; `f64_scan`, which walks
forward from a token and stops at `+ -` in one mode and at `< > = ! & |` in the other, and at
`; , { }` or an unbalanced bracket in both; `member_is_f64`, which reads the declared type of a
field; and `cast_end_at`, which answers where a cast's type ends. Every one of them is a heuristic
with a fixed stopping rule, and the rule is in the function's first line so that the next person to
extend the grammar knows what they are extending.

**Three defects the nine-line fixture found**, all of them wrong answers rather than crashes:

1. **`cast_end_at` encoded its three outcomes as `b + 1024` (a float cast), `b + 2048` (any other
   cast) and `i` (no cast).** A real byte offset is not bounded by 1024: once the source passed
   1 KB, a literal at offset 1454 with no cast at all was read as "a float cast ending at byte
   430", and every literal in the file became an `f64` — which surfaced, sixty lines away, as
   `cannot parse near byte 1454 (check 25)`. The encoding is signed now: no cast → `i` (never
   negative), a float cast → `-2*b`, any other cast → `-(2*b + 1)`, so "has a cast" is `ck < 0`,
   "is a float" is `(0 - ck) % 2 == 0` and the type's end is `(0 - ck) / 2`. A field that is a byte
   offset and a field that is a tag cannot share a range.
2. **The integer `idiv` for `/` was still emitted after the `f64` branch.** `x / 2.0` computed `1.5`
   and then divided it by the *bit pattern* of `2.0` (`0x4000000000000000`), answering `0`. The
   integer `imul`/`idiv`/`%` sequences moved into the `else`, where they belong.
3. **The right operand of an `f64` term arrives in `rcx`** — the integer path does `mov rcx, rax` —
   while `f64_bin` read `rdx`. One `mov` before the call, and `f64 x * f64 y` stopped answering
   `0` for every product.

The lesson is the one `8.19` already wrote down in a different disguise: the compiler's type
information is thin enough that a *range collision* and a *register naming* are the whole bug, and
neither produces a diagnostic. What keeps them from coming back is that the fixture is nine lines
of ordinary program whose expected output was written down from the language first
(`bootstrap/karatn/examples/structs.krt`, `00 § rule 9`).

**The inversion, stated rather than left to be discovered.** `karat native` — the *Rust* direct
backend — refuses an `f64` parameter by name: `E-0001: the parameter type f64 of x is not in the
direct subset yet (docs/12 § 8.8)`, exit 3. So the compiler written in Karat now accepts a language
the Rust backend does not, which is the opposite of the arrangement every earlier section assumed.
That is why the fixture lives at `bootstrap/karatn/examples/structs.krt` and is measured by gate 9
rather than by `tests/native.ps1`: a fixture belongs to the engine that can compile it, and putting
it where the Rust backend would have to refuse it would have turned a capability into a red gate.
The row in `8.9`'s table (`f64 … refused by name`) is still true of `karat native` and is left
exactly as it was; the Rust pass is what closes it, and until then this paragraph is the record.

**A refusal by name, where the subset has a name for it.** `ui` is the one module this compiler has
no lowering for at any level — not `Color` or `Rect`, not one of the twenty-one methods, not
`on_draw`, not the 3,109-line C window host behind them (`8.24`) — and `examples/gui-demo` is the
crate that reaches for it. Until v0.45 the answer was the parser's: `cannot parse near byte 478
(check 92)`, which is the byte offset of the first `const` a typed constructor hides behind and
names nothing a reader can act on. `uses_ui` scans **line starts** for `use` followed by `ui` — not
substrings, because `karatc`'s own source mentions `ui` in comments and a comment is not an import
(`07` Pass 67, R67-08) — and the driver prints one sentence and exits 65. `bootstrap/karatc` is
still accepted and still compiles to 247,296 B, so the scan does not over-reach. The general rule
the section is about: when the subset's boundary is a *module*, the diagnostic should say the
module's name.

**Measured.** `karat check bootstrap/karatn --deny-warnings` reports 207 functions and 83 goals
from one file of 6,566 lines. `bootstrap/karatn.ps1` reports **56/56**: nine examples, three
compilers each, and `structs.krt`'s nine lines — `dot 7.25`, `scaled 2.5 5.0 7.5`, `sum 15.000`,
`pair 7 1.50`, `half 1.500`, `int 3 true`, `cast 10 3.0`, `neg -1.50 -2.25`, `acc 1.00 true` —
printed byte for byte, plus the named refusal above. The fixpoint is **409,600 B**, and it holds
from the pipe, from a filename argument, from the compiler's own `write_bytes`, and from the C
route; stage 0 is 346,624 B through `karat native`.

### 8.26 A `const` that holds a struct is built once, at the top of `main`

`8.25` gave the subset structs and `f64`. A constant was still a number and nothing else: `parse_const`
read digits after the `=` and refused everything else with `check 92`. That is the check
`examples/gui-demo` hits first, at byte 478, on `const BG_TOP: Color = Color::rgb(19, 26, 43);` — and
the byte offset is the smaller half of the problem: the shape is legal Karat, it is the first line of
a real crate, and a compiler whose answer to it is "cannot parse" is a compiler that has not said
what it cannot do.

The two kinds of constant are not the same kind of thing, and that is why they cannot share a
mechanism. A number constant is **folded**: `const N = 7;` puts `7` in a table and every use of `N`
puts `7` in the code (`const_find`). A struct constant is a **pointer** to `n` eight-byte words, and
a pointer is not a value the parser can invent — it has to be allocated, at run time, in a frame.
So the item is recorded where it is written and built where a frame exists:

| where | what happens |
|---|---|
| `parse_const` | the initializer is not digits, so its byte range is recorded in `S_SCONST` (four words per constant: name start, name end, value start, value end) and the item is skipped to its `;` |
| `compile_body`, only when `S_INMAIN == 1` | `struct_consts` walks that table in source order, compiles each initializer with the same `expr` a `let` uses, allocates through the same `LBL_ALLOC`, and stores the result in a hidden local that carries the constant's name |

The constant then reads exactly like a local — because that is what it is — so a field of it
(`BASE.x`), a method on it (`BASE.sum()`) and arithmetic with it need no second rule and no second
table. The kind is recorded with `sym_set_str`, so `{}` on a `const` holding a `str` field would print
text, and a `const` naming an earlier one works because the walk is in source order.

**What it refuses, and why that is the honest answer.** The value must build a struct: the first
token after `=` has to start a struct literal (`V { … }`) or an associated call whose declared answer
is a struct (`V::new(…)`), which is the same `expr_struct_kind` a `let` already asks. Anything else —
`const PI: f64 = 3.14;` included — is `check 93`. A float constant would need a *type* in the symbol
table and a reader that honours it at every use site; `const_find` answers one word with no type
beside it, and `f64` lives in the same word as an integer, so a fold would produce a number that is
right in one context and wrong in the other. That is the failure mode this repository does not ship
(`8.25`), so the shape waits for a typed constant rather than arriving as a silent miscompile.

**`gui-demo` is still not compilable here, and the reason has not moved.** Its nine `const`s are
`Color`s, and `Color` is a `ui` type: no declaration in the crate, no field list, no constructor
this compiler has a lowering for, and no host behind the methods that follow. What `8.26` removes is
the *parser's* objection — the one that said "cannot parse near byte 478". The remaining three layers
are the table in `8.25`, and the first of them is the one that gives `Color` a representation.

**Measured** — `bootstrap/karatn` is 6,713 lines and 210 functions (88 goals, 0 warnings under
`--deny-warnings`); `sconsts.krt` compiles to a 7,680-byte PE32+ that prints 51 bytes, identical from
stage 0, stage 1 and stage 2 and identical to the interpreter; stage 0 is 352,256 B of image and the
fixpoint is **415,232 B** from the pipe, from a filename argument, from the compiler's own
`write_bytes` and from the C route (489,243 B of exe); `bootstrap/karatn.ps1` reports **61/61**, and
`karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates / 22 files / 521
functions / 297 goals.

### 8.27 A unit is its files, in one namespace

`karatn src.krt out.exe` read exactly one file, and every crate outside `bootstrap/` is two or three:
`use math::Vec3`, `use cli::{row, rule}`. A compiler that can only be handed one file cannot be
handed the crate it exists to serve, so the driver takes a **unit**:

```
karatn dep.krt … root.krt out.exe
```

The last argument is the output and every earlier one is an input, which keeps both older forms
meaning what they meant — `karatn src.krt out.exe` is one input and one output, `karatn src.krt` is
one input and the stream, and no argument at all is still the filter. The files are read in the
order they are named, separated by one newline each (the last line of one file and the first of the
next are two tokens only if something separates them), and then compiled as one buffer. There is no
module system behind this: `01 § 3` makes every item visible in its crate whatever order it is
written in, so a unit is a concatenation, and a name written in a dependency is visible in the root
because it is visible everywhere.

Four things followed from that, and each of them was a `cannot parse` before:

| shape | before | now |
|---|---|---|
| `use math::Vec3;` | `check 80` — the item loop asked for `fn` | skipped to its `;`; `ui` never reaches the loop, because `uses_ui` refuses it first (`8.25`) |
| `pub fn`, `pub const`, `pub struct` | the loop consumed one byte and retried | the word is skipped and the item behind it is parsed |
| `let b = scaled(a, 2);` then `b.x` | `check 63` — "a `.` on something that is not a struct" | `expr_struct_kind` asks a plain call's declared answer, so a struct that came back from a function is a struct |
| `const G: f64 = 1.0;` | `check 0` — an error with no reason in it, because the digit loop stopped at the `.` and `;` was not there | `check 93`, the same refusal a float constant got in `8.26`, for the same reason: one word, no type beside it |

**What it still refuses, by name and by byte.** A struct with a lifetime parameter
(`pub struct Parser<'a>`) is `check 60`: the layout of a borrowed slice is not the layout of a word.
A `.field` or `.method` on the *result of a call* — `Vec2::new(1, 2).y` — is still a parse error,
because the value is in `rax` and the postfix path wants a slot. Both are written down here rather
than discovered again from a byte offset, which is the whole point of `8.25`: a boundary that says
what it is costs one line to read.

**Measured** — `bootstrap/karatn/examples/unit-math.krt` (a struct, its `impl`, a constant and a
free function) plus `unit.krt` (which declares `main` and names all four) compile to a 7,168-byte
PE32+ that prints the four lines the interpreter prints for the same two files, identical from stage
0, stage 1 and stage 2; `bootstrap/karatn.ps1` reports that as one row of its **61/61**.

### 8.28 An array literal is one allocation, so the count is read before the first element

`[10, 20, 30]` is the shape `zeros(n)` already builds — `[i64 n][e0][e1][e2]` (`01 § 19`) — which is
why `len`, `a[i]` and a `while` over it needed no new code at all. What is new is the order of work:
the buffer is a single allocation, so its length word has to be written before the first element is
compiled, and the elements are expressions that may call. Three steps, then:

1. **The count comes from the source, not from evaluation.** `lit_count` walks from `[` to the
   matching `]` at bracket depth zero and counts commas. A string literal is skipped whole
   (`strbody`), so a `,` inside one is not a separator. `[]` is zero, `[a]` is one, `-1` is a
   bracket that never closes (`check 20`).
2. **One `zeros(n)`, whose answer waits on this compiler's own stack.** `push rax` after the call,
   `pop rax` after the last store: an element is a call in the general case, and a call is free to
   use every register. `zeros` realigns `rsp` for itself and restores it with `leave`, so the pushed
   word is untouched by anything the element does.
3. **Each element is stored at `8 + 8k`** through `[rsp]`, which is the only addressing this needs:
   `mov rcx, [rsp]` then `mov [rcx + disp32], rax`. The displacement is 32 bits, so an array literal
   is not limited to fifteen elements by its own encoding.

**One refusal, with a number.** `["a", "b"]` would store two addresses; this compiler has eight-byte
words and no element type, so `{}` on a read would print the first address where `karat run` prints
the text. That is the one thing this project does not do — two engines answering the same program
differently (`AGENTS.md` rule 14) — so the literal is refused at `check 94` instead. The gate asserts
that refusal with its number, because a boundary that is only written down is a boundary that moves.

**What it still refuses.** An element that is itself an `if` is refused, as `if`-as-a-value is
everywhere in this compiler (`8.19`). The `for` loop and the trailing expression that `examples/index`
also needs are `8.29`.

**Measured** — `bootstrap/karatn/examples/arrays.krt` compiles to a 7,168-byte PE32+ that prints the
five lines the interpreter prints (`3 / 60 / 60 / 0 / 4 99`), identical from stage 0, stage 1 and
stage 2, and `arrays-str.krt` is refused at `check 94` by all three; both are rows of
`bootstrap/karatn.ps1`'s **69/69**.

### 8.29 A range is a counter and a bound, and the bound has no name

`for i in 0..len(xs)` is the loop every crate in this repository is written in, so the subset that
could not lower it could not lower a crate. It is four instructions and one slot:

```
        jmp  L_TEST
L_INC:  i = i + 1
L_TEST: if i >= hi goto L_BRK
        <body>
        jmp  L_INC
L_BRK:
```

`lo` and `hi` are evaluated once, before the jump, and each lands in a frame slot; `continue` goes to
`L_INC` (so it still counts) and `break` to `L_BRK`, through the same `loop_push` the `while` loop
uses.

**The bound is a slot with no name, and that is the whole of the first bug.** Registering it under
the loop variable's own text range looked free — `sym_find` returns the first match, and the counter
is declared first — but `sym_find` returns the **last** declaration of a name, so the body's `i` read
the bound. The loop printed `4 4 4 4` where the interpreter printed `0 1 2 3`, then read one element
past the end, and the trap it raised (`index 4 is out of bounds for length 4`) named a fault in the
comparison that was not there. `slot_new` allocates a slot whose name range is `(0, 0)`; a name has
at least one byte, so no identifier can match it, and nothing else changed.

**Contracts are read past, not proved.** `examples/index` carries `req`/`ens` blocks and this backend
verifies nothing (`12 § 8`), so `parse_fn_at` steps over a `{…}` that follows `req` or `ens`, and
`scan_fns` uses `brace_end` to pair it — without that, the `{` of a contract was taken for the `{` of
the function body and the body was compiled as the contract. Skipping a proof is honest here for the
reason `8 §` gives: this compiler keeps every bounds check, so a contract it ignores cannot make an
image disagree with the interpreter.

**Measured** — `bootstrap/karatn/examples/for.krt` (a sum over a literal bound, a walk over an array
by `len`, a nested pair with `continue`, a `break`, and an empty range) compiles to a 7,168-byte PE32+
that prints `sum 6 / walk 10 / nested 6 / break 3 / empty 0` from stage 0, stage 1, stage 2 and the
interpreter. `examples/index` itself — three array reads, contracts, and `for` — compiles with no C
anywhere to an 8,192-byte image that prints the interpreter's four lines (`by_constant 90 / by_loop 36
/ by_argument 12 / total 138`) from stage 0 and stage 1. `bootstrap/karatn.ps1` reports **69/69**.

### 8.30 `if` is a value, and a cast belongs to its operand

Three refusals, one release, and each of them was a *name* standing where a value or a type was
expected. None of them needed a new instruction.

**`if` as a value.** `fn mean(&self) -> f64 { if c == 0 { 0.0 } else { … } }` is how a function
answers a choice, and this compiler had `if` only as a statement. The value form is the statement's
own three labels: each branch is a block, a block whose last statement is an expression leaves that
value in `rax` (`8.2`), and the one thing a value needs that a statement does not is an answer for
the arm that has none — `0`, which is what an `if` without `else` is worth everywhere else in this
language. `else if` is the same call, one label further along.

**A cast belongs to its operand.** `self.sum as f64 / self.count as f64` divided a double by an
integer and printed `0.000` where the interpreter printed `2.500`: the operator asks
`operand_is_f64` about the text to its right, and that question answered for the *member* —
`self.count`, an `i64` — without ever reaching the `as f64` after it. `member_chain_end` walks
`.name` and `.name(args)` so `cast_end_at` can be asked at the end of the chain, `paren_end` does
the same for `f(x) as f64` and `(a + b) as f64`, and the three sites in `is_f64_at` now ask the
cast before they answer. A cast under a call's name (`f(x)`) is the same bug from the other side and
was fixed with it.

**`self.count += 1;`.** `field_store_at` recognised `v.x = e` and not `v.x op= e`, so the compound
form fell through to expression parsing: `+` was read as addition and `= 1` became the right operand
of nothing (`check 20`). The store is now a read-modify-write in place — receiver parked, right side
computed, field loaded, one operator, answer stored back — which is the same shape `a[i] op= v`
already had.

**The two kind questions look inside an `if`.** `let m = if n > 5 { 1 } else { 2 };` printed `true`,
because `cmp_is_bool` found the `>` in the condition and called the whole value a comparison.
`if_branch_open` finds the first branch's `{`, and `expr_is_bool` and `operand_is_str` ask again
there: the value of an `if` is its branch's value.

**A keyword is a word, not a prefix.** The release that taught this compiler to read `if` as a value
also taught it to misread its own source: `deq` answers about a *prefix*, so a dispatcher written as
`deq(src, p, "if")` said yes to `if_branch_open(src, q)`, and the compiler tried to parse its own
helper name as an `if` expression — `check 21`, at a call site where nothing looked like a keyword.
`kw_at` asks for the word boundary as well, and the five places that ask whether `if` is here use it.
The bug is worth the paragraph because `karatn` had compiled itself for six releases with no function
whose name began with `if`, so the same defect had been sitting in `kw`'s callers all along; only
naming a helper after the syntax it implements exposed it. `kw` itself was always correct.

**Measured** — `bootstrap/karatn/examples/ifcast.krt` prints `-1 1 1 / big mid small / 5.000 /
0.000 / 6 / 1` from stage 0, stage 1 and the interpreter; stage 0 is 375,808 B and the fixpoint is
441,856 B; `bootstrap/karatn.ps1` reports **72/72** with `ifcast` as the fifteenth fixture. What is
still refused on this
path, by name: `str.repeat`, `i64.to_string`, `f64.to_fixed` and `arr.join` — the four runtime
methods `examples/cli-demo` and `vendor/cli` are written in, which is the next layer and not this
one.

### 8.31 A cast in brackets is still a double

`let q = (n as f64);` was the wrong kind of wrong: nothing was refused and nothing crashed. The
value stored was the right eight bytes — the double `100.0` — but the `let` recorded it as an
integer, so `{:.3}` took the integer path, converted the *bits* (`4636737291354636288`) to a double
and printed `9223372036854775.808`. One wrong bit of bookkeeping, and the digits are off by fourteen
orders of magnitude with no diagnostic anywhere.

The bookkeeping question is `f64_scan`, which `stmt_let` asks about the whole initializer. It walks
the text at bracket depth zero and looks at each primary there, skipping anything inside brackets to
be asked separately — but a *leading* `(` raises the depth before the first primary is seen, so every
byte of `(n as f64)` was skipped and the answer was "not a double". Two changes: `tail_cast_f64`
recognises a cast at the end of a bracket group, and `f64_scan` now treats a bracket group as one
primary whose type is the answer to the same question asked inside it. A call's parentheses are not
a group — `f(2.5, 3)` is a double only if `f` answers a double — so the byte before the `(` decides
whether the scan looks inside.

The refusal story is the same as `8.30`'s: `{}` on a double is refused by name, so this expression
printed garbage where an honest compiler prints nothing. `bootstrap/karatn/examples/parencast.krt`
holds the case — a cast in brackets at a `let`, on the right of `-`, inside a loop accumulator, and
in a function that answers a double. Stage 0, stage 1 and the interpreter print `100.000 /
2400.000 / 10.000 0.000 / 1.500`. `bootstrap/karatn.ps1` reports **75/75**.

### 8.32 "Greater" is not "different": the double comparison

`0.0 > 0.5` printed `true` from an image and `false` from the interpreter — the last of the six
operators to be wrong, and wrong in the most expensive direction, because a comparison that answers
"different" for "greater" silently changes which branch a program takes. It was found the way these
things are usually found: a fixed-point formatter written in Karat rounded `2.500` to `2.501` and
`-1.00` to `-1.09`, and the round-half-even test inside it was the only line that could be to blame.

The encoder passed the integer `setcc` opcode through to the double path unchanged. For integers `>`
is `setg` (`0x9f`) and `<` is `setl` (`0x9c`), and both read `sf` and `of`. `ucomisd` leaves `sf` and
`of` clear and puts its answer in `cf`, `zf` and `pf`, where `setg` therefore means "not equal" and
`setl` means "never". The four relational operators now translate into the forms that instruction
actually sets: `>` is `seta`, `>=` is `setae`, `<` is `setb` and `<=` is `setbe`, and the last two are
`and`ed with `setnp`, so an unordered pair (a `NaN`) answers `false` for all four rather than
inheriting the `cf` that means "below".

`bootstrap/karatn/examples/f64cmp.krt` prints all six operators for two pairs, once through a function
that answers `bool`, and takes two branches on doubles; stage 0, stage 1 and the interpreter print
`false true false true false true / true false true false false true / true false false / 3`.
`bootstrap/karatn.ps1` reports **78/78** with stage 0 at **380,416 B**, the fixpoint at **446,976 B**
and the C route at **500,207 B**; `karat check examples vendor bootstrap --deny-warnings` exits 0 over
20 crates and 22 files with **533 functions** and **308 goals**. Seventeen fixtures.

### 8.33 Four methods, and where a digit may live

`vendor/cli` is a table formatter, and a table is written in four method calls: `.to_string()` on a
number, `.repeat(n)` on a string, `.to_fixed(n)` on a double, and `.join(sep)` on an array of
strings. `examples/cli-demo` uses the first three 14 times between them, so a compiler that refuses
them refuses the demo it exists to serve. The first three are lowered now; `join` and a `[str]`
literal are named, still refused, in `§ 8.34`.

Three of them are calls and one is an identity, so the dispatch has one entry point per receiver
kind. `rt_method(src, S, C, slot, q)` reads the kind a `let` recorded in `S[S_SFLAG + slot]` and
hands it to `rt_method_kind`, which is also what a **literal** receiver uses — `2.5.to_fixed(3)` has
no slot, and `expr_prim` decides its kind from the first byte (`"` is a string, an `f64_scan` answer
is a double) before calling the same function. Everything after the `.` is read once: the name
decides the routine, `rt_arg_call` parses the one argument with the receiver parked in a temporary
slot, and the call is `rcx = receiver, rdx = argument`.

`.to_string()` on a `str` is the identity — not an optimisation but the semantics, since
`"hi".to_string()` must answer the same object. On an `i64` it is `__i2s`, which divides by ten and
writes the digits back to front. On an `f64` or an array it is refused by name rather than answered
with a decimal point, because `check 63` is cheaper than a lie.

`__i2s` is also where this delivery's one real lesson is. The first version wrote its digits into the
routine's own frame — `lea r9, [rsp+88]`, then `dec`/`mov [r8], dl` — and every image it produced
printed `[` followed by two NUL bytes and `]`. The digits were correct where they were written and
zero where they were read; the same code with the digits written into the *object* the routine is
about to return printed `42` on the first run. So the twelve bytes of digit buffer live at
`[object+8]`, the routine copies them down to `[object+8]` after it knows the length, and the frame
holds only scalars. A routine that writes to the stack and then calls the allocator is a routine
whose writes are not the compiler's business to prove — and this backend has no way to prove them,
so it does not rely on them. The buffer is 48 bytes for a 20-digit `i64` with room for the sign, the
NUL and slack, and the count word is set last, so a partial write can never be printed.

`__f2s` (already emitted for `{:.N}`) and `__rep` take their arguments the same way. The three
routines occupy labels **20–39** and **100–109**; a program's own labels start at `LBL_FIRST`, which
moved from 100 to **200** so that the runtime's block stays its own. A label number that two names
share is a compiler that jumps into the middle of a routine, so there is one place for the numbers
and no arithmetic on them.

`{}` had to learn one more thing: which pieces answer a string. `rt_is_str` scans a piece at its own
bracket depth for `.to_string(`, `.to_fixed(` or `.repeat(`, and `expr_is_str` asks it first — without
that, `println!("{}", 2.5.to_fixed(3))` was refused with `check 25` (`{}` on a double) while the
value in `rax` was a string the format loop had already built.

`bootstrap/karatn/examples/methods.krt` is the fixture: thirteen lines covering zero, a positive
number, `i64::MIN`, a negative, a three-character repeat, an empty repeat, three doubles at three
different precisions and a receiver reached through a function, a `let`, and a `mut` that changes
between two calls. Stage 0, stage 1, stage 2 and the interpreter print the same thirteen lines.

Measured: `bootstrap/karatn.ps1` reports **81/81** with stage 0 at **412,672 B**, the fixpoint at
**488,448 B** and the C route at **526,321 B**; `methods.krt` is **10,752 B** of image and **98 B** of
output. `karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates and 22 files
with **540 functions** and **310 goals**; `main.krt` is **7,843 lines**, 229 functions, 101 goals.
Eighteen fixtures.

### 8.34 `examples/cli-demo` compiles with no C, and prints the interpreter's 36 lines

The crate this line of work existed for. `karatn vendor/cli/src/lib.krt examples/cli-demo/src/main.krt
cli-demo.exe` writes an image with no C compiler, no `cc` and no shell anywhere in the chain, and
that image prints 36 lines. Once the wall-clock columns are masked — `(0 ms)`, `(recursive, 177 ms)`
— every one of them is the line `karat run examples/cli-demo` prints, byte for byte. § 8.34 used to
be the list of what still stood in the way (`for n in 2..=LIMIT`, `match` as a value, a `[str]`
literal, `.join(sep)`, `bool.to_string()`, the alignment slots); all six are in, and § 8.35 is the
account of the four things the six needed and the three bugs they exposed.

The gate checks it directly: `bootstrap/karatn.ps1` check 15 compiles the two-file unit with stage 0
and compares its masked output against `karat run`'s, because a count of constructs is a claim and a
byte-for-byte diff of 36 lines is a measurement.

### 8.35 Six shapes, four routines, and the three bugs they exposed

**`..=`.** `stmt_for` reads `..`, then asks whether the next byte is `=`, and if it is, the loop
breaks on `CC_G` (143, `jg`) instead of `CC_GE`. The first attempt used `CC_L` (140, `jl`) and
`for n in 2..=5` never ran its body once: `jl` means "leave when the variable is *below* the bound",
which is the opposite question.

**`match` as a value.** `expr_match` evaluates the scrutinee once, parks it in a slot of the current
depth, and emits one compare-and-branch per arm; `_` is the arm with no compare; each `=> { … }` is
a body whose last expression is the arm's value, and an arm that falls off the end leaves 0. Named
bindings, ranges, enums and tuple patterns are refused by name (`check 96`, `check 97`) rather than
mis-lowered — the same rule `12 § 8.8` applies to every other row.

**A `str` constant** is a fourth table (`S_TCONST`, four words per name, `S_NTCONST` = 26) and folds
to the object a literal in that position would have built, at the point the name is read. The
comparison is by *text*, not by offset: `tconst_find`'s first version asked whether the name's start
and end offsets matched, and a name used twice is written at two offsets, so `const RULE: str` was
never found and `{RULE}` came out as `check 21`.

**Three routines, emitted as assembly rather than written in Karat.** `__pad` (label 110) takes an
object, a width and a side and answers either the object or a new one with spaces on the side the
spec asked for; `__b2s` (119) turns 0/1 into `false`/`true`; `__join` (122) sums the element lengths
plus `n-1` separators, allocates once, and copies. They are assembly for the reason § 8.33 gives:
a prelude written in Karat would move every diagnostic byte offset in the file, and appending it
would leave the user's call sites ahead of the definitions.

**Three bugs, each of which printed a wrong answer that looked like a right one.**

*The slot order.* `print_slot` decided how to print a value by asking `expr_is_str` and
`expr_is_bool` about its *text*, and tried the boolean first. `b.to_string()` is a string object
even though `b` is a boolean, so the word printer was handed a pointer: every `false` printed
`true`, and the whole `is_prime(n)` column of cli-demo's table was `true`. The string test now wins,
because a value that is already an object needs no conversion, whatever its text says.

*`as` was a relabel.* `300 as u8` printed 300, where `karat run` and the `c` backend print 44: the
cast recorded a width and then emitted nothing. It now narrows — `and eax, 0xff` (a 32-bit `and`
zero-extends into `rax` by itself) for `u8`/`u16`/`u32`, and `movsx`/`movsxd` for `i8`/`i16`/`i32` —
after the `f64` conversion when there is one. This is the third time a name in the type position was
read as a comment on the value rather than as an instruction about it (`12 § 8.30`, `12 § 8.31`).

*`(1 > 2).to_string()`.* `cmp_is_bool` looks for a comparison at bracket depth zero, and the
outermost bracket hides it, so the receiver was taken for a number and `false` printed as `0`. One
`if`: when the piece begins with `(`, ask the inside.

**One import, and the byte that broke the loader.** `now_ms()` is `GetTickCount64`, the ninth
kernel32 import: `ILT_SIZE` 72 → 80, `HN_SIZE` 114 → 132, one more hint/name pair at 114. The first
attempt grew the block to 130, which is one byte short of `GetTickCount64`'s fourteen characters and
its NUL, and the image died at startup with `0xC0000139` — `STATUS_ENTRYPOINT_NOT_FOUND`, the
loader's way of saying a name it was handed ran into the next entry. § 8.11's rule holds: a table
sized by hand is a table whose last byte is checked by running it.

### 8.36 A `[str]` remembers what its elements are

The last refusal in this compiler's own list was `examples/arrays-str.krt`: `let names = ["a", "b"]`
stored two object addresses in one buffer, and `{}` on `names[0]` printed the first address —
`5368721448` — where the interpreter prints `a`. That is the one failure this project treats as a
defect rather than as a limitation, because it is not a refusal: it is two engines answering the
same question differently and both of them exiting 0 (`AGENTS.md` rule 14).

`KIND_ARRSTR` is the fix, and it is a fourth kind beside `KIND_STR`, `KIND_ARR` and `KIND_BOOL`. A
slot has one word beside its name, and that word already answered "is this a string", "is this a
buffer", "is this a boolean"; a `[str]` is a buffer whose elements are strings, so the same word
answers it. Three call sites:

- `stmt_let` records the kind when the initializer is an array literal whose first element is a
  string (`str_arr_is_lit`: `[`, then `"`). `[]` is not one — an empty literal would say nothing
  about the elements its uses expect.
- `operand_is_str` answers yes for `name[…]` when the slot's flag is `KIND_ARRSTR`, which is what
  puts the read through the string writer instead of the word writer.
- `.join(sep)` accepts `KIND_ARR` or `KIND_ARRSTR`: `[1, 2].join("-")` and `["a", "b"].join("-")`
  walk the same buffer, and only the element's own kind decides how each piece is written.

**`{}` on the array itself is the interpreter's own rendering.** `karat run` prints `[a, bc, ]` for
`["a", "bc", ""]`, so an image that printed an address would be the same failure one level up.
`__astr` (labels 133–141) takes the buffer, sums the element lengths plus two for the brackets and
two per separator, allocates once, writes `[`, the elements, `, ` between them, `]`, and the length
word before any of it. That last detail is the whole routine: `__join` and `__astr` are two passes
for one reason — the length has to be written into the object before a byte goes into it, and it
cannot be known until every element has been measured.

A **number** array was refused by name at first — `check 99`, exit 65, no image — because the
composition it needs is `__i2s` per element and `, ` between them, and `[1, 2, 3]` printed as one
address is the failure rule 14 forbids. That refusal is gone: § 8.37 is the composition, and
`examples/arrays-num.krt` is one of the byte-for-byte rows now.

**Two bugs, and neither was a crash in the interesting case.** `mov rax, [rcx]` was written with
ModRM `0x00` — that is `[rax]`, not `[rcx]` — and the image died with `0xC0000005` on the first
print, which is the easy version. Then, with the addressing right, both lines printed **blank**: the
routine was called before the stream handle was read, and `__astr` uses `rdx` on its way through, so
`WriteFile` was handed whatever the routine left there. The fix is the order — object first, handle
second — and it is the reason the branch reloads `[rbp-16]` after the call instead of keeping `rax`.

The fixture moved with the code. It used to be the gate's one refusal-with-a-number check — exit 65,
`check 94`, no image — and a refusal is only correct while the question has no answer. It is now one
of the byte-for-byte rows: 37 B of output, eight lines, taken from `karat run` before the image
existed, through `["a", "bc", ""]` — the empty element included, because an empty object is where a
length and an address stop agreeing by accident.

### 8.37 A number array prints, a `bytes` says how many, and a struct is refused

Two more renderings, because the interpreter has them and an image that printed an address where
`karat run` prints a list is the same defect § 8.36 closed one level up.

**A number array is `[e0, e1, …]`.** `__anum` (labels 142–150) is `__astr` with one difference: an
element is eight bytes of the buffer, not an object, so each one goes through `__i2s` first and the
length the first pass adds up is the length of the decimal that call answers with. Both passes call
`__i2s`, so a five-element array converts ten times and drops five — one arena, allocated in the
order the two passes ask, and a dropped object costs nothing but the bytes it took. The buffer is
the same one `zeros` makes: a length word, then the elements.

**A `bytes` says `[N bytes]`.** `karat run` prints `[4 bytes]` for `bytes(4)`, not four zeros, and
the two buffers have the same shape — a length word and the bytes after it — so the word beside the
name is what tells them apart. `KIND_BYTES` is the sixth kind, recorded by `bytes_is_buf` (the name
`bytes`, then `(`); `__bshow` (labels 151–153) writes `[`, the count through `__i2s`, and the seven
bytes ` bytes]` as immediates, because a routine has no source text to intern a literal from.
`zeros(3)` and `[1, -2, 300]` keep `KIND_ARR` and print their elements.

**The three kinds are read from the source, not only from the slot.** `whole_arr_kind` answers only
for a bare name, so `println!("{}", zeros(3))` — a buffer written straight into the slot — fell
through to the number printer and printed `123076608`, an address in the shape of a number, exit 0.
`print_slot` now asks `bytes_is_buf`, `str_arr_is_lit` and `let_is_arr` about the expression itself
when the slot does not answer, which is the same three-way decision one level down.

**A struct was refused by name: `check 100`.** `karat run` writes `P { x: 1, y: 2 }`, and this
compiler's struct is a block of one-word fields with no names and no field types in the image —
`p.x` is an offset it computed, not a lookup. Printing the block's address instead would be a wrong
answer that looks like data, so `whole_struct_kind` refused `{}` on a whole struct value
(`examples/struct-print.krt`) while `p.x` kept printing the number it is. The refusal is gone as of
§ 8.49: the type table already knew the field names and their kinds, which is all a rendering needs.

**Three bugs, and two of them printed the wrong thing rather than dying.** `mov byte [rcx], imm8` in
`__bshow` ran with the write position at zero, so the digits overwrote the `[` and the line came out
`123011072 bytes]` — a rendering wrong in exactly one byte, which reads like a formatting quirk.
`__i2s` reads its argument in `rcx`, and `__bshow` left it in `rax`, so the count that printed was
the buffer's address in decimal; `__anum` got away with the same call only because it had copied the
element into `rax` and left it in `rcx` as well. And the label number 151 was already `LBL_BYTES`,
the `bytes(n)` constructor: two `mark` calls for one number, so the call went to the constructor and
printed a buffer's contents as its own count. The fix is a name and not a number — `LBL_BSHOW` —
which is why the label space has a list.

The fixture moved the other way this time. `examples/arrays-num.krt` was the gate's refusal row; it
is a byte-for-byte row now, six lines through `zeros(3)`, a literal with a negative element,
`[7, 8]` written straight into the slot, `zeros(0)`, `bytes(4)` and two arrays in one line. The
refusal row is `examples/struct-print.krt`.

### 8.38 `vendor/math` compiles: an attribute, a contract, a chained call and five float builtins

`vendor/math` is the one library every example imports — `Vec3`, `Ray`, `Rng`, `clamp`, `gamma` —
and until v0.56 `karatn` could not read its seventh byte. Four separate suppressions did the damage,
and the first three were in the parser, not the emitter.

**An inner attribute.** `#![no_std]` is an item-shaped thing that is not an item. The item loop
reached `parse_fn` and answered `check 80`, "expected fn", at byte 7. The first attempt at a fix
called `skip_block`, which looks for the *first* `{` it can see and therefore skipped the `struct
Vec3` behind the attribute. `skip_attr` counts the bracket instead: `#`, an optional `!`, then a
balanced `[ … ]`, which is one word of state and no search.

**A contract between a signature and its body.** `scan_method` — the first pass that puts a method
in the table before any body is parsed — went from the parameter list straight to `skip_block`. A
method carrying `req { … }` or `ens { … }` has a brace of its own before the body's brace, so the
scan stopped after the clause and the next `}` it met was read as the end of the whole `impl`. Every
method written after `Vec3::scale` was therefore missing from the method table, and the failure came
out one method later, in the wrong place: `length`'s `self.dot(self)` was `check 64`, "no such
method". The scan now skips `-> T` and then each clause, in that order, exactly as `parse_fn_at`
already did; three probes — no clause, `req` and `ens`, `ens` alone — went from two failures to
none.

**A call that answers a struct.** `a.sub(b).length()` is `vendor/math`'s `dist` on one line. The
postfix loop only knew how to continue a *name*: a `.` after a call found no struct id and answered
`check 63`, "that is not a struct". A call whose return kind is `KIND_STRUCT + sd` — the word
`ret_kind` already records — now continues into `expr_member` with that id, and the same holds for a
method call (`self.origin.add(&self.dir.scale(t))` needed it too) and for an associated function.

**Five float builtins.** `sqrt`, `abs`, `min`, `max` and `pow`, each lowered to what the machine
actually has:

| call | lowering |
|---|---|
| `sqrt(x)` | `sqrtsd` |
| `abs(x)` | `shl rax, 1` / `shr rax, 1` on a double — the sign bit is the only bit that moves; `sar`/`xor`/`sub` on an integer |
| `min(a, b)`, `max(a, b)` | `minsd`/`maxsd` when either side is a double, `cmp` + `cmovl`/`cmovg` when both are integers |
| `pow(x, y)` | x87: `fyl2x` gives `y·log2 x`, `frndint` splits it, `f2xm1` and `fscale` put it back together |

`pow` is the only one that is not one instruction, and it is the only one with a named deviation:
the x87 unit and libm's `powf` disagree in the last bit on some inputs, so a double printed to
seventeen places may differ between `karat run` and an image, while `gamma` printed with `{:.2}` —
the way the ray tracer uses it — agrees to the last place it prints. That is a difference of
implementation, not of value, and it is written here rather than glossed over.

`is_f64_at` had to learn the same five names, because the *printer* asks it what a slot holds:
`println!("{:.2}", sqrt(16.0))` printed `92233720368547758.08` — the bits of `4.0` read as an
integer, because no `fn sqrt` existed to ask about the return type.

The result is that the library is inside the subset: `karatn vendor/math/src/lib.krt
examples/index/src/main.krt out.exe` compiles a two-file unit and prints `index`'s four lines, and
`examples/accel`'s failure moved from `vendor/math` byte 2960 to its own `.parse()` at byte 2970.
`bootstrap/karatn/examples/math-shapes.krt` pins every shape in this section in one file — the
attribute, the clause, `self.dot(self)`, `dist(a, b)`, all five builtins — and the gate reports
**94/94**.

### 8.39 `str.parse()`: the number a string names, and two refusals beside it

`examples/accel` and `examples/compute` take their sizes from the command line, and the second thing
each of them does is `arg(1).parse()` — so `vendor/math` compiling was not enough to reach either.
`str.parse()` is a runtime routine now (`LBL_PARSE`, 154–159): leading spaces, one optional `-`, then
digits until a byte that is not one, and the answer is the `i64` in `rax`. That is
`str::trim().parse::<i64>()` for the arguments this compiler is given. `parse(10)` — a radix — and a
`0x` prefix are refused by name, because a radix argument changes the answer and a guessed one is the
class of bug this file exists to avoid.

The interesting half is not the routine. `"42".parse()` is a **number in a piece of text that begins
with a string literal**, and `expr_is_str` — the function that tells `{}` what to print — answered
"string" from the literal and stopped. The slot then printed an `i64` as if it were an object: the
image reached `[7 + 8]` and died with status `0xC0000005` on the first `println!`, while the *same
program* printed `42` from `karat run`. `rt_is_num` is the same scan as `rt_is_str` with one name in
it, and `expr_is_str` asks it first: `.parse()` answers a number whatever it was asked of, and a
receiver's kind says nothing about the answer. One line of code, two paragraphs of doc, because the
failure mode — a printed `i64` treated as a pointer, exit code not 0xE100 — is the one that looks
like a compiler bug instead of a type bug.

`examples/accel` and `examples/compute` do not compile, and they no longer stop with
`cannot parse near byte 9408 (check 21)`. The accelerator builtins — `gpu_run`, `par_run`, `cores`
— need a thread pool and an OpenCL loader, neither of which is in an image this file writes, and the
refusal is one sentence at the call site, next to the `ui` refusal and for the same reason: a refusal
that names the thing it refuses is worth more than a byte offset (`12 § 9`).

`bootstrap/karatn/examples/parse.krt` pins it: a literal, a `let`, a sign, spaces on both sides, a
division of the answer and `.to_string().parse()` — six numbers that `karat run` prints first — and
the gate reports **95/95**. What is left inside `examples/` is `physics` on `const G: f64 = 1.0;`
(`12 § 8.26`), `http-demo` on a `.` past a call and the two service crates on their item shapes.

### 8.40 Named float constants, and a negative immediate that was never negative

`const G: f64 = 1.0;` used to stop at `check 93`: the integer scan ended on the `.`, the constant
table held one word with no type beside it, and `;` was not where the parser had left the cursor.
There is now a third constant region, `S_FCONST`, three words per row — the packed name, the decimal
mantissa with the point removed, and the count of fractional digits — and `parse_const` fills it
when the initializer is a digit run, a `.` and at least one fractional digit. A read emits the same
sequence a float literal emits (`emit_f64_const`: `cvtsi2sd`, then divide by `10^p`), and the type
scan asks `fconst_find` before it asks about a local slot, so `{:.2}` and float arithmetic lower the
name through the double path. A decimal exponent (`1e-3`) is still refused as `check 93`: the row is
a mantissa and a non-negative scale, and a signed exponent needs a second scale form rather than a
number parsed half way.

The optional sign is folded into the mantissa, and that exposed a second defect. `mov64` split a
64-bit immediate with `/` and a subtraction; Karat division truncates toward zero, so for `-25` the
high word came out `0` and the low word `0xFFFFFFE7`. The emitted `mov rax, imm64` then held
`0x00000000FFFFFFE7`, and `-2.5` printed as `429496727.10`. `mov_imm` already extracted the two words
with `& 0xFFFFFFFF` and an arithmetic `>> 32`; `mov64` uses the same extraction now. For every
non-negative immediate the words are identical, so no previously correct encoding moved.

`bootstrap/karatn/examples/fconst.krt` pins six lines — a constant in two format slots, addition, a
bare two-decimal value, a negative constant and a subtraction that crosses zero — written down from
`karat run` first. `bootstrap/karatn.ps1` reports **100/100**, and the self-host fixpoint is still
byte for byte at **638,464 B**. `examples/physics` now gets past `G`; its next stop is the
array-of-struct type in `fn positions(bodies: [Body]) -> [Vec3]`: the return-type skip reads an
identifier and leaves the `[`, so the opening brace is missing (`check 83`), and after that
`bodies[i].m` needs an array whose elements carry a struct stride. That is the struct-array row, not
this one.
### 8.41 Type grammar in signature position: `[Body]`, `&[T]`, `<…>`, `::`

`examples/physics` declares `fn positions(bodies: [Body]) -> [Vec3]`. The parameter scan already
skipped to `,` or `)`, but the return type was consumed with one `ident_end`, which stops on the
opening `[`; the parser then looked for the body's `{` while the cursor was still at `[Vec3]` and
reported `check 83`. `type_end` now reads one whole annotation — an optional `&`/`&mut`, a leading
array/tuple group, or an identifier path with `::` segments and balanced `<…>`/`[…]`/`(…)` groups
via `group_end` — and the three signature sites (`ret_kind`, the function scan, the method scan) use
it. Types decide little in this backend (every struct is an address), so this is a parse boundary,
not a new representation: an array of struct still moves as one pointer and its length word is read
by `len`.

`bootstrap/karatn/examples/arrtype.krt` pins the boundary with an identity function over `[Body]`
and `len` of its result; both engines print `0`, and `bootstrap/karatn.ps1` reports **103/103** with
the fixpoint byte for byte at **641,024 B**. The next wall is the value model, not the grammar:
`out.push(bodies[i].p)` needs a growable array whose elements are addresses and an index followed
by `.field`, recorded as the struct-array row (`12 § 8.42` next).

### 8.42 `push`: a growable array with a capacity word

`examples/physics` writes `out.push(bodies[i].p)` — an array of struct addresses that grows while
the loop runs. There was no `push` at all: `.push` fell through `rt_method_kind` and came back as
`check 63`, "that is not a struct". `.pop`/`.clear` were refused *by name* on the C side
then (`12 § 8.7`; lowered in v1.30, `12 § 8.110`), and the alias stance says a growing array must be legal in both engines
or in neither; `karat run` and the C backend already both accept `push`, so the direct backend was
the one out of step.

An array object is now `[capacity][length][elements]` and the pointer every reader holds is the
**length** word, so `len`, `a[i]`, `a[i] = v` and a `for` over it kept their encodings exactly.
`zeros`/`[...]` allocate one word more and write the capacity; `LBL_PUSH` (`rcx` = array, `rdx` =
value, `rax` = the array to keep) writes in place when `length < capacity` and otherwise doubles the
capacity (`cap*2 + 4`), allocates a fresh zeroed buffer, copies the old elements and appends. Growth
is amortised: the copy happens on a doubling, not on every push. Nothing is ever freed — the arena
is a bump allocator and the old buffer is left to it, which is the same stance `LBL_ALLOC` already
takes for every string this compiler builds.

The one new thing at the emit site is the **write-back**: `push` is the only method whose receiver
changes identity. `rt_method` therefore handles `name.push(expr)` itself, stores the pointer
`LBL_PUSH` answers back into the receiver's slot, and leaves `0` in `rax` — `push` answers unit, as
it does in both full engines. Every other method still goes through `rt_method_kind` unchanged.

A bug worth recording, because it is the shape of every hand-written encoding here: the copy loop
loaded the old element with modrm `0x44` (`mov rax, …`) while the next instruction stored `rdx`. The
fixture printed `0 1 2 3 104 105` — the *indices* — because the element slot received the loop
counter. One byte, `0x44` → `0x54` (`mov rdx, …`), and `objdump` on the emitted image is what found
it; the source reading was correct six ways and the machine code was not.

`bootstrap/karatn/examples/push.krt` is the fixture: one hundred `i*i` pushes from an empty array
(five doublings), then two string pushes and `.join("-")`. Expected output is what `karat run`
prints: `100 / 0 / 2500 / 9801 / ka-rat / 2`. `bootstrap/karatn.ps1` reports **106/106** and the
fixpoint is **654,336 B**; `tests/native.ps1` 24/24; `tests/run.ps1` 6/6; `tests/agree.ps1` 19/0;
`bootstrap/selfhost.ps1` the C fixpoint at 134,450 B and 4/4; `bootstrap/ladder.ps1` 7/7.

One row was still a wall when this landed — `bodies[i].p`, an index followed by a field, which
needs the *element* struct id an array did not carry — and `12 § 8.43` is that row. `push` itself is
complete for elements of one word: a number, the bits of a double, the address of a string, the
address of a struct.

### 8.43 `bodies[i].p`, `{}` on a double, and a digit buffer that lived under `rsp`

`examples/physics` reads a field of an element — `bodies[j].p.x`, `out.push(bodies[i].p)` — and the
direct backend had no answer for `bodies[i]`: `.p` on an index came back as `check 63`, "that is not
a struct", because an array carried no idea what its elements were. It carries one now.

- `KIND_ARR_SD = 1000 + sd` is "an array whose elements are struct `sd`"; `sym_arr` accepts every
  kind `>= KIND_ARR` and `sym_arr_sd` answers the id or zero. Four paths produce it: a declared
  parameter (`bodies: [Body]`, `ty_kind`'s `[` branch), a literal (`[Body { … }, …]`, `arr_lit_sd`),
  a call whose declared return type is an array of structs (`figure_eight()`, `expr_call_kind` into
  `fn_ret_kind`), and an element that is itself a call or an associated form (`mk(..)`, `V::assoc(..)`).
- `expr_prim0` reads `name[` into `index_read`, asks `sym_arr_sd`, and when a `.` follows hands the
  element id to `expr_member`. `expr_member`'s field branch used to recurse unconditionally, which
  turned `bs[0].p` at a line end into `check 63`; it peeks for the dot first now and is guarded by
  `fk < KIND_ARR_SD`, as are the two `fn_ret_kind` call sites it reaches.
- `lit_count` counts a trailing comma correctly (`[a, b,]` is two elements), and `expr_call_kind` is
  what lets `let mut b = figure_eight();` remember its element type: `let` takes the kind a function
  declares as well as the kind a literal shows.

The double printer is the other half. `{}` on an `f64` was refused by name (`check 25`) and the
`{:.N}` path prints a fixed number of places, so a physics line said `dt 0.001000`. `LBL_F2SH`
(164–171) prints the shortest decimal that reads back as the same eight bytes: for N = 0, 1, … it
takes `mant = round(|v| · 10^N)`, divides it back by `10^N`, and stops at the first N whose division
lands on `|v|`; trailing zeros of the fraction are then dropped, and N = 0 keeps every digit, which is
why `1000` does not lose a zero. `LBL_F2S` (27) is the fixed-point printer underneath it.

`karat run` prints an *integral* double as `1.0` and not `1` — `fmt_float` in `interp.rs` is `{:.1}`
when `f == f.trunc() && f.abs() < 1e15` — so `LBL_F2SH` appends those two bytes at its `DONE` label
(198) when N came back 0 and the mantissa is below `1e15`, and stops appending past that line, where
the interpreter prints `{f}` and no point at all. `1.0 / 0.0 / 100.0` are the three cases
`bootstrap/karatn/examples/arrstruct.krt` pins, beside `dt 0.001` and `-1.25`.

Two bugs found on the way, both worth their line:

- The digit buffer in `LBL_F2S` was `[rsp + 168]` — one word below `rbp - 8`, which is the slot the
  *bits* live in. Sixteen digits ran down over slots 16 and 24 (N and the sign), so
  `2.718281828459045` printed `.281828459045`: the leading digits were still written and had been
  overwritten with a zeroed frame by the allocator call below them. The buffer moved inside the
  frame, `[rsp + 96]` (`rbp - 80`), below every local. `to_fixed(15)` had been quietly wrong since
  it was written, and no fixture had ever asked it for more than four places.
- `LBL_F2SH_DONE` was given id 172, which the "172–199 are free" note said was free and which
  `LBL_TRIM` had taken two deliveries earlier. The first run of `.0` crashed on `0.5`: the jump went
  into the trim routine's prologue with this routine's `rbp`. `Select-String '^const LBL_'` for a
  repeated id is one command and found exactly this one; the range is not a check until it is one.

`bootstrap/karatn.ps1` also compiles two whole crates now and compares them with `karat run`,
wall-clock numbers aside: `examples/physics` (three files, 100 RK4 steps) and `examples/http-demo`
(two files, 33 lines of request table) — **114/114**. The physics image is 39,424 B and agrees with
the interpreter's 6,326-step run line for line; http-demo's 32 lines are the interpreter's bytes.

`bootstrap/karatc` had a table sized for the only file that had been fed to it, again: `FN` held
1,280 words at five words a function and `karatn/src/main.krt` now declares 259 of them, so the
function table ran into the const table and `karatc` stopped at `index 6400 is out of bounds for
length 6400` — the end of `S` itself. The layout is `SYM 16 / SF 8208 / FD 8720 / FN 10768 /
CN 16912 / FT 18960 / CLS 18976 / NS 20512` now, and `karatc` writes **375,957 B** of C for `karatn`
where the C-route compiler writes the same bytes, which is what `tests/agree.ps1` and
`bootstrap/ladder.ps1` check rather than assume.

The chain is checked one link further than it was: `bootstrap/karatn.ps1` section 8b compiles that
375,957 B of C once with `cc`, and the `karatn` that comes out must write the same **728,064 B**
image stage 0 wrote — a compiler whose tables were sized by reading a 259-function file, built with
no C compiler anywhere in its own build, then handed the largest source in the repository. It takes
156 s against stage 0's two, because `karatc` writes the checked arithmetic and the `krt_at` calls
that `karatn` proves away: the same source, a slower compiler, the same bytes (`12 § 8.43`, Pass 87).

### 8.44 `karatc` reaches `physics` and `http-demo`: `push`, a receiver's tag, and `&` of a temporary

Gate 13 was 3/3 until this delivery and its `$built` table carried the reason: "karatc has no element
type for `[Body]` … karatc does not lower `str.split` yet". Both rows are gone; the table is **5/5**
(`index`, `cli-demo`, `gui-demo`, `physics`, `http-demo`), each compiled by the compiler in
`bootstrap/karatc`, linked once by `cc`, and printing what `karat run` prints — 20 lines for the
three-body orbit including `max |dE/E| 1.46e-13`, 33 for the request table.

The first bug was not a missing feature but a collision in the type encoding. `[Body]` is
`TY_ARR + TY_STRUCT + sd` = 3000 + *id*, and `TY_REF` was **3000**, so an array of structs tested as
a reference: `positions(bodies: [Body])` was declared `krt_str* bodies` and `(bodies).n` was a field
of a pointer. `TY_REF` is 100000 now, above every type that is built by addition, and `&[T]` is
printed as the array itself — one word of pointer to a `{ p, n, c }` buys nothing.

Then the four lowerings `physics` and `http-demo` needed, none of them new obligations:

- **`push`** — `krt_arr_push(&lv, &elem, esz)` was already in the runtime; the emitter is what was
  missing. The element's width comes from the *pushed value*, not from the array, because
  `let mut out = [];` has no element type until something is pushed into it; `nd_a(N, args)` is the
  first argument, and typing the list node instead of its head is how the first attempt produced
  `(int64_t){ … }` for a `Vec3`.
- **the receiver's tag** — a method declared in an `impl` printed `struct S_Vec3* self` while the
  struct itself was `struct S_f0_Vec3` (file 0, `print_pfx`), so `gcc` reported "conflicting types"
  and "invalid use of undefined type": `print_params` asks `print_pfx` now. `self`'s type is
  `TY_REF + TY_STRUCT + S[S_IMPL]`, not the value — `self.dot(self)` passed a struct where the
  prototype wants a pointer.
- **`&expr` of a temporary** — `self.sub(&n.scale(2.0 * …))` has no address in C. The value is
  materialised as a one-element array and the element's address is taken:
  `&(Vec3[1]){ expr }[0]`. The plain `&(Vec3){ expr }` is **refused by gcc** — a braced initialiser
  for a struct is read as one initialiser per member, so the first member (`double x`) is handed a
  `Vec3`. The array form is the one C accepts, and it is what a method whose receiver is a value
  (`v.neg().length()`) uses too.
- **`min`/`max`, `pow`, `abs`, `split`, `contains`, `starts_with`** — the C downstream already had
  these names in its builtin table but called functions the header does not define: `krt_min`,
  `krt_max`, `krt_pow`, `krt_contains`, `krt_starts_with`. They are inlined now, the way `cgen.rs`
  inlines them: a conditional operator, libm's `pow`, `strstr`, a `strncmp` of the second string's
  length. `abs` on a `f64` is `fabs`, and `abs`/`min`/`max` keep their argument's type, because
  `abs(energy(b, eps) - e0) / abs(e0)` typed `i64` divided integers and printed a perfect
  integrator's `0` where the interpreter printed `1.46e-13`.

`karatc` writes 22,197 B of C for `physics` and 14,050 B for `http-demo`, and 137,796 B for itself
(the 134,455 B of the last delivery grew by the three lowerings, and the C route and the direct
route still write the same bytes for `karatn`, 375,957 B, which is what `tests/agree.ps1` and
`bootstrap/ladder.ps1` check).

One gate rule changed with them, and it is a rule about *refusals*: `tests/agree.ps1` compared the
two engines' stderr exactly, and two refusals that used different sentences counted as a failure.
They are different front ends (`12 § 8.13`), so a refusal now agrees when both exit 65 and both say
why — the sentences are printed side by side, and a crate that one engine accepts and the other
refuses is still a failure. `karat build` itself is untouched: `gui-demo` still draws, `compute` and
`accel` still call the device, `raytracer` still traces.

### 8.45 `karatc` reaches `raytracer`: a capture is a slot, and an empty literal learns its element

Gate 13 is **6/6** now — `raytracer` is the sixth row — with 2/2 still built by the `c` backend alone
and four crates still refused by name. The crate needed two things, and only the second is a
feature of the language rather than of this compiler:

- **an empty array literal's element type.** `let mut img = [];` is typed `[i64]`, because a literal
  with no elements has to have some type; the first `img.push(v)` says otherwise. Until it did,
  `let v = img[k]; v.x` emitted `(v).x` and `gcc` answered "request for member 'x' in something not a
  structure". `learn(src, T, S, tok, ty)` refines the nearest binding of that name *in place*, and
  only when its type is `TY_UNK` or an `[i64]` array; `push` calls it when the receiver is a path and
  the pushed value is not an `int64_t` (`12 § 4.3`).
- **captures.** C has no closures and `krt_app_on_draw` takes a function pointer with no context, so
  `|canvas: &mut Canvas| { … }` reading `img`, `w` and `canvas_h` from the frame it is written in
  was three undeclared names inside `krt_draw_1`. A file-scope
  `union krt_cap_u { int64_t i; double d; krt_str s; krt_bytes b; krt_arr a; krt_color c;
  krt_rect r; struct S_f0_Vec3 st0; … }` names every type a capture can have, and it has to live
  there: only the emission point after the structs and before the first body knows them all, and both
  the function that fills a slot (`fn_main`) and the one that reads it (the last function in the
  file) must see one declaration. One `static krt_cap_u krt_cap_<closure>_<k>;` per *possible*
  capture follows, where the count is the body's identifier count — an upper bound, so a unit pays
  for the names it writes and not for the ones it captures. The call site becomes a comma
  expression, `(krt_cap_1_0.a = img, krt_cap_1_1.i = w, krt_app_on_draw(app, krt_draw_1))`, and the
  body opens with one `krt_arr img = krt_cap_1_0.a;` per capture, declared into the symbol table so
  that every read below it is typed the way any other read is.

  Two things this deliberately does not do, both named rather than discovered later: a captured name
  that the body **writes** writes to the local copy and not back to the slot, and a captured
  **reference** is refused by name (`on_draw` cannot capture a reference) — a pointer to a slot plus
  a dereference at every read buys nothing for the crates in this repository, and `raytracer`
  captures an array, an `i64` and an `i64`.

`karatc` writes 20,678 B of C for `raytracer`, and its binary writes 379,621 B of P3 to stdout: the
same 100 lines `karat run` writes, the pixel data compared byte for byte, because for this crate the
picture *is* the answer.

One gate rule gained a field. Gate 13 ran the evaluator without `--`, so the arguments of a `$cases`
row were read as the evaluator's own options: `raytracer` was handed nothing, rendered its default
168 × 96, and the gate reported a mismatch on a binary that was correct. `sep = $true` on the row
puts `--` between the crate and its arguments, and the gate now catches exactly the difference it was
written to catch.

### 8.46 `{{` and `}}` in a format string are one brace — including in an image

`karatc` writes a union of every type a capture can have, so its own source says
`print!(" }} krt_cap_u;")`. The C route turned that into `}` and the direct route into `}}`, and
gate 11 (`tests/agree.ps1`) caught it the only way a self-hosting gate can: `gui-demo` came out
12,593 B from one build of `karatc` and 12,592 B from the other, on the same source, with the same
exit status and the same stderr.

The bug was in `karatn`'s reader, not in the escape. `karat run` has always decoded `{{` and `}}` to
one brace each — a format string that cannot spell a brace cannot print a table, a rule, or a
generated program, which is what this compiler does for a living. An image wrote both bytes, for a
reason that reads as an accident in hindsight: the reader met `{{`, noted "`{{` is text, not a slot",
skipped two bytes and left the pair inside the piece it was about to copy.

The fix is that the piece for an escaped brace is the **first byte of the pair**: flush what came
before, copy the range `[i, i+1)`, and skip two. One brace is one byte of source, already decoded by
`dbyte`, so the escape needs no decoder of its own — and `}}` is handled by the same branch, which
had never been written at all (`12 § 8.11`).

`bootstrap/karatn/examples/braces.krt` is the fixture and `braces` is its row in gate 9: six lines
of `a{b}c`, `{7}`, `{}`, `x } y {lit}` and `{{7}}` — the last one showing that a doubled pair stays
doubled only when the source doubles it, not when the printer forgets to halve it. Stage 0, stage 1,
stage 2 and the interpreter print the same six lines.

### 8.47 `par_run` and `gpu_run` are lowered; the kernel is the one thing `karatc` leaves to the runtime

`compute` and `accel` were the last two rows of gate 13's `$built` table — the crates the `c`
backend built and `karatc` refused — and both were refused by a single name: `par_run`, `gpu_run`.
The table is empty now, and gate 13 says so: **8/8 crates compiled by `karatc` and identical to
`karat run`, 0 built by the `c` backend, 4 refused by name.**

Three calls and one type, all in `karatc`:

| source | emitted C |
|---|---|
| `cores()` | `krt_cores()` |
| `par_run(lo, hi, n, work)` | `krt_par_run(lo, hi, n, fx_<file>work)` |
| `gpu_run(lo, hi, n, work)` | `krt_gpu_run(lo, hi, n, "", fx_<file>work)` |
| `gpu_device()` | `krt_gpu_device()` |

`ty_of` gained `par_run \| gpu_run -> TY_I64`, because the sum both return is an `i64` and the
`ty_of` table is what decides how a value is printed and narrowed. The fourth argument of a call is
the last one, and the last one is the head of the parameter chain (`emit_list` prints `nd_b` first
and the head last), so `nth_arg(N, head, i)` walks `nd_b` down to element `i` and the callee name is
`emit_fn_ref` — the same `<file prefix><name>` a direct call writes.

**The one named deviation is the kernel.** `gpu_run` hands `krt_gpu_run` an **empty program**, and
`krt_runtime.h`'s `krt_gpu_run` calls `krt_ocl_start(src)`, finds nothing to compile, and falls back
to `krt_par_run` — behaviour that section already documents for a machine with no device, and the
reason `KARAT_OCL_LOG=1` exists. So a `karatc` binary computes the same sum over every core, and
`accel`'s last line still reads `agree    one answer, three engines`, because the three answers were
always required to be one number.

Translating a Karat kernel to OpenCL at token level is what `karatc` does **not** do, and the
refusal is deliberate: `cgen.rs`'s `opencl_program` works from a parsed body with types in hand, and
a token-level translator cannot tell a `let`'s type — it would emit `<` where the kernel meant `<`
on a `float`, compile it, and return a different number. `AGENTS.md` rule 1 and the `00 § Open`
procedure both say what to do with that: name it, do not approximate it. The device path stays where
it already works, in `karat build` (`12 § 9`).

`gpu_device()` is lowered for the other direction: it makes a `karatc` binary print the device it
actually found (`GeForce RTX 3060 Laptop GPU` on this box), which is the truth about the machine
rather than about the compiler, and the evaluator prints `none (interpreter)` because it has no
device. That is the one line gate 13 masks, with `mask = '(?m)^device\s+.*$'` on the row and the
reason in the row's comment — a masked line is a named difference, not a hidden one.

Measured, this delivery: `karatc` writes **13,661 B** of C for `compute` (`vendor/math` + main) and
**10,319 B** for `accel`; `cc -std=c11 -O2` builds both; both exit 0; `compute`'s stdout is
`karat run`'s **byte for byte with no mask at all** (`same=True`), and `accel`'s differs in exactly
the two lines the row allows — `device`, and the three `ms` figures, which the gate has always
masked for every crate.
### 8.48 The accelerator builtins in an image that has no threads and no loader

`12 § 9` gives the language four names — `cores()`, `par_run`, `gpu_run`, `gpu_device()` — and asks
all of them for one integer. `bootstrap/karatn` refused all four by name, and its sentence was
honest about why: a thread pool and an OpenCL loader are library code, and this compiler's runtime
is instructions. It is the same argument that kept `ui` out (`12 § 8.25`), one level down: not
grammar, not types, but a *host*.

`compute` and `accel` are the two crates that need them, and both now compile with **no C anywhere**
— gate 9 is **121/121** with two rows that did not exist before: `compute` prints the interpreter's
eight lines byte for byte, and `accel` agrees on the one number its whole crate is about after the
`device` line is masked.

**The split is the evaluator's, in 128 bits.** `par_run(lo, hi, n, work)` becomes a loop over
`n` pieces; each piece is `lo + span * i / n` to `lo + span * (i + 1) / n`, which is
`chunk_bounds`'s expression (`tools/karat/src/interp.rs`, `cgen`'s `krt_chunk`). The product is the
one-operand `imul` — `rdx:rax` is the whole 128-bit product — and the division is `idiv` on that
pair, so a span near `2^63` multiplied by `n` cannot wrap. A 64-bit `imul` and a 64-bit `div` would
have been simpler to emit and would have answered a *different number* for a large enough span,
which is the one failure this project does not ship.

**The fourth argument is a name, and it stays a name.** `work` is not evaluated: the emitter
resolves it with `fn_find` and emits `call rel32` to its label inside the loop. A language with no
function values cannot pass one, so the call site is the only place the address is needed, and it
is known before the code is written (`12 § 9`'s "`work` is a path, not a value", made mechanical).

**The deviation is stated, not implied.** The pieces run one after another. An image has no
`CreateThread` runtime and no `dlopen`, and the sum of the pieces does not depend on whether they
ran at once — `seq`, `par` and `gpu` are the same integer in the image because `12 § 9` requires the
decomposition to belong to the program and not to the machine. The *columns* time three different
things in `karat build` and one thing three times here; gate 9 masks the three `ms` figures, and
`bootstrap/karatn.ps1` says so on the row rather than in a commit message. `gpu_device()` answers
`none (karatn)` — the truth about *this* engine — where the evaluator answers `none
(interpreter)` and a `karat build` binary names the GPU it found; that line is the second masked
one, with its reason on the row.

**One new import, and the table that pays for it.** `cores()` is
`GetActiveProcessorCount(ALL_PROCESSOR_GROUPS)`: a number a program prints about the machine should
be the machine's answer (`AGENTS.md` rule 10), not a constant this compiler chose. That is the tenth
kernel32 import, so `ILT_SIZE` 80 → 96, `HN_SIZE` 132 → 158 (the new hint/name entry is 26 bytes at
offset 132), and the image grew 12,800 B for it. The direct backend's whole import list is now
`GetStdHandle`, `WriteFile`, `ExitProcess`, `VirtualAlloc`, `ReadFile`, `CreateFileA`,
`CloseHandle`, `GetCommandLineA`, `GetTickCount64`, `GetActiveProcessorCount` — ten calls, and no
C runtime under any of them.

**The defect this found is the one the project has met before.** `println!("device   {}",
gpu_device())` printed `123404416` — the address of the string object — because `{}` decides between
"write the bytes" and "write the number" by scanning the piece, and the scan knew `arg`, `read_file`,
`substr` and the four methods, not `gpu_device`. `operand_is_str` knows it now. This is R57-01's
species (a `str` parameter printed its address) and R89's: the parser's type state is thin enough
that one missing name turns a string into a pointer with no diagnostic at all.

**The two direct backends have crossed.** `karat native` — the Rust one, the column table in
`12 § 8.8` — still refuses both crates (`E-0001`, "this expression form is not in the direct subset
yet"), because its `expr` has no arm for a call whose result is a chunk sum. The compiler written in
Karat lowers them. That is not a claim about which is better: it is the shape of `12 § 8.11`'s ladder,
in which the language is now sufficient to write a backend that reaches further than the one that
bootstrapped it, and what remains on `karat native` is a row in a table rather than a hole in the
language.

**Measured.** `karat check bootstrap/karatn --deny-warnings` reports **262 functions and 129 goals**
from one file of 11,194 lines; `bootstrap/karatn.ps1` **121/121**; stage 0 is **617,984 B** through
`karat native`, the fixpoint **744,960 B** from the pipe, from an argument, from the compiler's own
`write_bytes` and from the C route (`karatn-c.exe` **671,724 B**); `karatc` writes **383,623 B** of C
for `karatn`, and `bootstrap/ladder.ps1` is 7/7.


### 8.49 A whole struct prints, and three engines agree on the text

`karat run` prints `P { x: 1, y: 2 }` for `{}` on a struct. Two of the three engines could not. The
image refused it (`check 100`, § 8.37), and `karat build` — the *mature* backend, the one that has
been compiling this repository since v0.16 — emitted `krt_put_s(p_2, 0, 0)`: a `struct S_P` handed
to a function that takes a `krt_str`, so `cc` rejected the C and the crate did not build at all. A
refusal is an answer; that was not one. Both are closed, and the number to watch was never the
address — it was that the type table already held the two things a rendering needs, the field names
and the kind of each.

**In the image, the rendering is written to the stream in pieces.** `struct_sd_at` answers which
`struct` an expression names (the same walk `whole_struct_kind` did, returning an id instead of a
boolean), and `struct_render` writes `Name`, `" { "`, each `name: value`, and `" }"` through
`__wstr`, one object at a time. Nothing is concatenated into a big string, so a block's address has
no path to the line even if a converter is wrong. A field's kind chooses the printer: `__i2s`,
`__b2s`, `__f2sh`, the object itself for a `str`.

**A block inside a block moves into a frame slot and recurses.** The field is an address; it is
stored at `bs + 8*(depth+1)` and `struct_render` is called on that slot, so `Outer { tag: t, inner:
Inner { v: -3 } }` prints as itself rather than as one word. `depth` is bounded at eight — deeper
than any source this subset has been handed — and the bound is a `check 100`, not a stack overflow.

**Two field kinds were lies and one was missing.** `ty_kind` answered `KIND_ARR` for `[str]` and for
`bytes`. The first printed `Names { names: [5368730200, 5368730216], n: 2 }` — element addresses in
the shape of numbers, exactly the failure § 8.19 and § 8.37 were about, one level in; the second
printed a buffer's elements where `karat run` prints `[3 bytes]`. They are `KIND_ARRSTR` and
`KIND_BYTES` now. The second consequence is the interesting one: the moment `[str]` told the truth,
`s.push("ka")` stopped parsing (`check 63`) because `sym_arr` knew `KIND_ARR` and `[Struct]` and not
`KIND_ARRSTR` — a slot that holds an array was being asked a question with three answers and
answering two. It answers three now, and `bytes` is deliberately still outside: its `x[i]` is
`byte_at`, not a word load.

**`{:?}` is Display, and it was a refusal.** The spec parser accepted a width and a precision and
answered `check 98` for everything else, `?` included — and `println!("{:?}", p)` is the form a
reader reaches for first. The interpreter prints the same text for `{}` and `{:?}` (`fmt_float` in
`interp.rs`, and `01 § 19` lists no Debug-only rendering), so `?` is the empty spec and costs one
comparison.

**A width on a struct is still refused, by number.** `[{:>6}]` on a block is a padded rendering and
padding is a string operation this compiler has no rule for; `check 98` says so, and gate 9 has the
row (`stage 0 refused a field width on a struct ... (check 98)`) rather than the claim.

**The `c` backend renders it with the string builder `format!` already has.** `show_structs` writes
one `krt_show_S_<n>` per struct — prototypes first, because a field may be of a type declared further
down — and each is `krt_buf_init`, the name, `name: `, one `krt_buf_*` per field, ` }`, `krt_buf_take`.
A nested struct and an array field call the same rendering one level down; `str_of` names them, so
`{}`, `format!("{}", p)` and `{:<40}` all reach it through the one function every print site already
calls. The array renderings are three runtime functions (`krt_show_i64_arr`, `krt_show_f64_arr`,
`krt_show_str_arr`) plus `krt_show_bytes`, which is also what `{}` on a whole array now prints — the
same defect as the struct's, found in the same hour, `[1, 2, 3]` where `cc` had been given a
`krt_arr`.

**And the sentence about a double.** `{}` on an `f64` is `fmt_float`: an integral value below `1e15`
keeps its `.0`, so `1.0` does not print as `1`. The image had that rule in `__f2sh` since § 8.43; the
`c` backend printed `1 2.5 100` where `karat run` prints `1.0 2.5 100.0`, and had since the first
float. `krt_f64_disp` is the rule in one place and the three printers call it. That moved
`bootstrap/karatc/tests/t03-struct.expected` from `len2 25` to `len2 25.0`: the old text pinned a
wrong answer, which is what rule 9 exists to catch, and the new text was taken from `karat run`
before the compiler was run.

**The bug worth remembering is the one that printed the right thing.** The first version wrote the
whole rendering to the stream and then fell *through* to the object path, which handed the block to
`__wstr` as if it were a string object: `P { x: 7 }` came out, every byte of it correct, and the
process died with `0xC0000005` afterwards. A rendering that is right and a program that is dead is
harder to read than a wrong line, because the line says the feature works. What found it was
`objdump -d` on a three-line fixture: after the last `call __wstr` the code kept going into
`mov [rbp-16], rax` with `rax` holding the byte count.

**Measured.** `karat check examples vendor bootstrap --deny-warnings` is **589 functions and 352
goals** over 20 crates; `bootstrap/karatn.ps1` is **124/124** with `struct-print.krt` as a
byte-for-byte row and the width refusal beside it; stage 0 is **624,128 B** (266 fns, 619,177 B of
x86-64), the fixpoint **751,616 B**, `karatn-c.exe` **675,995 B**; `bootstrap/selfhost.ps1` the C
fixpoint at **149,493 B** with 4/4; `bootstrap/ladder.ps1` **7/7**; `bootstrap/subset.ps1` 8/8 + 4
refused; `tests/agree.ps1` 19 checks; `bootstrap/gui.ps1` 14/14; `tests/proofs.ps1 -Fuzz 30` 10
crates / 112 comparisons / 0 failures. `bootstrap/karatn` is 11,317 lines and 266 functions.
### 8.50 `karatc` prints the same struct — and refuses by name what it cannot render

v0.68 taught two engines to print `P { x: 1, y: 2 }`. The third, `karatc`, answered **exit 0** with
603 bytes of C that contained no print at all: `println!("{}", p)` reached `put_head`, whose chain of
type tests ended in the integer printer, so the block went to `krt_put_i64(p_1, 0, 0)` — an
`int64_t` parameter handed a `struct S_P`. That C is not C, so the crate did not build; but the
compiler had said nothing and the failure landed in `cc` as a type error inside generated code. A
refusal is an answer — the image refused this with `check 100` until § 8.49 — and silence is not one.
It is the third instance of the same species: the fallthrough of a printer's dispatch is a decision,
and in this file it had never been made.

**One renderer per struct, written by `karatc` in the language it compiles.** `emit_shows` walks the
struct table twice — every prototype first, because a field may name a struct declared further down,
then every body — and writes `static krt_str krt_show_S_<n>(struct S_<n> self)` as `krt_buf_init`,
the name, `" { "`, one `krt_buf_*` per field, `" }"`, `krt_buf_take`. A field's printer is chosen by
its `TY_*`: `krt_buf_f64`, `krt_bool_str`, the object itself for a `str`, `krt_show_bytes`, a
recursive `krt_show_S_<m>`, or one of `krt_show_i64_arr`/`f64_arr`/`str_arr`. Literals go through
`buf_lit`, which emits `krt_buf_add(&b, "…", N)` with `N` counted at emission time — `karatc` already
holds each literal's bytes, so the runtime is never asked for a length and no escape rule has to be
written on both sides.

**The empty struct is the test the separator has to pass.** `E {  }` — name, `" { "`, `" }"`, no
field — is what `interp.rs` prints, and it is what catches a `", "` written unconditionally. The
separator is a `first` flag, so `P { x: 1, y: 2 }` has one and a one-field struct has none.

**What cannot be rendered is refused by name, in `karatc`'s own words.** A `Color` or `Rect` field, a
canvas handle, an array whose element type has no array renderer, and a struct whose field type the table
does not hold all reach `show_refuse`, which does `S_NERR += 1` and prints one `eprintln!` —
``karatc: a printed struct field `bg`: a Color or a Rect has no rendering here (12 § 8.50)``;
the compile then ends the way every `karatc` refusal ends — `N error(s) — no C written`, exit 65.
That is where the two backends' refusals differ in kind rather than in content: `cgen` refuses in
Rust and the reader sees a diagnostic, `karatc` refuses in the sentence it prints, and gate 13's
refusal table is where those sentences are read.

**`put_head` grew three branches, and the parentheses became one predicate.** A struct, a `bytes`
and a whole array are rendered values whose head is `krt_put_s(krt_show_…(` and whose tail is
`), w, p);`. `put_tail` used to decide the closing `)` by asking whether the argument was a `str`;
four more kinds make that a list, so the list is `paren_ty` — bool, bytes, struct, and
`TY_ARR..TY_REF` — and every call site asks it instead of answering for itself. A width on a struct
prints the text unpadded, which is exactly what `karat run` prints, because width is a pad on a
string and this compiler has one print path.

**Two traps, both worth the paragraph.** A `{` in `karatc`'s own source is a format slot: this file
is compiled by `karat build`, whose format parser read `print!(" {")` as a slot that never closes and
reported `unterminated { in a format string`. The renderer writes `print_char(123)` /
`print_char(125)` with the reason beside them; the `{{` form this source uses elsewhere
(`print!("[1]){{")`) could not carry a string that also ends in a brace. And `gcc` reported
`krt_show_i64_arr` as an implicit declaration with its definition in plain sight, because
`#include "krt_runtime.h"` searches the *includer's* directory first and `%TEMP%` held a
37,481-byte copy of that header from 12/21. A diagnostic naming a symbol the header defines is a
question about *which* header.

**The fixture is the gate, and its expectation came from `karat run` first.** `t03-struct.krt` now
declares `Tag` and `Row` (`at: Vec2`, `tag: Tag`, `ok: bool`, `xs: [i64]`, `names: [str]`) and prints
a nested value, `[{:>6}]|{:?}` on a block, and `{} {}` on an array and a `bytes`: six lines, 224 B,
taken from `karat run` before either Karat compiler ran (rule 9). `bootstrap/selfhost.ps1` compares
that text against stage 2's own binary, so one expectation is checked against three engines.

**Measured.** `karat check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates /
22 files / 596 functions / 355 goals** — the rise from § 8.49's 589/352 is seven functions in
`bootstrap/karatc`, which is **4,515 lines / 136 fn / 78 goals**; `karat build bootstrap/karatc`
writes a 407 KB exe with 127 ops proved / 492 checks kept and 268 index checks kept / 96 assumed;
`karat native bootstrap/karatc` writes **238,080 B** (136 fns, 225,611 B of x86-64, 455 strings);
`bootstrap/selfhost.ps1` the C fixpoint at **157,828 B** (`stage2.c == stage1.c`, FNV-1a
`C55417AFB415C650`), stage 2 **348,250 B**, 4/4; `bootstrap/karatn.ps1` **124/124** with stage 0 at
624,128 B, the fixpoint at **751,616 B** and `karatn-c.exe` 675,995 B; `bootstrap/ladder.ps1`
**7/7** (388,098 B of C for `karatn`, the same 751,616 B image); `bootstrap/subset.ps1` 8/8 + 4
refused; `tests/agree.ps1` 19 checks / 9 crates inside the subset; `tests/native.ps1` 24/24 over
319,488 B; `tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons / 0 failures;
`bootstrap/gui.ps1` 14/14; `tests/run.ps1` 6/6; `tests/bench.ps1` inside every ceiling;
`bootstrap/diff.ps1`/`shape.ps1`/`census.ps1` **58 files / 140,107 tokens / 1,000 items /
641 functions / 12,875 statements / 0 mismatches**.
### 8.51 A sized literal is one token — and `gui-app` draws on three engines

`examples/gui-app` is the crate a reader opens to see the smallest window this repository can draw: a
title bar, two panels, a gradient row. It is 62 lines. Until v0.70 it had **never run on any engine**,
and the four reasons were four different species of bug.

**The first was a manifest.** `Karat.toml` named `ui = { path = "../../vendor/ui" }`, so every engine
that loads a crate — the evaluator, the `c` backend, `karatc` — parsed `vendor/ui/src/lib.krt` before
it read a line of the program, and stopped at line 56 on `(self.w, self.h)`: a tuple type, one of the
forms that file is written in and none of the forms any executable subset accepts. The diagnostic was
`expected ) found ,` in a file the crate's own source never mentions. `gui-demo`'s manifest names
nothing and says why — `ui` is supplied by the runtime as a native module (`12 § 8.23`) — and
`gui-app` says the same now. The dependency was never needed; it was a manifest copied from a crate
written before the module boundary existed.

**The second was two constructors, missing from both C backends.** `Color::rgb_u24(0xff5f57)` and
`Color::gray(n)` exist in the evaluator and nowhere else: `cgen`'s `ui_static` knew `Color::rgb`,
`Rect::new`, `App::new` and `Exit::Close`, and `karatc`'s `emit_native_new` the same four. `karatc`
refused the line by name — ``a constructor this compiler does not lower (at `;`)`` — and `cgen`
refused it in Rust. Both emit `krt_color_u24` / `krt_color_gray` now, one definition per platform
branch of the C runtime (`(n >> 16) & 0xFF` for red, `n & 0xFF` for all three channels of a gray), and
both arity tables gained the two rows.

**The third is the one worth the section: a suffix is not a digit.** With the constructor lowered, the
C `karatc` wrote was legal C, ran, and drew a *different picture* — the same 1,015,813 bytes, the same
colour count, the wrong colours. The cause sat four lines into a literal reader: `0xff5f57u32` was
read as the hex digits `0xff5f57`, and `print_num` then appended the rest of the token, `32`, because
it copied the number's *text* and the text did not stop where the digits did. `0xff5f5732` is a
perfectly good C integer — 4,282,671,410 — so `cc` said nothing and the frame came out the size it
should have. `print_num` stops at the first `u`/`U`/`i`/`I` in hex and at the first `f`/`F` in
decimal, and the comment at the site names this section. The `c` backend never had the bug: it parses
the literal into an `i64` and prints `16736087LL`.

**The fourth was `karatn`, which did not know a suffix existed.** `42u32` was `cannot parse near byte
26 (check 32)`: `expr_term` stopped at the digits and the name after them had nowhere to go.
`skip_suffix(src, p)` asks `ident_end` where the name at `p` ends and, if it is one of the twelve
(`u8 u16 u32 u64 usize i8 i16 i32 i64 isize f32 f64`), returns that end; both exits of `expr_term` —
the `0x` branch and the decimal one — assign `S[S_POS]` through it. The new fixture
`tests/native/n25-sized` is the gate: `42u32`, `7u8`, `0xff5f57u32` and `100usize` on one line, then
`a * 2u32`, `c / 1000u32`, `d - 1usize` — four lines, 38 B, the expectation taken from `karat run`
before either Karat compiler ran (rule 9). It deliberately holds no `f64` literal, no array literal
and no format spec: those are other rows of `12 § 8.8`, and a fixture that mixes them measures four
things and reports one.

**What this buys.** `examples/gui-app` runs on all three engines — the evaluator, the binary
`karat build` writes, and the binary `cc` builds from the C `karatc` wrote — and the two frames each of
them draws are byte-identical, 1,015,813 B apiece. Two gates grew a row for it.
`bootstrap/subset.ps1` reports **9/9 crates compiled by `karatc` and identical to `karat run`, 3
refused by name**: `gui-app` left the refusal table it had sat in since v0.44, and what remains there
is the language-level three (`#[kernel]`, a lifetime, a freestanding target). `bootstrap/gui.ps1`
reports **21/21**, its section 6 comparing two `gui-app` frames three ways — and that section is the
one that would have caught the hex-suffix bug, because a wrong colour in a frame is a byte difference
and nothing else in this repository reads a pixel.

**Measured.** `karat check examples vendor bootstrap --deny-warnings` exits 0 over **20 crates /
22 files / 597 functions / 356 goals**; `bootstrap/karatc` is **4,554 lines / 136 fn / 79 goals**,
`karat build bootstrap/karatc` writes a 407 KB exe with **128 ops proved / 492 checks kept and 268
index checks kept / 96 assumed**, `karat native bootstrap/karatc` writes **240,640 B** (136 fns,
227,334 B of x86-64, 459 strings), and `bootstrap/karatc/krt_runtime.h` is **1,663 lines / 63,370 B**;
`bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`stage2.c == stage1.c`, FNV-1a
`1DC04031E6BEE7B9`), stage 2 **348,762 B**, 4/4; `bootstrap/karatn.ps1` **124/124** with stage 0 at
**625,664 B**, the fixpoint at **753,664 B** and `karatn-c.exe` **676,558 B**; `bootstrap/ladder.ps1`
**7/7** (388,870 B of C for `karatn`, a 442,866 B stage 2, and `karatc` as **292,352 B** of machine
code); `bootstrap/subset.ps1` **9/9 + 3 refused**; `bootstrap/gui.ps1` **21/21**; `tests/agree.ps1`
19 checks / 0 failures (10 crates inside the subset); `tests/native.ps1` **25/25** over 323,584 B of
image; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures; `tests/run.ps1` 6/6;
`tests/bench.ps1` inside every ceiling; `bootstrap/diff.ps1`/`shape.ps1`/`census.ps1` **58 files /
140,532 tokens / 1,001 items / 642 functions / 12,911 statements / 0 mismatches**.
### 8.52 `str.contains` reaches the direct backend — two byte loops and the same answer

The language already had `contains`: `docs/01-language.md` specifies it, the evaluator answers
it from Rust's `str::contains`, and the `c` backend lowers it. `karatn` did not, so a crate that
asked whether one string occurred in another died in the parser with `cannot parse near byte …
(check 63)`, exit 65. It now compiles to a leaf routine.

`emit_contains` is the search written in the same byte loads `emit_swith` uses: `rcx` is the hay
object (`[rcx]` its length, bytes from `rcx + 8`) and `rdx` the needle. An empty needle is found at
position 0, which is the answer `str::contains("")` gives; a needle longer than the hay is false
before a byte is compared; otherwise one outer start-position loop walks the hay and one inner
loop compares the needle. The seven fixed labels are `LBL_CONTAINS` and `LBL_HAS_OUT/IN/NEXT/NO/
YES/DONE` (201–207), and `LBL_FIRST` — the first label user code may take — moves from 200 to 208
so the runtime labels stay below it.

The type pass had one predicate for a bool-returning string method, named for the only method it
knew: `rt_is_starts_with`. It is `rt_is_bool_method` now and matches `starts_with` or `contains`;
both `expr_is_str` (a method call is not a `str` value) and `expr_is_bool` (its `{}` slot prints
`true`/`false`, not `1`/`0`) ask it. Dispatch is the existing one-argument shape:
`rt_arg_call(..., LBL_CONTAINS)` parks the receiver, evaluates the needle into `rdx`, restores the
hay to `rcx`, and calls the routine, which returns `0`/`1` in `rax`.

The fixture is `bootstrap/karatn/examples/strmeth.krt`, extended with the two lines

```
"hello world".contains("world") "hello".contains("xyz") "aaaa".contains("aa")   -> true false true
"abc".contains("") "abc".contains("abcd")                                       -> true false
```

whose expectation was taken from `karat run` before the image ran (rule 9); the compiled fixture
prints 96 bytes, byte for byte. No new proof obligation is opened: the inner reads stay inside the
string objects by the two length counters, the same structural premise `starts_with` already
rests on, and the answer is a bool the printer already knows.

Measured on this box: `bootstrap/karatn.ps1` **124/124** — stage 0 (`karat native
bootstrap/karatn`) **631,808 B** (268 fn), the stage-1/stage-2 fixpoint **761,856 B**, and the
C-route `karatn-c.exe` **681,731 B**; `bootstrap/ladder.ps1` **7/7**, with **392,145 B** of C for
`karatn`, a **444,015 B** stage 2, and `karatc` as **292,352 B** of machine code writing that same
C. `karat check examples vendor bootstrap --deny-warnings` is 20 crates / 22 files / **598 fn /
356 goals** (`karatn` 268 fn / 130 goals); `diff`/`shape`/`census` over 58 files report
**141,358 tokens / 1,009 items / 643 functions / 12,986 statements / 0 mismatches** (the eight new
items are one fn and seven labels); `selfhost.ps1` keeps the C fixpoint at **158,912 B**
(FNV-1a `1DC04031E6BEE7B9`) and 4/4; `tests/agree.ps1` 19/0, `tests/native.ps1` 25/25,
`tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons / 0 failures, `subset.ps1` 9/9 + 3 named
refusals, `gui.ps1` 21/21, `tests/run.ps1` 6/6, and `bench.ps1` inside every recorded ceiling.
### 8.53 `str.to_upper` — the mirror of `to_lower`, and the three lists that name it

`docs/12 § 8`'s method list has said `to_upper` since the `c` backend learned it, and `karat run`
answers it; `karatn` had `to_lower` and not its mirror, so `s.to_upper()` was `cannot parse near
byte …`. `emit_upper` is `emit_lower` with the sign of the fold reversed: the byte range is
`97..122` (`'a'..'z'`) instead of `65..90`, and the fold is `+224` rather than `+32`.

`+224` rather than `-32` because the encoder has `x_add8` and no `x_sub8`: `add al, 224` is
`add al, -32` in a byte, and a helper used once would have been a fourth function in the census
for no reader's benefit. Everything else — the frame, the `LBL_ALLOC` of `len + 9`, the copy of
`[rax]`, the length in `rcx`, the terminator written after the loop — is the same code, so a
difference between the two routines would be a bug in one of them and nothing else.

Two labels' worth of bookkeeping: `LBL_UPPER`/`_LP`/`_ST`/`_DN` are 208–211 and `LBL_FIRST`
moves from 208 to 212, keeping every runtime label below the first one user code may take.

The method is named in three places, and all three gained the row in this change: the dispatch
(`to_upper` on a `KIND_STR` receiver, no arguments, `call LBL_UPPER`), and the two scanners that
answer "does this piece hold a string?" — `expr_is_str`'s two lists and `rt_is_str`'s one. A
`to_upper` missing from the scanners compiles and prints an address, the way `to_lower` did before
`12 § 8.33`; the lists are the reason the method is one row in three tables rather than one `if`.

`bootstrap/karatn/examples/strmeth.krt` gained a line for all three cases at once —
`"MiXeD 42!".to_upper()`, the same string through `to_lower()`, and `"".to_upper()` — and the
expectation was taken from `karat run` first (rule 9): `MIXED 42! mixed 42! ` with a trailing space,
because the empty string is still a string and `{}` still separates the slots. The compiled
fixture prints 117 B, byte for byte.

Measured on this box: `bootstrap/karatn.ps1` **124/124** — stage 0 **636,928 B** (269 fn), the
stage-1/stage-2 fixpoint **768,512 B**, the C route **685,365 B**; `bootstrap/ladder.ps1` **7/7**
(**394,889 B** of C for `karatn`, a **445,086 B** stage 2, `karatc` as **292,352 B** of machine code
writing that same C). `karat check examples vendor bootstrap --deny-warnings` 20 crates / 22 files /
**599 fn / 356 goals** (`karatn` 269 fn / 130 goals, 11,502 lines); `diff`/`shape`/`census` 58 files
/ **142,031 tokens / 1,014 items / 644 functions / 13,047 statements / 0 mismatches**;
`selfhost.ps1` the C fixpoint at **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4; `agree` 19/0,
`native` 25/25 over 323,584 B, `proofs -Fuzz 30` 11 crates / 113 comparisons / 0 failures,
`subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
### 8.54 A PNG written by the subset — and a `>>` that printed as a word

`8.23` draws a window through `-lgdi32 -luser32`, and the offscreen half of that path is two pieces
in Rust: the frame as pixels (`ui.rs`) and the pixels as a file (`png.rs`). The second piece needs
no device context at all — a signature, an `IHDR`, an `IDAT` holding a stored deflate stream, an
`IEND`, and the CRC-32 and Adler-32 the format requires — so it is the first part of `ui` a
compiler with one import table can own. `bootstrap/karatn/examples/png.krt` is that encoder,
written in the subset: 148 lines, five functions, no new import, and 1,108 bytes out.

**The bug that had to be fixed before the encoder could exist.** `expr_shift` was already in the
chain — `expr_cmp` calls it and it calls `expr_sum` — and the code it emitted was right the whole
time: `fn half(x: i64) -> i64 { x >> 8 }` answered `4660` for `1193046 >> 8`. What was wrong was
the *kind*. `cmp_is_bool` walks the text of a piece looking for a comparison at depth zero, and its
test was `(c == 60 || c == 62) && d != c`: for `>>` the first `>` is skipped because `d == c`, the
loop advanced one byte, and the *second* `>` was then tested against a space, was not equal to it,
and marked the whole piece a comparison. So `let y = x >> 8;` recorded `y` as a boolean and
`println!("y {}", y)` printed `true`, while `println!("call {}", half(x))` printed `4660` — the
shift computed the right number and the printer disagreed about what it was. One branch fixes it:
on a pair, advance two bytes. Nothing about `>>` changed, which is why the same file printed a
correct number through a function call and a word in the same delivery.

**The encoder.** `put_be32` writes big-endian, because every length in PNG is. `crc32` is the
reflected polynomial `0xEDB88320` one bit at a time: a 256-word table built at run time would be a
second loop and 2 KB of image for 1,040 bytes of data, and the fixture's job is to be checkable,
not fast. The subset has no `>>`, so the halving is written `/ 2` — the same number, because no
value here is negative — and the mask after every step keeps the register 32 bits wide.
`adler32` is the two running sums mod 65521. `chunk` writes the length and the type, copies the
data, and then CRCs **type and data where they already sit in the output buffer**, so no second
copy of the payload exists. The zlib stream is one stored block: `0x78 0x01`, `BFINAL|BTYPE=1`,
`LEN`, `~LEN`, the 1,040 raw bytes, then Adler-32. The image is arithmetic rather than a display
list — 16×16 RGBA, one filter byte per row, `r = 16x`, `g = 16y`, `b = 16(x^y)`, `a = 255` — and
the path is `arg(0)` when there is one, `shot.png` otherwise.

**What the gate checks, and why four numbers were written down first.** `bootstrap/karatn.ps1`
grew five checks. The three stages must write the same image, which is the fixpoint at the fixture
level. All three must print `png 16 16 1040 1108`, and those four numbers came from the format and
not from the compiler (`00 § rule 9`): 16 rows of one filter byte plus 64 pixel bytes, and
8 + 25 + (12 + 11 + 1040) + 12 file bytes. `karat run` must write the *same* 1,108 bytes as the
compiled image, which is the two engines agreeing on one program. And the file must pass a check
made **outside** the compiler: the gate recomputes every chunk CRC, inflates the zlib stream with
`System.IO.Compression`, recomputes Adler-32 and compares all 1,040 pixel bytes against the pattern
— so two engines that agreed on a *wrong* encoder would still fail, which is the difference
between a fixpoint and a correctness argument.

**What it does not do.** There is no `ui` module here: no display list, no `Color` or `Rect`, no
text (which needs the device context and the font), no window, no message loop. `uses_ui` still
refuses any crate that imports `ui` by name with exit 65 (`8.25`), and `00 § Open` keeps that as
the one open item. What changed is that the *encoding* half of a headless frame is now Karat code
with no C under it, which is layer 5 of that item's list, minus the DIB.

Measured on this box: `bootstrap/karatn.ps1` **129/129** — stage 0 **636,928 B** (269 fn), the
stage-1/stage-2 fixpoint **768,512 B**, the C route **685,877 B** — and `bootstrap/ladder.ps1`
**7/7** (**395,013 B** of C for `karatn`, a **445,598 B** stage 2, `karatc` as **240,640 B** of
machine code from `karat native` and **292,352 B** from `karatn`). `karat check examples vendor
bootstrap --deny-warnings` 20 crates / 22 files / **599 fn / 356 goals** (`karatn` 269 fn / 130
goals, **11,507 lines**); `diff`/`shape`/`census` **59 files / 143,047 tokens / 1,019 items / 649
functions / 13,142 statements / 0 mismatches**; `selfhost.ps1` the C fixpoint at **158,912 B**
(FNV-1a `1DC04031E6BEE7B9`) and 4/4; `agree` 19/0, `native` 25/25 over 323,584 B, `proofs -Fuzz 30`
11 crates / 113 comparisons / 0 failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6,
`bench` inside every ceiling.
### 8.55 A fixed-point print that rounds the exact value — x87, and the control word it inherits

`{:.2}` on `91.895`: `karat run` printed `91.89` and an image `karatn` wrote printed `91.90`. Both are
defensible statements, about different numbers. The double nearest 91.895 is 91.89499999999999602…,
and Rust's `format!("{:.2}")` rounds that exact value — a hair under half a hundredth — to 9189. The
image multiplied by 100 in `double`, and *that* product rounds to exactly 9189.5, so `cvtsd2si`, which
rounds half to even, answered 9190. The rounding mode was right the whole time; the intermediate was
53 bits wide.

**The fix is the x87 — and then the control word it inherits.** Widening only the arithmetic is not
enough: a Windows process starts with `FNSTCW` reading `0x027F`, precision control = double, so the
x87 rounds every result to 53 bits too, and the same fixture printed 9190 again. The sequence is
`FNSTCW` into a slot, `OR AX, 0x300` (PC = extended, 64-bit significand), `FLDCW`, the `FLD`/`FMUL`/
`FISTP` triad against a `10.0` slot, `FISTP` down into the integer slot, and `FLDCW` from the saved
word **before anything else runs** — the control word is process state, and a printer that leaves it
extended changes every `f64` in its caller. Eight encoders carry it: `x_fld` (`DD /0`), `x_fmul`
(`DC /1`), `x_fistp` (`DF /7`), `x_fnstcw` (`D9 /7`), `x_fldcw` (`D9 /5`), and the 16-bit forms
`x_load16_ax` / `x_store16` / `x_or16_ax` behind a `0x66` prefix.

**Two sites, one reason.** `LBL_F2S` (the fixed printer: `to_fixed(N)` calls it directly, and the
`{}` path's shortest-decimal search calls it once per candidate N) and `LBL_KFIX` (the `{:.N}` slot
path, which builds its digits in its own frame and writes them with one `WriteFile`) had the same
`double` multiply, so both were wrong by the same amount and are right by the same change. `|v|`
sits at `[rbp-120]`, `10.0` at `[rbp-112]` (F2S) or `[rbp-128]` (KFIX), the saved control word
beside the extended one.

**The second half, found by a probe the day after.** The x87 made `to_fixed(2)` right and left
`to_fixed(0)` printing `0.`: `LBL_F2S` wrote the point unconditionally and only then copied N
fraction digits, so a request for no places still paid one byte for the point. `{:.0}` was already
right because `LBL_KFIX` tests N before writing the point — which is how the two paths came to
disagree. `LBL_F2S` now tests N as well (`LBL_F2S_NODOT` for the length, `LBL_F2S_NOPNT` for the
byte), and the `{}` path is unaffected: its N == 0 branch only ever *dropped* a trailing point, so a
string that never had one passes through it unchanged and the `.0` is still appended after.

**The slot that wrote over a return address.** `x_store` takes a `disp8`, whose byte the encoder
writes unsigned: slot 160 came out as `-160 & 255 = 0x60`, which is `[rbp+96]` — above the frame, on
the caller's return address. The first build printed nothing and exited `0xC0000005` at a `ret` whose
`[rsp]` had become `0x4024000000000000` (`10.0`). Every scratch slot in this file is therefore 1..128,
and the doc comment on `x_fld` says so.

**The gate writes the expectation down first** (`00 § rule 9`). `bootstrap/karatn/examples/fmt.krt`
is 14 `println!` shapes — five slot widths, `{:.3}` on a negated zero (`-0.000`), `{}` on `1.0`,
`0.0`, `100.0` and `-2.5`, `to_fixed`, `to_fixed(0)`, `{{ }}`, `join`, `repeat`, `parse` and a
struct's `Debug` — and its 322 bytes were taken from `karat run` before the image existed. `bootstrap/karatn.ps1` grew
three checks for it and is **132/132**: three stages, one image (17,408 B); a PE32+ with the console
subsystem; and the 322 bytes byte for byte, `[      ab] [ab      ] [91.89]` and
`fixed0 [0] [2] [7]` among them. Change the interpreter's rounding and those lines move, which is
the point.

Measured on this box: `bootstrap/karatn.ps1` **132/132** — stage 0 **640,512 B** (277 fn, 635,674 B
of x86-64), the stage-1/stage-2 fixpoint **773,120 B**, the C route **688,782 B** — and
`bootstrap/ladder.ps1` **7/7** (**397,628 B** of C for `karatn`, a **446,504 B** stage 2, `karatc` as
**240,640 B** of machine code from `karat native` and **292,352 B** from `karatn`). `karat check
examples vendor bootstrap --deny-warnings` 20 crates / 22 files / **607 fn / 356 goals** (`karatn`
277 fn / 130 goals, **11,611 lines**); `diff`/`shape`/`census` **60 files / 143,878 tokens / 1,031
items / 658 functions / 13,205 statements / 0 mismatches**; `selfhost.ps1` the C fixpoint at
**158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4; `agree` 19/0, `native` 25/25 over 323,584 B,
`proofs -Fuzz 30` 11 crates / 113 comparisons / 0 failures, `subset` 9/9 + 3 named refusals, `gui`
21/21, `run` 6/6, `bench` inside every ceiling.
### 8.56 Three shapes a call answers — `{:^w}`, `.len()`, and `3.5.to_string()`

A probe crate — every shape a program writes, run through `karat run` and then through an image
`karatn` wrote, compared line by line — left three disagreements. All three were the same question
asked one step late: *what does this call answer?* A centred slot wanted to know how wide the text
it was given had come out; a method followed by a method wanted to know what the first one answered;
and a double asked for `to_string` was refused by name while its own printer already existed.

**`{:^w}` is the pad routine twice.** `print_slot` read `>` and `<` and treated `^` as "not a spec",
so `{:^5}` was `check 98` — a format slot the printer could not read. The centre is now `side = 2`,
and it is not a third loop: the routine is asked twice. First for `len + (w - len) / 2` with the
spaces **first** (`side 0`), then for `w` with the spaces **last** (`side 1`). Rust gives an odd
byte to the right — `[{:^6}]` on `ab` is `[  ab  ]`, `[{:^5}]` on `9` is `[  9  ]` — and that is
what the halving spells without a second code path:

```
    mov rax, [rcx]        ; the length word every `str` object starts with
    sub rdx, rax          ; the spaces to place
    shr rdx, 1            ; half of them, to the left
    add rdx, rax          ; len + left: the first request
```

The halves are computed from the object at print time, not from a count the compiler guessed: the
value being centred may be a number that has just been converted, or a name whose length nothing in
the source says. A width no wider than the text still returns the object untouched, because that
test happens before either call.

**A method answers a kind, and the next `.` reads it.** `expr_prim` decided the receiver's kind once
— a literal, an `f64`, a boolean piece — and then looped over `.name(..)`, so `"ab".repeat(3).len()`
was the second method of a piece that had never been given a kind (`check 63`). `rt_method_kind` now
writes what it answered into `S[S_MK]`: `KIND_STR` for `to_string`, `repeat`, `to_fixed`, `join`,
`trim`, `to_lower`, `to_upper`; `KIND_BOOL` for `starts_with`, `contains`; `KIND_ARRSTR` for `split`;
`KIND_UNKNOWN` for anything that answers a number. `expr_prim` feeds it to the next call and resets
the slot at the start of every primary, so a stale answer cannot turn a `.` into a parse. A method
whose answer is a number leaves it `KIND_UNKNOWN`, which is a refusal rather than a guess: `a[i].len()`
is not a shape this compiler claims.

**`.len()` on anything whose first word is a length.** A `str`, a `[i64]`, a `[str]`, a `[Struct]`
and a `bytes` all begin with their count (`01 § 19`), so the method is one load: `mov rax, [rax]`.
The print decision had to learn it too, and that half was the visible defect: `expr_is_str` returns
true for a name whose slot is a `str`, so `let s = "ab"; println!("{}", s.len());` printed **an empty
line** — the number `2` was handed to the string writer and read as an object at address 2.
`rt_is_num` names `len` beside `parse` now, and the piece is a number again.

**`3.5.to_string()`.** `rt_method_kind` refused `KIND_F64` for `to_string` by name while the shortest
decimal printer `{}` uses was already there: `LBL_F2SH`, one call, `3.5` → `3.5`, `1.0` → `1.0`,
`0.0` → `0.0`, `1e15` → `1000000000000000`, `1e16` → `10000000000000000`. An array is still refused
— `{}` on one prints its elements, and a string that reads back as the same array does not exist —
which is a named hole rather than a `check 63`.

**The separator that decided what the binding was.** `let` records `KIND_ARRSTR` for a binding whose
initializer holds `.split(...)` at its own level, and `rt_is_split` scanned for that name without
skipping a quoted run. So the `,` of `split(",")` ended the piece at its own level, the binding stayed
`KIND_STR` (the receiver's kind), and `let p = "a,b,c".split(",");` gave a `p` whose `.len()` parsed
as the length of a string and whose `.join("-")` was `check 63`. The scan skips a literal whole now,
the way `lit_count` already did: a separator is text, and text does not end an expression.

**The gate writes the expectation down first** (`00 § rule 9`). `bootstrap/karatn/examples/fmt.krt`
grew from 14 shapes to 18 — a centred line of four widths, `.len()` on a literal and on a method's
answer, a chain of two, and a `split` used twice — and is **322 → 2,072 B**, every byte taken from
`karat run` before the image existed. `bootstrap/karatn.ps1` is still **132/132**: the fixture's
three checks are three stages and one image (**19,968 B**), a PE32+ with the console subsystem, and
its **425 B** of output byte for byte, `centre [  9  ] [  ab  ] [abcdef ] [ -12 ]` and
`split [3] [a-b-c]` among them.

Measured on this box: `bootstrap/karatn.ps1` **132/132** — stage 0 **645,120 B** (277 fn, 640,030 B
of x86-64), the stage-1/stage-2 fixpoint **778,240 B**, the C route **691,854 B** — and
`bootstrap/ladder.ps1` **7/7** (**400,607 B** of C for `karatn`, a **447,579 B** stage 2, the
**778,240 B** image, and `karatc` as **292,352 B** of machine code that writes the same C).
`karat check examples vendor bootstrap --deny-warnings` 20 crates / 22 files / **607 fn / 356
goals** (`karatn` 277 fn / 130 goals, **11,709 lines**); `diff`/`shape`/`census` **60 files /
144,507 tokens / 1,032 items / 658 functions / 13,274 statements / 0 mismatches**; `selfhost.ps1`
the C fixpoint at **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) and 4/4; `agree` 19/0 over 10 crates
and 5 named refusals, `native` 25/25 over 323,584 B, `proofs -Fuzz 30` 11 crates / 113 comparisons
/ 0 failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
### 8.57 `[i64].join` prints each number, and a bracket is a string

The next probe was nineteen shapes rather than twenty — a `match` used as a value is not in the
executable subset, so the interpreter refuses it before an image is asked — and two of the nineteen
came out differently from `karat run`.

**A number array prints its numbers before it joins them.** `[3, 1, 2].push(9).join("")` prints
`3129` from the interpreter and printed *nothing* from an image, because `LBL_JOIN` reads every
element as a string object: it loads `[element]` as that element's length, and for the number `3`
that is a load from address 3. The two kinds are one word apart in the compiler's own vocabulary
(`KIND_ARR` and `KIND_ARRSTR`) and were the same word to the routine.

`LBL_JNUM` sits beside the routine it feeds. It takes the array in `rcx` and the separator in `rdx`,
asks `zeros(n)` for a buffer of `n` words — the same `[len][elem…]` layout a `[str]` has — walks the
array once calling `LBL_I2S` on each element and storing the object it answers, then calls `LBL_JOIN`
with that buffer. `rt_method_kind` picks it from the receiver's kind, so `.join` on a `[str]` is
still the one call it was. Three labels carry it (`LBL_JNUM`, `LBL_JNUM_LP`, `LBL_JNUM_DN`), which
is why `LBL_FIRST` — the first label user code may take — moved **212 → 215**: the runtime's labels
are a fixed band, and a band that grows into the allocator's numbers is a collision that would only
show up on the crate that happened to need that many labels.

**A concatenation in brackets is a string.** `(c + dd).len()` was `check 63`: the `(` branch of
`expr_prim0` parsed the inner expression and returned without saying what it answered, so the `.`
that followed had no kind to work from. It says so now, through the two questions that already
existed: does the piece hold a `+` at its own level (`has_plus`, which stops at the bracket, the
semicolon, the comma and the brace), and is the piece text (`expr_is_str`). Both, and `S[S_MK]` is
`KIND_STR`. `(5).len()` is neither and is refused rather than read as an object — a number has a
length only by accident, and an accident here is a load from address 5.

**The gate.** `bootstrap/karatn/examples/fmt.krt` gained `numjoin [312] [3,1,2]` and
`paren [2] [abc]` — 20 shapes, **2,451 B** — and `bootstrap/karatn.ps1` is still **132/132** with
the fixture's image at **21,504 B** printing **463 B** byte for byte. All nineteen probe shapes now
agree; the crate is nineteen `println!`s in one `main`, run through both engines the same afternoon,
which is how the first two of the three v0.76 shapes were found as well.

Measured on this box, all fourteen gates green: `bootstrap/karatn.ps1` **132/132** — stage 0
**650,240 B** (278 fn), the fixpoint **784,896 B**, the C route **696,512 B**; `check` 20 crates /
22 files / **608 fn / 357 goals** (`karatn` 278 fn / 131 goals / **11,812 lines**); `diff` 60 files /
**145,258 tokens** / 0, `shape` **1,036 items** / 0, `census` **659 fn / 13,354 statements** / 0 (the
fixture's two new lines are counted by both parsers, which is the point of counting them); `selfhost`
**158,912 B**, FNV-1a `1DC04031E6BEE7B9`, 4/4 — untouched, because this change is in the direct
backend and not in the C emitter; `agree` 19 checks / 0; `native` 25/25 over 323,584 B; `proofs
-Fuzz 30` 11 crates / 113 comparisons / 0; `subset` 9/9 with 3 refused by name; `gui` 21/21; `run`
6/6; `ladder` 7/7 — `karatc` 417,507 B, **403,770 B** of C for `karatn`, one `cc -O2` at 449,115 B,
the **784,896 B** image, the same image from the compiler it is, `karatc` as machine code at
**292,864 B**, the same 403,770 B of C out of it.
### 8.58 A `[f64]` is an array of doubles, `[v; n]` is a literal, and an arm need not be braced

Twenty new probe shapes, three disagreements.

**A `[f64]` printed its bits.** `let v = [1.0, 2.5]; println!("{}", v[0])` prints `1.0` from
`karat run` and printed `4607182418800017408` from an image: the slot's kind was `KIND_ARR`, whose
elements are integers, so the reader loaded the word and the printer wrote it as one. The element
kind is now its own word, `KIND_ARR_F64` (7) — set from a literal whose first element is a double
(`arr_lit_f64`, answered by the `is_f64_at` that already knew about `1.0` and `x as f64`), and from
a declared `[f64]` in `ty_kind`. `sym_arr` accepts it, so `push`, `len` and `x[i]` are the same
lowering; `is_f64_at` answers for `v[i]`; and `{}` on a `[f64]` converts first — `LBL_AFBUF` is
`LBL_JNUM`'s shape with `F2SH` as the converter, one `[str]` of the same length, and then either
`LBL_ASTR` (for `{}`) or `LBL_JOIN` (for `.join`) over it. Three labels carry it, so `LBL_FIRST`
moved **215 → 218**.

**`[v; n]` was `check 20`.** The repeat form is one value and a literal count — `karat run` refuses
an expression there in its own words — so `arr_repeat_count` scans the bracket at depth zero, skips
string bodies (a `;` in `"a;b"` is not the separator), and `array_repeat` emits `zeros(n)`, the
value once, and one store per element. `[1.5; 3]` is a `[f64]` by the rule above, because the first
element answers for the literal.

**A `match` arm had to be braced.** `1 => println!("one"),` is how the statement is written, and
`karatn` demanded `{ … }` after every `=>`. The arm now accepts either: a `{` starts a block
(`compile_body`), anything else is one statement from `one_stmt` — the dispatcher `compile_body`
itself now uses, extracted so the two cannot drift — and a print statement in that position stops
at the arm's `,` instead of demanding `;` (`stmt_print`'s `end` word).

**Two gaps in the `c` backend's own method table** were found by running the same shapes through
it: `join` on a number array was `krt_join` over `(const char* const*)`, so `[3, 1, 2].join("")`
died in an image that `karat run` printed as `312`; and `.len()` on an array was not implemented at
all. `krt_join_i64` / `krt_join_f64` format each element with the same routine `{}` uses and hand
the result to the existing joiner, and `(Ty::Arr(_), "len")` is `arr.n`.

**The gate.** `bootstrap/karatn/examples/arms.krt` — a `match` on a number, a `match` inside a `for`
with one braced and one unbraced arm, `[0; 3]` written and read, and a `[f64]` indexed, printed
whole and joined — is the thirtieth example: three compilers, one image, the same lines, expected
values taken from `karat run` first. The statement census had to learn the same arm rule: `StC::stmt`
counts an arm body as a `Block` reached from a statement, so `bootstrap/lexer --census` counts an
unbraced arm as one statement and one expression too — it was the batch's only mismatch (14 vs 10
in `main`) and it is 0 again.
Measured: `bootstrap/karatn.ps1` **135/135** — `arms` is 13,312 B of image and 39 B of output from
stages 0, 1 and 2; stage 0 **664,576 B** (283 fn); the fixpoint **801,792 B** identical from the
pipe, an argument, the compiler's own `write_bytes` and the C route, which is **704,443 B** of exe
writing the same image; `karat check` 20 crates / 22 files / **613 fn / 361 goals**; `diff` 61 files
/ **147,166 tokens**; `shape` **1,046 items**; `census` **665 fn / 13,543 statements**, 0
mismatches — the unbraced arm counted the way the Rust walker counts it; `selfhost` **158,912 B** and
FNV-1a `1DC04031E6BEE7B9` unmoved, 4/4; `ladder` **7/7** — 417,507 B `karatc`, **412,496 B** of C for
`karatn`, 452,632 B after one `cc -O2`, the 801,792 B image from stages 3 and 4, `karatc` as machine
code at 292,864 B writing the same C; `proofs` 11 crates / 113 comparisons; `native` 25/25 over
323,584 B; `agree` 19/0; `subset` 9/9 + 3 refused; `gui` 21/21; `run` 6/6.
### 8.59 An empty literal learns at its first `push`, and a chain does not stop at a struct

Three programs, three questions with one answer each: what `[]` holds, where a chain after a
method ends, and what an element's field is.

**`let mut bs = []; bs.push(P { x: 2.0 }); bs[0].x` was `check 63`.** `[]` records `KIND_ARR`,
because an integer is the only element this compiler loads without being told; `push` stored and
answered unit without touching the flag, so `bs[0]` was a number and a `.` on a number is
`expr_prim`'s refusal. `push_kind` asks the argument *before* `expr` moves past its first token —
`expr_struct_kind` first, then `expr_is_str`, then `is_f64_at` — and a struct answer becomes
`KIND_ARR_SD + (id - KIND_STRUCT)`; `rt_method`'s push branch then upgrades the slot, but only a
slot still carrying `KIND_ARR`, so a declared element type is not overruled by a later `push`. The
same fix is why `bs.push(2.0)` and then `bs[0]` prints `2.0` and not `4611686018427387904`: `8.58`'s
`[f64]` reached a literal and a declared `[f64]`, not a pushed one.

**A chain that answered a struct stopped there.** `let d = b[i].p.sub(&s[i].p).length();` —
`expr_struct_kind` returned `KIND_STRUCT + Vec3` at `sub`, so `d` was bound as a struct and `{}`
dereferenced a double's bits: an image printed `V { x: 1` and then exited `0xC0000005` where
`karat run` prints `0.000`. The scanner now walks past the matching `)` (one depth counter, `(` and
`)` only — the same weakness the `[` scans have, it does not skip string bodies) and reads the
`.name(` that follows: a struct answer continues the walk with that struct, `fn_ret_kind`'s `3`
ends it as `KIND_F64`, `1` as `KIND_STR`.

**`names[0].text` printed an address.** `text: str`, the field of an element of `[P]`:
`operand_is_str` answered for `n.text`, for a method and for an element of `[str]`, and not for an
*element of a struct array and then a field* — so `{}` took the word as a pointer and printed
`5368725640` where the interpreter prints `ab`. The new branch takes `sym_arr_sd` for the element
struct, scans to the matching `]`, asks the field table for `KIND_STR`, and requires the chain to
end on that field.

**And a bare name that holds a struct had no kind.** `let q = p; q.x` and `bs.push(p)` are the
same refusal's other faces: `expr_struct_kind` knew a literal, an associated call, a call and a
chain, not a name whose slot holds a struct. The slot does, and the next byte not being `.` is the
whole test.

**The gate.** `bootstrap/karatn/examples/arrels.krt` (1,215 B, 38 lines) — a struct literal pushed
into `[]` and read back (`p 2.0 3.0`), a double pushed (`d 1.5 -0.25`), a `str` field through an
element (`n ab`), a chain that answers a struct and then a double (`chain 9.0`), and `let q =
bs[0]` copied with its field read (`copy 0.0`) — is the thirty-first example: three compilers, one
image, the same five lines and 46 B of output, the expectation taken from `karat run` first.
Measured: `bootstrap/karatn.ps1` **138/138** — `arrels` is 14,336 B of image, entry at `0x354f`;
stage 0 **668,160 B** (284 fn); the fixpoint **805,376 B** identical from the pipe, an argument,
the compiler's own `write_bytes` and the C route, which is **705,467 B** of exe writing the same
image; `karat check` 20 crates / 22 files / **614 fn / 363 goals**; `diff` 62 files / **147,908
tokens**; `shape` **1,051 items**; `census` **669 fn / 13,617 statements**, 0 mismatches; `selfhost`
**158,912 B** and FNV-1a `1DC04031E6BEE7B9` unmoved, stage 2 at 348,762 B, 4/4; `ladder` **7/7** —
417,507 B `karatc`, the direct backend's **240,640 B** of machine code writing the same
**416,069 B** of C, 453,144 B after one `cc -O2`, the **805,376 B** image from stages 3 and 4,
`karatc` as machine code at **292,864 B** writing the same C; `native` 25/25 over 323,584 B;
`proofs` 11 crates / 113 comparisons; `agree` 19/0; `subset` 9/9 + 3 refused; `gui` 21/21;
`run` 6/6.

### 8.60 Ten shapes the batch did not have to fix, recorded

A probe batch of ten statement-and-expression shapes — division and modulo with both signs, unary
minus on a field and on a call, a function whose body is an `if`, two compound assignments on fields,
a nested loop whose `continue` is in the outer and whose `break` is in the inner, the four bit
operators, the three escapes, `.len()` on a binding and on a literal, a comparison stored in a `let`,
and two casts — came back with **no disagreement**: every line the image printed was the line
`karat run` printed, byte for byte, on the first compile.

Two are worth naming, because they are the shapes where a backend goes wrong quietly. `-7 / 2` is
`-3` and `-7 % 2` is `-1` in both engines: `idiv` truncates toward zero, which is what Rust's `/` and
`%` do, and the sign of the remainder is the dividend's — a language that chose floor division would
need a routine on both sides of this line. And `-1 as u8 as i64` is `-1` from both engines: a cast
chain nobody writes on purpose, recorded because it is the shape that catches a backend which
reinterprets a value instead of converting it.

`bootstrap/karatn/examples/ops.krt` is the thirty-second example — 131 B of output, 14,848 B of image,
the same from stages 0, 1 and 2 — and pins all ten shapes.
Measured: `bootstrap/karatn.ps1` **141/141**; `diff` 63 files / **148,220 tokens**; `shape` **1,055
items**; `census` **672 fn / 13,646 statements**, 0 mismatches; `karat check` 20 crates / 22 files /
**614 fn / 363 goals** — the output fixtures live beside a crate rather than inside one, which is
why the census rose by three functions and the check did not; stage 0 668,160 B, the fixpoint
805,376 B and the C route 705,467 B are unmoved, because no compiler code changed.

### 8.61 The import table, as a table

`karatn`'s PE writer had ten imports and five numbers that described them, every one written by
hand: `OBJ_BASE = 40` (the descriptor and its terminator), `ILT_SIZE = 96`, `HN_SIZE = 158` with the
sum `16 + 12 + 14 + 14 + 12 + 14 + 14 + 18 + 17 + 26` in the comment beside it, `DLL_SIZE = 13`, then
ten `h64` lines for the ILT, the same ten for the IAT, and ten `h16` + `wstr` pairs for the
hint/name block. An eleventh import from a *second* DLL would have meant a second descriptor, a
second DLL name, three more numbers and a hand-checked offset for every entry after the insertion
point — and the numbers that were already there had drifted: `VirtualAlloc` is twelve letters, so
its entry needs `2 + 12 + 1 = 15` bytes rounded up to 16, and the table gave it 14. It worked only
because the next entry's two-byte hint is zero, which supplied the missing NUL. A hand-written
table that is two bytes wrong and incidentally correct is a table nobody can add a row to.

The table answers two questions — which DLL a slot comes from (`imp_dll`) and what that slot is
called (`imp_name`) — and everything else is a prefix sum over the answers:

- `obj_base() = (NDLL + 1) * 20`, so the descriptors and their terminator are counted, not
  remembered. (The plan in `00 § Open` predicted 64 bytes for two DLLs; the arithmetic says 60 —
  two descriptors and one terminator is three twenty-byte rows. That is the whole argument for
  making it a formula.)
- `dll_ilt_off(d)` sums `(dll_count(i) + 1) * 8` over the DLLs before `d`: each DLL gets its own
  contiguous run of ILT slots and its own zero terminator, and the IAT has the same shape, so one
  offset serves both.
- `slot_off(idx)` turns a slot *number* into a place inside its DLL's run — which is what `FIX_IAT`
  patches now, `iat + slot_off(arg)`; `call_iat` still takes the number, so not one call site
  changed.
- `hn_off(idx)` sums `align(2 + len(name) + 1, 2)`: an even offset, a two-byte ordinal, the name,
  its NUL. No gap and no overlap left for a rename to break.
- `dll_name_off(d)` sums `len(name) + 1` over the DLLs before `d`.

`NDLL = 2`, `NK32 = 10`, `NIMP = 11`: kernel32's ten, and — the first import in this tree from
another DLL — `user32!GetSystemMetrics`, the metric `ui` asks for first when it needs a screen
(layer 2 of `§ 8.25`). The layout that falls out is descriptors 60 B at `.rdata` 0, strings from 60,
ILT 104, IAT 104, hint/name 178, DLL names 24; the import directory entry is `obj_base()` and its
size is `(NDLL + 1) * 20`.

**The gate.** `bootstrap/karatn/examples/imports.krt` is an ordinary eight-line program — a `.len()`
on a `str`, an `11`, and a two-iteration loop — and section 4a of `bootstrap/karatn.ps1` reads its
*image*: two import descriptors followed by twenty zero bytes, `kernel32.dll` then `user32.dll`,
eleven hint/name entries whose names match the slot list in order, every ILT slot mirrored in the
IAT, and every entry starting with ordinal 0 and ending with a NUL. That is a structural assertion
and not a parity check, and the section says so: nothing in `karat run` has a Win32 face, so there
is no interpreter answer to compare against. The second opinion is the loader — an image naming an
export its DLL does not have does not start, and all 33 output fixtures are run — and the names
themselves, which are asserted byte for byte rather than trusted to the compiler that wrote them.

Measured: `bootstrap/karatn.ps1` **148/148** — `imports` is 11,776 B of image and 17 B of output;
stage 0 **666,112 B** (297 fn, 661,033 B of x86-64, 134 strings); the fixpoint **802,816 B**,
identical from the pipe, from an argument, from the compiler's own `write_bytes` and from the C
route, which is **704,506 B** of exe; `diff` 64 files / **148,362 tokens**; `shape` **1,068 items**;
`census` **686 fn / 13,687 statements**, 0 mismatches; `karat check` 20 crates / 22 files / **627 fn
/ 369 goals**; `selfhost` **158,912 B** and FNV-1a `1DC04031E6BEE7B9` unmoved, 4/4; `ladder` **7/7**
— 417,507 B `karatc`, **416,602 B** of C for `karatn`, 452,281 B after one `cc -O2`, the 802,816 B
image from stages 3 and 4, `karatc` as machine code at 292,864 B; `native` 25/25 over 323,584 B;
`proofs` 11 crates / 113 comparisons; `agree` 19/0; `subset` 9/9 + 3 refused; `gui` 21/21; `run`
6/6; `bench` four kernels inside their ceilings.
### 8.62 `.len()` as a method, in every engine

`.len()` did not exist in the Rust direct backend, and the way it was found is the way the best
gaps in this tree are found: by writing the compiler. During v0.81 two `nm.len()` calls went into
`bootstrap/karatn`'s own source, `karat native bootstrap/karatn` answered
`error[E-0001]: direct backend: this expression form is not in the direct subset yet`, and the two
lines were rewritten as `len(nm)` to get the gate open. That is the inversion `§ 8.25` names, one
level down and this time measured: the *Karat-written* compiler accepted a form the *Rust* one
refused — and the form is not exotic. `§ 4`'s list of "methods the backend knows" begins with
`len`; the interpreter has answered `s.len()` on a `str` and `a.len()` on an array for longer than
`tests/native` has existed; and `karatn` has answered `.len()` on a `str`, a `[i64]`, a `[str]`, a
struct array and a `bytes` since v0.76 (`§ 8.55`), including the `a[i].len()` a census
walks an array with.

**One load, and the receiver's type is what makes it a length.** A `str` is `[u64 length][bytes…]`,
a `[i64]` is `[i64 count][elements…]`, and a `bytes` is the string's shape with bytes in it
(`01 § 19`). So `.len()` is `mov rax, [rax]` on a value that already points at the count — the same
instruction the builtin `len(x)` lowers to, which is why the two spellings are one code path rather
than two. The load only means "length" if the receiver *is* one of the three, so `Expr::Method` is
refused at the call site when the receiver's type is `i64`/`bool`/unit:
``.len()` on something that is not a `str`, a `[i64]` or a `bytes` ``. Emitting the load anyway
would read whatever the number happened to be and print it as a length, which is the class of
miscompile this backend exists to refuse.

**A method it does not know is now refused by name.** The old message was `a method call` — the
same four words for `push`, `split`, `to_fixed` and a struct's own method, so the one thing a
reader needed (which method) was the one thing it did not say. It says ``the method `push` `` now,
which is how a refusal is supposed to read (`§ 4`: "a refusal names the construct, not just the
line").

**The other two engines disagreed, and the layout says they were the outliers.** `b.len()` on a
`bytes` was refused by the `c` backend — `` `len` is not a method the `c` backend implements `` —
because its method table keys on `Ty::Arr(_)` while a `bytes` is `Ty::Bytes`, a separate type with
its own runtime constructor; and refused by the interpreter,
``error: runtime: bytes has no method `len` ``. `karatn` had answered it since v0.76, and the
direct backend answers it for a reason it cannot escape: a `bytes` and a `[i64]` are the same value
shape there — one count word followed by data — which is the whole argument of `§ 8.21`. Two
answers against two is not a tie to settle by vote, and the layout decides: the `c` backend gained
`(Ty::Bytes, "len") => krt_bytes_len(..)` — the function the builtin `len(b)` already used — and
the interpreter gained a `Value::Bytes` arm. What matters is that the count is not `strlen`: a
buffer holds NUL bytes, and the fixture puts one in front before asking.

**The gate.** `tests/native/n26-strlen` prints nine lines and asks for `len` in every shape a
program reaches it: a literal, a `let`, a parameter, a call result, an empty string, two strings
added, an array from `zeros`, a buffer from `bytes` with `set_byte(b, 0, 0)` in front of its data,
and one expression that adds two lengths. The expectation was written from the spec first — the
nine lines in the order they are printed — and `karat run` then agreed line for line; the `16 16`
line is the one that would have failed if the buffer's length had been measured with `strlen`, and
the `10 6` line is `a.len()` in a `while` whose `decreases` clause is itself a method call.

**Measured.** `tests/native.ps1` **26/26** over **328,704 B** of image (up 5,120 B: `n26-strlen`
itself, 5,120 B, 3 fns, 3,020 B of x86-64, 19 strings); `karat check tests/native/n26-strlen
--deny-warnings` is 0 errors; `karat build tests/native/n26-strlen --run` prints the same nine
lines through C; and `karat native bootstrap/karatn` is unchanged at 666,112 B with the fixpoint at
802,816 B — `.len()` cost nothing anywhere it was not used, which is what an added arm of a match
is supposed to cost.

### 8.63 `ui::Color` and `ui::Rect`, and a refusal that names the name

`ui` is the window module: the runtime supplies it, and `karat run` draws with it. Until this
version both compilers refused the *whole* module with one sentence (`§ 8.25`), and the sentence
was an improvement on the parse error it replaced — `cannot parse near byte 478 (check 92)` — but
it still could not say which part of `ui` was missing. Two of the module's five names are not a
window at all. `Color` is three components, `Rect` is four numbers, and the two constructors are
`impl` functions that build them:

    pub struct Color { r: u8, g: u8, b: u8 }
    pub struct Rect  { pub x: i32, pub y: i32, pub w: u32, pub h: u32 }
    impl Color { pub fn rgb(r: u8, g: u8, b: u8) -> Color }
    impl Rect  { pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect }

That is the ordinary struct lowering this compiler already has, and it is now lowered — by
prepending the source those four items would have been to the unit before it is read
(`ui_prelude`), so a crate that imports `ui::{Color, Rect}` compiles like one that had declared
them itself. The prelude is twenty-seven lines: two `struct`s with `i64` fields in the order
`karat run`'s objects carry them, and two `impl`s whose constructors store what they were given. A
field read is a slot read, a whole value through `{}` prints as `Color { r: 10, g: 20, b: 30 }`, and
a field written back is a slot write.

**The mechanism, and why the prelude is source.** `Color::rgb` truncates each component to a byte,
because `karat run` builds a `Color` with `as u8`. The prelude says `r & 255`, which is the same
truncation in two's complement — `Color::rgb(300, -1, 7)` is `44 255 7`, and the fixture prints
exactly that. Everything the prelude adds is dead code for a crate that imports none of it, and for
one that imports both it is code the parser was going to walk anyway.

The import itself is read as syntax, by line starts: `use`, spaces, `ui`, `::`, then either
`{a, b}` or one name. Each name is then answered — `Color` and `Rect` are the subset, anything else
is refused *by that name*:

| what the crate writes | what it reads |
| --- | --- |
| `use ui::{App, Canvas, Color, Rect, Exit};` (all of `examples/gui-demo`) | `` `ui::App` is not in this compiler's subset (docs/12 § 8.63) `` |
| `use ui;` | `` `use ui;` imports the whole window module, which is not in this compiler's subset `` |
| `use ui::*;` | `` `ui::*` is not in this compiler's subset `` |
| `Color::WHITE` in code | it compiles: a constant of a runtime type is a value since § 8.64 |
| a name this compiler does not know | `ui` is imported with a name that is not `Color` or `Rect` |

The last row is the one place the message cannot carry the name: this file builds a `str` out of
bytes in exactly one place (the prelude), and a comparator table of six literals was cheaper than a
string builder for a diagnostic.

`Color::WHITE` **was** the interesting case, and it is history as of `§ 8.64`: `vendor/ui`
declares it as a `pub const` inside `impl Color`, this compiler read an `impl` block as a list of
functions only, and the declaration answered `check 80` on its own. So the name had no value, and a
program that read it was refused rather than left to a byte offset. That check looked at *code
only* — a `//` comment, a `/* */` block and a string literal were skipped, because
`examples/gui-demo` is documented in exactly the sentences that mention this name, and v0.43 shipped
the same false refusal once already (`07` Pass 67, R67-08).

The refusal is gone, and nothing about it was weakened: an `impl` constant is a value in all three
engines now, the prelude declares the three `Color` constants `karat run` answers (so `WHITE` is
the prelude's like any other value), and `ui_white` with its fourth refusal code was **deleted**
rather than bypassed. What survives of that paragraph is the rule it was about: a name in a comment
is documentation, and `ui-comment` still compiles, runs and prints.

Two consequences worth writing down. Prepending the prelude moves every byte offset the parser
sees afterwards by its own length, **535 B** for a crate that imports `ui` (182 of them the three
constants `§ 8.64` added) — which is why the refusals here name types instead of positions. And
the Rust direct backend (`karat native`) still
refuses `ui` whole: `Color::rgb` is an associated function and that backend has no rule for calling
one (`§ 8.8`), so this is the one compiler of the three with the two types, and its sentence is the
one it printed before, unchanged. The inversion `§ 8.25` ends on is now visible in both directions,
and neither direction is a lie: each backend says what it can do.

**The gate.** `bootstrap/karatn/examples/ui-types.krt` is the thirty-fourth fixture: one crate that
imports `ui::{Color, Rect}`, reads three fields, prints two whole values, asks for a component out
of range (`300` and `-1`), writes a field back, takes a `Color` that came out of a function, and
reads the three constants `§ 8.64` gave the prelude. Its eight lines must equal what `karat run`
prints for the same source, byte for byte — the expectation was taken from the interpreter first,
and it is `132 B` of text. Three refusal checks in `bootstrap/karatn.ps1` (section 4b) assert each
row of the table above with its own exit code 65 and an empty image; a fourth compiles the name
that table used to refuse — `Color::WHITE` — and runs it, which prints `255 255`; and a fifth
compiles a file whose comment mentions the name and whose code does not, which must print
`Color { r: 1, g: 2, b: 3 }`.

**Measured.** Stage 0 (`karat native bootstrap/karatn`) is **677,376 B**, 302 functions, 671,586 B
of x86-64, 166 strings — up 3,584 B and 2,873 B over v0.83, since `ui_white` left and `assoc_const`
arrived; the fixpoint is **815,104 B** and the C route is **708,599 B**. The `ui-types` image is
16,384 B and prints `132 B`. `bootstrap/karatn.ps1` is **158/158**, and the other thirteen gates
are green in the same run.

### 8.64 A `const` inside an `impl` is a value, in all three compilers

`vendor/ui` declares one constant, and it is the shape this version is about:

    impl Color { pub const WHITE: Color = Color { r: 255, g: 255, b: 255 }; }

`01 § 3` says every item is order-independent and that a `const` is an item wherever it is written.
Until v0.83 that was true of a `const` at the top of a file and false of one inside an `impl`
block, in three different ways — and the three ways are worth writing down separately, because
each was a *different* refusal of the same program:

| engine | what `Color::WHITE` was before this version |
|---|---|
| `karat run` | three names hardcoded in `Expr::Path` (`WHITE`, `BLACK`, `GRAY`, `interp.rs`'s `native_assoc`), and a `P::ZERO` the program declared itself was ``undefined name `P::ZERO` `` |
| `karat build` | ``cannot infer the type of `Color::WHITE` `` — the `c` backend had no rule for a path with `::` in value position, so a constant whose value it must emit was refused |
| `karatn` | the whole of `ui` minus `Color` and `Rect`, and the associated constant refused by name (`§ 8.63`) |
| `karat native` | ``the name `ZERO` in value position is not in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C`` — and the second half of that sentence was **false** |

So the fix is the general shape, not the four names: `Type::NAME` in value position is a constant
of the type, read as a value.

**The mechanism, engine by engine.** The interpreter evaluates a crate-level constant into its
global table, and now walks `prog.impls` afterwards, evaluates each `impl`'s constants the same
way, and stores them under the key `format!("{}::{}", imp.ty, name)` — which is exactly the key
`Expr::Path` already builds for a two-segment path, so the lookup needed nothing. `cgen` records
the same pairs in `collect()` (before the `native_ty` skip, because `Color::WHITE` is a constant
of a *runtime* type whose body belongs to the runtime and whose value belongs to the crate), emits
them as `static const krt_color C_Color_WHITE = ((krt_color){…});`, and `path()`/`ty()` read the
pair as a constant of that type. The three `Color` constants the runtime owns are a table
(`ui_const_ty`) rather than a `static`, because a crate that imports `ui` writes no `impl` for it:
`((krt_color){(int64_t)255, (int64_t)255, (int64_t)255})` is the value, and its type is
`Ty::Struct("Color")`.

`karatn` is the engine where this cost something, and the cost is one word. `scan_impl` and
`parse_impl` met two items they did not know — `pub` and `const` — and both now step over `pub`
and hand `const` to the one parser that reads constants (`parse_const`), with `S_CURSD` set to the
`impl`'s struct id for the length of the block. The struct-valued constant table `S_SCONST` grew
from four words per entry to six: the name range, the value range, **the owner** (the struct id,
`0` for a crate-level constant) and **the slot** `struct_consts` builds the value into. The owner
is what makes the name readable *through the type*; the slot is what makes it readable at all
without searching the symbol table by text. `expr_assoc` — the function that turns `Type::NAME`
into a call — now asks `mt_find` first and falls back to `assoc_const`, which finds the entry by
owner and name text, loads the address the slot holds, and then lets the text after it continue
(`Color::WHITE.r` is a field of the block, `Color::WHITE.at(3)` a method on it). `expr_struct_kind`
learned the same shape, so `let w = Color::WHITE;` keeps `w` a struct instead of a number. And the
prelude (`§ 8.63`) now declares the three constants `karat run` answers:

    impl Color {
        pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };
        pub const BLACK: Color = Color { r: 0, g: 0, b: 0 };
        pub const GRAY: Color = Color { r: 128, g: 128, b: 128 };
        fn rgb(r: i64, g: i64, b: i64) -> Color { … }
    }

That is why `ui_white` — the scan that looked for the name in code so it could be refused — is
**deleted** rather than kept, and with it the fourth refusal code in `ui_name`. The prelude grew
from 353 B to 535 B and from twenty-four lines to twenty-seven.

**What is still refused, and by whom.** Two rows, and they are in the table of `§ 8.8`:

| shape | `karat run` | `karat build` | `karatn` | `karat native` |
|---|---|---|---|---|
| `Type::NAME` where the value is a struct | yes | yes | yes | refused by name (`§ 8.8`) |
| `Type::NAME` where the value is a number | yes | yes | yes, since `§ 8.65` | refused by name (`§ 8.8`) |
| `Type::NAME` where the value is a string or a float | yes | yes | `check 94` | refused by name (`§ 8.8`) |
| `{}` on a runtime value (`Color`, `Rect`) | `Color { r: 10, g: 20, b: 30 }` | yes, since v1.32 (`§ 8.113`) | yes | refused with the whole of `ui` |

The `check 94` row is `karatn`'s, and `§ 8.65` closed half of it: a number constant inside an
`impl` was refused because the number table is keyed by name alone, and two `impl`s can carry the
same name. `S_CONST` grew an owner word, `assoc_number` reads it, and the number row moved one line
down to `yes` — the move this table is for. A string or a float constant inside an `impl` is still
`check 94` at the item: `S_TCONST` and `S_FCONST` are still keyed by the name, and a folded string
literal does not set the kind track (`S_SFLAG`) an image needs before `{}` can print it, so the two
are refused by number rather than read as crate-level constants with names nobody wrote.

The third row closed a bug this version found rather than caused. `println!("{}", w)` on a
`Color` used to emit `krt_put_s(w_1, 0, 0)` — `krt_put_s` takes a `krt_str`, the argument was a
`krt_color`, and `cc` rejected the generated C with its own words about a type mismatch, which
`karat build` reported as "this is a bug in the backend". That was true, and it is now a refusal
that names the type: `` `{}` on a `Color`: a runtime type has no rendering in the `c` backend yet;
`karat run` prints `Color { … }` ``. The rendering exists in `karatc` (`§ 8.50`) and in `karatn`;
`cgen` has it for structs a crate declares (`krt_show_S_…`) and not for a runtime type, so it says
so instead of emitting C that cannot compile.

**The gate.** `bootstrap/karatn/examples/assoc-const.krt` is the thirty-fifth fixture: two structs,
two `impl` blocks with `pub const` values, and five lines — the value bound to a local and read as
fields, a field of the path itself, a method called on the value (`P::ONE.at(3)`), a second type's
constant multiplied by a crate-level one, and `P::ZERO.x + Q::TWO.n`. Every line was taken from
`karat run` first and is printed byte for byte by stage 0, stage 1 and stage 2 of the compiler.
`ui-types` (`§ 8.63`) gained the other half: `Color::WHITE`, `Color::GRAY` and `Color::BLACK`
read as values, eight lines and 132 B. The `c` backend and the evaluator are checked by
`tests/proofs.ps1` on the same sources, and `karat native`'s refusal is the sentence `§ 8.8`
records.

**Measured.** Stage 0 is **677,376 B** (302 functions, 671,586 B of x86-64, 166 strings) against
673,792 B in v0.83: `ui_white` (52 lines) left, `assoc_const` (29 lines) and the two item branches
arrived, and the prelude grew 182 B, which is 182 of every image a `ui` crate links. The fixpoint
is **815,104 B**, and 815,104 B is also what the pipe, the argument form, the compiler's own
file write and the C route produce. `assoc-const.exe` is 12,800 B and prints 15 B; `ui-types.exe`
is 16,384 B and prints 132 B. `bootstrap/karatn.ps1` is **158/158**: one refusal check removed
(the name that is now a value), four added — the fixture's three and the positive check.

## 8.65 — a `const` inside an `impl` is a number too

`§ 8.64` made `Type::NAME` a value when the constant holds a struct: the value is built once at the
top of `main` and the name loads the slot it landed in. A `const` inside an `impl` can also hold a
number, and there the value *is* the initialiser — `impl Body { pub const SIDES: i64 = 3; }` — so
nothing has to be built and no slot exists to load. It folds at the read, exactly as a crate-level
constant does, and both engines that read a value already agreed on that shape: `karat run` inserts
every `impl` constant into one table keyed by `Type::NAME`, and `cgen` writes every one of them as
`static const C_T_NAME`. Only `karatn` refused, and it refused the whole initialiser by number.

The refusal was one line and it was right about what was missing: the number table was `packed
name → value`, with no word for the type that owns the name. Two types can carry the same name —
`A::N` and `B::N` are one name in two `impl`s — so a table keyed by name alone answers the first for
both, which is a wrong answer rather than a missing feature. The table grew a third word:

| table | was | is | capacity in the same span |
|---|---|---|---|
| `S_CONST` (numbers) | 2 words: packed name, value | 3 words: packed name, value, owner | 341 entries |
| `S_TCONST` (strings) | 4 words | 4 words, unchanged — still refused here | 144 |
| `S_FCONST` (floats) | 3 words | 3 words, unchanged — still refused here | 128 |

No region moved: each table's span is what it always was, so a wider row is fewer rows, and the
only capacity that changed is the number table's, from 256 to 341 — a compiler compiling a compiler
uses a handful of named numbers and the span had room for more besides.

`parse_const` writes `S[S_CURSD]` into the third word, at the item, which is the same value
`struct_consts` reads back out of the struct table (`§ 8.64`). Registration is keyed by that word
too — `const_find` takes the owner as an argument now — so the first pass and the second visit agree
about which entry is "this one", and a second `impl` of the same name adds a row instead of finding
the first one's. At a read, `expr_assoc` asks `assoc_const` for a struct constant, and when the
struct table has no row it asks `assoc_number`, which searches the number table for `owner == sd`
and the name, then emits `mov_imm` with the value. Only then is `check 64` reported.

Two shapes are still refused inside an `impl`, both by `check 94`, both at the item: a `str`
constant and a `f64` constant. Their tables have no owner word, and adding one is not a mechanical
change — `f64_scan` decides a `{:.2}` slot from `fconst_find`, and `str` has a kind track
(`S_SFLAG`) that a folded literal does not set. The row in `§ 8.8` says what each would take; the
first half of it — a number — came off this version.

**The gate.** `bootstrap/karatn/examples/impl-number.krt` is the thirty-sixth fixture, 12,288 B of
image and 11 B of output: `Type::NAME` bound to a local, multiplied at the read, read inside a
method body (`Body::SIDES * 2`), read from a second type's `impl` with the *same* name, and added to
the first in one expression — `3 6`, `6`, `7`, `10`, byte for byte against `karat run`. Two
refusal checks assert the half that is still refused: `str` and `f64` constants inside an `impl`
exit 65, write no image, and say `check 94`.

One gap was found by writing the fixture and is *not* closed here: a struct literal in receiver
position — `Body { n: 4 }.twice()` — is `check 63` in `karatn`, because the member call reads a name
and a literal has none; the evaluator and the `c` backend both accept it. The fixture binds a local
first, and the row is recorded rather than papered over: a literal receiver needs the call to take
the block the literal just built, which is the same address the local would hold. `§ 8.66` closes
it — the address was already there, and what was missing was the kind the `.` is answered with.

**Measured.** Stage 0 is **679,424 B** (303 functions, 673,478 B of x86-64, 166 strings) against
677,376 B in v0.84: `assoc_number` (19 lines), the owner word, and the two narrowed guards.
`impl-number.exe` is 12,288 B and prints 11 B. `karat run` and the binary print the same four lines;
`karat build`'s C prints them too, and reports `0 op(s) proved in range, 3 check(s) kept` because
every operand here is a folded constant.

## 8.66 — a value with no slot can be a receiver

`§ 8.65` ended by recording the gap its own probe found: `Body { n: 4 }.twice()` was `check 63` in
`karatn` while `karat run` and `karat build` both printed `8`. The paragraph said what it would take
— the call has to take the block the literal just built — and that was already true: the block is
in `rax`, which is where a method reads its receiver. What the literal did not have was a *kind* for
the `.` to be answered with.

`expr_prim` reads a primary and then loops on `.`, asking `rt_method_kind` what the receiver is. A
literal has no slot, so no symbol table said. The primary says it now: `expr_struct_new` ends with
`S[S_MK] = KIND_STRUCT + sd`, and `expr_assoc` ends with `S[S_MK] = fn_ret_kind(S, lbl)`, so
`Body::new(5).twice()` is the same shape. The loop learned one branch — a struct kind is a field or
a method of that type, which is `expr_member`, the walker a bound local already used.

That is one face of the shape. The other is the binding. `let b = Body { n: 4 }.twice();` asked
`expr_struct_kind` what `b` holds, and that function answered `KIND_STRUCT + sd` at the literal and
stopped reading, so `b` was marked a struct, `{}` walked `8` as a block address, and the image died
where the interpreter printed `8`. The repair is a helper, `chain_kind`, which walks `.field` and
`.method(..)` hops from a struct id and answers what the chain ends on: a struct, `KIND_STR`,
`KIND_F64`, or `0` for a number. The literal branch steps over its `}` first, counting nested
literals and skipping string bodies, so `S { name: "}", k: 2 }.k` is not cut at the quote; the
associated-call branch steps over its argument list, then walks the same helper.

**One write was tried and removed.** Setting `S[S_MK]` at both ends of `expr_member` looked like the
tidy place to keep the kind honest, and it broke two fixtures: `S[S_MK]` is one scratch word, so a
field read *inside an argument* — `len(p.v).to_string()`, twice in `strmeth` — wrote the argument's
kind into the receiver's slot, and `strmeth` printed 56 B where 71 were expected while `http-demo`
printed a request table with the wrong bytes. The kind is set where a primary ends, never inside a
walk other expressions run through.

**What is still refused.** A method that answers a number cannot be a receiver for `.to_string()` in
a chain that started at a literal: `P { x: 4 }.sum().to_string()` is `check 55`, where `karat run`
prints `4`. `len(p.v).to_string()` is that text with a call at the front and compiles, because
`rt_is_str` stops its scan at a `{` — a literal receiver cannot be known to end on text, and a
printer that guessed would write the string's address instead of its bytes, so the shape is refused
by number rather than approximated. `karat native` refuses the whole crate for its methods, which is
`§ 8.8`'s existing boundary and not this shape.

**The gate.** `bootstrap/karatn/examples/literal-receiver.krt` is the thirty-seventh fixture,
13,312 B of image and 15 B of output: a literal's method, a literal bound to a local, a chain through
a struct-answering method called on a literal, an associated call as the receiver, a `}` inside a
string field, and a field read at the end of a chain — `3`, `10`, `26`, `10`, `2`, `9`, byte for
byte against `karat run`.

**Measured.** Stage 0 is **684,544 B** (304 functions, 678,558 B of x86-64, 166 strings) against
679,424 B in v0.85: `chain_kind` (74 lines), the two `S[S_MK]` writes, the loop branch, the literal
`}` scan and the argument skip. The fixpoint is **822,272 B**, identical from the pipe, from an
argument, from the compiler's own write and from the C route (**710,697 B**). `literal-receiver.exe`
is 13,312 B and prints 15 B; `karat run`, the image and the `c` backend print the same six lines.

### § 8.67 The import table names every DLL the window needs

`§ 8.61` made the import table a table: two `#[link]` blocks in Rust, `imp_dll` and `imp_name` in
Karat, every offset and block size a prefix sum over the rows. What it did not have was the third
DLL. `docs/00 § Open` layer 1 says "more than one DLL descriptor (`user32.dll`, `gdi32.dll`)"; v0.81
shipped two, and the drawing half — nineteen calls out of `tools/karat/src/ui.rs` — was still in
Rust only. `vendor/ui` cannot draw with `kernel32` and one `GetSystemMetrics`.

So the rows are there now, and nothing else changed. `NDLL` is **3**, `NK32 = 10`, `NUSER = 1`,
`NGDI = 19`, `NIMP = 30`; `imp_dll` answers 0, 1 or 2 by comparing against the two boundaries,
`dll_file` names the third file, `dll_count`/`dll_first` follow the same prefix-sum shape, and
`imp_name` carries slots 10 to 29 as rows. The hint/name block, the ILT/IAT runs, the descriptor
array and its terminator are computed from the rows, so none of them has a constant to forget
(`§ 8.61` is why that was worth building).

The order is the C host's: `CreateCompatibleDC`, `CreateDIBSection`, `SelectObject`, `DeleteObject`,
`DeleteDC`, the three brushes and pens, `SetTextColor`, `SetBkMode`, `TextOutW`,
`GetTextExtentPoint32W`, `CreateFontW`, `BitBlt`, `Ellipse`, `RoundRect`, `MoveToEx`, `LineTo`,
`SetTextAlign`. A slot number is a row index, and every call site that will draw one day reads that
index out of `imp_name` instead of remembering it.

**The one thing that broke, and it is the lesson.** The first edit rewrote `imp_name`'s tail and
dropped the `idx == 9` row on the way, so `GetActiveProcessorCount` fell through to the final
`"SetTextAlign"` — a real export, but of `gdi32`, asked of `kernel32`. The image compiled, the
structure check passed (the rows were thirty, in order, mirrored, with a zero hint each), and the
process did not start: `0xC0000139`, `STATUS_ENTRYPOINT_NOT_FOUND`, from the loader. A table with a
fallback row has exactly one failure mode and it is silent in the compiler. The gate now names
thirty rows by name rather than eleven, which is what caught it.

**Measured.** Stage 0 is **686,080 B** (304 functions, **679,756 B** of x86-64, **186**
strings) against 684,544 B in v0.86: five constants, three branches, six more rows of `imp_name`
and the `imports` fixture's literal. The fixpoint is **825,344 B**, identical from the pipe, from
an argument, from the compiler's own write and from the C route (**711,773 B**). `bootstrap/
karatn.ps1` is **166/166**: the import section reads the image's own directory — **80
bytes**, three descriptors and a 20-byte terminator, each naming its own file, thirty hint/name
entries with a zero hint and a NUL, each ILT slot mirrored in the IAT — and it was the only check
that changed, because no fixture calls a `gdi32` slot yet.

**What is still refused, and it is now the whole of layer 2 onward.** Nothing in the tree takes
the address of a `gdi32` slot: the `Canvas` the demo draws through is a value type whose methods
are Rust in `karat run` and absent here, `App::on_draw` takes a closure, and a window needs
`RegisterClassExW` with a callback address and a message loop. The rows are the prerequisite, not
the drawing: `docs/00 § Open` stays open, with layer 1 done and layer 2's first data (the
`BITMAPINFOHEADER` and the `RECT` field order) next.


### § 8.68 An image that draws, and a window it opens itself

`§ 8.67` ended by naming layer 1 as done and saying the *drawing* — a `BITMAPINFOHEADER`, the
`Canvas` methods, the closure in `App::on_draw`, and a window procedure — was the whole of layer 2
onward. This version closes all five layers: `bootstrap/karatn` compiles `examples/gui-demo/src/
main.krt` (69,632 bytes of image, no C anywhere) and the image it writes draws the same 780×500 frame the
evaluator draws, byte for byte, and opens a real window of its own when there is no `--shot`.

The shape of the answer is one sentence: **the prelude is Karat source, and `karatn` compiles it
like any other crate in the unit.** Everything the `ui` layer needs that is not a new instruction is
a function in the block `ui_prelude()` returns, prepended to the crate being compiled; the compiler
learned four things that were missing, each of which is a fixup or an instruction the prelude could
not express.

**Layer 2 — the ABI data, and the frame buffer.** `BITMAPINFOHEADER` is 44 bytes: `biSize = 40`,
`biWidth = w`, `biHeight = -h` (negative, so the rows run downwards and the image is top-down the way
`ui.rs` writes it), planes 1, 32 bits, `biSizeImage = w * h * 4`, and four zeroed counts. `__surface`
asks `GetDC(0)`, `CreateCompatibleDC`, then `CreateDIBSection` with a 256 MiB arena block behind it,
and reads the bits pointer out of the cell the API fills (`__peekw`). From that moment the DIB is the
frame buffer and every `Canvas` method is a write into it. The PNG encoder is in the prelude too —
signature, `IHDR`, one stored-deflate `IDAT`, `IEND`, `__b32be` for the big-endian lengths and
`__crc2`/`__adler` for the two checksums — 1,170,653 bytes for a 780×500 frame, the same bytes the
Rust encoder in `tools/karat/src/png.rs` writes, because both use stored deflate and the same filter.

**Layer 3 — the closure.** `app.on_draw(|canvas: &mut Canvas| { … })` is the one shape in which the
crate hands the frame loop a body. `ui_rewrite` scans for `.on_draw(`, skips the `|`-bracketed
parameter names, finds the body's `}` with `brace_end`, and appends `fn __draw0(canvas: Canvas) { … }`
to the end of the source — *the end*, because a body that builds a `Rect` before `struct Rect` is
declared is `check 21`; items are order-independent (`01 § 3`), passes are not. The `.on_draw(…)`
segment and its `)` are deleted, leaving `app;`, and a body-less crate gets an empty `__draw0`. One
`on_draw` per crate is the shape; a second is refused rather than silently keeping the first.

**Layer 4 — the shapes and the text.** `impl Canvas` in the prelude is the host's method table, in
the host's order: `circle(x,y,r,c)` and `ring(x,y,r,w,c)` through `Ellipse`, `line(x1,y1,x2,y2,c,w)`
through `CreatePen`/`MoveToEx`/`LineTo`, `round_rect(rect,radius,c)` through `RoundRect`,
`vgrad(rect,top,bottom)` as per-row `fill_rect`, and `text`/`text_centered`/`text_at` through one
`__txt` that calls `CreateFontW(-px,0,0,0,weight,0,0,0,1,5,0,4,0,face)` with `px = max(size * 4 / 3,
8)`, `weight = 600` for a size of 26 or more and `400` below it, face `Segoe UI`, quality 5
(`CLEARTYPE`), charset 1 — the numbers `ui.rs` uses, because a compiled frame has to be the frame
the evaluator draws, not an approximation of it.

`__wide` is the one place a string changes alphabet, and it was wrong twice before it was right: the
first version mapped one UTF-8 byte to one UTF-16 unit, so `·` and `—` took two units and every
`TextOutW` after them was off by a glyph; the second kept the unit count in a word *after* the text,
so `GetTextExtentPoint32W` measured the count. The block is `[+0] the number of units` and `[+8]
the units`, NUL-terminated, with a four-byte sequence becoming the surrogate pair it is — and
`__bptr` grew an optional byte offset so a caller can hand `TextOutW` `__bptr(block, 8)`.

**The four compiler-side gaps this layer found, all of them real**

1. *A crate-level struct constant could not be read outside `main`.* `canvas.round_rect(r, 10,
   PANEL)` stopped at byte 18,052 with `check 21`, because `struct_consts` built each constant into a
   hidden *local* slot of `main`'s frame, which no other function can name, and it ran while
   compiling `main`'s body — after the functions above it had already been compiled. The constant is
   a global word now: `.rdata` ends with `GCON_WORDS = 512` words (`rdata_body` is the block, and
   `rdata_len` is `rdata_body + GCON_WORDS * 8`), a `FIX_GCON` fixup patches the `imm64` of its
   address (`5368709120 + rdata_va + rdata_body + k * 8`), and both the declaring write
   (`struct_consts`) and every read (`sconst_crate`) go through `mov_gcon`. The read compares
   `seq(src, a, b, packed-name)` byte by byte: the first version compared offsets and answered
   `-1` for every name, which made a `const` invisible in a way that looked like a parser bug.
2. *A local bound to a struct constant forgot that it held a struct.* `let c = PANEL; c.r` was
   `check 63` — `parse_const` recorded the declared type's end into the word that had never been
   read, and `expr_struct_kind` knows a struct from `sd`. `S_SCONST`'s fourth word is the struct
   now (`sd_find`), and the new branch answers `KIND_STRUCT + sd` for a bound constant.
3. *`sin` and `cos` answered an integer.* `let a = sin(0.5) * 26.0;` printed `9223372036854775.808`
   from `to_fixed`, `a as i64` was `INT64_MIN`, and the waveform in the demo was a flat line: `is_f64_at`
   lists the builtins whose answer is a double, and `sin`/`cos` were not on it. They are, and they
   are imported — `ucrtbase.dll` slots 52 and 53 — because that is the routine Rust's `f64::sin`
   calls on Windows: x87's `fsin` is not correctly rounded, and one frame in a thousand would have
   differed in the last bit (`§ 8.38` is the same argument for `pow`).
4. *A `const` in an `impl` is a value anywhere in the crate.* `§ 8.64` and `§ 8.65` gave `Type::NAME`
   a value and then a number; the crate-level case above is the same table with owner 0, so the
   reading path is shared rather than doubled.

**Layer 5 — a window the image opens itself.** A window needs one thing no fixture had ever needed:
a pointer to Karat code, in an `imm64`, in a class the OS calls back. Two instructions and one
builtin carry it.

`const FIX_ABSL = 8` is that fixup: `arg` is a label id, and the value written is `5368709120 + 4096
+ S[S_LBL + arg]` — image base, plus `.text`'s RVA, plus the label's offset. `__caddr(name)` resolves
the name with `fn_find` and emits `mov rax, imm64` followed by `fx(FIX_ABSL, site, lbl)`. A name,
not an expression: taking the address of a local would need a stack that outlives the call.

`__pokeq(p, i, v)` is the second: `__poke` writes a *dword*, and `WNDCLASSEXW.lpfnWndProc` is eight
bytes wide. The first version of the bridge stored the low half of `__wndproc`'s address into the
class, `CreateWindowExW` sent `WM_NCCREATE` to `0x0000xxxx`, and the process died with
`0xC000041D`, `STATUS_FATAL_USER_CALLBACK_EXCEPTION` — an exception out of a window procedure, with
nothing printed and no window painted, because the crash is inside `CreateWindowExW` before it
returns. `__pokeq` is the same store with `REX.W` (bytes `76 137 4 145`), and the same window that
crashed opened on the next build.

`__wndproc(h, m, w, l)` answers four of the four hundred messages — `WM_DESTROY` posts the quit,
`WM_CLOSE` destroys the window, `WM_ERASEBKGND` answers 1 because the frame covers every pixel,
`WM_PAINT` brackets `BeginPaint`/`EndPaint` — and hands the rest back through `DefWindowProcW` as
its own return value (`return __win(17, h, m, w, l);`, because a tail expression that is a call is
one instruction cheaper and one counter shorter).

`__window(app, c, total)` registers the class (`WNDCLASSEXW`, 80 bytes: `cbSize` 80, `lpfnWndProc`
`__caddr(__wndproc)`, `hCursor` `LoadCursorW(0, IDC_ARROW)`, `lpszClassName` a `__wide` block), asks
`AdjustWindowRect` for the window size that holds a 780×500 client area, and creates it with twelve
arguments (`CreateWindowExW`, `WS_OVERLAPPEDWINDOW`, 120, 90). The `RECT` it reads back is four `i32`s
— `__peek(__bptr(wr, 8), 0)` reads `right` as a dword, and reading it as a word would have folded
`right | bottom << 32` into one number. The loop is a counter, not a condition on a flag: `while f <
total … decreases { total - f }`, `if quit != 0 { f = total } else { draw; f += 1 }`, because a loop
whose measure stalls on the iteration that sets the flag does not prove. Messages are pumped 32 at a
time per frame; the host's 14 ms sleep is a spin bounded by `GetTickCount64`, because `Sleep` is not
in the table yet and adding it would renumber all 54 slots.

**The gate.** `bootstrap/karatn.ps1` grew one section (20): the image and `karat run` render the
same eight frames of `examples/gui-demo` (`--shot`, `--frames 8 --every 1`, 1,170,653 B each,
compared as bytes), and — when the session has a desktop — the same image opened without `--shot`
runs two frames, closes its message loop and exits 0 with nothing on stderr. The import section
reads **100 bytes** of directory, four descriptors and a 20-byte terminator, four DLL names, **54**
hint/name rows, each ILT slot mirrored in the IAT, and `imports.krt` prints `8 54`.

**One quadratic, found by a gate that could not finish.** Gate 10 builds the C route
(`karat build bootstrap/karatn`) and has it compile its own source; in v0.87 that step never
returned either — the process burned CPU and the summary line was never written. The answer was
one line of `krt_runtime.h`: `krt_byte_at` called `strlen(s)` **on every read**, and a lexer reads
one byte at three or four places per character, so a 500 KB source was three million reads of a
500 KB scan — 10^12 byte comparisons for one compile. A `str` is immutable here and the arena never
frees, so one `(pointer, length)` pair cached in a static is a *true* answer for every string:
`if (s != last) { last = s; lastlen = strlen(s); }`, then the same bounds test as before, the same
`0` outside the buffer, the same byte inside. Compiling `bootstrap/karatn/src/main.krt` went from
*over five minutes, no image* to **48.3 s, 969,728 bytes** in v0.88 (972,288 B since `clear`, v0.90) — and those bytes are the image `karatn`
itself writes (SHA-256 `EF0A5AD033EFA3AC…`), so the C route and the direct backend now produce one
compiler byte for byte through three paths: native stage 0, the fixpoint, and one `cc`.

**Measured.** `karat native bootstrap/karatn` writes a 757,760-byte image (308 functions, 725,699
bytes of x86-64, 714 strings); that image writes itself as 972,288 bytes and the next generation
writes the same 972,288; `karat build bootstrap/karatn` links a 781,486-byte `karatn.exe` whose
image is those same 972,288 bytes — stage 0 is up from 686,080 B in v0.87 because of the
779-line prelude, `__caddr`, `__pokeq`, `FIX_ABSL`, `FIX_GCON` and the global constant block.
`karatn` compiles `examples/gui-demo` to a 69,632-byte `gui.exe`,
and `--shot 8` renders 8 frames of 1,170,653 bytes each, identical to `karat run --shot 8`'s — the
same SHA-256 for all eight; `--frames 2` without `--shot` opens the window, draws two frames,
closes its message loop and exits 0 with an empty stderr.

**A window that ran once.** The first `karatn`-built `gui-demo` drew one frame and returned: the
window appeared and vanished, which is what a page opened from Explorer looked like (`R113-01`).
`karat run` does not do that, and it says so in one line — `ui.rs`'s `RunOpts.frames` is an
`Option<u64>` whose `None` is *"until the window is closed"*, and the desktop path has always meant
it. The image passed `--frames`'s default as `1`, so the same program answered a different question
on one engine — rule 14's shape; the old loop was `while f < total`, which is why a budget of one
ended after one pass. `__run_body` passes
`__flagnum("--frames", 0)` into `__window` now, and `total <= 0` means *no budget*: the loop is
`while quit == 0 … decreases { 2147483647 - f }` — a variant that strictly decreases for any run a
machine can finish, and *not* a frame ceiling (rule 10: the number is a proof artefact, not a limit):
the budget is applied after the draw, `if total > 0 && f >= total { quit = 2; }`. Run with no
argument the image is still alive after 3 s and stops when the window is closed; run with
`--frames 2` it exits 0 in 0.4 s. Gate 10 asserts both, because "it opened a window" and "it kept
the window" are different claims and only the second is what `karat run` promises.

**What is still refused.** Nothing about `ui` in `karatn`; `gui-demo` is inside its subset. The `c`
backend still refuses `ui` by name (`§ 8.8`) and `karatc` with it — that is a paragraph in
`docs/00 § Open`, not a line in this section, because the C route has to lower the same prelude
before it can draw, and the prelude is Karat, which `karatc` cannot read (`§ 8.27`).

### 8.69 `a.clear()` — the length word, and the buffer that stays

An array object is `[capacity][length][elements]` and the pointer a program holds is the *length*
word (`8.42`), so the two ends of a collection are one instruction and one runtime call apart:
`push` may double the buffer, `clear` may not need to. The lowering is seven bytes —
`mov qword ptr [rcx], 0` (`48 C7 01 00 00 00 00`) after the receiver is loaded into `rcx` — and the
capacity word at `[rcx-8]` is untouched, which is the whole point: a program that fills one buffer
per frame, or per request, allocates once and then never again. The element bytes below the old
length are left as they were; no reader below the new length can reach them, and zeroing them
would cost a pass over a buffer about to be overwritten.

`karat run` answers unit from `clear`, and so does this compiler — `mov eax, 0` — because
`a.clear();` is a statement and the value is discarded. `examples/clear.krt` is the fixture: three
numbers pushed and read, cleared, two more pushed into the *same* buffer and read back through
`a[0]` and `a[1]`, a double clear on an empty array, then a `[str]` cleared and `join`ed after —
six lines of output, identical from stages 0, 1 and 2 and checked against the expectation written
from the spec before the image existed (`bootstrap/karatn.ps1`, `12 § 8.11`).

**What was not here then was `pop`, and the reason was a decision, not a lowering.** The evaluator
answered `unit` for a `pop` on an empty array, and an image has no unit kind: the honest lowerings
are "0", "an empty string", and "a trap", and each of the three is a different language. A `pop` that
answers 0 would make `let x = a.pop(); println!("{}", x)` print `0` where `karat run` printed
nothing, which is the one thing this repository does not do; so the method stayed refused by name
(`check 64`) until v1.30 decided it. The decision is the third one, and it is not a new rule: a
`pop` is the read at `n - 1`, so an empty one is the index obligation `12 § 8.7` already defines, and
both engines now answer `error[E-0700]: index -1 is out of bounds for length 0` with status 70
(`12 § 8.110`).

### 8.70 `--bare` — an image that asks the loader for nothing

Every image this compiler wrote before v0.91 asked for something: `VirtualAlloc` for the arena,
`WriteFile` for a print, `RegisterClassExW` for a window, `sin`/`cos` for a curve. `--bare` writes
the other kind. The import directory is an RVA of zero and a size of zero, the descriptor trim,
both ILT runs, the hint/name block and the four DLL names are absent, `.rdata` begins at the first
string object because there is nothing before it — `obj_base`, `ilt_bytes`, `hn_bytes` and
`dll_names_bytes` answer 0 when the flag is set, and the three fill loops in `build` are skipped
rather than made to write past the end of a block that is no longer there.

**What it refuses, by name.** A bare program may not print: `println!` stops compilation with
`karatn: bare: a print needs \`WriteFile\`, and a bare image has no import table` and exit 65, which
is the honest answer — a call site into an import directory that is not there is a crash, not a
program. The window prelude is not prepended either, because it is Karat source whose bodies end
in `CreateDIBSection`, `RegisterClassExW` and `WriteFile`; a bare program that names `Canvas`
therefore fails on "no such struct" instead of on a dead call. And the runtime is emitted as a
whitelist: thirty-five of its routines end in an import and are not emitted, while the three a
freestanding program can reach — `byte_at`, the index check, and the `ud2` an index off the end
becomes — are (`§ 8.90`). Until v1.13 the list was empty, and a program that called `byte_at`
called the image's first instruction instead.

**How it ends, and why not by returning.** Measured on this box: an image whose `main` was
`return 7;` and whose epilogue was `leave; ret` outlived its return, with four threads waiting.
Windows ends a process when its *last* thread exits, and a host that injects a DLL — an antivirus
hook, a debugger, the sandbox this gate runs under — leaves threads of its own behind, so "return
from the entry point" is a rule about the loader and not about the process. The exit that needs no
import is the one the import would have ended in:

    0 ; NtTerminateProcess(0, status)      0x2C on x86-64, 0 = the calling process

so the bare epilogue is nine instructions — `xor ecx,ecx` for the handle, `mov rdx,rax` for the
status `main` computed, `mov r10,rcx`, `mov eax,44`, `syscall` — followed by the two bytes that are
now unreachable, `leave; ret`, kept so that a kernel which does not know this number traps inside
the image instead of falling into the next function.

**Corrected at v1.23, measured (`§ 8.103`).** The handle above is `0`, and `0` is not a handle:
the kernel answers `STATUS_INVALID_HANDLE`, the syscall returns, and what ends the image is the
`leave; ret` under it — the last thread returning is what ends a process, so the status `§ 8.101`
measured arrives through `rax` at thread exit and not through `NtTerminateProcess`. A context with
no frame to `leave` passes `-1` instead, which is a real pseudo-handle, and that one terminates.

**Measured.** `examples/bare.krt` is `1 + 2 + … + 99` through a call and a loop; compiled with
`--bare` it is 5,632 B, its import directory is RVA 0 / size 0, no `KERNEL32.dll`, `user32.dll`,
`gdi32.dll` or `ucrtbase.dll` appears in the file, and running it exits with 4950. Gate 10 asserts
the bytes, the status and the refusal (`175/175`). That is rung F's first measured step — zero
imports, and a status as the answer. Of what rung F's exit criterion still wanted, two have landed
since: a heap the program supplies itself (`§ 8.91`) and an entry the caller names (`§ 8.92`, where
`main` stopped being the only name the header can hold). What is not here is an image format our
own loader defines (`docs/03`) and the dialect `examples/hello-os` is written in (`03 § 3`).

### 8.71 The fifth DLL — `ws2_32` in the table, and nothing calling it yet

Rung D of `00 § Path` starts with a table rather than a socket, because a socket call is a slot
number and a slot number is a row in `imp_name`. The table that had four DLLs and fifty-four slots
now has five and sixty-two: `ws2_32.dll` (`NWSA = 8`) appended at 54–61 — `WSAStartup`, `socket`,
`bind`, `listen`, `accept`, `recv`, `send`, `closesocket` — and not one existing slot renumbered.

Everything downstream is a prefix sum over that list, which is the point of the `§ 8.61` shape:
`obj_base` went from 100 to 120 bytes of descriptors, `hn_off` and `dll_name_off` moved on their
own, `slot_off` still answers "where this slot sits inside its DLL's run", and `build` needed no
new line at all. Gate 10 asserts the three things a table can be wrong about: five descriptors
plus a 20-byte terminator in 120 B, each descriptor naming its own DLL in order, and sixty-two
hint/name entries in slot order with every ILT slot mirrored in the IAT.

**What this is not.** It is not sockets. No program calls these eight slots; `vendor/net` is still a
declared surface whose bodies are stubs, and `examples/http-demo` still stops at "the named missing
half". Every image now carries eight dead hint/name entries — which is why `gui-demo`'s `.rdata`
grew and its 69,632 B did not: the import block lives below the first page boundary it already paid
for. Rung D's exit criterion is unchanged and one line closer: `WSAStartup` and six calls **made
from Karat**, a `Conn` that reads and writes, and a gate that runs a client against a server on
loopback and compares bytes. What landed here is the slot numbering and the structural gate those
three will be asserted by.

Measured in the same build: stage 0 **762,368 B** (309 fn, 725 strings), fixpoint **979,456 B**
byte-identical from the pipe and from an argument, `karat build` route **783,751 B**, `karatc`'s C
for `karatn` **498,534 B**, `examples/imports` unchanged at 17 B (it prints a literal, not the
table), gate 10 **175/175**.
### 8.72 The socket table, ten calls

Rung D's table gained a client and an address: 54 `WSAStartup`, 55 `socket`, 56 `connect`,
57 `bind`, 58 `listen`, 59 `accept`, 60 `recv`, 61 `send`, 62 `closesocket`, 63 `inet_pton`.
`NWSA` went 8 -> 10, `NIMP` 62 -> 64, and no descriptor or offset moved, because the import
block is a prefix sum over `imp_name`: one DLL row, ten name rows, still 120 B of descriptors.

The renumbering was free because none of the eight earlier slots had a caller — the table was
written before the calls — so `imp_name`'s tail was rewritten in one pass instead of appended
to. `inet_pton` is here rather than a hand-written parser in Karat source: it takes the
`AF_INET` or `AF_INET6` family and a NUL-terminated string and writes 4 or 16 bytes, which is
the whole address field of a `sockaddr_in` or a `sockaddr_in6`, and it makes IPv4 and IPv6 one
code path. The other nine calls are the sequence a server needs and the three a client needs,
so the next step, the calls themselves, has no slot left to add.

The gate keeps three structural checks: five descriptors followed by a 20-byte terminator
(120 B), each descriptor naming its own DLL in order, and sixty-four hint/name rows in slot
order with every ILT slot mirrored in the IAT.
### 8.73 `__ws`: the table's first caller

A table with no caller proves nothing about a socket, so rung D's second half is one builtin:
`__ws(call, a, b, c, d)`. `call` is a decimal literal 0..9 and the slot is `54 + call`; the other
four are the arguments Win64 passes in `rcx`, `rdx`, `r8` and `r9`; the answer is `rax`. Nothing
else about the ten calls is special-cased — the calls are a table row and this builtin is the
instruction that reads it.

The four arguments are written into a reserved part of the frame and loaded at the call rather
than moved straight into registers, which is the order a user call already uses (`load_arg`) and
for the same reason: an argument may itself be a call, and every call clobbers every
caller-saved register. `sub rsp, 160` keeps the stack 16-aligned and leaves the 32 bytes of
shadow space the callee is entitled to at `[rsp..rsp+32]`; the four values sit above it at
`[rsp+128..rsp+152]`, out of reach of a nested call's stack arguments.

`call` must be a literal because the slot number is inside the `call qword ptr [rip+disp32]`
instruction and a `FIX_IAT` site, so a variable cannot supply it. That is the one shape this
builtin refuses, by name, at check 61 rather than by emitting a wrong slot.

`examples/net.krt` is the measurement, and it is a real one: `WSAStartup(0x0202, &wsa)` on 512
bytes of `zeros`, `socket(2, 1, 6)` — a stream socket in `AF_INET` — and `closesocket(handle)`
on the handle that came back. The image is 59,392 B, it prints `0 1`, and it exits 0; a
`WSAStartup` status other than 0 or a handle of 0 prints a different second number. Gate 10
compiles the fixture from stages 0, 1 and 2 and checks that the three images are the same bytes
and that stdout says `0 1`.

What this does not yet do is `bind` a port, and the reason is written in the fixture and in the
rung: those calls need a `sockaddr_in` filled from `inet_pton` and a client on the other end,
which is the loopback gate.
### 8.74 A conversation on loopback, in two families

Rung D's last step is two images talking: `examples/net-srv.krt` and `examples/net-cli.krt` for
IPv4, `examples/net6-srv.krt` and `examples/net6-cli.krt` for IPv6. The server does
`socket`/`bind`/`listen`/`accept`, the client does `socket`/`connect`; the client sends the five
bytes of `KARAT`, the server checks them one at a time, echoes them, and both print numbers:
`srv 0 0 0 5 5 1` and `cli 0 5 5 1` — startup status, `bind`, `listen`, bytes received, bytes
sent, and whether the five bytes were the ones written down.

A `sockaddr_in` is sixteen bytes built with `set_byte`: family 2 at `[0]`, the port in network
order at `[2..3]`, the address at `[4..7]`. A `sockaddr_in6` is twenty-eight: family 23 at
`[0]`, the same port bytes at `[2..3]` because the first four bytes are common, and the sixteen
address bytes at `[8..23]` — `::1` is fifteen zeros and a one. Nothing parses an address string:
the bytes are written where the ABI wants them, which is also what `inet_pton` would write.

**The one thing this step taught that is not obvious:** a buffer handed to Win32 is
`__bptr(obj, 0)`, not `obj`. A `bytes` value in this runtime is a pointer to an object with a
header, so the first version of the fixtures passed the object and every call after `socket`
answered `4294967295`. `bind` refused it (an address whose family byte was the object header),
`accept` and `recv` inherited the refusal, and `WSAStartup` — which writes four hundred bytes
and returns a status rather than looking at them — answered 0 while scribbling over the header.
With `__bptr`, `bind` answers 0 and the handshake runs on both families.

Gate 10 starts the server, waits nine hundred milliseconds, runs the client, waits for the
server to exit, and compares both lines to the strings above — twice, once per family. A
mismatch in either line is a red check; so is a server that has to be killed.
### 8.75 A protocol on loopback, in one accept loop

`12 § 8.74` proved the ten calls make a conversation. This proves the conversation can carry a
protocol: `examples/http-srv.krt` accepts three connections in a loop and answers a real HTTP/1.1
request on each, and `examples/http-cli.krt` takes the path from `arg(0)`, sends a request line
built around it, and reads the answer's status back as a number.

Three pieces make the server: `header_end` finds the `\r\n\r\n` that ends the headers and answers
-1 until it is there; `find_byte` finds the two spaces of the request line, so the path is the run
between them; `run_is` compares that run against an expected sequence of bytes, `n` of them, one
byte at a time. The router is therefore three comparisons — `/` and `/health` answer 200, `/echo`
answers 201, everything else 404 — and the body and status line follow from the status. The
response is built as a `str` and handed to `send` as its data pointer and its length, which is the
`__bptr` rule of `12 § 8.73` applied to text.

The read is a loop with a flag, not a single `recv`: `over` stays 0 while the headers are
incomplete, becomes 1 when `header_end` sees the blank line, and becomes 2 when `recv` answers 0 or
less (the peer closed) or the buffer is full. A request that arrives in two pieces is therefore
read as one request, and a client that dies mid-request ends the round instead of hanging it.

Gate 10 measures the sizes the arithmetic predicts rather than the sizes a run happened to print:
a client that asks for `/health` sends 37 bytes and gets 86 back; `/echo` sends 35 and gets 95;
`/missing` sends 38 and gets 101. The three numbers differ because the status line grows from
`200 OK` to `201 Created` to `404 Not Found` and `Content-Length` grows from one digit to two —
which is exactly the kind of claim a hand-computed expectation catches and a copied run does not.
The client prints the status it *parsed* from bytes 9, 10 and 11 of the response (`HTTP/1.1 ` is
nine characters), so a server that answered the wrong thing could not pass by the client agreeing
with it.

`examples/http-demo` still stops at the socket, and the reason is a fact about the engines rather
than about the protocol: its parse and router live in the interpreter's dialect, the interpreter
has no `__ws`, and a service loop there would be a promise neither engine keeps. The compiled
engine is where a socket exists, so that is where the loop is — one accept loop, three
connections, one request each. Keep-alive, bodies read after the headers, and `inet_pton` filling
the address from text are the next rungs, not this one.
### 8.76 The address comes from text

Slot 63 was in the table from v0.93 and had no caller: the four fixtures wrote an address as four
bytes at `[4..7]` (fifteen zeros and a one at `[8..23]`), which is what `inet_pton` writes and
therefore what a correct fixture and a wrong-but-plausible one both produce. Since v0.97 the
address is parsed: `__ws(9, af, text, &addr, 0)` is `inet_pton`, `af` is 2 or 23, and `text` is a
C string the fixture builds in a `bytes` object — the characters of the source's `"127.0.0.1"` or
`"::1"` copied one at a time through `byte_at`, which reads a `str` as readily as a `bytes`, and a
zero written after the last one, because that is what the API reads to find the end.

`inet_pton` answers 1 when it parsed the text and 0 when it did not, so the fixtures print its
answer and the gate compares it: `srv 1 0 0 0 5 5 1` and `cli 1 0 5 5 1` on IPv4, `srv6 1 0 0 0 5 5
1` and `cli6 1 0 5 5 1` on IPv6. A parser that answered 1 to everything would pass those four
lines, so gate 10 also compiles a probe that parses `256.0.0.1` and `127.0.0.1` and asserts the
answer `0 1`: the first text is four numbers with one of them out of range, and refusing it is the
whole of the difference between a parser and a table.

The conversation is unchanged, which is the point. Both halves still exchange the five bytes of
`KARAT` and still print numbers rather than handles; what changed is where the address came from.
A program can now take a host name from `arg(0)` and hand it to `inet_pton` — the text path exists,
and it is exercised on both families in the one gate that also runs the conversations.
### 8.77 A second stack: `CreateThread` in the table, and a gate the fixture shuts

The socket table stopped at slot 63, so rung E had nowhere to put its two calls. Renumbering 0–63
to make room would have moved every offset a fixture and a section already quotes, and a PE image
may name the same module twice: the sixth descriptor is `kernel32.dll` again, slots 64 and 65 are
`CreateThread` and `WaitForSingleObject`, and the five rows above them are not touched. Everything
that is a prefix sum over the table follows without an edit — the object base moves from 120 to
140 (`(6 + 1) * 20`), the ILT, hint/name and DLL-name blocks each gain one descriptor's worth of
entries, and `kernel32.dll` appears twice in the name block, which the loader accepts because two
descriptors may share a module (`§ 8.61`).

`__ws` takes four values in `rcx`, `rdx`, `r8` and `r9`; `CreateThread` takes six. The fifth and
sixth go on the stack, so the call is its own shape instead of a slot number in somebody else's:

    sub rsp, 160                 ; 32 B of shadow space, two parked values, two stack arguments
    <expr>                       ; the start address
    mov [rsp + 128], rax
    <expr>                       ; the parameter
    mov [rsp + 136], rax
    xor eax, eax
    mov [rsp + 32], rax          ; dwCreationFlags = 0: it runs now
    mov [rsp + 40], rax          ; lpThreadId = NULL: the id is not wanted
    mov r8, [rsp + 128]          ; lpStartAddress
    mov r9, [rsp + 136]          ; lpParameter
    xor ecx, ecx                 ; lpThreadAttributes = NULL, the default
    xor edx, edx                 ; dwStackSize = 0, the default
    call qword [rip + slot 64]
    add rsp, 160

`__th1(h)` is the mirror image with `INFINITE` in `rdx`, which is 4294967295:

    sub rsp, 48                  ; 32 B of shadow space and one parked value
    <expr>
    mov [rsp + 40], rax          ; the handle
    mov rcx, [rsp + 40]
    mov rdx, 4294967295          ; INFINITE: wait until the thread ends
    call qword [rip + slot 65]
    add rsp, 48

The start address is `__caddr(f)`, an immediate the loader fixes up when it relocates the image,
so a program starts a function of its own code without knowing where the image was placed. The
parameter is one pointer, because `LPTHREAD_START_ROUTINE` takes one; shared state therefore goes
through a `bytes` object and `set_byte`, and the fixture says why: `__poke` compiles to nothing in
this build, so a byte the two threads can both see cannot come from it.

**The fixture shuts a gate, and that is what proves a second stack.** `examples/thread.krt` hands
the worker a `bytes` object and makes it spin on byte 0 until `main` writes a 1 there. `main` reads
byte 1 *before* opening the gate — it must be 0, because the worker cannot count through a shut
gate — then opens it, then calls `__th1(h)`, then prints the count, which is 50 because the join is
the barrier after the gate opened:

    th 0 0 0 50       ; handle not zero, wait answered 0, count before the gate, count after the join

A body called inline instead of on a second thread would spin on the closed gate for ever, so the
first 0 is not a timing accident a fast machine could turn into a 50: the order comes from the
gate. The gate 10 line is `th 0 0 0 50`, and those four numbers are the whole claim.

The first version of this fixture counted to 500 in one byte and printed 244. Eight bits hold 256
and `set_byte` truncates, so the counter wrapped — a byte, not a thread, and worth writing down
because "the thread stopped at 244" is exactly what a broken join would look like too.

`karat run` has no handle and no `CreateThread`, so it refuses by name rather than pretending, and
the message is `runtime: unknown function __th0`. The `c` backend refuses too, as it does for every
builtin it has no lowering for: `error[E-0001]: c backend: cannot infer the type of __th0()`. Both
the one-engine line `§ 8.8` asks for, and the reason is the one rung D's sockets had: the
interpreter is a Karat program that evaluates, and a thread is a second stack the evaluator does
not have.

Measured on this machine: stage 0 773,120 B (309 functions, 740,718 B of x86-64, 732 strings), the
fixpoint 993,280 B, the `c` route 792,967 B, the import table 140 B with six descriptors and 66
hint/name entries in slot order, and `thread.exe` 59,392 B.

What this is not yet: the arena still has one cursor, so a thread that allocates and a thread that
allocates at the same time can take the same block. `§ 8.78` puts a lock in front of it, which is
where that stops being a race; `par_run` and `gpu_run` stay serial loops in `karatn` until someone
measures more than one core, and the twelve-core row in `accel` will not say "parallel" before that
(rule 10).
### 8.78 A second thread that allocates: one word, and where it lives

`§ 8.77` ends with a thread that cannot allocate: the arena is one bump pointer in the first words
of `.rdata`, and two threads that read it, add their own size and store it back can take the same
block. The fix is a lock, and the part worth writing down is not the instruction — it is where the
word lives and why the first call cannot spin on garbage.

The header is three words — magic, bump, limit — plus a fourth the tail-word guard uses, and it sits
at the very front of `.rdata` because `FIX_ABS` can put that address into an instruction without
inventing a global (`§ 8.61`). Those words overlap the import directory, which is safe: the loader
has read every descriptor, ILT slot and terminator before `main` runs. So the lock takes the one
four-byte word of the table's own 20-byte terminator that nothing else touches:
`(NDLL + 1) * 20 - 16`, which is byte 124 of `.rdata` at six descriptors and is zero because the
buffer it is written into starts zeroed. A word that starts at zero is the whole reason the acquire
is safe on the first call:

    mov  eax, 1
    xchg eax, [rcx + 124]      ; atomic on x86 without a `lock` prefix
    test eax, eax
    jne  back                  ; somebody else holds it

and the release is one store, `mov dword [rcx + 124], 0`. The acquire is fifteen bytes including the
backward jump, the release ten.

Three places release. One is the bump path, before it returns the object. One is the path that
falls back to the kernel when the chunk is full. The third is the kernel path itself, and it is the
one worth naming: it is reached from *inside* the lock, and a thread that returned holding it would
stop every other thread's next allocation for the rest of the process — a deadlock that no fixture
of one thread would ever show.

A bare image keeps the old code. It imports nothing, so it has no terminator word to spare and, more
to the point, no `CreateThread` either: `--bare` cannot start a thread, and a word inside a string
object is not a lock. `S[S_BARE] == 0` guards the three fragments, and the bare image's bytes are
exactly what they were (`§ 8.70`).

**The measurement is a control, not a claim.** `examples/thread2.krt` gives each of two threads its
own `bytes` object, opens both gates at once, and has each thread allocate two hundred blocks of
512 bytes, write its own marker byte through every one of them and read them back. The last two
numbers in its line are each thread's verdict. With the lock: `th2 0 0 0 0 0` in eight runs out of
eight. With the acquire switched off by one `if` in the emitter — the compiler rebuilt, nothing else
touched — the same source printed the *other* thread's marker in **18 of 20 runs** (`th2 0 0 0 1 1`,
`th2 0 0 0 1 0`, and twice clean), every run exiting 0, because a wrong byte inside a block is not
a fault the tail-word guard can see. That is the difference between a fixture that can fail and one
that cannot: the numbers were expected before the run, and 18 of 20 is what "no lock" means here.

Measured: stage 0 775,168 B (309 functions, 742,615 B of x86-64, 732 strings), `thread.exe` 59,392 B,
`thread2.exe` 60,928 B; gate 10 **188/188**.

The lock makes two threads correct; it does not make them faster. That is `§ 8.79`, which is where
the `accel` row stopped being a measurement of one core, and where the arena's remaining defect —
it never returns a block and never divides one, so a thread that allocates without bound costs
address space until the process ends — is written down as the next thing rather than the last.
What a thread still does not have is named there too: a scheduler, a channel, and a way to hand a
value back.
### 8.79 The pieces on the core count: `par_run` starts threads

`§ 8.78` ends with a lock that makes two threads correct and with the word that correctness is not
speed. Every image `karatn` wrote until now ran `par_run` and `gpu_run` as the *same* serial loop,
so the `accel` crate's three columns — one core, every core, the device — printed one number
because two of the three were the same loop under a different name. This is the version where
`par_run` is the machine's, and where the "every core" column is a measurement.

The two names differ now by which engine runs the pieces, which is exactly what `§ 9` claims for
them and not a nickname. `gpu_run` keeps the serial loop, because an image has no OpenCL loader
and therefore no device to run anything on: a name that said "on a device" while running the
pieces on one core would contradict the `device none (karatn)` line the same crate prints two
lines above it. `par_run` has threads, so it uses them.

**A thread entry receives one pointer.** `CreateThread` passes its start routine exactly one
`lpParameter`, and Karat has no function values, so the *work function* cannot travel as an
argument of a thread. The runner is therefore emitted **once** for the whole image and is
work-agnostic: the call site loads `lo`, `hi` and `n` out of the three slots their expressions were
evaluated into, writes the work label into `r9` as an `imm64` — the same immediate `__caddr` writes,
`FIX_ABSL` (`§ 8.41`) — and calls it. The runner copies that address into every cell, which is the
only place a thread can read it from:

    PAR_WORK = 0     the work address, the one thing a thread cannot be told twice
    PAR_LO   = 8     the whole range, copied so the worker never reaches into the parent
    PAR_HI   = 16
    PAR_N    = 24
    PAR_I0   = 32    the pieces this thread owns: [i0, i1)
    PAR_I1   = 40
    PAR_SUM  = 48    its partial answer
    PAR_HDL  = 56    the handle the parent waits on
    PAR_CELL = 64    bytes per cell: one cache line, and the allocator's own rounding

One cell per thread, `T * PAR_CELL` bytes, taken from the same arena every other object in the
image comes from. That is why `§ 8.78` had to come first: this section's *own* first allocation
happens while the threads it is about to start will allocate from the same bump pointer, so the
one piece of shared state is written by the code that creates the sharing.

**The split is `chunk_bounds`'s split, run `T` at a time.** `T = min(cores(), n)` and never below
one; `n < 1` answers 0 without starting anything, which is what the serial loop answered for an
empty range. Thread `t` owns chunks `[t * n / T, (t + 1) * n / T)` and walks them with the same
arithmetic as before — `lo + span * i / n`, `imul` then `idiv` on a sign-extended pair, truncating
— so the pieces tile `[lo, hi)` with no gap and no overlap, and the sum is the serial sum for the
same reason a program's own decomposition always was.

**Two routines, and the discipline in each.** The runner keeps `lo`, `hi`, `n`, `work`, `T`, the
base, its cursor and the sum in its own frame and reloads them around every call, because
`CreateThread` and `WaitForSingleObject` own every scratch register — which is also why the cell
address is *rebuilt from the cursor* after the thread is created: a handle stored into the wrong
cell would be waited on twice and never joined. Each Windows call gets its 32 bytes of shadow
space zeroed first, and both routines open with `push rbp` / `and rsp, -16` so a thread's stack
arrives in the state a Karat function expects.

The worker is four locals and one loop: its `i` and `i1`, the span, the two bounds, the sum. It
calls `work` through `rax`, so piece boundaries cost two divides per piece and nothing per element,
and it leaves its partial sum in the cell at `PAR_SUM` before returning — returning from a thread
entry *is* how a thread ends.

**The join, and no atomics.** The parent waits on every handle in the order it started them, then
walks the cells once more and adds the partial sums into its own frame slot. There is no shared
accumulator and no lock on the answer: each thread owns its slice, so a wrong sum can only come
from the split or the join, and the gate compares the threaded answer against the serial one every
time it runs the crate.

**The measurement.** `examples/accel`, 64,000,000 elements of `mix` in 4096 chunks, timed by the
crate's own `now_ms()`:

    device   none (karatn)
    cores    12
    seq 750 ms · par 141 ms · gpu 750 ms

Three runs of the same image printed `719 / 140`, `750 / 156`, `766 / 156` — the pair is
`seq / par` — and every run printed the same 18-digit sum from all three engines. On this box
(6 cores / 12 threads) a body of three dependent 64-bit multiplies reaches **5.3×** on twelve
threads: six physical cores cannot be hyper-threaded into twelve of one, and `§ 9` measures the
same shape at 5.0× through the library runtime, which is where the agreement between the two
paths comes from.

Gate 10 asserts both halves of that sentence and not only the flattering one:

    ok   par_run on the core count: one answer (68719476283181056) and 141 ms against 750 ms
         on one core (5.3x, v1.00)

The sum is compared against `seq` and against `gpu`, the one-core line is required to be at least
twice the threaded line, and the ratio is *printed* — a number a future version moves rather than
a claim this version repeats.

**What the name promises now, and what it still does not.** `work` may allocate, because the arena
is locked (`§ 8.78`); it may not read or write anything another piece also touches; and `par_run`
cannot hand it state, because the fourth argument is still a path and the language still has no
closures. A `--bare` image has no import table and no arena, so there is no `CreateThread` to start
and no cell to give a worker: `par_run` is refused by name with check 101, the same shape of
refusal every other name a bare image cannot honour already has (`§ 8.71`).

Measured: stage 0 796,672 B (324 functions, 764,136 B of x86-64, 732 strings), the fixpoint
1,024,512 B, `thread.exe` 60,416 B, `thread2.exe` 61,952 B, `net.exe` 60,416 B — an image that
never calls `par_run` grew by exactly the two routines (1,024 B). Gate 10 **189/189**.

Still missing: `gpu_run` in an image is the serial loop and stays one until an image can load
`OpenCL.dll` (the runner above is the shape a device path would replace), the arena still never
returns a block, and `par_run` was still the only thread a program could start — since v1.05 a program
holds a thread of its own as a handle and joins it for its answer (`§ 8.83`), and there is still no
scheduler, no channel and no lock the language exposes (`docs/09`).
### 8.80 One connection, four requests: a request ends past its headers

`§ 8.75`'s server was one request per connection, framed at the blank line. Both halves of that
are the same defect: a request's length is its headers plus the body those headers declare, and
a connection's length is until one side says `close`. `keep-srv.krt` is the same socket with
both fixed, and `keep-cli.krt` is the client that measures it.

Framing is a cursor, not a buffer. `serve(c, buf, idx)` keeps `pos` (the first byte of the
request being parsed) and `n` (the buffer's end) as locals, and every read lands at `buf + n` —
nothing is ever moved, so a second request that arrived in the same read is already waiting at
`pos`. The three questions the loop asks are each a function:

- `header_end_at(buf, start, n)` — the first `\r\n\r\n` at or after `start`, -1 when the buffer
  does not hold it yet. The cursor turns `§ 8.75`'s `header_end(buf, n)`, which began at 0, into
  a question about a range, and that is the whole difference between one request and many.
- `clen_at(buf, start, he)` — the `Content-Length` that begins a line inside the headers, 0 when
  there is none. A header that does not begin a line is not a header, which is the check that
  keeps a path containing that word from being read as a length.
- `has_close(buf, start, he)` — the five bytes `close` anywhere in the headers. A token test,
  not a header parse, and the fixture is its only caller; `Connection: keep-alive` does not
  contain those bytes.

A request is answered only once `n >= he + clen`, so the body is read — possibly over several
`recv` calls — *before* the next request is looked at, and `pos = he + clen` is what makes the
next request start where the body ended. Two flags replace the `break` the language does not
have: `stop` for "the peer went away or the buffer is full" and `full` for "the body is in hand".
A connection ends when `has_close` answered true, and `main` prints `end <idx> <k>` so the
connection's length is the server's own count and not the loop's.

One 4096-byte buffer, two accepts, and every number below was read off the wire:

```
serve 0 0 0
req 0 1 200 3 0 91 37
req 0 2 200 6 532 94 97
req 0 3 200 3 0 91 128
req 0 4 404 10 0 101 182
end 0 4 0
req 1 1 200 3 0 86 56
end 1 1 0
done 0
```

`req <conn> <k> <status> <body length> <body byte sum> <send> <cursor>`. Four requests on one
accept. The GET is 37 bytes and its answer 91 — 17 of status line, 26 of `Content-Type`, 19 of
`Content-Length: 3`, 24 of `Connection: keep-alive`, 2 of blank line and 3 bytes of `ok\n`. The
POST is 60 bytes and its body sums to **532**, the five bytes of `hello` added up by the server,
so that number can only be printed by a server that read them; its answer is `len=5\n`, six
bytes. The third and fourth requests arrived in **one** 85-byte write and the cursor proves the
framing: `128` is `97 + 31` (the third request) and `182` is `128 + 54` (the fourth), so no byte
was read twice and none was skipped. The fourth asked for `close`, so its answer carries
`Connection: close` and its 101 is the arithmetic of a longer status line and a longer body — 24
bytes of `HTTP/1.1 404 Not Found`, 26 of `Content-Type`, 20 of `Content-Length: 10`, 19 of
`Connection: close`, 2 of blank line and 10 bytes of `not found\n` — where the 200 above was 91.
The second accept starts at its own cursor — `req 1 1 … 56` — so `n` and `pos` are per
connection and not per process.

The client frames answers by the same rule and prints what it read:

```
resp 0 1 200 3 91
resp 0 2 200 6 94
resp 0 3 200 3 91
resp 0 4 404 10 101
conn 0 4 37 60 85 182
resp 1 1 200 3 86
conn 1 1 56 0 0 56
done 0 0 0
```

`resp <conn> <k> <status> <Content-Length> <bytes read>`, and `conn <idx> <k> <write 1> <write 2>
<write 3> <bytes written>`: 37 and 60 for the first two requests, 85 for the pipelined pair in
one `send`, 56 on the fresh socket. `ensure_hdr` and `ensure_body` answer the buffer's end rather
than the cursor, the same split the server makes: one value says how much is in hand, the other
says where the next frame starts. A response that never arrived is counted and printed as
`conn <idx> -1 …` rather than silently framing at a stale cursor.

Two things this deliberately does not claim. A request split across two `recv` calls is the
sender's stack's decision, not the fixture's, so nothing counts reads; what is asserted is the
consequence — the echo's sum, and the following request's framing. And `Content-Length` is the
only body rule implemented: chunked framing, trailers, and a body whose length is "until close"
are not here.

Still missing on rung D: `vendor/net`'s `Conn` bodies. The four builtins such a library needs —
`tcp_listen`, `tcp_accept`, `tcp_read`, `tcp_write` — have to exist in the interpreter **and** the
C backend before `vendor/net` is a library rather than a declaration (`docs/09 § 10`); the
compiled engine reached the capability by the other door, ten import slots and `__ws`.

Measured: `keep-srv.exe` 73,728 B, `keep-cli.exe` 70,144 B, and the import table is unchanged —
66 slots, 140 B of descriptors — because every socket call these fixtures use was already in
the table. Gate 10 **190/190**.
### 8.81 A socket is a number: eight builtins, and one program holding both ends

`§ 8.73` put ten Win32 socket calls in the import table of images this repository builds, and
everything measured about networking since — `§ 8.74`'s two families, `§ 8.75`'s accept loop,
`§ 8.80`'s four requests on one connection — has been measured through them, in fixtures written
in the subset that lives under `bootstrap/karatn/examples/`. The gap that left was the *language*:
a program written in `examples/` or in `vendor/` could not open a socket at all, because `__ws`
is a call to an import slot and the direct-call surface of both reference engines is the builtin
table. This section closes it, with eight names that mean the same thing in `karat run` and in
`karat build`:

| builtin | answers |
|---|---|
| `tcp_listen(port)` | a handle for `127.0.0.1:port`, or `0` |
| `tcp_listen6(port)` | a handle for `[::1]:port`, or `0` |
| `tcp_connect(port)` | a handle for a `127.0.0.1:port` connection, or `0` |
| `tcp_connect6(port)` | the same for `[::1]:port` |
| `tcp_accept(listener)` | a handle for the next connection, or `0` |
| `tcp_read(conn, buf, n)` | the count one read returned, `0` when the peer closed, `-1` on error |
| `tcp_write(conn, s)` | every byte of `s` sent, and how many went out, or `-1` |
| `tcp_close(h)` | `0` when the handle was one, `-1` when it was not |

Three decisions are the whole design:

1. **A handle is an `i64` in a table, and the table is what makes the number unforgeable.** Both
   runtimes hand out `1, 2, 3 …` and never reuse a number, so a closed handle is a *named* runtime
   error rather than a read of whatever took its place: `error: runtime: `99` is not a listening
   socket`, measured byte-identical from both engines, exit 1. The interpreter's table is a
   `HashMap`; the C runtime's is a `uint64_t*` that doubles, because a count of open sockets is
   not a number this product gets to decide (`AGENTS.md` rule 10).
2. **`tcp_read` is one read, not one message.** It answers what one `recv` returned, never more
   than `n` and never more than `len(buf)`. A program that treats a read as a message is the bug
   `§ 8.80` was written about, and the fixture below demonstrates a short read *on purpose*.
3. **Loopback only, and no family argument.** `127.0.0.1` and `::1` are the two addresses a test
   can use twice, in any order, on a machine with no network. A routable address, a timeout, a
   non-blocking socket and UDP are not here, and the reason they are not is that they are
   `__ws`'s half — ten slots that already exist and already parse addresses (`§ 8.76`).

**The C route** is six functions in the runtime, one `#include` pair, and one library:

- `winsock2.h` and `ws2tcpip.h` are included **before** `windows.h`, in the same `#if defined(_WIN32)`
  block that already brings in `fcntl.h`. `windows.h` pulls in the old `winsock.h` unless this
  header's guard is set first, and then `WSAStartup` is an undeclared identifier — the one ordering
  rule this section has, and it is a rule because the failure is not a warning.
- the handle table, `WSAStartup` once, and `SO_REUSEADDR` on every listener: a gate that runs the
  same fixture twice must not fail because the last run's connection is in `TIME_WAIT`.
- `cc` gets `-lws2_32` **unconditionally** on Windows (not "when this crate uses sockets"), for the
  same reason the runtime is emitted with every crate: a test that decided whether to name the
  library would be a second opinion about what the emitted C contains. A hand build needs the same
  flag, and `tests/proofs.ps1` — which rebuilds each crate's C with `-ftrapv` and an independent
  opinion — now names it too, because the first version of this change linked without it and the
  audit said `cc -ftrapv failed to build the emitted C`, which is the gate doing its job.

**The measurement**: `examples/net-talk` is one program that is both ends of one conversation —
it listens, connects to itself, accepts, writes, reads, replies, reads the reply, and closes.
The kernel completes the handshake into the listener's backlog, so `tcp_connect` returns before
the `accept` that collects it and nothing here waits on anything but its own peer. Nine lines,
from `karat run` and from the binary, byte for byte:

```
handles 1 2 3
sent 7 got 7 sum 465          KARAT-1, added up one byte at a time: 75+65+82+65+84+45+49
back 3 got 3 sum 228          ok\n, the same question the other way
tail 3 got 3                  ten bytes asked for, three sent: a short read is a short read
close 0 0 0
handles6 4 5 6
sent6 3 got 3 sum 205         v6!
```

The handles are `1 2 3` in *both* runtimes because a handle is handed out in the order a socket
is made; the sums are computed on the program's side from the bytes that arrived, so a line that
prints `465` is a line that proves the payload crossed. The client closes first on purpose: the
side that sends the first `FIN` is the side the kernel parks in `TIME_WAIT`, and if that side held
the listening port the second run of the fixture would be refused the port it had just released
— the one failure mode a socket test has that has nothing to do with the code under test.

**What is still not true.** `vendor/net`'s `Conn` now calls `tcp_read`/`tcp_write` instead of
answering `Ok(buf.len())`, and `is_open` is `self.id != 0` rather than `true` (`docs/09 § 10`),
but the crate is still `karat check` only: its `read` takes `&mut [u8]` and the slice forms
(`[..n]`, `b"…"`, `?`) are the specification's dialect, not the evaluated subset. And its
`respond` writes a constant head — deciding a status from the path needs a `&[u8]` → `str` step
the dialect does not have, which is why the compiled engine does that comparison in bytes
(`§ 8.75`). Neither of these is a socket claim; both are named where they stand.

The gates that now measure this: `bootstrap/subset.ps1` has a row for `net-talk` in the table of
crates `karat build` accepts and `karatc` refuses — `karat build net-talk` must print what
`karat run` prints, line for line — and a row in the refused table, where `karatc` says
`cannot type this `let``; `tests/proofs.ps1` rebuilds the same C with `-ftrapv` and compares it
against the interpreter; `tests/agree.ps1` sees `net-talk` refused by both builds of `karatc`
(they are one compiler, so they refuse as one); and `karat native examples/net-talk` answers
with the row above, exit 3.

### 8.82 The serving half: a router over bytes, off a real socket

`§ 8.81` gave the language eight socket builtins; this section is the first program that uses
them for what they are for. `examples/http-serve` listens, accepts, reads a request line and
headers off the handle, routes it, and writes the answer back — four requests over `127.0.0.1`
and the same four over `::1`, with the client being the same program, which is how a socket
test avoids needing an order.

**Why it is a second crate and not `http-demo`.** `examples/http-demo` is the protocol half —
parse, route, serialise, checked against a corpus that includes the malformed requests a real
client sends — and it is a crate `karatc` and `karatn` both compile, which is a claim worth
keeping: the trailing `\r\n\r\n` scan, the header count, the `Content-Length` decision and the
status router are exercised by three engines instead of two. A `tcp_listen` call anywhere in
that file would make both of those front ends refuse the whole crate, and the check would turn
into a refusal. So the wire moved into its own crate, and `http-demo`'s header says where the
served version lives instead of implying a socket it does not have.

**The parse is over bytes, because a return value from `tcp_read` is bytes.** There is no
`&[u8]` → `str` step in the evaluated subset (`docs/09 § 10`), so the router compares where the
bytes sit: `find(b, from, n, ch)` is a scan for one byte with `n` from the read, `eq_at(b, from,
pat)` compares a field against a literal length the caller checked, and the path is decided by
`plen == 1 && eq_at(b, sp + 1, "/")`, `plen == 7 && eq_at(b, sp + 1, "/health")` and so on —
the same ordering `http-demo` argues for, one level down. A request shorter than a request line
is 400 before a path is looked at, and `POST /echo` answers 201 without reading a body: there is
no `Content-Length`-driven body read here, and the crate's header says so.

**The answer is a `str`, and it is written with `tcp_write`.** `render(status, keep)` builds the
status line, `Content-Type`, `Content-Length` and the body with `+` on strings and
`len(body).to_string()`, which is the same three lines `http-demo` prints as "the bytes a write
would send"; here they go out on a handle and come back on another one. What the program prints
is off the wire — the request bytes `tcp_write` answered, the request bytes `tcp_read` answered,
the response bytes written, the response bytes read, and a byte sum over what arrived — so a
wrong route shows up as a different status and a different length in the same line.

**Measured, byte for byte, both engines.** `karat run examples/http-serve` and the binary
`karat build` writes print the same 18 lines: `GET / 200 31 94 94 7502`, `GET /health 200 37 94
94 7502`, `POST /echo 201 60 100 100 8172`, `GET /missing 404 38 122 122 9743`, handles `1 2 3`,
`close 0 0 0`, then `4 5 6` and the same four rows over `::1`, then `answered 2xx: 6 of 8` — six
because 200, 200 and 201 are three 2xx per family and `404` and the deliberate `405` are not.
The binary is 269 KB and the crate proves 5 arithmetic operations in range with 17 checks kept.
The counters that matter here are not arithmetic: `bootstrap/subset.ps1` now has a second row
in the table of crates `karat build` accepts and `karatc` refuses, and `karat build http-serve`
has to print what `karat run` prints, line for line — which is what makes the serving half a
measurement instead of a demo.

**What this is not.** One connection at a time, because `http-serve` does not start a thread —
v1.05's `thread_start` is what a second connection would need (`§ 8.83`); no timeouts; one
`tcp_read` per request, which is exactly the assumption
`§ 8.80` says a protocol must not make — the version that frames requests *and* bodies is
`keep-srv.krt`, written in the subset so that the engines with no C front end measure it too. A
routable address, a non-blocking socket and UDP are still `__ws`'s (`§ 8.76`).
### 8.83 A thread is a number the program holds

`§ 8.79` gave `par_run` a split: chunks in, one sum out. That is the library's parallelism and the
program cannot see any of it — no state handed in, no per-piece answer back, nothing kept. The
language had no thread a *program* could hold. Two builtins add that, and they take the shape
`par_run`'s fourth argument already had, a path and one number, because the language still has no
closures and a thread that carried a captured environment would be a scheduler inside the language.

| call | meaning |
|---|---|
| `thread_start(work, arg) -> i64` | starts `work(arg)` on a second stack; answers a handle, `>= 1` |
| `thread_join(h) -> i64` | waits for that thread; answers what `work(arg)` returned |

`work` must take exactly one `i64` and return `i64` — one number in, one number out, which is the
whole state a thread can carry here. A path that is not such a function is refused at the call site,
in both engines.

**The handle is an index that is never reused.** `krt_thr_tab` is a table of slots and
`krt_thr_grow` doubles it from 64 — rule 10: a capacity is something that can be exceeded, never a
limit written into a program (a caller that starts a thousand threads gets a thousand slots, and the
growth is invisible). The number a `thread_start` answers is a slot index; slots are appended and
never recycled, so `h` keeps meaning the thread started at `h` for the rest of the process. That is
what makes a second `thread_join(h)` print the first answer instead of a diagnostic: the slot is
`Done(v)` after the first join, and joining a finished slot is a read.

**Two stacks, two platforms, one degradation.** `krt_thread_start` takes a slot, records the
function and the argument, and calls `CreateThread` (Windows) or `pthread_create` (everywhere else)
with a trampoline that calls `fn(arg)` and stores the answer. **The OS can refuse a thread** — stack
space, a `ulimit`, a hardening layer — and a program whose answer does not depend on *when* `work`
ran must not fail because the machine said no: when the create call fails, the runtime calls
`work(arg)` on the caller's own stack and marks the slot finished, so a refused thread is the
sequential execution of the same call. `krt_thread_join` is `WaitForSingleObject` + `CloseHandle` or
`pthread_join`, then the slot's value.

**Failure semantics, and the one difference this version records.** A failed `req`/`ens` or a trap
(`E-0700` off the end of an array) inside a thread ends the *process* in the `c` engine: `krt_fatal`
is the same routine on every stack, and its sentence and status 1 are what a failing program prints.
In the evaluator the worker's `Result` is carried back and `thread_join` reports `error: runtime: …`
instead. Same obligation, same program, two places for the same sentence — recorded rather than
smoothed over, because the alternatives are a trap a `join` could swallow in C, or an error channel
in an engine with no stack of its own.

**One layer of nesting, both engines.** A thread a program started may itself call `par_run` and see
every core — the evaluator clears `IN_WORKER` for it, and C's `krt_in_worker` is per-thread, so a
fresh thread's copy is already 0 — while a `par_run` worker may not start more threads: a nested
`par_run` reached inside a chunk runs its chunks **in place**, on the thread that is already there.
`krt_par_body` saves that flag, sets it for the length of its loop and restores it, so a chunk that
calls back into a run does not unmark the thread on the way out. One layer is the rule: a pool that
spawns pools multiplies threads by threads, and the number a program asks for must not become a
number a scheduler decided. `__thread` where the compiler has it, `__declspec(thread)` only for
MSVC — mingw's gcc ignores the latter with a warning of its own.

**The evaluator.** `Interp` holds `threads: Vec<ThreadSlot>`, each `Running(handle)` or `Done(i64)`.
`thread_start` moves a fresh `Interp` over the crate's `Arc<Program>` — the worker shape `§ 9`
describes — onto a `std::thread`; `thread_join` blocks on the handle and answers the value. A
`thread_start` reached inside a `par_run` chunk runs `work` in place, for the nesting rule above.

**Measured, both engines, byte for byte.** `examples/threads` starts four handles of
`work(100000 * (k + 1))` — `sum of i % 5 over [0, a)` — joins them in **reverse** order (the handles
are independent, so a join order that differs from the start order is the cheapest proof of that),
and then computes the same four numbers on its own thread:

```
  karat threads · 4 handles, joined in reverse, one number each (`12 § 8.83`)
  handles 1 2 3 4
  joined 4 3 2 1
  sums 200000 400000 600000 800000
  seq 2000000
  agree true
  again 200000 200000
```

`seq` is the four calls on the calling thread and `again` is a second join of the handle joined last
— the slot's stored value, not a second run. `karat run examples/threads` and the binary `karat
build` writes (261 KB, 68,539 B of C) print the same 197 bytes; a program that answered in the wrong
order, or recycled a handle, would differ in one of those lines. `karat check` counts 6 goals and no
warnings.

**Measured: a nested run costs no threads.** `%TEMP%\kt-layer`, a probe outside the tree, wraps the
pool one layer deeper: `mid` asks for `par_run(0, 20000000, 12, tick)` and `main` asks for
`par_run(0, 100, 24, mid)`, so 24 chunks each reach `par_run` once more — 288 chunks at the inner
level. The binary prints `sum 1439999928` in **182 ms**, against **616 ms** for a serial twin
(`%TEMP%\kt-serial`) that reaches the same sum on one thread, and `Get-Process` samples **19 threads**
where the serial twin already shows 7: 7 + the outer layer's 12, and none of the inner 144 a pool
that spawned pools would have asked for. A second probe, `%TEMP%\kt-nest`, has two program threads
each call `par_run` inside `work` and prints `nested 99999 199999` / `flat 99999 199999` in both
engines — the layer above the pool belongs to the program, the layer below to the pool, and only the
one above can add threads. The runtime those binaries link against is `bootstrap/karatc/krt_runtime.h`,
regenerated to **75,431 B** when the flag landed — the size section 1 of `bootstrap/selfhost.ps1`
compares on every run.

**What the compiled compilers do with it.** `bootstrap/subset.ps1` gains two rows: `threads` in the
table of crates the `c` backend builds and `karatc` refuses (that table is `3/3` now), and `threads`
in the table of refusals, where the gate prints the tool's own sentence:

    karatc: examples/threads/src/main.krt: line 80: cannot type this `let` (at `;`)

line 80 with `karatc`'s zero-based count is line 81 of the file, the `let again = thread_join(hs[0])`
— the second join. The image compiler does not reach the parser: `karatn: cannot parse near byte
24040 (check 21)` at the first `thread_start`, because a path as a call argument is a form its parser
does not have — a different gap from `par_run`, which the mirror does lower (`§ 8.79`). So the two
compiled compilers decline the pair by name, the evaluator and the `c` backend lower it, and the gate
records which is which rather than claiming four engines.

**What is not claimed.** No channel, no mutex, no thread-local storage, no scheduler: a handle is a
number and a join is one blocking read. `thread_start` cannot hand a thread anything but one `i64`,
which is the price of having no closures, and it cannot get anything back but that thread's return
code. A program that needs two numbers will reach for a global — and in the evaluator a global is
per-thread (`§ 9`), so that idiom is a trap there and works in C; the honest answer is that a
thread's communication is its return value until the language has a heap two threads can name.
### 8.84 A channel: a queue one thread fills and another drains

`§ 8.83` gave a thread one way to answer: its return value, read by a join. That is enough to hand
one number *out*, and not enough for a program that has to hand work *in* while it is running —
the shape a worker pool, a pipeline, or a producer and a consumer all have. The missing piece is a
place both stacks can name, and the smallest such place is a queue with a lock on it: three
builtins, no fourth.

| call | meaning |
|---|---|
| `chan_new() -> i64` | opens a queue; answers a handle, `>= 1` |
| `chan_send(h, v) -> i64` | appends one `i64` to the queue `h` names; answers `0` |
| `chan_recv(h) -> i64` | waits for one number, answers it, blocks while the queue is empty |

**Why there is no fourth.** No `chan_close`: a program that stops reading leaves its queue to the
process, which is what a thread's own stack already does when it ends — and a close would have to
answer what happens to a `recv` that is already waiting, which is a policy this language has not
chosen. No bound: a bound is a capacity a program cannot exceed (rule 10), so the queue grows — a
ring that doubles from 64 numbers — and the table of channels doubles the same way, so a program
that opens a thousand channels gets a thousand slots and never meets a limit. No message type: the
payload is one `i64`, the same number `thread_start` carries in and `thread_join` carries out,
because the language still has no closures, and a channel carrying a structure would be a
serialiser before it was a channel.

**The handle is a slot index that is never reused**, exactly like `§ 8.83`'s thread handle: `h`
means the channel opened at `h` for the rest of the process. The two tables are separate, so
channel `1` and thread `1` are different things and neither engine can confuse them — the demo
prints `handles chan 1 thread 1 2` to say so.

**C: one lock, one condition variable, one ring.** `krt_chan` is a `krt_lock`, a `krt_cv`, a ring
of `cap` numbers with `head` and `count`, and no queue library. `krt_lock` is `CRITICAL_SECTION`
and `krt_cv` is `CONDITION_VARIABLE` (`SleepConditionVariableCS`, `WakeConditionVariable`) on
Windows, `pthread_mutex_t` and `pthread_cond_t` (`pthread_cond_wait`, `pthread_cond_signal`)
everywhere else; six one-line wrappers, so everything below them is one program on two platforms.
`krt_chan_send` takes the lock, grows if full, writes, releases, and wakes one waiter **after** the
release. `krt_chan_recv` takes the lock and waits in a `while` until `count` is non-zero — the loop
a condition variable requires, because a single `if` is the lost-wakeup bug.

**The evaluator: a `VecDeque`, a `Mutex`, a `Condvar`, and one `Arc`.** `Chan` is
`q: Mutex<VecDeque<i64>>` and `cv: Condvar`; `Interp` is `chans: Arc<Mutex<Vec<Arc<Chan>>>>`. The
`Arc` is not decoration: `thread_start` and `par_run` both spawn a *fresh* `Interp` over the
crate's `Arc<Program>`, because a tree-walking evaluator is `Rc`/`RefCell` and cannot cross a
thread. Each spawn clones the channel table and hands it to the worker before the prelude runs, so
a channel is the one object in the evaluator that is shared by construction rather than copied —
and a handle taken before the thread started still names the same queue inside it.

**Failure, and the one price.** A trap or a failed `req`/`ens` inside a thread ends the process in
the `c` engine (`krt_fatal`) and is reported by `thread_join` in the evaluator — the difference
`§ 8.83` already records, unchanged by a channel. A `recv` on a queue nobody will ever fill blocks
forever in both engines, and that is the same answer twice: neither engine invents a timeout, and a
program that wants one writes it with two channels.

**Measured, both engines, byte for byte.** `examples/channels` moves 1,000 numbers in both
directions:

```
  karat channels · 1000 values, two directions, one sum (`12 § 8.84`)
  handles chan 1 thread 1 2
  fed 1000 got 2000 want 2000
  agree true
  back 2000 want 2000 agree true
  sent 0 seen -1 agree true
```

`feed` fills `h1` and `sink` drains it, on two threads the program started; then the main thread
fills `h2` itself and a third `sink` drains it. `want` is the same sum computed on one thread, so
`got` and `back` are the queue's own arithmetic; the last line proves a value crosses unchanged
and a send answers `0`. `karat run examples/channels` and the binary `karat build` writes
(270,746 B, 62,628 B of C) print the same **212 bytes** — a channel that dropped, duplicated or
reordered one number would differ in one of those lines. `karat check` counts 10 goals and no
warnings.

**The runtime grew, and the header is regenerated.** The block above is C text in `cgen.rs`
(`krt_lock` through `krt_chan_recv`), so `bootstrap/karatc/krt_runtime.h` moved to **78,978 B** and
2,066 lines — the size section 1 of `bootstrap/selfhost.ps1` compares on every run, and the
fixpoint did not move (158,912 B, `1DC04031E6BEE7B9`), because the header is not part of the image.

**What the compiled compilers do with it.** `bootstrap/subset.ps1` gains a row in the table of
crates the `c` backend builds and `karatc` refuses (that table is `4/4` now) and a row in the table
of refusals, where the gate prints the tool's own sentence:

```
karatc: examples/channels/src/main.krt: line 91: cannot type this `let` (at `;`)
karatn: cannot parse near byte 24141 (check 21)
```

line 91 with `karatc`'s zero-based count is the `let h1 = chan_new()` — its type table has no
`chan_new`, so the `let` has no type. `karatn` stops in the parser, because its front end resolves
a call name against a closed table and a name outside it is not a parse: `let c = nosuchbuiltin(1,
2);` fails the same way, and so does `thread_start` (`§ 8.83`), while `par_run` is a name it does
have. So the two compiled compilers decline the three builtins by name, the evaluator and the `c`
backend lower them, and the gate records which is which.

**What is not claimed.** No mutex, no thread-local storage, no scheduler: a channel is a queue and
blocking is the OS's. No `select` or wait-on-many, no capacity, no close, no timeout, no message
larger than one `i64`, and nothing across processes — a handle is a slot in this process's table.
A program that needs a number to be *in two places at once*, a heap both threads can name, still
does not have one; that rung and the scheduler are the next two.
### 8.85 Thread-local storage: a shared name, a private value

`§ 8.84` moved a number *between* two threads and `§ 8.83` moved one *out* of a thread when it
ended. The third shape a runtime has is a name every thread can use and a value only one of them
owns: `tls_new()`, `tls_set(h, v)`, `tls_get(h)`.

| call | meaning |
|---|---|
| `tls_new() -> i64` | allocates a slot; answers a handle, `>= 1` |
| `tls_set(h, v) -> i64` | writes **this** thread's copy; answers `0` |
| `tls_get(h) -> i64` | answers **this** thread's copy, `0` if this thread never wrote it |

**The slot number is shared and the value is not.** A handle from `tls_new` is process-wide and
never reused — the discipline `§ 8.83` gave a thread handle and `§ 8.84` a channel — but there is
no value *at* the slot: there is one value per thread, and `tls_get` answers the calling thread's.
That is the whole difference from a `global`, and it is a difference a program cannot fake: two
threads writing one slot do not see each other's work.

**Why three and no fourth.** No `tls_delete`: a slot number is never reused, so deleting it would
either recycle the number — the one thing this runtime promises not to do — or leak the handle. No
initial value: the first read is `0`, and a program that needs "unset" to differ writes a sentinel.
No per-slot type: a slot holds one `i64`, like a channel. `tls_new` is the one call here that is
safe from any thread — an interlocked increment (`InterlockedIncrement64` on Windows,
`__atomic_add_fetch` elsewhere) — because there is no lock to take and no reason a slot should need
one.

**C: one macro, one pointer per thread, doubling storage.** The class is `KRT_THREAD_LOCAL`,
defined once: `__thread` where the compiler has it, `__declspec(thread)` only for MSVC — the same
decision `§ 8.83` made for `krt_in_worker`, now written as a macro both uses. Two thread-local
variables (`krt_tls_vals`, `krt_tls_cap`) and one ordinary one (`krt_tls_slots`). A thread's
storage is `krt_alloc`'d on its first write, zero-filled, doubled from 16 and copied forward on
growth, so a program that takes a thousand slots gets them and the growth happens inside the thread
that needed it — no lock at all after the first write.

**The evaluator: `thread_local!` and one `Arc<AtomicUsize>`.** `TLS_VALS` is a `thread_local!`
`RefCell<Vec<i64>>` — the same shape as the C side: one vector per OS thread, resized on write,
`unwrap_or(0)` on read. The slot count is `tls_slots: Arc<AtomicUsize>`, cloned into every worker
`thread_start` and `par_run` spawn beside the channel table, because a worker is a fresh `Interp`
and the count is the one part of this feature that is genuinely shared.

**Failure.** An unknown handle is a diagnostic in both engines — `unknown thread-local slot` in
`krt_fatal`'s voice, `error: runtime: …` in the evaluator's — and a write past the count is refused
rather than grown silently, which is the check a channel handle gets too.

**Measured, both engines, byte for byte.** `examples/tls`:

```
  karat thread-locals · one slot, one copy per thread (`12 § 8.85`)
  slot 1 threads 200 300 main 100
  agree true
  unset 0 then 7 agree true
```

`main` writes 100 into the slot `tls_new()` answered, two threads the program started write 200 and
300 into the *same* slot, and after both joins `main` still reads 100 — a shared variable would
print 300. The last line is the other half: a slot nobody wrote answers 0 on this thread and 7 once
this thread writes it. `karat run examples/tls` and the binary `karat build` writes print the same
bytes, and `karat check` counts 2 goals and no warnings.

**What it is not.** No destructor, no per-slot type, no borrowing across threads, and no "the next
thread starts from my value": a slot is a number plus a per-thread cell, and a program that wants a
copy handed to a new thread uses a channel (`§ 8.84`) at the point it starts that thread.
### 8.86 A heap two threads can name: one block, one lock, one length

`§ 8.84` shares a queue and `§ 8.85` shares a name whose values are private. The third thing two
threads need is a block they both *own*: a growable array that the thread which made it and the
threads it starts all name by the same number, and where what one thread appended is what the other
reads.

| call | meaning |
|---|---|
| `heap_new() -> i64` | names a block; answers a handle, `>= 1` |
| `heap_push(h, v) -> i64` | appends `v`; answers the block's new length |
| `heap_len(h) -> i64` | answers the block's length |
| `heap_at(h, i) -> i64` | answers element `i`, `0 <= i < len` |

**Why a handle rather than an array.** A `[i64]` in this language belongs to the frame that made
it: two threads cannot hold the same one, because the second thread's copy is a different array.
A heap handle is a number — it survives the thread that took it, it can be handed to
`thread_start` (which carries one `i64`), and every thread that resolves it reaches the same block.
That is what "a heap two threads can name" means, and it is measurable rather than structural: the
demo's sum is the sum of both threads' pushes, which no pair of per-thread arrays can produce.

**One lock per block, not one lock per program.** A single global heap lock would make every push
anywhere in the program wait for every other push — a lock that serialises threads is a lock that
turns a parallel program into a serial one with a bigger stack. Each block carries its own
`krt_lock` (`§ 8.84`'s typedefs: `CRITICAL_SECTION` on Windows, `pthread_mutex_t` elsewhere), taken
only for the length check, the append and the growth decision. The *handle table* is different: it
is touched only while a block is being created, so it is guarded by a one-word spin
(`InterlockedCompareExchange64` / `__sync_lock_test_and_set`) rather than by a lock, and a program
that never creates a second block never touches it again.

**The block doubles from 8 under its lock.** Growth is `krt_alloc`, copy, `free` of the old buffer —
inside the lock, so two threads that both decide to grow cannot both win. A capacity a program
cannot exceed is what rule 10 forbids, so the block has no ceiling; the demo writes 1,000 elements
through 7 growth steps (8 → 1024) from two threads at once and every element survives, which is the
measurement the copy loop exists for.

**There is no `heap_free`.** The answer `§ 8.84` gave a channel, and for the same reason: a handle
is never reused, so a free would either recycle a number — the one thing this runtime promises not
to do — or leave a handle that names a block which no longer exists. A block no program can see is
a block the process reclaims when it ends.

**The evaluator: one `Arc<Mutex<Vec<i64>>>` per handle.** `heaps: Arc<Mutex<Vec<HeapRef>>>` with
`HeapRef = Arc<Mutex<Vec<i64>>>`, cloned into both worker shapes (`thread_start` and `par_run`)
beside the channel table, because a worker is a fresh `Interp`. The block is genuinely shared in the
evaluator too — `heap_push` from a program thread really does append to the same `Vec` `main` reads,
which is why the evaluator's sum is the same 749500 the compiled binary prints.

**Failure.** An unknown handle and an index outside the block are diagnostics in both engines —
`unknown heap handle` / `unknown heap handle {h}`, and `heap index out of range` / `heap index {i}
is outside a block of {n}` — so a bad index stops the program rather than answering a `0` that a
later sum would hide. Both engines say "no" and neither says "zero".

**Measured, both engines, byte for byte.** `examples/shared-heap`:

```
  karat shared heap · one block, two threads, one length (`12 § 8.86`)
  handle 1 len 1000 both pushes landed true
  sum 749500 want 749500 agree true
  first is one of 0 and 1000 agree true
  second handle 2 len 2 first len 1000 1000 agree true
```

Two threads push 500 numbers each into handle 1; the length is 1000, the sum read back through
`heap_at` is 749500 (the 0..499 and 1000..1499 sums), and the first element is one of the two bases
— which one is not the program's to promise, so the line checks the set rather than the value. The
last line is the other half of "one block": a second handle is a second block, and pushing into it
leaves the first block's length alone. Both engines print these five lines; `karat check` counts 3
functions, 6 goals, no warnings.

**What it is not.** No pop, no insert, no free, no element type but `i64`, and no iteration callback
— a program walks `heap_at` under its own loop and its own measures. A block is a length, a buffer
and a lock; anything a container library would add on top is a library's job, not the runtime's.

### 8.87 A scheduler: jobs a program hands to threads it did not start

`§ 8.84`–`§ 8.86` give two threads a queue, a private name and a shared block — but every one of
those requires the program to *start* the thread and to *join* it, which is one thread per
handshake and a join the program has to keep around. The last piece of rung E is the other shape:
workers started once, a queue of work a program appends to, and one call that says "everything I
handed you has run".

| call | meaning |
|---|---|
| `sched_new(n) -> i64` | starts `n` workers (`n <= 0` is one per core); answers a handle `>= 1` |
| `sched_submit(s, work, arg) -> i64` | appends the job `work(arg)`; answers `0` |
| `sched_wait(s) -> i64` | waits for the queue to empty; answers jobs done since the last wait |
| `sched_stop(s) -> i64` | drains the queue, joins every worker; answers `0` |

**A job is a name, not a value.** This language does not carry a function as a value, so
`sched_submit` takes the *path* of a function that takes one `i64` and answers `i64` — the same
reading `thread_start` gets (`§ 8.24`), special-cased in the evaluator for the same reason. The
argument is an `i64` because a job that needs more is a job that writes into a heap handle
(`§ 8.86`) or a channel (`§ 8.84`), and that is the division of labour the three features were
built for: **the scheduler decides which thread runs the work, the heap decides where the result
lands.**

**The answer is not the scheduler's.** A worker's return value is discarded — a job that answers
into thin air is a job whose answer nobody promised to keep. What a program reads is what the job
wrote into shared memory, and it may be there at any moment between `sched_submit` returning and
`sched_wait` returning; nothing is promised before the wait. That is the one contract this section
adds, and the demo is written to it: `sched_wait`'s answer is a count (200), `heap_len` is a count
(200) and the sum is a sum (39800) — none of them is the number a particular worker computed, so
neither engine's ordering can change a printed byte.

**Two condition variables, two directions.** A worker waits on `job_cv` for work; the thread
inside `sched_wait` waits on `idle_cv` for `live` to reach zero. One variable cannot do both:
broadcasting "there is work" would wake the waiters that want the queue empty, and broadcasting
"the queue is empty" would wake workers that want it full. The counter `live` is incremented under
the same lock that appends the job and decremented under the same lock that pops it, so a `live`
of zero means every appended job has finished — not that the queue happens to be empty while a
worker still holds one.

**The queue grows; the workers do not.** `fns`/`args` start at 64 entries and double under the
lock, exactly as the block in `§ 8.86` does — a ceiling on submissions is the capacity rule 10
forbids. The worker *array* is allocated once from `n`, and only the workers the OS actually
created are stored, so `sched_stop` joins a compact list rather than skipping holes.

**When the OS refuses a thread, the submitting thread is the worker.** The rule `par_run` already
uses (`§ 9`): if `sched_new` got zero threads, `sched_submit` runs the job itself, inline, and
`sched_wait` still counts it. A scheduler that answered "nothing ran" because the OS said no would
be a scheduler that turns a resource shortage into a wrong answer; a `sched_new` that got two of
four workers runs the other jobs on the two it has.

**`sched_stop` drains before it exits.** Its loop condition is `count == 0 && stop`, so a stop
issued with 200 jobs still queued runs all 200 before the workers retire — "stop" means stop
accepting, not discard. After the stop there is no worker left, so a later `sched_submit` follows
the refusal rule above and runs inline; the demo's last line is that path, and it is why the line
can be printed at all.

**The evaluator: `sched_wait` is the worker.** An `Interp` is `Rc`/`RefCell` and cannot be handed
to a thread, so `Sched { q: Mutex<VecDeque<(String, i64)>> }` holds the same queue and
`sched_wait` pops every pending job and runs it on the calling thread, answering how many it ran.
The counts and the sums are the compiled engine's; the *clock* is not the claim, and neither engine
claims one — the values a program can observe through a heap handle are the same, which is what
`tests/agree.ps1` and `tests/run.ps1` compare. `sched_new` answers the same handle numbering
(1, 2, …) and `sched_stop` checks the handle and answers `0`.

**Failure.** An unknown handle is `unknown scheduler handle` / `unknown scheduler handle {h}` in
both engines, and a second argument that is not a one-name path is refused by name — in both
engines, before any job runs. A worker that dies takes the process with it, exactly as a
`thread_start` thread does (`§ 8.24`).

**Measured, both engines, byte for byte.** `examples/sched`, 204 bytes, identical on five runs:

```
  karat scheduler · 200 jobs, four workers, one block (`12 § 8.87`)
  done 200 len 200 sum 39800 want 39800 agree true
  second wait answers 0 agree true
  after stop one job answers 1 agree true
```

`main` makes a block (handle 1) and a scheduler of four workers, submits `job(i)` for `i` in
`0..199`, and waits: 200 jobs finished, the block holds 200 elements, and their sum read back
through `heap_at` is 39800 — twice the sum of 0..199, which is what `job` pushes. A second wait
with nothing new answers `0`, which is what makes the count "since the last wait" rather than
"since the scheduler was made". Then `sched_stop`, one more submission (the inline path), one wait
answering `1`. `karat check` counts 3 functions, 6 goals, no warnings; the binary is 265 KB and
gate 13 builds it as the seventh row of its second table.

**What it is not.** No priority, no cancellation of a queued job, no future, no result channel,
no promise about a job that submits another job (the second is appended and runs later, and
`sched_wait` counts it like any other), and no fairness promise — which worker takes which job is
the OS's decision, and the demo never prints it.

### 8.88 An image with no operating system

Rungs A–E each added something a program can *reach*: a set, a text, a file, a socket, a thread.
Every one of them arrives through an operating system. Rung F asks the question underneath them:
what does this compiler emit when there is nothing to reach? `karat native <crate> --no-os` is that
question as a flag, and the claim is four sentences:

1. **the image imports nothing** — the import directory is `(0, 0)`, and the file does not contain
   the bytes `kernel32` anywhere;
2. **the entry point is `fn main`** and it ends in `ret` — there is no `ExitProcess`, because there
   is no process, only a machine that called this address;
3. **a program may call four names, and four only** (below), because every other name this
   language has either prints, allocates, opens a socket, or starts a thread;
4. **a wrong answer is `ud2`** — the arithmetic still checks, and a trap on a machine with no
   console is a fault, because there is nobody here to print a message to.

| call | meaning |
|---|---|
| `__store8(addr, v) -> ()` | store one byte at the address `addr` |
| `__load8(addr) -> i64` | read one byte back from `addr` |
| `len(s) -> i64`, `byte_at(s, i) -> i64` | unchanged: the two reads that touch no operating system |

**An address, not a buffer.** `__store8` takes an *address* because on a machine there is no
allocator to hand a program memory: the address space is the program's claim, and the only thing
that can disagree with it is the harness that mapped the image. That is why `builtin` guards them
both ways — with `--no-os` every name outside the table above is refused as *needs an operating
system*, and without it `__store8`/`__load8` are refused as *writes to an address, and this image
has an operating system*, where the CRT already gave the program a heap and an address means
nothing. The refusal is by name, with the reason on the line, as rule 1 requires.

**The boundary it named, closed.** v1.11 said of this crate that the two compilers in `bootstrap/`
type what they are given and emit `fn___store8(...)` — a C call to a function no unit declared —
so both *accept* it and write 2,184 B that `cc` refuses to link. v1.12 closed that hole where the
sentence said it belonged, in the front end the two bootstrapped compilers share: a callee or a
function address that no `fn` in the unit declares is now refused by name, with the unit not
written, and a bare identifier that names nothing is refused by the name the reader wrote.
`tests/agree.ps1`'s row changed from "both say wrote 2184 B" to "both say refused, exit 65" —
agreement about a program neither compiler claims to have compiled (`12 § 8.89`).

**Why the import table had to become a parameter.** The three ordinary images keep their
descriptor at offset 0 of `.rdata` and their ILT/IAT right after it, and every string a program
names is a `rip`-relative displacement patched to `rdata_va + 40 + offset`. A `--no-os` image has
no descriptor, so `emit` passes `import_prefix = 0`, `build_pe` takes the directory as an
argument and gets `(0, 0)`, and `Fix::Data` patches against the same prefix the strings were laid
out with. Nothing is "removed afterwards": an image that never had an import table is a different
construction, not the ordinary one with a hole in it.

**The runtime a freestanding image keeps.** `runtime()` returns early, with two exceptions, and
both are measured rather than assumed. The eight trap labels (`err_ovf_add`, `err_ovf_sub`,
`err_ovf_mul`, `err_ovf_neg`, `err_ovf_div`, `err_ovf_rem`, `err_divzero`, `err_bounds`) are
emitted as `ud2`, because `add`/`sub`/`mul`/`neg`/`/`/`/%` and a bounds test still jump to them —
a compiler that silently dropped the check under `--no-os` would be compiling a different
language. `rt_div`/`rt_rem` are kept, through the same method the ordinary runtime calls, because
their bodies jump to those labels and reach no import: `/` and `%` by a variable are still
`idiv`, still guarded, and still the two traps `idiv` cannot express.

**Same address, two meanings.** The window a program writes into is `0x0000_2000_0000_0000`, one
MiB. In the image that address is a mapped region; in the evaluator (`interp.rs`) it is a `Vec<u8>`
of the same size at the same base — the same picture, one is memory and one is a buffer. An
address outside it is a diagnostic in the evaluator (`__store8` address … is outside the machine
window at 8796093022208) and a fault in the image, and that asymmetry is the honest one: a
buffer can be checked for free, a page cannot.

**The gate is the machine.** `bootstrap/no-os.ps1` is the other half of the contract, because
there is no loader here to be it. It reads the DOS and `PE32+` headers, asserts the import
directory is `(0, 0)` and that `kernel32` is absent from the file, checks that the entry point is
inside `.text`, maps the image at its preferred base `0x140000000` — `VirtualAlloc` at a requested
address fails rather than moves, which is what a reloc-stripped image needs — maps a 1 MiB window
at `0x200000000000`, copies the sections, calls the entry point through
`GetDelegateForFunctionPointer`, and reads the window back. Then it runs the same source under
`karat run` and requires zero stdout and exit 0, because a program with no console that printed
something would be a program reaching an OS it does not have.

**Measured.** `karat native examples/no-os --no-os` and the gate:

```
built no-os — examples/no-os/target/exe/no-os.exe (4608 B) · 3 fns, 2651 B of x86-64, 1 strings · no C, no cc
no-os: 1 image(s), 4,608 B, mapped at 140000000, entry 1000 into '.text', 24 byte(s) agreed
no import, no CRT, no process — the entry point returned to this script
```

The 24 bytes the window holds are the demo's whole output, and the program computed them rather
than wrote them: `no os, one image` one byte at a time through `__store8`, a space, the four
decimal digits of the byte sum (`1424`), and ` ok` if the read-back agreed — `bad` if it did not,
also three bytes, so the window has one length whatever happened. `karat check` counts 3 functions,
3 goals, no warnings. Since v1.13 that gate maps a second image as well — the 8,704-byte one
`bootstrap/karatn --bare` writes from the same crate — and reads the same 24 bytes out of it at the
same base (`12 § 8.90`).

**What it is not.** No page tables, no interrupt handlers, no scheduler, no allocator, no console,
no exit status: this is an image with no operating system, not an operating system. It is the
bottom of rung F made real — the compiler can emit something a machine can run without an OS
underneath — and the next rung's question is what a program does once it *is* the OS: its own
frames, its own `ud2`, its own `hlt` loop. `examples/hello-os` is the sample written for that
question, and it is still refused by name by both compilers, because the dialect it needs is not
this language yet.

### 8.89 An unknown name is refused by name, not written as `fn_<name>`

A call to a name no `fn` in the unit declares is the smallest thing a compiler can get wrong in a
way that does not look wrong. `karatc` used to print `fn_` and the name it was given and carry on:
the C was syntactically a call, the exit status was 0, and whether the program existed depended
entirely on whether the unit happened to contain something of that bare name. A unit assembled
with its dependencies did — the root file keeps the bare name — and a unit of one file did not, so
`examples/http-demo`, which reaches `rule` and `row` through `use cli::{row, rule};`, and
`bootstrap/lexer`, which reaches `pad_left` the same way, both came out as C that named functions
nobody had declared in that unit. `examples/no-os` was the same hole seen from the other side:
`__store8` is a machine intrinsic of the Rust backends, and neither bootstrapped compiler had ever
been told a name could be missing.

v1.12 makes the missing name an error, in the one place each compiler knows the truth:

- `karatc` — `emit_call`'s fallback and `emit_fn_ref` call `call_refuse`, which counts the error
  and prints `karatc: a call to <name>: this unit declares no function of that name (12 § 8.13)`. The
  emitter still prints the symbol so the C it has already written stays parseable, and `compile`
  then refuses to finish: two errors, `no C written`, exit 65 — the same status it uses for a unit
  it cannot lower.
- `karatn` — the last arm of `expr_prim0`, where an identifier that is not a parameter, a local, a
  function or a constant used to set `S_ERR = 21` and let `fail` say `cannot parse near byte N
  (check 21)`, now calls `fail_name`, which prints `karatn: <name> is not a name this unit declares
  (12 § 8.13)` and exits 65. The old sentence named the byte the parse had already reached; the
  new one names the word the reader wrote.

**What this costs, measured.** `tests/agree.ps1` compares the two compilers on 24 sources and its
split moved from 12 accepted / 12 refused to **9 / 15**: `http-demo`, `lexer` and `no-os` were
"wrote N bytes" and are now "both say refused, exit 65". Those three are exactly the rows where an
unknown name had been written into the output, so the gate got more honest, not more lenient — and
`bootstrap/subset.ps1` still measures 10/10 crates through `karatc` when the unit is assembled with
its dependencies, which is the case where the name is *not* unknown.

**The literal underneath it.** `karatn` refused `examples/no-os` for a second reason before it
could even reach the name: `const DEV: i64 = 0x0000_2000_0000_0000;` was read as the number `0`,
then as a struct constructor, and refused at a later `;` with `check 93` — a sentence about a
semicolon for a literal the reader had written correctly. v1.12 reads hexadecimal in a `const` and
`_` between digits in both the `const` value and the expression reader, so the address parses and
the refusal that follows is the one about the name.

**The fixpoint moved, and stayed a fixpoint.** `bootstrap/karatc` grew by eleven lines and
`bootstrap/karatn` by 44, so `stage1.c` is now **159,399 B** with FNV-1a `D53FB452B7EE1D43` (was
158,912 B / `1DC04031E6BEE7B9`), `karatn`'s own image is 798,208 B, and both are still reproduced
byte for byte by the compiler they build: `selfhost` 4/4, `karatn` **190/190**, `ladder` 7/7.

### 8.90 A compiler built by a compiler writes an image with no operating system

Rung F's bottom rung was measured twice (`12 § 8.88`, `12 § 8.70`): the Rust backend's
`--no-os` image and `karatn`'s `--bare` one. Only the first was ever *run into* a machine window,
and the reason is the one this section is about: `--bare` skipped `emit_runtime` wholesale, so a
bare image could only be a program that reached no runtime label at all. `examples/bare.krt`
(`1 + 2 + … + 99`, `§ 8.70`) qualifies. `examples/no-os` does not: it calls `byte_at`, and
`byte_at` is `LBL_BAT`, a routine that was never marked. The label's offset stayed 0, the fixup
wrote a `call` to it, and the image called its own first instruction:

```
1400010ce: e8 2d ff ff ff   call 0x140001000      ; … which is where this program begins
```

Mapping that image in a process and calling its entry point is a stack overflow, and nothing in
the file says so: the headers are right, `.rdata` holds the object `[len 2]["ab"]`, the code around
the call is correct. A call to a label nobody emitted is the last shape of v1.12's defect — a name
written as an address — seen from the emission side rather than the parse side.

v1.13 gives a bare image the runtime it *can* have, and refuses the rest by name:

- **three labels, not none.** `emit_runtime` under `S_BARE` emits `LBL_BAT` (total: 0 outside the
  buffer, `01 § 19`), `LBL_ICHK` (`0 <= index < length`), and `LBL_OOB` — which is two bytes of
  `ud2`, because a fault is the one sentence a freestanding image can still say, exactly as the
  Rust backend's trap is `ud2` under `--no-os` (`12 § 8.9`). (v1.14 widens the set — `§ 8.91`.)
- **a whitelist, and the reason at the site that asks.** `call_l` refuses any runtime label outside
  `{LBL_BAT, LBL_ICHK, LBL_OOB}` when `S_BARE` is set, before it writes the `call`:
  `karatn: bare: this program needs <feature>, and a bare image has no import table (12 § 8.90)`
  and exit 65. The feature is named where the language has a name for it — `a print (WriteFile)`
  (v1.16 takes the print off this list, `§ 8.93`), `an allocator (VirtualAlloc)`, `zeros`, `bytes`,
  `read_file`, `read_stdin`, `arg`, `set_byte`, `write_bytes`, `a number written as text` — and
  labels above `LBL_FIRST` are this program's own functions, which are always present. Labels that
  would have been offset 0 are now impossible to write.
- **one flag, two names.** `--no-os` is the same construct as `--bare`, under the name the Rust
  backend uses for it, so a crate's build line does not have to know which compiler builds it. The
  0a check in the gate asserts the two spellings write the same bytes.

**Measured.** `karatn --bare examples/no-os/src/main.krt out.exe` writes **8,704 B** of `PE32+`
(base `0x140000000`, `sizeOfImage` `0x4000`, two sections, import directory `(0, 0)`, subsystem 3,
entry RVA `0x10DA` inside `.text`), and `bootstrap/no-os.ps1` now maps **both** images — the Rust
backend's 4,608 B and this compiler's 8,704 B — at `0x140000000`, maps the 1 MiB window at
`0x0000_2000_0000_0000` for each, calls each entry point, and reads back the same 24 bytes:

```
no-os: 2 image(s), 4,608 B and 8,704 B, both mapped at 140000000, entries 1000 and 10DA into '.text', 24 byte(s) agreed
the compiler written in Karat writes the same 24 bytes as the Rust backend; 1 exit syscall turned into NOPs
```

**The one patched site, named.** `--bare`'s epilogue is `NtTerminateProcess(0, status)` by
`syscall` (`§ 8.70`) because a bare image *is* the process and ends itself. Here the entry point is
a *call*, so the gate turns those two bytes (`0F 05` before `leave; ret`) into two `NOP`s and
asserts that exactly one such site exists; nothing else in the image is touched. That is the
honest form of the difference: the same image, run as a process, exits with `main`'s status — and
run as a call, returns to its caller — and this compiler writes both without an import table
either way.

**Corrected at v1.23 (`§ 8.103`).** This patch has never been load-bearing: with handle `0` the
syscall returns `STATUS_INVALID_HANDLE`, so the `leave; ret` two bytes below it ends a bare image
either way, and what the patch marks is a difference of *intent* until an image passes a handle
that works. It stays, because it is the row that names the two bytes in question and because a
kernel that honoured `0` would need it; a context trampoline passes `-1` and has neither a `leave`
to take nor a patch to rely on.

**What this opens, and what it does not.** The Karat-written compiler can now be the one that
produces the freestanding image, which is what "the language it accepts is the language it is
written in" (`12 § 8.11`) means one rung further up: the last gate's chain no longer has to go
through the Rust binary to reach a machine image. What it still does not have is a heap of its own
(`__store8` addresses memory the harness mapped; `VirtualAlloc` is the imported thing it refuses),
a console, an exit status *as a program* (the epilogue is the only status), and a caller-named
entry — the four things `§ 8.70` already listed as rung F's remainder. v1.14 answers the first of
those four, and `§ 8.91` is what that costs.

### 8.91 A bare image brings its own heap: a third section and a bump pointer

The heap a freestanding image cannot import is the heap it can *contain*. A bare image already has
a loader — one that maps a `PE32+` — and that loader already knows how to give a section zeroed
pages, so the arena is declared as a section rather than requested from anyone:

- **A third section, `.bss`.** `build()` appends it under `S_BARE`: `VirtualSize` = the arena
  capacity, `VirtualAddress` = `align(rdata_va + rdata_len, 4096)`, `SizeOfRawData` = 0,
  `PointerToRawData` = 0, `Characteristics` = `0xC0000080` (read, write, uninitialised data), and
  `NumberOfSections` 2 → 3. The optional header's `SizeOfUninitializedData` (offset 100) counts it,
  and `SizeOfImage` is `align(bss_va + arena, 4096)`. When the crate is not built bare the arena is
  0, every one of those lines is an identity, and the two-section image is byte for byte what it
  was — which is the only reason this one code path serves both.
- **The capacity is the caller's, not the product's.** `--arena=BYTES` overrides it (default
  1 MiB, rounded up to a page and never below one, `AGENTS.md` rule 10). The gate builds the same
  crate twice at 1 MiB and at 64 KiB and reads two different `SizeOfImage`s and two different
  hashes out of one source, so "how much heap" is a property of the build and not of the compiler.
- **`FIX_BSS`, a ninth fixup kind.** The allocator's addresses are not known until `build()`, so it
  is emitted as `imm64` placeholders and filled like `FIX_ABS` — with `0x140000000 + bss_va + arg`
  instead of `+ rdata_va`. The bug that cost this section an hour is worth writing down: `build`'s
  fixup loop had `if kind >= FIX_CALL { … S[S_LBL + arg] … }`, and `FIX_BSS` is 9, one past
  `FIX_CALL`, so an arena of 1,048,576 was read as a label id —
  `error[E-0700]: index 1163328 is out of bounds for length 147456`, exit 70. The condition is
  `kind <= FIX_JNZ` now. A fixup kind is a range, and the range has two ends.
- **The allocator is instruction bytes, not a routine with labels.** 1..230 label ids are spent, so
  `emit_balloc` marks nothing: it branches with `cmovz` and skips a two-byte `ud2` with `jbe +2`.
  `rdx` in, 16-byte carve out:

  ```
  48 83 C2 0F   and rdx, 15          ; the remainder of last object, if any
  48 83 E2 F0   and rdx, -16         ; … rounded into the carve
  48 A1 imm64   mov  rax, [arena]    ; the bump pointer, zero on a fresh image
  48 B9 imm64   mov  rcx, 16
  48 85 C0      test rax, rax
  48 0F 44 C1   cmovz rax, rcx       ; unused arena starts its first object at +16
  48 89 C1      mov  rcx, rax
  48 01 D0      add  rax, rdx        ; next free
  48 A3 imm64   mov  [arena], rax    ; … and that is the whole heap state
  49 B8 imm64   mov  r8, arena_end
  4C 39 C0      cmp  rax, r8
  76 02         jbe  +2
  0F 0B         ud2                  ; exhausted: the one sentence left is a fault
  48 89 C8      mov  rax, rcx        ; the block
  C3            ret
  ```

  The first sixteen bytes of the arena are the allocator's own header space: `arena[0..8]` is the
  bump pointer and the first object begins at `+16`. There is no lock (a bare image has no
  threads), no magic word, no trailer, and no free — a bump allocator over an arena the loader
  zeroes is the smallest thing that is still a heap, and `__store8`'s position that "the program
  owns its own addresses" (`§ 8.70`) is the same position here: the arena is a region of the
  image, so nothing has to be asked for.
- **The runtime it brings.** Under `S_BARE`, `emit_runtime` now emits `LBL_ALLOC` and, with it,
  everything that only ever called it: `zeros`, `bytes`, concat (`+` on two `str`s), `substr`,
  `==` on two strings, and `push` — beside the three labels v1.13 carried (`byte_at`, the index
  check, the `ud2` fault). `bare_why` loses those four rejection lines; the ones that remain are
  the ones with a real import behind them: `WriteFile`, `CreateFileA`, `ReadFile`,
  `GetCommandLineA`, `set_byte`, `write_bytes`, `read_stdin`, `arg`, `a number written as text`.
- **The Rust backend does not follow, and says so.** `karat native examples/no-os-heap --no-os`
  exits 3 with `direct backend: zeros needs an operating system, and --no-os builds an image with
  none (docs/12 § 8.88)` — a named asymmetry, one line in the gate, because its `--no-os` runtime
  is a different table and nothing in this release needs it moved.

**Measured.** `examples/no-os-heap` is a 16-byte answer that only a working heap can produce: it
builds a string (`"kat" + "rat"`), then takes `zeros(8)` and fills it with `(i + 1) * 3` and sums
to 108, then `zeros(2)` and pushes 11, then `substr(4, 1)`, then compares `s == "katrat"`, and then
**reads `s` back after the array writes** and prints that as the ok mark — if the allocator handed
out the same bytes twice the reread fails. All 16 bytes are `48 + (v % 40)`, so the answer is
readable in a log. Three ways agree on it: `karat run` with `KARAT_MACHINE_DUMP` (the evaluator's
1 MiB window written to disk, `11`), the image's own memory after the call, and the `expected`
file:

```
heap: 10,240 B, three sections, arena 256 B used of the 1 MiB given, 16 byte(s) agreed three ways
```

The same gate reads the section facts rather than trusting them: `.bss` is present, its
characteristics have the read, write and uninitialised bits, `SizeOfUninitializedData` equals its
`VirtualSize`, its first 16 bytes are zero *before* the call, `arena[0]` after the call is
`0x140005100` (256 past a 4-page-aligned base, sixteen-byte aligned), and the first object is
`count 6` over the bytes `katrat`. `no-os`, which allocates nothing, is asserted in the other
direction: it carries a `.bss` (the section is declared by the image, not by the program) and its
bump pointer is still 0 after the call — an arena nobody asks for is an arena nobody touches.

The two `no-os` images in the same gate grew from 4,608 and 8,704 bytes to 4,608 and 9,728, and
still agree on the same 24 bytes: what changed is what the second one *can* do, not what it writes
for a program that allocates nothing.

**What is still missing on rung F.** Free and `realloc` (a bump allocator has neither, and neither
is promised), a console, an image format this repository defines rather than one it borrows, and
the dialect `examples/hello-os` is written in. The arena is one region of one image, and its size
is the build's decision; that is rung F's heap, not the last word on memory. The entry point, the
other thing this section leaves to the build, is `§ 8.92`.

### 8.92 An image begins where the caller says: `--entry=NAME`

An image's `AddressOfEntryPoint` was the one address the driver could not be told about: it read
`4096 + S[S_MAIN]`, and `S[S_MAIN]` was the offset of the function named `main` and nothing else.
For a hosted image that is a decision someone else made — the C runtime calls `main` too. For a
bare image it is a decision the *build* should make: the image is the whole process, so which
function the loader lands in is as much a property of the build as the arena size in `§ 8.91`.

- **The flag.** `--entry=NAME` names the entry, defaulting to `main`. The default is not a special
  case in the code: `en` is the empty string, `is_main` falls back to the old test
  (`b - a == 4 && deq(src, a, "main")`), and the images are byte for byte what they were — which is
  why the fixpoint in `§ 8.90` read 1,047,552 bytes on both sides until `§ 8.93` gave
  the image a console, reads the counter twice and halts since `§ 8.95`, and reads 1,072,128 since.
- **The name travels to the parser.** `parse_fn`, `parse_fn_at` and `parse_impl` each take one more
  `en: str`, and the predicate is
  `sd == 0 && (if len(en) > 0 { same(src, a, b, en) } else { b - a == 4 && deq(src, a, "main") })`:
  `sd == 0` is what keeps a method from being an entry — a method is reachable only through a
  receiver, and the loader has none.
- **Two refusals, by name, exit 65.** A name the source does not have is
  `karatn: --entry='nope' names no fn in the source it was given`; a function that takes parameters
  is `karatn: --entry='put' takes parameters, and an image's entry point is called with none
  (12 § 8.92)`, flagged through `S[S_EBAD]` (slot 32) at the site that discovers it. Neither writes
  an image, and the gate asserts the absence of the file rather than the absence of a message.
- **A function that is not the entry is a function.** When the entry moves, `main` stays in the
  image as ordinary code: it gets `leave; ret` from the epilogue path instead of the terminating
  syscall, and `S[S_INMAIN]` is cleared for its body so a `return` inside it returns to its caller.
  The one site that ends the process is the function the header names.
- **The trap this section cost.** `substr` is `(src, start, end)`, not `(src, start, count)`. The
  first version of this flag was `en = substr(arg(a), 8, len(arg(a)) - 8)`, which for
  `--entry=alt` is `substr("--entry=alt", 8, 3)` — an end before its start — and the answer was the
  empty string, silently: `--entry=alt` built the same image as no flag, and `--entry=nope` built
  one instead of refusing. A helper whose contract is assumed rather than read fails by returning
  nothing, and "nothing" is exactly the value that means "the default".

**Measured.** `examples/no-os-entry` is four bytes and two functions: `main` writes `M A I N` to
`0x200000000000` through `__store8`, `alt` writes `A L T !` to the same place, and nothing calls
`alt`. Built twice, the gate reads two entry points out of two optional headers and calls each
image in the same 1 MiB window:

```
entry: one source, two images, entries 14FE and 1623, 'MAIN' and 'ALT!' written by the same crate
```

The two images have the same `SizeOfImage` and the same three sections — the flag moves the entry,
not the layout — and they are two different files, which the gate asserts by hash as well as by
entry, because one image written twice would satisfy an entry comparison against itself if the
offset were misread. `karat run examples/no-os-entry` writes `MAIN` into the evaluator's window
(`KARAT_MACHINE_DUMP`, `11`), so the `main` image is also checked against the engine that has one
entry point; `alt` has no such second opinion, and its image is the only evidence there is.

The Rust backend does not take the flag: `karat native examples/no-os-entry --no-os` builds the
crate (2,048 B, entry `main`), because its `--no-os` path is a separate writer and nothing in this
release needs a name moved there — the same named asymmetry as `§ 8.88`'s `zeros`.

### 8.93 A bare image prints: the PEB, one syscall, and the same bytes as a hosted build

`§ 8.90` said a bare image prints nothing, and giving that back was the first thing rung F had to do
after the heap: a program whose output nobody can see cannot be debugged, and an operating system
whose programs cannot write a line to the console is not one to build on. The console comes back
with no import table — the image still says `(0, 0)` in directory #1 and never names `kernel32`.

- **The handle is in the process.** `GetStdHandle` is an import, but what it hands back is a field
  the loader filled in: `gs:[0x60]` is the PEB, `[PEB+0x20]` is `RTL_USER_PROCESS_PARAMETERS`, and
  `+0x20`, `+0x28`, `+0x30` of it are `StandardInput`, `StandardOutput`, `StandardError`.
  `std_handle` under `S_BARE` is three instructions — `65 48 8B 04 25 60 00 00 00`, `48 8B 40 20`,
  `48 8B 40 28` for stdout. A program started with a redirected stream writes into that stream,
  because that is the handle the loader left in the structure.
- **The write is `NtWriteFile`.** The `ntdll` stub is `4C 8B D1 B8 <imm32> …` and the `imm32` on
  this box is `8`, read out of the export stub the same way `0x2C` for `NtTerminateProcess` and
  `0xF` for `NtClose` were (`§ 8.70`). The routine is label 7, `LBL_WSTR`, and its inputs are
  `(rcx = string object, rdx = stream)`: it reads the object's first word as the length and writes
  `object+8`, which is the layout a hosted print writes as well — one routine, both engines.
- **Nine arguments, and the one slot that is easy to lose.** `NtWriteFile(FileHandle, Event,
  ApcRoutine, ApcContext, IoStatusBlock, Buffer, Length, ByteOffset, Key)` is four registers and
  five stack slots. A *stub* is reached by `call`, so its stack arguments begin at `[rsp+0x28]`; a
  `syscall` written inline pushes nothing, so the inline form has to leave the same frame: slot
  `[rsp+0x20]` is where the return address would have been, and `IoStatusBlock` goes at
  `[rsp+0x28]`. Written one slot low, the kernel reads a buffer pointer where the status block
  belongs and a length of zero where the buffer belongs — **no bytes on either stream and a clean
  exit**, a failure with no symptom, which is what the first print image did until the five slots
  moved up by eight.
- **`r10` carries `rcx`,** because `syscall` overwrites `rcx` with the return address. The stub
  does `mov r10, rcx` for exactly that reason, and the inline form has to do it too.
- **Which prints.** A *string* is bytes that already exist — a literal is in `.rdata`, a `{}` piece
  is one of the program's `str` values — so writing one needs no allocation and no conversion.
  `println!`, `print!` and `eprintln!` with literals and `{}` are therefore in `bare_carries`, and
  the three emission sites that used to call `WriteFile` call `LBL_WSTR` under `S_BARE`: `getstdout`
  (the prologue's cached stdout handle, which a bare image now fills from the PEB rather than
  skipping), `write_obj` (a literal chunk), and `write_errobj` (the same on the error stream, whose
  handle comes from `+0x30`). The `{}` path already went through `std_handle`.
- **Which do not.** A *number* printed is still refused by name: the byte-at-a-time writer is
  `WriteFile` itself, and turning a number into text allocates. The refusal is the sentence `§ 8.90`
  recorded, moved off the print and onto the number — *a number printed, which writes one byte at a
  time through `WriteFile`* — and `read_file`, `read_stdin`, `arg`, `write_bytes`, `set_byte` stay
  refused. The console is the only door out, and the image still imports nothing.
- **The claim is bytes, and three engines write them.** `examples/no-os-print` prints two lines to
  stdout and one to stderr, and its `main` returns nothing, so the same source is a whole hosted
  program as well. Its `expected` (43 B) and `expected-err` (28 B) are what `karat run` writes, what
  the binary `karat build` links writes, and what the 7,168-byte bare image writes; the gate
  captures the image's two streams separately and compares each with the crate's file, byte for
  byte, because the newline that ends a line is one of the bytes being claimed.
- **The error stream is binary in every engine.** The `c` runtime wrote `0x0D` before every `0x0A`
  on `stderr`, which the CRT does in text mode and which no other engine does: the same `eprintln!`
  was 28 bytes through the evaluator and through the bare image, and 29 through a compiled binary.
  `krt_binary_stdout` switches both streams to binary at the top of `main`, so the three-way
  comparison above is a comparison and not a normalization (`§ 8.11`).
- **Two syscalls, one patch.** An image that prints carries the write syscall *and* the exit one, so
  the loader's "one patched site" is found by its number — `mov eax, 0x2C` followed by
  `0F 05; C9; C3`. The write's `0F 05` is left alone, because a patched write is a program that
  cannot print.

**Measured.** `karatn --bare examples/no-os-print/src/main.krt out.exe` writes **7,168 B** of
`PE32+` — base `0x140000000`, `SizeOfImage` `0x104000`, three sections, import directory `(0, 0)`,
entry RVA `0x14F3`, subsystem 3 — and run as a process it writes 43 bytes on stdout, 28 on stderr
and exits 0, which is the evaluator's answer and the `c` binary's answer. Gate 15's row reads
`print: 7,168 B, no import table, 43 byte(s) on stdout and 28 on stderr — the crate's own
'expected' files, byte for byte`; the same gate builds a two-line source that prints a `number`
and asserts exit 65 and the words `a number printed`, with no image written.

`karat native examples/no-os-print --no-os` is refused by name — `print` needs an operating system
— because a print in that engine is an import and there is none; `karat build` accepts the crate,
which is what makes the hosted comparison above possible. What is still missing from rung F is
`free`/`realloc` and a way to read a file, not a way to say what happened.


### 8.94 An image of this repository's own: `--image=flat`, and a base it is told

Rung F's third missing item (`00 § Path`) was *an image format this repository defines rather than
one it borrows*. A PE is a negotiation with a loader somebody else wrote — two headers, a section
table, an import directory, three alignment constants that must agree with each other — and every
one of those bytes exists for a reader this repository does not control. An operating system's own
loader is the program being compiled, so the format only has to answer the four questions a loader
has: where do the bytes go, where does control start, how long is each part, and how much of the
address space is not in the file at all. `--image=flat` writes exactly that: a 64-byte header, then
the bytes.

- **Sixty-four bytes, and seven numbers.** `0..8` is `"KRTIMG01"` — eight bytes of magic with the
  format's version in the last two, so a reader that does not know this header stops at byte 0.
  `8..12` is the header's own length, so a reader may skip it without knowing its contents.
  `12..16` is flags: bit 0, *this image asks the loader for nothing*; bit 1, *the mapped size
  includes bytes the file does not hold* (a bare image with an arena). `16..24` is the base, 64 bits
  wide, the number `--base` named. `24..32` is the entry, as an offset from that base. `32..40`,
  `40..48` and `48..56` are the lengths of `.text`, `.rdata` and `.bss`, and `56..64` is the whole
  address range the image needs, page-aligned. Nothing else is in the file but the three sections.
- **The file offset *is* the offset from the base.** The header is 64 bytes at file 0, `.text` begins
  at file 64, and `.rdata` at `64 + align(text, 4096)`. A loader copies the file to the base and is
  done: the byte at file offset `o` is the byte at `base + o`, which is the property the format
  exists for and the one gate 15 measures on two named bytes rather than assuming. A PE is the
  counter-example that makes this a decision: its `.text` is at file offset 1024 and at RVA 4096 —
  two numbers, kept apart by a section table, and the reason `§ 8.90`'s writer had `1024 + o` in one
  place and `4096 + o` in another.
- **`--base=0xADDR` builds the same source for any 64-bit address.** Every absolute fixup in the
  image is `base + offset` (`S[S_BASE]`), five sites in the writer that used to be the constant
  `0x140000000`: the header's own `ImageBase`, the global block, a callback's `imm64`, an absolute
  address, and the arena. The default is `0x140000000`, which is what every image in this repository
  was built for before v1.17 — so the flag's absence is not a special case, it is the number the
  former constant was. The base is read as up to sixteen hexadecimal digits into an `i64`, because
  an operating system chooses where its programs live and a 32-bit field would have made the header
  a format for the address space Windows happens to use.
- **What a flat image does not carry, said in one sentence.** There is no import table, so
  `--image=flat` without `--bare` is refused before anything is written:
  `karatn: --image=flat writes an image with no import table, and this crate's imports need one; add --bare (12 § 8.94)`,
  exit 65. There are no relocations: an image is built for the base in its header and is not moved.
  There is no subsystem, no timestamp, no DLL name, no hint/name table — the things a PE carries
  because a different program reads them.
- **One writer, three numbers.** `build()` gained `tva` (where the loader puts the section) and
  `tfo` (where the file holds it): `4096`/`1024` for a PE, `64`/`64` for a flat image, and the
  instruction section is padded to 512 bytes in a PE and to a page in a flat image — the second
  because `rdata_va == rdata_off` is what makes the identity mapping hold for the second section
  too. The PE header block is written only `if flat == 0`; the 64-byte header only `if flat == 1`.
  Every other line of the writer is shared, which is the claim: a format added as a branch in two
  places is one format with two headers, not two writers.
- **The default path is byte-identical, measured against the previous compiler.** `%TEMP%` held
  v1.16's `karatn.exe` and two images it wrote — 9,728 B from `--bare examples/no-os` and 58,368 B
  from `examples/no-os-print`. v1.17 writes the same two files, byte for byte, and the gate's first
  five rows are the same numbers they were, so the new path is a branch and not a rewrite.
- **The gate.** `bootstrap/no-os.ps1`'s sixth section builds the same crate three times —
  `--bare --image=flat`, then `--base=0x400000`, then `--base=0x100000000` — checks each header
  against its own file (magic, header length, flags, base, entry, three sizes, mapped size, file
  length = header + padded text + padded rdata), maps each at the base its header names, calls the
  entry, and reads the same 24 bytes from the window. It also asserts that the three images are the
  same length with the same four sizes and the same entry offset, that the two headers differ in
  the bytes the base is written in and in no other byte before the code, that the code differs only
  in the immediates that hold the base, that both formats put the entry at the same offset *inside
  the code* (`64 + o` against `4096 + o`), and that the flag without `--bare` is exit 65 and the
  sentence above with no file written.

**Measured.** `karatn --bare --image=flat examples/no-os/src/main.krt out.bin` writes **8,768 B**:
header 64 (`KRTIMG01`, flags 3, base `0x140000000`, entry `0x605`, text `4,015`, rdata `4,128`, bss
`1,048,576`, image `0x103000`), `.text` at file 64 padded to 4,096, `.rdata` at file 4,160 padded to
4,608. The same source at `--base=0x400000` and at `--base=0x100000000` is the same 8,768 B with the
same four sizes and the same entry `0x605`; the `0x400000` image differs from the default one in
**15 bytes** — 3 in the header's base field and 12 in the code's absolute immediates — and the gate's
row reads `flat: 8,768 B at three addresses (0x140000000, 0x400000, 0x100000000), entry 0x605, 12
byte(s) of code carry the base`. The default PE path is unchanged: `--bare` still writes the 9,728 B
of `§ 8.90` and `examples/no-os-print` the 58,368 B of `§ 8.93`, both byte-identical to the images
v1.16 wrote.
### 8.95 Six instructions a kernel starts with: `hlt`, `cli`, `sti`, `outb`, `inb`, `rdtsc`

Rung F's remaining item (`00 § Path`) was not a library and could not be one: an operating system is,
at the bottom, a program that executes instructions no call can express. `karat` had no name for the
six that come first — waiting for an interrupt, masking them, unmasking them, writing a device port,
reading one, and reading the processor's own counter — so the honest state of "this language compiles
kernels" was: it can write the arithmetic, and it cannot halt. v1.18 adds the six names to the bare
image, and to nothing else.

| name | bytes | how it is written |
| --- | --- | --- |
| `hlt()` | `F4` | one instruction, and `mov_imm(0)` as its unit answer |
| `cli()` | `FA` | the same, one byte |
| `sti()` | `FB` | the same, one byte |
| `rdtsc()` | `0F 31`, `48 C1 E2 20`, `48 09 D0` | the counter, then `shl rdx, 32` and `or rax, rdx` to join `edx:eax` into one `i64` |
| `inb(port)` | `EC`, `0F B6 C0` | `in al, dx` then `movzx eax, al`; the port goes to `dx` first |
| `outb(port, byte)` | `EE` | `out dx, al`, with the port staged in the frame while the byte is computed |

- **Names are lowered where they are written.** Like `__store8` (`§ 8.88`), the six are intercepted in
  `expr_prim` before any lookup: they emit bytes inline and no runtime label stands behind them, so
  `bare_carries` — the table that decides which *functions* a bare image may call — is not what
  decides them. What decides them is `S[S_BARE]`, the same flag the rest of the freestanding surface
  reads.
- **The one instruction with an order to get right.** `out dx, al` needs the port in `dx` and the byte
  in `al`, and both arguments may be calls that clobber either register. `outb` therefore stages the
  port in the frame first and computes the byte second, then moves them into place with three
  register moves — the same order `__store8` uses for its address, for the same reason (`§ 8.88`).
  Getting this wrong is silent: the port would be the byte and the byte the low half of the port.
- **Why the names are refused wherever an operating system exists.** At ring 3 `hlt`, `cli` and `out`
  are privileged: the first one executed does not do what the source says, it raises `#GP` and ends
  the process. A compiler that emitted them anyway would turn a program that compiles into a program
  that dies at its first `hlt`, with the fault address inside the program's own code and nothing to
  explain it. So all three engines with an operating system refuse by name, each in its own sentence,
  and `karatn` without `--bare` refuses in one line of its own:

  ```
  karatn: `inb` is a machine instruction, and this image has an operating system (12 § 8.95)   exit 65
  karat build:    `c` backend: `inb` is not a builtin the `c` backend implements                exit 3
  karat native:   direct backend: the call `inb(..)` is not in the direct subset yet (12 § 8.8) exit 3
  karat run:      runtime: unknown function `cli`                                              exit 1
  ```

  **Measured at v1.25 (`8.105`).** "Ends the process" now has a number: three one-instruction
  programs built with `--bare` — `cli()`, `hlt()` and `sti()` — each end with status **0xC0000096**,
  `STATUS_PRIVILEGED_INSTRUCTION`, and **nothing on either stream**, from an image of **7,168 B**
  that imports nothing. The encoding is right (section 9 of `bootstrap/no-os.ps1` proves the bytes
  `FA`, `F4` and `FB`) and the fault is the machine's, so this section's claim is measured rather
  than argued, and `8.105` uses it as the definition of the ring boundary a preemptive slice would
  have to cross.
  The refusal is not `fail_name`'s ("not a name this unit declares") and not `fail_os`'s ("writes to
  an address"): the name exists, nothing is missing from the language, and what is missing is the
  machine's permission — so it gets `fail_machine` and its own sentence, the same way two backends
  that disagree about a name each get their own (`§ 8.13`).
- **`karat check` is silent about them, and that is the existing rule.** The front end parses a call
  to any name and resolves none of them; a name becomes an address in a backend, which is where the
  refusal belongs (`§ 8.13`). Both new crates are therefore check-clean — 0 errors, **0 warnings** —
  and the two loops that cannot have a measure carry `#[spin]` instead of a muted warning: a device's
  readiness and an interrupt that has not come are waits whose progress is the hardware's. `#[spin]`
  is honored today; `#[allow(W-0501)]` is specified in `08 § 5` and is *not* (`07 Pass 142`, R142-04).
- **The half that is run, and the half that is not.** `examples/no-os-clock` reads the counter twice
  around a 200-turn spin that writes and reads one byte of the window, and writes `1` when the second
  reading was later than the first, then four digits of the spin's sum computed by the program. The
  counter is readable from ring 3, so this crate's claim is a *run*: gate 15 maps the image at
  `0x140000000`, calls the entry, and reads `15428` back out of the window — the first byte `1` is the
  clock having moved. `examples/no-os-halt` is the half that must not be run: `cli`, `sti`, `hlt`,
  `outb` and `inb` around COM1, ending in a wait. Its claim is the bytes, read back with objdump:
  one `in al, dx` at `0x542`, one `out dx, al` at `0x5F4`, one `hlt` at `0x65D`, one `cli` at `0x693`,
  one `sti` at `0x6E8`, no `rdtsc` — and the first jump after the `hlt` is at `0x668` and goes back to
  `0x625`, at or below the `hlt` itself, so what the machine does after waiting is wait again.

**Measured.** `karatn --bare --image=flat examples/no-os-clock/src/main.krt out.bin` writes **8,256 B**
(header 64, entry `0x605`, text `2,700`, rdata `4,096`, bss `1,048,576`, mapped `1,060,864`), and the same command on
`examples/no-os-halt` writes **8,256 B** with entry `0x6AF` and text `1,801`. The gate's rows read
`machine: 8,256 B and 8,256 B — the clock read 'rdtsc' twice and wrote '15428' at ring 3; the halt
image carries one each of 'hlt', 'cli', 'sti', 'out', 'in'`. The hosted side is four sentences and
four exit codes, measured in the same section; the Karat-compiled `karatc` adds a fifth, refusing both
crates at exit 65 with the same shape of sentence — ``a call to `__store8`: this unit declares no
function of that name (12 § 8.13)`` for the clock, which reaches the bare store before any machine
name, and ``a call to `inb`: this unit declares no function of that name`` for the halt — which is why
both are in `bootstrap/subset.ps1`'s refused table, twelve rows becoming fourteen.

**Measured at v1.26.** The six names are eight: lidt and sidt are the same instruction with a
different /r field and both are *run* rather than only disassembled (8.106). lidt ends a ring-3
process with **0xC0000096**, as cli, hlt and sti do; sidt ends it with **0xC0000005**, which
is the store's fault and not the instruction's — the machine does not enforce UMIP, and a process may
read the table it may not replace. This section's sentence about what ring 3 may not do is therefore
true of one of the two and wrong about the other, which is why the crate that measures them names
both statuses in its header.
### 8.96 Memory a program gives back: `free`, and `arena_used` as the number that shows it

`§ 8.91` gave a bare image a bump allocator: memory comes out of the image's own `.bss` and never goes
back. That is enough for a compiler — it allocates once and keeps everything — and not enough for a
kernel's page-table walker, a text editor or a device driver, which build a buffer, drop it, and build
another in the same place. v1.19 puts a size word in front of every block and keeps a list of the
blocks a program hands back, and `arena_used()` is the number that makes the list observable from a
crate that imports nothing.

| what | bytes | how |
| --- | --- | --- |
| a block | `8 + need`, 16-aligned | `need = (n + 23) & ~15`: the eight-byte size word, the payload, and the rounding |
| the arena's head | 16 B of `.bss` | 0: the free list's first block; 8: the bump pointer; blocks start at 16 |
| `free(p)` | — | subtract 16, refuse anything that is not a block's own payload, then link it at the head |
| `arena_used()` | — | `bump - 16`, and 0 before the first allocation (`bump` is still zero then) |

- **A block's size is in front of it, and the payload is sixteen bytes in.** `alloc` returns
  `block+8`; `zeros` and `bytes` write their two words there and answer `block+16`; a string built by
  `+` keeps its count at `block+8` and answers the same address. One consequence is written down rather
  than smoothed over: `free` is specified for the pointer an allocation such as `zeros` or `bytes`
  returned, and the crate in the gate hands it a join's object instead, because that is what a program
  written by someone who has not read this section will do. What happens is measured below and stated
  as a *tolerated* shape, not a promise.
- **First fit, no splitting, no merging.** A block that is big enough serves the request whole; a
  remainder too small to carry its own size word would be unusable, and a splitter that sometimes
  splits is a rule a kernel author cannot do in their head. A freed block next to another freed block
  stays two blocks. The three invariants the emitted code keeps are: every block is 16-aligned, every
  size word is a multiple of 32 at least, and the bump pointer is never below a block on the list.
- **Three refusals, one instruction.** `free(0)` is a no-op. A pointer below `arena+16`, a block whose
  size word runs past the bump pointer, and a block already on the list all end in `ud2`: a
  freestanding image has no sentence to print, and the same instruction is what an index off the end
  becomes (`§ 8.11`). The double-free check walks the list before it links, which is the one loop in
  `free` that can be quadratic — and it is the walk that makes "free twice" a fault rather than a
  cycle that corrupts the next allocation.
- **Re-used bytes are not zero.** `free` does not clear, and `zeros`/`bytes` clear what they hand out.
  That is why this version found a defect older than itself: the emitting routine's zeroing loop was
  never *entered* — `x_jmp` went to the label after the loop — from v1.14 until now, invisible
  because the arena was a bump pointer over `.bss` that the kernel had zeroed once. The moment a
  block came out of the list, `zeros(4)` returned whatever the previous owner had written. Both
  `emit_kzeros` and `emit_kbytes` had the same shape and the same bug; both now jump into the loop.
  A test that reads `sum_of(x2, 4)` *before* filling it is what caught it, and it is the gate's row.

**Measured.** `karatn --bare --image=flat examples/no-os-free/src/main.krt out.bin` writes an image
whose window says `0:8P00NNGC` and whose `.bss` head reads 592: 16 for the head, then blocks of 64
(`zeros(4)`: 48 wanted), 96 (`zeros(8)`: 80), 160 (`zeros(16)`: 144) and 32 (a seven-byte join asking
16). `free(x)` then `zeros(4)` lands in the 64-byte block and the bump pointer does not move (352);
`free(y)` then `zeros(4)` lands in the 96-byte block, same number; `free(z)` then `zeros(24)` — 224
wanted — walks the list, finds nothing that fits, and is the one request that carves, taking the total
to 576; `free(big)` then `zeros(1)` is served from the list, so 576 is where the arena stays. The
same window carries the sums 6 and 56 read from `x` and `y` before any free, the sums 0, 0, 0 and 0
read from the three re-used blocks before they were written, and the bytes `racy` at offset 24 — a
literal that was not freed and is still there after four blocks went back. `arena_used()` reports
each of those numbers with no call and no label (`mov rax, [bump]`, `cmovz` for the zero case, one
`sub`).

**Refused, by name, wherever an operating system exists.** `free` and `arena_used` are the arena's, so
`karat build` refuses `examples/no-os-free` with `is not a builtin the .c. backend implements` (exit 3)
and `karat run` stops with `unknown function 'arena_used'`; `karat check` accepts the names, which is
the same asymmetry the six instructions have (`§ 8.95`). `karatc` refuses the crate with its own
sentence, so `bootstrap/subset.ps1` gains a row, and `tests/agree.ps1` records the crate as refused
rather than as a failure — the gate that compares two engines compares everything *both* can build.
### 8.97 The table that was 341 rows

`bootstrap/karatn.ps1` failed at 495 s with `stage1-path: the compiler wrote no image`, and the cause
was not the image path. The compiler refused its own source:

```
karatn: cannot parse near byte 88 (check 60) [   g: i64, g: b: i64, } impl Color { const WHITE: Color = Color ]
```

Byte 88 of the window text sits inside `ui_prelude()`'s `impl Color { const WHITE: Color = Color {
r: 255, g: 255, b: 255 }; }`. Three facts made that misleading: the prelude is the *first* thing in
the buffer, so a parse failure there cannot depend on what follows it; the same compiler parsed
`git show HEAD:bootstrap/karatn/src/main.krt` (559,712 B) with exit 0; and four hundred blank lines
appended to that source still parsed, so the trigger was not size.

It was the **constant table**. `S_CONST` held 341 rows — `S_SD - S_CONST` divided by three words —
and `main.krt` had grown from 337 `const` items to 349. `parse_const` wrote the 342nd row into
`S_SD`, the struct table, one region over, so `sd_find` began answering with a header that was a
constant's packed name. The prelude's `const WHITE` is a struct-valued constant, whose initializer is
resolved through that table; it read a struct whose field list was a constant, and the parse of the
struct literal stopped. The comment above the layout said the region sizes were "generous and
`S_LIMIT` guards for the case they are not" — **there was no `S_LIMIT` guard**, in this table or in
any of the other six, and no gate could have said so, because the two tables that did have a guard
(`fx`, `sym_add`) were the two that never overflowed.

The rewrite is the layout and the guard. The item tables are sized for a compiler compiling a
compiler with room to spare — **1,536 functions, 1,024 constants, 512 structs, 4,096 fields, 2,048
methods, 1,024 struct constants, 512 string constants, 256 float constants, 16,384 labels** — and the
state array is 180,032 words (1,440,256 bytes) instead of 147,392. Every table write now asks first:

```
fn room(n: i64, base: i64, per: i64, end: i64) -> bool {
    base + n * per + per <= end
}
```

and a table that is full sets `S[S_ERR] = 99` and refuses, the same code `fx` and `sym_add` already
used, which `fail` reports as a check number rather than as a corrupted neighbour. Nine call sites
carry it: `new_lbl`, `fn_def`, `fn_new`, `sd_add`, `fld_add`, `mt_add`, and the three branches of
`parse_const` (struct-value, float, string).

**The second finding is why the fix produced a compiler that exited 77.** With the fixpoint restored,
`karatn` compiled its own source to a 1,092,608-byte image and that image exited 77 on
`examples/index` — 77 being `ExitProcess(77)` at `LBL_ALLOC_BAD`, "the previous object's tail is
gone". Bisecting the diff found one line: `emit_kbytes`' zeroing loop read its bound from slot
sixteen, which holds the **request** (`n + 16`), where slot eight holds the **count** (`n`). The
loop therefore cleared sixteen bytes past the buffer — and the last four of those sixteen are the
allocator's tail word. The loop had never executed before v1.19 made it reachable (`§ 8.96`), so the
stale slot read had never been able to do anything; the same fix that made `zeros` mean zero made
`bytes` overwrite the word that says the object was not overrun. It reads slot eight now.

Measured after both fixes: `karat native bootstrap/karatn` writes **849,408 B** (341 fn, 815,586 B of
x86-64) where v1.18's was 833,536 B, the state array is 360,640 words larger than it was, and
`karatn`'s own source is **15,873 lines / 341 fn / 349 const items**. Stage 1 and stage 2 are both
**1,092,608 B** and identical byte for byte, from the pipe, from an argument, from the compiler's own
file write and from the `c` route; `bootstrap/karatn.ps1` reports 52/52, `bootstrap/ladder.ps1` 6/6,
`tests/agree.ps1` 19 checks / 0 failures, and `bootstrap/subset.ps1` 10/10 + 8/8 with `no-os-free`
refused by name. The better lesson is the one `docs/07` keeps recording: a table bound is a defect
that reads as a parse error three regions away, and the guard that the comment claimed is a guard
only when a `const` array of 349 rows has somewhere to go.
### 8.98 The gate that locked itself

Section eight of `bootstrap/no-os.ps1` was written and then hung: the gate reached the free image's
disassembly and never came back, and `WaitForExit` on it timed out at 150 seconds where the same gate
had finished in twenty. Nothing in the compiler was wrong. The evidence was in the process table —
eight `objdump.exe` children, every one of them reading the same file:

```
objdump.exe -D -b binary -m i386:x86-64 -M intel ...\no-os-free-flat.bin.text.bin
```

and the same command, run by hand with its output going to a file, exited in **0.5 s** with **65,039
bytes** of text. `Disasm` had been calling `& $objdump ... 2>&1`, which is a pipe: the child writes,
the parent reads only after the child exits, and the child blocks when the pipe's buffer is full. A
few thousand bytes of code is tens of kilobytes of text, and the free image's `.text` is **5,769
bytes** — enough to fill the buffer, where the clock's 2,925 and the halt's 2,026 had never been. The
gate had been one feature away from this the whole time, and the feature that got there was `free`.
`Disasm` writes the disassembly to a file now and reads it back; the two hosted refusals in the same
section go through `Run-Say`, which does the same for `karat build` and `karat run`.

**The second finding was the count itself.** With the pipe fixed the gate ran to the end and reported
one failure: "the free image carries 0 'ud2'". The image carries three, at **0x8A**, **0x127** and
**0x575** — read straight out of the file the gate had just written. `Disasm-Lines` splits a mnemonic
with `^([a-z][a-z.]*)\s*(.*)$`, and that character class has no digits in it, so `ud2` was parsed as
`ud` plus the operand `2`. Every assertion that counts a mnemonic with a digit in its name was
therefore counting nothing — `ud2` here, and `endbr64` anywhere it appears. The class reads
`[a-z.0-9]` now; `ud2` counts 3.

Measured after both fixes, one run of `bootstrap/no-os.ps1`: **300 checks, 0 failures, ~18 s**, and
the last line section eight prints is the number the crate's own comments worked out —

```
free: 12,864 B, the bump pointer 592 B past the arena's start after four blocks went back and four
requests were served from them, '0:8P00NNGC' in the window and 'racy' where the literal was
```

One artifact of the harness, recorded so the next reader does not chase it: when the gate is started
by a parent that waits on it, the process can outlive its own summary — the `Map`-and-`Call` in
`Load-Run-Flat` runs the image inside this pwsh, and a lingering thread keeps the process alive after
`exit 0`. The verdict is the summary line and the exit code the gate returns, not the parent's
`WaitForExit`; polling the log for the final line is the reliable signal.
### 8.99 Memory a program takes back in one step: `arena_mark` and `arena_release`

`§ 8.96` answered "these bytes again" with a list of the blocks a program hands back. A kernel's
per-request work asks the other question — "everything since here" — and a list cannot answer it:
it holds blocks, not an order, so the only way to answer with a list is to remember every block the
request made. v1.20 adds the two names that answer it in one step.

| what | emitted as | answer |
| --- | --- | --- |
| `arena_mark()` | `mov rax, [bump]`, then `cmovz` against `BSS_HEAD` | the address the next object will start at; `BSS_HEAD` (16) when nothing has been allocated |
| `arena_release(mark)` | `cmp` against `BSS_HEAD`, `cmovb` to raise a mark under the head, `mov [bump], mark`, `mov [free], 0` | the bump pointer back at the mark, and the list emptied |

- **A mark allocates nothing and frees nothing.** It reads the one word the allocator already keeps,
  and the `cmovz` is the allocator's own zero case: before the first allocation the bump word is 0,
  which is not an address in the arena, so the answer is the arena's head. A mark is therefore the
  same number `arena_used() + 16` is, and both are `i64`s like every pointer in a bare image.
- **A release forgets the blocks freed before it, on purpose.** The list is emptied rather than
  filtered: an entry may point *below* the mark, and a list that keeps such an entry would hand out
  memory the release has just taken back — the next `zeros` would return bytes two owners think are
  theirs. So the contract is written down instead of smoothed over: *a release invalidates every
  block freed since the process began, not only those freed since the mark.* A program that wants a
  block it freed earlier to survive a release must not release past it. This is the difference
  between the two names, and it is the reason a kernel's request handler ends with a release and
  needs nothing else: the handler owns everything between its mark and its release.
- **A mark under the arena's head is raised, not obeyed.** `arena_release(0)` and any argument below
  `BSS_HEAD` are `cmovb`-ed up to `BSS_HEAD`, because a bump pointer below the head would carve the
  size word of the arena itself. The release is one `cmp` and one `cmovb` more than the allocator's
  own `cmovz`, and the gate counts the `cmovb` in the emitted code rather than trusting the prose.

**Measured.** `karatn --bare --image=flat --base=0x150000000 examples/no-os-mark/src/main.krt out.bin`
writes a 12,864-byte image whose window says `0:88@8BV6P` and whose bump word reads 464. The crate
writes one digit per step: `arena_used()` is 0, then 64 and 160 for two zeroed arrays, `free(x)` does
not move the count, `arena_mark()` is the count before it (160 — a mark allocates nothing), `zeros(16)`
takes it to 320, `arena_release(mark)` puts it back to 160, and the next `zeros(4)` is carved *at the
mark* rather than served from the 64-byte block that was freed before it — byte 6 reads 224, and it
would read 160 if the release had kept the list. A `zeros(24)` then takes the count to 448, the four
words sum to 6 and the twenty-four to 552, and the literal beside the raised bump pointer is still
`racy` at offset 24.

**The expectation was wrong, not the tool.** The first version of the crate's `expected` said byte 7
was `'N'`, because the count at that point had been worked out as 464 — the bump pointer's own
offset, read straight out of `.bss`. The measurement said `'V'`: `arena_used` is the bump pointer
minus the sixteen bytes of head and word, so the count is 448, `448 % 40` is 8, `448 / 40` is 11,
`(8 + 11) * 2` is 38 and `48 + 38` is 86. `'N'` came from measuring the pointer and calling it the
count. The crate, the gate and this paragraph carry 448 and `'V'`; the episode is in `CHANGELOG.md`
because it is the rule "write the expectation before you run the tool" doing its job — here the
expectation was written from arithmetic rather than copied from output, and the arithmetic was what
was wrong.

**Refused, by name, wherever an operating system exists.** `arena_mark` and `arena_release` are the
arena's, so `karat build` refuses `examples/no-os-mark` with `is not a builtin the .c. backend
implements` (exit 3) and `karat run` stops with `unknown function`; `karatc` refuses the crate with
its own sentence, which is how `bootstrap/subset.ps1` records it. `karat check` accepts the names —
the same asymmetry the six instructions and the two arena names already have (`§ 8.95`, `§ 8.96`).

**Two things the gate learned about calling an image, both measured.** Section 9 of
`bootstrap/no-os.ps1` needs a sixth image in a host that has already called five, and two hard
facts came out of trying:

- **A host that has mapped and unmapped an image at a base cannot map a second one at that base.**
  The call ends the process with no window read and no status a test can see. So the mark image is
  built for `0x150000000` — a base no earlier section uses — and it is called by a *child process of
  its own*: `no-os.ps1` has a hidden `-FlatProbe <image>` mode that does exactly one image, writes
  what the window said to `KARAT_FLAT_REPORT`, and ends. The parent asserts the window, the probe
  bytes and the bump pointer from those three lines.
- **A host that has called an image cannot shut down.** `GC.Collect` waits forever, and so does the
  exit itself: a thread of the runspace never reaches a safepoint. The gate therefore ends through
  `TerminateProcess(GetCurrentProcess(), status)` — the same call `ExitProcess` makes, with the
  status the gate means to report and without the wait. The child does the same. Measured: the whole
  gate is 21.5 s and exits 0; the same gate before this change printed its summary and never
  returned, which is how the fact was found.

### 8.100 A task table, and twelve requests that give everything back

`§ 8.99` measured a release at the two moments a checker can see: a mark taken with nothing carved
above the head, and a release that puts the bump pointer back. A scheduler does not ask either of
those in isolation — it asks the same pair once per turn, in a loop, over a table it keeps — and
`examples/no-os-tasks` is the smallest crate that does:

```
totals = zeros(4)        # kept for the whole run: 64 B
seen   = zeros(4)        # kept for the whole run: 64 B
kept   = arena_mark()    # the mark the tables were carved at
3 rounds x 4 tasks:
    mark = arena_mark(); buf = zeros(8 + 4t); fill(buf, t + 2)
    seen[t] = arena_used(); s = sum_of(buf); arena_release(mark)
```

**The arithmetic is in the crate's comment before the tool is asked.** A block is `need + 16` with
`need = (n + 23) & ~15` (`§ 8.96`), so the four requests' blocks are 96, 128, 160 and 192 bytes and
a request's count at its top is the two tables' 128 plus that block — 224, 256, 288 and **320**, the
last task's being the largest. One task's one-round total is `(t + 2) * n * (n - 1) / 2` — 56, 198,
480 and 950 — so three rounds make 168, 594, 1,440 and 2,850, and the four added is 5,052.

**One thing the first run corrected, and it is a property of the language rather than of this
crate.** The window's last byte was going to print `arena_mark()`; the image printed a different
digit than the comment. The mark is *an address* — `base + bump` — so it is 0x160000090 in an image
built for `0x160000000` and 0x400090 in one built for `0x400000`: the same crate, two windows, one of
them meaningless. `arena_used()` is a count and does not move; a mark is a place and does. The crate
therefore prints the **difference** of two marks, `arena_mark() - kept`, which is 0 to the byte at
the end of the run and is what a request handler can reason with. The asymmetry is worth stating
because it is the one place in this section where a number in the window depended on the loader.

**Measured.** `karatn --bare --image=flat --base=0x160000000 examples/no-os-tasks/src/main.krt out.bin`
writes a **12,352-byte** image whose window is **`4H@P2T0F=;`** and whose `.bss` head reads **144**:
16 for the arena's head and word, then the two 64-byte tables. `'4'` is the task count, `'H' '@' 'P'
'2'` the four totals each folded with its own quotient, `'T'` the sum 5,052, `'0'` the largest count
any request reached (320), `'F'` the count after the last release (128 — exactly the tables, nothing
of the twelve requests left), `'='` the first and last totals folded together, and `';'` the mark
difference (0) folded with the count. The image carries the mark's `cmove` and the release's
`cmovb`, one each, which is the pair `§ 8.99` measured one at a time.

**The gate grew a tenth section, a fourth base, and no new machinery.** `bootstrap/no-os.ps1` § 10
compiles the image beside the other two (before any image runs, because a child started after one
has run in this host does not come back), calls it through `-FlatProbe` in a process of its own —
`0x160000000`, the third base in the file, for the same one-base-per-host reason — and checks the
window against the crate's `expected`, the bump pointer at 144, and `cmove`/`cmovb` in the
disassembly. `bootstrap/subset.ps1` gains the row: `karatc` refuses the crate with `a call to
__store8: this unit declares no function of that name` (exit 65), and `karat build` and `karat run`
refuse the arena's names in their own sentences, the same asymmetry the six instructions have
(`§ 8.95`).

**What this is not.** The loop is a call, not a context switch: no register is saved, no stack is
swapped, and a "task" here is a function whose argument says which turn it is. A second
context was what `§ 8.101` would have held, and `§ 8.101` is a number on a console instead: the
context is reserved at `§ 8.103`, and `§ 8.102` is one line of a runtime that was wrong about an image.

### 8.101 A bare image that prints a number

`§ 8.93` gave a bare image `LBL_WSTR`: one `NtWriteFile` for a whole string, with the handle taken
from the PEB's process parameters and the status block the program writes itself. `§ 8.94` wrote a
byte the same way. A number looked like a third case and is not one: **the decimal printer already
writes its whole buffer in one call** — `i2s` fills a LocalAlloc'd block and `LBL_KPUT` hands the
finished string to `LBL_WSTR` — so what a bare number needed was not a new printer but the two
things a bare image lacks: a buffer that is already in the frame (there is no LocalAlloc), and a
write that does not go through the import table.

`emit_bare_write(S, C, off)` is that write, shared by every bare printer: the caller leaves the
handle at `[rbp-off]`, this moves it to `r10`, points the program's status block at the frame's
`[rsp+80]`, stores `rcx`/`rdx`/`r8` as the buffer, the length and the zero, zeroes the two words
`NtWriteFile` reads back, and issues `eax=8; syscall`. `emit_bwbyte` builds a one-byte string object
in the frame and calls `LBL_WSTR` with it, because `write_byte` and a one-digit number are the same
eight-byte message. `emit_kput_i64` and `emit_kbool` take a `bare` flag: the frame grows to the
room the digits and the status block need, and the tail is `emit_bare_write` instead of
`call_iat 1`. `KFIX` is untouched and still refused by name — `{:.N}` lays x87 state and text in one
frame, and no crate has needed it on a machine with no operating system.

`bare_carries` gained `LBL_WBYTE`, `LBL_KPUT` and `LBL_KBOOL`; `bare_why` is down to one row.

`examples/no-os-num` is nine shapes in one program, because a printer is wrong at its edges and
nowhere else: zero, 41, -7, a million, `i64::MAX`, `i64::MIN` spelled `-9223372036854775807 - 1`,
two comparisons, and a 5,050 that only comes out right if a loop runs. Its `expected` is **74 bytes**
and they are the whole claim: `A0\n42\n-7\n1000000\n9223372036854775807\n-9223372036854775808\ntrue\nfalse\n5050\n`
— the leading `A0` with no newline of its own, because `write_byte` is a byte and not a line.

Measured, in five rows in `bootstrap/no-os.ps1`: the image is **8,704 B**, `PE32+`, import
directory `(0, 0)`, the string `kernel32` nowhere in it, `.text` **3,072 B at file offset 1,024**,
and **four `syscall`s in it — three writes and one exit — with no library behind any of them**;
`objdump` finds exactly one `mov $0x2c,%eax`, so exactly one of the four is the redeclared
`NtTerminateProcess`. The evaluator, the binary `karat build` links and this image write the same 74
bytes; `{:.2}` is still refused, exit 65, in the sentence `bare_why` prints.
**A cap that this delivery crossed, and what the cap became.** `tb` — the one-byte writer every
instruction goes through — wrote `C[S[S_CODE]]` into a buffer declared `let C = zeros(1048576)`, and
the comment above it had already recorded the same finding once: v0.54 crossed 512 KB the same way.
This delivery crossed the megabyte. `karatn`'s own source is 579,184 bytes, its `.text` is
**1,054,347 B** — 5,771 past the buffer — and the write landed at `index 1048576` of a 1,048,576-byte
array, which is the trap `bootstrap/agree.ps1`'s ladder reported first and the evaluator repeats verbatim (`error[E-0700]: index 1048576 is out of bounds for length 1048576`). The fix is not a
larger constant, because the same complaint would arrive at the next delivery and because a number
the caller cannot move is a defect: the buffer is now a function of the input — `cap = len(src) * 4
+ 262144` bytes of code and `cap * 2 + 196608` of image, which is 2.2× the measured ratio for this
compiler's own source (1.82 bytes of code per source byte) and 271 KB for `examples/no-os-num`,
inside a bare image's default 1 MiB arena (`§ 8.91`). Measured after: self-compilation writes
**1,105,408 B** (`.text` 1,054,347, `.rdata` 49,413), which is what `12 § 7.3` and the ladder had
been reading as 1,092,608 B.

**A correction this section owes the record.** `§ 8.100`'s note said `§ 8.101` would be the second
context. It is not, because a context needs a stack with a legal code address in it, which needs a
new fixup kind, and because a machine with no console has to be able to print a number before any
of that can be debugged — so the context is `§ 8.103`, and `§ 8.102` is the runtime line that was wrong about an image. The same measurement corrected something
else, twice over. This image **does end itself, with status 0**; the earlier reading that a bare
image "prints and then keeps running" was an artefact of reading its output through a pipe. And the
second artefact was the same one, one layer down: a probe whose entry point declares `fn main() ->
i64` was reported as never exiting, and it too exits — **with the value it returned as the process
status** (41 → 41, 7 → 7, 0 → 0, all measured). `WaitForExit(ms)` over a *redirected* stream answers
false for a process that has already exited, and the gate's own runner believed it; the runner asks
`HasExited` after the timeout now, and the two rows it used to report as `Known` are `Check`s that
assert the status. So a bare entry point's value is the process status, the same convention a hosted
`main` follows, and nothing about it is left open: `00 § Open` is empty.

### 8.102 `bytes(n)` is `n` zero bytes, in all three engines

A gate found it before a user could. `bootstrap/no-os.ps1` § 0a builds one crate under two spellings
of one flag — `--bare`, the name `karatn` prefers, and `--no-os`, the name the Rust backend uses —
and compares the two images byte for byte. In this delivery it failed at byte **2**: three bytes
inside the DOS stub of a PE header, a place this compiler never writes. Two builds of one source,
by one binary, differed there and nowhere else.

The cause was one line of the C runtime. `krt_bytes_new` set the count word and returned:

```c
p = (int64_t*)krt_alloc((size_t)n + 16);
p[0] = n;
return (krt_bytes)p;
```

`01 § 19` says `bytes(n)` is "a buffer of `n` zero bytes", and two of the three engines honoured
that: the evaluator answers `vec![0u8; n]`, and `karatn`'s own arena zeroes the payload in
`LBL_BYTES` — with the comment saying why, because the arena hands the same bytes out again
(`§ 8.97` had learned this on the other side first). The C backend did not, and the direct backend
was zero only because `VirtualAlloc` with `MEM_COMMIT` promises zeroed pages: right by the
operating system's word, not by its own.

Nothing showed while the buffer stayed small. `build()` allocates the image in
`bytes(cap * 2 + 196608)` (§ 8.101), and at 5.35 MB `krt_alloc` satisfied the request from a freed
block that had held the 579 KB source this compiler had just parsed — so the first bytes of the
image buffer were the middle of the source text. At the old 1 MiB size the same request was met
from freshly committed pages, which are zero, which is why the defect is older than the delivery
that caught it.

The fix is the missing line, in both copies of the runtime: `cgen.rs` for `karat build`, and
`bootstrap/karatc/krt_runtime.h`, which is the same text regenerated with
`karat build --emit-runtime` (**2,398 lines, 92,011 B**), because the C that `karatc` writes
`#include`s it. `native.rs` gains a sentence and no instruction: a buffer that came from
`VirtualAlloc` is zero because the loader says so, and the comment says so.

Measured after it: `karatn --bare` over `examples/no-os`, run twice, writes the same **10,752
bytes**; `--bare` and `--no-os` are one image again; and `karatn`'s own image is still **1,105,408
B**, because the arena's first fit is unchanged — the difference is that its header is now what the
writer wrote.

What the gate is, then, is a property rather than an alias: **an image is a function of its
source**. That is worth asserting on its own, so it is its own row now — "the same source built
twice is the same image, byte for byte" — beside the alias row that caught it.

### 8.103 A second context: a stack of its own, and one instruction that changes stacks

`§ 8.100` gave a bare image a task table, and the table can start a function, wait for it and read
its answer — but every one of those twelve requests runs to completion on one stack, so a program
that wants to keep two lines of work *in flight* has nothing to switch to. This section is the
smallest machine that makes that possible, and it is the first thing in this repository that
switches stacks at all.

**Two names, and they are the whole language surface.** They exist only in a bare image; a hosted
image refuses them with one sentence, because an operating system can make a stack without help.

| name | shape | cost |
|---|---|---|
| `__ctx_new(entry, words, arg, parent)` | a one-element `[i64]` whose element 0 is the new stack's initial `rsp` | one arena block, `words * 8` bytes |
| `__ctx_switch(from, to)` | stores this stack's `rsp` into `from[0]`, loads `to[0]` into `rsp` | six pushes, six pops, a `ret` — no frame, no `call` |

and the function a context runs has a fixed signature, `(arg: i64, me: [i64], parent: [i64]) -> i64`:
its own argument, the handle it lives in (so it can pass itself on), and the handle it came from.
A context's `return` is its process's end — there is no supervisor to return to and this delivery
does not invent one; the value is the status, the convention a bare entry point already follows
(`§ 8.101`).

**The frame the switch leaves, word by word.** `__ctx_new` builds it at the top of its block,
16-byte aligned:

| offset | word | why |
|---|---|---|
| +0 | `r15` = `parent` | the handle this context switches back to |
| +8 | `r14` = the handle itself | so the entry can pass `me` to the next switch |
| +16 | `r13` = `entry` | the trampoline's `call` target |
| +24 | `r12` = `arg` | the entry's first parameter |
| +32 | `rbp` = 0 | the entry's frame base: a backtrace ends here, as it does at a thread's first frame |
| +40 | `rbx` = 0 | the last callee-saved register |
| +48 | `LBL_CTX_ENTER` | the address the fresh stack returns *into* |

and `__ctx_switch` is symmetric: `push rbx, rbp, r12, r13, r14, r15` on the way out, `pop r15, r14,
r13, r12, rbp, rbx` and `ret` on the way in. Six registers and an `rsp` are a context, because
those six are what the ABI promises a callee keeps. Two things are **not** saved, and both are
named assumptions rather than oversights: the x87/SSE control state and `MXCSR` (no crate has put
floating-point state in a context yet, and `KFIX` is the only thing in this backend that touches
x87 at all), and there is no guard page under the new stack (a context that overflows runs into
the arena's blocks — the arena's behaviour, not the stack's).

**The trampoline.** `LBL_CTX_ENTER` is fifteen instructions: it sets `rbp` to the fresh `rsp`, drops `rsp` to
the 16-byte boundary, moves the three frame words into the three argument registers (`rcx ← r12`,
`rdx ← r14`, `r8 ← r15`), `call rax` with `rax ← r13`, and then ends the process:

```
mov rcx, -1        ; 48 C7 C1 FF FF FF FF   the pseudo-handle that means "this process"
mov rdx, rax       ; the entry's return value is the status
mov r10, rcx
mov eax, 44        ; NtTerminateProcess
syscall
ud2
```

`-1` and not `0`, and that is the one measurement this section owes the record. `§ 8.70`'s epilogue
passes handle `0` and calls it "the calling process". On this box the kernel answers
`STATUS_INVALID_HANDLE` for it: **`0` is not a handle**, the syscall returns, and the `leave; ret`
two bytes below it is what has always ended a bare image — the last thread returning is what ends
a process, which is the rule `§ 8.70` named for the other direction. That is also why a bare
image's status has always been `main`'s value (`§ 8.101`): the status arrives through `rax` at
thread exit, not through `NtTerminateProcess`. A trampoline has no `leave` to take, and a `ret`
into `0` is a `ud2` and `0xC000001D`, so its exit has to be one that works — `-1` is a real
pseudo-handle, and this image ends with **status 3** through it, measured. The hosted form of the
same image keeps handle `0`, because `bootstrap/no-os.ps1` maps images and *calls* them, and a `-1`
there would tear down the harness instead of returning to it; the two protocols are the reason
`§ 8.90`'s patch exists, now stated as what they are.

**Nothing is paid for by crates that do not ask.** A second context is not part of every image:
`names_ctx(src)` looks for the two names in the source *before* `emit_runtime`, and the three
routines are emitted only when one of them is there (`S[S_CTX]`). Measured: `examples/no-os` is
still **10,752 B** and `examples/no-os-num` still **8,704 B** — the sizes v1.22 wrote — while the
crate that asks is **9,216 B**.

**Two bugs, and both were the same mistake in two places.** `mov rax, r13` was assembled
`tb(76); tb(139); …` — `0x8B` with `ModRM.reg = 5` *loads* `r13`, so the bytes said `mov r13, rax`,
the opposite of the comment above them; the trampoline `call`ed a garbage address and the image
died with `0xC0000005`, and with `tb(137)` (`0x89`) one switch works. And `operand_is_str` decided
a name was a string *before* asking whether a local had that name, so a parameter spelled `arg` —
a name every Karat program is entitled to use — was printed as a *string*, so `{}` dereferenced the
value `4` and the image died with an access violation instead of printing it. Both are fixed; the crate keeps its parameter
spelled `arg` on purpose, as a nail for the second one.

**Measured, and every row of it is in `bootstrap/no-os.ps1` § 12** (eighteen rows; the gate reports
**369 ok / 0 known / 0 fail**). `examples/no-os-ctx` compiles with `karatn --bare` to **9,216 B**, a
`PE32+` whose import directory is `(0, 0)` and whose bytes never contain the string `kernel32`; run
as a process it writes **34 bytes** — `r0 0\nw0 40\nr1 5\nw1 41\nr2 10\nw2 42\n` — equal to its
`expected`, with an empty stderr, and exits **3**. `objdump` counts **five** `syscall`s (three write
routines, the entry epilogue, the trampoline), **two** `mov $0x2c,%eax`, **one** `call *%rax`,
**one** `mov $0xffffffffffffffff,%rcx`, and **two** absolute code addresses inside `.text` (the
trampoline and `worker`, both written at link time by `FIX_ABSL`). The other two engines refuse the
crate and say so in one line each:

```
$ karat run examples/no-os-ctx
error: runtime: `worker` is a function; call it with `()`
$ karat build examples/no-os-ctx
error[E-0001]: `c` backend: `__ctx_switch` is not a builtin the `c` backend implements
```

and `karatn` without `--bare` refuses in its own words, exit 65: ``karatn: `__ctx_switch` builds a
stack of its own, and this image has an operating system that can make one (12 § 8.103)``.

`karatn` grew by them: source **596,648 B / 16,462 lines / 350 functions**, the `karat build` binary
**875,280 B** (`arithmetic: 202 op(s) proved in range, 1475 check(s) kept · index: 0 proved, 1059
kept, 448 assumed`), `karat native` **879,616 B / 845,696 B of x86-64 / 769 strings**, and its own
image **1,131,008 B**.

**What this is not yet, named.** No preemption: a context switches when it says so, and nothing
takes a stack away from a running one. No switch from an interrupt, no TLS, no thread-local
anything, no nested contexts beyond the chain a program builds itself, no supervisor (a context
that returns ends the process, so a program that wants scheduling has to be its own scheduler and
never return), no floating-point state, no guard page. The first two are what an operating system
needs and what this delivery does not have: they need a timer and an interrupt table, and that is
the next delivery's problem, not this one's.

**Corrected at v1.24 (`8.104`).** Four claims above were true of this delivery and are not true of
the tree now. The handle is **three elements**, not one: element 1 is the parent and element 2 is
whether the context has finished, which is what `__ctx_exit` writes and what a parent reads as
`a[2]`. `__ctx_switch` grew a guard, so a switch into a finished context or into a block whose
stack has never been saved ends the process with status 72 instead of `ret`ing into nothing; that
adds the refusal's `syscall` and its two immediates to the counts below, so `examples/no-os-ctx`'s
image now carries **six** `syscall`s, **three** `mov $0x2c,%eax` and **two**
`mov $0xffffffffffffffff,%rcx`, while its **34 bytes** and its status **3** are unchanged.
`examples/no-os-ctx`'s root is `zeros(3)`, because a root that a context hands control back to is
switched *into* as well. And "no nested contexts beyond the chain a program builds itself" was a
sentence this delivery could write only because nothing exercised the chain: `examples/no-os-super`
runs root → mid → leaf, and it works. "A context that returns ends the process" is still true;
`__ctx_exit` is the other ending, written down in `8.104`. And "the next delivery's problem" above
was the wrong promise: v1.24 spent itself on the ending and not on the timer, so a timer and an
interrupt table are still the item `8.104` leaves behind.

### 8.104 A context that finishes: `__ctx_exit`, a state word, and the two blocks a switch may not resume

`8.103` gave a bare image a stack of its own and the one instruction that changes stacks, and it
left one hole *named* rather than hidden: a context function that **returns** ends the process,
because there was no supervisor to hand its value back to. That is right for a demo whose last
line is the answer, and wrong for a scheduler — a task that finishes must not stop the machine.
This delivery fills the hole from the other side: the context says it is done, and control goes
back to whoever made it.

**One name, and one word the program can read.** `__ctx_exit(me)` takes the handle a context was
handed — the second argument of every context function (`8.103`) — so a context that made children
passes its own to a child and a child's exit comes back to it. The handle is **three elements**
now:

| element | written by | means |
|---|---|---|
| `[0]` | `__ctx_switch` on the way out, `__ctx_exit` on the way out | the stack pointer a later switch loads |
| `[1]` | `__ctx_new` | the parent this context hands control back to |
| `[2]` | `__ctx_exit` | `0` while the context is live, `1` once it has finished |

Elements 1 and 2 are ordinary array reads, so a program checks what it scheduled: `a[2]` after a
handoff is the fact "this finished", which is exactly what `examples/no-os-super` prints. A root
that a context hands control back to is switched *into* as well, so a root is `zeros(3)` and not
`zeros(1)` — that is why `examples/no-os-ctx` changed its root to three elements in the same
delivery, and why its **34 bytes** and its status **3** did not change.

**The routine, in the image.** `__ctx_exit` is 23 instructions and **60 bytes** —
`0x140001884`–`0x1400018bf` in `examples/no-os-super`'s image — with no frame of its own, because
a frame would be written on the stack it is about to hand over. Its four steps are the four words
that make an ending different from a return:

```asm
140001884:  push %rbx ; push %rbp ; push %r12 ; push %r13 ; push %r14 ; push %r15
14000188e:  mov    0x10(%rcx),%rdx    ; element 1: the parent
140001892:  test   %rdx,%rdx
140001895:  je     0x1400018c0        ; a root has no parent: refuse, below
14000189b:  mov    $0x1,%eax
1400018a0:  mov    %rax,0x18(%rcx)     ; element 2: this context is done
1400018a4:  mov    %rcx,%rax ; add $0x8,%rax ; mov %rsp,(%rax)   ; where it stopped
1400018ae:  mov    0x8(%rdx),%rax ; mov %rax,%rsp               ; the parent's stack
1400018b5:  pop %r15 ; pop %r14 ; pop %r13 ; pop %r12 ; pop %rbp ; pop %rbx
1400018bf:  ret                        ; into the parent's own switch
```

The six pushes are never popped by this routine — there is no context left to pop them for. They
stay at the top of the block the arena carved, and the parent's six pops take the parent's own
words out of the parent's own stack. Nothing frees the finished block: a supervisor would, and
there is none, so a program that makes a context per task and finishes each one leaks its stack
block. That is written here rather than hidden; the arena has `free` (`8.94`) and mark/release
(`8.99`), so a supervisor the language does not have yet could hand it back.

**Why the parent comes out of the handle and not out of a register.** `r14` holds the handle and
`r15` the parent when the trampoline calls a context (`8.103`), but a *function body* is free to
use both: callee-saved is a promise to the caller, not to the callee's own arithmetic. So the
parent is read from element 1, and the cost is one load.

**Two blocks a switch may not resume, and status 72.** `__ctx_switch` grew a guard before it loads
a stack pointer, because `ret` into nothing is the failure mode of every hand-written scheduler:

```asm
140001825:  mov %rcx,%rax ; add $0x8,%rax ; mov %rsp,(%rax)    ; save this context
14000182f:  mov 0x18(%rdx),%rax ; cmp $0x0,%rax
140001837:  jne 0x1400018c0                                     ; element 2 says done
14000183d:  mov 0x8(%rdx),%rax ; test %rax,%rax
140001844:  je  0x1400018c0                                     ; never suspended
```

Either word being wrong — a finished context (`[2] == 1`) or a block whose stack has never been
saved (`[0] == 0`, which is what a root that has not yet switched away from looks like) — ends the
process with **status 72 and no output**, reached by the same block a parent-less `__ctx_exit`
reaches. No words, because neither routine has a frame to assemble a sentence in: the same reason
a store past the end of an array exits 70 with nothing on either stream (`8.11`). 72 rather than
70, so a test can tell a switch handed an impossible block from an index that was out of bounds.

**Nesting works, and the crate proves it.** `examples/no-os-super` makes `mid` from the root and
`mid` makes `leaf` from itself, so `leaf`'s exit returns into a context that is *itself suspended
inside a switch it made*. Five lines come out, and the process ends with `main`'s **7**:

```
root spawns mid state 0        element 2 is 0 while a context is live
mid 7 spawns leaf state 0      arg is 7, and arg + 100 is what leaf is handed
leaf 107 running state 0       a third stack, and its own state word is still 0
mid sees leaf state 1          leaf exited; the code that made it reads the fact
root sees mid state 1          and mid exited the same way, into the root
```

**Measured.** `karatn --bare examples/no-os-super/src/main.krt` writes **9,728 B**: a `PE32+` whose
import directory is `(0, 0)` and whose bytes never contain `kernel32`. Run as a process it writes
**119 bytes**, equal to its `expected` (five lines, each with its newline), with an empty stderr,
and exits **7** — `main`'s value, reached after both children had handed control back rather than
inside one. `objdump` counts **six** `syscall`s (three writes, the entry epilogue, the trampoline,
the refusal), **three** `mov $0x2c,%eax`, **two** `mov $0xffffffffffffffff,%rcx`, **one** store into
`0x18(%rcx)`, **one** load out of `0x10(%rcx)` and **one** `call *%rax`. The other two engines
refuse the crate in one line each:

```
$ karat run examples/no-os-super
error: runtime: `mid` is a function; call it with `()`
$ karat build examples/no-os-super
error[E-0001]: `c` backend: `__ctx_exit` is not a builtin the `c` backend implements
```

and `karatn` without `--bare` says ``karatn: `__ctx_exit` builds a stack of its own, and this image
has an operating system that can make one (12 § 8.103)``, exit 65 and no image on disk. `karatc` refuses the crate the
way it refuses the other bare builtins, exit 65 and no C: ``karatc: a call to `__ctx_exit`: this
unit declares no function of that name (12 § 8.13)``.

**The refusals, measured rather than described.** Three programs are written in
`bootstrap/no-os.ps1` § 13, one for each refusal a hand-off can reach: a
second switch into a context that has finished (`[2] == 1`), an `__ctx_exit` on a root with no
parent (`[1] == 0`), and a switch into a `zeros(3)` nothing has ever been saved into (`[0] == 0`).
All three end with **status 72**, **zero bytes on stdout** and **zero on stderr** — measured as
exit codes and sizes, not read off the source.

**Nothing is paid for by crates that do not ask.** `names_ctx` scans for a **third** name now
(`__ctx_exit`, ten bytes) beside `__ctx_new` and `__ctx_switch`, and the two new routines are
emitted only when `S[S_CTX]` is set: `examples/no-os` is still **10,752 B** and `examples/no-os-num`
still **8,704 B**, the sizes v1.22 wrote. `LBL_FIRST` moved 242 → 244 for `LBL_CTX_EXIT` and
`LBL_CTX_BAD`, and `bare_carries` names both, so a call to either is a call a bare image is allowed
to make.

**One bug worth recording, because it was an encoding that read as a comment.** `mov qword
[rcx+24], 1` was written as `48 C7 41 18 01` — `C7 /0` takes a **sign-extended imm32**, there is no
imm8 form of `mov r/m64` — so the decoder swallowed the next instruction (`48 8b c1`, `mov rax,
rcx`) as its immediate: the state word became `0xffffffffc18b4801` and `add rax, 8` ran on garbage.
The crate printed `mid sees leaf state -1047836671`, and that number *is* the encoding; the fix is
two instructions, `mov $0x1,%eax; mov %rax,0x18(%rcx)`. A store of a small constant to memory is
two instructions in this emitter, and the reason this was caught is that the routine was read back
with `objdump` instead of trusted to its comment.

**`karatn` grew by it**: source **603,578 B / 16,620 lines / 353 functions / 167 goals**, the
`karat build` binary **881,892 B**, `karat native` **887,808 B / 853,923 B of x86-64 / 770 strings**,
and its own image **1,141,248 B**. The freestanding gate reports **394 ok / 0 known / 0 fail**
(25 rows more than v1.23's 369).

**What this is still not.** No preemption — a switch happens when a context says so — no
interrupt-driven switch, no supervisor that frees a finished context's stack, no TLS, no x87/SSE
control-word save and no guard page: `8.103`'s list stands. This delivery removes exactly one entry
from it. "A context that returns ends the process" is still true; a program now chooses between
the two endings, and the choice is written in the source.

### 8.105 A run queue, a quantum, and the two instructions ring 3 may not execute

`8.104` gave a context an ending that is not the end of the process, and a single hand-off does not
use it: a program that switches once and never again is a demo. This delivery is the scheduler that
does use it — three contexts, a queue walked in a fixed order, and a **quantum** after which a task
hands the machine back and is resumed at the instruction it stopped on — and the other half of the
delivery is a measurement rather than a feature: what a ring-3 process may *not* do, read off the
machine instead of asserted in a comment.

**The queue, and how a turn is decided.** `examples/no-os-slice` makes three contexts with
`__ctx_new`, keeps their handles in three locals, and walks them in creation order `ROUNDS` times.
A turn goes to a context whose state word is still `0`:

```
if a[2] == 0 { __ctx_switch(root, a); switches = switches + 1; }
```

That is the one guard a scheduler needs and the reason `8.104`'s state word exists: a finished
context is a block `__ctx_switch` refuses with status 72, so a queue that hands it a turn is asking
for the refusal. The last round of the run proves the guard works: nothing is switched into, the
counts do not move, and the line is still printed — `round 4 state 1 1 1`.

**The quantum is a budget of work, and that is a measured limit rather than a preference.** A slice
is `SLICE` units of a 40-turn loop; a task takes `TURNS` slices and exits on the last one instead of
switching. A slice that ended on `rdtsc` would end at a different instruction on every machine, and
this crate's output is compared byte for byte by the gate, so time cannot be the scheduler's
decision here — the clock is the *witness* instead: each task reads it once at its entry and once at
its exit, and prints `clock 1` when the difference was positive. Three tasks, three `clock 1`s, and
no program can fold that away, because the work is four slices of eight units and a unit is a
40-turn loop.

**What the image is.** **10,752 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the bytes,
**187 bytes** on stdout equal to its `expected` — ten lines, each with its newline — an empty
stderr, and exit **12**, which is the number of switches `main` counted: three tasks, four slices
each. `objdump` counts **six** `syscall`s — three writes and three exits, exactly as `8.103` and
`8.104`), **three** `mov $0x2c,%eax`, **two** `mov $0xffffffffffffffff,%rcx`, **one** `call *%rax`
(the trampoline every fresh context is entered through), and **two** `rdtsc`s.

The ten lines are worked out in the crate before the tool is asked, and the arithmetic is the
scheduler's own:

```
round 0 state 0 0 0     each task took its first slice and handed the machine back
round 1 state 0 0 0     and its second
round 2 state 0 0 0     and its third
task 1 sum 78400 clock 1    the fourth slice is the last, so the task exits instead of
task 2 sum 78560 clock 1    switching; element 2 of its handle reads 1 by the time the round's
task 3 sum 78720 clock 1    line is printed, and the sum is the work it did in four slices
round 3 state 1 1 1
round 4 state 1 1 1     the queue is walked again and nothing is switched into
switches 12
```

**A handle is three elements, and a scheduler that wants a fourth is out of bounds.** The first
draft of this crate kept its slice count, its work count and its cycles in `me[3]`, `me[4]` and
`me[6]`, because a `[i64]` that `__ctx_new` returns is an array and arrays have whatever length they
were made with. They do not: `__ctx_new` makes `zeros(3)` and writes elements 0, 1 and 2 (`8.104`),
so the first store to `me[3]` was an index off the end, and the index check turned it into a `ud2`
fault — **status 0xC000001D**, `STATUS_ILLEGAL_INSTRUCTION`, with nothing on either stream. The
counters are locals now, and the crate carries the fact in its comment because the next program that
schedules will want the same mistake: a handle has room for what the routines put in it, not for
what the program would put there.

**Ring 3, measured.** `8.95` has said since v1.18 that a bare image "could be called at ring 0" and
"must never be called at ring 3: the first `cli` would end the process" — and the gate disassembled
those five instructions rather than running them, so the sentence had no number behind it. The
number is **0xC0000096**, `STATUS_PRIVILEGED_INSTRUCTION`, and it is the same for all three of the
kernel's own instructions:

| program | image | when run as a process |
|---|---|---|
| `fn main() -> i64 { cli(); 0 }` | 7,168 B, no import table | status **0xC0000096**, nothing on either stream |
| `fn main() -> i64 { hlt(); 0 }` | 7,168 B, no import table | status **0xC0000096** |
| `fn main() -> i64 { sti(); 0 }` | 7,168 B, no import table | status **0xC0000096** |

The encoding is right — section 9 of the gate proves the bytes `FA`, `F4` and `FB` — the image
imports nothing, and the instruction faults because CPL is 3. That is the ring boundary in the
machine's own words, and it is the sentence a reader of `8.95` needed: not "would end the process"
but "ends it with 0xC0000096, on the first instruction, with nothing on either stream".

**What a preemptive slice would need.** A slice that ends on a timer's interrupt needs four things
this layer does not have, and none of them is a limit of the language:

- an **interrupt table** — `lidt` is a ring-0 instruction, so the table cannot be installed from a
  process, and an image that executed `lidt` would fault exactly as the three above do;
- a **timer** — programming the PIT or the local APIC is port I/O or MMIO at an address a process is
  not given, which is the same ring boundary `8.95` measured for `outb`/`inb`;
- a **planner** — a switch taken from an interrupt handler needs the interrupted context's frame
  saved in a shape a later `iretq` can resume, which is a kernel's own object and not a coroutine's;
- **ring 3 to return to** — a TSS, a stack per privilege level, and the `iretq` that carries the
  frame back down.

So the freestanding milestone (`03 § 2`) is unchanged and now measured from both sides: the
instructions exist in the encoder and are refused by the machine at CPL 3, and the scheduler this
delivery builds is the part of a kernel that a process *can* have — a run queue, a quantum, and a
switch that saves six registers and a stack pointer.

**On the gate, in rows.** `bootstrap/no-os.ps1` reports **426 ok / 0 known / 0 fail** — the 394 of
v1.24 plus **32** for the two sections this delivery adds: its fourteenth builds and runs the three
one-instruction programs and asserts each status and each empty stream, and its fifteenth builds
this crate, reads its ten lines byte for byte against `expected`, counts six mnemonics in the image
and asserts the four refusals above (`karat run`, `karat build`, `karatn` without `--bare`, and
`karatc`, which writes no C). A row that exists because an earlier document asserted something is
the row worth having; the 32 are that kind.
**What this is not.** No preemption and no timer. No priority, no fairness measurement beyond the
queue's order (each task gets one turn per walk, which is round-robin by construction and not by
measurement), no sleeping, no blocking on anything. No supervisor: a finished task's stack block is
still leaked (`8.104`), and a queue that drops a handle without freeing its block leaks one arena
block per task. No interrupt-driven switch, no TLS, no floating-point state, no guard page. Three
of those four lists are `8.104`'s and this delivery does not shorten them; it shortens the list of
things *nobody had measured* by one — the ring boundary — and it makes the one next item a
measurement instead of a promise.

## 9. Every core, and the device when there is one



`karat build` used to spend one core no matter what the machine had. Four names fix that, and
they are part of the language surface the backend lowers rather than a library:

`00 § AI compute` is why this section exists and `03 § 5.1` is the ladder it is the first two
rungs of: the four calls below are what is *measured*, and the NPU and TPU rungs above them are
design until a gate runs them on hardware this machine has.

| call | meaning |
|---|---|
| `cores() -> i64` | what the host reports — never a constant (`AGENTS.md` rule 10) |
| `par_run(lo, hi, chunks, work) -> i64` | `work` over the `chunks` pieces of `[lo, hi)`, summed |
| `gpu_run(lo, hi, chunks, work) -> i64` | the same, as OpenCL work-items, CPU fallback on any failure |
| `gpu_device() -> str` | the device the loader picked, or `none (…)` |

All four are lowered by `karatc` as well as by `karat build`, with one named difference: `karatc`
does not translate a kernel to OpenCL, so its `gpu_run` passes an empty program and the runtime's
fallback runs the chunks on every core — the same sum, a different engine (`12 § 8.47`).

`work` is a **path**, not a value: the language has no first-class functions the device could
carry, so `par_run(0, n, 512, work)` names a function of this crate, resolved at compile time on
both sides. It must take `(chunk_lo, chunk_hi)` and return `i64`.

`chunks` is the caller's number, deliberately. The split is `lo + (hi - lo) * i / chunks` in
128-bit arithmetic, computed by the *same* expression in the interpreter, in the thread runtime
and on the host side of the GPU dispatch, so the decomposition is a property of the program and
not of the machine it ran on. That is what makes the three columns below comparable numbers
instead of three different experiments — and what lets `karat run` and the compiled binary agree
byte for byte on a crate that uses all of it.

**`par_run`.** `krt_par_run` takes `min(cores, chunks)` threads, gives each a contiguous run of
chunks, and adds the results as `u64` (so the sum is a defined wrapping sum, not C's undefined
signed overflow) before returning it as `i64`. `CreateThread` on Windows, `pthread_create`
elsewhere. No atomics, no shared accumulator, no false sharing: each thread owns its slice.

**`gpu_run`.** `opencl_program()` translates the chunk function — and every function it reaches,
transitively — with the same emitter, in `dev` mode: plain operators (the device has no checks
and no runtime), `long` instead of `long long` (OpenCL C has no `long long`), and one
`__kernel` wrapper that maps work-item `g` to `bounds[2g], bounds[2g+1]`. A kernel that recurses
is refused by name, because OpenCL has no recursion; a kernel that calls `println`, allocates or
reads the clock is refused by name too. The runtime `dlopen`s `OpenCL.dll`, picks a device in the
order **GPU → ACCELERATOR → CPU**, builds the program, uploads the pre-computed bounds, launches
one work-item per chunk, and reads the results back. The kernel takes the chunk count and walks
`g, g + stride, …` up to it, so one launch covers any chunk count: if the device refuses the full
width, the runtime retries once with a grid sized to `CL_DEVICE_MAX_WORK_ITEM_SIZES` and the stride
finishes the rest — the hardware's limit is honoured, not duplicated as a constant, and the answer
is the same either way because the bounds were computed on the host. Every failure path — no
library, no device, a rejected build, a failed launch — releases what was created and falls back to
`krt_par_run`: the device is an accelerator, not a prerequisite, and a program that can run on the
CPU never fails because a driver was missing. `KARAT_OCL_LOG=1` prints the device compiler's own
build log, because silent fallback is the right behaviour and the wrong diagnosis.

**Measured** — `examples/accel`, 200,000,000 elements of `mix(i) = ((x*1103515245 + 12345) &
2147483647)` three times over, `chunks = 4096`, nine runs, medians:

| engine | time | vs one core |
|---|---|---|
| `seq` — one core, one loop | 236 ms | 1× |
| `seq` with `--native` (`-O3 -march=native`) | 227 ms | 1× — the loop is a dependency chain, so there is nothing to vectorise |
| `par_run` — 12 threads | 47 ms | 5.0× |
| `gpu_run` — RTX 3060 Laptop, 4096 work-items | 3 ms | **~79×** |

All three print the same 18-digit sum, checked by the program itself and again by the fourth
gate, which rebuilds every accepted crate under `-ftrapv` and diffs the interpreter against the
binary. The 5.0× on twelve threads is not a threading defect: this body is three *dependent*
64-bit multiplies, so each thread is latency-bound and the six physical cores cannot be
hyper-threaded into twelve times one. Raising `chunks` past `cores` barely moves the number
(96 chunks: 49 ms, 16,384 chunks: 46 ms), which is the signature of a latency-bound body rather
than of a scheduling problem. The GPU is where the dependency chain stops mattering —
3,840 lanes at 4 bytes of state each, and 3 ms is 16× the twelve-thread number. Change the body
to a division (a Lehmer sequence, which § 2 lowers to a 64-bit divide) and the ratio collapses to
1×, because a GPU divides 64-bit integers an order of magnitude slower than it multiplies them;
that is a property of the workload, and a language cannot promise it away.

**The measurement box.** § 5's numbers come from the 4-thread dev box of `AGENTS.md`; these come
from the laptop this backend was developed on — i7-10750H (6 cores / 12 threads), RTX 3060 Laptop
via the NVIDIA OpenCL runtime, Intel UHD Graphics also present. `cores()` reports 12, the loader
picks the discrete GPU.

**What is claimed, and what is not.**

- *CPU.* Every core the host reports is used by `par_run`, and `--native` lets the C compiler
  vectorise where the loop allows it. `--native` is not the default: `-march=native` produces a
  binary for *this* CPU, and a default that only runs on the machine that built it is not a
  default. No SIMD is emitted by `cgen.rs` itself; the vector units are the C compiler's, reached
  by emitting C it can vectorise.
- *GPU.* The dispatch, the kernel translation and the fallback are real and measured above. The
  device values are **not** proved and **not** checked — `12 § 8`'s interval analysis runs on the
  host program, and the device program is emitted unchecked because OpenCL has no trap to emit.
  A kernel whose arithmetic overflows on the device returns a wrong number silently; the
  language's answer is that `req`/`ens` are the obligation, not a runtime check (`03 § 5`).
- *NPU.* **There is no NPU on this box, so nothing here is measured on one.** What exists is the
  place it would appear: a device that a driver exposes as `CL_DEVICE_TYPE_ACCELERATOR` is picked
  by the loader's second tier and would then run exactly this kernel path. Claiming more than
  that — a vendor runtime, a graph compiler, a quantised path — would be claiming an
  implementation that does not exist.

Two defects were caught while building this, both of the kind that would have shipped silently:
the device emitter first wrote `2147483647LL`, which OpenCL C rejects (it has no `long long`), and
the fallback-trap helper was undeclared in the device program. Either one made `clBuildProgram`
fail, and a failed build is a *fallback*, so the program printed the right answer, on the CPU,
while reporting the GPU's name. `KARAT_OCL_LOG=1` exists because of that hour: the fastest wrong
answer this backend can give is a correct answer from the wrong engine.

**The image path since v1.00.** `karatn` writes no `krt_par_run` — an image has no library — but
since v1.00 its `par_run` is this shape in emitted code: `min(cores(), chunks)` threads, each with
a contiguous run of chunks, each with its own slice and a handle the parent joins on, and the sum
taken afterwards rather than under a lock (`§ 8.79`). Measured on the same laptop by the crate's
own clock, 64,000,000 elements in 4096 chunks: `seq` 750 ms, `par_run` 141 ms, `gpu_run` 750 ms —
5.3× against the table's 5.0×, which is the same latency-bound body and the same six physical
cores, so the two rows are comparable rather than two different experiments. `gpu_run` in an
image is still the serial loop: there is no `OpenCL.dll` to `LoadLibrary`, no kernel to translate
and no device to pick, and `gpu_device()` says `none (karatn)` rather than naming one.

**The evaluator path since v1.04.** `karat run` was the last engine still spending one core on
`par_run`: the same answer by construction, and no parallelism at all, which made "every engine
lowers the same four calls" true of the answer and false of the machine. The interpreter now does
what the image and the runtime do — `min(cores(), chunks)` threads, each running a fresh `Interp`
over the crate's own `Arc<Program>`. The program is immutable, so sharing it is the only lock-free
way to hand a worker a stack; each worker gets its own globals and its own crate constants, which
is why `prelude()` runs *inside* each thread rather than once before the spawn (a version that
skipped it made `examples/compute` say `error: runtime: undefined name GRID_W`), and why a worker's
globals are its own — a value one leaves there is not visible to the parent. A worker **may** print:
each `println` locks `std::io::stdout()` for its own line, so no two lines splice into one, but the
order of lines across workers is the scheduler's, which is why a chunk whose output must appear in
order cannot be the one that prints it. A
`thread_local! IN_WORKER` makes a `par_run` reached inside a worker sequential: there is no
scheduler to nest into, and a pool that spawns pools multiplies threads by threads. Chunk
decomposition, the wrapping `u64` sum and the caller's `chunks` are the same expressions as above
in this section, so the arithmetic is the program's and not the machine's. Measured by
`examples/parallel` — a crate that runs the range sequentially and then through `par_run` and
prints both sums and both clocks — `n = 1,000,000` in `cores()` chunks: `seq` 2999997 in 136 ms,
`par_run` 2999997 in 31 ms, 4.4×. The ratio moves with the machine — a second run on this box
while six gates were compiling gave 39 ms, 3.5× — which is why `bootstrap/subset.ps1` asserts that
the two sums agree and that a factor of two is beaten, on the run it just made, rather than a
constant written down here. The compiled binary of the same crate prints the same two sums with
1 ms and 2 ms: at a million iterations the thread spawns cost more than the work, which is a
property of the size of the job and not of the lowering, so that row is deliberately **not**
asserted — a ratio that flips sign below a million elements is a measurement of the job, not a
defect in the engine.
## 10. Speed: the requirements, not the wish list

`00 § AI compute` says which workloads decide whether this language is worth writing: the ones
that spend every cycle the processor has, on every processor it has. A compiler whose output is
ten times slower than a C compiler's on a loop of `* + / %` cannot make that claim, whatever its
type system says. So the direct backend's speed is not an aesthetic preference here; it is a
target with numbers attached, and this section is the target statement.

Two rules govern everything below.

**A number is a measurement, never an estimate.** Every claim in this section names the machine,
the benchmark, the run count and the statistic (minimum of N). A figure that cannot be
reproduced by `pwsh tests/bench.ps1` does not belong in a document, and the review log records
each figure that was withdrawn for failing this rule (`07 § Pass 54`).

**An optimization that changes behaviour is a bug, not a speed-up.** The three-way agreement
(`tests/native.ps1`: interpreter == machine code == written-down expectation), the trap
messages and exit statuses, and the agreement between the C route and the direct route are
invariants of the compiler. No requirement in this section may be met by weakening one of them,
and a pass that cannot show both a timing change and an unchanged gate report is not a pass.

### 8.106 An interrupt table a process can build, and the two instructions it cannot use

`8.105` closed on the four things a preemptive slice would need and the first of them was an
interrupt table, with the sentence "`lidt` is a ring-0 instruction, so the table cannot be installed
from a process, and an image that executed `lidt` would fault exactly as the three above do". That
sentence was an assertion: the gate had disassembled `hlt`, `cli` and `sti` and *run* them, and
`lidt` was in neither half. This delivery lowers two more instructions and measures both at ring 3,
one instruction to a program — and the measurement came back with a result the sentence did not
predict.

**Two names, three bytes, one field of difference.** `lidt` and `sidt` are the same instruction with
a different `/r` field: `0F 01 /3` loads the interrupt descriptor table register and `0F 01 /1`
stores it. The operand is the address of a ten-byte descriptor — a two-byte limit and an eight-byte
base — and the address is in `rax`, base register and no displacement, because a bare image has no
second register to spare for a temporary (`8.88` is the same stance `__store8` takes). Both answer a
unit:

| instruction | emitted bytes | `objdump -d` | where |
|---|---|---|---|
| `lidt(addr)` | `0F 01 18` | `lidt [rax]` | `machine_name`, bare images only |
| `sidt(addr)` | `0F 01 08` | `sidt [rax]` | `machine_name`, bare images only |

`machine_name` reads the name off the source the same way it reads `hlt`, `cli`, `sti`, `outb`,
`inb` and `rdtsc` — the six of `8.95` are eight now — and `fail_os` refuses both of them with an
operating system present: ``karatn: `sidt` is a machine instruction, and this image has an operating
system (12 § 8.95)``, exit 65, no image written. A process that wants one of these has exactly one
alternative: `--bare` writes an image, and then it faults when it runs.

**Which half of the wall is the wall, measured.** Two programs, one instruction each, `--bare`,
7,168 B each, import directory `(0, 0)`, run as processes:

| program | image | status | what it means |
|---|---|---|---|
| `fn main() -> i64 { lidt(4096); 0 }` | 7,168 B | **0xC0000096** `STATUS_PRIVILEGED_INSTRUCTION` | installing a table is a ring-0 act |
| `fn main() -> i64 { sidt(4096); 0 }` | 7,168 B | **0xC0000005** `STATUS_ACCESS_VIOLATION` | the instruction *ran* and its store faulted |

The second row is the finding. `0xC0000096` would have said "ring 3 may not execute `sidt`"; the
status the machine actually gave says the instruction executed and the *write* to address 4,096
failed, because that page is the first page of the address space, reserved by the loader and never
mapped. A machine that enforces UMIP (User-Mode Instruction Prevention) faults the instruction
instead, and this one does not: **a ring-3 process may read the interrupt descriptor table it may not
replace.** The lesson is `8.95`'s one delivery later — a sentence about what ring 3 may not do is
worth exactly what its status code is worth, and the status code is not infrequently a different
number from the one the sentence implies.

**The crate is the table.** `examples/no-os-idt` builds one and reads the other: 256 vectors of
sixteen bytes is `zeros(512)` — two words per gate — so `len(table)` is 512, `len(table) / 2` is
256 gates and `len(table) * 8 - 1` is the limit an `lidt` would be given, **4,095**. The numbers are
computed from the array rather than written as literals, and the three lines the crate prints are
the claim:

```
gates 256 bytes 4096
limit 4095
sidt at 4096
```

**8,192 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the bytes, **45 bytes** on stdout
equal to its `expected`, an empty stderr, and status **0xC0000005** — the fourth line, `sidt
returned`, is never printed, which is the measurement: the process ended at the store. `objdump`
finds one `0f 01 08` and nothing else, and the same 8,192 bytes come out of both compilers in this
tree, byte for byte (`karatn` and `karatn` built by the C route), which is the fixpoint's own rule
applied to a new instruction.

**Four engines, four refusals, and this is the widest spread in the tree.** The crate is evidence
that each engine says *in its own words* what it will not do:

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-idt` | 0 | `1 file(s)  1 fn  0 goal(s)  0 error(s)  0 warning(s)` |
| `karat build examples/no-os-idt` | 3 | ``error[E-0001]: `c` backend: `sidt` is not a builtin the `c` backend implements`` |
| `karat run examples/no-os-idt` | — | prints the three lines, then ``error: runtime: unknown function `sidt` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `sidt` is a machine instruction, and this image has an operating system (12 § 8.95)`` |
| `karatc src` | 65 | ``karatc: a call to `sidt`: this unit declares no function of that name (12 § 8.13)`` |

The evaluator printing the crate's three lines before refusing is not a defect and is not a
deviation: the prints come before the instruction in the source, and `karat run` executes in order.
What it does mean is that `examples/no-os-idt` has no line in `8.8`'s parity table — the crate is
bare-image work, like the seven crates before it, and `bootstrap/subset.ps1` lists it among the
refused with that sentence beside its name.

**What this buys and what it does not.** The table is a *process's* object now: it can be built
byte for byte, sized, and handed to the instruction that would install it, and the last step fails in
a way that names the boundary instead of hiding it. Three things a kernel still needs are not here
and are not near: a **gate** written into the table (a selector, a type word and a handler
descriptor — a shape the language can build with `__store8` and the addresses of code, and nothing in
this layer reached it when that sentence was written; `8.107` is the delivery that does), a **timer**
to make the interrupt arrive (`8.105` lists the ports), and `iretq` to
return from it — the reverse of a switch this layer already performs, and the one instruction whose
operand is a stack frame the compiler does not model. `8.106` is the first delivery in this section
whose subject is a *table* rather than an instruction, and the next one that wants to install it
will have to be ring 0.
### 8.107 A gate in the table, built out of the crate's own buffer

`8.106` closed with the three things a kernel still needs, and the first was "a **gate** written into
the table (a selector, a type word and a handler descriptor — a shape the language can build with
`__store8` and the addresses of code, and nothing in this layer reached it)". The shape was right.
The sentence beside it, in that crate's own header — that the address had to be a literal "because an
image has no way to name one of its own buffers" — was wrong: an image has had that way since `8.68`.
`__bptr(b)` answers the first payload byte of a block (`mov rax, [rax]; add rax, 8`) and, unlike
`__store8`, it carries no bare-image gate. A process could always point at its own array. This
delivery writes a gate into one, and the first line it prints is the proof that the address is that
array's.

**Identity before the gate.** `let probe = zeros(1); let pbase = __bptr(probe); probe[0] =
0x00088E0000000010;` and then eight `__load8(pbase + i)`:

```
probe bytes 16 0 0 0 0 142 8 0
```

Sixteen, one forty-two, eight — the little-endian bytes of the constant, read back through an
address the program computed rather than one a literal spelled. An address that named anywhere
else, the loader's first page or a stale frame, cannot return those bytes, so every `__store8`
after this line writes into a block this crate owns. The constant was chosen for exactly that: its
eight bytes are distinguishable one at a time, so a wrong base fails at the second byte and not at
the last.

**The sixteen bytes.** Gate 0 of a 256-entry table is a selector, a type word and a sixty-four-bit
offset, and the crate writes it in the order the hardware reads it:

| bytes | what | where it comes from |
|---|---|---|
| 0–1 | the handler's bits 0–15 | `__caddr(handler) % 256`, `/ 256 % 256` |
| 2–3 | the code selector, `0x0008` | `const SEL: i64 = 8` |
| 4 | IST and the low five type bits, zero | `0` |
| 5 | `0x8E` — present, DPL 0, 64-bit interrupt gate | `const GATE: i64 = 142` |
| 6–7 | the handler's bits 16–31 | `/ 65536 % 256`, `/ 16777216 % 256` |
| 8–9 | the handler's bits 32–63 | `/ 4294967296 % 256`, `/ 1099511627776 % 256` |
| 10–15 | reserved | `0` |

The offset is a live code address: `handler` is a function in the crate and `__caddr` is the
builtin that answers its address (`8.96`), so the descriptor points at an instruction that exists
rather than at a number that would do. The table is `zeros(512)` — 512 words, 4,096 bytes — and the
size is computed from the array (`len(table) * 8`, not a literal), so the limit the crate prints is
the limit `lidt` would be given: **4,095** over 256 gates.

**Read back, field by field.** Every store is followed by a `__load8` and a comparison against the
value that was written: the eight offset bytes in three pieces, the selector word, the type word,
and the six reserved bytes in two groups. Five booleans, printed:

```
table 512 words 4096 bytes
gate 0 16 bytes
selector 8
type 142
offset ok true
selector ok true
type ok true
reserved ok true
limit 4095
lidt now
```

`type 142` is `0x8E` in decimal because the printer this image carries writes `i64`; a hexadecimal
slot would be a second feature measured in the same version. The reserved bytes are checked apart
from the offset's high half on purpose: `off_hi` would still be true if bytes 10 and 11 were
non-zero, and a gate with a dirty reserved field is a table a processor rejects.

**The measurement.** The image is **13,824 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in
the bytes; it prints **176 B** of stdout equal to its `expected`, writes **nothing** to stderr, and
ends with status **0xC0000096** — `STATUS_PRIVILEGED_INSTRUCTION`. The last line, `lidt returned`,
is never printed. `objdump` finds exactly one `0f 01 18` (`lidt [rax]`), no `0f 01 08` (`sidt`), and
the sixteen bytes arriving as sixteen one-byte stores — `mov BYTE PTR [rcx], dl` (`88 11`) — which
is the `__store8` lowering of `8.88`, not a `memcpy`. Both compilers in this tree write the same
13,824 bytes, byte for byte.

`8.106` ran `lidt` on an empty image and got `0xC0000096`, and the honest reading was that the
status might have been about the address. It was not. The address is mapped, the bytes are the
bytes, the limit is right — and the answer is the same. **An interrupt table is a process's object
to build and a kernel's to install, and those two halves are now separately visible.**

**The refusal comes one name earlier than the instruction, and that is the second finding.** Four
engines, and not one of them refuses `lidt`:

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-gate` | 0 | `1 crate(s), 1 file(s): 0 error(s), 0 warning(s)` |
| `karat build examples/no-os-gate` | 3 | ``error[E-0001]: `c` backend: cannot infer the type of `__bptr()` `` |
| `karat run examples/no-os-gate` | 1 | ``error: runtime: unknown function `__bptr` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `__store8` writes to an address, and this image has an operating system (12 § 8.88)`` |
| `karatc src` | 65 | ``karatc: line 57: cannot type this `let` (at `;`)`` |

Row four is the one to read twice. The hosted refusal is about the function that takes an
*address*, not about `lidt`: `__bptr` returns one and `__store8` writes through one, and the name
it prints is whichever of those the lowering meets first, so this gate asserts the sentence and
not the builtin. The boundary is a property of the address, one name before the instruction — and
`8.106`'s crate, which passed `lidt` a literal, got a refusal that named `lidt` because nothing
else in it touched one. `karatc`'s row is a type error on the `let` that would hold the address,
then one error for each builtin name, exit 65, no C written; `bootstrap/subset.ps1` lists it among
the refused with that sentence beside its name.

**What this buys and what it does not.** A process can build a complete, legal interrupt gate —
selector, type, live handler address, zeroed reserved field — read every byte of it back, and size
the table it sits in. What it cannot do is install it: `lidt` is ring 0, and the status is the one
`8.105` and `8.106` recorded for `hlt`, `cli`, `sti` and `lidt`. Three things remain, in the order
they are needed: a **timer** to make the interrupt arrive (`8.105` lists the ports), `iretq` to
return from it, and ring 0 to install a table at all. What this delivery changes is the register of
evidence: before it, "the table is not installed" and "the table is not buildable" produced the
same number, and now they do not.
### 8.108 `iretq` on a frame the crate writes: five words, and the one instruction that moves the stack

`8.107` closed with three things a kernel still needs, and the second was "`iretq` to return from
it — the reverse of a switch this layer already performs, and the one instruction whose operand is
a stack frame the compiler does not model". This delivery is that instruction. It is one byte of
opcode behind a `REX.W` prefix, and it is the first instruction in this section whose effect is not
a status code but a *stack pointer*: everything before it either printed, faulted, or was read back
with `objdump`. `iretq` pops, restarts execution somewhere else, and lets the program that was
running come back.

**What it does.** In 64-bit mode `iretq` takes five words off the stack it is executing on — `RIP`,
`CS`, `RFLAGS`, `RSP`, `SS`, in that order — and continues at the `RIP` and on the `RSP` those
words name. With a `CS` that names ring 3 it is not a privilege transition at all, which makes it
exactly what a saved context needs: a jump to a chosen address on a chosen stack, and the only
instruction in the language that *changes the stack pointer with its operand*. One operand-less
name, one lowering, and the same stance the other nine machine instructions take:

| instruction | emitted bytes | `objdump -d` | where |
|---|---|---|---|
| `iretq()` | `48 CF` | `iretq` | `machine_name`, bare images only |

`CF` is the opcode; the `48` is `REX.W`, and in 64-bit mode it is what selects the five-word form
over the three-word 32-bit one, so the two bytes are one instruction and neither is decoration.
`machine_name` reads the name the way it reads `hlt`, `cli`, `sti`, `outb`, `inb`, `rdtsc`, `lidt`
and `sidt` — the nine of `8.95`, `8.106` and this section — and `fail_machine` refuses it with an
operating system present: ``karatn: `iretq` is a machine instruction, and this image has an
operating system (12 § 8.95)``, exit 65, no image written.

**The missing piece was a stack.** A frame is data, and `8.107` proved a process can build data in
its own buffer; what a crate could not do before this delivery is *reach an instruction with an
`rsp` it chose*. `__ctx_switch` (`8.88`) is that door: it saves `rbx`, `rbp` and `r12`–`r15` on the
real stack, stores `rsp` into the outgoing handle, loads the stack pointer out of the incoming
handle's word 0, pops six words and one return address from it, and returns — so a function entered
through a handle runs on a stack inside the crate's own block. Everything after that is arithmetic
the crate can do in plain Karat:

- the switch's return address is popped from `h0 + 48`, so the entered function starts with
  `rsp = h0 + 56`;
- its prologue is `push rbp; mov rbp, rsp; and rsp, -16; sub rsp, 1024` (`8.89`'s frame), so with
  `h0` 16-byte aligned the `and` moves nothing and the body's `rsp` is exactly `h0 - 976`;
- five words written at `h0 - 976` are therefore the frame `iretq` will pop.

The crate writes them with the array store it already has, and prints the two word indices it
wrote to before the switch, so the numbers are checked before the instruction rather than inferred
from a status afterwards:

```
h0 sixteen 0
ret word 1029
frame word 901
rip ok true
cs 51
ss 43
flags 2
rsp ok true
switch now
hop
landed
fin
```

`cs 51` is `0x33` and `ss 43` is `0x2B`: the selectors this machine reads in `CS` and `SS` at ring
3, and the frame must name them again or the `iretq` faults loading a selector of the wrong ring.
`flags 2` is `RFLAGS` bit 1 and nothing else — interrupts off, no direction flag — because bit 1
zero is `#GP` on the instruction itself. `rsp ok true` is the crate's own next stack: `sa + 12288`,
3 kB inside the top of a 16,384-byte block, which leaves room above the frame for `landed`'s
prologue and below it for the block's floor. `ret word 1029` is where the switch's return address
goes and `frame word 901` is where the frame goes; the difference between those two numbers and
the naive `1030`/`902` is the whole arithmetic of this delivery.

**One word, and it is not a hardware subtlety.** `__bptr` answers a block's first *payload* byte,
and the payload starts 8 bytes past a 64-byte-aligned header, so `sa` is 8 modulo 16. Taking
`h0 = sa + 8192` therefore puts `h0` at 8 modulo 16, `and rsp, -16` moves the frame one word down,
and the five words `iretq` pops are one word off: `RIP` from the switch's last saved register,
`CS` from whatever follows. The status is `0xC0000005` and the fault is *at the instruction* —
`gdb` prints `0x14000198f iretq` with `rsp 0x140005c50`, which is `h0 + 40 - 1024` and not
`h0 - 976`, and `x/8gx $rsp-8` shows the frame's words sitting one slot low. The crate takes
`h0 = sa + 8184`, which is 16-byte aligned for the same reason `sa` is not, and prints
`h0 sixteen 0`. This is the shape `8.106` taught: a fault is a measurement, and the measurement
distinguishes "the instruction is illegal" from "the frame is one word off" — the first would be
`0xC0000096`, and the second is what a wrong base produces.

**The measurement.** `examples/no-os-iret` builds to **10,752 B**, `PE32+`, import directory
`(0, 0)`, no `kernel32` in the bytes. It prints **112 B** of stdout equal to its `expected`, writes
nothing to stderr, and ends with status **0xC0000096** — the `hlt` in `fin`, which is 1,024 bytes
above the frame the machine popped. Two lines are absent from the transcript and their absence is
the claim: `hop returned` and `switch returned` are never printed, so `iretq` did not fall through
and the switch did not come back — control left `hop` through the frame and arrived in `landed`.
`objdump` finds exactly one `48 CF` and reads it back as one `iretq`, in the one function that
names it. Both compilers in this tree write the same 10,752 bytes, byte for byte, which is the
fixpoint's rule applied to an instruction whose effect is a stack.

**The one-instruction probe, and a second status.** `fn main() -> i64 { iretq(); 0 }`, `--bare`,
**7,168 B**, import directory `(0, 0)`, run as a process: **0xC0000005**, nothing on either stream.
That is not `0xC0000096`, and the difference is the delivery's own lesson twice over. `iretq`
*executed*; what faulted was the frame it found on the stack it inherited, whose `CS` word is not a
selector, so the fault is a `#GP` raised during the pop. `8.106` learned the same thing from `sidt`
from the other side: an instruction a ring-3 process may execute, faulting on its operand, is a
different fact from an instruction a ring-3 process may not execute at all, and only the status
code tells them apart.

**Refusals, five engines.** `iretq` is a name a bare image carries and a hosted program does not,
and each engine says so in its own words:

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-iret` | 0 | `checked 1 crate(s), 1 file(s): 0 error(s), 0 warning(s)` |
| `karat build examples/no-os-iret` | 3 | ``error[E-0001]: `c` backend: `hlt` is not a builtin the `c` backend implements`` |
| `karat native examples/no-os-iret --no-os` | 3 | ``error[E-0001]: direct backend: `print` needs an operating system, and `--no-os` builds an image with none (docs/12 § 8.88)`` |
| `karat run examples/no-os-iret` | 1 | ``error: runtime: unknown function `__bptr` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `hlt` is a machine instruction, and this image has an operating system (12 § 8.95)`` |
| `karatc src` | 65 | ``karatc: a call to `hlt`: this unit declares no function of that name (12 § 8.13)`` |

Every row names a word *before* `iretq`, and that is `8.107`'s finding repeating: the crate needs
`hlt` to end, `print` to speak, `__bptr` to own an address and `__caddr` to name code, and each
engine refuses at the first of those it meets. The one-instruction probe is where `iretq` itself is
refused, in two engines that can read it:

| command | exit | what it says |
|---|---|---|
| `karatn probe.krt out.exe` (no `--bare`) | 65 | ``karatn: `iretq` is a machine instruction, and this image has an operating system (12 § 8.95)`` |
| `karatc probe.krt` | 65 | ``karatc: a call to `iretq`: this unit declares no function of that name (12 § 8.13)``, then `1 error(s) — no C written` |

`bootstrap/no-os.ps1` §18 holds all of it: the crate's bytes, the transcript, both statuses, the
`objdump` byte, the two builds agreeing, and the refusals in the engines' own sentences —
**497 rows, 0 failures**. `bootstrap/subset.ps1` lists `examples/no-os-iret` among the refused, one
crate more than `8.107` left it.

**What this buys and what it does not.** A ring-3 image can now end a context and reach an
instruction with a stack of its own making: `__ctx_switch` picks the stack, the crate writes the
frame, and `iretq` hands control to a second compiled function on that stack, which runs to its own
epilogue and returns again. That is the whole loop a task switch needs except the part that
belongs to ring 0. What is still missing, in the order it is needed: a **return to ring 0** — an
`iretq` whose `CS` names ring 0 needs a TSS with a ring-0 stack behind it, which is the kernel's
object and not a crate's; a **timer** to make an interrupt arrive (`8.105` lists the ports); and a
**table installed** (`8.106`, `8.107`, both ending at `0xC0000096`). This delivery moves the
boundary by one instruction: before it, `iretq` was the instruction the compiler did not model and
the crate could not feed; after it, the frame is a crate's array, the stack is a crate's block,
and the only thing left on the wrong side of the wall is the privilege level itself.

### 8.109 `lgdt` on a table the crate lays out: ten descriptors, and a privilege decided before the operand

`8.108` closed with the first thing a ring change still needs: "a **return to ring 0** — an `iretq`
whose `CS` names ring 0 needs a TSS with a ring-0 stack behind it, which is the kernel's object and
not a crate's". A TSS is reached through the global descriptor table, and the global descriptor
table is loaded by one instruction: this delivery is that instruction, `lgdt`, and a crate that
builds the table it would load — ten descriptors, a ring-3 code and data segment written at exactly
the indices this process is running on, and a sixteen-byte TSS descriptor whose base is an address
the crate computed.

**What it does.** `lgdt` reads one operand, the address of a ten-byte descriptor — a two-byte limit
and an eight-byte linear base — and would point `GDTR` at it. The household is `0F 01`: one opcode
byte, one ModRM byte, and the ModRM's `reg` field decides which register the instruction names.

| instruction | ModRM `/n` | emitted bytes | `objdump -d -M intel` | where |
|---|---|---|---|---|
| `sidt(ptr)` | `/1` | `0F 01 08` | `sidt [rax]` | `machine_name`, bare images only (`8.106`) |
| `lgdt(ptr)` | `/2` | `0F 01 10` | `lgdt [rax]` | `machine_name`, bare images only |
| `lidt(ptr)` | `/3` | `0F 01 18` | `lidt [rax]` | `machine_name`, bare images only (`8.107`) |

Three instructions, three nibbles of one byte: `08`, `10` and `18` differ only in the `reg` field of
the ModRM byte. The lowering says so: `tb 15; tb 1` writes `0F 01` once, and then one `tb` per name
writes the ModRM (`24` = `0x18` for `lidt`, `16` = `0x10` for `lgdt`, `8` for `sidt`) — the family
is one code path with a number at the end, which is what a family is. `machine_name` reads ten
names now (the eight of `8.95` and `8.106`, `iretq` of `8.108`, and this one), and `fail_machine`
refuses each with an operating system present: ```karatn: `lgdt` is a machine instruction, and this
image has an operating system (12 § 8.95)```, exit 65, no image written.

**The table is data.** That is the whole finding, and it has a shape. `CS` at ring 3 is `0x33` and
`SS` is `0x2B` — `8.108` read both out of a real `iretq` frame rather than assuming them — and a
selector is an index times eight, so `0x33` names descriptor 6 and `0x2B` descriptor 5. A table a
kernel would keep therefore has its ring-3 code segment at 6 and its ring-3 data segment at 5, its
ring-0 pair at 1 and 2, and the TSS at the two slots a sixteen-byte descriptor needs. The crate
writes that layout into one block:

```
gdt words 10
gdt bytes 80
limit 79
code 255 255 0 0 0 154 175 0
data 255 255 0 0 0 146 207 0
udata 255 255 0 0 0 242 207 0
ucode 255 255 0 0 0 250 175 0
tss limit 103
tss type 137
tss base ok true
gdtr limit 79
gdtr base ok true
lgdt now
```

`154` is `0x9A` and `175` is `0xAF` — present, ring 0, code, readable, granularity and long mode —
so `0x00AF9A000000FFFF` at index 1 is a 64-bit code segment with a 4 kB-granular limit and base 0.
`146`/`207` is `0x92`/`0xCF` at index 2: the data segment. `250` at index 6's byte 5 is `0xFA`:
the same code segment with `DPL = 3`, which is what makes descriptor 6 selectable as `0x33` — the
one this process is already running on. `242` at 5 is `0xF2`, the ring-3 data segment that `0x2B`
names. `137` at the TSS descriptor's byte 5 is `0x89`: present, type 9, a 64-bit available TSS.

`limit 79` is `len(g) * 8 - 1` over eighty bytes and not a literal: a limit is one less than the
table, and a table that grew a descriptor would move it. `tss limit 103` is one less than the
104-byte structure the descriptor points at. `tss base ok true` and `gdtr base ok true` are the two
addresses — the TSS the crate allocated and the table it just built — reassembled from the bytes
they were written as, halves summed apart, and compared with what `__bptr` answered. Eight bytes of
the TSS descriptor and eight of the GDTR operand are not constants but addresses, `__store8` writes
them one byte at a time, and a byte that landed in the wrong half would make one of those `true`s a
`false`. That is `8.107`'s habit — check the bytes before naming the instruction — applied to the
one descriptor in the table a process can name but cannot use.

**The measurement.** `examples/no-os-gdt` builds to **17,920 B**, `PE32+`, import directory
`(0, 0)`, the string `kernel32` nowhere in it. It prints **238 B** of stdout equal to its
`expected`, writes nothing to stderr, and ends with status **0xC0000096** — `#GP`, the privilege.
`lgdt returned` is absent from the transcript, and its absence is the claim: the instruction did not
fall through. `objdump -d -M intel` finds exactly one `0F 01 10` and reads it back as one
`lgdt [rax]`, and no `0F 01 18` and no `0F 01 08`: one register is loaded in this image and it is the
global one. Both compilers in this tree — the one built through `c` and the one built natively —
write the same 17,920 bytes, byte for byte.

**The probe, and the finding `8.108` could not make.** `fn main() -> i64 { lgdt(0); 0 }`, `--bare`,
is **7,168 B**, import directory `(0, 0)`, and it ends with status **0xC0000096**, nothing on either
stream. Address zero is not mapped, and the status is not `0xC0000005`: the instruction *never read
the operand*. `8.108`'s probe, the same shape with `iretq`, answered `0xC0000005` — the instruction
executed and faulted on the frame it found. Two probes, two statuses, and the difference is the wall:
`iretq` is an instruction a ring-3 process may execute, so its faults are about its operand; `lgdt`
is not, so its fault is decided before the operand exists. `8.106` learned the same distinction
from `sidt` in the other direction — an instruction that *is* permitted, read from a process, and
answered with real bytes.

**Refusals, six engines.** `lgdt` is a name a bare image carries and a hosted program does not, and
each engine says so in its own words:

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-gdt` | 0 | `checked 1 crate(s), 1 file(s): 0 error(s), 0 warning(s)` |
| `karat build examples/no-os-gdt` | 3 | ``error[E-0001]: `c` backend: cannot infer the type of `__bptr()` `` |
| `karat native examples/no-os-gdt --no-os` | 3 | ``error[E-0001]: direct backend: `zeros` needs an operating system, and `--no-os` builds an image with none (docs/12 § 8.88)`` |
| `karat run examples/no-os-gdt` | 1 | ``error: runtime: unknown function `__bptr` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `lgdt` is a machine instruction, and this image has an operating system (12 § 8.95)`` |
| `karatc src` | 65 | ``line 54: cannot type this `let' (at `;')``, 86 errors in all, the last of them a call to `lgdt`, `8,080 B` of half-built C on stdout |

The first four rows are the same boundary `8.107` and `8.108` measured, one name further along:
the crate needs `zeros` to own a block, `__bptr` to name it, `__store8` to fill it and `lgdt` to
try to load it, and each engine refuses at the first of those it cannot represent. `karat native
--no-os` stops at `zeros` here, where `8.108`'s crate stopped at `print`: a crate's first word is
where its engine stops, and the word is in the refusal. `karatc` counts every name it cannot type
(86 errors, exit 65), and `lgdt` is the last of them — the instruction is refused after the crate
around it, which is the right order for a reader debugging downward.

`bootstrap/no-os.ps1` §19 holds it all: the crate's bytes, its transcript, the status, the three
ModRM bytes that must be present and the two that must be absent, the two builds agreeing, the
probe, and the six refusals in the engines' own sentences — **525 rows, 0 failures** (497 before
this delivery). `bootstrap/subset.ps1` lists `examples/no-os-gdt` among the refused: **24** crates
now, one more than `8.108` left it.

**What this buys and what it does not.** A ring-3 image can now build, byte for byte, the table a
kernel keeps — the one whose descriptors the live `CS` and `SS` already name — and it can say why it
cannot use it. What is still missing, in the order it is needed: a **table installed** (`lgdt` at
ring 0, which is the permission this delivery measured the absence of); a **TSS loaded**, which is
`ltr` with selector `0x10` and a ring switch behind it — the descriptor is data, its `RSP0` field is
a kernel stack, and neither exists in a crate; a **timer** to make an interrupt arrive (`8.105`
lists the ports); and an **interrupt table installed** (`8.106`, `8.107`, all ending at `0xC0000096`).
Before this delivery, the table was a kernel's object a crate could describe; after it, the table is
a block the crate writes, every field of it is read back, the selectors in it are the ones the
machine is already using, and what is left on the wrong side of the wall is not the table — it is the
one instruction that would make it live.

### 8.110 A vector that shrinks: `pop`, `clear`, and a decision about the empty one

`push` was one direction. A vector could grow, and the growth was paid for by withdrawing the length
fact it invalidated (`§ 8.21`): the analysis had proved `a[i]` safe against a length, `push` changes
that length, so the fact goes and the next read is kept as a check. This delivery closes the other
direction, and the interesting part is not the two functions — it is the question `07 R114-02`
recorded as open: **what does `pop` answer on an empty vector?**

Three answers were possible and all three were defensible: `0`, on the argument that a `pop` is
total; an empty string or a zero of the element type, on the argument that a container returns
"nothing" of its own type; or a **trap**, on the argument that `pop` is not a query at all. The third
one is what shipped, because it is the only one that is already written down: `pop` on a vector of
length `n` is the read at `n - 1`, i.e. `a[i]` with `i = -1`, and `a[i]` is the obligation `§ 8.7`
defines. A trap therefore costs no new code, no new diagnostic and no new status — it is the
existing sentence with the two numbers that actually apply:

```
error[E-0700]: index -1 is out of bounds for length 0
```

status 70, in both engines. The alternative was worse than it looks: `byte_at` is the one read the
language makes *total* (`01 § 19`, and it is total because a scanner must not check before reading),
so a total `pop` would have put a total read beside a checked read in the same language and made
"which reads are questions" a matter of the method's name. `pop` is a read, so it is checked.

The two methods, in the runtime:

```c
static const void* krt_arr_pop(krt_arr* a, int64_t esz);   /* n -= 1, answer the last element */
static void krt_arr_clear(krt_arr* a);                    /* n = 0, capacity untouched */
```

`krt_arr_pop` answers a pointer into the buffer, not a copy: the element is still there after the
length drops, so the dereference is a read of live memory, and the emitter casts it to the element
type and copies it out. `krt_arr_clear` writes one word. Capacity stays, which is what makes
`clear` then `push` one allocation and not two — `examples/vec` prints the digit that shows it.

In the emitter (`cgen.rs`, `fn method`) both are intercepted **before any method dispatch**, because
both need the receiver's *place* rather than its value — the same reason `push` is handled as a
statement (`§ 8.21`) — and both revoke the length fact for a plain-path receiver (`arrlen.remove`,
`env` to `TOP`): a length that went *down* is a length no earlier proof covers either. `ty_of`
answers the element type for `pop` and `()` for `clear`, which is the one array method whose type
cannot be named without the receiver's.

Measured, on the crate a reader can open (`examples/vec`, 111 lines including its 29-line header):

| engine | what it does |
|---|---|
| `karat check` | exit 0, 1 crate / 1 file, 0 error, 0 warning |
| `karat run` | 16 lines, exit 0 — the digits are in the crate's header comment |
| `karat build` | exit 0, a 270,989 B `vec.exe` (82,095 B of C), `index: 0 proved, 5 kept, 5 assumed` |
| its binary | the same 16 lines, byte for byte, exit 0 |
| `karat native` | exit 3: ``direct backend: the method `pop` is not in the direct subset yet (docs/12 § 8.8)`` |
| `karatc` | exit 65, 20 errors, first line ``line 39: a method karatc does not lower (at `}`)``, 5,154 B of half-built C |

The `--empty` path is the trap, in both engines: `karat run examples/vec -- --empty` and the binary
run with `--empty` each print `len 0`, then `error[E-0700]: index -1 is out of bounds for length 0`,
and each exits 70. One difference is worth writing down rather than smoothing over: the evaluator
writes a formatted line whole, while the image writes the literal before the slot, so the image has
already put `top ` on stdout when the trap fires. It is the same fact `§ 8.93` records about
`println!` in a bare image — output is a sequence of writes, not lines — and the gate asserts the
sentence and the status, not the partial line.

`tests/proofs.ps1` holds both halves: `vec-clear` (shrink, then grow, both engines agreeing) and
`pop-empty` (through the same `New-Index-Case` helper the index traps use, so E-0700, status 70 and a
`krt_arr_pop` in the emitted code are asserted together). The audit is now **22 crates, 133
comparisons, 0 failures**; `bootstrap/subset.ps1` lists `examples/vec` among the refused, **25** crates
now; and the emitted runtime moved `bootstrap/karatc/krt_runtime.h` from 92,011 to 92,892 B, which
`bootstrap/selfhost.ps1` checks byte for byte before it checks anything else.

**What this buys and what it does not.** A program can now push, pop and empty the same vector in
both reference engines, with one rule for "what does it answer when there is nothing to answer with".
The middle of the vector — `insert` and `remove`, which `00 § Path`'s rung A named as the remaining
work — is `12 § 8.112`, one version later; what rung A still cannot say is done is `karat native`,
whose subset has no method on a growable array at all (`§ 8.8`).

### 8.111 One statement, two orders: where an argument's side effects run

The crate above found a second defect, and it is the more serious of the two, because nothing about
it crashes. `println!("{} {}", v.len(), v.pop())` is one statement with two halves, one reading the
length and one changing it. The interpreter evaluates left to right, as written: `len 4`, then
`pop 16`. The image printed

```
len 3 top 16
```

— the length the vector had *after* the pop. Both numbers are numbers a program could produce, so no
crash, no assertion, no difference in status: two answers to one program, and the side that was
wrong was the compiled one.

The mechanism is the emitter's own convenience. Anything with side effects in expression position —
a call, a `rand`, a `pop` — is emitted as a *statement* pushed onto `pre`, and `pre` is flushed
**above the enclosing statement**, because the C expression being built cannot contain a statement.
So the mutation ran before the whole `printf` line, including before the argument that read what it
was about to change. C's argument evaluation order is unspecified, but that is not the problem here:
by the time the C was evaluated, the mutation had already happened.

Three fixes, one per shape the defect took, all of them in `cgen.rs`:

- **Format slots** (`macro_call_slots`): a slot's own statements are spliced into the print list
  *at the slot's position* — so the text before it is written before it — and the slot's value is
  read into a temp at that point. This is what makes `println!("{} {}", v.len(), v.pop())` two
  ordered reads rather than one expression.
- **Call and method arguments** (`args_ordered`): the index into `pre` is recorded before each
  argument; after all of them are rendered, the arguments are walked backwards and any argument that
  a *later* one rendered statements under is captured into `T arg_N = <value>;` inserted at the
  point where its own statements ended. Backwards, so the insert positions stay valid; skipped for a
  value that is already an address (`&(x)`, `&tmp`) or a dereference, because copying a pointer into
  a temp of the pointee's type is a C error, not a fix.
- **Binary operators** (`binary`): if the right operand emitted statements, the left operand's value
  is captured into `T lhs_N = <left>;` inserted at the mark taken before the right operand was
  rendered — after the left's own statements, before the right's.

`&&` and `||` are deliberately left alone, and the reason is measured rather than assumed: both
engines evaluate the right operand eagerly (a probe whose right operand prints, guarded by a false
left one, prints from `karat run` and from the image alike), so there is no short-circuit to
preserve and the plain `(l && r)` the emitter writes is the semantics both engines have.

The gates that would have caught it, and now do: `vec-order-slot`, `vec-order-args`
(`mix(v.len(), v.pop())`) and `vec-order-binop` (`v.len() * 10 + v.pop()`) in `tests/proofs.ps1`,
each built twice (`-ftrapv` included) and compared against the interpreter — and `examples/vec`'s
own first four lines, which is the same statement in a file a reader can open. The cost is one temp
per argument whose read a later argument's statements would otherwise overtake; the emitted C for
`examples/vec` carries that cost in the form of `slot_N` temps beside the `pop_N` ones the method
itself declares, in a program that prints sixteen lines.

### 8.112 A vector that edits in the middle: `insert`, `remove`, and the copy before the shift

`push` writes at `n`, `pop` reads at `n - 1`, `clear` writes the length word — all three touch an
end of the buffer, which is why none of them has to move anything. The middle is different, and the
difference is the whole of this section: an element that goes in or comes out at index `i` moves
every element from `i` on by one slot, and a *move* of elements the compiler does not know the width
of is a runtime question, not an emitter question.

Two methods, one per direction, and both are statements in the language because both change the
length (`11 § 4`):

```
a.insert(i, x);      // 0 <= i <= n; i == n is an append
let g = a.remove(i); // 0 <= i < n; answers the element that was at i
```

The bounds are one index obligation with two different upper ends, so they are checked the same way
`a[i]` is: `i < 0`, or `i > n` for an insert and `i >= n` for a remove, is the sentence `§ 8.7`
already writes, with the numbers that actually apply and status 70 — no new code, no new diagnostic:

```
error[E-0700]: index 3 is out of bounds for length 3
```

That sentence is what `examples/vec -- --bad` prints from both engines for `b.insert(99, 5)`, and it
is the same sentence `examples/index` prints for its one kept check, because it is the same
obligation. An insert at `len` is not an error and does not get a second path: it goes through the
same `memmove` with zero elements to move.

The two runtime functions:

```c
static void krt_arr_insert(krt_arr* a, int64_t i, const void* src, int64_t esz);
static void krt_arr_remove(krt_arr* a, int64_t i, void* out, int64_t esz);
```

`insert` grows the buffer when it is full — through the same `krt_arr_grow` that `push` uses, which
is why the growth rule has one home rather than two (`§ 8.21`) — then moves the tail up with
`memmove` and writes the element into the hole. `remove` copies the element *into the caller's slot
first*, then moves the tail down, then drops the length. That order is not a style choice: after the
shift, slot `i` holds its neighbour, so a read taken afterwards answers the wrong element, and the
`out` pointer is what lets the answer be a copy of whatever width the element is — a struct comes
out intact. `pop` can answer a pointer into the buffer because the element it answers never moves;
`remove` cannot.

In the emitter (`cgen.rs`, `fn method`) both are intercepted before any dispatch, beside `push` and
`pop`, for the reason those two are (`§ 8.110`): both need the receiver's *place*, and both revoke
the length fact a later `a[i]` would rest on. `insert` renders its two arguments through
`args_ordered`, so the index and the value run in the order they are written even when one of them
has side effects (`§ 8.111`); `remove` declares a slot of the element type, calls the runtime with
`&slot`, and answers `slot`.

`examples/vec` grows the middle as its last paragraph: an insert at `1` and one at `len`, a remove
from the front, the same on a `[str]` array through `join`, and the two lines that print what came
out. `tests/proofs.ps1` holds the four shapes — `vec-middle`, `vec-middle-struct` (a struct in and a
struct out, so the width is exercised), and `insert-past-end` / `remove-past-end` through the same
index-case helper `a[i]`'s traps use, which asserts the sentence, the status **and** that the emitted
C calls `krt_arr_insert` / `krt_arr_remove`.

**What this makes true, and what it does not.** Rung A of `00 § Path` asked for a collection that can
grow, shrink and be edited in the middle in both reference engines; this closes its last item. The
direct backend still has no method on a growable array (`§ 8.8`), so `karat native` refuses the crate
at `pop` before it reaches `insert`, and `karatc` refuses it at its first method, which is the named
degradation both are documented with rather than a silent difference.

### 8.113 A `Color` is a value before it is a pixel

`karat run` prints a `Color` as `Color { r: 1, g: 2, b: 3 }` and a `Rect` as
`Rect { x: 1, y: 2, w: 3, h: 4 }`, because in the evaluator they are ordinary struct values with
field names (`Value::Obj::render`). The `c` backend knew the same field lists — `native_ty` maps
`Color` to `krt_color` and `Rect` to `krt_rect`, and `Color::rgb` emits
`((krt_color){(int64_t)…})` — but the two typedefs were **inside the window runtime**, which is
compiled only into a crate that says `use ui` (`§ 8.23`). So a console crate that computed a colour
produced C naming a type nothing defined, and the program that proves it is four lines:

    println!("{} {} {}", Color::WHITE.r, Color::WHITE.g, Color::WHITE.b);

`karat run` printed `255 255 255`; `karat build` handed the C to `cc` and got
`error: 'krt_color' undeclared`, and reported it as **a bug in the backend** with exit 1. That is
the outcome `§ 4` exists to forbid — the backend's own words about the backend's own bug — and it
was reachable without a window, without a device and without `use ui`.

**The fix is where the type is declared.** The two typedefs moved out of the window runtime into
the base runtime, so every crate's C defines them, and the window runtime now finds them already
defined. Nothing else in the window path changed: a `ui` crate emits the same bytes as before
(`bootstrap/gui.ps1` re-measures the frames).

**The rendering belongs to the runtime.** `krt_show_nv_Color` and `krt_show_nv_Rect` sit beside
`krt_show_i64_arr` and `krt_show_bytes`, and the `nv_` prefix is deliberate: a struct the *crate*
declares keeps `krt_show_S_<Name>` (`§ 8.50`), so a program is free to declare its own `Color`
without taking the runtime's printer away. Three code paths reach these two functions, and each
was measured separately:

| path | what it is | what the emitter writes |
|---|---|---|
| a slot | `println!("{}", c)` | `krt_put_s(krt_show_nv_Color(c), width, align)` — the width and the alignment are honoured, `{:>30}` and `{:^30}` pad exactly as `karat run` pads |
| a field | `struct Theme { bg: Color }` printed with `{}` | `show_add` picks `krt_buf_str(&b, krt_show_nv_Color(v));`, so a nested value prints field-first |
| a builder | `format!("… {}", c)` | the same function through `krt_buf_pad`, which is how `format!` and `str_of` share one rendering |

**What is still refused, and why it is not the same gap.** `App` and `Canvas` are the other two
`ui` types, and they are *handles*: `native_ty` maps them to `krt_app*` and `krt_canvas*`, the
value is an address, and `karat run` prints `<app title>` and `<canvas>`. A rendering of an address
is not a rendering of a value, and a crate that holds one is a `ui` crate, which `karat build`
refuses before the slot is reached. The sentence is now about a handle rather than about "a runtime
type", and it survives in `§ 8.8` as exactly that row (`§ 8.64`).

**Measured.** `tests/proofs.ps1` holds four cases — `color-print` (the slot, both alignments,
`Color::WHITE` as a constant), `rect-print`, `color-in-struct` (a struct the crate declares holding
both runtime values, printed whole and by field) and `format-text-before-slot` (`§ 8.114`) — and the
emitted C for each is rebuilt with `-ftrapv` and compared against `karat run`. `krt_runtime.h`
moved 94,980 → 97,093 B and 2,458 → 2,502 lines, which `bootstrap/selfhost.ps1` checks before
anything else. `karat native` still refuses all five `ui` types by name (`§ 8.8`), so this
paragraph is about the `c` backend and the evaluator only.

**A literal's length is counted by the compiler, not by a person.** The first cut of these two
printers passed a number beside each literal — `krt_buf_add(&b, "Rect { x: ", 10)` — and the ten-byte
string went out with `11`, so `krt_buf_add` read one byte past it and the printer wrote
`Rect { x:           ]`, the tail of the next string. `krt_buf_lit(&b, s)` now takes the literal and
`strlen`s it, and no printer added from here on has to count. The evidence that the class is real is
that the wrong number was mine, written in the same commit as the section that argues for measured
lengths.
### 8.114 The builder's declaration goes above the text it builds

v1.30 moved a format slot's statements to the slot's own position, so that an argument with side
effects runs after the text before it (`§ 8.111`). The mechanism is that `pre` is drained at each
slot; the invariant it assumes is that `pre` holds *this slot's* statements and nothing else. `format!`
broke that invariant and had since v1.30: it pushed

    krt_buf buf_3; krt_buf_init(&buf_3);

into `pre` and then built the lines, and the first slot's drain moved that declaration down into the
slot's position — below the literal text. The emitted C read

    krt_buf_str(&buf_3, "in a format! ");
    krt_buf buf_3; krt_buf_init(&buf_3);

and `cc` answered `'buf_3' undeclared`. Nothing in the repository had exercised `format!` with text
before a slot: the demos build their tables with `println!`, and the two `format!` uses in
`examples/` start with a slot. It took a *colour* — `format!("in a format! {}", c)` — to write the
shape, which is the reason this is a section of its own rather than a footnote in `§ 8.113`.

**The fix is an order, not a special case.** The lines are built first, then the declaration is
pushed, then the lines: declaration, text, slot statements, value. Anything that a macro pushes into
`pre` before calling `macro_call_slots` joins the first drain, so the rule for a builder is "declare
after you know where the statements go".

`format-text-before-slot` is the gate case: `format!("n={} and twice {}", n, n * 2)` and
`format!("[{}]", "x")`, both printed through `println!`, compared against the evaluator. The
general lesson is one the review log has recorded twice already (`R155-02`, `R156-05`) and states
once more here: a change that reorders statements owes a case in which the reordering is observable,
and "no crate does that" is a fact about the crates, not about the language.
### 8.115 Three questions a text program asks, and a table that was a claim

The three a program asks when it reads a path, a config line or a log: does this end with that
(`ends_with`), where is this (`find`), and what does it look like with that replaced (`replace`).
The evaluator answered none of them — `error: runtime: strings have no method` — and the `c` backend
refused `ends_with` **after** its type table had already answered `bool` for it:

```
error[E-0001]: `c` backend: `ends_with` is not a method the `c` backend implements
```

That is the same species as `§ 8.113`'s typedef one level over: a table that *types* a name the
backend then refuses is a claim dressed as a fact, and `karat check` accepted a program that neither
engine would run. What was missing was not a table row but the method, in both engines, in one
version.

| call | the evaluator | the emitted C |
|---|---|---|
| `s.ends_with(x)` | `s.ends_with(needle)` | `(strlen(S) >= strlen(X) && strcmp(S + strlen(S) - strlen(X), X) == 0)` — one comparison, inlined; a suffix of length zero is a suffix |
| `s.find(x)` | `s.find(needle)`, `Some(i) => i`, `None => -1` | `krt_str_find(S, X)` — `strstr`, and `(int64_t)(hit - s)` or `-1` |
| `s.replace(x, y)` | `s.replace(from, to)` | `krt_str_replace(S, X, Y)` — `strstr` in a loop, every non-overlapping occurrence, left to right |

**The three answers are total, and the empty needle has one rule.** `find` answers an offset or
`-1`, the shape `byte_at` already answers for an index out of range, so a program tests the number
it has instead of a variant it does not. `len` is bytes (`§ 2`), so the offset `strstr` finds is the
offset a program's `substr` can use. For the empty needle `replace` follows `str::replace` — `to`
before the first byte, between every pair, and after the last, so `"abc".replace("", "-")` is
`-a-b-c-` — because the language's `str` is a byte string and Rust's rule for it is the one a
reader arrives with; `ends_with("")` is `true` and `find("")` is `0` by the same reasoning, which
the gate case pins rather than leaving to a definition.

**Measured.** `tests/proofs.ps1` holds one case, `str-find-replace`, that asks every shape at once —
a suffix that matches and one that does not, the empty suffix, a needle at 2, a needle that is not
there, the empty needle, every occurrence replaced, none replaced, and a path with its directory
removed — and `-ftrapv` and the evaluator print the same ten lines, byte for byte. The header
`bootstrap/selfhost.ps1` reads first moved 97,093 → 98,410 B and 2,502 → 2,541 lines. `karat check`
accepts the case with `0 error(s)`, which is the half that was wrong before: the table has to agree
with the engines, or it is a third opinion about a language with two.

### 8.116 A closure is a function pointer, and that is the whole of it

The first application gap the annotation on `8.8` ordered: `let twice = |x: i64| -> i64 { x * 2 };`
and then `twice(21)`. In C a closure with no captures *is* a function pointer — the value is the
function, and a call through it is the indirect call the machine already has a form for. The
lowering is exactly that, with nothing faked:

| the Karat line | the C it becomes |
|---|---|
| `let twice = \|x: i64\| -> i64 { x * 2 };` | `static int64_t krt_clo_1(int64_t x_1) { return krt_add(x_1, 2LL); }` beside the crate, and `int64_t (*twice_2)(int64_t) = krt_clo_1;` where the `let` was |
| `twice(21)` | `twice_2(21LL)` — the return type comes from the `let`'s annotation, so `ty()` answers it rather than guessing from the argument |
| `\|a: i64, b: i64\| -> str` | `krt_str (*f)(int64_t, int64_t)` — a function pointer is the one C type where the name goes *inside* the declaration, which is what `Ty::decl` exists for |

The body keeps its arithmetic: `x * 2` is the same interval-analysed `int_op` a named function gets,
so a closed range still drops the overflow check inside a closure (`8`).

**Three refusals, each naming the thing it refuses.** A closure that captures a name is refused by
name — the value has no environment, so it captures nothing:

```
error[E-0001]: `c` backend: a closure that captures `n` has no lowering in the `c` backend: a
closure value there is a function pointer, so it captures nothing (`12 § 8.116`)
```

Two more, because a C function pointer carries neither a signature nor a type the emitter could
invent:

```
error[E-0001]: `c` backend: cannot infer the type of this closure: annotate `x`'s type (`12 § 8.116`)
error[E-0001]: `c` backend: a closure returning `P`: the backend knows `i64`, `f64`, `bool`, `str` and `()` (`12 § 8.116`)
```

The capture refusal is the honest one: the evaluator's closures capture the defining scope (`11 § 4`),
and a C function pointer cannot — so the two engines take different closure *shapes*, and the backend
says which shape it takes instead of compiling the capturing one and dropping the capture on the floor.

**Two things this version had to fix in the draw path that was already there.** `protos` numbered the
draw functions from a walk that pushed *every* closure, so six general closures in a crate with no `ui`
produced six `static void krt_draw_N(krt_canvas*)` prototypes for functions that never existed — and
`krt_canvas` is not a type in that translation unit, which is how `cc` found it first: `unknown type
name 'krt_canvas'; did you mean 'krt_chan'?`. The walk counts only a closure written as the argument
of `on_draw` now, which is the only closure that becomes a draw function. And a closure definition is
emitted *beside* the crate, after every body, so a function written above it needs a prototype: each
closure gets one `static …;` line in front of the bodies, spliced in the same place the capture slots
already are.

**Measured.** `tests/proofs.ps1` holds one case, `closure-pointer`: four return types (`i64`, `str`,
`bool`, and a two-parameter `i64`), a call in a loop and an accumulator — and `-ftrapv` over the emitted
C and the evaluator print the same three lines. The audit went from 151 comparisons to **153**, 0
failures. Both engines also print the same six lines for the probe that found the path, which is a
crate and not a fixture — the gate case is what pins it.

**What is still out of reach, by name.** A closure as a parameter or a return type of a named
function (a signature has no `fn(i64) -> i64` in it, so the type could not be written down); a closure
stored in a struct field or in an array; and any capture at all. `karat native` and `karatc` take
the `on_draw` callback only, as their subset tables say (`8.19`, `7`). What is left of the
application list after this version is the tuple — `App::size` is the one construct
`examples/gui-app` cannot pass — and that is a front-end expression plus a layout, not a lowering.

### 10.1 The four requirements that are met today

These are implemented in `tools/karat/src/native.rs` and measured. Each is stated as the
property a reader can check, not as the trick that achieves it.

| # | Requirement | How it is checked | Status |
|---|---|---|---|
| O1 | **No call in the arithmetic of an integer expression.** `+ - *` on two `i64` are one instruction pair each, with the overflow check still on the `jo` the called routine used to take; `-x` is `neg`. | `tests/native/n08-overflow`, `n11-limits`, `n13-traps` print the same trap text and status as the interpreter | met |
| O2 | **No `idiv` for a constant divisor, and no guess either.** `x / d` and `x % d` for a literal `d` are strength-reduced by the Granlund–Montgomery construction, self-checked per `d` (`m*d - 2^(64+s) <= 2^s`), with the sign correction and the `x - q*d` remainder; any `d` the search cannot certify falls back to `idiv` | `tests/native/n23-divmod`: 22 dividends (including `i64::MIN`, `i64::MAX`, `0`, `±1`) against 18 divisors, 828 lines, independently recomputed with `BigInteger` | met |
| O3 | **An indexed access is an addressing mode, not a helper call.** `a[i]` and `a[i] = v` are `mov` with `[base + index*8 + 8]`, plus the two comparisons that keep `E-0700`; `byte_at`/`set_byte` are `movzx`/`mov` with `[base + index + 8]`. The check is inline; the *message* stays in the runtime, one copy per image. | `tests/native` 23/23, including the out-of-range read, store and `set_byte` fixtures that print `error[E-0700]` and exit 70 in all three engines | met |
| O4 | **An operand that is a name or a literal never touches the stack.** When one side of a binary node is a local, a constant, a string or a bool, it is loaded straight into the register the operator reads. | `n23-divmod` (literally every line is this shape); `bench/arith` | met |

Three supporting requirements came out of the same work and are equally testable:

| # | Requirement | How it is checked | Status |
|---|---|---|---|
| O5 | **An image carries no runtime routine that nothing calls.** The routine for `+`, `-`, `*`, unary `-`, `a[i]`, `a[i] = v`, `byte_at` and `set_byte` were deleted when their last caller was inlined; the image size fell rather than grew | the 23-fixture image total is 309,760 B after the change, against 335,360 B before it, for the same fixtures | met |
| O6 | **A trap may be reached from any stack depth.** A fault path must not assume a call frame is present just because it used to be reached through a `call`. The fault block now aligns the stack itself (`and rsp, -16; sub rsp, 32`) | the three trap fixtures: reached inline, they crashed with `0xC0000005` until this was fixed, and print the right sentence and status after | met (regression caught in `07 § Pass 54`) |
| O7 | **A regression is measured against a recorded baseline, not against someone's memory.** `pwsh tests/bench.ps1` rebuilds four kernels two ways, checks that the two engines agree on the answer, and compares the minimum of N runs with `bench/baseline.txt` at a 1.25 tolerance; `-Record` rewrites the file | the gate itself; `tests/README.md § The benchmark gate` | met |

Measured on this machine (Windows, `-O3 -march=native` for the C route, minimum of five runs,
`pwsh tests/bench.ps1 -Record -Runs 5`). The middle column is the ratio the requirements in
`10.2` are written against:

| Kernel | C `-O3` | direct backend | ratio | what dominates the direct image |
|---|---|---|---|---|
| `arith` — 60M iterations of `(i*3+7)/2 - i%5` | 126 ms | 458 ms | **3.6×** | the spill of one operand of the outermost `-`, once per iteration |
| `sieve` — 6M-byte sieve through `bytes`/`byte_at`/`set_byte` | 65 ms | 130 ms | **2.0×** | a bounds check per byte, where C hoists it |
| `matmul` — 128×128 fixed-point, three arrays | 23 ms | 30 ms | **1.3×** | already at the addressing-mode floor |
| `calls` — `fib(31)`, 2.7M calls | 25 ms | 33 ms | **1.3×** | the call itself (frame, save, restore) |

The same loop took **1,831 ms** when this work started, so O1–O4 are worth 4.0× on `arith` and
the remaining gap to C is a single, named thing. That is the pattern this section is trying to
institutionalise: not "faster", but "this much faster, because of this, checked by that".

### 10.2 The requirements that are not met

Written as requirements because they are what the next passes are for. None of them is a
promise about a date; each is a property with a check, and the check is the definition.

| # | Requirement | Acceptance | Why it is not done yet |
|---|---|---|---|
| O8 | **An expression's temporaries live in registers, not in the frame.** A stack-in-registers evaluator over the expression tree (Sethi–Ullman numbering over the six scratch registers available at the point of use, spilling only when the nesting exceeds them). The frame is for locals and for values that cross a call, not for the intermediate of `a + (b*c)`. | `arith` ratio ≤ 1.5× and `matmul` ≤ 1.1×, with all 23 fixtures and `n23`'s 828 lines unchanged | the two-operand scheme in O4 covers the case that happens most; the general case needs a register-state model inside `expr`, which is a rewrite of the emitter's contract, not an added case |
| O9 | **A bounds check whose index range is known is not executed.** Inside a loop whose index was already proved to lie in `[0, len)` — the same interval analysis `§ 8.7` runs for the C route — the inline comparison pair is dropped, and the trip count is what carries the proof. | `sieve` ratio ≤ 1.1×; a fixture where the range is *not* proved still traps, printed by `E-0700`, so the deletion is a proof and not an assumption | the analysis exists for the C backend and has not been moved into the direct one; it needs the interval domain to be shared rather than re-implemented, which is a refactor |
| O10 | **Constant folding and propagation happen before emission.** `2*3` is `6` in the image; a local assigned once from a constant is that constant at its uses within the basic block. | a fixture whose image contains no `imul` for a folded product; `arith` and `sieve` unchanged or better | needs a place to happen that both backends share — the AST is parsed once and lowered three times, and an optimizer that lives in only one path is a second language |
| O11 | **A comparison used as a branch is a branch.** `while i < n` emits `cmp` + `jcc` today only because `if`/`while` consume a value; a comparison in *value* position stays `setcc`, and the two must not be the same sequence when the value is consumed by `jcc` | a fixture whose loop head is `cmp`/`jcc` with no `setcc`/`test` pair between them | it is a peephole over an expression that `expr` has already lowered; the cheapest correct form is for `block`/`stmt` to ask for a *condition* rather than a value, which changes one signature and every call site |
| O12 | **A function that needs no frame does not build one.** Leaf functions that call nothing and spill nothing emit no `push rbp`/`mov rbp, rsp`/`sub rsp`; arguments stay where the caller put them. | `calls` ratio ≤ 1.1×; `fib` recursion depth and results unchanged on all fixtures | the slot addressing is `rbp`-relative by construction (`disp(slot) = -8*(slot+1)`); removing the frame means a second addressing mode for locals, and the two must not disagree about which slot a name is |
| O13 | **Code layout is a decision, not an accident.** Every loop head is 16-byte aligned, and cold code (traps, error strings, rare paths) is placed after the hot bodies rather than between them. A 15% swing on a tight loop from a shift of eight bytes is a measurement this repository has already seen once (`07 § Pass 54`) and cannot keep discovering by accident. | the four ratios vary by less than 5% between two builds that differ only in the order of unrelated functions | needs a two-pass emitter: today the code is one `Vec<u8>` written front to back, and alignment has to be inserted *before* the label that needs it, which means knowing where labels will be |
| O14 | **Every ratio has a ceiling in the repository.** `bench/baseline.txt` records both columns, not only the direct one, and `documents`/`00 § Canonical numbers` state the ceilings. A ratio that crosses its ceiling fails the gate the way a wrong answer does. | the gate; the file | the ceilings in `10.3` are the proposal; they become the recorded value in the change that makes them true |

### 10.3 The ceilings

These are the numbers this project is willing to be held to. They are stated as ratios against
`gcc -O3 -march=native` on the four kernels, on this machine, because a ratio is the only form of
this claim that survives a hardware change. A ceiling is not a target to approach slowly; it is
the line above which the backend is considered unfinished.

| Kernel | Today | Ceiling | What closing it requires |
|---|---|---|---|
| `arith` | 3.6× | **1.5×** | O8 |
| `sieve` | 2.0× | **1.1×** | O9 |
| `matmul` | 1.3× | **1.1×** | O8 (the third operand of the inner sum is still spilled) |
| `calls` | 1.3× | **1.1×** | O12 |

Two further ceilings belong to the project rather than to a kernel:

- **The self-hosting compiler compiles itself in under ten seconds** on this machine, from source
  to a written image, with no `cc` in the chain. It is the only end-to-end workload in the
  repository big enough to feel a backend regression the benchmarks miss, and it is already the
  slowest thing the gates do.
- **No image grows for a reason that is not written down.** The 23 fixtures total 309,760 B; a
  change that adds bytes states which requirement bought them, in the changelog entry, in the
  same commit. The alternative — an image that creeps upward because every pass adds its own
  helper — is how a "small compiler" stops being one.

### 10.4 What is deliberately not a requirement

Each of these is a real technique, and each is refused for a reason that is a property of this
project rather than a lack of time.

- **A vectoriser of our own.** `§ 8` already reaches the vector units by emitting C that a C
  compiler can vectorise, and `§ 9` reaches the GPU by emitting OpenCL. A third vector path in
  x86-64 assembly would be a third thing to be wrong in, for a backend whose job is to be the one
  that needs no other compiler. SIMD belongs in the C route and on the device; the direct route
  is the floor, and the floor is scalar.
- **Whole-function register allocation.** It is the classic next step and it is not this step:
  allocation over a whole function is where the compiler starts needing a liveness model, a
  spill heuristic and a scheduler, and the requirements above buy most of the distance with
  properties that can be stated in one sentence each. If O8 is not enough, the honest next
  question is whether the direct backend should exist at all for compute-heavy crates — and the
  answer to that is `§ 9`, not a bigger allocator.
- **Instruction scheduling, branch prediction hints, PGO.** All three are unmeasurable at this
  size: the kernels here are a few hundred instructions, the branch behaviour is the loop's, and
  there is no workload distribution to profile. A hint that is not measured is a comment.
- **A second optimizer for the C route.** The C route's optimizer is `gcc -O3`, and it is better
  than anything this project will write. Optimizing the C it emits would be optimizing for a
  compiler that has already optimized.

### 10.5 How a change to this section is made

The order is fixed, because the wrong order is how benchmarks become decoration:

1. **Measure first, and record the number even if it is embarrassing.** `pwsh tests/bench.ps1`
   against the current `baseline.txt`.
2. **Name the mechanism, not the goal.** "Inline the index read" is a change; "make it faster"
   is a hope.
3. **State which requirement the change is for**, by number, in the commit message.
4. **Show the gate report unshortened** — the 23 fixtures, the 828 division lines, the fixpoint,
   the four ratios. A pass that improves a ratio and breaks a fixture is a bug with a nice
   number attached.
5. **Re-record the baseline in the same commit** that changes the code, and say in the changelog
   which requirement moved and by how much. A baseline recorded later is a baseline recorded
   against a tree nobody has.

