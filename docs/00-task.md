# 00 — The task

## Mission

Build **Karat**, a single language and toolchain in which one codebase can be a boot
loader, a device driver, a network service, a GUI application, or a GPU kernel — with
Rust's ownership discipline, Rattle's machine-checked contracts, and C++'s access to
every target and every ABI.

The deliverable is not a paper. It is a tool you can run: `karat new`, `karat check`,
`karat prove`, `karat trust`, `karat build`, `karat target`, `karat diff`.

Two constraints shape every decision below, and they are different in kind:

- **Versatility is the point.** Karat must be usable for everything C++ is used for, in the
  same language: OS kernels, drivers, services, network stacks, GUIs, GPU kernels, plugins.
  `03 § 6` is the 32-row list that makes "as versatile as C++" checkable instead of
  rhetorical; a capability C++ has and Karat cannot reach — natively or through a named
  bridge — is a defect, not a non-goal.
- **Resources belong to the user, not the design.** The numbers in this document that look
  like caps are the development box's quota (see `§ Budget`). A shipped toolchain must use
  every core and every byte the host has.
- **AI compute is the workload that decides whether any of this was worth doing.** The machine
  an AI system runs on is not a CPU with an accelerator bolted on; it is a CPU, a GPU, an NPU
  and a TPU, each with its own memory space, its own execution model and its own vendor
  runtime, and today each one is programmed in a different language through a different
  framework. Karat's wager is that *one* language, with *one* set of contracts, compiling
  straight to each of them, is not merely tidier — it is faster, because the layers that stand
  between a program and the silicon are where the time goes. `§ AI compute` states that claim
  as five things that can be measured, and says which of them exist today.

The AI constraint is new in this revision and it changes the ordering of the work, not the
kind of work: the same mechanisms — ownership, contracts, one AST, several backends, no
runtime — are what an accelerator stack needs, and `§ AI compute` is where that stops being
an assertion and becomes an exit criterion.

## Canonical numbers

