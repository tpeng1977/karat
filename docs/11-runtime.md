# 11 — The executable core

`karat run <crate>` parses the crate and **evaluates** it. That is the whole claim: a program
under `examples/` can do arithmetic, recurse, build strings, loop five million times, open a
window and draw into it — today, from a 0-dependency binary, without a backend.

This file exists so the claim stays narrow. `run` is a tree-walking evaluator over a subset of
`01`'s surface; it is **not** a compiler, it does **not** typecheck or borrow-check, and it is
not the path that produces a binary — that is `karat build` and `12`. `check` remains the
authority on well-formedness; `run` is the authority on nothing except what it computed.

## 1. Pipeline

```
crate dir ─▶ Karat.toml ─▶ .krt files ─▶ lex ─▶ parse ─▶ Program (merged)
                                                   │
                                    ┌──────────────┴──────────────┐
                              no ui::App                     ui::App
                                    │                             │
                              println!/eprintln!          display list (Cmd)
                                                                  │
                                                    ┌─────────────┴─────────────┐
                                              Win32 host                   PNG frames (--shot)
```

| File | Lines | What it owns |
|---|---|---|
| `src/lex.rs` | 253 | tokens: multi-char operators, `0x`/`0b`/`0o`, `_`, exponents, suffixes, escapes, nested `/* */` |
| `src/parse.rs` | 1,142 | AST + recursive descent + Pratt precedence; skips items it does not execute; keeps the types the backend needs |
| `src/interp.rs` | 1,932 | values, environments, statements, calls, builtins, methods, `ui` bridge, the crate's own threads |
| `src/ui.rs` | 634 | display list `Cmd`, Win32/GDI host, offscreen renderer |
| `src/png.rs` | 84 | PNG encoder: CRC-32, Adler-32, stored deflate — no crate for it |
| `src/cgen.rs` | 6,044 | the `c` backend (`12`): AST to C, C runtime inline, and the interval/trip-count analysis that deletes the checks it can prove — no crate for it |
| `src/native.rs` | 3,347 | the direct backend (`12 § 8.9`): AST to x86-64 to PE32+, with a runtime made of instructions — no C, no `cc`, no assembler, three `kernel32` calls |

Measured on this checkout: `cargo build --release -j4` in ~7 s, `karat.exe` 1,155 KB, zero
dependencies (`AGENTS.md` rule 5 still holds — `tools/karat` is std-only, and the window host
reaches `user32`/`gdi32` through `extern "system"` declarations it writes itself).

## 2. The executable subset

| Construct | Parsed | Evaluated | Note |
|---|---|---|---|
| `fn`, args, `-> T`, recursion | yes | yes | depth limit 2000, then a runtime error |
| `let` / `let mut`, `=`, `+= -= *= /= %=` | yes | yes | mutability is not enforced; `mut` is accepted and ignored |
| `if` as statement **and** expression, `else if` | yes | yes | a block's tail expression is its value |
| `while` … `invariant` `decreases`, `loop`, `break`, `continue` | yes | yes | the clauses are skipped at run time; `check` is what requires them |
| `for x in a..b` / `a..=b` / array / string | yes | yes | rvalue iteration; one scope per loop (see § 3) |
| `match` with literal, `_` and binding-free name patterns | yes | yes | statement or expression |
| `struct`, `impl`, `self`, field access, `&mut self` | yes | yes | one flat object per instance; fields are heap values |
| `const` (crate level and `Color::rgb(..)` assoc consts) | yes | yes | const bodies are evaluated at first use |
| `enum`, `trait`, `extern`, `macro_rules!`, generics, `where` | yes | **skipped** | the item and its body are dropped; they never run |
| `#[attr]`, `req`/`ens` clauses, doc comments, `use` | yes | **skipped** | `check`/`prove` own these; `run` does not read them |
| closures `\|x\| e` | yes | yes | first-class; they capture the defining scope, so a captured `let mut` is shared, not copied. `karat build` lowers the non-capturing, fully annotated shape as a C function pointer and refuses a capture by name (`12 § 8.116`) |
| `as` casts to `u8..u64`, `i8..i64`, `f32/f64`, `usize` | yes | yes | integer casts mask to the target width (`300 as u8 == 44`) |
| bitwise `& \| ^ << >>` | yes | yes | on `i64`; a shift count is masked to 0–63 |
| `unsafe(reason: "…")` blocks | yes | yes | the reason is read and dropped: it is `check`'s evidence, not `run`'s |
| `println!` `print!` `eprintln!` `format!` `vec!` `assert!` `assert_eq!` `panic!` | yes | yes | `{}`, `{name}`, `{:>10}`, `{:<12}`, `{:^9}`, `{:.2}`; a `{}` slot prints a `bool` as `true` or `false` in every engine (`12 § 8.11`) |

