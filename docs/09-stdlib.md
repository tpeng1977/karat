# 09 — The standard library

A language that can write a kernel has no business shipping one library. Karat ships five
crates with different trust levels and different requirements, and nothing else is blessed.
This document is the inventory: what exists, what it needs, and what it promises.

## 1. The five crates

| Crate | Needs | Trust level | Imported as | Reaches hardware? |
|---|---|---|---|---|
| `core` | nothing (no OS, no alloc, no threads) | proved where its contracts are | `core::…` | only through `unsafe(reason:)` |
| `alloc` | a `#[global_allocator]` | safety | `alloc::…` | via the allocator |
| `net` | a host OS or an OS crate supplying sockets | safety | `net::…` | via syscalls |
| `ui` | Win32, Cocoa, X11 or Wayland | safety | `ui::…` | via generated bindings |
| `gpu` | a device and a runtime driver | safety on the host side | `gpu::…` | via SPIR-V/PTX launch |

The graph is a DAG with one root: `core` depends on nothing, `alloc` on `core`, `net` and
`ui` on `core` (+ `alloc` where they own buffers), `gpu` on `core` and `alloc`. A dependency
on `net` from a `#![no_std]` kernel crate is a manifest error (`E-0602`), not a link error
three minutes later.

`vendor/` in this repository is a **hand-written slice** of `core`, `net` and `ui`: enough
item names for `examples/` to check as source text, with no bodies. It is not the library and
does not claim to be — `04 § 7` says so, and `docs/05` never shows it building.

Two crates in `vendor/` are the exception, because they are real code that both engines run:
`math` (vectors, a ray, scalar helpers, a deterministic PRNG) and `cli` (arguments, padded
rows, rules, scientific notation). They are ordinary manifests with `[deps]` the tool resolves
(`04 § 3`), and `examples/raytracer`, `examples/physics` and `examples/http-demo` import them.
Section 10 is the status table: which vendor crate is a library, which is a declaration, and
what each one is allowed to become.

## 2. `core` — the freestanding floor

`core` is the only crate a `freestanding` profile may use. It is `no_std`, `no_alloc`, and
contains no atomics that the target cannot implement (a target without `AtomicU64` does not
have `AtomicU64`; it is not emulated behind a lock).

| Module | Contents | Contract stance |
|---|---|---|
| `core::mem` | `size_of`, `align_of`, `replace`, `swap`, `MaybeUninit` | `#[total]`, no allocation, no panics |
| `core::ptr` | `read`, `write`, `copy_nonoverlapping`, `null`, `addr` | every function is `unsafe(reason:)`, no exceptions |
| `core::option`, `core::result` | `Option`, `Result`, `?` | `#[total]` |
| `core::iter` | `Iterator`, `DoubleEndedIterator`, `ExactSizeIterator`, adapters | `#[total]`; adapters are `#[inline]` and allocation-free |
| `core::num` | `wrapping_*`, `saturating_*`, `checked_*`, `NonZero*` | `#[total]`, no overflow possible by construction |
| `core::atomic` | `AtomicBool/U8..U64/Usize/Ptr`, `Ordering`, `fence` | each access states an ordering (`01 § 12`) |
| `core::sync` | `SpinLock`, `Once`, `Barrier` (no `Mutex` that blocks) | `SpinLock` requires `#[irq_safe]` context or a proof that no interrupt can fire |
| `core::fmt` | `Display`, `Debug`, `Write`, `Formatter`, the `format_args!` machinery | `#[total]` except where the sink fails |
| `core::str` | `Str`, `Chars`, `Utf8Error`, slicing by boundary | `#[total]`; invalid UTF-8 is not constructible except via `unsafe` |
| `core::error` | `Error` trait, `ErrorKind` | `#[total]` |
| `core::time` | `Duration`, `Instant` (monotonic, from a crate-supplied source) | `#[total]`; the clock is injected, never assumed |
| `core::hint` | `unreachable_unchecked`, `black_box`, `spin_loop` | `unsafe(reason:)` for the first, `#[total]` for the rest |

Everything in that table is small on purpose. `core` is the part of the library that a proof
may reason about without a platform model, which is why it has no I/O, no clock of its own,
and no global state.

