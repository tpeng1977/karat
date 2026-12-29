# 03 — Targets, the OS, the network, the window, the GPU

A language that cannot be used to write the thing it runs on is a library, not a systems
language. This document fixes what "runs everywhere" means concretely, and turns "can do
all things C++ can do" into a table with a decision per row.

## 1. Targets

A target is `(arch, os, env, abi, features)` plus a **platform model** and a syscall
contract file. Everything the verifier says is relative to that pair, and the pair's hash
is in the artifact's build id.

| Target | Backend | Model | Use |
|---|---|---|---|
| `x86_64-unknown-linux` | llvm, karatver | `x86-64` + Linux 6.18 syscalls | services, GUI, general |
| `x86_64-pc-windows-msvc` | llvm | `x86-64` + Win32/NT subset | GUI, services |
| `aarch64-unknown-linux` | llvm | `aarch64` + Linux syscalls | servers, phones |
| `aarch64-apple-darwin` | llvm | `aarch64` + Mach subset | GUI |
| `x86_64-unknown-none` | karatver | `x86-64` + our kernel ABI | our OS |
| `aarch64-none-elf` | karatver | `aarch64` + our kernel ABI | our OS, boot |
| `riscv64gc-unknown-none-elf` | karatver | `riscv64` + our kernel ABI | our OS, `no_mmu` |
| `spirv-unknown-vulkan` | `spirv` | SPIR-V 1.6 validator | GPU compute |
| `nvptx64-nvidia-cuda` | `ptx` | PTX ISA | GPU compute |

Model files live in `models/<name>/` as machine-readable descriptions with a version, a
hash, and a test corpus of real traces. `karat target add` records the new pair in
`Karat.lock`; changing a model version invalidates cached proofs for that target only.

Cross-compilation is the default, not a feature: a Linux host builds every row above with
no toolchain gymnastics beyond the backend's own requirements. GPU and Apple rows need
their vendor toolchains only at link time.

## 2. Writing an OS

The `freestanding` profile is first class:

```karat
#![no_std]
#![no_main]
// NOT `#![no_unsafe]`: a kernel needs MMIO, so escapes are expected here. What is
// mandatory is that each one names the hardware fact that makes it sound.

use core::arch::x86_64::{hlt, outb};
use core::fmt;

#[entry]
fn _start(handoff: &Handoff) -> ! {
    let mut frames = Frames::new(handoff.free_start, handoff.free_end);
    klog!("karat: booted, {} pages free", frames.free_count());
    match frames.take(1) {
        Some(base) => klog!("karat: first page at {:#x}", base),
        None => halt("no memory"),
    }
    loop {
        hlt()
    }
}