Anything else is a parse error, not silence: the parser skips only the *items* in the third
row, because those are declaration forms whose meaning lives in the checker. In particular
`?`, `asm!(…)` and any macro outside the built-in set are errors, which is why `hello-os`
(a kernel whose UART write is inline assembly) parses to line 67 and stops with a `help:`
line pointing at this file. `gui-app` does run — it is pure layout — while `net-service` and
`gpu-kernel` stop at `?` and at the same macro rule.

## 3. Semantics where the runtime is deliberately smaller than the spec

A tiny evaluator that pretended to implement `01` would be a lie. What it actually does:

- **Values are dynamic.** `i64`, `f64`, `bool`, `str` (refcounted), array, object, closure.
  There is no inference and no static check; when either operand is a float, arithmetic
  promotes to `f64` (`1 + 1.5 == 2.5`). `01` would demand an explicit `as` there — this is a
  deviation, not a design choice, and § 7 names it as the first thing a typed core fixes.
- **No ownership, no borrows, no lifetimes.** `&x`, `&mut x` and `*p` parse and evaluate to the
  value they point at. Linear types are not modelled; `check` counts them, `run` ignores them.
- **Integers are checked.** `i64` arithmetic uses `checked_*` and reports
  `integer overflow in `+`` rather than wrapping; division by zero is an error. This is the one
  place the evaluator is *stricter* than the machine, and it matches `01 § 8`'s intent. The
  interpreter checks all of it because a tree-walker cannot afford a proof pass first; the `c`
  backend proves each operation in range before dropping its check (`12 § 8`), which is why the
  same program can be 0.95 s in `run` and 0 ms compiled.
- **A trap is the same trap in both engines.** A runtime fault that has a published code prints
  `error[E-0700]: …` and exits with the status the emitted binary uses — 70 for a bounds
  violation (`12 § 8.7`), where `krt_get_i64` calls `exit(70)`. Everything without a code stays
  `error: runtime: …` and exit 1. This matters more than it looks: `$?` in a shell script, or a
  test harness, must not be able to tell `karat run` from the binary on the same failure.
- **Block scope:** `if`, `match` arms, and bare `{ }` blocks get a child scope, so a `let`
  inside them does not escape. `while` and `for` bodies reuse a single scope per loop so the
  hot path allocates nothing per iteration — the price is that a `let` in a loop body
  overwrites the same cell each turn instead of shadowing.
- **`for` iterates values, not iterators.** Ranges and arrays are materialised; a 5M range is
  not (the `Range` case stays a counter), but `for x in some_array` copies the array's slots.
- **Recursion is real recursion.** `fib(25)` is 242,785 calls, not a loop someone inlined.

## 4. Builtins