## 3. `alloc` — the half that needs a heap

`alloc` is `core` plus an `Allocator`: `Box`, `Vec`, `Str` with owned storage, `BTreeMap`,
`BTreeSet`, `Rc`, `Arc` (only where atomics exist), `format!`, `vec!`. Allocation failure is
a value — `try_` variants are the default spelling and `alloc::handle_alloc_error` is the
opt-in abort. A crate that declares `#[no_alloc]` cannot name any of it: the check is on the
call graph, not on the string `Vec` appearing in the source.

Two deliberate omissions. There is no `String` distinct from `Str` — one owned string type,
one borrowed type, no third that differs by an invariant nobody remembers. And there is no
hash map in v1: a hash map means choosing a hasher, a hasher means a security story (HashDoS),
and that is a decision with its own document, not a default.

## 4. `net` — sockets, not a runtime

`net` gives `TcpListener`, `TcpStream`, `UdpSocket`, `Addr`, `IpAddr`, plus `net::poll` with
the v1 readiness model `01 § 12` describes (threads plus `Poll`-style callbacks, no `async`
until M8). It has no executor, no timer wheel, no DNS resolver in v1 — `resolve` is
`E-0001`-shaped laziness, and a resolver is a library that needs a trust decision about
`/etc/hosts` and caching that this repository has not made.

Every socket operation returns `Result<_, Error>` where `Error` is `core::Error` plus a
`WouldBlock` distinction, because "try again" and "it failed" are different control flow and
conflating them is how servers spin.

## 5. `ui` — bindings, not a toolkit

`ui` is generated from declarative interface files (`03 § 4`): `App`, `Window`, `Canvas`,
`Color`, `Event`, `Exit`. It owns no widget tree and no layout engine; a retained-mode widget
crate is an ordinary dependency with its own trust report, and the language does not bless
one. The generated bindings are the only place in the library that may call `unsafe` on
Win32/Cocoa/X11 entry points, each with a reason string, and each reason names the C
documentation paragraph it relies on.

Strings at this boundary are the one place Karat admits UTF-16: `ui` converts `Str` (UTF-8)
to the platform's wide form at the call, in one function, `Str::to_utf16` (allocating) or
`to_utf16_buf` (fixed buffer). No other crate may produce UTF-16, so the conversion is a
grep-able, testable choke point rather than a per-call convention.

## 6. `gpu` — device memory is a type, not a convention

`gpu` is `Device<T>`, `stream`, `upload`, `download`, `launch`, `block_id`, `thread_id`,
`barrier`, `subgroup_*`, and the atomics that a device actually implements. It is the only
crate whose types may appear inside a `#[kernel]`, and the type system refuses a host pointer
in a kernel body (`03 § 5`).

## 7. Versioning and stability

- The library versions with the compiler: `core` 0.x matches `karat` 0.x, and a mismatch is a
  manifest error, not a link error.
- **Source compatibility** within an edition is a promise. **ABI stability** is not: `core`
  is compiled from source with the crate that uses it, and only `#[repr(C)]` types cross a
  library boundary (`03 § 7`).
- Removing an item follows the code-retirement rule of `08 § 4`: deprecated for one edition
  with a `#[deprecated(since, note)]`, then removed.
- `#![no_std]` selects `core` only. There is no `std` to select: `net` and `ui` are named
  explicitly, so a crate's platform requirements are visible in its manifest instead of
  implied by a prelude.

## 8. What is deliberately not in the library

Formatting of floats is in `core::fmt`; a float parser is not (it is 400 lines of subtle
rounding, and it belongs behind a feature gate with its own correctness argument).
`serde`-style serialisation, a regex engine, a TLS stack, an HTTP server, a logging
framework, and a testing framework are all **libraries**, listed in `10 § 2` only as things
the toolchain must be able to build, never as things it ships. The line is: the library
contains what the *language* needs to be usable on a target with nothing else, and nothing
that could be a crate.

## 9. The build-time contract

Every crate above is `#![no_unsafe]` by default with named exceptions listed in its own
manifest, and each crate's trust report is published with the compiler. A user can therefore
read the unsafe surface of their entire dependency graph — which is the point of having five
small crates instead of one large one with a `prelude`.

## 10. What is on disk today, and what it is allowed to become