#[no_return]
#[spin]
fn halt(why: &str) -> ! {
    klog!("karat: fatal: {}", why);
    loop {
        hlt()
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! { halt("panic") }
```

`Handoff` is the kernel ABI's boot struct (`free_start`, `free_end`, and the memory map),
defined in `models/ours/kernel.abi` — the same file a driver is verified against, which is
why the type is in scope without an import in the freestanding profile. The full working
version of this crate is `examples/hello-os/`.

- No runtime, no unwinding, no TLS unless asked for; `#[alloc_error_handler]`,
  `#[global_allocator]` and `#[panic_handler]` are ordinary items.
- Interrupts are declared, not discovered: `#[interrupt]` marks a handler, its body must be
  `#[irq_safe]` (`01 §4`), and the vector table is an ordinary `#[link_section]` array built
  at comptime. A handler that allocates fails `check` before it fails in an interrupt.
- The `freestanding` profile forbids `std` and anything that blocks in an interrupt
  context; `#[irq_safe]` is checked, not advised.
- `asm!` is typed: operands are constrained, clobbers are declared, and an `asm` block with
  a contract is verified against it (Rattle's `asm fn` model), otherwise it is an axiom in
  the report.
- Our OS's kernel ABI is a versioned interface in `models/ours/kernel.abi`: syscall
  numbers, register conventions, and the user/kernel boundary's ownership transfer rules.
  A driver crate can therefore be *proved* against the kernel it runs in, which is the one
  claim neither Rust nor C++ can make.

The self-hosted milestone is a boot image that gets to a shell: bootloader → paging →
interrupts → timer → serial console → a small shell, every crate `#[no_alloc]` except the
shell's one arena, and the shell itself written in Karat. A bare image already carries the pieces below that list: it prints a number (`12 § 8.101`),
keeps a heap and gives memory back (`§ 8.91`, `§ 8.96`), holds a task table (`§ 8.100`) and —
since v1.23 — runs a second context of its own and switches stacks to reach it, with no
operating system in the way (`§ 8.103`), and since v1.24 ends one and hands control back to its
parent, so three nested contexts run on three stacks and a finished one says so in its handle
(`§ 8.104`), and since v1.25 walks three of them in a run queue with a quantum (`§ 8.105`) — a
quantum of work and not of a timer, because the ring boundary is measured rather than assumed:
`cli`, `hlt` and `sti` each end a ring-3 process with status 0xC0000096. Since v1.26 that
boundary has a second number in it: `lidt` and `sidt` are lowered, the table is ordinary memory a
crate builds 256 gates at a time (`examples/no-os-idt`), `lidt` ends a process with **0xC0000096**
and `sidt` ends it with **0xC0000005** — the instruction ran and its store faulted, so this
machine does not enforce UMIP and a process may *read* the table it may not install (`§ 8.106`). Since v1.27 a crate writes a *gate* into that table — selector 8, type `0x8E`, the
live code address of a handler taken from `__caddr`, six zero bytes — and reads all sixteen back,
after a byte-by-byte probe that establishes `__bptr` named the block the crate declared; the
install is still 0xC0000096, and the difference from v1.26 is what that status now excludes:
the address is mapped and the bytes are right, so the refusal is about ring 0 and not about the
table (`§ 8.107`).
Since v1.28 the reverse instruction is lowered as well: `iretq` is `48 CF`, bare images only, and it
pops five words — RIP, CS, RFLAGS, RSP, SS — and *moves the stack pointer with them*, which no
instruction before it in this layer did. `examples/no-os-iret` makes the machine pop a frame the
crate wrote: `__ctx_switch` enters a function on a stack inside the crate's own block, the crate
writes the five words at `h0 - 976` and prints both word indices before the switch, and control
lands in a second compiled function on an RSP the crate chose, returns to a third, and ends at
0xC0000096 — while the one-instruction probe is 7,168 B and ends at 0xC0000005, because the
instruction executes at ring 3 and faults on the frame it found (`§ 8.108`).
Since v1.29 the register that would make that table live is lowered too: `lgdt` is `0F 01 10` —
`/2` in the same `0F 01` family as `lidt`'s `/3` and `sidt`'s `/1`, and one code path with a nibble
at the end — and a crate writes the table a kernel keeps: ten descriptors laid out where this
process's own selectors already point (`0x33` is descriptor 6, `0x2B` descriptor 5), ring-0 code and
data at 1 and 2, and a sixteen-byte 64-bit available TSS at 8 and 9 whose base is an address the
crate computed and reassembled from the bytes it wrote. `examples/no-os-gdt` prints every descriptor
back, takes `limit 79` from `len(g)` rather than from a literal, and ends at **0xC0000096**; the
one-instruction probe — `lgdt(0)`, 7,168 B — ends at the *same* 0xC0000096, because address zero is
never read, and that is the finding v1.28's `iretq` probe could not produce: at ring 3 a privilege
fault is decided before the operand (`§ 8.109`).
What the milestone still wants is what the list names: a bootloader, paging, the installation of
an interrupt table and of a descriptor table at ring 0, `ltr` with a ring-0 TSS stack behind it, a
timer, and a ring-0 `iretq` (`§ 8.108`, `§ 8.109`).

## 3. Network services

Nothing special is needed: sockets and listeners as in `std::net`, threads plus readiness
callbacks (`Poll`-style) for concurrency, and contracts on the protocol parser. There is no
`async`/`await` in v1 (`01 § 12` explains why); a work-stealing executor would be a library
written in Karat once threads are proved, not a language feature. Two Karat-specific
advantages:

- `#[no_alloc]` on the hot path is enforced, so a "zero-allocation" claim is a compile
  error rather than a benchmark note.
- A parser's contract is a specification a fuzzer can be checked against: `ens { parse
  rejects iff the grammar rejects }` with `req` on the buffer length. The `net-service`
  example shows the shape.

```karat
pub fn parse(buf: &[u8]) -> Result<Request, Error>
    req { len(buf) <= 16 * 1024 }
    ens { result.is_ok() == grammar::accepts(buf) }
    ens { result.is_ok() -> len(result.unwrap().body) <= len(buf) }
```

## 4. GUI

The language does not ship a toolkit, and should not: GUIs are won by decades of widgets,
not by a type system. Karat ships the *interface* to the platforms' own stacks:

- `karat-ui` generates bindings for Win32, Cocoa, X11, Wayland and (optionally) a
  GPU-composited canvas, from declarative interface files, so the bindings are typed,
  versioned, and safe by construction.
- An event loop is an ordinary `#[total]`-free function: it blocks, so it is
  `#[no_alloc]`-checked where it matters and `#[unconfined]` where it prints.
- The retained-mode widget crate lives outside the language's correctness story: it is a
  library, and its trust report says so.

```karat
use ui::{App, Canvas, Color, Exit};

fn main() -> Exit {
    let app = App::new("hello-gui", 720, 470);
    app.on_draw(|canvas: &mut Canvas| {
        canvas.fill(Color::rgb(0x1b, 0x1d, 0x21));
        canvas.text_centered(canvas.bounds(), "Hello, World!", 44.0, Color::WHITE);
    });
    app.run()
}
```

That is the honest position: a GUI hello world in Karat is a library call, not a proof, and
what Karat adds is that the event loop and the buffer handling around it are checked.

## 5. GPU

```karat
use gpu::{block_id, thread_id, Device};

#[kernel(block = 256, grid = |n| (n + 255) / 256)]
pub fn saxpy(n: usize, a: f32, x: &Device<f32>, y: &mut Device<f32>)
    req { len(x) >= n }
    req { len(y) >= n }
{
    let i = block_id() * 256 + thread_id();   // not `thread_id()` alone: every block
    if i < n {                                // would write the same index
        y[i] = a * x[i] + y[i];
    }
}
```

Three things in that snippet are the whole GPU story: `block_id() * block + thread_id()`
is the only correct index expression and the linter has an opinion about it; `Device<T>` is
a distinct memory space, so a host pointer cannot appear in a kernel at all; and `grid` is a
`#[logic]`-compatible closure that must be proved to cover `n`, which is the *launch
contract*. The host side is symmetric:

```karat
let x = stream.upload(&vec![1.0f32; n])?;
let mut y = stream.upload(&vec![2.0f32; n])?;
stream.launch(saxpy, n, 2.0, &x, &mut y)?;
let out = stream.download(&y)?;
```

- Every launch is fallible and every transfer is explicit; `upload`/`download` are the only
  way data crosses the boundary, so a "the kernel saw the host buffer" bug is not
  expressible. Timing and overlap (streams, events) are library concerns, not proof ones.
- Backends: SPIR-V 1.6 and PTX, both validated by the vendor's validator as a
  belt-and-braces check on our own emitter.
- Numerics inside a kernel are **not** proved: floating point is a `Float` type with
  documented rounding, contracts over it are allowed but the report marks device code
  unproved. Proving GPU numerics end-to-end is a research project; claiming it would be
  dishonest.

**What exists today, and what is still the design above.** The surface in the snippets —
`#[kernel]`, `Device<T>`, `stream.upload/launch/download`, `block_id()`/`thread_id()`, SPIR-V
1.6 and PTX — is a *plan*, and `karat build examples/gpu-kernel` still refuses it. What is
implemented and measured is smaller and real (`12 § 9`): `gpu_run(lo, hi, chunks, work)` hands
one `i64 → i64` chunk function to the same C emitter in device mode, the result is one OpenCL
1.2 program with one `__kernel` entry point, and the runtime loads `OpenCL.dll` at run time and
falls back to `par_run` on any failure. The bottom bullet above — *device numerics are not
proved* — is the one that also holds for `gpu_run`: it emits unchecked arithmetic, and says so.

**NPU.** There is no NPU path in this design that is anything more than a name, and this
document will not pretend otherwise: no vendor runtime is targeted, no graph compiler, no
quantised execution model. What the implementation *does* provide is the place such a device
would appear — an OpenCL device a driver exposes as `CL_DEVICE_TYPE_ACCELERATOR` is picked by
the loader's second tier and runs the same kernel path as a GPU. On the machine this was
developed on, that tier is empty: the box has a discrete GPU and an integrated one, and no NPU.
A language that claims NPU support without a device to measure it on is writing a brochure, and
the first thing a reader should ask for is the measurement.

### 5.1 The AI ladder — CPU, GPU, NPU, TPU as rungs of one call

`00 § AI compute` is where the goal lives; this is what it asks of the targets. The rule is that
the four processor classes are **rungs of one call**, not four programming models:

```karat
let out = accel_run(n, |i| a[i] * b[i] + c[i])?;   // the design; `gpu_run` is today's shape
```

- **Every rung must accept the same function.** A rung that needs a different source — a
  different dialect, a different build, a hand-written shader kept in sync by hope — is not a
  rung, it is a second program, and it will drift.
- **Every rung must be chosen by measurement, and every refused rung reported.** The choice is
  the loader's, printed with its reason: no device, no driver, wrong type, unsupported operator.
  Silence about a rung that was skipped is how a benchmark becomes a lie.
- **The compiler, not the runtime, is where the work goes.** Fusion, tiling, bounds, the memory
  plan and the proof that the grid covers the domain are compile-time obligations here; a
  framework does the same work at run time, on every call, through a dispatcher, and that is the
  cost the design is trying to remove.

What each rung requires of a target, and where it stands:

| rung | the compiler owes it | today |
|---|---|---|
| CPU | SIMD of the host's width, a thread pool that steals work rather than a fixed fan-out, cache blocking chosen by the same range analysis that proves indices | `par_run` fan-out, `cores()`, no SIMD, no pool (M10) |
| GPU | SPIR-V 1.6 for the portable rung and PTX for the vendor-specific one, `Device<T>` separation, `f16`/`bf16`/`i8` | one OpenCL 1.2 path via `gpu_run`, `i64` chunks only |
| NPU | an operator-level lowering — convolutions, matmuls, activations as *named* operations the vendor graph compiler can map to its fixed-function units; a scalar kernel on an NPU is a slow CPU with extra steps | nothing. The loader's second tier takes a `CL_DEVICE_TYPE_ACCELERATOR` device and runs the generic kernel path on it; this box exposes none |
| TPU | a bridge to a graph compiler's C API (the XLA/PJRT-shaped rung), an operator set with quantised types, and a device to measure it on | nothing, and no claim |

Three consequences worth writing down before the work starts, because each one is a place this
design can honestly fail:

1. **The TPU rung is a bridge, not an emitter.** A systolic array is not programmed in machine
   code; it is programmed by handing a graph to a compiler that owns the schedule. Karat's
   contribution there is the front half — one language, checked contracts, a graph the vendor
   compiler will accept — and the trust report must mark the back half as trusted-by-vendor.
   Writing a PTX-style emitter for a TPU would be a category error, and this document will not
   propose one.
2. **Numerics are where the advantage evaporates.** A framework's kernels are hand-tuned per
   device by the vendor; a compiler that emits portable code and proves its bounds will lose on
   a matrix multiply until it learns the same tricks. The honest goal is "no dispatcher, no
   interpreter, and within reach of the vendor library on the shapes users actually run" — and
   the receipt says which shapes were measured.
3. **One device is not a portability claim.** Every number this repository publishes is from
   one machine with one GPU. A rung that has run on one device is evidence about one device.

### 5.2 How fast is fast enough — a requirement, per rung

The ladder in `5.1` is a list of processors this language intends to use. A list is not a
requirement; a number against a named baseline is. `12 § 10` holds the optimizer's requirements
and its measured ratios; what belongs *here* is the part a target owes, because a target that
cannot state its own speed cannot be chosen for a workload.

| Rung | What this target owes | Where it is measured | Status |
|---|---|---|---|
| CPU, direct backend | within 1.5× of `gcc -O3 -march=native` on scalar integer code, 1.1× on addressing-bound kernels and on call-bound code | `bench/arith`, `bench/sieve`, `bench/matmul`, `bench/calls`; `12 § 10.3` | 3.6× / 2.0× / 1.3× / 1.3× — the first two are unfinished |
| CPU, C route | is `gcc -O3`; the requirement is that it accepts what the direct backend accepts, not that it is fast | `karat build` on the same four crates | met by construction |
| CPU, all cores | `par_run` uses every core the host reports, and the receipt says how many | `examples/compute`, `cores()` | met (`12 § 9`) |
| GPU | the kernel runs on the device, not on a fallback that reports the device's name | `examples/accel` prints the same sum from 1 core, 12 threads and the GPU | met, one device, one vendor runtime |
| NPU | nothing claimed until a device exists to claim it on (`5.1`) | — | nothing |
| TPU | a bridge, and the bridge is the deliverable (`5.1`) | — | nothing |

Two rules make the table above a requirement rather than a scoreboard:

1. **A ratio is against a compiler, not against a language.** `gcc -O3 -march=native` on the
   same source, same machine, same run, is the only denominator that means anything. A claim of
   the form "fast" without it is a marketing sentence in a specification's clothing.
2. **The direct backend's job is to be within reach, not to win.** It exists so the language can
   reach machine code with no other compiler in the chain — that is `12 § 8.9`'s claim, and it is
   a *correctness* claim. Losing to `gcc` by 1.3× on a call-bound kernel costs nothing that
   matters; losing the fixpoint would cost everything. Which is why the ceilings in `12 § 10.3`
   are ceilings and not goals: they are the line above which a reader should stop trusting this
   backend for compute, and they are deliberately generous.

## 6. The C++ parity matrix

"Can do all things C++ can do" is meaningless without a list. Every row has a decision:
**native** (a language mechanism), **bridge** (reachable through the C ABI with an axiom),
or **refuse** (deliberately absent, with a reason).

| C++ facility | Karat decision | Mechanism / reason |
|---|---|---|
| RAII, deterministic destruction | native | `Drop`, `#[derive(Drop)]`, linear-by-default |
| Templates, specialization | native | generics + `#[monomorphize]` + `comptime` |
| `constexpr`/`consteval` | native | `const fn`, `comptime { }`, sandboxed build-time IO |
| Operator overloading | native | `impl Add`, `impl Index`, explicit only |
| Custom allocators, arenas | native | `Allocator` trait, `alloc` blocks, `#[no_alloc]` enforcement |
| Placement new, `aligned_storage` | native | `MaybeUninit`, `ptr::write`, `#[repr(align)]` |
| Unions, bitfields, packed structs | native | `unsafe(reason:) union`, `#[repr(P)]` bitfields, `#[repr(packed)]` |
| Multiple inheritance | native (as composition) | traits + named impls + explicit delegation; no vtable diamond |
| Virtual dispatch / RTTI | native | `dyn Trait`, explicit `TypeId`; no `dynamic_cast` |
| Function pointers, callbacks | native | `fn(..) -> T` carrying effects in the type; no nullable function value |
| Threads, TLS, `thread_local` | native | `core::thread`, `#[thread_local]`, TLS model chosen per target |
| Structured bindings, multiple returns | native | tuples and exhaustive destructuring |
| Coroutines, `co_await` | native (M8) | `#[coroutine]` + explicit `suspend` points lowered to one state machine that every backend implements; the executor is a library, and nothing allocates unless the coroutine is `#[alloc]` |
| Dynamic loading, plugins (`dlopen`/`LoadLibrary`) | native (M8) | `unsafe(reason:) lib::open` plus a typed vtable handshake; the plugin's ABI version is the axiom in the receipt |
| Reflection over declarations | native (M8) | `comptime` over `#[reflect]` metadata; reflection is compile-time only, so no runtime type object exists to be lied to |
| Extended floats (`long double`, `_Float128`, decimal) | native | `f80`/`f128` only where the target has them, `core::Decimal` otherwise; no silent widening |
| Process entry, argv/env, exit codes | native | `#[entry] fn main(argv: &[Str]) -> Exit`; no hidden runtime init |
| C varargs (`...`, `printf`) | bridge | `#[varargs] extern "C"` only; not expressible in a Karat function, so the ABI is where it lives |
| Exceptions, unwinding | refuse | `Result` + `#[no_panic]`; unwinding breaks the freestanding profile |
| `setjmp`/`longjmp`, computed `goto` | refuse | `Result` and `#[coroutine]` cover both uses; unstructured jumps make the loop obligations unprovable |
| `volatile`, MMIO | native | `Volatile<T>`, `unsafe(reason:)` for the window |
| Inline asm, intrinsics | native | typed `asm!`, SIMD intrinsics, `asm fn` with contracts |
| SIMD | native | `Simd<T, N>` with lane-wise specs |
| Linker scripts, sections, symbols | native | `Karat.toml` `[[link]]`, `#[link_section]`, `#[no_mangle]` |
| Preprocessor macros | native (different) | hygienic `macro` + `comptime`; no textual include |
| Headers / separate compilation | native | COR interfaces (`.cori`), content-addressed |
| C ABI interop | native | `extern "C"`, `#[repr(C)]` |
| C++ ABI interop (classes, templates) | bridge | generated headers + `extern "C++"` shim crate; axiom in report |
| COM / WinRT | bridge | generated bindings from `karat-ui` interface files |
| CUDA / HIP | native | `#[kernel]`, `Device<T>`, PTX/SPIR-V backends |
| `#include`-based build systems | refuse | manifests only; `karat` owns the graph |
| Undefined behavior as an optimization license | refuse | UB is either proved absent or the block is a reported axiom |

Of the 32 rows: 25 native, 3 bridge, 4 refused for stated reasons (exceptions and unwinding,
`setjmp`/computed `goto`, `#include`-based build graphs, and UB as an optimisation licence).
Every refusal names the mechanism that replaces it, because "as versatile as C++" means the
*use case* is reachable, not that the syntax is copied.

Twenty-two of the 25 native rows are accepted design today; three are marked `(M8)` and are
design commitments with a milestone, not shipped mechanisms — `00 § Milestones`. A row marked
`(M8)` that is not native by M8 has to be rewritten as bridge or refuse, in public, with the
reason. That is the difference between a matrix and a wish list.

The refusals are why Karat can make promises C++ cannot: if UB were allowed to mean anything,
no contract would be worth writing.

## 7. ABI, FFI, and panics

Everything above is about *reaching* a platform. This section is about what crosses the
boundary, because "no undefined behaviour" ends where a foreign frame begins.

### 7.1 What is ABI-stable

| Exported or imported | Guarantee |
|---|---|
| `#[repr(C)]` structs, unions, enums with `#[repr(C)]`/`#[repr(uN)]` | layout is the platform's C ABI, field by field, and is the same in every Karat edition |
| `extern "C"` functions with `#[no_mangle]` | name is the symbol name; signature is the C ABI's |
| `#[repr(bitfields)]` | bit allocation is the target's, stated per target in `§ 1` |
| everything else (generics, `Str`, `Vec`, `Option<T>` niche encodings, trait objects) | **not stable**, never crosses a library boundary that was not built together |

The niche encodings (`Option<&T>` is one pointer wide) are a documented *representation*
fact for optimisation, not an ABI promise: code that depends on them at an FFI boundary is
`E-0603`, a hard error rather than a subtle corruption. A stable niche is exactly the kind of
guarantee a language should be able to withdraw.

### 7.2 Calling conventions

`extern "C"`, `"C-unwind"`, `"sysv64"`, `"win64"`, `"aapcs64"`, `"fastcall"`, `"vectorcall"`,
and `"karat"` (the default, unspecified and versioned with the compiler). Each target accepts
only the set its ABI defines; anything else is `E-0102` at the item, not a linker error.

### 7.3 Mangling

A Karat symbol is `_ZN<crate>$<item>$<hash>` where `hash` covers the item's full signature
(generic arguments included) and the edition. It is deterministic, documented, and stable
within an edition — but not across editions, which is why `#[no_mangle]` exists for the cases
that need it. `karat build --demangle` and the debugger plugins use the same function, so a
backtrace and a symbol table never disagree.

### 7.4 Panics

| Profile | `panic!` behaviour | `#[no_panic]` |
|---|---|---|
| `host` | unwind to the nearest `catch_unwind`, or abort if none | checked, transitively |
| `freestanding` | abort with a message through the crate's sink | checked, and the check is stronger: no unwinder exists |

An unwind never crosses an `extern "C"` boundary: a panic inside an `extern "C"` function is
`E-0305` unless the function is declared `"C-unwind"` and the caller proved it catches. That
is the C++ `noexcept` problem solved by making the exception *visible in the type* instead of
a promise in a comment.

### 7.5 C and C++ interop, concretely

`karat bind <header.h>` (M5) runs a real C preprocessor, then emits a `.cori` interface plus
`extern "C"` declarations and a `#[repr(C)]` mirror for every struct it can lay out. What it
cannot lay out — a struct with a C++ base class, a template it cannot instantiate — becomes a
declared gap in the interface file, and a call through that gap is `E-0604`. The generated
file is checked in, so a header change is a reviewable diff rather than a silent rebuild.

For C++ specifically, the bridge is a shim crate: hand-written `extern "C"` functions around
the C++ objects, compiled by the system's C++ compiler, plus a `.cori` declaration of what
the shim does. Every shim function is an axiom in the trust report with a hash, because a C++
constructor can do anything and no amount of declaration changes that.

### 7.6 Dynamic linking and plugins

Static linking is the default on every target. `cdylib` output and `lib::open` (M8) exist for
plugins, and a loaded library's vtable is checked against the interface hash of the `.cori` it
claims to implement: a mismatched plugin is refused with `E-0605` before a single function
pointer is called. That check is the entire reason plugin loading can be offered at all
without turning the receipt into fiction.

### 7.8 Visibility, position independence, TLS, and stacks

Four things every systems language needs to state and most forget:

- **Symbol visibility.** `pub` is Cargo-style visibility inside a crate, not a symbol
  attribute. A symbol is exported only if it is `#[no_mangle]`, `pub extern "C"`, or compiled
  into a `cdylib`; everything else is local to the artifact. `#[visibility(hidden|protected|
  internal)]` maps to the ELF/COFF/Mach-O category a linker script or a plugin may need.
- **Position independence.** Artifacts are PIC by default on every target that has it
  (`-fPIC` equivalent, no knob in v1), so a static library can be linked into a shared object
  later without a rebuild. `freestanding` kernels may opt into `[[link]] pic = false`, and the
  receipt records the choice, because a non-PIC kernel is a fact a bootloader cares about.
- **TLS.** `#[thread_local]` uses the target's model (`local-exec` for static binaries,
  `initial-exec` otherwise; `global-dynamic` behind the flag). A `freestanding` target without
  a TLS base register refuses `#[thread_local]` at compile time (`E-0102`) rather than
  generating a null dereference.
- **Stacks.** The default main-thread stack size is the platform's (8 MiB on Linux, 1 MiB on
  Windows). `#[thread(stack = 64 * 1024)]` sets it for spawned threads; a freestanding entry
  point declares its stack in the linker script, and `karat build` checks that the declared
  region is at least `stack_usage + redzone` for the whole call graph — a stack overflow in a
  kernel is not a panic, it is a corrupted frame, so it gets an obligation (`E-0710`'s
  `invariant` class at M2, `stack` at M1).

None of this is exotic. It is the set of questions a linker will otherwise answer for you,
silently and differently on each target.

### 7.9 What M8 must not break

Coroutines, plugins and reflection are the three `(M8)` rows of `§ 6`. None of them may add a
runtime that a `freestanding` crate is forced to link, and none may change the ABI rules in
`§ 7.1` — a coroutine is a `#[repr(karat)]` struct like any other, and a plugin is a table of
`extern "C"` pointers with a hash in front of it.