Functions: `len abs sqrt sin cos tan atan2 floor ceil round pow min max now_ms sleep_ms rand`,
plus the six a front end needs: `read_file(path) -> str`, `write_file(path, s) -> i64` (the byte
count, or `0` when the path cannot be written — failure is a number, because the caller is a
driver that has to decide what to do about it, `12 § 8.11`), `read_stdin() -> str` (every byte on
the pipe, and the bytes are **not** newline-translated: the `c` backend switches `stdin` to binary
mode for it, because a 524-byte source that arrives as 523 makes two engines disagree about
`len`, `12 § 8.11`), `byte_at(s, i) -> i64` (`0` out of
range), `substr(s, from, to) -> str` (byte offsets, clamped: the bytes a front end saw when it
found a name), `args() -> [str]` (`argv[1..]`, so `karat run <crate> -- …` reaches the program).
`len(str)` is **bytes**, matching the C runtime's `strlen`, so an offset computed from one
runtime indexes the same byte in the other.
`rand` is xorshift64*, seeded from the clock, so a demo is reproducible within a run and not
across runs.

**Byte buffers**, which are what a program that emits binary output writes into (`01 § 19`):
`bytes(n) -> bytes` (`n` zero bytes; `n < 0` is none), `len(b)` (the count, not `strlen`),
`byte_at(b, i)` (`0` out of range, like `str`), `set_byte(b, i, v)` (`v & 255`; an index outside
the buffer is `E-0700` and status 70, like `a[i] = v`), `write_bytes(path, b, n) -> i64` (the
first `n` bytes, `n` clamped to `len(b)`, `0` when the path cannot be written) and
`read_bytes(path) -> bytes` (the whole file, with its real length — the reason `read_file` is not
enough for binary data: a `str` is appended to and measured with `strlen` in the `c` runtime, so a
file containing a NUL comes back shorter there). `karatn` writes its own images through
`write_bytes`, which is why `bootstrap/karatn.ps1` can check the form that has no shell in it.

**Sockets**, eight names that mean the same thing in both reference engines (`12 § 8.81`):
`tcp_listen(port)` and `tcp_listen6(port)` answer a handle for `127.0.0.1:port` or `[::1]:port`, or
`0`; `tcp_connect(port)` and `tcp_connect6(port)` answer the client's handle; `tcp_accept(listener)`
answers the next connection's; `tcp_read(conn, buf, n)` answers what one `recv` returned — never
more than `n`, never more than `len(buf)`, `0` when the peer closed, `-1` on error — and
`tcp_write(conn, s)` sends every byte and answers the count, or `-1`; `tcp_close(h)` answers `0` when
the handle was one and `-1` when it was not. A handle is an `i64` from a table that never reuses a
number, so a number that was never handed out is `error: runtime: `99` is not a listening socket`
rather than a file descriptor. Loopback only, on purpose: `karat native` refuses all eight by name
(`12 § 8.8`), and a routable address, a timeout, a non-blocking socket and UDP are `__ws`'s.

`exit(code)` stops the process with that status, flushing stdout and stderr first and passing the
value through unchanged (the platform keeps eight bits). It is what a driver answers with:
`karatn` refuses a program with 65 and reports a path it cannot write with 73, and those two
numbers are asserted by `bootstrap/karatn.ps1`. A program whose `main` returns `i64` gets the same
treatment at the end of the call, so the two ways of setting a status agree.

`str`: `len to_string to_upper to_lower trim repeat contains starts_with ends_with find replace
split parse`. The last three arrived in v1.33 and answer a program's three text questions: `ends_with`
is a suffix test, `find` is the byte offset of the first occurrence or `-1`, and `replace` follows
`str::replace` — every non-overlapping occurrence, and for an empty needle `to` before the first
byte, between every pair and after the last (`12 § 8.115`).
`array`: `len push pop clear get join insert remove`. `int`/`float`: `to_string to_fixed abs floor`.

Of those array methods, `pop` and `clear` are the two that make a vector *shorter*, and since v1.30
they are lowered by the `c` backend as well as by this engine (`12 § 8.110`), with one rule that is
part of the language and not of either runtime: **`pop` on an empty vector is `a[i]` with `i = -1`**,
so it answers `error[E-0700]: index -1 is out of bounds for length 0` and status 70 rather than a
unit, a zero or an empty string. `clear` answers `()` and keeps the capacity, so `clear` then `push`
does not allocate a second buffer.