| Crate | Status | What it is | Usable from | Let it become |
|---|---|---|---|---|
| `vendor/math` | **library** | `Vec3`, `Ray`, `Rng` (31-bit Lehmer, chosen so checked `i64` arithmetic cannot trap), `Disk`, `clamp`, `lerp`, `smoothstep`, `gamma`, `to_byte`, `rad` | `karat run` and `karat build` | `core::math` with a `Mat3`/`Mat4`, and a `#[total]` proof for the vector identities |
| `vendor/cli` | **library** | `arg_or`, `int_arg`, `pad_left/right`, `rule`, `row`, `num`, `fixed`, `sci`, `color`, `bold`, `bar` | `karat run` (`row` takes `[str]`, which `karat build` refuses) | a `cli` crate whose table type is a struct, so the backend can lower it |
| `vendor/core` | declaration | item names the OS example checks against, no bodies | `karat check` only | `core` per § 2, when a solver exists to hold it to its contracts |
| `vendor/net` | declaration | `Conn`, `Request`, `Error`, the `grammar::accepts` logic function | `karat check` only | `net` per § 4, behind two builtins |
| `vendor/ui` | declaration | `App`, `Canvas`, `Color`, `Rect`, `Exit` | `karat run` (the host is `ui.rs`, not this file) | `ui` per § 5, generated per platform |

Two entries in that table are the honest answer to "is there a library yet": `math` and `cli`
are libraries because a program outside `vendor/` imports them and both engines compute with
them; the other three are declarations, and a declaration is a promise the checker keeps, not
a promise the runtime keeps.

What a socket layer would take is small and specific: `tcp_listen(port)`, `tcp_accept(conn)`,
`tcp_read(conn, n)`, `tcp_write(conn, s)` — four builtins in `interp.rs` **and** `cgen.rs`, a
row each in `12 § 8.8`'s parity table, and a fixture in `tests/`. `examples/http-demo` is
already the half above the socket: parse, route, serialise, with the malformed cases as the
test. Until those four exist, a "server" demo would be the interpreter printing what a server
would have said, which is exactly the kind of claim this repository does not make.

The compiled engine took a different route to the same capability, and it is measured: since
`12 § 8.72` the ten Win32 calls are import slots, `12 § 8.73` hands them to Karat source as
`__ws(call, a, b, c, d)`, and `bootstrap/karatn/examples/http-srv.krt` is a real server — three
connections in one accept loop, a request line parsed off bytes, a status decided by comparing the
path (`/health` 200, `/echo` 201, else 404), a response built as text and sent in one write, with
`http-cli.krt` printing the status it parsed off the wire (`12 § 8.75`). The four builtins above
are still the shape `net` should have in *both* engines; what exists today is the compiled half of
the capability and the protocol half in the interpreter, and neither is described as the other.
Since v1.01 the compiled half also frames a request *past* its headers: `keep-srv.krt` reads
`Content-Length` body bytes before it looks at the next request, keeps a cursor so two requests
handed over in one 85-byte write are two requests, and serves one connection until a request says
`close` (`12 § 8.80`), with `keep-cli.krt` reading four answers on one socket and a fifth on a
fresh one. Since v1.02 the socket is in the language and not only in the images: eight builtins —
`tcp_listen`/`tcp_listen6`, `tcp_connect`/`tcp_connect6`, `tcp_accept`, `tcp_read`, `tcp_write`,
`tcp_close` — exist in the interpreter and in the C backend, each answers an `i64` handle drawn from
a table that never reuses a number, and `examples/net-talk` is one program that is both ends of one
conversation over `127.0.0.1` and then over `::1`, printing the same nine lines from `karat run` and
from its binary (`12 § 8.81`). `vendor/net`'s `Conn` bodies call `tcp_read` and `tcp_write` now, and
`is_open` is `self.id != 0` rather than `true`, so the crate is a declaration *with* bodies — still
`karat check` only, because `&mut [u8]`, `?` and `b"…"` are the specification's dialect — and its
`respond` writes a constant head, because choosing a status from the path needs a `&[u8]` → `str`
step the dialect does not have, which is why the compiled engine compares bytes instead
(`12 § 8.75`). Since v1.03 the protocol half is served as well as checked: `examples/http-serve`
reads a request line and headers off a real handle, routes it by comparing the bytes where the
path sits, and writes the answer back — four requests over `127.0.0.1`, the same four over
`::1`, 18 lines identical from `karat run` and from the binary `karat build` writes, and a row
in gate 13's second table (`12 § 8.82`). `examples/http-demo` stays the corpus-driven half on
purpose, because `karatc` and `karatn` compile it and a `tcp_listen` in that file would cost
three engines' worth of coverage to buy nothing the crate does not already prove.