Every count in this repository comes from this table. If a document disagrees with it, the
document is wrong; if a measurement disagrees with it, this table is wrong and the
measurement wins.

  Quantity   Value   Where it is defined  
 --- --- --- 
  targets   9 (x86-64 ×3, aarch64 ×3, riscv64 ×1, SPIR-V, PTX)   `03 § 1`  
  code generators   3 (`llvm`, `karatver`, `cranelift`) + 2 GPU emitters, plus the shipped `c` backend that emits C for the system compiler   `02 § 4`, `12 § 1`  
  obligation classes   11   `02 § 2`  
  crate kinds for `new`   8 (`bin lib os kernel service net gui gpu`)   `04 § 8`  
  modes   2 (`safety`, `proved`)   `01 § 10`  
  dialects   3 (`safety`, `proved`, `bridge`)   `01 § 10`  
  C++ parity rows   32: 25 native, 3 bridge, 4 refuse (3 of the native rows are `(M8)`)   `03 § 6`  
  diagnostic codes   35 error codes (10 implemented) + 6 warnings (2 implemented); bands in `04 § 6`, semantics in `08 § 4`   `04 § 6`  
  `tools/karat` size   17,832 lines, 11 files, 0 dependencies (`cgen.rs` 7,225 of them: the `c` backend with interval, trip-count, index-read/write, thread/channel/thread-local/shared-heap/scheduler/device and window codegen — the GDI host, the canvas methods, the closure-to-function-pointer rule and the PNG writer are C text in that file; `native.rs` 3,467: the direct backend — x86-64 encoder, code generator, PE32+ writer, a runtime made of instructions, and the `--no-os` construction that emits an image importing nothing (`12 § 8.88`); the rest is the front end, the evaluator, the window host and the PNG writer)   measured: `Get-ChildItem src/*.rs`; `11 § 1`, `12 § 5`, `12 § 7`, `12 § 8.9`, `12 § 8.23`, `12 § 9`  
  fixture crates   6, one per implemented error class; each checked in both renderings   `tests/README.md`  
  accelerator paths   1 measured, 0 claimed: `gpu_run(lo, hi, chunks, work)` → one OpenCL 1.2 program per launch, the loader taking a GPU, then a `CL_DEVICE_TYPE_ACCELERATOR`, then falling back to `par_run`; plus `cores()` and `par_run` on the CPU. No NPU path, no TPU path, and no accelerator tier exposed by this box   measured: `12 § 9`; `03 § 5`; `00 § AI compute`  
  example crates   38, all check-clean; 17 of them (`cli-demo`, `index`, `net-talk`, `http-serve`, `accel`, `compute`, `parallel`, `threads`, `channels`, `physics`, `http-demo`, `gui-demo`, `raytracer`, `tls`, `shared-heap`, `sched`, `vec`) also build and run natively, and the twenty-first (`no-os`) builds a freestanding image with `karat native --no-os` that gate 15 maps at `0x140000000` and calls — and since v1.13 the same crate is built by `bootstrap/karatn --bare`, whose 9,728-byte image the same gate maps at the same base and finds writing the same 24 bytes (`12 § 8.90`); the twenty-second, `no-os-heap`, is built by that compiler too — a 10,752-byte image with a third `.bss` section as its own arena, where `zeros`, `bytes`, `+`, `substr`, `==` and `push` are served without an import: 320 B of the 1 MiB arena used, and 16 bytes read back three ways (`12 § 8.91`); the twenty-third, `no-os-entry`, is the crate that exists to be built twice — `karatn --bare --entry=alt` starts the same source at `alt` instead of `main`, and gate 15 calls both images in the same window and reads `MAIN` from one and `ALT!` from the other, entries `17F5` and `192F` in two images of the same shape (`12 § 8.92`); the twenty-fourth, `no-os-print`, is the one that proves a bare image can print: `karatn --bare` builds it into an 8,192-byte image with no import table whose entry point writes 43 bytes on stdout and 28 on stderr — the crate's own `expected` and `expected-err`, byte for byte, and the same bytes `karat run` and the `karat build` binary write, because the handle is the process's own `StandardOutput` out of the PEB and the write is the syscall `WriteFile` ends in (`12 § 8.93`); the twenty-fifth and twenty-sixth are the two halves of a kernel's first sentence — `no-os-clock`, whose 8,256 B flat image reads the counter twice around a 200-turn spin and writes `15428` into the window, which gate 15 maps at `0x140000000` and reads back, and `no-os-halt`, whose 8,256 B flat image carries one each of `in al, dx`, `out dx, al`, `hlt`, `cli` and `sti` and ends in a wait whose only exit is the wait again — a claim about bytes, not about running (`12 § 8.95`); the twenty-seventh, `no-os-free` (v1.19), is the crate that gives memory back: a size word in front of every block, a first-fit list of the blocks `free` hands over, and `arena_used()` as the count that shows what the list was worth — 12,864 B, window `0:8P00NNGC`, bump 592 (`12 § 8.96`); the twenty-eighth, `no-os-mark` (v1.20), is the reclaim a request handler needs: `arena_mark()` is the address the next object will start at and `arena_release(mark)` puts the bump pointer back there and empties the list — 12,864 B, window `0:88@8BV6P`, bump 464, built at `0x150000000` because a gate host maps one base once, and called by a child of its own (`12 § 8.99`); the twenty-ninth, `no-os-tasks` (v1.21), is the pair put in a loop: two 64-byte tables the scheduler keeps for the whole run, four tasks, three rounds, and one mark, one `zeros(8 + 4t)`, one sum and one release per turn — 12,352 B, window `4H@P2T0F=;`, bump 144, built at `0x160000000` and called by a child of its own, and the one number the first run corrected: `arena_mark()` is an address, so the crate prints the difference of two marks and not a mark (`12 § 8.100`); the thirtieth, `no-os-num` (v1.22), is the crate whose whole claim is a number on a console — nine shapes in one program (zero, 41, −7, a million, `i64::MAX`, `i64::MIN`, two comparisons and a 5,050 that needs a loop), an 8,704-byte bare image with no import table whose `.text` carries **four `syscall`s, three writes and one exit**, and 74 bytes on stdout identical from the evaluator, from the `karat build` binary and from the image that imports nothing (`12 § 8.101`); the thirty-first, `no-os-ctx` (v1.23), is the crate whose claim is a *suspension*: `__ctx_new` builds a stack of its own out of the arena and `__ctx_switch` stops one context and resumes the other by saving six registers and a stack pointer — two contexts take turns, 9,216 B of bare image, 34 bytes on stdout (`r0 0 / w0 40 / r1 5 / w1 41 / r2 10 / w2 42`, byte for byte with `expected`) and **exit status 3**, which is the value the second context returned (`12 § 8.103`); the thirty-second, `no-os-super` (v1.24), is the crate whose claim is an *ending*: `__ctx_exit` writes `1` into the handle's third element and hands control to the second, so root → mid → leaf runs three stacks and `main`'s `7` is the status — 9,728 B of bare image with no import table, 119 bytes on stdout from three nested contexts, and all three refusals a hand-off can reach (a finished context, a root with no parent, a block never saved into) end with status 72 and no words, while `no-os-ctx`'s root became `zeros(3)` because a root is switched into as well (`12 § 8.104`); the thirty-third, `no-os-slice` (v1.25), is the crate whose claim is a *queue*: three contexts walked in creation order by a root that hands a turn only to a context whose state word is still `0`, a quantum of eight units of work to a slice and four slices to a task, and a `rdtsc` read at each task's entry and its exit — 10,752 B of bare image with no import table, 187 bytes on stdout (four rounds, three sums and twelve switches) and **status 12**, the number of switches; and the same delivery measures the ring boundary rather than asserting it — `cli`, `hlt` and `sti` each end a ring-3 process with **0xC0000096**, `STATUS_PRIVILEGED_INSTRUCTION`, from a 7,168-byte image that imports nothing (`12 § 8.105`); the thirty-fourth, `no-os-idt` (v1.26), is the crate whose claim is a *table*: 256 gates of sixteen bytes is `zeros(512)`, two words a gate, sized by `len` rather than written as a literal, so `len(table) / 2` is 256 and the limit an installer would be given is `len(table) * 8 - 1`, 4,095 — and then `sidt` at address 4,096, the first page of the address space and never mapped, ends the process at the *store* with **0xC0000005** rather than at the instruction with 0xC0000096, which is the measurement that says this machine does not enforce UMIP and a ring-3 process may read the table it may not install (`12 § 8.106`); the thirty-fifth, `no-os-gate` (v1.27), is the crate whose claim is a *gate* built out of its own buffer: `__bptr(table)` names the first payload byte of a `zeros(512)` table (4,096 B, limit 4,095 over 256 gates), sixteen `__store8` write gate 0 — the handler's sixty-four-bit offset from `__caddr(handler)`, selector 8, type `0x8E` and six zero bytes — and sixteen `__load8` read every field back and compare it, so `offset ok true / selector ok true / type ok true / reserved ok true` are measurements of the table rather than of the writes; the image is 13,824 B with no import table, 176 bytes on stdout equal to its `expected`, and `lidt` at ring 3 still ends the process with 0xC0000096 — the table is legal and the install is not, which is the half the status now names (`12 § 8.107`); the thirty-sixth, `no-os-iret` (v1.28), is the crate whose claim is an *instruction that moves the stack*: `__ctx_switch` enters `hop` on a stack inside the crate's own `zeros(2048)`, the crate writes a five-word frame at `h0 - 976` — RIP `__caddr(landed)`, CS `0x33`, RFLAGS 2, RSP `sa + 12288`, SS `0x2B` — and prints both word indices before the switch, and `iretq` (`48 CF`) pops it: control lands in `landed`, returns to `fin`, and `fin` ends the process at 0xC0000096 — 10,752 B with no import table, 112 bytes on stdout equal to its `expected`, one `48 CF` in `objdump`, and the same bytes out of both compilers, while the one-instruction probe is 7,168 B and ends at 0xC0000005 because `iretq` executes at ring 3 and faults on the frame it found (`12 § 8.108`); the thirty-seventh, `no-os-gdt` (v1.29), is the crate whose claim is a *table a process may not load*: `zeros(10)` is eighty bytes of ten descriptor slots — seven single eight-byte descriptors and the two halves of one TSS descriptor — and the ring-3 pair sits at exactly the indices this process is already running on — `0x33` is descriptor 6 and `0x2B` descriptor 5, both read out of a real frame in `12 § 8.108` — beside zero at 0, 3 and 4, ring-0 code and data at 1 and 2, and, at 8 and 9, a sixteen-byte 64-bit available TSS descriptor whose base is the address `__bptr(t)` answered, written one `__store8` at a time and reassembled afterwards with the halves summed apart (`tss base ok true`); `limit 79` is `len(g) * 8 - 1` rather than a literal, the TSS limit 103 is one less than its 104-byte structure, the image is 17,920 B with no import table and no `kernel32` in it, 238 bytes on stdout equal to `expected`, and `lgdt` (`0F 01 10` — the `/2` of the family `sidt`'s `/1` and `lidt`'s `/3` belong to, one code path with a nibble at the end) ends the process at 0xC0000096, while the one-instruction probe `lgdt(0)` is 7,168 B and ends at the *same* 0xC0000096 because address zero is never read: a privilege fault is decided before the operand (`12 § 8.109`); the thirty-eighth, `vec` (v1.30), is the crate whose claim is a vector that *changes shape*: four pushes and four pops in a `println!` that reads the length and pops in the same statement, a `clear` that keeps the capacity so the next `push` does not allocate again, a `[str]` stack, an `[Item]` stack, and — since v1.31 — the middle: an `insert` at `1` and one at `len`, a `remove` from the front, the same on a `[str]` through `join` — 111 lines whose 16 output lines are byte-identical from `karat run` and from a 270,989 B `vec.exe` (82,095 B of C), with `--empty` ending both engines at `error[E-0700]: index -1 is out of bounds for length 0` and `--bad` at `index 99 is out of bounds for length 3`, both status 70, because a `pop` on nothing is the read at `n - 1` and an `insert` past `len` is the read at `n + 1` (`12 § 8.110`, `12 § 8.112`)   measured: `karat check examples`; `12 § 4`, `12 § 8.23`, `12 § 8.96`, `12 § 8.99`, `12 § 8.100`, `12 § 8.104`, `12 § 8.108`, `12 § 8.109`  
  crates `karatc` compiles   11 of 38: `index`, `cli-demo`, `gui-demo`, `gui-app`, `physics`, `http-demo`, `raytracer`, `compute`, `accel`, `parallel` and (v1.22) `no-os-num`, each read as a unit, emitted as C, built by `cc`, run, and compared with `karat run` (the drawing crate's three PNGs are compared byte for byte in gate 14); the remaining 27 (`hello-os`, `net-service`, `gpu-kernel`, `net-talk`, `http-serve`, `threads`, `channels`, `tls`, `shared-heap`, `sched`, since v1.14 `no-os-heap`, since v1.15 `no-os-entry`, since v1.18 `no-os-clock` and `no-os-halt`, since v1.19 `no-os-free`, since v1.20 `no-os-mark` since v1.21 `no-os-tasks`, since v1.23 `no-os-ctx`, since v1.24 `no-os-super` since v1.25 `no-os-slice`, since v1.26 `no-os-idt`, since v1.27 `no-os-gate`, since v1.28 `no-os-iret`, since v1.29 `no-os-gdt` and since v1.30 `vec`) are refused by name with the compiler's own sentence beside the reason. Gate 13's second table — crates the `c` backend builds and `karatc` does not — holds seven rows since v1.10, `net-talk`, `http-serve`, `threads`, `channels`, `tls`, `shared-heap` and `sched`, which the gate builds with `karat build` and compares line for line against `karat run`, and since v1.16 an eighth, `no-os-print`, whose 43 bytes on stdout are the evaluator's byte for byte (`12 § 8.93`), and since v1.30 a ninth, `vec`, whose 16 lines — the two that read a length and pop in one statement, and the five that insert into and remove from the middle — are the evaluator's byte for byte (`12 § 8.110`, `12 § 8.112`); the twenty-first, `no-os`, is *accepted* by `karatc` and `karatn` is now *refused by name* — `karatc: a call to __store8: this unit declares no function of that name`, exit 65, no C written — the hole `12 § 8.88` named in v1.11, closed in `12 § 8.89`   measured: `pwsh bootstrap/subset.ps1` (11/11 by `karatc`, 9/9 by `karat build`, 25 refused); `12 § 8.13`, `12 § 8.23`, `12 § 8.24`, `12 § 8.44`, `12 § 8.47`  
  vendored crates   5: 2 libraries (`math` 29 fn, `cli` 12 fn) and 3 declarations (`core`, `net`, `ui`); 46 crates (48 files) checked in total, 0 errors, with the four `W-0501`/`W-0502` warnings in `bootstrap/karatn/src/main.krt` the only warnings in the tree   measured: `karat check examples vendor bootstrap --deny-warnings`; `09 § 10`  
  gates   15: `karat check`, `tests/run.ps1`, `tests/agree.ps1`, `bootstrap/diff.ps1`, `bootstrap/shape.ps1`, `bootstrap/census.ps1`, `bootstrap/selfhost.ps1`, `tests/native.ps1`, `tests/proofs.ps1`, `bootstrap/karatn.ps1`, `tests/bench.ps1`, `bootstrap/ladder.ps1`, `bootstrap/subset.ps1`, `bootstrap/gui.ps1`, `bootstrap/no-os.ps1`   `AGENTS.md`; `12 § 8.6`, `12 § 8.9`, `12 § 8.11`, `12 § 8.13`, `12 § 8.23`, `12 § 10`  
  elided checks audited   153 comparisons / 0 failures over 22 crates (six real ones plus `examples/index`), 30 generated programs, six accelerator shapes, four index reads and three index writes, each also rebuilt with `gcc -ftrapv` — the two drawing crates among them, which is why section A now renders offscreen (`--shot`, never `--frames` alone)   measured: `pwsh tests/proofs.ps1 -Fuzz 30`  
  direct backend   26 fixtures in `tests/native`; 328,704 B for all twenty-six, 0.1–0.3 ms to encode and write, 0.2–0.6 ms to parse; runtime routines and imports added on first use; no `cc`, no assembler, no linker, 3–8 kernel32 imports; `str` as a length-prefixed object, `[i64]` and `bytes` on a `VirtualAlloc` heap, `read_file`, `write_file`, `write_bytes`, `read_bytes`; interpreter == machine code == expectation on all 26   measured: `pwsh tests/native.ps1`; `12 § 8.9`  
  performance, a ratio against `gcc -O3 -march=native` on four kernels   `arith` 3.6×, `sieve` 2.0×, `matmul` 1.3×, `calls` 1.3× (minimum of five runs each); the same `arith` loop was 1,831 ms before this work and is 458 ms after it; ceilings `1.5× / 1.1× / 1.1× / 1.1×`, and the requirements those ceilings are stated against, in `12 § 10`   measured: `pwsh tests/bench.ps1`; recorded in `bench/baseline.txt`; `12 § 10`  
  self-hosting fixpoint   `karatc` compiled by the Rust backend emits `stage1.c` (159,399 bytes, FNV-1a `D53FB452B7EE1D43`, `12 § 8.11`), `cc` builds stage 2 (353,074 bytes), stage 2 emits `stage2.c`, and the two are byte-identical; 4/4 test programs match their `.expected`   measured: `pwsh bootstrap/selfhost.ps1`; `12 § 7.3`  
  direct fixpoint   `karat native bootstrap/karatn` emits 889,856 B; that compiler writes a 1,143,296-byte PE32+ from its own 16,650-line source, and running stage 1 on the same source writes the same 1,143,296 bytes, byte for byte — from the pipe, from a filename argument, or into a path it opens itself with `write_bytes`; since v1.13 it also writes an image with no import table (`--bare`, the same flag as the Rust backend's `--no-os`) that carries `byte_at`, the index check, a `ud2` fault and — since v1.14 — an arena of its own with `zeros`, `bytes`, `+`, `substr`, `==` and `push` on top of it (`--arena=BYTES` sets the capacity, `12 § 8.91`), and refuses every runtime routine with an import behind it by name (`12 § 8.90`) — and since v1.16 it prints: the handle is the process's own `StandardOutput` out of the PEB and the write is the syscall `WriteFile` ends in, so `println!` and `eprintln!` over a string or a `{}` are ordinary code in an image that still imports nothing, while a number printed stays refused by name (`12 § 8.93`) — until v1.22, where the digits are assembled in the frame and the write is the same syscall, so a number, a boolean and a byte print from an image that still imports nothing (`12 § 8.101`), and since v1.17 the image may carry a header this repository defines rather than one it borrows — `--image=flat` writes a 64-byte `KRTIMG01` header and then the bytes, so a byte's file offset is its offset from the base, and `--base=0xADDR` builds the same source for any 64-bit address, which is 8,768 B at `0x140000000`, `0x400000` and `0x100000000` from `examples/no-os` while `--bare` still writes the same 9,728 B (`12 § 8.94`); the 39 listed output fixtures compile to the same image from stages 0, 1 and 2 (the newest is `clear`, `12 § 8.69`: `a.clear()` on a `[i64]` and a `[str]`, the capacity kept so the same buffer takes the next pass; before it `literal-receiver`, `12 § 8.66`: a value with no slot as a receiver — a literal's method, a literal bound to a local, a chain through a struct-answering method called on a literal, an associated call as the receiver, a `}` inside a string field, and a field read at the end of a chain; before it `impl-number`, `12 § 8.65`: a `const` inside an `impl` holding a number, folded at the read — bound to a local, multiplied at the read, read inside a method body, and one name carried by two `impl`s; before it `assoc-const`, `12 § 8.64`: a `const` inside an `impl`, read as a value — a field of the path, a method called on it, a second type's constant, a crate-level constant beside them; before it `ui-types`, `12 § 8.63`: `ui::Color` and `ui::Rect` lowered as two ordinary value types — a literal, a field read, a field write, the whole value printed, a function returning one, and `Color::rgb(300, -1, 7)` truncating to `44 255 7` — the first `ui` names this compiler accepts; before it `imports`, `12 § 8.61`: an ordinary eight-line program whose image must carry three import descriptors, `kernel32.dll`, `user32.dll` and `gdi32.dll`, thirty hint/name entries in slot order, every ILT slot mirrored in the IAT, and a NUL after each name — asserted structurally because `karat run` has no Win32 face, with the loader as the second opinion since an image naming an export its DLL lacks does not start; before it `ops`, `12 § 8.60`: ten shapes a probe batch found no disagreement in — the four arithmetic signs, unary minus on a field and a call, an `if` body, two compound assignments, a nested loop with `continue` outside and `break` inside, the bit operators, the escapes, `.len()` twice, a comparison in a `let` and two casts; before it `arrels`, `12 § 8.59`: an empty literal that learns its element kind at its first `push` — a struct literal read back through a field, a double, a `str` field reached through an element, and a chain that answers a struct and then a double; then `push`, `12 § 8.42`: one hundred `push`es from an empty array across five doublings, three reads across them, and an array of `str` joined with `-`; `arrtype`, `12 § 8.41` — an identity fn over `[Body]` and `len` of its result — and `fconst`, `12 § 8.40` — named `f64` constants and the `mov64` sign fix — before it) and print what was written down (a `[str]` among them: its elements, `.join`, and `[a, bc, ]` for the array itself; a number array next: `[0, 0, 0]`, `[1, -2, 300]`, and `[N bytes]` for a `bytes`; a whole struct value printing `P { x: 1, y: 2 }` byte for byte, nested blocks and `[i64]`/`[str]`/`bytes` fields included (`12 § 8.55` and, since v0.73, `png.krt`: one stored-deflate PNG, byte-identical from stages 0, 1 and 2, from `karat run` and from an outside check of its CRCs, inflate, Adler-32 and pixels, `12 § 8.54`; `fmt.krt`, the formatting probe: 20 printer shapes, `{:.2}` on 91.895 rounding the exact value rather than the product, and `to_fixed(0)` with no point at all, `12 § 8.55`); `examples/index`, `examples/cli-demo`, `examples/physics` and `examples/http-demo` compile with no C anywhere and print the interpreter's lines (four, thirty-six, 100 RK4 steps, the 32-line request table, and — since v0.67, `12 § 8.48` — `compute`'s eight lines and `accel`'s one integer from three engines); an index off the end prints `error[E-0700]` and exits 70 in all three engines, for a read and for a store; `karat build` (C + `cc`) builds `karatn-c.exe` (882,916 B) and it writes the same 1,143,296 bytes, so the fixpoint does not depend on one backend; a source that imports `ui` is read, and each name in it this compiler cannot lower is refused by that name with exit 65 — `ui::App`, `use ui;`, `ui::*` — instead of the whole module in one sentence, while the same name in a comment is documentation and not an import   measured: `pwsh bootstrap/karatn.ps1` (191/191); `12 § 8.9`, `12 § 8.11`, `12 § 8.25`–`12 § 8.41`, `12 § 8.54`, `12 § 8.68`  
  the real compiler, built without C   the same `karatn` compiles `bootstrap/karatc` — the lexer, three passes, Pratt expressions, a type pass and the C emitter — into a **341,504 B** PE32+; the C that compiler writes is byte-identical to the C the `karat build`-built `karatc` writes, on a fixture (2,044 B), on its own source (159,399 B) and on `karatn` (573,042 B), and `cc` on the second reproduces it byte for byte; that compiler renders a whole struct, an array and a `bytes` with the same text `karat run` prints, or refuses the field by name (`12 § 8.50`), so the C fixpoint closes through a compiler no C compiler ever built. `examples/gui-demo` and `examples/gui-app` are compiled by `karatc` — the second one is the crate whose sized literal (`0xff5f57u32`) neither C backend could read before v0.70 (`12 § 8.51`) — and `examples/gui-demo` is compiled by `karatn` as well since v0.88 — the `ui` prelude is the source `karatn` compiles, so the crate that draws is inside its subset and its frames are compared byte for byte in gate 10 (`12 § 8.68`)   measured: `pwsh bootstrap/karatn.ps1` (191/191), `pwsh bootstrap/ladder.ps1` (7/7); `12 § 8.11`, `12 § 8.24`  
  documents   `README.md`, `AGENTS.md`, `CHANGELOG.md`, `CONTRIBUTING.md`, `docs/00`–`docs/12`   measured: `docs/` is 13 files, 14,078 lines (`Get-Content docs/*.md   Measure-Object -Line`)  
  Karat-written compiler code   22,818 lines in three crates. `bootstrap/lexer`, three census stages: `main.krt` 385 lines (lexer, 17 fn), `shape.krt` 493 (item grammar, 18 fn), `census.krt` 755 (statement grammar, 23 fn) — 58 fn, 45 goals, a 284 KB exe. `bootstrap/karatc`, a compiler that emits C: `main.krt` 4,565 lines, 137 fn, 79 goals. `bootstrap/karatn`, a compiler that emits x86-64 and PE32+ with no C anywhere: `main.krt` 16,650 lines, 353 fn, 167 goals, and since v0.88 the `ui` prelude it prepends — 779 lines of Karat for the surface, the canvas, the PNG writer and the window (`12 § 8.68`)   measured: `karat check bootstrap/lexer bootstrap/karatc bootstrap/karatn`; `12 § 7`, `12 § 7.3`, `12 § 8.11`, `12 § 8.24`, `12 § 8.25`  
  Karat-written front end, token census   matches `karat tokens` on all 107 files it reads, 193,653 tokens, 0 mismatches   measured: `pwsh bootstrap/diff.ps1`; `12 § 7`  
  Karat-written front end, item census   matches `karat shape` on 107 files, 1,355 items in the same order, 0 mismatches; 1 `enum`/`trait`/`extern`/`macro_rules!` form outside the census because neither side lowers it   measured: `pwsh bootstrap/shape.ps1`; `12 § 7.1`  
  Karat-written front end, statement census   matches `karat census` on 107 files, 879 functions, 18,480 statements, class by class, 0 mismatches   measured: `pwsh bootstrap/census.ps1`; `12 § 7.2`  

## Why a fourth language

The three we are borrowing from each win one axis and lose the others:

    Rust   Rattle   C++  
 --- --- --- --- 
  Memory safety by default   yes   yes (+ linear)   no  
  Functional correctness provable   no   yes, to the binary   no  
  Reaches every platform, ABI, GPU   mostly   x86-64 Linux only   yes  
  Costs of adopting it   borrowck friction   4–6 h bootstrap, proofs in a proof assistant   UB, tooling sprawl  
  Runtime   none   none   none  

No single one is usable as *the* language for a system that spans a kernel, a service, a
window and a shader. Karat's bet: ownership and contracts are the same mechanism at
different strengths, so one language can be used at "Rust strength" for the 95% of the
code that is plumbing, and dialed to "Rattle strength" for the 5% that must not be wrong,
without leaving the language or the toolchain.

## AI compute — CPU, GPU, NPU, TPU

The goal, in one sentence: **a program written in Karat should run on every processor in the
machine — every CPU core, the GPU, the NPU and the TPU — from one source, with the launch and
memory contracts checked, and with less machine time spent per unit of work than the
Python-plus-framework stack spends.** "Overwhelming advantage" is not an adjective that survives
contact with a benchmark on its own, so it is defined here as five claims, each of which a
gate can measure or refute.

  #   The claim   What it buys   Where it stands today  
 --- --- --- --- 
  A1   One language, one AST, host and device code in the same crate   no second build system, no duplicated kernels, no "the shader disagrees with the CPU path" class of bug   **partly real.** `gpu_run(lo, hi, chunks, work)` hands one `i64 → i64` chunk function to the same C emitter in device mode; `examples/compute` renders a 96×48 fixed-point Mandelbrot on one core, on all cores and on the device, and the three grids must agree. `#[kernel]`, `Device<T>`, streams and SPIR-V/PTX emission are design (`03 § 5`)  
  A2   No interpreted layer between the program and the silicon   no Python interpreter, no framework dispatcher, no graph IR to trace and re-trace; the kernel is a function, compiled, and the code that runs is the code that was checked   **partly real.** There is no runtime of any kind: `karat build` emits C and `karat native` emits x86-64 and a PE32+ with no C compiler, no assembler and no linker (`12 § 8.9`); `karatn` compiles itself to a byte-identical fixpoint (`12 § 8.11`). The OpenCL path still crosses one runtime boundary — the driver's, which is unavoidable — and says so (`12 § 9`)  
  A3   The launch contract is a proof obligation, not a comment   the sizes, the coverage of the grid, and the bounds inside the kernel are obligations in the same eleven-class system everything else uses (`02 § 2`), so a kernel that reads past its buffer is refused, not "undefined"   **partly real.** Index reads and writes are checked in both engines, and an index off the end prints `error[E-0700]` and exits 70 rather than corrupting memory; range analysis deletes the check only when it proves `0 ≤ i < len`, and `tests/proofs.ps1` re-checks the deletions against `gcc -ftrapv`. Device numerics are *not* proved and every receipt says `unproved`  
  A4   Memory spaces are types   a host pointer cannot appear in a device kernel, so "it worked on the integrated GPU" is not a scheduling accident   **design only.** The type-level rule is `03 § 5`; what is real is the runtime boundary: one buffer per chunk set, upload and download explicit, `gpu_run` falls back to `par_run` when no device is usable  
  A5   Every processor the host has, by default   the toolchain is not allowed to leave a core or an accelerator idle because a constant said so   **real for the CPU.** `cores()` and `par_run` split a range across the host's threads, and `§ Budget` forbids writing the dev box's four threads into the product. GPU: one path, when a driver exposes one  

**By device class, stated without euphemism.**

  class   today   missing  
 --- --- --- 
  CPU   `par_run`, `cores()`, `now_ms()`; `examples/accel` and `examples/compute` build and run; the accelerator shapes are fuzzed in `tests/proofs.ps1`   SIMD width the compiler knows about, cache-blocked matmul, a work-stealing pool rather than fixed fan-out, atomics, NUMA placement  
  GPU   one measured path: `gpu_run` → one OpenCL 1.2 program with one `__kernel`, loaded from `OpenCL.dll` at run time, falling back to `par_run` on any failure (`12 § 9`)   SPIR-V 1.6 and PTX emission, `#[kernel]`, `block_id()`/`thread_id()`, `Device<T>`, streams and events, `f16`/`bf16`/`i8` types  
  NPU   nothing, and no pretence: the loader's second tier takes an OpenCL device of type `CL_DEVICE_TYPE_ACCELERATOR` and runs the same kernel path on it. On the development box that tier is empty (`03 § 5`)   a vendor runtime behind the same call, an operator set rather than a scalar kernel, quantised execution  
  TPU   nothing. A TPU is not an OpenCL device with fewer features; it is a compiler target with a systolic array behind it, reached through a vendor graph compiler   a bridge to that compiler's C API, an operator-level lowering, and a device to measure it on — without which this repository will not claim the rung at all  

The rule that governs the last two rows is the same rule that governs every number in this
file: **a device class is claimed only when a gate measures it on hardware that exists here.**
An absent accelerator is reported as absent — `gpu_device()` returning empty is a measurement,
not an error — and a rung that has never run is a design, however detailed.

**What would make the claim true, as an exit criterion** (milestone M10 in `§ Milestones`).
All five, on one machine, in one gate:

1. one `.krt` source produces a CPU binary and a device program for the same kernel function,
   and the two results are identical — bit-identical under fixed point, within a stated
   tolerance under floating point, with the tolerance printed;
2. a `#[kernel]` function lowers to SPIR-V 1.6 that `spirv-val` accepts, and the launch
   contract (`grid` covers `n`; no host pointer in device code) is an obligation that fails
   the build when it is violated;
3. one call chooses the fastest available rung — CPU, then GPU, then accelerator — prints
   which rung it chose and why, and every rung it skipped is reported with the reason;
4. the same program reports its own throughput, so "faster than the framework" is a number the
   user can reproduce rather than a sentence in a README;
5. the trust report for the artifact says, per kernel, `proved launch contract, unproved
   numerics` — because claiming the second is how a compiler lies.

Nothing in that list is implemented yet. What is implemented is the first rung plus one device
path, and both are measured; the rest is work, ordered in M10, and this document will keep
saying which is which.

## Scope

**In scope**

- A surface language (`.krt`) with ownership, generics, traits, modules, contracts,
  effects, required-reason `unsafe`, and an explicitly-bounded comptime.
- A mid-level IR (`COR`) where contracts attach, so contracts survive every backend.
- Three code generators — `llvm` (reach and performance), `karatver` (a small verified
  backend for the safety-critical subset), `cranelift` (dev loop only, never shipped) — plus
  two GPU emitters, SPIR-V and PTX, which share `karatver`'s obligation model but not its
  certificate.
- Verification: SMT-first obligation discharge, induction for loops, separation logic for
  pointers, and a `by { }` escape hatch with a proof language small enough to trust.
- A trust report per artifact: platform model hash, backend identity, axioms, trusted
  crates, every `unsafe` with its reason, proof counts, verdict.
- Targets: three instruction sets (x86-64, aarch64, riscv64gc) across Linux, Windows,
  freestanding/`no_std`, our own OS, and SPIR-V/PTX for GPU — nine triples in total, listed
  once in `docs/03-targets.md § 1` and nowhere else.
- GUI: generated bindings (Win32, Cocoa, X11, Wayland, and a GPU-composited path) plus a
  retained-mode widget crate — the language must not get in the way, and does not need to
  own the toolkit.
- C++ interop at the C ABI, and a generated-header bridge for the common C++ subset.

**Out of scope (v1)**

- Proving device (GPU) code correct. Kernel-level numerics stay unproved; we prove the
  *launch contract* and statically separate host and device memory.
- Exception unwinding, RTTI, and multiple inheritance as language features. C++ code using
  them is reachable through the bridge, not through Karat.
- `setjmp`/`longjmp` and computed `goto`. `Result` and `#[coroutine]` reach the same use
  cases without making loop obligations unprovable.
- A package registry with a central server. v1 is git + content hashes + vendoring.
- Windows kernel drivers and macOS kernel extensions. User-mode and freestanding only.
- Performance parity with hand-written C++ on day one. Parity is a milestone, not a
  premise.

Note what is *not* on this list any more. `async`/`await`, dynamic loading and reflection
were refused in an earlier draft because "every backend must implement the lowering first".
That is a reason to sequence the work, not to drop the capability: C++ reaches all three, so
refusing them would make "as versatile as C++" false. They are now M8, with the lowering
named in `03 § 6`. A JIT is the one that stays out, and for the same reason it is not in
C++: it is a library you link (LLVM ORC, Cranelift), not a language feature.

## Budget — the dev box is not the product

Two different things get called "the budget" in this repository. They must never be
confused, and a document that states one as the other is a bug.

    Development quota   Product ceiling  
 --- --- --- 
  What it is   The machine this repo is developed and gated on: 4 threads, 8 GB RAM, 128 GB disk   Whatever the user's machine has  
  What it constrains   What CI must be able to finish in 60 s; `-j4`; one build per worktree   Nothing  
  Where it appears   `AGENTS.md`, timing numbers in `docs/05`   Nowhere — there is no such column  

Rules that follow, and that `AGENTS.md` rule 10 makes binding:

1. No compiled-in cap on threads, artifact size, crate count, or file size. `-j` defaults to
   the host's thread count; CI passes `-j4` explicitly (`04 § 9`).
2. Every resource number in `docs/` carries a label: *dev-box* or *hard*. A number with no
   label is a bug, because the reader cannot tell whether it is a promise about their machine.
3. Algorithms must be chosen for scale, not for the quota: streaming where streaming is
   possible, parallelism that grows with cores, no O(n²) that "is fine for seven crates".
   `02 § 4`'s diff budget is a CI affordability argument, not an algorithmic limit.
4. Never optimize for the quota in a way that limits production: caching a 128 GB assumption,
   sharding for exactly four threads, or a fixed-size pool are all defects even though they
   are faster here.

## Deliverables and acceptance criteria

Each row is checkable. A milestone is done when its row is true and reproducible from a
clean checkout. The timing half of "done" is measured on the development box (4 threads,
8 GB, `§ Budget`); the row must be *true* on any machine, and it must not be *false* on a
bigger one.

  ID   Deliverable   Acceptance criterion   How to check it  
 --- --- --- --- 
  D1   `karat` CLI v0.1   `cargo build -j4` from `tools/karat` succeeds with zero dependencies; `new/check/prove/trust/target` work; `check` exits 0 on all of `examples/`   `cd tools/karat && cargo build --release -j4` then `cargo run --release -- check ../../examples ../../vendor --deny-warnings; echo $?` → 0  
  D2   Language spec   `01` resolves every construct used in `examples/`; no example uses an unlisted form   `01 § 14` construct index, read against `examples/**/*.krt`  
  D3   Obligation inventory   `prove` lists every `req`/`ens`/`invariant` as a stable goal ID with a status, never as prose   `cargo run --release -- prove ../../examples --json` — every entry has `id` and `status`  
  D4   Trust report   `trust` emits model, backend, axioms, unsafe reasons; a crate with an unreasoned `unsafe` fails `check`   `cargo run --release -- trust ../../examples/hello-os` and `pwsh tests/run.ps1` (fixture `unreasoned-unsafe`)  
  D5   Four domain crates   `hello-os`, `net-service`, `gui-app`, `gpu-kernel` all check and report a verdict   `cargo run --release -- check ../../examples --json` → 4 crates, 0 errors  
  D6   C++ parity matrix   Every row of the 32-row matrix has a mechanism and a decision (native / bridge / refuse), and every refusal names its replacement   `03 § 6`, counted against `00 § Canonical numbers`  
  D7   Reproducibility   Two builds of the same crate on the same target produce byte-identical artifacts; the report records the hash   `karat build --check-repro` (M3) — until then this row is *specified*, not met  
  D8   Diagnostic interface   The machine form of a diagnostic carries the fields of `08 § 1`, in the documented order, and agrees with the terminal form on every fixture   `pwsh tests/run.ps1` — each fixture is compared in both renderings; `karat check tests/fixtures/bad-manifest --json` parses with a standard JSON reader  

D1–D5 and D8 ship in this repository today, with the check in the right-hand column runnable on
a clean checkout. D6 is a table with decisions. D7 is specified and unbuilt; it is the one row
whose "how to check" command exits 3 today, which is the honest state and why the row says
so.

**v1 is done when** a stranger can check out the repository on any machine, build the
tool in under a minute, `karat build` a `#![no_std]` image that boots to a shell on
`aarch64-none-elf`, and read a receipt that names every assumption standing between them and
that shell. Everything in this document is either a step toward that sentence or a reason it
is taking longer than it looks.

### Honesty note on v0.1

`tools/karat` today is a **front end plus an evaluator**. The front end is manifest parsing, a
real lexer with string- and comment-aware delimiter checking, item extraction,
contract/effect/unsafe inventory, and trust-report generation. The evaluator is `karat run`
(`docs/11`): it lexes, parses and tree-walks a subset of the surface language, and it can open
a window. Neither part typechecks, borrow-checks, generates code, or calls a solver.
Everything printed by `check`/`prove`/`trust` is a measurement of source text plus declared
intent, and `prove` says `inventory` — not `proved` — for that reason; everything printed by
`run` is what a tree-walking interpreter computed, which is evidence that the subset is
executable and not evidence that the language is verified. M2/M3 replace those statuses with
real verdicts; until then no document in this repo may describe an artifact as verified.

## Milestones

  M   Goal   Exit criterion   Budget  
 --- --- --- --- 
  M0   Front end + repo   D1, D2, D5 green; diagnostics have codes   done  
  M1   Types and ownership   `karat check --types` rejects use-after-move, double-drop, unproven bounds; diagnostics cite the loan path   6 wk × 4 thr  
  M2   COR + obligations   Contracts lowered to COR goals; `prove` reports `proved`/`open` with solver-free goals closed by simplification only   10 wk  
  M3   LLVM backend   `karat build` produces ELF/PE/COFF/`no_std` objects; D7 byte-identical; the three lists in the next paragraph exist and are complete. **Today a `c` backend (`12`) produces a native PE on x86-64 Windows; nothing in this row's exit criterion is met by it**   12 wk  
  M4   Solver   SMT (bitvectors + arrays + linear arith) closes ≥90% of goals in `examples/` unaided; induction for loops   14 wk  
  M5   `karatver` backend   A verified subset backend with a per-pass certificate, cross-checked by `karat diff` on 10⁶ inputs   20 wk  
  M6   GPU   `kernel fn` → SPIR-V and PTX; host/device memory separation enforced; launch contract checked   8 wk  
  M7   GUI + our OS   An event loop and one window on Linux and Windows; a boots-to-shell image on `aarch64-none-elf`   12 wk  
  M8   Versatility closure   `#[coroutine]` + one executor works on `llvm` and `karatver`; `lib::open` loads a plugin through a checked vtable; `#[reflect]` metadata readable in `comptime`. The three `(M8)` rows of `03 § 6` become native or are rewritten as bridge/refuse in public   10 wk  
  M9   Developer tooling   `karat fmt --check` is clean on `examples/`; `karat test` runs the three test kinds of `10 § 2` and fails when an assertion fails; `karat doc --open` renders and refuses a broken link (`E-0901`); `karat lsp` answers hover and go-to-definition on `net-service`   8 wk  
  M10   AI compute: CPU, GPU, NPU, TPU   The five exit criteria of `§ AI compute` hold in one gate on one machine: one source → CPU binary and device program, identical results; `#[kernel]` → SPIR-V 1.6 that `spirv-val` accepts, with `grid` coverage and host/device memory separation as obligations; one `accel_run` call that picks the fastest available rung, prints which and why, and reports every skipped rung; self-reported throughput; a trust receipt that says `proved launch contract, unproved numerics` per kernel. Every rung is measured or reported absent; no rung is claimed on hardware this box does not have   16 wk  

Sums to 116 weeks of serial work, which is about two and a half years at 4 threads if the threads
parallelize perfectly and longer in practice — the honest figure is "two years, one small
team". The ordering is chosen so that every milestone leaves a usable tool, which is also
the reason M0 could ship first. Note that the 4-thread divisor is a scheduling estimate for
this team's machine, not a property of the compiler: on a 64-core host, the same work
parallelizes 16× better, and nothing in the design stands in its way.

## Path to applications and an OS

"Any application, and an operating system" is not one version: it is M3, M6, M7 and M10 of the
table above, about 48 of its 116 weeks, and the honest statement of where the toolchain is today
is a list of rungs with a measured starting point each. The rows are in the order that buys
application capability fastest; an OS wants the last row first, and it is the last row that
nothing in the repository does yet.

  Rung   Buys   Exists today (measured)   Exit criterion  
 --- --- --- --- 
  A   collections   `push`, `clear` (v0.90), `pop` (v1.30) and `insert`/`remove` (v1.31) on `[i64]`, `[str]` and an array of structs: capacity kept, so no second allocation, and a middle edit is one copy and one `memmove` (`12 § 8.69`, `12 § 8.110`, `12 § 8.112`); every out-of-range form is the one `E-0700` sentence with the numbers that apply, status 70   met on the `c` backend in v1.31 — `examples/vec`'s 16 lines come out identical from both engines; the row's remaining work is the direct backend, whose subset has no method on a growable array at all (`12 § 8.8`)  
  B   text   `split`, `join`, `trim`, `to_lower`, `to_upper`, `starts_with`, `contains`, `ends_with`, `find` and `replace` (v1.33), `parse`, the whole format-slot language, `[str]` and `[f64]` printing   `parse` with a radix (`check 76`), a field width on a struct (`check 98`), `impl` constants of type `str`/`f64` (`check 94`)  
  C   files   `read_file`, `write_bytes`, `read_stdin`, `arg(n)`, `bytes`; a 256 MiB arena, chained when full   directory listing, create/remove/rename, seek: none of them are in the 62-slot table  
  D   sockets   the call half since v0.94: `ws2_32.dll` is the fifth DLL, slots 54–63 (`WSAStartup`, `socket`, `connect`, `bind`, `listen`, `accept`, `recv`, `send`, `closesocket`, `inet_pton`), 140 B of descriptors and 66 hint/name rows asserted by gate 10 (the sixth descriptor is rung E's, `12 § 8.77`) (`12 § 8.71`), and `__ws(call, a, b, c, d)` hands Karat source all ten calls — `examples/net.krt` starts WinSock, opens a stream socket and closes it, 60,416 B (`12 § 8.73`) the conversation is measured ( `net-srv`/`net-cli` and `net6-*` exchange five bytes over 127.0.0.1 and over `::1`, `12 § 8.74`) and since v0.96 it carries a protocol: `http-srv.krt` accepts three connections in one loop, finds the `\r\n\r\n` that ends the headers, decides a status by comparing the path bytes (`/health` 200, `/echo` 201, else 404) and sends the response as text, while `http-cli.krt` sends a real request line and prints the status it parsed off the wire — gate 10 asserts a 37-byte request and 86, 95 and 101 bytes back (`12 § 8.75`); and since v0.97 the address is parsed rather than written — `inet_pton` takes `"127.0.0.1"` and `"::1"` (C strings built character by character, since `byte_at` reads a `str`) and fills `[4..7]` or `[8..23]`, answering 1, which gate 10 asserts on both families plus a probe whose text `256.0.0.1` must answer 0 (`12 § 8.76`) — and since v1.02 the socket is in the language rather than only in the images: eight builtins (`tcp_listen`, `tcp_listen6`, `tcp_connect`, `tcp_connect6`, `tcp_accept`, `tcp_read`, `tcp_write`, `tcp_close`) in **both** reference engines, a handle that is an `i64` in a table that never reuses a number, and `examples/net-talk` — one program that listens, connects to itself, accepts, writes seven bytes, reads seven and sums them to 465, replies `ok\n` in three bytes, reads them back as 228, asks for ten and is answered three, closes, and then does the same over `::1` (handles 4 5 6, sum 205) — printing **the same nine lines from `karat run` and from its binary** (`12 § 8.81`); `vendor/net`'s `Conn` bodies call `tcp_read`/`tcp_write` now and its `is_open` is `self.id != 0`, so the crate is a declaration with bodies rather than stubs — still `karat check` only, because its `&mut [u8]`/`?`/`b"…"` dialect is not the evaluated subset; and `examples/http-demo` parses, routes and serialises *without* a socket on purpose, because that keeps it inside every engine in the tree, while `examples/http-serve` — v1.03 — is the same router behind a real listener: four requests (`/` 200, `/health` 200, `POST /echo` 201, `/missing` 404) written by the program itself, read off the socket, routed by comparing bytes where the path sits, answered with a status line and a `Content-Length`, and read back by the client, over `127.0.0.1` and then over `::1`, printing 18 lines **the same from `karat run` and from its binary** (handles `1 2 3` and `4 5 6`, 94 and 122 bytes back on the two 200s and the 404) and standing as gate 13s second table row (`12 § 8.82`); since v1.01 a request ends past its headers — `keep-srv.krt` frames a request as its headers plus the `Content-Length` bytes they declare, reads the body *before* the next request is looked at, keeps a cursor so two requests handed over in one 85-byte `send` are two requests, serves one connection until a request says `close`, starts the next connection at its own cursor, and prints `req 0 2 200 6 532 94 97` — status, body length, body byte sum (the five bytes of `hello`), the return value of `send` and the cursor (`12 § 8.80`) — while `keep-cli.krt` reads four answers on one socket and a fifth on a fresh one, 91, 94, 91 and 101 bytes, so gate 10 asserts **190 checks**   D's socket side is closed: eight builtins in both engines, a body in `vendor/net`, and a gate row for each half — `bootstrap/subset.ps1` requires `karat build net-talk` to print what `karat run` prints and records karatc's own sentence — `cannot type this let` — for it, `12 § 8.8` carries the row that says the direct backend refuses all eight by name, and `tests/proofs.ps1` rebuilds the same C with `-ftrapv` and compares it to the interpreter (`12 § 8.81`). What a *service* still needs is no longer a socket: it is the dialect — `&[u8]`, `?`, `b"…"`, `[..n]` — in the evaluated subset, which is rung B's business (`docs/09 § 10`), and a routable address, a timeout, a non-blocking socket and UDP, which are `__ws`'s already (`12 § 8.76`)  
  E   threads   since v0.98 the call half: a second `kernel32` descriptor carries slots 64 and 65 (`CreateThread`, `WaitForSingleObject`), 140 B of descriptors and 66 hint/name rows asserted by gate 10 (`12 § 8.77`), and `__th0(start, param)` / `__th1(h)` hand Karat source the two calls — `examples/thread.krt` reads its count through a shut gate as 0, opens it, joins and reads 50 (`th 0 0 0 50`); since v0.99 the arena carries a spinlock in the import terminator's spare word, so two threads may allocate at once, and `examples/thread2.krt` checks both markers after 200 blocks each (`th2 0 0 0 0 0`) — with the lock switched off by one `if` the same source printed the *other* thread's byte in 18 of 20 runs (`12 § 8.78`); and since v1.00 `par_run` is the machine's cores — the lowering hands `(lo, hi, n, work)` to an emitted runner that splits `n` into `min(cores(), n)` cells, starts one thread per cell through `CreateThread`, calls `work` through `rax` from a worker that receives only its cell pointer, waits on every handle and adds the partial sums, while `gpu_run` keeps the serial loop because an image has no `OpenCL.dll` to load (`12 § 8.79`) — `examples/accel` over 64,000,000 elements in 4096 chunks prints one 18-digit sum from all three engines and **141 ms against 750 ms on one core (5.3×)** on this 6-core/12-thread box, and gate 10 asserts the one answer, a factor of two and prints the ratio (`par_run on the core count: one answer … 5.3x`); and since v1.04 the same is true of `karat run` rather than only of the image — the evaluator's `par_run` hands a slice of the range to `min(cores(), chunks)` threads, each worker a fresh `Interp` over the crate's own immutable `Arc<Program>` with its own prelude, and `examples/parallel` — the crate that runs the range twice and prints its own two clocks — gives `seq 2999997 in 136 ms` against `par 2999997 in 31 ms`, 4.4×, with `bootstrap/subset.ps1` asserting the two sums and the ratio on the run it just made (`the evaluator ran par_run on 12 core(s): 31 ms against 136 ms on one core (4.4x), sum 2999997 (v1.04)`) (`12 § 9`)   `examples/compute` and `accel` decide their pieces on threads; and since v1.05 a program holds a thread of its own — `thread_start(work, arg)` answers a handle and `thread_join(h)` answers what that thread returned, in both engines, and `examples/threads` starts four handles, joins them in reverse and prints the same 197 bytes from `karat run` and from its binary (`12 § 8.83`) — so what is still missing is a scheduler, a channel and a heap two threads can name (`docs/09`), and the arena still never returns a block
  F   freestanding   since v1.11 `karat native examples/no-os --no-os` emits a 4,608 B `PE32+` whose import directory is `(0, 0)`, whose entry point ends in `ret`, and whose four machine names are `__store8`, `__load8`, `len`, `byte_at` (`12 § 8.88`); and since v1.13 the compiler written in Karat writes the same crate's image — `bootstrap/karatn --bare` (the same flag as `--no-os`) is **9,728 B**, carries `byte_at`, the index check and a `ud2` fault, refuses every runtime routine with an import behind it by name at the site that asks for it, and gate 15 maps both images at `0x140000000` and reads the same 24 bytes from the same 1 MiB window (`12 § 8.90`, `12 § 8.70`); since v1.14 that image also **brings its own heap** — a third `.bss` section is the arena (`--arena=BYTES`, 1 MiB by default), a sixteen-instruction bump allocator runs on it with no import behind it, and `zeros`, `bytes`, `+`, `substr`, `==` and `push` are what it buys: `examples/no-os-heap`'s 10,240 B image uses 256 B of its arena and prints the same 16 bytes as `karat run`, with `no-os`, which allocates nothing, still holding a bump pointer of 0 (`12 § 8.91`); and since v1.15 an image begins where the caller says — `--entry=NAME` moves `AddressOfEntryPoint` off the one name the driver looked for, `examples/no-os-entry` builds one source into two images of the same shape whose entries are `14FE` and `1623` and which write `MAIN` and `ALT!` into the same window, and a name that is no function, or one that takes parameters, is refused by name at exit 65 with no image written (`12 § 8.92`); and since v1.16 that image **prints** — `println!` and `eprintln!` over a string or a `{}` are compiled code, the handle comes out of the PEB (`gs:[0x60]`, `+0x20`, `+0x28`/`+0x30`) and the write is `NtWriteFile` with no import behind it, so `examples/no-os-print` writes the same 43 bytes on stdout and 28 on stderr as `karat run` and as its `karat build` binary, byte for byte, while a number printed is still refused by name (`12 § 8.93`); and since v1.17 the image can be one this repository defines rather than one it borrows — `--image=flat` writes a 64-byte header (`KRTIMG01`, its own length, flags, the 64-bit base, the entry as an offset, three section lengths and the mapped size) and then the bytes, so a byte's file offset *is* its offset from the base, and `--base=0xADDR` builds the same source for any address: `examples/no-os` is 8,768 B at `0x140000000`, `0x400000` and `0x100000000`, whose headers and code differ only where the base is written (15 bytes between the first two), and gate 15 maps each at the base in its own header and reads the same 24 bytes, while `--image=flat` without `--bare` is refused in one sentence at exit 65 (`12 § 8.94`); and since v1.18 that image can **halt** — the six names a kernel starts with are lowered at the site that writes them, `hlt`, `cli` and `sti` as one byte each, `outb(port, byte)` as `out dx, al` after the port is staged in the frame, `inb(port)` as `in al, dx` then `movzx eax, al`, and `rdtsc()` as `0F 31` joined into one `i64`, all of them only in a bare image and refused by name in one sentence wherever an operating system exists — so gate 15 maps `examples/no-os-clock`'s 8,256 B image at `0x140000000`, calls it, and reads `15428` out of the window (the clock moved), while `examples/no-os-halt`'s 8,256 B image is read back with objdump instead of run: one `in al, dx`, one `out dx, al`, one `hlt`, one `cli`, one `sti`, no `rdtsc`, and the first jump after the `hlt` goes back to or below the `hlt` itself (`12 § 8.95`)   a bump allocator with no `realloc` above it — what it has instead is `free` and a two-name release (`12 § 8.96`, `12 § 8.99`) — and no way to read a file without an import, and the dialect `examples/hello-os` is written in — `#![no_std]`, `Option`, traits, `asm!`, `-> !` (`03 § 3`); `examples/hello-os` is still refused by name by every compiler here


Rung D is the one that turns "a tool" into "an application" — a program that cannot open a socket
cannot be a service — and rung F is the one that turns "a Windows compiler" into "a systems
compiler". Neither is a paragraph in a document away; both are named here so that the next version
can move one row rather than restate the ambition.
### What M3 must be able to show

`02 § 4` says every optimization is either covered by a cited result, validated per
compilation, or listed as assumed. That sentence is only true if the three lists exist, so
M3's exit criterion includes them:

1. **Cited** — optimizations whose refinement is published, with a citation per entry.
2. **Validated** — optimizations with a translation-validation obligation emitted per
   compilation, and the obligation's pass rate.
3. **Assumed** — optimizations shipped without either, named per target, printed in every
   receipt that depends on them.

An optimization that is in none of the three lists is a bug in the list, not a free lunch.

## Objections, answered

The ten objections this design gets, with the answer that survives contact with the
repository. Anything here that is not yet true says which milestone makes it true.

  Objection   Answer  
 --- --- 
  "This is vaporware with a glossary."   Six of eight acceptance criteria are runnable today (`00 § Deliverables`, the right-hand column); `cargo build` is 3 s, `check` is 283 ms wall time (`docs/05`), and `docs/05` is a real transcript. What does not exist is a typechecker, a solver and a backend — named as M1–M3, with `build` exiting 3 instead of pretending.  
  "Why not Rust plus Kani/Prusti/Verus?"   Those bolt verification onto Rust's *surface* and inherit its target story: no `no_std` kernel with proved contracts, no GPU, no C++ ABI. Karat's bet is that contracts belong in the IR, so one proof survives every backend — which is what makes nine targets affordable. If that bet is wrong, this project is a slower Rust, and `02 § 7` is where it would show.  
  "Then why not F\*/Lean/Verus for the verified part?"   Because the 95% that is plumbing would have to be written somewhere else. Karat's contribution is the *same language* at two strengths, with a receipt that says which strength you used on which line.  
  "Rattle already proved a compiler. This is re-invention."   Rattle proves one target (x86-64 Linux, no libc) and costs 32 GiB and 4–6 hours to bootstrap. Karat borrows the structure (contracts on an IR, trusted frontend, receipts) and spends it on reach and adoption cost. Both can be right.  
  "Linear by default is unusable."   `#[derive(Drop)]` is one line, `#[derive(Copy)]` is another, and `safety` mode requires no contracts at all. Linearity is the default because kernels leak; it is not the only option because tools leak too.  
  "Nobody will learn CL."   CL is small on purpose: no recursion without a measure, no `assert!`, SMT-shaped arithmetic, and `by proof` when it is not enough. A contract you cannot read is a comment with better marketing.  
  "M5 and M7 will never land."   Probably not on this budget, which is why every milestone leaves a usable tool and M0 shipped first. A project that is useful at 20% is a different risk from one that is useful at 100%.  
  "Your receipt can be forged."   Yes, in the sense that any report can: the CLI is in the receipt's TCB (`02 § 1`). The mitigations are that `trust` regenerates from source every run, `--check-repro` compares reports, and signing is a named M3 addition rather than a claim today.  
  "Nine targets × three backends is eight documents and one parser."   True, and it is the honest ratio: the docs are the specification, the parser is what can be verified today. The alternative ratio is a parser with no spec, which is how projects get a sixth target that quietly disagrees with the other five.  
  "The 10⁶-input differential test proves nothing."   Correct — it finds bugs, it does not prove equivalence, and `02 § 4` says so in the same sentence that describes it. It is a cheap net under a prover, not a substitute for one.  
  "GPU support is a marketing bullet."   The launch contract is checkable and the numerics are explicitly unproved (`03 § 5`). If the claim were "GPU code is verified", it would be marketing; it is "the boundary is checked and the rest is labelled".  

## Risks

Each risk has a trigger — the observation that means it is happening — because a risk without
a trigger is a worry.

  Risk   Trigger   Consequence   Mitigation  
 --- --- --- --- 
  Contracts make the language unusable for plumbing   a crate in `safety` mode needs a contract to compile   Nobody adopts it; the verified 5% never gets written because the 95% got abandoned   `safety` mode is the default: Rust parity, zero contracts, same syntax. Contracts are opt-in per crate.  
  Solver brittleness   more than 30 s crate-wide, or a goal open after tier 2 + tier 3   Proof work becomes a second job   Every goal is visible with its facts; `by { }` is always available; the tool prints the two facts that would close it.  
  Verified backend too small to matter   a domain crate cannot be lowered to `karatver`   Theorems about a language nobody ships   Two backends + `karat diff`; certificates optional per pass; the receipt says exactly what the theorem covers.  
  Platform models rot   a model whose trace corpus is older than the last kernel release   Proofs describe a machine that no longer exists   Model per target with version + hash in every receipt; `karat model crosscheck` (M4) diffs model against recorded traces.  
  C++ parity is a tar pit   a matrix row that has been "native (in progress)" for two milestones   Years spent re-implementing an ABI   Parity is the 32-row matrix, row by row, with an explicit "bridge" or "refuse" for each; a row that cannot land gets demoted to bridge.  
  4 threads / 8 GB   `check` on `examples/` over 60 s, or a build that needs a swap file   Builds thrash, progress is invisible in CI   Per-function fingerprints; one target dir; `-j` capped at 4; the budget is 60 s and the measurement is 283 ms wall time for the whole suite (241 ms of which is process start on a scanning machine), so there is room for the typechecker to be slow later — and the 4-thread cap is still untested, since nothing yet parallelises.  
  Documentation outruns the tool   a doc claims a flag, code or path that `tools/karat` does not have   The receipt becomes the marketing it was built to avoid   `00 § Canonical numbers`, the review log, and rule 6 ("docs are code") — plus a review pass per milestone.  

## Open

Blocked work goes here, in the shape `AGENTS.md` prescribes. **Nothing is open below.** The last item — a bare image whose entry point returns a value — closed at v1.22 by measurement, and its entry stays here as the record of how, next to the no-C `ui` direct backend, which closed at v0.88. An entry here is not a failure — a silent workaround is.

### Closed at v1.22 — a bare entry point that returns a value

**What was believed.** The probe in gate 15 that declares `fn main() -> i64` printed `value 41`
and then did not exit: `WaitForExit(8000)` was false on every run, and the gate's row said so in
`Known`. So the reading was that an entry point which returns a value ends with `ret` and a loader
that is not there, and that the epilogue's decision was wrong.

**What was measured.** The image exits. `Start-Process` on it, `WaitForExit(8000)` false, and
`HasExited` **true** with `ExitCode` **41**: the value the entry returned *is* the process status
(7 → 7, 0 → 0, 41 → 41). The false negative was the runner's, not the compiler's — `WaitForExit(ms)`
over a redirected stream answers false for a process that has already exited — so the item was
an artefact of the measurement that reported it, one layer below the pipe artefact `§ 8.101`
withdraws. `bootstrap/no-os.ps1`'s runner asks `HasExited` after the timeout now, and its two
`Known` rows are `Check`s that assert the status.

**What it is now.** A bare entry point's value is the process status — the convention a hosted
`main` already follows — and `12 § 8.101` says so in one sentence. The option this section used
to weigh ("exit with the returned value as the status") was the behaviour that shipped; what was
missing was the sentence and the row, not the lowering.

### Closed at v0.88 — karatn draws without C: the direct `ui`/GDI backend

**Facts at v0.72 (`f70266d`).** `karatn` refuses every crate that imports `ui` by name:
`uses_ui` scans line starts (`bootstrap/karatn/src/main.krt`, around line 11265) and the driver
prints one sentence and exits 65 (around line 11372); the rationale is `docs/12 § 8.25`. The C
route already draws the same crates: `docs/12 § 8.23` (the C window host linked with
`-lgdi32 -luser32`) and `§ 8.24` (the host lowered through `karatc`), and `bootstrap/gui.ps1`
compares `--frames 6 --shot --every 2` output with `[Linq.Enumerable]::SequenceEqual` — three PNG
frames byte-identical between `karat build` and `karat run`, plus a `karatc` leg (21/21 at v0.72).
The direct PE writer currently emits one import descriptor for `kernel32.dll` with ten functions
(`build()` and the ILT/IAT/hint-name/DLL blobs; `call_iat(S, C, idx)` dispatches by hard-coded
slot and `FIX_IAT` patches the IAT RVA). `tools/karat/src/ui.rs` is the data-driven Win32 reference
(two `#[link]` blocks, about forty `user32`/`gdi32` externs) and `tools/karat/src/png.rs` is the
deterministic stored-deflate PNG writer (CRC32/Adler32).

**Why it is one task and not a missing method.** A window needs layers that only produce a frame
together:

1. **Import table** — more than one DLL descriptor (`user32.dll`, `gdi32.dll`) and a
   name-to-IAT-slot table in place of the ten hand-numbered slots; hint/name RVAs and paired
   ILT/IAT entries stay aligned.
2. **ABI data** — `WNDCLASSW`/`MSG`/`PAINTSTRUCT`/`BITMAPINFO`/`RECT` layouts, UTF-16 strings, and
   the Win64 calling convention (rcx/rdx/r8/r9 plus shadow space), which the subset already follows.
3. **Callback bridge** — user32 calls back into a Karat `wnd_proc`; its address is taken as an
   immediate (a `lea` of a function label) with a correct prologue/epilogue for the callback shape.
4. **Canvas lowering** — the `ui` methods (`Color`, `Rect`, fills, text, `on_draw`) lower to the GDI
   calls the C host uses. `vendor/ui/src/lib.krt` still carries tuples/lifetimes/
   `Fn(&mut Canvas)` and is a runtime native module rather than an executable Karat unit (the
   `gui-app` manifest `[deps]` was emptied at v0.70 for this reason).
5. **Headless frame** — for `--shot`, a 32-bit DIB section and the same PNG encoding, so no visible
   window or human is required and the result is byte-comparable.

**Options.**

- **A (default first slice): headless pixels, no window.** Layers 1, 2 (bitmap/rect only), the
  `gdi32` subset needed to fill a DIB, a Karat port of the stored-deflate PNG writer, and the
  smallest canvas path. Acceptance is measured, not visual: a new
  `bootstrap/karatn/examples/` shot program whose PNG is byte-identical to the same program under
  `karat run` (rule 9: take the expected bytes from the interpreter first), wired into
  `bootstrap/karatn.ps1`; then grow it toward `gui-demo`'s frames and add a `karatn` leg to
  `bootstrap/gui.ps1`. The karatn stage0/fixpoint/C-route sizes and the `ladder.ps1`/`selfhost.ps1`
  hashes move with the code and are re-recorded in the same commit (`docs/00`, `docs/12`,
  `CHANGELOG.md`, `docs/07-review-log.md`, `AGENTS.md`).
- **B: interactive window.** Layers 1–4 plus the message loop and input. Its acceptance is a live
  window and cannot be reduced to byte comparison on a headless gate, so it needs a recorded
  desktop check in addition to A.
- **C: keep the named refusal** and spend the session on Rust `karat native` ↔ `karatn` subset
  parity (struct/`f64`/array literals/`format`), tracked as its own item.

**Landed, v0.73 (`docs/12 § 8.54`).** Layer 5 split in two, and the half that needs no device
context is in the tree: `bootstrap/karatn/examples/png.krt` is the stored-deflate PNG writer in the
subset — CRC-32 bit by bit, Adler-32, `arg(0)` for the path — and `bootstrap/karatn.ps1` now
requires stage 0, stage 1, stage 2 and `karat run` to write the same 1,108 bytes for a 16×16 frame,
and the file to pass a check made outside the compiler (every chunk CRC, the inflate, the Adler-32,
all 1,040 pixel bytes). The gate was **129/129**. The pixels themselves still come from the program,
not from a `ui` method: `uses_ui` is unchanged, and the drawing half — layers 1 to 4 plus the DIB —
is what remains of option A. Finding it produced was not in the encoder: `cmp_is_bool` read the
second `>` of `>>` as a comparison, so `let y = x >> 8;` printed `true`, which is why the encoder
writes `/ 2` where a shift would read better.
**Landed, v0.74 (`docs/12 § 8.55`).** Not a `ui` layer — the printer, because that is where two
engines disagree silently. `{:.2}` on `91.895` printed `91.89` from `karat run` and `91.90` from an
image: the double is 91.89499999999999602…, multiplying by 100 in `double` lands on exactly 9189.5,
and ties-to-even answers 9190. The scale now happens in the x87 with the control word lifted from
`0x027F` (precision = double) to extended and put back immediately, at both sites that round —
`LBL_F2S` and `LBL_KFIX`, the first of which `to_fixed` calls. `bootstrap/karatn/examples/fmt.krt` is
14 printer shapes whose 322 bytes were taken from `karat run` first; the gate is **132/132**. A
`disp8` written unsigned put one scratch slot at `[rbp+96]` and overwrote a return address on the
way, which is why slots are now bounded and the bound is written where the next encoder looks.

**Landed, v0.75 (`docs/12 § 8.55`).** `to_fixed(0)` printed `0.` where the interpreter prints `0`:
`LBL_F2S` wrote the point before asking how many places were wanted, and `LBL_KFIX` did not — one
call, two behaviours. Both test N now, and the `{}` path is untouched. `fmt.krt` gained the line
`fixed0 [0] [2] [7]`. The probe that found it also named three accepted-by-the-interpreter shapes an
image still refuses, each with a byte offset: `{:^5}`, `s.repeat(3).len()`, `3.5.to_string()`.

**Landed, v0.76 (`docs/12 § 8.55`, `§ 8.56`).** The three shapes v0.75's probe named are closed.
`{:^w}` is the pad routine twice — `len + (w - len) / 2` with the spaces in front, then `w` with
them behind — so the odd byte goes right, as Rust's does. A method now records what it answered in
`S[S_MK]` and `expr_prim` feeds that to the next `.name(..)`: `"ab".repeat(3).len()` parses.
`.len()` itself was missing and is one load of the length word on a `str`, a `[i64]`, a `[str]`, a
`[Struct]` and a `bytes`; `rt_is_num` had to name it too, or `s.len()` on a string receiver printed
an empty line. `3.5.to_string()` is one call to `LBL_F2SH`, the printer `{}` already used. A fourth
defect turned up on the way: `rt_is_split` did not skip a quoted run, so the `,` of `split(",")`
ended the piece and `let p = "a,b,c".split(","); p.join("-")` was `check 63`. `fmt.krt` is 18
shapes and 2,072 B; the gate stays **132/132** and every gate is green.
**Landed, v0.77 (`docs/12 § 8.57`).** The next probe held nineteen shapes (a `match` used as a value
is outside the executable subset, so the interpreter refuses it before an image is asked) and two
came out differently. `[3, 1, 2].push(9).join("")` printed `3129` from `karat run` and nothing from
an image: `LBL_JOIN` reads every element as a string object, so a number was a length word read from
its own value. `LBL_JNUM` converts first — `zeros(n)`, one `I2S` per element, then `LBL_JOIN` — and
`rt_method_kind` picks it from the receiver's kind. `(c + dd).len()` was `check 63` because the `(`
branch never said what its piece answered; `has_plus` and `expr_is_str` say it now, and `(5).len()`
stays refused. Three runtime labels were added, so `LBL_FIRST` moved 212 → 215.
**Landed, v0.78 (`docs/12 § 8.58`).** Twenty shapes, three disagreements. `[1.0, 2.5][0]` printed the
double's bits from an image (`4607182418800017408` where the interpreter printed `1.0`), because the
slot's kind was the integer array kind: `KIND_ARR_F64` is the element kind now, set from a literal
whose first element is a double, from a declared `[f64]`, and from `let`, and `{}` / `.join` convert
through `LBL_AFBUF` first. `[0; 3]` was `check 20` — the repeat form takes a literal count, so it is
a scan (`arr_repeat_count`) and one store per element. `1 => println!("one"),` was `check 70` — an
arm body is a block or one statement, and the one-statement path is `compile_body`'s own dispatcher,
extracted. The same shapes found `.join` and `.len()` missing from the `c` backend's method table on
`[T]`. `LBL_FIRST` 215 → 218; the thirtieth example is `arms.krt`; the statement census counts an
unbraced arm as one statement, as the Rust walker does; karatn gate **135/135**, every gate green.

**Blocked by:** nothing technical — a scope choice between A, B and C. On the next "continue" with
no redirect, proceed with A from where v0.73 left it (the DIB and the GDI fill). `uses_ui` stays an explicit exit-65 refusal
pointing at `docs/12 § 8.25`: do not delete `req`/`ens`, do not add `admit`, and do not let the
parser answer a `ui` import with a `check NN` byte offset. The language-level refusals
(`gpu-kernel`, `net-service`, `hello-os`) are a separate decision and are unchanged.

### Closed in v0.39.1 — a `const` is an item, wherever it is written

Facts, as they were. With a body of exactly `tb(S, C, R_CX);` inside `index_read`, `karatn` printed
`cannot parse near byte N (check 21)` — `expr_prim`'s "no primary here" — from both the direct
build and the C build, and the statement parsed anywhere later in the same file. What shipped was
the constant's value: `tb(S, C, 72); tb(S, C, 137); tb(S, C, 193)`.

Nothing was desynchronized. `const R_CX = 1;` is declared 200 lines *below* `index_read`, and the
first pass — `scan_fns`, the pass that exists so a call may name a function written further down —
skipped every `const` line by jumping to its `;`. So the name was unknown where it was used, and an
unknown name in an argument list comes out as the parser's "no primary here". The item's evidence
was right and its diagnosis was not, which is why it stayed open for twelve releases.

What was done. `scan_fns` registers constants: it calls `parse_const` instead of skipping the line,
and `parse_const` no longer appends a name the first pass already entered. `index_read` writes
`tb(S, C, 192 + R_CX)` again, and the image shrank 512 B because the skip loop is gone.

Guards. `bootstrap/karatn/examples/consts.krt` names a constant before it is declared, uses one in
an argument (`192 + WIDE`) and calls a function that names a third declared below everything; stage
0, stage 1 and stage 2 write the same 5,120 B image and print `1 193` / `42`, taken from `karat run`
first — `bootstrap/karatn.ps1` **52/52**. `00 § Open` now holds no item of this kind.


### Closed in v0.38 — the compiler the direct backend built, and the byte that made it crash

Facts:      The ladder's rungs 0–5 pass and rung 5b passes with them: `karatn` compiles
            `bootstrap/karatc` to 179,200 B of machine code, and that binary writes the same
            156,358 B of C for `karatn`'s source as the C-route `karatc` — and exits 0.
Root cause: `emit_kalloc`'s init rung wrote the arena's magic word with `C7 00`, which is
            `mov dword [rax]`, not `[rcx]`: the magic went into the first four bytes of the new
            chunk, the header never carried it, so **every** allocation re-ran the init rung and
            leaked a 256 MiB `VirtualAlloc`. `karatc` allocates a string per identifier as it
            emits; it exhausted the commit charge, the allocator returned 0, and the caller stored
            through it (`rip=0x140001B3B write addr=0x0`, identical every run).
How it was found: `gdb` exited normally and Windows Error Reporting logged nothing, so a 13-line
            Python `ctypes` debugger (`DEBUG_ONLY_THIS_PROCESS`, child `stdout` on a file handle)
            printed the faulting instruction, the faulting address, the faulting frame's five
            words and the arena header. `dst=0` with `srcLen=95 from=91 to=92` said the allocator
            had failed; `magic=0x2CDF0` — the file's own first word — said the magic had been
            written somewhere else.
Also fixed:  the slow path now exits 70 instead of returning 0, so an exhausted address space
            names itself instead of becoming a wild write three frames away (R61-02).
Guards:     `bootstrap/ladder.ps1` rung 5b is a hard claim again (6/6, no known-defect entry), and
            `tests/agree.ps1` grew the third verdict — `known` — that R60-02 added, which is now
            empty.
**Landed, v0.81 (`docs/12 § 8.61`).** Layer 1 is in the tree. The table is two functions —
`imp_dll(idx)` and `imp_name(idx)` — plus `dll_file(d)`, and every number that used to be written
by hand is a prefix sum over them: `obj_base() = (NDLL + 1) * 20`, `dll_ilt_off(d)`,
`slot_off(idx)`, `hn_off(idx)` and `dll_name_off(d)`. `OBJ_BASE`, `ILT_SIZE`, `HN_SIZE` and
`DLL_SIZE` are gone as constants. The plan above predicted `OBJ_BASE` would become 64 for two
DLLs; the arithmetic said **60** — two descriptors and a terminator is three twenty-byte rows —
and that is the argument for a formula rather than a constant. The second DLL is `user32.dll` with
`GetSystemMetrics`, the metric layer 2 will ask for first. The old table also turned out to be
**two bytes wrong**: `VirtualAlloc`'s hint/name entry needs 16 bytes and had 14, and it only worked
because the next entry's two-byte hint supplied the missing NUL — a coincidence a row cannot be
added on top of. The gate is structural and says so in `bootstrap/karatn.ps1` section 4a: it reads
`imports.krt`'s image and asserts two descriptors and their terminator, both DLL names, eleven
hint/name entries in slot order, every ILT slot mirrored in the IAT, and ordinal 0 plus a NUL on
every entry; the loader is the second opinion, because an image naming an export its DLL does not
have does not start and all 34 output fixtures are run. `bootstrap/karatn.ps1` is **155/155**,
stage 0 673,792 B, the fixpoint 811,520 B, the C route 707,063 B, `ladder` 7/7. What remains of
this item is layers 2–4 and the DIB, and layer 2 is half done: `ui::Color` and `ui::Rect` are
lowered as value types (`12 § 8.63`), so what is still missing is the ABI data (`WNDCLASSW`, `MSG`,
`PAINTSTRUCT`, `BITMAPINFO`, `RECT`), UTF-16 strings and the Win64 call, the message loop with its
`GetSystemMetrics` call site, the callback bridge, the canvas lowering to `gdi32`, and the headless
frame on a 32-bit DIB.

**Landed, v0.82–v0.86 (`docs/12 § 8.62`–`§ 8.66`).** Five versions, each one shape that two of
the three engines answered differently. v0.82 (`§ 8.62`): `.len()` as a *method* — `s.len()`,
`a.len()`, `b.len()`, `rows.len()` — in the evaluator, the `c` backend and `karatn`, where `karatn`
kept the answer in `S[S_MK]` and `rt_method_kind` names it on all five receiver kinds. v0.83
(`§ 8.63`): `ui` answered *one name per refusal* instead of one sentence per module, and two of its
names became values — `Color` and `Rect` are prepended to the unit as the `i64`-field source they
would have been, `App`/`Canvas`/`Exit`/`bare use`/`glob` are refused by the name that is missing,
and a name in a comment stays documentation (`ui-comment`). v0.84 (`§ 8.64`): a `const` *inside* an
`impl` is a value in all three engines — `P::ZERO` and `Color::WHITE` are read as values, bound to
locals, indexed by field, used as a method receiver, and printed; `karatn`'s struct-constant table
grew from four words per entry to six (owner and slot), `scan_impl`/`parse_impl` learned `pub` and
`const`, and the prelude declares `WHITE`/`BLACK`/`GRAY`, so `ui_white` and its fourth refusal code
were deleted rather than bypassed. Two refusals were added in the same change, each a row in
`docs/12 § 8.8`: a number-or-string `Type::NAME` constant is `check 94` in an image, and `{}` on a
runtime value is refused by name by the `c` backend (it used to emit `krt_put_s(krt_color)` and let
`cc` reject it). `karat native` still refuses `Type::NAME` in value position, and its sentence —
"`karat build` lowers it via C" — is true as of v0.84, which it was not before.
v0.85 (`§ 8.65`): half of that first refusal moved a row down instead of out of the table — a
`const` inside an `impl` holding a *number* is a value in all three engines (`S_CONST` grew an owner
word, `assoc_number` reads it, and one name in two `impl`s is two constants), while a `str` or an
`f64` inside an `impl` is still `check 94` by number, because those two tables are keyed by name
alone and a folded string literal does not set the kind track an image needs before `{}` can print
it.
v0.86 (`§ 8.66`): the gap `§ 8.65` recorded is closed the way that section said it would be — a
literal's block is already in `rax`, and what it lacked was a kind, so `expr_struct_new` and
`expr_assoc` announce `KIND_STRUCT + sd` and the postfix loop hands a struct kind to `expr_member`.
The second face is the binding: `expr_struct_kind` read the literal and stopped, so `chain_kind`
walks the `.field`/`.method(..)` hops and answers what the chain ends on.
**Landed, v0.87 (`docs/12 § 8.67`).** Layer 1 is done: the third descriptor is `gdi32.dll`, carrying
the nineteen calls the C host makes — `CreateCompatibleDC`, `CreateDIBSection`, `SelectObject`,
`DeleteObject`, `DeleteDC`, the brushes and pens, the text calls and the five shapes. `NDLL` is 3
and `NIMP` 30, every offset is still a prefix sum over the rows, and an image now carries
**80 bytes** of import directory: three descriptors, a terminator, thirty rows, each mirrored in the
IAT with a zero hint. Nothing calls a row yet: the `Canvas` the demo draws through is a value type
whose methods live in `karat run`'s Rust, `App::on_draw` takes a closure, and the window needs
`RegisterClassExW` with a callback address and a message loop. The rows are the prerequisite, and
one of them cost a lesson — a dropped row made `GetActiveProcessorCount` fall through to
`SetTextAlign`, which compiled, passed the structure check, and refused to load (`0xC0000139`).
**Now:** `bootstrap/karatn.ps1` **166/166**, stage 0 **686,080 B**, the fixpoint **825,344 B**, the
C route **711,773 B**, `ladder` 7/7. What remains of this item is layers 2–5: the ABI data
(the `BITMAPINFOHEADER` and the `RECT` field order first), `CreateDIBSection` as the image's own
frame buffer, the callback bridge, the canvas lowering that turns a `Color` and a `Rect` into the
`gdi32` calls above, and — for `gui-demo`'s own frames — `TextOutW` with a `CreateFontW` face, plus
the two rows `§ 8.66` names.
**Closed, v0.88 (`docs/12 § 8.68`).** Layers 2–5 are landed and measured, and the item above closes
with them. `karatn` compiles `examples/gui-demo` — the crate that draws — into a **69,632 B** PE32+
with no C anywhere: `__surface` asks `CreateDIBSection` for a 32-bit top-down DIB and every `Canvas`
method is a write into it, because `impl Canvas` is *Karat source* in `ui_prelude()` (779 lines
prepended to the crate), not a table in a Rust file; `Ellipse`, `RoundRect`, `CreatePen`/`MoveToEx`/
`LineTo`, per-row `vgrad`, and one `__txt` through `CreateFontW(-px, …)` + `TextOutW` are the host's
method table in the host's order, with `__wide` doing the UTF-8-to-UTF-16 conversion that took two
tries to be right; `on_draw(|canvas| { … })` is lowered by `ui_rewrite` to a `fn __draw0` appended to
the source, with a scan that now skips comments and string bodies — the compiler's own source holds
the literal `.on_draw(`, and cutting that hole stopped the self-compile at byte 521,230; a window is
`RegisterClassExW` with `__caddr(__wndproc)` — a `FIX_ABSL` fixup writing the label's address as an
`imm64` — twelve `CreateWindowExW` arguments, an `AdjustWindowRect` `RECT` read as four `i32`, and a
`PeekMessage` loop that draws, `BitBlt`s and spins 14 ms on `GetTickCount64` because `Sleep` is not
in the table.

The measurements are the acceptance: stage 0 **757,760 B** (308 fn, 725,699 B of x86-64, 714
strings), the fixpoint **972,288 B** from the pipe, from an argument, from the compiler's own write
and from the C route (**781,486 B** of exe); eight frames of `gui-demo` at `--shot` are **1,170,653 B** each
and identical to `karat run`'s byte for byte; without `--shot` the image opens a window and runs *until
it is closed*, the same answer `ui.rs` gives when `--frames` is not named (`12 § 8.68`),
and `--frames 2` still draws two and exits 0 with an empty stderr — v0.89, because a compiled
image that drew one frame and returned was the same program answering a different question, and the
user saw a flash. `bootstrap/karatn.ps1` reads **54**
import slots across four DLLs (`kernel32`, `user32`, `gdi32`, `ucrtbase` for `sin`/`cos`) and a 100-byte directory of four descriptors and a 20-byte terminator, every ILT slot mirrored
in the IAT — **175/175**.
 Finding this also closed a quadratic that had been in the C runtime since the
beginning — `krt_byte_at` called `strlen` per read, so the C route could not compile `karatn`'s own
500 KB source at all; one cached `(pointer, length)` pair made it 48.3 s (969,728 bytes then, 972,288 B now), the same
image the direct backend writes.

## Definition of done for any change

1. `karat check` green on `examples/`.
2. Trust report regenerated if claims moved.
3. `docs/` updated if syntax, diagnostics, or normative behavior moved.
4. The change description states: what is now checked, what is still assumed.













### Closed in v0.35 — a `str` parameter is a string because the kind table says so

Facts. `fn f(x: str) -> str { x + "!" }` printed `hi!` from `karat run` and crashed with
`0xC0000005` from an image `karatn` wrote: `x` was a parameter, the kind word was never written for
it, so `x + "!"` lowered as `add rax, rdx` on a pointer. The same absence made `println!("{}", x)`
print the address of `x`'s first byte. That is the whole defect, and it was one word wide.

The smallest reproducer, which is now a gate check (`bootstrap/karatn.ps1` § 13):

```karat
fn show(x: str) { println!("{}", x); }
fn main() { show("hello"); }
```

`karat run` and `karat build` print `hello`; the image `karatn` wrote printed `5368717368`. With
`params` writing `KIND_STR`, all three print `hello`.

Why it was believed to be worse than it was. Two other failures were attributed to the marking and
were not it. `karatc` emits `(void)();` where it cannot lower a method call (`[i64].push` is not in
its subset), and the `karatn`-built `karatc` crashed on four example crates — gpu-kernel, gui-demo,
net-service, physics — with the marking *off*, and on three — gpu-kernel, net-service, raytracer —
with it on. The set moved, so the marking looked like the cause; the actual difference was that
`karatc`'s own `fail` printed an address instead of its message, which is a defect in what the
compiler *says*, not in what it emits. With the word written, nine of the twelve example crates are
byte-identical on stdout and stderr between a `karatn`-built `karatc` and a `karat build`-built one
(gui-demo 6,054 B, physics 7,696 B, raytracer 9,854 B, and the six that always worked); gpu-kernel
and net-service are not compared yet because both take minutes in the C route alone — `karatc`'s
emit is quadratic in nesting depth, which is the next item in this list.

Cost, and what it bought. Marking the parameters once made `karatn` compile `karatc` in twenty
minutes instead of one second, because every string it built was its own `VirtualAlloc`; the arena
in v0.33 removed that, and the marking then cost nothing: the fixpoint is still 303,104 B byte for
byte from stage 1 and stage 2, stage 0 is 252,416 B, and the C for `karatc`'s own source is still
the C route's 90,734 B.

### Closed in v0.39 — `{}` prints a boolean as a word in every engine

Facts, as they were. `println!("{}", a == b)` printed `true` from `karat run` and `1` from an image
`karatn` wrote, because an image has one value width and one printer for numbers; the interpreter
keeps a bool. `karatc` (C route) printed `1` as well, so the open item called it a property of both
compiled backends. The last clause was wrong: `karatc` had emitted `krt_bool_str(...)` since v0.34
and the `1` came from the one program that had been checked, not from its lowering.

What was done — option (a), the expensive one, because (b) would have specified a difference away.
`karatn` has a third kind (`KIND_BOOL`), a printer routine `LBL_KBOOL` that builds `true` or `false`
in its own frame, and one predicate `expr_is_bool` that answers with four sources: the literals and
`!x`, the kind a `let` recorded, a function's declared `-> bool` (a new value `2` in `S_FN`'s fourth
word, `ret_kind`/`fn_ret_bool`), and a comparison at the piece's own bracket depth. `expr_is_str`
and `expr_is_bool` also both ask, so a string comparison prints as a word and not as a pointer.

Two findings came out of it, and both were worth the stage. First, the text scan that answers "is
this piece a comparison" did not stop at `;`, so it read on into the *next* statement: `let a = 3;`
followed by `let ok = a < 5;` marked `a` as a boolean and a program with no boolean in it printed
`true true` for `10 3`. A scan over source is a parser and needs the parser's terminators. Second,
`karatn` could not read a hexadecimal literal at all: `expr_term` took the leading `0` as a complete
number and refused the `x`, which is why the printer that writes `0x65757274` first broke the
compiler's own fixpoint. `01 § 3` has radix prefixes, `karatc` has had them since v0.27 and the Rust
lexer from the start; `karatn` now does too.

Guards. `bootstrap/karatn/examples/bool.krt` reaches a boolean four ways — a name bound to a
comparison, `!`, a call declared `-> bool`, and a comparison written where it is printed — and
`bootstrap/karatn.ps1` requires stage 0, stage 1 and stage 2 to produce the same 6,144-byte image
and to print the same 47 bytes, which were taken from `karat run` first: **49/49**. `11 § 2`'s
builtin table now says what a `{}` slot does with a `bool`, because a rule that three engines follow
by agreement and no document states is a rule that the fourth engine will break.

### Closed in v0.37 — `karatc` reads `karatn`, and the ladder runs without Rust in it

Everything in the paragraph below was true of v0.36 and is false of v0.37, so it stays as the
record of what was wrong and not as a claim about the tree.

Facts, all measured by `tests/agree.ps1` and by hand. With the refusal of R58-01 in place, over the
twelve example crates and the three bootstrap sources, `bootstrap/karatc` writes a unit for exactly
two inputs — `examples/index` (2,311 B) and its own source (90,985 B) — and refuses ten with a named
error: `accel`, `cli-demo`, `compute`, `gui-app`, `gui-demo`, `hello-os`, `http-demo`, `physics`,
`raytracer`, `bootstrap/lexer`. The names are specific and repeatable: `` `::` is not in the subset
karatc compiles``, `` `&` `` in a parameter position gives `expected a type`, `push` and the other
builtin methods give `a method karatc does not lower`, and a `let` whose initializer has no known
type gives `cannot type this let`.

The exceptions are worse than the refusals. `karatc bootstrap/karatn/src/main.krt` — the other
bootstrap compiler, 4,624 lines — exits **70** with `error[E-0700]: index N is out of bounds for
length M`: an index past the end of one of `karatc`'s own tables, not a refusal. Both builds of
`karatc` do it identically, so it is a defect in the source rather than in either backend. A
compiler that cannot read its sibling is a compiler whose tables are one size too small, and the
`E-0700` line is how this one says so.

Why this was invisible until v0.36. `karatc` counted its errors and exited 0, so every consumer —
`make`, a shell `&&`, this repository's own gates — saw success. The `.c` it wrote for `physics` had
`(void)();` where each `push` had been and `int64_t d = ;` where an expression had been; that is not
C, so nothing could have compiled it, and nothing ever did: the examples run through `karat build`
and `karat native`, which are the Rust emitters. The Karat-written compiler that reproduces itself
byte for byte is a *subset* compiler, and until v0.36 it did not say so.

**What it took, and the shape of the answer.** The `E-0700` was five defects of one species — a
table sized from the only file that had ever been fed to it — plus one hole in lowering:

  * `T`: 24,576 tokens, and `push_tok` stopped at the cap and counted a *silent* error, so the
    parser walked off the end of the table. `karatn`'s source is 32,660 tokens. Cap 65,536,
    overflow is a sentence and exit 65.
  * `N`: 32,768 nodes, and `node()` **returned 0** for the node it could not store. Cap 131,072,
    same sentence. Those two lines together are the whole difference between `E-0700` and a
    diagnostic.
  * `const CC_B = 130;` — no `: type` — did not parse, because `karatc` required an annotation it
    never wrote itself. The literal decides the type now.
  * `&   ^ << >>` were not operators. They are, at Rust's precedence, levels doubled so a level
    can be inserted without renumbering.
  * `bytes` had no type code and no lowering; `TY_BYTES` and the three builtins came with it, and
    the general form of that bug — any runtime builtin emitted as `fn_<name>`, which `cc` reports
    as "implicit declaration" — is `krt_builtin_p`.

Measured after: `karatc` writes 156,070 B of C for `karatn`'s source, `cc -O2` turns it into a
working `karatn`, and that binary writes the same **303,104 B** image as the native one; run as an
executable it writes 303,104 B again. `karatn` writes 95,478 B of C for `karatc`, and the C fixpoint
still holds byte for byte. `agree.ps1` is 19 checks: 3 within the subset (`index`, `karatc`,
`karatn`), 14 refused by name, 0 too slow — `gpu-kernel` and `net-service` left the slow list
because with the error cap they are refused early instead of ground through.

What is left of the subset, in order of cost: (1) `&T` and `&mut T` in parameter and argument
position, which most of the examples use; (2) `Enum::Variant` paths and struct/enum construction,
which `gui-demo` uses 250 times; (3) `push` and the other builtin methods, which need a growth
helper in `krt_runtime.h` and a lowering for `xs.push(v)` as a statement. Those three are what
separate "the two compilers compile each other" from "the examples run on either".