`insert(i, x)` and `remove(i)` edit the middle and are the same obligation with two different upper
ends (`12 § 8.112`): an insert is legal at `len` — `i == len` is an append — and a remove is not, and
everything else is the index sentence with the numbers that apply, status 70. `insert` answers `()`;
`remove` answers the element and is the one array method whose answer is a *copy* rather than a
pointer into the buffer, because the slot it came from holds its neighbour after the shift. Both
revoke the length fact a later `a[i]` would rest on, in both engines.

`karat native` refuses every method on a growable array by name (its subset has none yet), and so
does `karatc`, whose sentence is ``a method karatc does not lower``.

`ui`: `Canvas::{width height frame fps fill clear fill_rect vgrad round_rect circle ring line
text_at}`, plus `App::new`, `App::on_draw`, `Color::rgb`, `Rect::new`, `Exit::{Close, Next}`.

`Color` and `Rect` are values before they are pixels: a program that never opens a window can
compute one, hold one in a struct and print one, and `{}` answers `Color { r: 1, g: 2, b: 3 }` in
this engine and — since v1.32 — in the `c` backend, with the width and the alignment honoured like
a string's (`12 § 8.113`). `App` and `Canvas` are handles: this engine prints `<app title>` and
`<canvas>`, and the `c` backend refuses `{}` on them by name because the value there is an address
(`12 § 8.8`).

**The parallel and device names**, which exist so that one source can use every core and the GPU
(`12 § 9`): `cores()`, `par_run(lo, hi, chunks, work)`, `gpu_run(lo, hi, chunks, work)`,
`gpu_device()`, and `arg(i)` (one argument without indexing an array, `""` past the end). The pair a
program *holds* — `thread_start(work, arg)` and `thread_join(h)` — is the last entry in that list: this
engine and the `c` backend lower it, `karatc` and `karatn` refuse it by name, and `12 § 8.83` is the
section that says which is which.
`arg(0)` is the first argument the user typed, in all three engines — the program's own path is
not one of them. Until `12 § 8.11` gave `karatn` a driver, the direct backend counted from
`argv[0]` and answered the path where the evaluator answered the first argument;
`bootstrap/karatn/examples/args-file.krt` is the fixture that would have caught it, and the gate
runs it now.

The evaluator runs `par_run` on **every core too since v1.04** — `min(cores(), chunks)` threads, a
fresh `Interp` per worker over the crate's own `Arc<Program>`, each worker installing the crate's
constants through `prelude()` — using the same 128-bit chunk expression the compiled runtime uses,
which is what keeps "the two runtimes agree" a statement about the language rather than about
scheduling: the decomposition is the program's, and the sum is a wrapping sum, so finishing order
cannot change the answer. A `par_run` reached inside a worker, and a single-core host, take the
sequential path (`thread_local! IN_WORKER`); the parts a worker owns are its frames and its globals, so a chunk **may** print — each `println`
locks the stdout for its own line, and the order across workers is the scheduler's — and a value a
worker leaves in a global is not visible to the parent (`12 § 9`).

The compiled runtime keeps the same rule since v1.06: `krt_in_worker` is thread-local there, `krt_par_body`
sets it for the length of its loop and restores it, and a `krt_par_run` that finds it set runs the whole
range as one job — measured, 24 chunks that each ask for 12 peak at 19 threads and 182 ms against a
serial twin's 616 ms (`12 § 8.83`).

`gpu_device()` answers `none (interpreter)` and `gpu_run` under `karat run` costs the same as
`par_run` — the interpreter has no device — and the number a program prints is identical in all
three cases, which is exactly the property `examples/accel` and `examples/parallel` are built to
demonstrate.

`thread_start` and `thread_join` are the program's own threads, the same shape one level down
(`12 § 8.83`): a second builtin pair that exists in this engine and in the `c` backend, and that
`karatc` and `karatn` refuse by name. `Interp` keeps `threads: Vec<ThreadSlot>`, each `Running` a
handle or `Done(i64)`; a start moves a fresh `Interp` over the same `Arc<Program>` onto a
`std::thread`, and a join blocks and answers the value — so a second join of one handle reads the
slot instead of running the work twice. A start reached inside a `par_run` chunk runs `work` in
place, because `IN_WORKER` is the one-layer rule in this engine; a thread the OS refuses in the
compiled runtime runs on the caller's stack for the same reason. One number goes in and one number
comes back, which is what the language's missing closures cost.