A thread is the same shape one rung up: `__th0(start, param)` is `CreateThread` and `__th1(h)` is
`WaitForSingleObject`, both emitted rather than called through a library, with `__caddr(f)` as the
start address so a program can name a function of its own code (`12 § 8.77`). `bootstrap/karatn/
examples/thread.krt` is the fixture: a worker, a gate it spins on until `main` opens it, and a join
that turns the gate into an order. A thread that allocates is safe since v0.99, when the arena's bump
pointer went behind a spinlock in the import table's spare terminator word (`12 § 8.78`), and
`thread2.krt` is the two-thread measurement. Since v1.05 a program does not need the private two to
reach a second stack: `thread_start(work, arg)` starts a function of the crate on its own stack and
answers a handle, and `thread_join(h)` waits for it and answers the `i64` that function returned —
one number in, one number out, a table of slots that is never reused and grows by doubling, and a
thread the OS refuses runs on the caller's stack instead of failing (`12 § 8.83`). `examples/threads`
is the fixture in both engines: four handles, joined in reverse, printing the same 197 bytes from
`karat run` and from its binary. What a `thread::spawn` still needs is the rest of the library half
— a scheduler, and a decision about what a thread's stack owns — which is why the surface is two
functions and a number rather than a type a library could wrap; the other half, the way two threads
talk, arrived in v1.07 below.

`par_run` is the first thing in the language that uses those two calls on a program's behalf: since
v1.00 it takes `min(cores(), n)` threads and hands each a contiguous run of the `n` pieces, so a
crate that asks for "every core" gets them without writing a gate, a cell or a join, and in `karat run` as well since v1.04 — there each worker gets a fresh interpreter over the same program, its own globals and its own prelude (`12 § 9`)
(`12 § 8.79`). The contract it puts on `work` is the same one a thread would: it may allocate — the
arena is locked — and it may not touch anything another piece also touches. `gpu_run` is still the
serial loop in an image, because there is no `OpenCL.dll` to load.

A channel is that half: `chan_new()` opens a queue and answers a handle, `chan_send(h, v)` appends
one `i64` to it, and `chan_recv(h)` waits for one and answers it — a ring under a lock and a
condition variable in both engines, with no close, no bound and no message type (`12 § 8.84`).
`examples/channels` is the fixture in both engines: `feed` fills a queue and `sink` drains it on two
threads, then `main` fills a second queue and a third `sink` drains it, and both sums must equal the
one a single thread computes — the same 212 bytes from `karat run` and from the binary. A queue two
threads can name is not yet a heap two threads can name: the payload is one `i64`, and a structure
would need a pointer a program can hold across a stack — the next rung, beside the scheduler.

Thread-local storage is the third shape and the one a shared variable fakes: `tls_new()` answers a
slot number that every thread shares, `tls_set(h, v)` writes **this** thread's copy, and
`tls_get(h)` reads it back (`12 § 8.85`). Two threads writing one slot do not see each other's
work, which is the measured claim in `examples/tls`: `main` writes 100, two threads write 200 and
300 into the same slot, and after both joins `main` still reads 100 — a global would print 300.
`tls_new` is the one call here that is safe from any thread (an interlocked increment); the storage
behind a slot is a per-thread vector that doubles from 16, in both engines.

A heap handle is the shape where both the name and the block are shared: `heap_new()` names a
growable block, `heap_push(h, v)` appends one `i64` and answers the new length, `heap_len(h)` and
`heap_at(h, i)` read it back (`12 § 8.86`). A `[i64]` cannot do this — it belongs to the frame that
made it, so two threads hold two arrays; a handle is a number, so both threads reach one block.
`examples/shared-heap` measures it: two threads push 500 numbers each into handle 1, the length is
1000 and the sum read back through `heap_at` is 749500, which is the sum of both threads' work.
Each block carries its own lock and doubles from 8, so neither the number of blocks nor the number
of elements is a capacity a program can run out of.