A channel is the other direction, and it is shared rather than copied (`12 § 8.84`): `Interp` keeps
`chans: Arc<Mutex<Vec<Arc<Chan>>>>`, and both worker shapes — `thread_start` and `par_run` — clone
that `Arc` into the fresh `Interp` they build before the prelude runs, so `chan_new()` in one thread
and `chan_recv(h)` in another name one queue. The queue is a `VecDeque` under a `Mutex` with a
`Condvar`; a `recv` on an empty queue waits, and nothing times it out. The compiled runtime keeps
the same shape — a ring under a `CRITICAL_SECTION` and a `CONDITION_VARIABLE` on Windows, a
`pthread_mutex_t` and a `pthread_cond_t` elsewhere — so `examples/channels` prints the same 212
bytes from both engines.

Thread-local storage is the same discipline one step quieter (`12 § 8.85`): the slot number is
`Arc<AtomicUsize>` (cloned into both worker shapes like the channel table), and the value is
`thread_local! RefCell<Vec<i64>>` — one vector per OS thread, which `thread_start`'s fresh `Interp`
gets for free because the fresh evaluator runs on the thread that owns it. The compiled runtime
keeps the same shape with `KRT_THREAD_LOCAL` (`__thread`, or `__declspec(thread)` for MSVC), and
`examples/tls` prints the same bytes from both engines — three threads, one slot, three values.

A shared heap (`12 § 8.86`) is the first thing in this runtime that is shared *and* mutable in both
engines: `heaps: Arc<Mutex<Vec<HeapRef>>>` with one `Arc<Mutex<Vec<i64>>>` per handle, cloned into
both worker shapes. The compiled runtime keeps a `krt_heap` per handle with its own `krt_lock` and a
buffer that doubles from 8 under that lock, and guards only the handle table with a spin word
(`InterlockedCompareExchange64`) because the table is touched only when a block is created. Growth
copies under the lock, so two threads that both need a bigger block cannot both win — the demo's
1,000 pushes from two threads land in one block and the sum is read back through the handle.

A scheduler (`12 § 8.87`) is the last shape, and the one this engine has to answer differently:
`Sched { q: Mutex<VecDeque<(String, i64)>> }` in `scheds: Arc<Mutex<Vec<SchedRef>>>`, cloned into
both worker shapes like the tables above. A job is a *name* — `sched_submit` is special-cased before
the ordinary call path, exactly as `thread_start` is, because a path is not a value here — and the
evaluator has no second evaluator to hand it to (an `Interp` is `Rc`/`RefCell`), so `sched_wait`
pops the pending jobs and runs them on the calling thread, answering how many it ran. The compiled
runtime starts real workers on two condition variables (`job_cv` for work, `idle_cv` for `live ==
0`); the counts and sums are the same, and the clock is claimed by neither engine.

An image with no operating system (`12 § 8.88`) is the one place this evaluator has to *pretend to
be a machine* rather than use one: a `--no-os` program calls `__store8(addr, v)` and
`__load8(addr)`, and there is no address space here to write into. So `Interp` carries
`machine: Vec<u8>` — one MiB at the base `0x0000_2000_0000_0000`, the same base the gate maps —
and the two arms are the only code in this runtime that touch it. An address inside is an index; an
address outside is `__store8` address 1234 is outside the machine window at 8796093022208`, which
is the diagnostic a buffer can afford and a page cannot. `examples/no-os` writes 24 bytes and prints
nothing under `karat run`, and gate 15 requires exactly that: a program whose whole product is
memory is a program the evaluator can hold, and one the image proves.

Memory that comes back (`12 § 8.96`) is the same sentence one step further, and here it is a **named
absence** rather than a second implementation. This evaluator allocates nothing a program can hand
back: `free(p)` and `arena_used()` are names a bare image has, and `karat run examples/no-os-free`
exits 1 with `error: runtime: unknown function` naming `arena_used` — the same word the six machine
instructions get (`12 § 8.95`), for the same reason: the interpreter is not a machine, and pretending
an arena into existence here would make `arena_used` answer a number no image would agree with. The
`c` backend refuses the crate a step earlier, at check time, with `E-0001` and the words `__store8`
is not a builtin the `c` backend implements (exit 3). Both sentences are asserted, because a name
that exists in one engine and silently does nothing in another is exactly the failure this runtime
exists to make impossible to ship (`bootstrap/no-os.ps1` § 8).

The pair a request handler needs (`12 § 8.99`, `12 § 8.100`) is the same absence with a different
first name: `arena_mark()` is what `karat run examples/no-os-tasks` stops on — `error: runtime:
unknown function arena_mark`, exit 1 — and `karat build` refuses the crate at check time with
`E-0001` and exit 3, the two answers `no-os-free` gets. The evaluator has a heap the Rust process
owns, and a mark into it would be an address in a different address space from an image's; the
honest answer is a sentence rather than a number that half agrees.

## 5. The window, in two hosts

The language never sees `HWND`, `HDC` or a GDI call. A `main() -> Exit` that constructs
`App::new(title, w, h)` and registers `on_draw` produces a **display list** — `Cmd::Fill`,
`FillRect`, `VGrad`, `RoundRect`, `Circle`, `Ring`, `Line`, `Text` — and `ui.rs` decides what
to do with it:

- **Windowed (default).** `RegisterClassExW` → `CreateWindowExW` with `AdjustWindowRect` so the
  *client* area is exactly `w × h`, then a 60 Hz loop: `PeekMessage` → `on_draw` → render into
  a top-down 32-bpp DIB section → one `BitBlt`. GDI brushes, pens and the `Segoe UI` font are
  cached per colour/size and freed on drop. Closing the window posts `WM_QUIT` and `main`
  returns.
- **Headless (`--shot DIR`).** No window at all: the same display list is rasterised into the
  same DIB section and written as `frame_%04d.png` via `png.rs`. `--frames N` bounds the run,
  `--every N` picks which frames to keep. This is how the GUI is testable without a desktop —
  and it is the only reason this repository can show a screenshot in CI.

The rasteriser is a software fallback for the primitives GDI will not give us in one call
(vertical gradients, anti-aliased-ish rings); text still goes through `TextOutW`, so the demo
uses the machine's real font stack.

## 6. Measurements

Wall clock, release build, this box, `karat run examples/cli-demo --time`:

| Measurement | Value |
|---|---|
| parse 1 file / ~160 lines | 0.6–0.9 ms |
| `fib(25)` (242,785 calls, tree walk) | ~165 ms → ~1.5M calls/s |
| `while` loop, 5M iterations, 2 statements each | ~720 ms → ~6.9M iterations/s |
| primes ≤ 200 + formatting | ~1 ms |
| whole CLI demo | ~0.9 s |
| GUI, 300 frames headless + 3 PNGs | ~0.6 s |
| GUI, 300 frames windowed at 60 Hz | 5.0 s (= the frame clock, as designed) |

These are the numbers the word "efficient" is allowed to mean in this repository. They are
slow next to compiled code and fast enough to be a demo; § 7 is where the gap is admitted.

## 7. What this does not change

- `karat prove` still reports `inventory`, and the evaluator proves nothing and emits no
  artifact. A binary comes from `karat build` (`12`), which shares this pipeline's AST but
  replaces evaluation with lowering.
- `check --deny-warnings` remains the gate on the examples; `run` is not a checker and will
  happily evaluate code `check` would reject, if that code is well-formed enough to parse.
- The next honest step is a typed core for the subset this file lists, so that `1 + 1.5` is a
  compile-time error instead of a runtime one, and then a bytecode form of the same evaluator,
  which is where the 6.9M iterations/s becomes 60M or the exercise is not worth doing.