A scheduler is the fourth shape and the one that removes the join (`12 § 8.87`): `sched_new(n)`
starts *n* workers once (`n <= 0` takes one per core) and answers a handle,
`sched_submit(s, work, arg)` appends the job `work(arg)`, `sched_wait(s)` waits for the queue to
empty and answers how many jobs finished since the last wait, and `sched_stop(s)` drains and
joins. A job is handed one `i64` and its return value is discarded — what a program reads is what
the job wrote into a heap handle — so `examples/sched` submits 200 jobs into a block from four
workers, the wait answers 200, the length is 200 and the sum is 39800, 204 bytes identical from
both engines. `karatc` and `karatn` refuse the four names like the ten before them.

Two names belong to no operating system at all (`12 § 8.88`): `__store8(addr, v)` stores one byte at
an address and `__load8(addr)` reads one back. They are the whole of the machine a `--no-os` image
has — an address space it names itself — and both backends refuse them when there *is* an OS, because
a program the CRT gave a heap to has nothing to say to a raw address. `len` and `byte_at` are the
only other names such an image may call. `examples/no-os` writes `no os, one image`, the four
digits of its byte sum and ` ok` into a 1 MiB window at `0x0000_2000_0000_0000`, reads it back, and
gate 15 maps that image at `0x140000000` and compares the window byte for byte. Since v1.13 the image
is written by two compilers rather than one: `bootstrap/karatn --bare` (the same flag the Rust
backend spells `--no-os`) emits it too, 8,704 B against the Rust backend's 4,608 B, and gate 15 maps
both at the same base and reads the same 24 bytes out of the same window (`12 § 8.90`). `karatc` can
read the crate but not emit it, and since v1.12 it says so by name — `a call to __store8: this unit
declares no function of that name` (`12 § 8.89`).

Since v1.14 that image may also allocate, because it brings the memory with it: a bare image
declares a `.bss` section as its arena (`--arena=BYTES`, 1 MiB unless the build says otherwise),
and `zeros`, `bytes`, `+` on two `str`s, `substr`, `==` on two strings and `push` are all carried
by the Karat-written compiler, each served by a sixteen-instruction bump allocator with no import
behind it (`12 § 8.91`). `examples/no-os-heap` is the crate that measures it — its answer can only
come out right if the same bytes are never handed out twice — and `karat native` still refuses it
by name, because the Rust backend's `--no-os` runtime has no `zeros`.

Since v1.15 that image also begins where its build says: `--entry=NAME` puts `AddressOfEntryPoint`
on a named function instead of on `main`, so one source writes two images that start in two
places — `examples/no-os-entry` writes `MAIN` from one and `ALT!` from the other — while the
evaluator, which has one entry point by definition, still answers `expected` (`12 § 8.92`).

Since v1.16 that image can also say what happened: `println!` and `eprintln!` over a string or a
`{}` are compiled code in a bare image, with the handle taken from the process's own
`StandardOutput`/`StandardError` in the PEB and the write issued as the syscall `WriteFile` ends in —
no import, no CRT, and the same bytes the evaluator writes, which is what `examples/no-os-print`
measures on both streams (`12 § 8.93`). A `number` printed is still refused by name: the byte-at-a-
time writer and the number-to-text conversion are the parts with an import behind them.

Since v1.17 the image itself can be one this repository defines rather than one it borrows:
`--image=flat` writes a 64-byte header — magic `KRTIMG01`, its own length, flags, the base in 64 bits,
the entry as an offset from that base, the lengths of `.text`, `.rdata` and `.bss`, and the mapped
size — and then the bytes, so a byte's file offset *is* its offset from the base and a loader copies
the file and is done. `--base=0xADDR` says where; `examples/no-os` is 8,768 B at `0x140000000`,
`0x400000` and `0x100000000`, and the images differ only in the bytes the base is written in. A
header with no import table is refused without `--bare`, in one sentence and exit 65, and the default
PE path is byte-identical to v1.16's (`12 § 8.94`).