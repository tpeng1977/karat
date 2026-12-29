## v1.34 — a closure is a function pointer, and the draw walk was counting all of them

`let twice = |x: i64| -> i64 { x * 2 };` is the first thing an application writes and the one thing
the `c` backend refused. `12 § 8.8` carried the row "a closure anywhere but the one `on_draw`
argument", and the annotation on that table ordered the application gaps first — so the gap came
first, because in C a closure with no captures *is* a function pointer and refusing it was a hole,
not a design.

    let twice = |x: i64| -> i64 { x * 2 };
    println!("{}", twice(21));           // 42

    static int64_t krt_clo_1(int64_t x_1) { return krt_add(x_1, 2LL); }
    int64_t (*twice_2)(int64_t) = krt_clo_1;

The value is the function and the call is the indirect call the machine already has a form for. The
type is `Ty::Fn(Box<Ty>, Vec<Ty>)` — a return type and a parameter list, because a C declarator is a
string the emitter should spell, not a type the rest of the backend has to parse — and `Ty::decl`
puts the name inside it: `krt_str (*say_7)(krt_str)`.

**Three refusals, each naming the cause.** A capture:

    error[E-0001]: `c` backend: a closure that captures `n` has no lowering in the `c` backend: a
    closure value there is a function pointer, so it captures nothing (`12 § 8.116`)

The evaluator's closures share the frame that wrote them (`11 § 4`) and a C function pointer cannot,
so the two engines take different closure *shapes* — and the backend says which shape it takes
instead of compiling the capturing one and dropping the capture on the floor. Two more, because a C
function pointer carries neither a signature nor a type the emitter could invent:

    error[E-0001]: `c` backend: cannot infer the type of this closure: annotate `x`'s type (`12 § 8.116`)
    error[E-0001]: `c` backend: a closure returning `P`: the backend knows `i64`, `f64`, `bool`, `str` and `()` (`12 § 8.116`)

**Two bugs in the draw path that was already there.** `find_draws_block` pushed *every* closure into
the list of `on_draw` sites, so six general closures in a crate with no `ui` produced six
`static void krt_draw_N(krt_canvas*)` prototypes for functions that never existed, and `cc` said
`unknown type name 'krt_canvas'; did you mean 'krt_chan'?`. The walk counts only a closure written as
the argument of `on_draw` now. And a closure definition is emitted beside the crate, after every body,
so each closure gets one `static …;` line in front of the bodies — the same splice the draw capture
slots already use, for the same reason.

One gate case, `closure-pointer`, asks four return types at once (`i64`, `i64` with two parameters,
`str`, `bool`), a call in a loop and an accumulator: `tests/proofs.ps1` moves **151 → 153**
comparisons, 0 failures, and `-ftrapv` and the evaluator print the same three lines.

What is still out of reach, by name: a closure as a parameter or return type of a named function, a
closure in a struct field or an array, and any capture. `karat native` and `karatc` take the `on_draw`
callback only. What is left of the application list is the tuple — `App::size` is the one construct
`examples/gui-app` cannot pass — and that is a front-end expression plus a layout, not a lowering
(`12 § 8.116`).

Gates: `check` 46 crates / 48 files (0 errors, the same 4 `W-0501`/`W-0502`), `diff` 107 files /
193,653 tokens, `shape` 107 / 1,355 items, `census` 107 / 879 functions / 18,480 statements, `run`
6/6, `proofs` 153 comparisons / 0, `native` 26/26 over 328,704 B, `agree` 45 checks, `selfhost` the
fixpoint `D53FB452B7EE1D43` and 4/4, `ladder` 7/7, `karatn` 191/191, `subset` 11/11 + 9/9 + 25
refused, `gui` 21/21, `bench` inside every ceiling, `no-os` every row, `karat check` clean.

## v1.33 — three questions a text program asks, and a table that was a claim

A program that reads a path, a config line or a log asks three things of a string: does this end
with that (`ends_with`), where is this (`find`), and what does it look like with that replaced
(`replace`). The evaluator answered none of them — `error: runtime: strings have no method` — and
the `c` backend refused `ends_with` with a sentence that contradicted its own type table:

    error[E-0001]: `c` backend: `ends_with` is not a method the `c` backend implements

`cgen::expr_ty` had answered `Ty::Bool` for that name since the `str` methods were first written,
because answering a type is a line and lowering a call is an arm. `karat check` was no help:
`scan.rs` types a method call without resolving the name, so it reported `0 error(s)` for a program
that neither engine would run. A table that types a feature the backend refuses is a claim dressed
as a fact, and it is the third opinion that `§ 8.115` is named for.

The fix is not a table row but the method, in both engines, in one version. `ends_with` inlines to
one comparison — `(strlen(S) >= strlen(X) && strcmp(S + strlen(S) - strlen(X), X) == 0)` — because
a suffix of length zero is a suffix. `find` is `krt_str_find`, `strstr` plus
`(int64_t)(hit - s)`, answering `-1` where `byte_at` answers a number out of range: a program tests
the number it has instead of a variant it does not, and `len` counts bytes, so the offset is the one
`substr` takes. `replace` is `krt_str_replace`, `strstr` in a loop, every non-overlapping occurrence,
left to right, with the empty needle following `str::replace` — `"abc".replace("", "-")` is
`-a-b-c-`.

One gate case, `str-find-replace`, asks every shape at once: a suffix that matches and one that does
not, the empty suffix, a needle at 2, a needle that is not there, the empty needle, every occurrence
replaced, none replaced, and a path with its directory removed. `tests/proofs.ps1` moves **149 →
151 comparisons / 0 failures over 22 crates**, each compared against `-ftrapv` and the evaluator;
the ten lines are byte-identical between the two engines. The header `bootstrap/selfhost.ps1` reads
first moves **97,093 → 98,410 B / 2,502 → 2,541 lines**.

The new functions also had to be written where a C reader would put them: the runtime is one
translation unit, so `krt_str_replace` above `krt_buf` is `unknown type name`, and above
`krt_buf_take` is `implicit declaration of function`. `§ 8.115` states the rule — the header's order
*is* the dependency graph — beside the three lowering rows.

`check` is **46 crates / 48 files, 0 error / 4 warning**; `diff` **107 / 193,653**; `shape` **107 /
1,355**; `census` **107 / 879 functions / 18,480 statements** — all unchanged, because this version
adds no Karat source, only two engines, three runtime functions and one case. `native` **26/26 over
328,704 B**, `selfhost` fixpoint **159,399 B / FNV `D53FB452B7EE1D43`**, `ladder` **7/7**, `karatn`
**191/191**, `subset` **11/11 + 9/9 + 25 refused**, `gui` **21/21**, `agree` **45 checks / 0
failures**, `bench` inside its ceilings, `no-os` **525 ok / 0 fail**, `docs` **13,980 lines** over 13
files, `tools/karat` **17,647 lines** in 11 files (`cgen.rs` 7,045).
## v1.32 — a `Color` is a value before it is a pixel, and a builder that declares last

`v1.32` answers the last row of the application side of `12 § 8.8` that was still refused — `{}`
on a runtime value — and finds, underneath it, that the refusal had the wrong reason. The evaluator
has printed a `Color` as `Color { r: 1, g: 2, b: 3 }` since the type existed, because it is an
ordinary struct value with field names; the `c` backend knew the same field list, and mapped the
name to `krt_color`. What it did not do was *define* `krt_color` outside the window runtime: the
two typedefs lived in `UI_RUNTIME`, which is compiled only into a crate that says `use ui`.

So the program that proves the gap is four lines and needs no window:

    println!("{} {} {}", Color::WHITE.r, Color::WHITE.g, Color::WHITE.b);

`karat run` printed `255 255 255`. `karat build` emitted `((krt_color){…}).r`, handed it to `cc`,
read `error: 'krt_color' undeclared`, and reported it as **a bug in the backend** with exit 1 — the
one outcome `§ 4` exists to forbid, reachable from a console crate. The fix is where the type is
declared, not a printer: the two typedefs moved into the base runtime, and the window runtime finds
them already there. A `ui` crate emits the same bytes as before, which is what `bootstrap/gui.ps1`
measures.

**Then the printers.** `krt_show_nv_Color` and `krt_show_nv_Rect` sit beside `krt_show_i64_arr`;
the `nv_` prefix is deliberate, so a crate that declares its own `Color` keeps `krt_show_S_Color`
(`§ 8.50`). Three paths reach them and each was measured: a slot (`krt_put_s(…, width, align)`,
where `{:>30}`, `{:<30}` and `{:^30}` pad exactly as `karat run` pads), a field inside a crate's own
struct (`show_add`, field-first), and a builder (`format!` through `krt_buf_pad`). `App` and
`Canvas` stay refused, and the sentence now says why in one word: they are **handles**, the value
is an address, `karat run` prints `<app title>`, and a crate that holds one is a `ui` crate that
`karat build` refuses before the slot is reached (`§ 8.113`).

**A second defect, older than this version.** `format!` had been emitting its builder declaration
*below* its text since v1.30, when `§ 8.111` made format arguments run at the slot's position by
draining `pre`: the macro pushed `krt_buf buf; krt_buf_init(&buf);` into `pre` and built its lines
first, so the first drain moved the declaration under the literal and `cc` answered `'buf_3'
undeclared`. Nothing in the repository wrote text before a slot — the demos use `println!` and the
two `format!` uses under `examples/` start with a slot — so it took a colour to write
`format!("in a format! {}", c)`. The fix is an order: build the lines, push the declaration, push
the lines, and the rule for every builder is "declare after you know where the statements go"
(`§ 8.114`, gate case `format-text-before-slot`).

**A number I got wrong in the same commit.** The first cut of `krt_show_nv_Rect` passed `11` for
the ten-byte `"Rect { x: "`, and `krt_buf_add` read one byte past it — `Rect { x:           ]`,
the tail of the next string. `krt_buf_lit(&b, s)` now `strlen`s the literal, so no printer has to
count; the lesson is recorded where the mistake was made (`§ 8.113`).

Four gate cases join `tests/proofs.ps1` — `color-print`, `rect-print`, `color-in-struct` and
`format-text-before-slot` — so `proofs -Fuzz 30` moves **141 → 149 comparisons / 0 failures**. The
header `bootstrap/selfhost.ps1` reads first moves **94,980 → 97,093 B / 2,458 → 2,502 lines**. `check`
is **46 crates / 48 files, 0 error / 4 warning**; `diff` **107 / 193,653**; `shape` **107 / 1,355**;
`census` **107 / 879 functions / 18,480 statements** — all unchanged, because this version adds no
Karat source, only runtime text and emitter paths. `native` **26/26 over 328,704 B**, `selfhost`
fixpoint **159,399 B / FNV `D53FB452B7EE1D43`**, `ladder` **7/7**, `karatn` **191/191**, `subset`
**11/11 + 9/9 + 25 refused**, `gui` **21/21**, `agree` **45 checks / 0 failures**,
`bench` inside its ceilings, `no-os` **525 ok / 0 fail**, `docs` **13,910 lines** over 13 files,
`tools/karat` **17,567 lines** in 11 files (`cgen.rs` 6,987).

## v1.31 — a vector edited in the middle: `insert` and `remove`, and the table that grew with them

`v1.30` gave the vector a way to shed its last element. This delivery gives it a way to change
shape anywhere: `v.insert(i, x)` and `v.remove(i)`. Rung A in `00 § M` had called this the last
`c`-backend gap of the collections row, and the label was wrong in a way worth recording: neither
method existed in the *language*. The evaluator's `Value::Arr` answered eight names and these two
were not among them, so there was nothing for a backend to lower — one version adds the method to
both engines at once, which is why `karat run` and the image agree from the first run (`12 § 8.112`).

**The bounds are the obligation that already exists, with a second upper end.** `insert` takes any
`0 <= i <= n` — `i == n` is an append and needs no new rule, so the emitter's `memmove` moves zero
bytes and nothing special happens — and `remove` takes `0 <= i < n`. Both answer out of range with
`error[E-0700]: index N is out of bounds for length M` and status 70, in the evaluator and in the
image, rather than with a new code: one obligation answering in two voices is how a language
starts to sound like two.

**Why `remove` copies before it moves.** `pop` can answer a pointer into the buffer because nothing
moves afterwards. `remove` shifts the tail down over the slot it is about to answer with, so
`krt_arr_remove(krt_arr*, i, out, esz)` writes `i * esz` bytes into a slot the caller owns, *then*
`memmove`s, then decrements. That is also why it works for every element width instead of only for
words — a struct comes out of the middle with all of its fields (`vec-middle-struct`).

**One growth rule, not two.** The doubling that `push` has carried since `12 § 8.21` moved into
`krt_arr_grow(krt_arr*, esz)` (`cap = c > 0 ? c * 2 : 4`), and both `push` and `insert` call it.
A refactor that says it changed nothing owes a measurement: the four kernels in `tests/bench.ps1`
are inside the same ceilings and this crate's table is byte-identical from both engines.

**The arguments keep their order, inside a call too.** `v.insert(v.len() - 1, v.pop())` is one
statement whose first argument reads the length its second argument changes — the shape `v1.30`
fixed one level up. `insert` routes its two arguments through the same `args_ordered` walk, and
`vec-middle-order` is the gate case: a value-first engine would print `1 3 2` where both now print
`1 2 3`.

**A crate that grows invalidates the numbers that describe it.** `12 § 8.110` had measured `vec`
at 11 lines of output, 267,785 B of exe and 77,525 B of C; it is now 111 lines of source (29 of
header) printing 16 lines, 270,989 B and 82,095 B, with `index: 0 proved, 5 kept, 5 assumed`, and
`karatc` refuses it in 20 errors at line 39 having written 5,154 B of C, where it used to be 12
errors at line 34 and 3,496 B. Every one of those was re-measured rather than adjusted. The header
`bootstrap/selfhost.ps1` checks first moved 92,892 → 94,980 B (2,458 lines), which is the gate doing
its job before it does any other job.

**Gates.** All fifteen green: `check` 46 crates / 48 files, 0 error / 4 warning; `diff` 107 files /
193,653 tokens / 0; `shape` 107 files / 1,355 items / 0; `census` 107 files / 879 functions /
18,480 statements / 0; `tests/run` 6/6; `native` 26/26 over 328,704 B; `agree` 45 checks / 0;
`proofs -Fuzz 30` 22 crates / 141 comparisons / 0; `bench` four kernels inside their ceilings;
`selfhost` fixpoint 159,399 B / `D53FB452B7EE1D43` and 4/4; `ladder` 7/7; `karatn` 191/191;
`subset` 11/11 + 9/9 + 25 refused (`vec` identical at 17 lines, still refused at line 39); `gui`
21/21; `no-os` 525 ok / 0 fail. `docs/` is 13,768 lines over 13 files.
## v1.30 — a vector that shrinks: `pop`, `clear`, and one statement's arguments run in the order written

`v1.29` closed on the one instruction that would make a crate-built table live. This delivery leaves
the ring boundary alone and closes a gap that was on the application side of it: a collection could
grow and could be emptied, but nothing could take an element *off* the end — `.pop` was refused by
name (`12 § 8.8`), with a note saying the reason was not code but a missing decision.

**The decision.** `pop` on a vector of length `n` is the read at `n - 1`, so an empty one is `a[i]`
with `i = -1`: the obligation `12 § 8.7` already defines. It therefore answers the sentence that
obligation already has — `error[E-0700]: index -1 is out of bounds for length 0`, status 70 — in
both engines, rather than `()`, `0` or an empty string. A total `pop` would have put a total read
beside `byte_at`, the one read this language makes total on purpose (`01 § 19`).

**Two runtime functions and two interception points.** `krt_arr_pop(krt_arr*, esz)` answers a
pointer into the buffer and decrements the length; `krt_arr_clear(krt_arr*)` writes the length word
and keeps the capacity. `cgen.rs`'s `fn method` catches both before any dispatch, because both need
the receiver's *place*, and both revoke the length fact a later `v[i]` would rest on — the same move
`push` makes in the other direction (`12 § 8.21`). `ty_of` answers the element type for `pop`.

**The crate found a second defect, in its own first line.** `println!("{} {}", v.len(), v.pop())`
printed `len 4` from `karat run` and `len 3` from the image. The emitter hoists anything with side
effects onto `pre`, and `pre` is flushed above the whole statement — so the mutation ran before the
argument that read what it was changing. Nothing crashed; one engine was one step ahead of the
other, which is the failure mode that prints a plausible number. Three fixes: format slots splice
their statements at their slot position and read their value there; call and method arguments record
where each argument started in `pre` and, walking backwards, capture any argument a later one
emitted statements under; binary operators insert the left operand's capture at the mark taken
before the right operand was rendered. `&&`/`||` are left as `(l && r)` because a probe showed both
engines are eager about the right operand — the gap the first draft was going to name does not
exist.

```
len 4 top 16
len 3 top 15
len 2 top 8
len 1 top 4
empty? len 0
after clear len 0
after clear+push len 1 v0 3
3 gamma beta
left 1
key 9 len 1
len 0
```

`examples/vec` is 76 lines and prints those eleven lines byte for byte from `karat run` and from a
**267,785 B** `vec.exe` (**77,525 B** of C) — including the `[str]` stack and the `[Item]` stack,
which prove the element type comes from the elements and that a struct element is copied out of the
buffer. `--empty` ends both engines at the E-0700 sentence and status 70, and the image has already
written `top `, because it writes the literal before the slot (`12 § 8.110`). The crate is the
ninth row of `bootstrap/subset.ps1`'s built table — the binary's stdout compared line for line with
the evaluator's — and the twenty-fifth of its refused table, because `karatc` does not lower the two
methods.

`tests/proofs.ps1` gains four cases: `vec-clear`, `vec-order-slot`, `vec-order-args`,
`vec-order-binop` (all `agree`, all rebuilt with `-ftrapv`), and `pop-empty` through the same
`New-Index-Case` helper the index traps use. The audit is **22 crates / 133 comparisons / 0
failures**; `bootstrap/selfhost.ps1` caught the runtime header drifting by 19 lines (92,011 →
**92,892 B**) before it caught anything else, and the fixpoint is unchanged at **159,399 B**, FNV-1a
`D53FB452B7EE1D43`.
## v1.29 — `lgdt` loads a table a crate builds: ten descriptors, and a privilege decided first

`v1.28` closed on the part of a ring change that belongs to ring 0: "an `iretq` whose `CS` names
ring 0 needs a TSS with a ring-0 stack behind it". A TSS is reached through the global descriptor
table, and the table is loaded by one instruction. This delivery lowers that instruction — `lgdt`,
`0F 01 /2` — and builds, inside a ring-3 process, the table a kernel keeps: the ring-3 code and
data segments written at the indices the live `CS` and `SS` already name, and a sixteen-byte 64-bit
available TSS descriptor whose base is an address the crate computed.

**One nibble in a family that was already lowered.** `0F 01` is one opcode byte, one ModRM byte,
and the ModRM's `reg` field picks the register: `/1` is `sidt` (`0F 01 08`), `/2` is `lgdt`
(`0F 01 10`), `/3` is `lidt` (`0F 01 18`). The emitter writes the two opcode bytes once and one ModRM
byte per name, which is what the family is; `machine_name` reads ten names now, and `fail_machine`
refuses each with an operating system present, exit 65, no image written.

**The table is data, and its layout is the machine's own selectors.** `CS` at ring 3 is `0x33` and
`SS` is `0x2B` (`12 § 8.108` read both out of a real frame), and a selector is an index times eight,
so the table carries the ring-3 code segment at descriptor 6 and the ring-3 data at 5, ring-0 code
and data at 1 and 2, zero at 0, 3 and 4, and at 8 and 9 the two halves of one TSS descriptor. `limit
79` is `len(g) * 8 - 1`, the TSS limit is `bytes - 9`, and the two bases — the table's and the TSS's
— are written one `__store8` at a time and reassembled from the bytes afterwards, halves summed
apart, so a high word that landed low would print `false`.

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

`examples/no-os-gdt` is **17,920 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the bytes,
**238 B** of stdout equal to `expected`, nothing on stderr, status **0xC0000096**; `lgdt returned`
never prints. `objdump` finds one `0F 01 10` and no `0F 01 18` and no `0F 01 08`. Both compilers in
this tree write the same 17,920 bytes.

**The probe is the delivery's sharpest fact.** `fn main() -> i64 { lgdt(0); 0 }`, `--bare`, is
**7,168 B** and ends at **0xC0000096** too — with address zero, which is never read. `12 § 8.108`'s
`iretq` probe answered `0xC0000005` because that instruction is permitted at ring 3 and faulted on
the frame it found. Two probes, two statuses: `iretq`'s faults are about memory, `lgdt`'s are about
permission, decided before the operand exists.

**Refusals, six engines.** `karat check` exits 0; `karat build` exits 3 at
``cannot infer the type of `__bptr()` ``; `karat native --no-os` exits 3 at `` `zeros` needs an
operating system `` — the first word is different from v1.28's crate, which stopped at `print`;
`karat run` exits 1 at `` unknown function `__bptr` ``; hosted `karatn` exits 65 naming `lgdt`;
`karatc` exits 65 with **86 errors**, the last of them a call to `lgdt`, after writing **8,080 B** of
half-built C.

**Gates.** `bootstrap/no-os.ps1` §19 is new: **525 rows, 0 failures** (was 497). `bootstrap/subset.ps1`
lists `examples/no-os-gdt` among the refused — **24** crates. `check` **45 crates / 47 files, 0
error, 4 warning**; `diff` **106 files / 193,120 tokens / 0**; `shape` **106 files / 1,351 items /
0**; `census` **106 files / 876 functions / 18,433 statements / 0**; `native` **26/26 over 328,704 B**;
`proofs -Fuzz 30` **21 crates / 123 comparisons / 0**; `gui` **21/21**; `agree` **44 checks / 0
failures (11 within karatc's subset, 29 refused)**; `selfhost`, `ladder` and `karatn` re-measured
because the compiler's own source moved.

**Where the wall still is.** The table is now a crate's data and every byte of it is read back; the
instruction that makes it live is the permission this delivery measured the absence of. Still
missing, in order: a descriptor table installed and an interrupt table installed (`lidt`, at ring 0),
`ltr` with selector `0x10` and a ring-0 `RSP0` behind it, a timer (`12 § 8.105` lists the ports), a
bootloader, and paging.
## v1.28 — `iretq` pops a frame a crate writes, and the stack moves one instruction

`v1.27` closed with three things a kernel still needs, in the order they are needed: a **timer** to
make the interrupt arrive, `iretq` to return from it, and ring 0 to install a table at all. This
delivery lowers the second: `iretq`, the instruction that takes the processor back to the frame an
interrupt pushed. The finding is that a *crate* can build that frame — every word of it — out of
numbers it computes, and that the instruction executes in a process exactly when the stack it reads
is where the crate put it, to the word.

**Two bytes, and the `REX.W` in front of them is the instruction.** `CF` alone pops a sixteen-bit
frame and `66 CF` a thirty-two-bit one; the sixty-four-bit return is `48 CF`. `machine_name` reads
nine names now — `hlt`, `cli`, `sti`, `outb`, `inb`, `rdtsc`, `lidt`, `sidt`, `iretq` — and the
emitter writes `tb(S, C, 72)` then `tb(S, C, 207)`, in the same block as `sti`. It is bare-only,
like the eight before it: with an operating system present `fail_machine` answers
``karatn: `iretq` is a machine instruction, and this image has an operating system (12 § 8.95)``
and exits 65.

**The frame is arithmetic a crate can do.** `examples/no-os-iret` takes a 16 KB block, asks
`__bptr` for its first payload byte, and computes two *indexes* rather than any address the compiler
had to know:

| word | value | why |
|---|---|---|
| return slot | `(h0 + 48 - sa) / 8` = **1029** | `__ctx_switch` pushes six registers, then returns into `+48` |
| frame | `(h0 - 976 - sa) / 8` = **901** | `hop`'s prologue reserves 1,024 bytes; the frame's last word is at `h0 - 8` |

and then writes the five words `iretq` will pop: `__caddr(landed)`, `51` (`CS` = `0x33`), `2`
(`RFLAGS`, bit 1 set), `sa + 12288` (a stack the crate chose), `43` (`SS` = `0x2B`). It prints the
arithmetic before it hands over, so the eight lines are the measurement:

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

`h0 sixteen 0` is `h0 % 16`, and it is the line that would have saved a day.

**One word off, and the same instruction faults on a zero selector.** `__bptr` returns the payload,
which sits eight bytes past a sixty-four-byte aligned header, so `sa ≡ 8 (mod 16)`. Taking
`h0 = sa + 8192` made `h0 ≡ 8 (mod 16)`, and the `and rsp, -16` in `hop` moved `rsp` from `h0 + 48`
to `h0 + 40`: the frame written at 901 was popped from 900, `rip` became zeros, the selector became
0, and the machine answered **`0xC0000005`** on a frame every printed number called correct. `gdb
-batch` stopped it at `0x14000198f  iretq`, `rsp = 0x140005c50` — that is `h0 + 40 - 1024` — and
`x/8gx $rsp-8` showed the frame one word low. `h0 = sa + 8184` makes `h0 ≡ 0 (mod 16)` and the
instruction lands on the crate's words. A second off-by-one sat beside it: the return slot was
written at 1030 first, and the machine jumped to address 0 — invisible either way, because the image
prints the same twelve lines into and out of a wrong frame.

**The image, measured.** **10,752 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the
bytes, **112 bytes** on stdout equal to `expected` byte for byte, nothing on stderr, status
**0xC0000096** — which is `fin`'s `hlt`, the last thing that runs, and not a fault. `hop returned`
and `switch returned` are never printed: a delivery that goes *into* the frame and never comes back
is told apart from one that faults by the two lines that are absent. `objdump` finds exactly one
`48 cf` and no other `iret` form, and both compilers in this tree write the same 10,752 bytes, byte
for byte.

**The instruction alone answers a different status.** `fn main() -> i64 { iretq(); 0 }`, `--bare`:
**7,168 B**, **`0xC0000005`**, nothing on either stream, no import directory — there is no frame, so
the instruction reads a stack the image never wrote. The pair is the thing a kernel author needs to
keep apart: `0xC0000096` says the machine was asked for something only ring 0 may do; `0xC0000005`
says the memory was not there. Hosted `karatn` refuses the probe and names `iretq`; `karatc` answers
``a call to `iretq`: this unit declares no function of that name (12 § 8.13)``, `1 error(s) - no C
written`, exit 65.

**And the crate is refused by four of six engines at a name that is not the instruction.**

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-iret` | 0 | `1 crate(s), 1 file(s): 0 error(s), 0 warning(s)` |
| `karat build examples/no-os-iret` | 3 | ``error[E-0001]: `c` backend: `hlt` is not a builtin the `c` backend implements`` |
| `karat native --no-os examples/no-os-iret` | 3 | ``direct backend: `print` needs an operating system`` |
| `karat run examples/no-os-iret` | 1 | ``error: runtime: unknown function `__bptr` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `hlt` is a machine instruction, and this image has an operating system (12 § 8.95)`` |
| `karatc src` | 65 | five names — `hlt`, then `iretq`, then ``line 78: cannot type this `let' (at `;')`` — and 2,643 B of half-built C on stdout |

The crate that runs furthest into a kernel is refused by four of the six at a `print` or at `hlt`.

**Gates.** `bootstrap/no-os.ps1` gains §18 — twenty-seven rows over two images and one hosted
refusal — and reports **497 ok / 0 fail**, up from **470**; `bootstrap/subset.ps1` lists
`no-os-iret` among the refused, **23 refused**, up from 22. `karat check` **44 crates / 46 files, 0
error, 4 warning**; `diff` **105 files / 192,077 tokens / 0**; `shape` **105 files / 1,344 items /
0**; `census` **105 files / 875 functions / 18,370 statements / 0**; `tests/run.ps1` **6/6**;
`tests/agree.ps1` **43 checks / 0 failures** (11 within `karatc`'s subset, 28 refused);
`tests/native.ps1` **26/26** over 328,704 B; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123
comparisons / 0**; `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/selfhost.ps1`
the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`), 4/4; `bootstrap/ladder.ps1` **7/7** —
`karatn`'s C now **572,876 B**, stage 2 **567,318 B**, stage 3 and the fixpoint **1,143,296 B**,
`karatc` as machine code **341,504 B**; `bootstrap/karatn.ps1` **191/191**; `bootstrap/gui.ps1`
**21/21**. `docs/` is 13 files, **13,268 lines**. `12 § 8.108` states the delivery, `00 § Canonical
numbers`, `03 § 2` and `07 Pass 153` carry the numbers.

**What this buys and what it does not.** A process can compute a return frame, write every word of
it into memory it owns, and take an image all the way to an instruction that pops it — and the only
thing that stands between that and a kernel is privilege, not knowledge: the same instruction
answers `0xC0000096` at ring 3 and would answer a restored ring with a frame. What remains, in the
order it is needed: a **timer** to make the interrupt arrive at all, **ring 0** to install the table
and a **TSS** to give the return a stack, then **paging** and a **bootloader** to be the thing that
loads this image in the first place.
## v1.27 — a gate in the table, built out of the crate's own buffer

`v1.26` closed with a list of three things a kernel still needs, and the first was "a **gate**
written into the table". It also closed with a sentence it had no business asserting: that the
address `lidt` takes had to be a literal "because an image has no way to name one of its own
buffers". That is false, and this delivery is what it took to find out. `__bptr(b)` has answered
the first payload byte of a block since `12 § 8.68` — `mov rax, [rax]; add rax, 8` — and, unlike
`__store8`, it carries no bare-image gate. A bare image could always point at its own array.

**Identity first, because an address is a claim.** `examples/no-os-gate` spends its first line
proving that `__bptr` named the block the crate declared: `probe = zeros(1)`,
`pbase = __bptr(probe)`, `probe[0] = 0x00088E0000000010`, then eight `__load8`, which print

```
probe bytes 16 0 0 0 0 142 8 0
```

— the constant's little-endian bytes, read back through an address the program computed. A base
that named the loader's page or a stale frame cannot return them, so every `__store8` after this
line writes into memory the crate owns.

**Sixteen bytes that are a table.** Gate 0 of a 256-entry table is a selector, a type word and a
sixty-four-bit offset, and the crate writes it in the order the hardware reads it:

| bytes | what | where it comes from |
|---|---|---|
| 0–1 | the handler's bits 0–15 | `__caddr(handler) % 256`, `/ 256 % 256` |
| 2–3 | the code selector `0x0008` | `const SEL: i64 = 8` |
| 4 | IST and the low five type bits, zero | `0` |
| 5 | `0x8E` — present, DPL 0, 64-bit interrupt gate | `const GATE: i64 = 142` |
| 6–7 | the handler's bits 16–31 | `/ 65536 % 256`, `/ 16777216 % 256` |
| 8–9 | the handler's bits 32–63 | `/ 4294967296 % 256`, `/ 1099511627776 % 256` |
| 10–15 | reserved | `0` |

`__caddr(handler)` is a live code address, so the descriptor points at an instruction that exists.
The table is `zeros(512)` — 512 words, 4,096 bytes — sized by `len(table) * 8` rather than by a
literal, so the limit the crate prints is the one `lidt` would be given: **4,095** over 256 gates.
Every field is then read back with `__load8` and compared with the value written, and the four
booleans the crate prints are the measurement:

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

`type 142` is `0x8E` in decimal because this image's printer writes `i64`; a hexadecimal slot would
be a second feature in the same version. The reserved bytes are checked apart from the offset's
high half on purpose — `off_hi` stays true whatever bytes 10 and 11 hold, and a dirty reserved
field is a table a processor refuses.

**The image, measured.** **13,824 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the
bytes, **176 bytes** on stdout equal to its `expected`, **nothing** on stderr, and status
**0xC0000096** (`STATUS_PRIVILEGED_INSTRUCTION`). The last line, `lidt returned`, is never printed.
`objdump` finds exactly one `0f 01 18` (`lidt [rax]`), no `0f 01 08` (`sidt`), and the sixteen
bytes arriving as sixteen one-byte stores (`mov BYTE PTR [rcx], dl`, `88 11`) — the `__store8`
lowering of `12 § 8.88`, not a `memcpy`. Both compilers in this tree write the same 13,824 bytes,
byte for byte.

`v1.26` ran `lidt` on an empty image and got the same status, and the honest reading was that the
status might have been about the address. It was not: the address is mapped, the bytes are the
bytes, and the answer is unchanged. **An interrupt table is a process's object to build and a
kernel's to install, and those two halves are now separately visible.**

**The refusal is one name earlier than the instruction.** This is the second finding, and it is
the widest refusal spread in the tree:

| command | exit | first line |
|---|---|---|
| `karat check examples/no-os-gate` | 0 | `1 crate(s), 1 file(s): 0 error(s), 0 warning(s)` |
| `karat build examples/no-os-gate` | 3 | ``error[E-0001]: `c` backend: cannot infer the type of `__bptr()` `` |
| `karat run examples/no-os-gate` | 1 | ``error: runtime: unknown function `__bptr` `` |
| `karatn src out.exe` (no `--bare`) | 65 | ``karatn: `__store8` writes to an address, and this image has an operating system (12 § 8.88)`` |
| `karatc src` | 65 | type error at the `let` that would hold the address, then one error per name, no C |

Not one of them refuses `lidt`. The hosted refusal is about the function that takes an *address*:
`__bptr` returns one and `__store8` writes through one, and the name in the sentence is whichever
the lowering meets first — so the gate asserts the sentence's half (does it say "writes to an
address"?) and not the builtin's name. In `v1.26`'s crate, which passed `lidt` a literal, the
refusal named `lidt` because nothing else in it touched an address. As soon as a crate has an
address of its own, the boundary moves one name earlier.

**Gates.** `bootstrap/no-os.ps1` gains §17 and a `-KaratnNative` parameter (with a `Known` row if
that compiler has not been built yet), and reports **470 ok / 0 fail**, up from **451**. It asserts
the size, the absent import table, the absent `kernel32`, the absent `lidt returned`, one
`0f 01 18` and no `0f 01 08`, sixteen one-byte stores and the two compilers' byte equality.
`bootstrap/subset.ps1` lists `no-os-gate` among the refused — **22 refused**, up from 21 — with
`karatc`'s own first sentence beside the name.

`karat check` **43 crates / 45 files, 0 error, 4 warning**; `diff` **104 files / 191,696 tokens /
0**; `shape` **104 files / 1,337 items / 0**; `census` **104 files / 871 functions / 18,332
statements / 0**; `tests/run.ps1` **6/6**; `tests/agree.ps1` **42 checks / 0 failures** (11 within
`karatc`'s subset, 27 refused); `tests/native.ps1` **26/26** over 328,704 B; `tests/proofs.ps1
-Fuzz 30` **21 crates / 123 comparisons / 0**; `tests/bench.ps1` four kernels inside their
ceilings; `bootstrap/selfhost.ps1` the C fixpoint at **159,399 B** (`D53FB452B7EE1D43`), 4/4;
`bootstrap/ladder.ps1` **7/7**; `bootstrap/gui.ps1` **21/21**; `bootstrap/karatn.ps1` every row
green. `12 § 8.107` states the delivery, `00 § Canonical numbers`, `03 § 2` and `07 Pass 152`
carry the numbers, and `examples/no-os-idt`'s header now takes back the sentence it wrote.

**What this buys and what it does not.** A process can build a complete, legal interrupt gate, read
every byte of it back, and size the table it sits in. It cannot install it. Three things remain in
the order they are needed: a **timer** to make the interrupt arrive, `iretq` to return from it, and
ring 0 to install a table at all.
## v1.26 — an interrupt table a process can build, and the two instructions it cannot use

`v1.25` measured the ring boundary for `cli`, `hlt` and `sti` and then *asserted* the fourth case:
"`lidt` is a ring-0 instruction, so the table cannot be installed from a process, and an image that
executed `lidt` would fault exactly as the three above do". This delivery lowers the two
instructions that sentence is about — `lidt` and `sidt` — and runs them, one instruction to a
program, and the measurement came back with a status the sentence did not predict.

**Two names, and they are one instruction with a different field.** `0F 01 /3` loads the interrupt
descriptor table register; `0F 01 /1` stores it. The operand is the address of a ten-byte
descriptor in `rax` — base register, no displacement, because a bare image has no second register
to spare (`12 § 8.88` is the stance `__store8` takes) — and both answer a unit:

| instruction | emitted bytes | `objdump -d` | bare images |
|---|---|---|---|
| `lidt(addr)` | `0F 01 18` | `lidt [rax]` | yes; refused with an operating system present, exit 65 |
| `sidt(addr)` | `0F 01 08` | `sidt [rax]` | yes; refused with one, exit 65 |

`machine_name` reads their names the way it reads the six of `§ 8.95` — the six are eight now —
and `fail_os` refuses them with an operating system present: ``karatn: `sidt` is a machine
instruction, and this image has an operating system (12 § 8.95)``.

**The finding: `sidt` does not end with 0xC0000096.** Two one-instruction programs, `--bare`,
**7,168 B** each, import directory `(0, 0)`, nothing on either stream:

| program | status | reading |
|---|---|---|
| `fn main() -> i64 { lidt(4096); 0 }` | **0xC0000096** `STATUS_PRIVILEGED_INSTRUCTION` | installing a table is a ring-0 act |
| `fn main() -> i64 { sidt(4096); 0 }` | **0xC0000005** `STATUS_ACCESS_VIOLATION` | the instruction *ran*; its store faulted |

The second row is the delivery's result. `0xC0000096` would have meant "ring 3 may not execute
`sidt`"; the status the machine gave means the instruction executed and the write to address 4,096
— the first page of the address space, reserved and never mapped — failed. **This machine does not
enforce UMIP, so a ring-3 process may read the interrupt descriptor table it may not replace.**

**`examples/no-os-idt`.** The table, built by the crate: 256 gates of sixteen bytes is
`zeros(512)`, two words per gate, so `len(table) / 2` is **256**, `len(table) * 8` is **4,096**, and
the limit an installer would be given is `len(table) * 8 - 1` = **4,095** — computed from the array
rather than written as a literal. The crate prints three lines, then `sidt(4096)`, and the fourth
line it would have printed next never appears:

```
gates 256 bytes 4096
limit 4095
sidt at 4096
```

**8,192 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in the bytes, **45 bytes** on stdout
equal to its `expected` byte for byte, an empty stderr, and status **0xC0000005**. `objdump` finds
exactly one `0f 01 08`. Both compilers in the tree — `karatn` and `karatn` built by the C route —
write the same 8,192 bytes.

**Four engines, four refusals.** `karat check` passes (1 file, 1 fn, 0 error); `karat build` exits
3 (``error[E-0001]: `c` backend: `sidt` is not a builtin the `c` backend implements``); `karat run`
prints the three lines and then ``error: runtime: unknown function `sidt` ``; `karatn` without
`--bare` exits 65 and writes no image; `karatc` exits 65 with ``a call to `sidt`: this unit
declares no function of that name (12 § 8.13)`` and is listed refused in `bootstrap/subset.ps1`.

**Why the address is a literal.** `lidt` and `sidt` take a number, and the language cannot make one
out of an array: `[i64]` is an address and a length at run time, with no cast from the one to the
other. So the crate pins **4,096** — a page no Windows process maps — and the fault stays a fact
about the instruction; a `__addr(x)` builtin is named in `12 § 8.106` as work this delivery does
not do.

**Gates.** `no-os` **451 ok / 0 fail** (426 before; § 16 is the new section), `diff` **103 files /
191,042 tokens / 0**, `shape` **103 files / 1,332 items / 0**, `census` **103 files / 869
functions / 18,286 statements / 0**, `check` **42 crates / 44 files, 0 error, 4 warning**;
`karat build` **882,404 B** and `karat native` **888,832 B**, the self-compiled image
**1,142,784 B** and identical from the pipe, from an argument and from the compiler's own file
write. `docs/12` gains `§ 8.106` and `§ 8.95` gains a measured paragraph; `docs/03 § 2` says the
boundary now has a second number; `docs/07` gets Pass 151.
## v1.25 — a run queue, a quantum, and the two instructions ring 3 may not execute

`v1.24` made a context that finishes and hands control back to whoever made it. A demo can stop
there; a scheduler cannot, because a context that never finishes is a machine that never comes
back, and a context that finishes must be replaced by another. This delivery is the first queue:
three contexts, a root that walks them in a fixed order, one quantum per turn, twelve switches, and
a clock read that says the slices happened. It is also the delivery where the ring boundary
`§ 8.95` had been *asserting* since v1.18 becomes a number the machine itself returns.

**`examples/no-os-slice`.** `main` makes three contexts out of `zeros(3)` and the same `task` body,
with arguments 1, 2 and 3; each task takes four slices of eight units of work and switches back
between the first three, exiting instead of the fourth. The root walks the queue `a, b, c` five
times, but it hands a turn only to a context whose **state word is still `0`** — the word `8.104`
writes — because a switch into a finished context is the refusal, status 72. The image is
**10,752 B**, `PE32+`, import directory `(0, 0)`, no `kernel32` in it; it writes **187 bytes** equal
to its `expected` with an empty stderr, and exits **12**, which is `main`'s value and the number of
switches: three tasks, four slices each.

**The quantum is a budget of work and not of time, and that is a measurement.** A slice that ended
on a timer would end at a different point on every machine, and a gate compares bytes; so a task
counts its own units in its own frame and gives the machine back after eight of them. The clock is
the other half of the claim rather than the thing that decides it: each task reads `rdtsc` once at
its entry and once at its exit and prints `clock 1` when the difference was positive, and no
program can fold that away, because a unit is a forty-turn loop and a slice is eight of them. The
digits are the arithmetic and not a run: one unit for argument `a` is `2340 + 40 * ((a + k) % 7)`
summed over eight `k`, so a slice is 19,600, 19,640 and 19,680 for 1, 2 and 3, four slices give
78,400, 78,560 and 78,720, and the ten lines — `round 0..4 state`, three `task` lines, `switches 12`
— are the `expected` file byte for byte.

**One defect, and the handle has three elements.** The first draft kept `slices`, `work` and
`cycles` in `me[3]`, `me[4]` and `me[6]`. The image started and was gone — **0xC000001D**,
`STATUS_ILLEGAL_INSTRUCTION`, nothing on either stream — because `__ctx_new` builds `zeros(3)` and
`me[3]` is an index off the end, which the index check turns into `ud2`. Five probes narrowed it
(print → one switch and one exit → three handles in a loop → a write and a read of `me[3]` → a
`while` on `me[3]`), and the fix is the one the crate's comment states: counters are locals,
because the handle belongs to the routines in `8.103`/`8.104` and a scheduler reads it, it does not
live in it.

**Ring 3, measured: 0xC0000096.** Three one-instruction programs — `fn main() -> i64 { cli(); 0 }`,
`hlt()`, `sti()` — each built with `--bare` into **7,168 B** with no import table, each run as a
process and each ending with **0xC0000096**, `STATUS_PRIVILEGED_INSTRUCTION`, and nothing on either
stream. The encoding is right (section 9 proves the bytes `FA`, `F4`, `FB`), so the fault is the
machine's, and `lidt` — the instruction that would install an interrupt table — is the same class.
`§ 8.95` said the process "would end"; it now says with which status.

**What a preemptive slice still needs, in order.** An interrupt table at ring 0 (`lidt`, and a gate
to load it with), a timer (the PIT or the APIC's), a planner that chooses the next context at the
interrupt rather than at the return, and a way back into ring 3 (`iretq` with a TSS behind it) —
because the switch this delivery does is a `ret` in the same ring the caller was in. `§ 8.105`
writes the four down, with what each one costs, and what this delivery is not: no timer, no
interrupt, no preemption, no supervisor that frees a finished context's stack, and a quantum of
work that a real-time scheduler would call unacceptable.

**One claim in the record corrected.** `§ 8.95` has carried "a ring-3 image that executes `cli`
would end the process" since v1.18 without a number beside it and with no run at ring 3 behind it.
The claim was right and the evidence was missing; the same three programs that measure it are now
gate rows, and the section says "measured at v1.25" in the place where it used to reason.

**Fifteen gates green on this tree.** `karat check` over **41 crates (43 files)**: 0 errors, the
four `W-0501`/`W-0502` in `karatn` the only warnings; `tests/run.ps1` 6/6; `tests/agree.ps1`
**40 checks / 0 failures** (11 crates inside `karatc`'s subset, 25 refused by name), its last row
the ladder reproducing the same **1,141,248**-byte image; `diff` **102 files / 190,827 tokens /
0**; `shape` **1,330 items**, 1 skipped declaration form, **0**; `census` **868 functions /
18,263 statements / 0**; `selfhost` the C fixpoint at **159,399** B (stage 2 353,074 B, FNV-1a
`D53FB452B7EE1D43`) and 4/4; `tests/native.ps1` **26/26** over **328,704** B of image;
`tests/proofs.ps1 -Fuzz 30` **21 crates / 123 comparisons / 0**; `bootstrap/karatn.ps1`
**191/191**; `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/ladder.ps1` **7/7**
— `karat build` 422,838 B, the C for `karatn` **571,989** B, one `cc -O2` 566,294 B, then
**1,141,248** bytes from that compiler and the same from the one it wrote, and `karatc` as machine
code **341,504** B writing the same 571,989; `bootstrap/subset.ps1` **11/11** by `karatc`, **8/8**
by `karat build`, **20** refused by name; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1`
**426 ok / 0 known / 0 fail** (the 394 of v1.24 plus the 32 rows of the two new sections).

`karatn` is unchanged by this delivery — **603,578 B / 16,620 lines / 353 functions / 167 goals**;
`karat build` writes it as **881,892 B**, `karat native` as **887,808 B** (853,923 B of x86-64,
770 strings), and it compiles itself into **1,141,248 B**, identical from the pipe, from an
argument, from the file it writes and from the C route. Nothing in the Rust front end or in
`bootstrap/karatn/src/main.krt` moved: the two new gate sections are programs the compiler is
asked to refuse or to build, which is the other half of a claim about what it can do.

`karat run` refuses the crate because `` `task` is a function; call it with `()` ``, `karat build`
because ``cannot infer the type of `rdtsc()` `` (exit 3), `karatn` without `--bare` because
`` `rdtsc` is a machine instruction, and this image has an operating system `` (exit 65, no image
written), and `karatc` with **14 errors and no C** — each refusal the sentence the crate is
written to earn.
## v1.24 — a context that finishes: `__ctx_exit`, a state word, and status 72

`v1.23` gave a bare image a second stack and one instruction that changes stacks, and it said the
honest thing about what it lacked: a context that returns ends the process, because there is no
supervisor to hand its value back to. That is right for a demo whose last line is the answer, and
wrong for a scheduler — a task that finishes must not stop the machine. This delivery is the other
half: a context says it is done, and control goes back to whoever made it.

**A third name, and one element the program can read.** `__ctx_exit(me)` takes the handle a context
was handed — the second argument of every context function — so a context that made children passes
its own along and a child's exit comes back to it. The handle is three elements now:

- `[0]` — the stack pointer a later switch loads. Written by `__ctx_switch` and by `__ctx_exit` on
  their way out.
- `[1]` — the parent, written once by `__ctx_new`. `__ctx_exit` reads it here rather than from
  `%r15`, because callee-saved is a promise to the caller and not a fact about a body that is
  entitled to use the register.
- `[2]` — `0` while the context is live, `1` once it has finished. An ordinary array read, so a
  program checks what it scheduled: `a[2]` after a handoff is the fact "this finished".

**`__ctx_exit` is 23 instructions and 60 bytes**, with no frame of its own — a frame would be written
on the stack it is about to hand over. Six pushes, the parent out of element 1, `1` into element 2,
this `rsp` into `[0]`, the parent's `rsp` out of its `[1]`, six pops, `ret` into the parent's own
switch. A root has no parent (`[1]` is `0`), and an exit from a root is refused.

**Two blocks a switch may not resume, and status 72.** `__ctx_switch` grew a guard before it loads a
stack pointer, because `ret` into nothing is the failure mode of every hand-written scheduler: a
context whose state word says finished (`[2] != 0`), or a block whose stack has never been saved
(`[0] == 0`), ends the process with **status 72 and no output** — no words, because neither routine
has a frame to assemble a sentence in (the precedent is `§ 8.11`'s silent store trap). 72 and not
70, so a test can tell a switch handed an impossible block from an index that was out of bounds.

**`examples/no-os-super`** is the crate that proves nesting: `main` makes `mid` from the root and
`mid` makes `leaf` from itself, so `leaf`'s exit returns into a context suspended inside a switch it
made. Five lines come out — `root spawns mid state 0`, `mid 7 spawns leaf state 0`, `leaf 107
running state 0`, `mid sees leaf state 1`, `root sees mid state 1` — the image is **9,728 B**,
`PE32+`, import directory `(0, 0)`, no `kernel32` in it, it writes **119 bytes** equal to its
`expected` with an empty stderr and exits **7** (`main`'s value, reached after both children handed
control back). Three programs the gate writes and builds on the spot — a second switch into a
finished context, an `__ctx_exit` on a root, and a switch into a `zeros(3)` nothing has ever been
saved into — each end with status 72 and nothing on either stream.

**One crate had to change, and its claim did not.** `examples/no-os-ctx` hands its root to a worker
with `__ctx_switch(me, root)`, and the guard now reads `root[2]`; with the v1.23 root of `zeros(1)`
that read was out of bounds and the run ended 72 where the crate's own expectation says 3. The root
is `zeros(3)`, with the reason written beside it — a root a context hands control back to is
switched *into* as well — and the **34 bytes** and the status **3** are unchanged.

**On demand, and re-measured.** `names_ctx` scans for a third name (`__ctx_exit`), `LBL_CTX_EXIT` and
`LBL_CTX_BAD` are 242 and 243 so `LBL_FIRST` moved 242 → 244, and `bare_carries` names both or a bare
image's call would be refused as a routine it does not have. `examples/no-os` is still **10,752 B**
and `examples/no-os-num` still **8,704 B** — the sizes v1.22 wrote.

**One defect, and it was an encoding that read as a comment.** `mov qword [rcx+24], 1` came out as
`48 C7 41 18 01`: `C7 /0` takes a sign-extended imm32, there is no imm8 form of `mov r/m64`, so the
decoder swallowed the next instruction as its immediate and the state word became
`0xffffffffc18b4801`. The crate printed `mid sees leaf state -1047836671` — the encoding, printed —
and `objdump` is what found it; the fix is `mov $0x1,%eax; mov %rax,0x18(%rcx)`. A store of a small
constant to memory is two instructions in this emitter.

**Two claims in the record corrected.** `§ 8.103` said the handle was one element, gave `no-os-ctx`
five `syscall`s / two `mov $0x2c` / one `mov $-1`, and called a timer and an interrupt table "the
next delivery's problem". The handle is three elements, the counts are six / three / two with the
same 34 bytes and the same status 3, and the timer did not arrive — this delivery spent itself on
the ending, and `§ 8.104` says so. `§ 8.104` carries the routine, the guard, the reasons, the
measurements and a list of what is still missing: no preemption, no interrupt-driven switch, no
supervisor that frees a finished context's stack (a program that makes one context per task leaks
one arena block per task), no TLS, no x87/SSE control-word save, no guard page.

**Fifteen gates green on this tree.** `karat check` over **40 crates (42 files)**: 0 errors, the four
`W-0501`/`W-0502` in `karatn` the only warnings; `tests/run.ps1` 6/6; `tests/agree.ps1` **39 checks / 0 failures** (11 crates inside
`karatc`'s subset, 24 refused by name), its last row the compiler reproducing the same
**1,141,248**-byte image; `diff` **101
files / 190,379 tokens / 0**; `shape` **1,323 items**, 1 skipped declaration form, **0**; `census`
**865 functions / 18,220 statements / 0**; `selfhost` the C fixpoint at **159,399** B (stage 2
353,074 B, FNV-1a `D53FB452B7EE1D43`) and 4/4; `tests/native.ps1` **26/26** over **328,704** B of
image; `tests/proofs.ps1 -Fuzz 30` **21 crates / 123 comparisons / 0**; `bootstrap/karatn.ps1`
**191/191**; `tests/bench.ps1` four kernels inside their ceilings; `bootstrap/ladder.ps1` **7/7** —
`karat build` 422,838 B, the C for `karatn` **571,989** B, one `cc -O2` 566,294 B, then **1,141,248**
bytes from that compiler and the same from the one it wrote, and `karatc` as machine code
**341,504** B writing the same 571,989; `bootstrap/subset.ps1` **11/11** by `karatc`, **8/8** by
`karat build`, **19** refused by name; `bootstrap/gui.ps1` **21/21**; `bootstrap/no-os.ps1`
**394 ok / 0 known / 0 fail**.

`karatn` is **603,578 B / 16,620 lines / 353 functions / 167 goals**; `karat build` writes it as
**881,892 B**, `karat native` as **887,808 B** (853,923 B of x86-64, 770 strings), and it compiles
itself into **1,141,248 B** — identical from the pipe, from an argument, from the file it writes and
from the C route. 

`` `karat run` `` because a function is not a value it can call, `` `karat build` `` because `__ctx_exit`
is not a builtin it implements, and `karatc` with ``a call to `__ctx_exit`: this unit declares no
function of that name``.
## v1.23 — a second context: a stack of its own, and one instruction that changes stacks

`v1.21` gave a bare image a task table: it can start a function, wait for it and read its answer.
Every one of those twelve requests runs to completion on one stack, so a program that wants two
lines of work *in flight* had nothing to switch to. This delivery is that switch, and it is the
first thing in this repository that changes stacks with no operating system in the way.

**Two names, and they are the whole language surface.** Both exist only in a bare image; a hosted
image refuses them in one sentence, because an operating system can make a stack without help:

- `__ctx_new(entry, words, arg, parent)` returns a one-element `[i64]` whose element 0 is the new
  stack's initial `rsp` — one arena block of `words * 8` bytes, with an eight-word frame at the top
  of it: `r15` = parent, `r14` = the handle itself, `r13` = entry, `r12` = the argument, `rbp` = 0,
  `rbx` = 0, and the address the fresh stack returns into.
- `__ctx_switch(from, to)` stores this stack's `rsp` into `from[0]`, loads `to[0]` into `rsp`, and
  returns into the other stack: six pushes, six pops, a `ret`, no frame and no `call`. Six
  registers and an `rsp` are a context, because those six are what the ABI promises a callee keeps.

The function a context runs has one signature — `(arg: i64, me: [i64], parent: [i64]) -> i64` — and
its `return` is its process's end. There is no supervisor to return to and this delivery does not
invent one, so a context that wants to keep going switches, and a context that returns is finished.

**`examples/no-os-ctx`** is the crate that proves the switch is real: `main` builds one context,
then they take turns — `r0`, `w0`, `r1`, `w1`, `r2`, `w2` — and the last one to return ends the
process. It is **9,216 B**, `PE32+`, import directory `(0, 0)`, `kernel32` nowhere in it; run as a
process it writes **34 bytes** equal to its `expected` and exits **3**. `objdump` counts five
`syscall`s (three write routines, the entry epilogue, the trampoline), two `mov $0x2c,%eax`, one
`call *%rax`, one `mov $0xffffffffffffffff,%rcx`, and two absolute code addresses inside `.text`.

**Two things this delivery corrected in the record, both measured.** `§ 8.70`'s exit passes handle
`0` and calls it "the calling process"; on this box the kernel answers `STATUS_INVALID_HANDLE` for
it, the syscall returns, and the `leave; ret` under it is what has always ended a bare image — which
is also why a bare image's status has always been `main`'s value and not the syscall's. A
trampoline has no `leave` to take, so its exit is `NtTerminateProcess(-1, status)`, a real
pseudo-handle, and that one terminates. And the host that maps images has to keep handle `0`, because
a `-1` in an image that is *called* would tear down the harness instead of returning to it; that is
the difference `§ 8.90`'s patch marks, now stated as what it is rather than as a necessity it never
was.

**Two defects, both the same mistake in two places.** `mov rax, r13` was assembled with `0x8B` and
`ModRM.reg = 5`, which is `mov r13, rax` — the direction the comment above it had backwards, so the
trampoline `call`ed a garbage address and the image died with `0xC0000005`. And `operand_is_str`
decided a name was a string *before* asking whether a local had that name, so a parameter spelled
`arg` — a name every Karat program is entitled to use — was printed as a pointer to `4` and the image
died with an access violation. Both are fixed; the crate keeps its parameter spelled `arg` on purpose,
as a nail for the second one.

**Nothing is paid for by crates that do not ask.** `names_ctx(src)` looks for the two names before
`emit_runtime` and the three routines exist only in images that use them: `examples/no-os` is still
10,752 B and `examples/no-os-num` still 8,704 B, the sizes v1.22 wrote.

Measured: `bootstrap/no-os.ps1` **369 rows ok, 0 known, 0 failures** (twelve sections; the twelfth
is the new one); `karat run` refuses the crate with ``error: runtime: `worker` is a function; call it
with `()` `` and `karat build` with ``error[E-0001]: `c` backend: `__ctx_switch` is not a builtin the
`c` backend implements ``, and `karatn` without `--bare` refuses in its own words and exits 65.
`karatn` grew to **596,648 B / 16,462 lines / 350 functions**, `karat build` writes **875,280 B**,
`karat native` **879,616 B** (845,696 B of x86-64, 769 strings), and its own image is **1,131,008 B**.

What this is not: no preemption and no switch from an interrupt — a context switches when it says so
— no TLS, no supervisor, no floating-point state and no guard page. The first two are what an
operating system needs, and they need a timer and an interrupt table.
## v1.22 — a number, on a machine with no console

`v1.16` let a bare image print a *string*: the handle comes out of the PEB's process parameters and
the write is the `NtWriteFile` syscall, so `println!("{}", "text")` is ordinary code in an image with
no import table. A number was refused by name, and the reason given was that its printer needs
`LocalAlloc`. That reason was wrong by one measurement: **the decimal printer already writes its
whole buffer in one call** — `i2s` fills the block, `LBL_KPUT` hands the string to `LBL_WSTR` — so
what a bare number needed was a buffer in the frame instead of the heap, and a write that is a
syscall in both cases.

`emit_bare_write` is that write, shared by every bare printer; `emit_bwbyte` builds a one-byte
string object so `write_byte` and a digit are the same eight-byte message; `emit_kput_i64` and
`emit_kbool` take a `bare` flag that grows the frame and swaps the tail. `bare_carries` gained three
labels and `bare_why` is down to one row: `{:.N}` on a double, which lays x87 state and text in a
single frame.

`examples/no-os-num` is nine shapes in one program — zero, 41, −7, a million, `i64::MAX`, `i64::MIN`
spelled `-9223372036854775807 - 1`, two comparisons and a 5,050 that needs the loop — because a
printer is wrong at its edges and nowhere else. Its claim is 74 bytes:

```
A0
42
-7
1000000
9223372036854775807
-9223372036854775808
true
false
5050
```

(The `A0` has no newline of its own: `write_byte` is a byte and not a line.)

**Two numbers, both measured, both of which the previous delivery got wrong.** The image is
**8,704 B**, `PE32+`, import directory `(0, 0)`, `kernel32` nowhere in it, `.text` 3,072 B at file
offset 1,024, and `objdump` counts **four `syscall`s — three writes and one exit** — with exactly
one `mov $0x2c,%eax`, the redeclared `NtTerminateProcess`. And **the image ends itself with status 0**.
The earlier reading that a bare image "prints and then keeps running" was an artefact of two
measurements: reading its bytes through a pipe, and a probe whose entry point *returned* `i64` — an
entry that returns a value returns to the loader, and a loader that is not there does not exit. That
one shape is the only open item `00 § Open` now carries.

`bootstrap/no-os.ps1` grew an eleventh section: the crate is built four ways (`karatn --bare`, the
evaluator, the `karat build` binary, and `karatc` + `cc` through gate 13), the 74 bytes are compared
byte for byte, the `.text` walk prints its size and offset, the syscall count is asserted as four and
the exit's opcode as `0x2c`, and `{:.2}` is refused with exit 65 in `bare_why`'s own sentence. The
gate now prints every row as it happens (`ok`/`known`/`FAIL`) into `rows.log`, which is how a gate
that takes four minutes on a 4-thread box stays debuggable.

Measured: gate 15 **353 rows ok, 0 known, 0 failures**;
`bootstrap/subset.ps1` **11/11 by `karatc`, 8/8 by `karat build`, 17 refused** (its eleventh row is
`no-os-num`, which `karatc` accepts and whose 74 bytes survive `cc`).

**Two defects came out of the gates, and both were older than this delivery.** The first is a cap:
`tb` wrote into `zeros(1048576)` and `karatn`'s own `.text` is 1,054,347 B, so building the compiler
with itself landed at `index 1048576` and wrote nothing — only the ladder said so. The buffer is sized
from the input now (`len(src) * 4 + 262144`), which is why the compiler's own image is **1,105,408 B**
rather than the 1,092,608 B the last baseline recorded.

The second is a promise the runtime did not keep: `krt_bytes_new` handed back the allocator's
memory without zeroing it, so `bytes(n)` was "n bytes of whatever was there" in the C backend —
invisible until the compiler's image buffer was sized from a 579 KB source and answered from a freed
block, at which point two builds of one crate differed at **byte 2** of the PE header. `no-os.ps1`'s
alias row had been asserting exactly that they could not, and it failed. The line is `memset(p + 1, 0,
n)` in both copies of the runtime, `bootstrap/karatc/krt_runtime.h` regenerated to **2,398 lines /
92,011 B**, and the row is now the property the alias was standing in for: **the same source built
twice is the same image, byte for byte** (`12 § 8.102`).

And the last open item was a measurement artefact, one layer below the pipe one. The probe that
declares `fn main() -> i64` was reported as never exiting; it exits, with **the value it returned
as the process status** (41 → 41, and 7 → 7, 0 → 0). `WaitForExit(ms)` over a redirected stream
answers false for a process that has already exited; the gate's runner asks `HasExited` now, its two
`Known` rows are `Check`s, and `00 § Open` is empty for the first time since v0.88's `ui` item closed.
## v1.21 — twelve requests, and the arena is as it was

`v1.20` put a mark and a release in a crate and read them one at a time. A scheduler never uses them
one at a time: it runs the same pair once per turn, in a loop, over a table it keeps across every
turn. `examples/no-os-tasks` is that crate and nothing else — two `zeros(4)` tables the scheduler
keeps for its whole life, four tasks, three rounds, and inside each turn one `arena_mark()`, one
`zeros(8 + 4t)`, one sum and one `arena_release(mark)`.

| what the window holds | byte | value |
| --- | --- | --- |
| task count | 0 | `'4'` |
| the four totals, each folded with its own quotient | 1–4 | `'H' '@' 'P' '2'` — 168, 594, 1,440, 2,850 |
| the four added | 5 | `'T'` — 5,052 |
| the largest count any request reached | 6 | `'0'` — 320 = the two tables' 128 + the 192-byte block |
| the count after the last release | 7 | `'F'` — 128, exactly the tables, nothing of the twelve requests left |
| the first and last totals folded together | 8 | `'='` |
| the mark difference and the count | 9 | `';'` — `arena_mark() - kept` is 0 to the byte |

**The finding is one sentence, and it is about the language, not this crate.** The first version
printed `arena_mark()` into byte 9 and the image disagreed with the comment's arithmetic. The mark is
an *address* — `base + bump` — so the same crate writes 0x400090 at `0x400000` and 0x160000090 at
`0x160000000`: `arena_used()` is a count and does not move when the image moves, a mark is a place
and does. The crate prints the difference of two marks instead, which is the only form of a mark that
a program can reason with, and `12 § 8.100` writes down both halves of the asymmetry.

`bootstrap/no-os.ps1` grew a tenth section: the image is compiled beside the other two (before any
image runs — a child started after one has run in this host does not come back), called through
`-FlatProbe` in a process of its own at `0x160000000` (the third base in the file, because one host
maps one base once), and the window, the bump pointer (144) and the image's `cmove`/`cmovb` are
checked. `bootstrap/subset.ps1` gains the row: `karatc` refuses the crate with `a call to __store8`
(exit 65), and both hosted engines refuse the arena's names in their own sentences.

Measured: the image is **12,352 B**, the gate's ten sections run in 24 s with exit 0, and
`bootstrap/subset.ps1` reports 10/10 by `karatc`, 8/8 by `karat build` and **17 refused by name**.
## v1.20 — memory a program takes back in one step

A block at a time was the wrong unit for the thing a kernel actually does. A request handler builds
a scratch buffer, three strings and a page-table walk's worth of nodes, and when the request is
answered it wants *all* of it back — not one block per call site, and not a list of every allocation
it made. v1.19 answered "these bytes again" with a list; v1.20 answers "everything since here" with
two names, and only inside a bare image.

`arena_mark()` is the address the next object will start at — the bump word, with the allocator's own
`cmovz` answering the arena's head (16) before the first allocation, because the bump word is still
zero then. `arena_release(mark)` writes that word back and *empties the list*: `cmp` against the
head, `cmovb` up to the head (a mark below the arena would carve its own size word), `mov [bump]`,
`mov [free], 0`. The list is emptied rather than filtered on purpose — an entry may point below the
mark, and a list that kept such an entry would hand out memory the release has just taken back — so
the contract is written down instead of smoothed over: a release invalidates every block freed since
the process began, not only those freed since the mark. That is the whole reason a handler needs
nothing but its mark: between a mark and its release, it owns everything.

The crate that makes the difference visible is `examples/no-os-mark`: eight digits of
`arena_used()`, the mark showing that a mark allocates nothing (160 stays 160), the release taking
320 back to 160, and the next `zeros(4)` carved *at the mark* rather than served from the 64-byte
block freed before it — byte 6 is 224, and it would be 160 if the release had kept the list. A
`zeros(24)` then takes the count to 448, the four words sum to 6, the twenty-four to 552, the
literal beside the raised bump pointer is still `racy`, and the bump word reads 464. `karatn --bare
--image=flat --base=0x150000000` writes 12,864 B; the window says `0:88@8BV6P`. Both hosted engines
refuse the crate by name, each in its own words, and `bootstrap/subset.ps1` records it as refused
alongside `no-os-free`.

**The expectation was wrong, not the tool.** The first `expected` said byte 7 was `'N'`, from a count
of 464 — the bump pointer's offset, read out of `.bss` and called the count. The measurement said
`'V'`: `arena_used` is the bump pointer minus the sixteen bytes of head and word, so the count is
448, `448 % 40` is 8, `448 / 40` is 11, `(8 + 11) * 2` is 38, `48 + 38` is 86. The crate, the gate
and `12 § 8.99` carry 448 and `'V'`. Writing the expectation from arithmetic rather than from output
is what caught it; the arithmetic was the wrong part.

**Two facts about calling an image, both measured in this delivery, both now in the gate.** Section
9 of `bootstrap/no-os.ps1` is a sixth image in a host that has already called five:

- a host that has mapped and unmapped an image at a base cannot map a second one at *that* base —
  the call ends the process with no window read and no status a test can see. So the mark image is
  built for `0x150000000`, a base no other section uses, and called by a child process of its own:
  `no-os.ps1` has a hidden `-FlatProbe <image>` mode that does one image, writes the window, the
  probe bytes and the bump pointer to `KARAT_FLAT_REPORT`, and ends.
- a host that has called an image cannot shut down: `GC.Collect` waits forever for a thread that
  never reaches a safepoint, and so does the exit itself. The gate now ends through
  `TerminateProcess(GetCurrentProcess(), status)` — `ExitProcess`'s own call, with the status the
  gate means to report and without the wait. The same is true of the child.

Also in this delivery, from the same root: every file the gate writes goes under one directory named
for the run (`no-os-<pid>`), because the images outlive the script and a later run found its own
files locked by an earlier one. Measured: the whole gate is 21.5 s and exits 0, with a ninth summary
line for the mark image.

## v1.19 — a block that can come back

The arena a bare image carried had one direction. `zeros`, `bytes`, a `+` on two strings and a `push`
each carved memory off a bump pointer and nothing could give it back, so a loop that built a string
per iteration ended at the arena's end with `ud2` — an image that could run a program once and not
twice. Rung F's own premise is a kernel that allocates and frees, and `12 § 8.91` had said so in
print: "nothing is ever freed."

Two names now close it, and only inside a bare image. `free(p)` puts a block back on a list whose
head is the arena's second word; `arena_used()` answers how many bytes the arena has handed out —
`bump - first`, with the zero case answered by `cmovz` rather than by a branch. An allocation looks
at that list before it touches the bump pointer: `add rdx, 23`, `and rdx, -16`, then a first fit
down the chain (`cmp rdx, [rax]`, `jbe TAKE`) that unlinks the block and hands back its payload, and
only when no block fits does it carve. A block that comes back keeps its size word, which is what
makes the same bytes reusable (`12 § 8.96`).

The reuse is deliberately unglamorous. A first fit that never splits leaves a big block used whole
for a small request — a fragmentation rule a reader can check by hand, which is the point. `free` is
a linear scan for a block already on the list before it has a chance to make a cycle, and it `ud2`s
on a pointer outside its own arena, on a size that runs past the end, and on a double free. Three
faults, one instruction each. `free(0)` answers 0 and does nothing, because a null free is not a
mistake in every other language either.

What the reuse exposed is larger than the feature. `emit_kzeros`' zeroing loop — added in v1.14 —
**had never executed**: its entry jumped to the label *after* the loop, so `zeros` never zeroed
anything, and the kernel's zeroed pages hid it for five versions. The moment a block could be
reused, a second `zeros` over the same bytes answered the first program's data. The jump now enters
the loop, and `emit_kbytes` had the same shape and the same repair (`12 § 8.96`).

Then the compiler stopped being able to compile itself, and that is the delivery's real content.
`bootstrap/karatn.ps1` reported `stage1-path: the compiler wrote no image`; the compiler refused
`bootstrap/karatn/src/main.krt` with `cannot parse near byte 88 (check 60)`, a position inside the
`ui_prelude()` text that *precedes* the crate. `git show HEAD:` of the same file parsed with exit 0,
and four hundred blank lines appended to it still parsed. The cause was a table bound: `S_CONST` held
341 rows and the file had grown to **349 constants**, and the 342nd row landed in the struct table
next door, so the prelude's `impl Color { const WHITE: Color = Color { .. } }` resolved its
initializer through a header that was a constant's packed name. The comment above the layout had
claimed an `S_LIMIT` guard since v0.52; **there was none**, in that table or the six beside it.

So the delivery is the layout and the guard. The item tables are sized for a compiler compiling a
compiler with headroom — 1,536 functions, 1,024 constants, 512 structs, 4,096 fields, 2,048
methods, 1,024 struct constants, 512 string constants, 256 float constants, 16,384 labels — the state
array is 180,032 words (1,440,256 bytes) instead of 147,392, and every write to those tables asks
`room(n, base, per, end)` first and refuses with `check 99` when the answer is no: nine sites,
including all three branches of `parse_const`.

The repair produced a second finding within the hour. The fixpoint came back — stage 1 and stage 2
both **1,092,608 B**, byte for byte — and the image those stages wrote exited **77** on
`examples/index`, 77 being `ExitProcess(77)` at `LBL_ALLOC_BAD`, "the previous object's tail is gone".
Bisecting the diff found one line: `emit_kbytes`' zeroing loop read its bound from slot 16 (the
**request**, `n + 16`) where slot 8 holds the **count** (`n`), so it cleared sixteen bytes past the
buffer and the last four of those were the allocator's tail word. The loop had never run before this
delivery, so the stale slot could not fail; the same fix that made `bytes` mean zero made it erase
the word that says the object was not overrun (`12 § 8.97`).

Measured: `karat native bootstrap/karatn` writes **849,408 B** (341 fn, 815,586 B of x86-64) where
v1.18's was 833,536 B; `karat build bootstrap/karatn` writes `karatn-c.exe` at **849,039 B**; both
compile a 15,873-line source to the same 1,092,608 B. `check examples vendor bootstrap` exits 0 over
35 crates / 37 files; `tests/run.ps1` 6/6; `tests/native.ps1` 26/26; `bootstrap/selfhost.ps1` the C
fixpoint and 4/4; `bootstrap/diff/shape/census` 96 files with 0 mismatches; `bootstrap/gui.ps1` 21/21;
`bootstrap/subset.ps1` 10/10 + 8/8 with `no-os-free` refused by name; `tests/bench.ps1` inside every
ceiling; `tests/agree.ps1` 19 checks / 0 failures; `bootstrap/ladder.ps1` 6/6; `bootstrap/karatn.ps1`
52/52; `bootstrap/no-os.ps1` eight sections, the last one new.

The eight-section `no-os` gate is the feature's proof, and it is numbers rather than adjectives: the
debug window `0:8P00NNGC`, `arena_used` walking 0 → 64 → 160 → 352 and staying at 352 across two
`free`-and-reuse pairs, 576 after the fourth allocation, a bump probe at 592, and every reused block
reading zero — `sum_of(x2, 4) = 0`, the four-byte `zeros`, the sixteen-byte one and the string. A
literal `racy` in the same window is untouched, which is the fence: `free` hands back what `zeros`
gave, not the bytes around it.

`examples/no-os-free` is the crate: five programs over one image — an allocation and a sum, a string
that is built twice, a block that is freed and asked for twice, a `bytes` buffer reused after
`free`, and `arena_used` printed after each — and its `expected` is the eleven bytes the eight
sections assert.
**Two defects sat between this feature and a green gate, and both were in the gate.** Section eight
hung: `Disasm` called `& $objdump ... 2>&1`, a pipe the caller drains only after the child exits, and
the free image's 5,769 bytes of `.text` became 65,039 bytes of disassembly — more than the buffer
holds. Eight `objdump.exe` children, all reading the same `…no-os-free-flat.bin.text.bin`, were the
evidence; the same command writing to a file exits in 0.5 s. The disassembly goes to a file now, and
`karat build` / `karat run`'s refusals go through `Run-Say`, which does the same. The other defect
was the count: `Disasm-Lines` parsed a mnemonic with `[a-z.]`, so `ud2` read as `ud` plus `2` and
"the free image carries 0 'ud2'" was a false failure over an image that carries three (0x8A, 0x127,
0x575). The class is `[a-z.0-9]` now (`12 § 8.98`).

Measured after both, on this machine, all fifteen gates: `check` 0 (35 crates / 37 files, 0 error,
4 warning), `no-os` 0 (300 checks, 0 failures, ~18 s, `free: 12,864 B, the bump pointer 592 B …,
'0:8P00NNGC'`), `karatn` 0 (307 s), `agree` 0 (228 s), `proofs -Fuzz 60` 0 (322 s), `ladder` 0
(179 s), `selfhost` 0 (20 s), `subset` 0 (50 s), `gui` 0 (22 s), `diff` 0 (7 s), `shape` 0 (34 s),
`census` 0 (46 s), `bench` 0 (8 s), `run` 0 (1 s), `native` 0 (5 s). `shape` failed once at 3 s on
`Permission denied` for `bootstrap/lexer/target/c/lexer.exe` — the shared lexer image still held by
the `diff` run that preceded it — and passed alone in 34 s; the two gates share that file and must not
overlap.
## v1.18 — the six instructions a kernel starts with

Rung F's remaining item was not a library and could not be one. Every rung below F is a language that
can describe work; an operating system is, at the bottom, a program that executes instructions no
call can express. `karat` could write the arithmetic and could not halt: there was no name for
waiting for an interrupt, for masking one, for unmasking it, for writing a device port, for reading
one, or for reading the counter the processor keeps for itself.

Six names now exist, and only inside a bare image — `hlt()`, `cli()`, `sti()`, `outb(port, byte)`,
`inb(port)`, `rdtsc()`. They are lowered where they are written, like `__store8` in `§ 8.88`, and
not through `bare_carries`: they emit bytes inline and no runtime label stands behind them, so what
admits them is `S[S_BARE]` and nothing else. `hlt`, `cli` and `sti` are one byte each (`F4`, `FA`,
`FB`) with `mov_imm(0)` as their unit answer; `rdtsc()` is `0F 31` and then `shl rdx, 32` / `or rax,
rdx` to join `edx:eax` into one `i64`; `inb(port)` is `mov dx, port`, `in al, dx`, `movzx eax, al`;
`outb(port, byte)` is `out dx, al` with the port staged in the frame while the byte is computed — the
same order `__store8` uses for its address, because both arguments may be calls that clobber either
register, and a port and a byte that arrive swapped do not fault, they just do the wrong thing.

At ring 3 these are privileged: the first `hlt` does not wait, it raises `#GP` and ends the process
with the fault address inside the program's own code. So every engine that has an operating system
refuses them by name, each in its own sentence, and `karatn` without `--bare` gets a sentence of its
own — ``karatn: `inb` is a machine instruction, and this image has an operating system (12 § 8.95)``,
exit 65 — beside the `c` backend's "not a builtin", the direct backend's "not in the direct subset"
and the evaluator's "unknown function". It is a fourth kind of refusal, not `fail_name`'s and not
`fail_os`'s: the name exists, the language is complete, and what is missing is the machine's
permission.

Two crates are the two halves of the claim. `examples/no-os-clock` builds an **8,256 B** flat image
(entry `0x605`, text `2,700`) that reads the counter twice around a 200-turn spin and writes `15428`
into the window — gate 15 maps it at `0x140000000`, calls it, and reads that back, the first byte
`1` being the clock having moved. `examples/no-os-halt` builds an **8,256 B** image (entry `0x6AF`,
text `1,801`) that must *not* be run: objdump reads back one `in al, dx` at `0x542`, one `out dx,
al` at `0x5F4`, one `hlt` at `0x65D`, one `cli` at `0x693`, one `sti` at `0x6E8` and no `rdtsc`, and
the first jump after the `hlt` at `0x668` goes to `0x625` — back to or below the `hlt` itself, so
what the machine does after waiting is wait again.

Nothing else moved, and that is the point of choosing this brick: `karatc` and the three Rust
engines are untouched, so `stage1.c` is still 159,399 B and still hashes `D53FB452B7EE1D43`, while
the compiler written in Karat grew by 144 lines (15,448 → 15,592, 337 → 339 functions) and its own
image from 1,064,960 to **1,072,128 B** from 833,536 B of stage 0 (`karatn` 191/191). The census
follows the two new crates: `check` 34 crates / 36 files / 0 errors / 4 warnings, `diff` 95 files /
181,205 tokens, `shape` 95 / 1,260 items, `census` 95 files / 828 functions / 17,315 statements, and
`subset` now refuses fourteen crates by name instead of twelve.
## v1.17 — an image of this repository's own, at any base

Every image this compiler wrote until now was a PE, and a PE is a negotiation with a loader somebody
else wrote: two headers, a section table, an import directory, three alignment constants that have
to agree with each other. Rung F's third missing item was *an image format this repository defines
rather than one it borrows* — because an operating system's loader is the program being compiled,
and it does not need a section table to be told where the bytes go.

`--image=flat` writes that format: sixty-four bytes, then the bytes. Eight bytes of magic
(`KRTIMG01`, version in the last two), the header's own length, flags (bit 0 *imports nothing*, bit
1 *the mapped size includes bytes the file does not hold*), the base in 64 bits, the entry as an
offset from that base, the three section lengths, and the mapped size. `.text` begins at file 64 and
`.rdata` at `64 + align(text, 4096)`, so **the file offset of a byte is its offset from the base**:
a loader copies the file and is done. That is the property the format exists for, and the gate
measures it on two named bytes rather than assuming it.

`--base=0xADDR` is the other half. Every absolute fixup in the writer was the constant `0x140000000`
in five places — the header's `ImageBase`, the global block, a callback's `imm64`, an absolute
address, the arena — and each is now `S[S_BASE]`, which defaults to that same number. So the flag's
absence is not a special case: `--bare` still writes the exact 9,728 bytes of v1.16, verified
byte-for-byte against the previous compiler's output, and `examples/no-os-print` the 58,368 bytes of
v1.16 as well.

Four things changed in `build()`, and one of them is a distinction the old writer did not need:

- `tva` (where the loader puts a section) and `tfo` (where the file holds it) are now separate
  numbers: `4096`/`1024` for a PE, `64`/`64` for a flat image. Every `1024 + site`, `4096 + label`
  and `5368709120` in the fixup pass became those two and the base.
- `.text` is padded to 512 bytes in a PE and to a page in a flat image, because `rdata_va` must
  equal `rdata_off` for the identity mapping to hold for the second section too.
- The PE header block is written only when the format is a PE. Writing PE fields into a 64-byte
  header would land on the first instructions, which is why this is a branch and not a rewrite.
- `--image=flat` without `--bare` is refused before anything is written, in one sentence: a header
  with no import table cannot describe an image whose imports need one. Exit 65, no file.

Gate 15 gained a sixth section: the same crate built at `0x140000000`, `0x400000` and
`0x100000000`, each image checked against its own header, mapped at the base that header names,
called, and read for the same 24 bytes. The three images are the same 8,768 bytes with the same four
sizes and the same entry offset `0x605`; the second differs from the first in 15 bytes — 3 in the
header's base field and 12 in the code's absolute immediates — and both formats put the entry at the
same offset inside the code, `64 + o` against `4096 + o`.

Measured: `bootstrap/karatn` rebuilt by `karat build` is 834,235 B; by `karat native` 826,880 B;
the fixpoint image 1,064,960 B, byte for byte from the pipe, from a filename, and from a path the
compiler opens itself. Gate 15 prints
`flat: 8,768 B at three addresses (0x140000000, 0x400000, 0x100000000), entry 0x605, 12 byte(s) of
code carry the base`.
## v1.16 — a bare image prints

Until this version an image with no operating system underneath could compute, allocate, and exit,
and it could not tell anyone what it had computed. `println!` was refused by name, and the sentence
that refused it was honest about why: three `WriteFile` sites in the emitter assumed a C runtime had
already handed the process a stdout handle.

The handle was never the runtime's to give. A Windows process is born with one:
`gs:[0x60]` is the PEB, `[PEB+0x20]` is `RTL_USER_PROCESS_PARAMETERS`, and `+0x20`, `+0x28`, `+0x30`
are `StandardInput`, `StandardOutput`, `StandardError` — the same three values `GetStdHandle` would
return, already in memory before the entry point runs. So `getstdout` now *does* something in a bare
image instead of being skipped, and the write is the syscall `WriteFile` ends in, `NtWriteFile`,
number 8 on this machine (read out of `ntdll`'s export stub, `4C 8B D1 B8 08 00 00 00`, beside
`NtTerminateProcess` 0x2C and `NtClose` 0xF, the numbers the compiler already used).

The runtime routine is label 7, `LBL_WSTR`, `(rcx = string object, rdx = stream)`, and it is written
in Karat like the rest of the bare runtime: the first word of the object is the length and the bytes
follow at `object+8`. `bare_carries` grew that name, the `if bare { refuse }` block around
`stmt_print` came out, and the three emit sites (`getstdout`, `write_obj` for a literal fragment,
`write_errobj` for the error stream) each call it when `S[S_BARE]` is set. `{}` never had a problem
because it already went through `std_handle`.

Two defects made this version, and both are recorded because both were silent:

- `NtWriteFile` takes nine arguments. An inlined `syscall` does not push a return address, so the
  fifth argument, `IoStatusBlock`, belongs in `[rsp+0x28]` — one slot *above* the one a `call`
  would give a stub's stack parameter. The first version put it in `[rsp+0x20]`, so the kernel read
  the buffer pointer as the status block and the length as zero: no bytes, exit 0, no symptom at
  all. A wrong offset wrote nothing and said nothing.
- `emit_fn` still called `getstdout` behind `if S[S_BARE] == 0`, which left the cached handle slot
  `[rbp-8]` uninitialised while `write_obj` read it. One `println!` of a literal then wrote zero
  bytes and hung the process instead of exiting.

`examples/no-os-print` is the crate that pins it down: two `println!` lines (one with a `{}` and a
`&str`) and one `eprintln!`, `fn main()` with no return, so the same source is also a complete
hosted program — `karat run` answers its 43-byte `expected` and 28-byte `expected-err`, the
`karat build` binary answers the same two files, and `karatn --bare` writes a 7,168-byte image with
an import directory of `0/0` whose entry point answers them too. Three engines, two streams,
byte for byte:

```
print: 7,168 B, no import table, 43 byte(s) on stdout and 28 on stderr — the crate's own 'expected' files, byte for byte
```

A `number` printed stays refused, by name, at exit 65 with no image written: the byte-at-a-time
writer and the digit conversion are the parts that still have an import behind them, and saying so
is more useful than emitting an image that hangs.

The `c` backend had one divergence waiting to be found by exactly this comparison: `karat build`
runs the program with `krt_binary_stdout()`, which set `stdout` to binary mode and left `stderr` in
text mode, so the same `eprintln!` came out 29 bytes in a built binary and 28 everywhere else. That
function now sets both, `bootstrap/karatc/krt_runtime.h` was regenerated from it (91,146 → 91,653 B),
and the Rust backend's `--no-os` refusal for `print` now has its own sentence instead of leaking
`direct backend: internal: unfixed label rt_write`.

Gate 15 grew a fifth answer and gate 13 a fourth row, gate 3's patch logic learned that a printing
image carries two `0F 05` (the write and the exit) and now patches only the one behind
`mov eax,0x2C`, gate 2's stale "a bare print is refused by name" check became two checks that build
the image and read its bytes, and `subset.ps1` moved `no-os-print` from the refusal table to the
built table. The fixpoint is 822,784 B and 1,058,816 B out of a 15,342-line source, and the gates
read 191/191, 8/8, 152 comparisons over 20 crates at `-Fuzz 60`, 93 files / 179,551 tokens, and
7/7 on the ladder.
## v1.15 — an image begins where the caller says

`AddressOfEntryPoint` was the one address in a bare image that a build could not move: the driver
read `4096 + S[S_MAIN]`, and `S[S_MAIN]` was the offset of the function named `main`. For an image
with a C runtime underneath that is someone else's decision. For an image that *is* the process it
is the build's decision — the same kind of decision `--arena=BYTES` made about memory in v1.14 —
and v1.15 is that one flag.

`--entry=NAME` names the entry, defaulting to `main`. The default is not a special case in the
code: `en` is the empty string, `is_main` falls back to `b - a == 4 && deq(src, a, "main")`, and
every image this compiler writes without the flag is byte for byte what it was — which is why the
fixpoint still lands on 1,047,552 bytes with `main` at `14FE`. The name travels to the parser as
one more parameter on `parse_fn`, `parse_fn_at` and `parse_impl`, and the predicate keeps `sd == 0`
in front of the comparison: a method is reachable through a receiver and the loader has none, so a
method is never an entry.

A function that is not the entry stays a function. When the entry moves, `main` gets `leave; ret`
from the epilogue path instead of the terminating syscall, and `S[S_INMAIN]` is cleared for its body
so a `return` inside it returns to its caller. The one site that ends the process is the function
the header names.

The two ways a name can be wrong are refusals at exit 65, and neither writes an image:
`karatn: --entry='nope' names no fn in the source it was given`, and — through `S[S_EBAD]`, set at
the site that discovers it — `karatn: --entry='put' takes parameters, and an image's entry point is
called with none (12 § 8.92)`.

The trap this version cost is recorded rather than tidied away: `substr` is `(src, start, end)`,
not `(src, start, count)`. The first version of the flag read
`en = substr(arg(a), 8, len(arg(a)) - 8)`, which for `--entry=alt` is an end before its start, and
the answer was the empty string — silently. `--entry=alt` then built the same image as no flag at
all, and `--entry=nope` built one instead of refusing. A helper whose contract is assumed rather
than read fails by returning nothing, and "nothing" is exactly the value that means "the default".

`examples/no-os-entry` is four bytes and two functions: `main` writes `M A I N` to `0x200000000000`
through `__store8`, `alt` writes `A L T !` to the same place, nothing calls `alt`. Built twice, gate
15 reads two entry points out of two optional headers and calls each image in the same 1 MiB window:

```
entry: one source, two images, entries 14FE and 1623, 'MAIN' and 'ALT!' written by the same crate
```

The two images have the same `SizeOfImage` and the same three sections — the flag moves the entry,
not the layout — and the gate asserts they are two different files by hash as well as by entry,
because one image written twice would satisfy an entry comparison against itself if the offset were
misread. `karat run examples/no-os-entry` writes `MAIN` into the evaluator's window, so the `main`
image has a second opinion; `alt` has none, and says so.

Measured: fifteen gates green — `check` 31 crates / 33 files / 0 errors / 4 warnings (the same four,
not silenced), `run` 6/6, `native` 26/26 over 328,704 B, `proofs` 19 crates / 121 comparisons,
`agree` 30 checks (9 inside the subset, 17 refused), `subset` 10/10 + 7/7 + 12 refused, `selfhost`
unchanged at 159,399 B / `D53FB452B7EE1D43` (neither `karatc` nor `cgen.rs` moved), `diff` 92 files /
178,405 tokens, `shape` 92 / 1,242, `census` 92 / 815 fn / 17,014 stmt, `gui` 21/21, `karatn` 190/190
(stage 0 814,080 B, its own image 1,047,552 B, the `c` route 824,793 B, the bare image 6,656 B at
status 4950), `ladder` 7/7 (422,838 → 531,009 → 543,576 → 1,047,552 → 341,504), `no-os` one crate
further: two images, a heap with 256 B of arena used, and two entries.
## v1.14 — a bare image brings its own heap

v1.13 proved a bootstrapped compiler could write an image with no import table. What such an
image could *do* was still the shortest list in the project: `byte_at`, the index check, and a
`ud2`. v1.14 answers the first of the four things `12 § 8.90` left on rung F — a heap — and the
answer is a section rather than an import, because `VirtualAlloc` is exactly the thing a
freestanding image cannot ask for.

`build()` now appends a third section under `S_BARE`: `.bss`, `VirtualSize` = the arena,
`SizeOfRawData` 0, `PointerToRawData` 0, characteristics `0xC0000080` (read, write, uninitialised
data), `NumberOfSections` 2 → 3, `SizeOfUninitializedData` counting it, `SizeOfImage` grown by it.
The loader that maps a `PE32+` already knows how to hand a section zeroed pages, so the arena is a
region of the image and nothing has to be negotiated. `--arena=BYTES` sets the capacity (1 MiB by
default, rounded to a page and never below one), which is `AGENTS.md` rule 10 applied to memory:
how much heap a bare program has is the build's decision, not a constant in the product.

The allocator is `emit_balloc`, sixteen instructions, and it marks no label because 1..230 label ids
are spent: it picks with `cmovz` and skips its two-byte `ud2` with `jbe +2`. `arena[0]` is the bump
pointer, the loader's zeroing is the "unused" mark, the first object starts at `+16`, blocks are
sixteen-byte aligned, and exhaustion is `ud2` — the one sentence a freestanding image can still say.
No lock (a bare image has no threads), no magic, no trailer, no free. `FIX_BSS` (a ninth fixup kind)
writes `0x140000000 + bss_va + arg` at `build` time; the bug it cost is recorded rather than tidied
away: `build`'s fixup loop tested `kind >= FIX_CALL`, and `FIX_BSS` is one past it, so a 1,048,576-byte
arena was read as a label id — `error[E-0700]: index 1163328 is out of bounds for length 147456`,
exit 70. The condition is `kind <= FIX_JNZ` now.

What the arena buys is the runtime `bare_why` used to refuse: `zeros`, `bytes`, `+` on two `str`s,
`substr`, `==` on two strings and `push` are carried beside the three labels v1.13 had, and every
rejection left standing is one with an import behind it — `WriteFile`, `CreateFileA`, `ReadFile`,
`GetCommandLineA`, `set_byte`, `write_bytes`, `read_stdin`, `arg`, `a number written as text`.

`examples/no-os-heap` is the crate that makes that a measurement. It builds `"kat" + "rat"`, takes
`zeros(8)` and fills it with `(i + 1) * 3` (sum 108), takes `zeros(2)` and pushes 11, calls
`substr(4, 1)`, compares `s == "katrat"`, then **reads `s` back after the array writes** and prints
that as the ok mark — an allocator that hands out the same bytes twice fails the last read. All 16
bytes are printable (`48 + v % 40`), so the answer is readable in a log, and three ways agree on
it: `karat run` (the evaluator's 1 MiB window written to `KARAT_MACHINE_DUMP`, a ten-line change in
`interp.rs`), the image's memory after the call, and `expected`.

```
no-os: 2 image(s), 4,608 B and 9,728 B, both mapped at 140000000, entries 1000 and 153E into '.text', 24 byte(s) agreed
heap: 10,240 B, three sections, arena 256 B used of the 1 MiB given, 16 byte(s) agreed three ways
```

Gate 15 reads the facts rather than trusting them: `.bss` present, read/write/uninitialised bits
set, `SizeOfUninitializedData` equal to its `VirtualSize`, its first 16 bytes zero before the call,
`arena[0]` afterwards `0x140005100` (256 past a page-aligned base, sixteen-byte aligned), and the
first object `count 6` over the bytes `katrat`. `no-os`, which allocates nothing, is asserted the
other way: it carries a `.bss` — the section is declared by the image, not by the program — and its
bump pointer is still 0 after the call. And the same gate maps each image twice at the same base,
which is why one `VirtualFree` sits between them and why that is written down in the script.

The Rust backend does not follow, and says so by name: `karat native examples/no-os-heap --no-os`
exits 3 with ``direct backend: `zeros` needs an operating system, and `--no-os` builds an image with
none (docs/12 § 8.88)``. Its `--no-os` runtime is a different table, and one line in a gate is the
honest way to record a difference nobody needed moved.

Measured: fifteen gates green — `check` 30 crates / 32 files / 0 errors / 4 warnings (the same four,
not silenced), `run` 6/6, `native` 26/26 over 328,704 B, `proofs` 19 crates / 121 comparisons,
`agree` 29 checks (9 inside the subset, 16 refused), `subset` 10/10 + 7/7 + 11 refused, `selfhost`
unchanged at 159,399 B / `D53FB452B7EE1D43` (neither `karatc` nor `cgen.rs` moved), `diff` 91 files /
178,027 tokens, `shape` 91 / 1,235, `census` 91 / 810 fn / 16,985 stmt, `gui` 21/21, `karatn` 190/190
(stage 0 812,032 B, its own image 1,043,968 B, the `c` route 822,180 B, the bare image 6,656 B at
status 4950), `ladder` 7/7 (422,838 → 529,326 → 542,029 → 1,043,968 → 341,504).
## v1.13 — an image with no operating system, written by a compiler that was itself bootstrapped

v1.12 closed the parse side of one defect: a name with nothing behind it. This version closes the
emission side of the same defect, which v1.12's own sentence had left standing — `--bare` skipped
`emit_runtime` wholesale, so a bare image could only be a program that reached no runtime label at
all. `examples/bare.krt` (`1 + 2 + … + 99`) qualified; `examples/no-os` did not, because it calls
`byte_at`, and `byte_at` is a label nobody had marked. The label's offset stayed 0, the fixup wrote
a `call` to it, and the image called its own first instruction:

```
1400010ce: e8 2d ff ff ff   call 0x140001000
```

Nothing in the file says so — the headers are right, `.rdata` holds `[len 2]["ab"]`, the code
around the call is correct. What found it was mapping the image in a process and calling its entry
point: a stack overflow, then `objdump` on the same image showing that one instruction.

`emit_runtime` under `S_BARE` now emits the three labels a freestanding image can carry — `byte_at`
(total: 0 outside the buffer), the index check, and the `ud2` an index off the end becomes — and
`call_l` refuses every other runtime label *before it writes the call*, by name, at the site that
asks for it: `karatn: bare: this program needs <feature>, and a bare image has no import table
(12 § 8.90)`, exit 65. The feature is named where the language has a name for it (`a print
(WriteFile)`, `an allocator (VirtualAlloc)`, `zeros`, `bytes`, `read_file`, `read_stdin`, `arg`,
`set_byte`, `write_bytes`, `a number written as text`), and labels above `LBL_FIRST` are this
program's own functions, which are always present. `--no-os` is accepted as the same flag under
the Rust backend's name, and gate 15 asserts the two spellings write the same bytes.

`bootstrap/no-os.ps1` is now the gate for both images and one answer. It builds `karatn`, builds
`karat native examples/no-os --no-os`, and for each image reads the DOS and `PE32+` headers,
asserts the import directory is `(0, 0)` and `kernel32` is absent, maps it at its preferred base
`0x140000000`, maps a 1 MiB window at `0x200000000000`, calls the entry point, and reads the window
back:

```
no-os: 2 image(s), 4,608 B and 8,704 B, both mapped at 140000000, entries 1000 and 10DA into '.text', 24 byte(s) agreed
the compiler written in Karat writes the same 24 bytes as the Rust backend; 1 exit syscall turned into NOPs
```

The one patched byte pair is named: a bare image ends in `NtTerminateProcess(0, status)` by
`syscall` because a bare image *is* the process; here the entry point is a *call*, so the gate turns
`0F 05` into two `NOP`s, asserts exactly one such site, and leaves the rest of the image alone. It
also asserts the boundary from the other side: `karat build` refuses this crate naming `__store8`,
`karat native` without `--no-os` refuses it saying an operating system is the reason, `karatn`
without the flag says the same thing in the same words, a `--bare` program that prints is refused
by name and writes no image, and `--no-os` writes the same 8,704 bytes as `--bare`.

Measured: `karatn` is 330 functions / 162 goals (was 326 / 162) and 14,963 lines; `karat build
bootstrap/karatn` writes a **816,876 B** `karatn.exe` (was 813,195) and `karat native
bootstrap/karatn` **804,352 B** (was 798,208); `karatn` writes a **1,033,728 B** `PE32+` from its own
source (was 1,026,048) and the compiler built from that image writes the same 1,033,728 bytes; it
writes a **524,821 B** C for itself (was 520,091); `karatc` is untouched, so `stage1.c` is still
**159,399 B** with FNV-1a `D53FB452B7EE1D43` and stage 2 still 353,074 B — the fixpoint that did not
move is as much a measurement as the one that did.

Fifteen gates: `karat check` 29 crates / 31 files / 0 errors / 4 warnings (the four `W-0501`/`W-0502`
pairs in `bootstrap/karatn/src/main.krt`, unchanged from v1.12 and not silenced — rule 1); `run`
6/6; `native` 26/26 (328,704 B); `proofs` 19 crates / 121 comparisons (at `-Fuzz 30`), 0 failures;
`bench` inside its ceilings; `agree` 28 checks, 9 within `karatc`'s subset and 15 refused, 0 known
defect; `subset` 10/10, 7/7, 10 refused by name; `selfhost` 159,399 B / `D53FB452B7EE1D43`, 4/4;
`diff` 90 files / 176,561 tokens; `shape` 90 files / 1,226 items; `census` 90 files / 806 functions
/ 16,825 statements; `gui` 21/21; `no-os` 2 images / 24 bytes / 1 patched syscall; `karatn` 190/190
(stage 0 804,352 B, the fixpoint 1,033,728 B, `gui-demo`'s eight frames identical, the bare image
5,632 B and exit status 4950); `ladder` 7/7 (422,838 → 524,821 → 539,793 → 1,033,728 → 341,504, no
Rust after stage 0).

What rung F still does not have, said plainly: a heap the program supplies itself (`VirtualAlloc` is
the import a bare image refuses, so `__store8` writes memory a harness mapped), an entry point the
caller names, an image format this repository defines rather than one it borrows, and the dialect
`examples/hello-os` is written in — frames, `hlt`, its own `ud2`. `examples/hello-os` is still
refused by name by every compiler here.

## v1.12 — an unknown name is refused by name: the hole v1.11 named, and a `const` that reads `0x…`

v1.11 ended with a sentence about the two compilers in `bootstrap/`: they type what they are given
and emit `fn___store8(...)`, a C call to a function no unit declared, and exit 0. Whether that was
a program depended on luck — on whether the unit happened to hold something of that bare name. A
unit assembled with its dependencies did, because the root file keeps the bare name; a unit of one
file did not, so `examples/http-demo` and `bootstrap/lexer` came out as C naming functions nobody
had declared in the same translation unit, and `examples/no-os` came out as C naming a machine
intrinsic neither compiler had ever been told could be missing.

This version closes it where the sentence said it belonged, in the front end both compilers share.
`karatc` grows one helper, `call_refuse`, called from the two places that used to print a name with
no declaration behind it — a callee whose `fn` the unit does not have, and a function address taken
for `par_run`/`gpu_run` — and prints `karatc: a call to x: this unit declares no function of that
name (12 § 8.13)`. The emitter still writes the symbol so the C it has already produced stays
parseable, and `compile` then refuses to finish: *2 error(s) — no C written*, exit 65, the same
status it uses for a unit it cannot lower. `karatn` changes its last arm in `expr_prim0`: an
identifier that is not a parameter, a local, a function or a constant used to set `S_ERR = 21`, and
`fail` then said `cannot parse near byte N (check 21)` — a sentence about a byte offset the parse
had already reached, for a word the reader had written. It now calls `fail_name`, which prints
`karatn: x is not a name this unit declares (12 § 8.13)` and exits 65.

The gate that measures the two compilers against each other moved, and its movement is the point:
`tests/agree.ps1` went from 12 accepted / 12 refused to **9 / 15**, and the three rows that moved
are `http-demo`, `lexer` and `no-os` — exactly the rows where an unknown name had been written into
the output, now "both say refused, exit 65". That is agreement about a program neither compiler
claims to have compiled, which is the only kind of agreement that crate was ever entitled to. It is
not a narrowing of what `karatc` can compile: `bootstrap/subset.ps1` still measures 10/10 crates
built, linked, run and compared with `karat run`, because those units are assembled with their
dependencies and the names are *not* unknown.

Underneath the same refusal was a literal `karatn` could not read: `const DEV: i64 =
0x0000_2000_0000_0000;` in `examples/no-os` was scanned as the number `0`, then as a struct
constructor, and refused at a later `;` with `check 93` — a sentence about a semicolon for a literal
written correctly. A `const` now reads hexadecimal (`0x`/`0X`) and `_` between digits, and so does
the expression reader, so the address parses and the refusal that follows is the one about the name.

Measured: `karatc` 422,838 B and `karatn` 798,208 B (they were 421,763 and 796,672); `stage1.c`
**159,399 B** with FNV-1a `D53FB452B7EE1D43` (was 158,912 B / `1DC04031E6BEE7B9`), `cc` builds
stage 2 at 353,074 B and the two C files are byte-identical, so the fixpoint still closes through
the compiler it builds; `karatn` writes a **1,026,048 B** PE32+ from its own 14,805-line source,
`karat build` builds `karatn-c.exe` (813,195 B) that writes the same bytes, `karat native
bootstrap/karatc` is 341,504 B of machine code that writes the same C as the C route (520,091 B),
and `karat native examples/no-os --no-os` is still a 4,608 B image that imports nothing.

Fifteen gates, all green: `karat check` 29 crates / 31 files / 0 errors / 4 warnings; `agree` 28
checks, 9 within `karatc`'s subset and 15 refused, 0 known defect (`no-os: both say refused, exit
65`); `subset` 10/10, 7/7, 10 refused by name; `selfhost` 159,399 B / `D53FB452B7EE1D43`, 4/4;
`karatn` 190/190; `run` 6/6; `native` 26/26 (328,704 B); `no-os` 1 image, 4,608 B, 24 bytes agreed;
`diff` 90 files / 175,863 tokens; `shape` 90 files / 1,221 items; `census` 90 files / 801
functions / 16,743 statements; `gui` 21/21; `ladder` 7/7; `proofs` 19 crates / 131 comparisons, 0
failures; `bench` passes.

What this version still does not do, said plainly: the freestanding image is the Rust backend's —
neither `karatc` nor `karatn` can emit `--no-os`, they can only refuse the crate that needs it, and
that refusal is now the honest one. Emitting an image with no import table from a compiler that was
itself bootstrapped is the next item on rung F.

## v1.11 — an image with no operating system: `--no-os`, two machine intrinsics, and a gate that is the machine

Rungs A–E each added something a program can reach, and every one of them arrives through an
operating system. Rung F asks the question underneath: what does this compiler emit when there is
nothing to reach? `karat native <crate> --no-os` is that question as a flag, and the answer is an
image that makes four claims — it imports nothing (the import directory is `(0, 0)` and the file
contains no `kernel32`), its entry point is `fn main` itself and ends in `ret` (no `ExitProcess`,
because there is no process), a program may call four names and four only (`__store8`, `__load8`,
`len`, `byte_at`), and a wrong answer is `ud2` (the arithmetic still checks; a trap with no console
is a fault).

`__store8(addr, v)` stores one byte at an address and `__load8(addr)` reads one back, because on a
machine there is no allocator to hand a program memory: an address is the program's claim and the
only thing that can disagree with it is whatever mapped the image. `builtin` guards them from both
sides — with `--no-os`, every other name is refused as needing an operating system; without it,
`__store8`/`__load8` are refused as writing to an address in an image that has one. Both refusals
name the call, as rule 1 requires.

Three pieces of construction had to become conditional rather than patched afterwards, and each was
found by the import guard rather than by reading the code. The import table: an ordinary image keeps
its descriptor at offset 0 of `.rdata`, so `--no-os` passes `import_prefix = 0`, `build_pe` takes the
directory as an argument and gets `(0, 0)`, and `Fix::Data` patches against the same prefix the
strings were laid out with. The runtime: `runtime()` returns early, except the eight trap labels
(`err_ovf_add` … `err_bounds`) which become `ud2`, and `rt_div`/`rt_rem`, which were lifted into
`rt_div_rem()` because their bodies jump to those labels and reach no import — `/` and `%` by a
variable are still `idiv`, still guarded. The entry point: `push rbp` / `mov rbp, rsp` / align /
`call fn_main` / `mov rsp, rbp` / `pop rbp` / `ret`.

The evaluator has no address space, so it keeps a 1 MiB `Vec<u8>` at the same base the gate maps —
the same picture, one memory and one buffer. An address outside it is a diagnostic there and a fault
in the image, and that asymmetry is stated rather than smoothed over: a buffer can be checked for
free, a page cannot.

The gate is the machine, because there is no loader here to be one. `bootstrap/no-os.ps1` reads the
DOS and `PE32+` headers, asserts the import directory is `(0, 0)` and that `kernel32` is absent,
checks the entry point is inside `.text`, maps the image at its preferred base `0x140000000`
(`VirtualAlloc` at a requested address fails rather than moves, which is what a reloc-stripped image
needs), maps a 1 MiB window at `0x200000000000`, copies the sections, calls the entry point through
`GetDelegateForFunctionPointer`, reads the window back and compares it with
`examples/no-os/expected` byte for byte, and requires `karat run` to print nothing and exit 0. It
also measures the other side of the boundary: `karat build` refuses the crate by name (`__store8`),
and `karat native` without `--no-os` says an operating system is the reason.

Measured: the image is **4,608 B** (2,651 B of x86-64, 3 functions, 1 string), mapped at
`0x140000000` with entry `0x1000`, and the 24 bytes it writes into the window are exactly
`no os, one image 1424 ok` — the text one byte at a time, the four digits of its byte sum computed by
the program, and ` ok` if the read-back agreed (`bad`, also three bytes, if it did not). `karat check`
counts 3 functions, 3 goals, no warnings.

Fifteen gates, all green: `karat check` 29 crates / 31 files / 4 warnings; `agree` 28 checks, 0
failures; `subset` 10/10 through `karatc`, 7/7 through `karat build`, 10 refused by name;
`selfhost` 158,912 B / `1DC04031E6BEE7B9`, byte for byte; `karatn` 190/190; `run` 6/6; `native`
26/26; `no-os` 1 image, 4,608 B, 24 bytes agreed; `diff` 90 files / 175,596 tokens; `shape` 90
files / 1,219 items; `census` 90 files / 799 functions / 16,714 statements; `gui` 21/21; `ladder`
7/7; `proofs` 19 crates / 131 comparisons, 0 failures (`-Fuzz 8` stops at 99 comparisons and is
clean too).
One boundary this version does not close, and names instead: the two compilers in `bootstrap/` type
what they are given and emit `fn___store8(...)` — a C call to a function no unit declared — so
`karatc` and `karatn` accept the crate and write 2,184 B that `cc` then refuses to link, and
`tests/agree.ps1` records it as "both say wrote 2184 B" (agreement about an output that is not a
program). Closing it belongs to the front end both of them share, and it is the first item after
this version — v1.12 did that (`12 § 8.89`).

## v1.10 — a scheduler: jobs a program hands to threads it did not start

`v1.07`, `v1.08` and `v1.09` gave two threads a queue, a private name and a shared block — three
pieces of furniture, each of which requires the program to start the thread and to join it. The
fourth, and the last piece of rung E, is the other shape: workers started once, a queue of work a
program appends to, and one call that says everything handed over has run. Four builtins:
`sched_new(n)` starts `n` workers (`n <= 0` takes one per core) and answers a handle,
`sched_submit(s, work, arg)` appends the job `work(arg)` and answers `0`, `sched_wait(s)` waits
for the queue to empty and answers how many jobs finished since the last wait, `sched_stop(s)`
drains the queue, joins every worker and answers `0`.

A job is a name, not a value: this language does not carry a function as a value, so
`sched_submit` takes the path of a function that takes one `i64` and answers `i64` — the same
reading `thread_start` gets, special-cased in the evaluator for the same reason. And a job's
answer is not the scheduler's to keep: the return value is discarded, so a job that wants to be
read writes into a heap handle (`v1.09`) or a channel (`v1.07`). That is the division of labour
the three features were built for — **the scheduler decides which thread runs the work, the heap
decides where the result lands** — and it is the one contract this version adds: what a job wrote
may be visible at any moment between `sched_submit` returning and `sched_wait` returning, and
nothing is promised before the wait.

Two condition variables, because one cannot do both jobs: workers wait on `job_cv` for work, the
thread inside `sched_wait` waits on `idle_cv` for `live` to reach zero. `live` is incremented under
the lock that appends a job and decremented under the lock that pops one, so zero means every
appended job finished — not that the queue happens to be empty while a worker still holds one. The
queue (`fns`/`args`) starts at 64 entries and doubles under the lock, the same capacity rule 10
answer `v1.09` gave a block; the worker array is allocated once and holds only the workers the OS
actually created, so a stop joins a compact list.

Two rules carried over from what already worked. If the OS refuses every thread, the submitting
thread runs the job itself, the rule `par_run` uses — a scheduler that answered "nothing ran"
because the OS said no would turn a resource shortage into a wrong answer. And `sched_stop` drains
before it exits (`count == 0 && stop`), because "stop" means stop accepting, not discard; after a
stop there is no worker left, so a later submission takes the inline path, which is the demo's
last line.

The evaluator cannot hand a job to another evaluator (an `Interp` is `Rc`/`RefCell`), so
`Sched { q: Mutex<VecDeque<(String, i64)>> }` holds the same queue and `sched_wait` pops every
pending job and runs it on the calling thread, answering how many it ran. The counts and sums are
the compiled engine's; the clock is not the claim — and neither engine claims one.

Measured (`examples/sched`, new): `main` makes a block and a scheduler of four workers, submits
`job(i)` for `i` in `0..199`, and waits. 200 jobs finished, the block holds 200 elements, and the
sum read back through `heap_at` is 39800 — twice the sum of 0..199. A second wait with nothing new
answers 0, which is what makes the count "since the last wait"; then `sched_stop`, one more
submission (the inline path) and one wait answering 1. Both engines print the same four lines
(204 bytes, identical on five runs), `karat run examples/sched` and a binary of **265 KB** out of
the same C; `karat check` counts 3 functions, 6 goals, no warnings.

Gates, all fourteen green on the final binary (`shape` re-run alone after the chain, because it and
`census` build the same `bootstrap/lexer` binary and collide): `check` 24 crates / 24 files /
0 warnings; `agree` 27 checks / 0 (11 crate(s) inside `karatc`'s subset, 12 refused — `sched` is
the new one); `subset` 10/10 + 7/7 + 10 refused; `proofs` 19 crates / 131 comparisons / 0; `gui`
21/21; `ladder` 7/7; `native` 26/26, 328,704 B; `run` 6/6; `diff` 89 files / 175,178 tokens / 0;
`shape` 89 files / 1,215 items / 0; `census` 89 files / 796 functions / 16,672 statements / 0;
`karatn` 190/190; `selfhost` fixpoint 158,912 B (`1DC04031E6BEE7B9`), 4/4, with
`bootstrap/karatc/krt_runtime.h` regenerated to **91,146 B / 2,387 lines**. `tools/karat` is
**17,071 lines, 11 files** (`cgen.rs` 6,708, `interp.rs` 2,249).

`karatc` and `karatn` refuse the four builtins by name like they refuse the three channel ones, the
three thread-local ones and the four heap ones, and the direct backend lowers none of them yet.
Rung E is complete with this version; what it still lacks is a clock (`sleep`, a timeout) — and
rung F, the freestanding target, is the next rung.

## v1.09 — a heap two threads can name: one block, one lock, one length

Rung E had three pieces of thread furniture and `v1.07`/`v1.08` landed two of them: a queue two
threads share, and a name they share while the value stays private. The third is a block both
threads *own* — a growable array the thread that made it and the threads it starts all name by one
number. Four builtins: `heap_new()` names a block, `heap_push(h, v)` appends one `i64` and answers
the block's new length, `heap_len(h)` answers what the block holds, `heap_at(h, i)` reads one
element.

The reason a handle is needed at all is that a `[i64]` cannot do this job: an array belongs to the
frame that made it, so the second thread's array is a different array. A handle is a number, so it
survives the thread that took it, it can be handed to `thread_start` (which carries one `i64`), and
every thread that resolves it reaches the same block. That is measurable rather than structural —
the demo's sum is the sum of both threads' pushes, which no pair of per-thread arrays produces.

One lock per block, not one lock per program: a global heap lock would make every push anywhere
wait for every other push, which is a lock that turns a parallel program into a serial one. Each
`krt_heap` carries its own `krt_lock` (`v1.07`'s typedefs) taken only for the length check, the
append and the growth decision, and the buffer doubles from 8 under that lock — `krt_alloc`, copy,
`free`, inside the lock, so two threads that both need a bigger block cannot both win. Only the
*handle table* is guarded by something else: a one-word spin
(`InterlockedCompareExchange64` / `__sync_lock_test_and_set`), because the table is touched only
while a block is being created.

There is no `heap_free`, the answer `v1.07` gave a channel: a handle is never reused, so freeing it
would either recycle a number or leave a handle naming a block that no longer exists.

The evaluator is the same block, not a copy of it: `heaps: Arc<Mutex<Vec<HeapRef>>>` with
`HeapRef = Arc<Mutex<Vec<i64>>>`, cloned into both worker shapes beside the channel table, so
`heap_push` from a program thread really does append to the `Vec` that `main` reads.

Measured (`examples/shared-heap`, new): two threads push 500 numbers each into handle 1, the length
is 1000 and the sum read back through `heap_at` is 749500 — both threads' work in one block, through
seven growth steps (8 → 1024) at once. The first element is one of the two bases and the line checks
the set rather than the value, because which order the pushes landed in is not the program's to
promise. A second handle is a second block, and pushing into it leaves the first block's length
alone. Both engines print the same five lines, `karat run examples/shared-heap` and a binary of
**263 KB** out of the same C; `karat check` counts 3 functions, 6 goals, no warnings.

Gates, all fourteen green on the final binary (`shape` re-run alone after the chain, because it and
`census` build the same `bootstrap/lexer` binary and collide): `check` 24 crates / 24 files /
0 warnings; `agree` **26 checks / 0** (11 crate(s) inside `karatc`'s subset, 11 refused —
`shared-heap` is the new one); `subset` **10/10 + 6/6 + 9 refused**; `proofs` **18 crates / 130
comparisons / 0**; `gui` **21/21**; `ladder` **7/7**; `native` **26/26, 328,704 B**; `run` **6/6**;
`diff` **88 files / 174,866 tokens / 0**; `shape` **88 files / 1,212 items / 0**; `census` **88
files / 793 functions / 16,643 statements / 0**; `karatn` **190/190**; `selfhost` fixpoint
**158,912 B** (`1DC04031E6BEE7B9`), 4/4, with `bootstrap/karatc/krt_runtime.h` regenerated to
**84,575 B / 2,209 lines**. `tools/karat` is **16,734 lines, 11 files** (`cgen.rs` 6,478,
`interp.rs` 2,142).

`karatc` and `karatn` refuse the four builtins by name like they refuse the three channel ones and
the three thread-local ones, and the direct backend lowers none of them yet. What rung E still
lacks is the scheduler — a queue of jobs a program hands to threads it does not start itself.
## v1.08 — thread-local storage: one slot number, one value per thread

`v1.07` gave two threads a queue to share; the other half of a runtime's thread furniture is a
name they share and a value they do not. Three builtins, and no fourth: `tls_new()` answers a
slot number `>= 1`, `tls_set(h, v)` writes **this** thread's copy and answers `0`, `tls_get(h)`
answers this thread's copy — `0` if this thread never wrote it. The number is process-wide and
never reused, the same discipline `v1.05` gave a thread handle and `v1.07` a channel; the value
is per OS thread, which is the whole difference from a `global` and the thing a program cannot
fake. No `tls_delete` (a slot is never reused, so deleting it would either recycle the number or
leak the handle), no initial value (the first read is `0`; a program that needs "unset" to differ
writes a sentinel), no per-slot type (one `i64`, like a channel).

`tls_new` is the one call in this feature that is safe from any thread: an interlocked increment
(`InterlockedIncrement64` on Windows, `__atomic_add_fetch` elsewhere) rather than a plain `++`,
because there is no lock to take and no reason a slot allocation should want one. The storage
behind a slot is `krt_alloc`'d per thread on its first write, zero-filled, doubled from 16 and
copied forward on growth — growth happens inside the thread that needed it, so a thousand slots
cost no lock at all.

The C text also folded `v1.06`'s thread-local declaration into one macro. `KRT_THREAD_LOCAL` is
`__thread` where the compiler has it and `__declspec(thread)` only for MSVC, written once and now
used twice (`krt_in_worker` and the TLS pair) — the same decision, in one place, so a future
thread-local does not get to make it slightly differently.

The evaluator is the same shape: `TLS_VALS` is a `thread_local!` `RefCell<Vec<i64>>` (one vector
per OS thread, resized on write, `unwrap_or(0)` on read) and the slot count is
`tls_slots: Arc<AtomicUsize>`, cloned into every worker `thread_start` and `par_run` spawn beside
the channel table — a worker is a fresh `Interp`, and the count is the one piece of this feature
that is genuinely shared.

Measured (`examples/tls`, new): `main` writes 100 into the slot `tls_new()` answered, two threads
the program started write 200 and 300 into the *same* slot, and after both joins `main` still
reads 100 — a global would print 300. The second half writes 7 into a slot nobody had touched:
`0` before, `7` after. Both engines print the same four lines, `karat run examples/tls` and a
binary of **266 KB** out of the same C, and `karat check` counts 2 goals and no warnings.

Gates, all fourteen green on the final binary: `check` 23 crates / 23 files / 0 warnings; `agree`
**25 checks / 0** (11 crate(s) inside `karatc`'s subset, 10 refused — `tls` is the new one);
`subset` **10/10 + 5/5 + 8 refused** (the v1.04 parallel assertion still green inside it);
`proofs` **17 crates / 129 comparisons / 0**; `gui` **21/21**; `ladder` **7/7**; `native`
**26/26, 328,704 B**; `run` **6/6**; `diff` **87 files / 174,488 tokens / 0**; `shape` **87
files / 1,209 items / 0**; `census` **87 files / 790 functions / 16,610 statements / 0**;
`karatn` **190/190**; `selfhost` fixpoint **158,912 B** (`1DC04031E6BEE7B9`), 4/4, with
`bootstrap/karatc/krt_runtime.h` regenerated to **81,153 B / 2,113 lines**. `tools/karat` is
**16,533 lines, 11 files** (`cgen.rs` 6,362, `interp.rs` 2,057).

`karatc` and `karatn` refuse the three builtins by name, as they refuse the three channel ones —
`karatc` with `line 29: cannot type this \`let\`` (its type table has no `tls_new`) and `karatn`
with its closed name table's `cannot parse` sentence. The direct backend lowers neither; that is
a lowering not yet written, not a gap in the language.
## v1.07 — a channel: a queue one thread fills and another drains

Rung E had two halves and v1.05 finished one of them. `thread_start`/`thread_join` let a program
hold a thread and read one number back when it ended — one number *out*, and nothing *in*: two
threads could not exchange anything while either of them was still running. A channel is that
half, and it is three builtins: `chan_new()` answers a handle, `chan_send(h, v)` appends one `i64`
to the queue the handle names, `chan_recv(h)` waits for one and answers it. There is no fourth:
no `chan_close` (a program that stops reading leaves its queue to the process, which is what a
thread's own stack already does), no bound (a bound is a capacity a program cannot exceed — rule
10 — so the ring doubles from 64 and the channel table doubles with it), and no message type (the
payload is the same one `i64` a thread already carries in and out).

The C text is a `krt_lock` and a `krt_cv` under two typedefs — `CRITICAL_SECTION` and
`CONDITION_VARIABLE` with `SleepConditionVariableCS`/`WakeConditionVariable` on Windows,
`pthread_mutex_t` and `pthread_cond_t` elsewhere — and above them one ring, one `head`, one
`count`, one `krt_chan` per handle. `krt_chan_send` grows under the lock, writes, releases, and
wakes a waiter **after** the release; `krt_chan_recv` waits in a `while` until `count` is non-zero,
which is the loop a condition variable requires — a single `if` is the lost-wakeup bug.

The evaluator's half had one requirement the C side did not: `thread_start` and `par_run` both
spawn a *fresh* `Interp` over the crate's `Arc<Program>`, because a tree-walking evaluator is
`Rc`/`RefCell` and cannot cross a thread. So the channel table is `chans: Arc<Mutex<Vec<Arc<Chan>>>>`
and every spawn clones that `Arc` into the worker before the prelude runs — a handle taken before a
thread started still names the same queue inside it, which is the property the demo measures rather
than asserts.

Measured (`examples/channels`, new): `feed` fills a queue and `sink` drains it on two threads the
program started, then `main` fills a second queue and a third `sink` drains it, and both sums must
equal the one a single thread computes. Both engines print the same **212 bytes** —
`fed 1000 got 2000 want 2000`, `back 2000 want 2000 agree true`, `sent 0 seen -1 agree true` — from
`karat run` and from a binary of **270,746 B** written out of **62,628 B** of C.

Gates: `check` 22 crates / 22 files / 0 warnings; `agree` **24 checks / 0** (11 crates inside
`karatc`'s subset, 9 refused — `channels` is the new one); `subset` **10/10 + 4/4 + 7 refused**
(the v1.04 assertion still green, 36 ms against 148 ms, 4.1x); `proofs` **16 crates / 128
comparisons / 0**; `gui` **21/21**; `ladder` **7/7**; `native` **26/26, 328,704 B**; `run` **6/6**;
`diff` **86 files / 174,299 tokens / 0**; `shape` **86 files / 1,207 items / 0**; `census` **86
files / 788 functions / 16,592 statements / 0**; `karatn` **190/190**; `selfhost` fixpoint
**158,912 B** (`1DC04031E6BEE7B9`), 4/4, with `bootstrap/karatc/krt_runtime.h` regenerated to
**78,978 B / 2,066 lines**. `tools/karat` is **16,417 lines, 11 files** (`cgen.rs` 6,299,
`interp.rs` 2,004).

`karatc` and `karatn` refuse the three builtins by name and the gate prints their sentences, but
the reason `karatn` gives is worth reading exactly: `cannot parse near byte 24141 (check 21)` is its
closed name table, not the queue — `let c = nosuchbuiltin(1, 2);` fails identically, and so does
`thread_start`. The direct backend has `CreateThread` in its import table and does not lower
channels; that is a lowering not yet written, not a gap in the language.

## v1.06 — one layer of nesting, now in the runtime as well

`12 § 8.83` stated a rule — a `par_run` reached inside a `par_run` chunk runs in place — and the
evaluator enforces it with `IN_WORKER`. The `c` runtime did not: `krt_par_run` had no such flag, so
the same program spawned pools inside pools and only happened to answer the same numbers. A rule in
the prose that no compiled program honours is not a rule this repository keeps, so the runtime now
carries `krt_in_worker`: thread-local, saved by `krt_par_body`, set for the length of its loop and
restored afterwards, and a `krt_par_run` that finds it set runs the whole range as one job on the
caller's own thread. `__thread` where the compiler has it, `__declspec(thread)` only for MSVC —
mingw's gcc ignores the latter with a warning of its own, which `bootstrap/selfhost.ps1` printed
before this version and does not print now.

Measured (`%TEMP%` probes, outside the tree): 24 chunks that each ask for 12 print `sum 1439999928`
in **182 ms**, against **616 ms** for a serial twin that reaches the same sum on one thread;
`Get-Process` samples **19 threads** where the serial twin already shows 7 — 7 + the outer layer's
12, and none of the inner 144 a pool that spawned pools would have added. `%TEMP%\kt-nest` — two
program threads each calling `par_run` inside `work` — prints `nested 99999 199999` / `flat 99999
199999` from `karat run` and from the binary, so the layer a program adds above the pool still sees
every core.

Gates: `subset` 10/10 + 3/3 + 6 refused by name (the parallel assertion still green, 40 ms against
152 ms, 3.8x), `agree` 23/0, `proofs` 15 crates / 127 comparisons / 0, `gui` 21/21, `ladder` 7/7,
`native` 26/26, `run` 6/6, `selfhost` fixpoint 158,912 B and 4/4 with the emitted runtime header
regenerated to **75,431 B**. `tools/karat/src/cgen.rs` 6,169 → 6,195 lines.

## v1.05 — a thread is a number the program holds: `thread_start` and `thread_join`

Rung E had two halves and only one of them was finished. `par_run` uses every core and answers a
sum: chunks in, one number out, nothing handed in and nothing kept. A program could borrow the
machine's threads and could not *hold* one. This version adds the pair that closes it —
`thread_start(work, arg) -> i64` and `thread_join(h) -> i64` — in both reference engines, in
`karat run` and in `karat build`, with one number in and one number out because the language still
has no closures: `work` is a path, exactly the shape `par_run`'s fourth argument already had.

The handle is an index into a table of slots that doubles from 64 (`AGENTS.md` rule 10: a capacity
that can be exceeded, never a limit written into a program) and that **never reuses a number**, so a
second `thread_join(h)` prints the first answer instead of `unknown thread handle`: the slot is
`Done(v)` after the first join and joining a finished slot is a read. `krt_thread_start` calls
`CreateThread` (Windows) or `pthread_create` (elsewhere); when the OS refuses a thread — stack space,
a `ulimit`, a hardening layer — it runs `work(arg)` on the caller's own stack and marks the slot
finished, so a refused thread degrades to the sequential execution of the same call rather than
failing a program whose answer never depended on *when* the work ran. In the evaluator `Interp` keeps
`threads: Vec<ThreadSlot>`, each `Running(handle)` or `Done(i64)`, and a start moves a fresh `Interp`
over the crate's own `Arc<Program>` onto a `std::thread`.

Two properties are named rather than assumed. A thread a program started may itself call `par_run`
and see every core; a `par_run` worker may not start more threads, and a nested `par_run` inside a
chunk runs in place — one layer of nesting, the same rule in both engines, enforced by the
`IN_WORKER` flag that already existed. And the engines place a failing thread's sentence in different
places: a failed `req`/`ens` or a trap inside a thread ends the *process* in `c` (`krt_fatal` is the
same routine on every stack), while the evaluator carries the worker's `Result` back and
`thread_join` reports `error: runtime: …`. Same obligation, two places for the same sentence, written
down in `12 § 8.83`.

`examples/threads` is the crate that reads it: four handles of `work(100000 * (k + 1))` — `sum of
`i % 5` over `[0, a)` — joined in **reverse** order, the handles independent, then the same four
numbers computed on the calling thread:

    karat threads · 4 handles, joined in reverse, one number each (`12 § 8.83`)
    handles 1 2 3 4
    joined 4 3 2 1
    sums 200000 400000 600000 800000
    seq 2000000
    agree true
    again 200000 200000

`karat run` and the binary `karat build` writes (261 KB, 68,539 B of C) print the same 197 bytes; the
crate proves 12 arithmetic operations in range with 5 checks kept and `karat check` reports 6 goals
and no warnings. `bootstrap/subset.ps1` grew two rows: `threads` in the table of crates the `c`
backend builds and `karatc` refuses — **3/3** now — and `threads` in the refusal table, which prints
the tool's own sentence: ``karatc: examples/threads/src/main.krt: line 80: cannot type this `let` (at
`;`)``, line 81 of the file with `karatc`'s zero-based count. `karatn` stops earlier, at
`cannot parse near byte 24040 (check 21)`, because a path as a call argument is a form its parser
does not have. The direct backend refuses the pair by name (``direct backend: the call
`thread_start(..)` is not in the direct subset yet``), so the surface is four engines with two
implementations and two named refusals rather than a claim about all of them.

Gates: `karat check examples vendor --deny-warnings` **21 crates / 21 files / 0 warning**;
`bootstrap/subset.ps1` **10/10 by `karatc` + 3/3 by `karat build` + 6 refused** + the v1.04
parallelism assertion (this run: 4.7×); `tests/agree.ps1` **23 checks / 0 failures** (11 crates inside
`karatc`'s subset, 8 refused); `tests/proofs.ps1` **15 crates / 127 comparisons / 0**;
`bootstrap/diff.ps1` **85 files / 173,818 tokens / 0**; `bootstrap/shape.ps1` **85 files / 1,202
items / 1 skipped form / 0**; `bootstrap/census.ps1` **85 files / 783 functions / 16,546 statements /
0**; `tests/native.ps1` **26/26 over 328,704 B**; `tests/run.ps1` 6/6; `bootstrap/selfhost.ps1`
fixpoint **158,912 B**, 4/4, and the emitted runtime header regenerated (**74,062 B**);
`bootstrap/ladder.ps1` 7/7; `bootstrap/gui.ps1` 21/21; `bootstrap/karatn.ps1` **190/190**.

Two sentences this repository shipped in v1.04 were wrong and are corrected here and in `12 § 9`,
`11 § 4`, `09` and `07 § Pass 129`: a `par_run` worker **can** print — every `println` locks
`std::io::stdout()` for its own line, so no two lines splice, but the order across workers is the
scheduler's, which is why a chunk whose output must appear in order cannot be the one that prints it
— and `karatn`'s own `par_run` has **not** been the serial loop since v1.00 (`12 § 8.79`); a stale
comment beside that code said so and the entry repeated it.

Still open on rung E: a scheduler, a channel, thread-local storage, and a heap two threads can name —
so a thread's communication is its return value, and a global is per-thread in the evaluator and
shared in `c`, which `12 § 8.83` says out loud rather than leaving to be discovered. Rung F is
untouched by this version.
## v1.04 — every core in `karat run`: `par_run` stops being a loop

v1.00 gave the image its cores and named what it left behind: `par_run` in `karat run` was a
sequential loop. Same answer, no parallelism. That belonged in a parity claim, and it was false of
the machine — the one place in the toolchain where "every engine lowers the same four calls" meant
"the same result after a different amount of waiting". The evaluator now spawns.

The shape is the image's and the runtime's: `min(cores(), chunks)` threads, each with a contiguous
run of chunks, each with its own slice, and the partial sums added after the join. What an
interpreter needs that compiled code does not is a stack and globals, so each worker builds a fresh
`Interp` over the crate's own `Arc<Program>` — promoted to `Arc` because the program is immutable
after `parse` and sharing it is the only lock-free way to hand a thread a thousand parsed items —
and each worker therefore owns its frames, its globals and its constants. The constants were the
trap: `run()` used to install the prelude once and then execute `main`, so spawning straight into
the body left `examples/compute` saying `error: runtime: undefined name GRID_W`. `prelude()` is a
step now, run inside every worker, and the failure is written down in `12 § 9` instead of being
rediscovered. Two consequences are named rather than fixed — and one of them was corrected in v1.05,
where it was measured: a worker **may** print, because each `println` locks the stdout for its own
line, while the order of lines across workers is the scheduler's; a worker may not leave a value in a
global for the parent to read back. A `par_run` reached *inside* a worker stays
sequential, through a `thread_local! IN_WORKER`, because a pool that spawns pools multiplies threads
by threads and there is no scheduler to nest into; a single-core host takes the same sequential
path, so the program is correct everywhere and parallel where the host is.

`examples/parallel` is the crate that reads both numbers: 1,000,000 elements of a two-term body in
`cores()` chunks, once sequentially and once through `par_run`, printing both sums and both clocks
and `agree`. `seq 2999997 in 136 ms`, `par 2999997 in 31 ms`, `cores 12` — 4.4×, same sum. Its body
carries `req`/`ens` and two invariants, so it is proof-carrying like every other crate (6 operations
proved, 3 checks kept). `bootstrap/subset.ps1` grew one `$cases` row and one assertion, and the
assertion reads the log rather than a constant: `the evaluator ran par_run on 12 core(s): 31 ms
against 136 ms on one core (4.4x), sum 2999997 (v1.04)`. That is the first gate in this repository
that measures the *interpreter's* parallelism — until now it was assumed by the parity argument.

The compiled binary of the same crate prints 1 ms against 2 ms. That is not a defect in the lowering
and it is deliberately not asserted: at a million iterations four thread spawns cost more than the
work, so a ratio that flips sign below a million elements is a measurement of the job. What is
asserted is the answer, and all three engines answer `2999997`.

Gates: `karat check examples vendor --deny-warnings` 20 crates / 20 files / 0 warning;
`bootstrap/subset.ps1` 10/10 by `karatc` + 2/2 by `karat build` + 5 refused + the new assertion;
`tests/run.ps1` 6/6; `tests/native.ps1` 26/26 over 328,704 B; `tests/proofs.ps1` 12 crates /
114 comparisons / 0; `tests/agree.ps1` 22 checks / 0 failures (11 crates inside `karatc`'s subset,
7 refused by name); `bootstrap/diff.ps1` 84 files / 173,418 tokens / 0; `bootstrap/shape.ps1`
84 files / 1,200 items / 1 skipped form / 0; `bootstrap/census.ps1` 84 files / 781 functions /
16,513 statements / 0; `bootstrap/karatn.ps1` 190/190; `bootstrap/gui.ps1` 21/21.

Still open on rung E: `thread::spawn` — the two `__th*` builtins take a function address and one
pointer, not a closure, so the library still cannot offer a thread to a program; and nested
parallelism is sequential by decision. (This entry also said the image's `par_run` in `karatn` was
still the serial loop. That was wrong when it was written: the image has spawned since v1.00, and
only a stale comment beside that code said otherwise — `12 § 8.79`, corrected in v1.05.)
## v1.03 — the serving half: a router over bytes, off a real socket

v1.02 made a socket a number in the language. It left one thing undone, and it named it: `examples/
http-demo` parses, routes and serialises and stops at the socket. The temptation was to put four
`tcp_*` calls in that file and call rung D finished. That would have been a loss, not a gain: `karatc`
and `karatn` both compile `http-demo`, so the `\r\n\r\n` scan, the header count, the `Content-Length`
decision and the status router are measured by three engines there, and an unknown builtin in the
file turns three engines' worth of coverage into one refusal sentence. So the wire got its own crate.

`examples/http-serve` listens on `127.0.0.1`, connects to itself, accepts, reads a request off the
handle, decides a status, writes the answer back and reads it on the client handle — four requests, then
the same four over `::1`. Both engines print the same 18 lines, because every number in them is off
the wire: `GET / 200 31 94 94 7502` is status, request bytes written, response bytes written, response
bytes read and a byte sum over what arrived; `POST /echo 201 60 100 100 8172`; `GET /missing 404 38
122 122 9743`; handles `1 2 3` then `4 5 6`; `answered 2xx: 6 of 8`.

The router had to compare bytes where they sit, and that is the interesting part. `tcp_read` answers
a count into a `bytes` buffer, and the evaluated subset has no `&[u8]` → `str` step (`docs/09 § 10`),
so `find(b, from, n, ch)` scans for one byte within `n` — the read's own count, not a NUL — and
`eq_at(b, from, pat)` compares a field against a literal, with the caller checking the field's length first
so a path that starts with `/e` is not `/echo`. A request shorter than a request line is 400 before a
path is looked at, which is the ordering `http-demo` argues for; `POST /echo` answers 201 without
reading a body, and the crate header says so instead of implying a store.

Measured: `karat run` and the binary `karat build` writes agree byte for byte on all 18 lines, the
binary is 269 KB, the crate proves 5 arithmetic operations in range and keeps 17 checks, and
`bootstrap/subset.ps1` learned a second row in the table of crates the `c` backend builds and `karatc`
does not — `karat build http-serve` must print what `karat run` prints, line for line, which is what
turns a demo into a measurement. `tests/agree.ps1` sees `http-serve` refused by both builds of
`karatc` in the same sentence (`cannot type this let`, at the `tcp_listen6`/`tcp_listen` choice),
and the refused table in gate 13 records it the same way. `examples/http-demo`'s closing lines now
name where the served version lives, and its own half is unchanged — it still prints the same 32-line
table, from the interpreter and from its binary.

Still open on rung D, and now it is only the dialect: `&[u8]`, `?`, `b"…"`, `[..n]` in the evaluated
subset, which is rung B's business and which is what would let `vendor/net`'s `Conn::respond` choose
a status from a path instead of writing a constant head; and a routable address, a timeout, a
non-blocking socket and UDP, which are `__ws`'s already (`12 § 8.76`). Rung E's `thread::spawn`
(the two `__th*` builtins take an address and one pointer, not a closure) and rung F are untouched.
## v1.02 — a socket is a number: eight builtins, and one program holding both ends

Rung D closes, and it closes in the language rather than in the images. Everything measured about
networking in this repository since v0.94 was measured through `__ws`, a call to one of ten import
slots — which means it was measured in fixtures written in the subset under
`bootstrap/karatn/examples/`, and a program under `examples/` or `vendor/` could not open a socket
at all. The gap was never the wire; it was the builtin table.

Eight names now mean the same thing in `karat run` and in `karat build`: `tcp_listen(port)` and
`tcp_listen6(port)` (a handle for `127.0.0.1:` / `[::1]:port`, or 0), `tcp_connect` and
`tcp_connect6` (the other end), `tcp_accept(listener)`, `tcp_read(conn, buf, n)` (the count one read
returned, 0 for a peer that closed, -1 for an error), `tcp_write(conn, s)` (every byte, and how many
went out, or -1) and `tcp_close(h)` (0 when the handle was one, -1 when it was not).

Three decisions are the design. A handle is an `i64` in a table, and the table is what makes the
number unforgeable: both runtimes hand out 1, 2, 3 … and never reuse a number, so a closed handle is
a *named* error — `error: runtime: `99` is not a listening socket`, byte-identical from both engines,
exit 1 — instead of a read of whatever took its place. `tcp_read` is one read and not one message:
it answers what one `recv` returned, never more than `n` and never more than `len(buf)`, because a
program that treats a read as a message is the bug `§ 8.80` was written about. And both listener
families are loopback only: `127.0.0.1` and `::1` are the two addresses a test can use twice, in any
order, on a machine with no network, and a routable address, a timeout, a non-blocking socket and UDP
are `__ws`'s half, which already exists.

The C route is six functions in the runtime, two headers and one library flag. `winsock2.h` and
`ws2tcpip.h` are included **before** `windows.h`, because `windows.h` pulls in the old `winsock.h`
unless this header's guard is set first and then `WSAStartup` is an undeclared identifier; the
handle table is a `uint64_t*` that doubles, because how many sockets a program may open is not a
number this product decides; every listener sets `SO_REUSEADDR`, so running the same fixture twice
does not fail on the last run's `TIME_WAIT`; and `cc` is given `-lws2_32` unconditionally on Windows,
for the same reason the runtime is emitted with every crate — a test that decided whether to name the
library would be a second opinion about what the emitted C contains.

The measurement is `examples/net-talk`, one program that is both ends of one conversation: it
listens, connects to itself, accepts, writes seven bytes, reads seven and sums them to **465**
(75+65+82+65+84+45+49, the bytes of `KARAT-1`), replies `ok\n` in three bytes and reads them back as
**228**, asks for ten and is answered **three** (a short read on purpose), closes, and then does the
same over `::1` — handles **4 5 6**, sum **205**. The handles are `1 2 3` in *both* runtimes because
a handle is handed out in the order a socket is made, and the binary `karat build` writes prints the
same nine lines as `karat run`, byte for byte. The client closes first on purpose: the side that
sends the first `FIN` is the side the kernel parks in `TIME_WAIT`, and if that side held the
listening port the second run would be refused the port it had just released.

`vendor/net` stops being a declaration with stubs. `Conn::read` calls `tcp_read` and turns -1 into
`Err`, `respond` calls `tcp_write` and turns -1 into `Err`, `is_open` is `self.id != 0` and
`Conn::from_handle` is the one constructor. It is still `karat check` only — `&mut [u8]`, `?` and
`b"…"` are the specification's dialect, not the evaluated subset — and its `respond` still writes a
constant head, because choosing a status from the path needs a `&[u8]` → `str` step the dialect does
not have; that comparison is what the compiled engine does in bytes (`§ 8.75`). Both gaps are named
in the crate's own header rather than left for a reader to discover.

Gates. `bootstrap/subset.ps1` gains a `$built` row — the table that was empty from v0.66 — requiring
`karat build net-talk` to print what `karat run` prints, line for line, and a `$refused` row where
`karatc` says `cannot type this let`; result **9/9 compiled, 1/1 built by the C backend and
identical to `karat run`, 4 refused by name**. `tests/proofs.ps1` had to learn `-lws2_32`, because
its first run said `cc -ftrapv failed to build the emitted C` — the audit doing exactly its job: a
hand build must link what the shipped binary links. `tests/agree.ps1` **20 checks / 0 failures**,
with `net-talk` refused by both builds of `karatc` (one compiler, two ways to build it, so one
refusal); `bootstrap/selfhost.ps1`'s drift check made `bootstrap/karatc/krt_runtime.h` a required
part of this change — regenerated, **1,866 lines / 71,098 B**.

Measured: `net-talk.exe` 267 KB, `karat run` and the binary agreeing on 9 lines, `karat native
examples/net-talk` refused at exit 3 with ``the call `tcp_listen(..)` is not in the direct subset
yet``, `check examples vendor --deny-warnings` 18 crates / 18 files / 0 warnings, `tests/native.ps1`
**26/26** over 328,704 B of image.

Still open on rung D, and it is not a socket: the dialect (`&[u8]`, `?`, `b"…"`, `[..n]`) in the
evaluated subset, which is rung B's business, and `examples/http-demo`'s last half — it parses,
routes and serialises and stops at the socket, and now that the builtins exist that is a one-crate
job. Rung E's `thread::spawn` and rung F's freestanding work are untouched by this version.
## v1.01 — one connection, four requests

Rung D's other promised half: a connection that carries more than one request, and a body that is
read after the headers. `http-srv.krt` had neither, and both are one defect — it framed a request at
the blank line, so it could not have read a body even if it had wanted to, and it closed the socket
after one answer because a connection had no end other than yours. `keep-srv.krt` frames a request
as *headers plus the `Content-Length` bytes they declare* and a connection as *requests until one
of them says `close`*, and `keep-cli.krt` measures both.

The mechanism is a cursor, not a bigger buffer. `serve(c, buf, idx)` holds `pos` (the first byte of
the request being parsed) and `n` (the buffer's end) as locals, and every read lands at `buf + n`, so
nothing is moved and a second request that arrived in the same read is already waiting at `pos`.
`header_end_at(buf, start, n)` turns `§ 8.75`'s `header_end(buf, n)` into a question about a range,
which is the whole difference between one request and many; `clen_at` reads a `Content-Length`
**only** when it begins a line, so a path containing those bytes is not a length; `has_close` tests
for the five bytes `close` in the headers rather than parsing a header, and the fixture is its only
caller. A body is read before the next request is looked at (`n >= he + clen`), `pos = he + clen` starts
the next frame where this one ended, and two flags — `stop` for "peer gone or buffer full", `full`
for "body in hand" — stand in for the `break` the language does not have. The number of requests a
connection carried is the server's own count (`end <idx> <k>`), not the loop's.

Pipelining falls out of the cursor rather than being special-cased: the client hands the third and
fourth requests over in **one** 85-byte `send`, and the server answers both, with the cursor at 128
(`97 + 31`) after the first and 182 (`128 + 54`) after the second — so no byte was read twice and
none was skipped. The other numbers are the wire's: the GET is 37 bytes and its answer 91 (17 status
line + 26 `Content-Type` + 19 `Content-Length: 3` + 24 `Connection: keep-alive` + 2 + `ok\n`); the
POST is 60 bytes and its body sums to **532**, the five bytes of `hello` added up by the server, which
is a number only a server that read the body can print, and its answer is `len=5\n`, six bytes; the
fourth request asked for `close`, so its answer is 101 rather than 91 (a 24-byte status line, 20 of
`Content-Length: 10`, 19 of `Connection: close`, 2 and ten bytes of body). A second accept prints
`req 1 1 … 56`, which is the per-connection cursor and not a per-process one.

The client frames answers by the same rule and prints what it read, so `resp 0 2 200 6 94` is six
bytes of `Content-Length` and 94 bytes read, and `conn 0 4 37 60 85 182` is three writes totalling
182 bytes. A response that never arrived prints `conn <idx> -1 …` instead of framing at a stale
cursor.

Two things this does not claim. A request split across two `recv` calls is the sender's stack's
choice, not the fixture's, so nothing counts reads — what is asserted is the consequence, the echo's
byte sum and the following request's framing. And `Content-Length` is the only body rule: chunked
framing, trailers and a body whose length is "until close" are not implemented.

Measured: `keep-srv.exe` 73,728 B, `keep-cli.exe` 70,144 B, and the import table is **unchanged**
(66 slots, 140 B of descriptors, six descriptors) because every call these fixtures use was already
there; stage 0 796,672 B, fixpoint 1,024,512 B, the `c` route 812,107 B; `bootstrap/karatn.ps1`
**190/190**.

Still open on rung D: `vendor/net`'s `Conn` bodies, which need `tcp_listen`, `tcp_accept`, `tcp_read`
and `tcp_write` in `interp.rs` **and** `cgen.rs` before the crate is a library rather than a
declaration (`docs/09 § 10`).
## v1.00 — `par_run` gets the machine's cores

Rung E's second half, and the one the word "parallel" was waiting on. Every image `karatn` wrote
until now lowered `par_run` and `gpu_run` to the *same* serial loop, so `examples/accel` printed
"one core, every core, the device" as three columns of one number because two of the three were
the same loop under a different name. `par_run` is now the host's: `min(cores(), n)` threads,
each with a contiguous run of chunks, each with its own partial sum, joined by
`WaitForSingleObject` and added afterwards. `gpu_run` keeps the serial loop, because an image has
no `OpenCL.dll` to load and no device to pick — `gpu_device()` already says `none (karatn)`.
The two names now differ by which engine runs the pieces, which is what `12 § 9` claims for them.

The shape is forced by the API: `CreateThread` hands its start routine exactly one pointer and Karat
has no function values, so the work function cannot be a thread argument. The runner is emitted
**once** for the image and takes the work address the way `__caddr` writes it — an `imm64` held in
`r9` through `FIX_ABSL` — and copies it into every 64-byte cell along with the range, the thread's
`[i0, i1)` and its handle. The worker is a second emitted routine that reads its cell, walks its
chunks with the same `lo + span * i / n` arithmetic `chunk_bounds` uses (`imul` then `idiv` on a
sign-extended pair, truncating), calls `work` through `rax` and leaves its answer in the cell;
returning from a thread entry is how a thread ends. The cells come from the same arena as every
other object, which is why v0.99's lock had to exist first: the runner allocates while the threads
it is about to start will allocate. The cell address is rebuilt from the cursor after
`CreateThread`, because the call owns every scratch register — a handle stored into the wrong cell
would be waited on twice and never joined. Each Windows call gets its 32 bytes of shadow space
zeroed, `push rbp` / `and rsp, -16` opens both routines, and `n < 1` answers 0 without starting
anything, which is what the serial loop answered for an empty range. A `--bare` image has no import
table and no arena, so `par_run` is refused there by name with check 101.

The measurement is the crate's own clock, `examples/accel` over 64,000,000 elements in 4096 chunks:

    device   none (karatn)
    cores    12
    seq 750 ms · par 141 ms · gpu 750 ms

Same 18-digit sum from all three engines, three runs at 719/140, 750/156, 766/156 — **5.3×** on
twelve threads for a body of three dependent 64-bit multiplies, which is the same latency-bound
shape `12 § 9` measures at 5.0× through the library runtime on the same 6-core/12-thread box. Gate
10 now asserts both halves rather than the flattering one: the threaded sum equals `seq` and
`gpu`, the one-core line is at least twice the threaded line, and the ratio is printed
(`ok par_run on the core count: one answer (68719476283181056) and 141 ms against 750 ms on one
core (5.3x, v1.00)`).

Measured: stage 0 796,672 B (324 functions, 764,136 B of x86-64, 732 strings), fixpoint
1,024,512 B, the `c` route 812,107 B, `thread.exe` 60,416 B, `thread2.exe` 61,952 B, `net.exe`
60,416 B (+1,024 B over v0.99 for an image that never calls `par_run`, which is the two routines
and nothing else); `bootstrap/karatn.ps1` **189/189**.
## v0.99 — the arena takes a lock, and a control that shows it matters

v0.98 left the arena with one cursor, so two threads could take the same block. The fix is a
spinlock in the one four-byte word of the import table's terminator that nothing else uses
(`(NDLL + 1) * 20 - 16`, byte 124 of `.rdata` at six descriptors): `mov eax, 1; xchg eax, [rcx +
124]; test eax, eax; jne back` to take it, `mov dword [rcx + 124], 0` to release. `xchg` with a
memory operand is atomic without a `lock` prefix, the word starts at zero because the image buffer
does, and the loader has finished reading the terminator long before `main` runs — which is why the
header words can overlap the import directory at all.

Three paths release, and the third is the one worth naming: the kernel fallback is reached from
*inside* the lock, so a thread that returned holding it would stop every other thread's next
allocation for the rest of the process. A bare image keeps the old code — it imports nothing, so it
has no spare terminator word and no `CreateThread` either.

`examples/thread2.krt` is the measurement: two threads, each with its own gate, each allocating 200
blocks of 512 bytes, filling every block with its own marker and reading it back. With the lock,
`th2 0 0 0 0 0` in eight runs out of eight. With the acquire switched off by one `if` in the emitter
and the compiler rebuilt, the same source printed the other thread's marker in **18 of 20 runs**,
and every run exited 0 — a wrong byte inside a block is not a fault the tail-word guard sees. That
is why the fixture exists rather than a sentence: it can fail, and it did.

Measured: stage 0 775,168 B (309 functions, 742,615 B of x86-64, 732 strings), fixpoint 995,840 B,
the `c` route 794,503 B, `thread.exe` 59,392 B, `thread2.exe` 60,928 B; `bootstrap/karatn.ps1`
**188/188**.
## v0.98 — a second stack: `CreateThread` and a join

Rung E's first item, and the table had nowhere to put it: the slots stopped at 63. Instead of
moving 0–63, the sixth descriptor is `kernel32.dll` again — a PE image may name a module twice —
with slot 64 `CreateThread` and slot 65 `WaitForSingleObject`. Every offset that is a prefix sum
over the table followed on its own: the object base from 120 to 140, the ILT, hint/name and name
blocks each one descriptor longer, `kernel32.dll` twice in the name block. Gate 10's 4a section
now asserts 140 B of descriptors and 66 hint/name rows in slot order.

`CreateThread` takes six arguments and `__ws` has four, so the call gets its own shape:
`__th0(start, param)` parks both values in its frame, writes zeros at `[rsp+32]` and `[rsp+40]`
(creation flags 0, thread id NULL), moves them into `r8` and `r9`, zeroes `rcx` and `rdx` and calls
slot 64; `__th1(h)` parks the handle, loads `rdx` with `INFINITE` and calls slot 65. The start
address is `__caddr(f)`, an immediate the loader fixes up, and the parameter is one pointer because
`LPTHREAD_START_ROUTINE` takes one; shared state therefore goes through a `bytes` object and
`set_byte`, since `__poke` is a no-op in this build.

`examples/thread.krt` is the proof and it is not a race: the worker spins on byte 0 until `main`
writes a 1 there, `main` reads byte 1 *before* opening the gate (it must be 0, because a shut gate
cannot be counted through), opens it, joins, then reads 50. `th 0 0 0 50` — handle not zero, the
wait answered 0 (`WAIT_OBJECT_0`), count before the gate, count after the join. A body called
inline instead of on a second thread would have spun on the closed gate for ever, so the first 0
is order rather than luck.

The first version of that fixture counted to 500 in one byte and printed 244 — eight bits hold 256
and `set_byte` truncates. The number was a byte wrapping, which is exactly what a broken join would
look like too, so the fixture counts to 50 now and the wrap is written down here.

Both other engines refuse by name: `karat run` says `runtime: unknown function __th0`, `karat build`
says `error[E-0001]: c backend: cannot infer the type of __th0()`. `12 § 8.8` carries the row,
`12 § 8.77` the encodings, and `docs/00 § Path`'s E row now says what exists and what the word
"parallel" still waits on: an arena that is locked or per-thread.

Measured: stage 0 773,120 B (309 functions, 740,718 B of x86-64, 732 strings), fixpoint 993,280 B,
the `c` route 792,967 B, `thread.exe` 59,392 B, the import table 140 B; `bootstrap/karatn.ps1`
**185/185**.
## v0.97 — the address comes from text

Slot 63 was the last imported call with no caller. The four socket fixtures wrote an address as
four bytes at `[4..7]` (fifteen zeros and a one at `[8..23]`), which is what `inet_pton` writes —
so the fixture was a copy of the answer rather than a use of the API. Now `"127.0.0.1"` and `"::1"`
are parsed: the characters are copied into a `bytes` object one at a time through `byte_at` (which
reads a `str` as readily as a `bytes`), a zero is written after the last one because that is where
the API looks for the end, and `__ws(9, af, text, &addr, 0)` fills the address field.

The conversations print `inet_pton`'s answer: `srv 1 0 0 0 5 5 1` / `cli 1 0 5 5 1` on IPv4 and
`srv6 1 0 0 0 5 5 1` / `cli6 1 0 5 5 1` on IPv6. A parser that answered 1 to everything would pass
all four lines, so gate 10 also compiles a probe that parses `256.0.0.1` and `127.0.0.1` and
asserts `0 1` — refusing the first is the whole difference between a parser and a table.

`byte_at` on a `str` is the fact that made this one loop instead of two: measured with a probe
(`"127.0.0.1"` → 49), after `__peek` turned out not to be a usable builtin in this build (a probe
that called it was refused at check 0, which is now a note rather than a rung).

Measured: `bootstrap/karatn.ps1` **182/182**; `net-srv`/`net6-srv` 62,976 B, `net-cli`/`net6-cli`
61,440 B; compiler unchanged — stage 0 766,976 B, fixpoint 985,600 B from 14,221 lines.
## v0.96 — a protocol on loopback, in one accept loop

`net-srv.krt` proved the ten socket calls make a conversation. `http-srv.krt` proves the
conversation can carry a protocol: three connections accepted in one loop, each request read until
the `\r\n\r\n` that ends its headers, each status decided by comparing the path's bytes (`/health`
200, `/echo` 201, everything else 404), each response built as text and sent in one write.
`http-cli.krt` takes a path from `arg(0)`, sends a real request line and prints the status digits it
parsed off the wire at offsets 9, 10 and 11 — `HTTP/1.1 ` is nine characters — so a client cannot
pass by agreeing with a constant it wrote itself.

Gate 10 asserts the sizes the wire arithmetic gives rather than the sizes a run printed: a 37-byte
request answered with 86 bytes for `/health`, 95 for `/echo` and 101 for `/missing`, the growth
being the status line (`200 OK` → `201 Created` → `404 Not Found`) and `Content-Length` (one digit
to two). The run agreed with all six numbers on the first attempt, which is what a hand-computed
expectation is for.

Two documents stopped claiming a socket that now exists: `examples/http-demo`'s closing lines name
`http-srv.krt` instead of "a promise this crate cannot keep in either engine", and `docs/09 § net`
says where the capability landed. `vendor/net`'s header says why its bodies are still stubs — the
interpreter has no `__ws`, so a `Conn` wired to the calls belongs to the compiled engine, and that
is rung D's first remaining item.

Measured: `bootstrap/karatn.ps1` **181/181**; `http-srv.exe` 68,096 B, `http-cli.exe` 62,464 B;
compiler unchanged — stage 0 766,976 B, fixpoint 985,600 B from 14,221 lines; `gui-demo` 70,144 B.
## v0.95 — a conversation on loopback, in IPv4 and IPv6

Rung D closes with two images talking. `net-srv.krt`/`net-cli.krt` bind, listen, accept, connect
over `127.0.0.1`; `net6-srv.krt`/`net6-cli.krt` do the same over `::1` with `AF_INET6` and a
28-byte `sockaddr_in6`. Five fixed bytes — `KARAT` — cross the socket, the server echoes them,
and both processes print numbers rather than handles: `srv 0 0 0 5 5 1` and `cli 0 5 5 1`. Gate
10 starts the server, runs the client, waits for the server, and compares both lines, twice.

The finding worth writing down: **a buffer handed to Win32 is `__bptr(obj, 0)`, not `obj`.** A
`bytes` value points at an object with a header, so the first version passed the object and every
call after `socket` answered `4294967295` — `bind` refused an address whose family byte was the
header, and `WSAStartup` answered 0 while writing four hundred bytes over that header. With the
data pointer, `bind` answers 0 and both families complete the handshake.

Measured: `bootstrap/karatn.ps1` **180/180**; `net.exe` 59,392 B, `net-srv` 61,952 B, `net-cli`
60,928 B (the IPv6 pair the same two sizes); compiler unchanged at 766,976 B / fixpoint 985,600 B
from 14,221 lines; `gui-demo` 70,144 B with eight `--shot` frames byte-identical to `karat run`.
## v0.94 — a real socket, opened by a Karat program

Rung D's table had ten rows and no caller. `__ws(call, a, b, c, d)` is the caller: `call` is a
decimal literal 0..9 and the slot is `54 + call`, the next four arguments go where Win64 wants
them — `rcx`, `rdx`, `r8`, `r9` — and the answer is `rax`. The four are evaluated into a
reserved part of the frame and loaded at the call, in the order a user call already uses, because
an argument may itself be a call and every call clobbers the registers.

`examples/net.krt` is the measurement: `WSAStartup(0x0202, &wsa)`, `socket(AF_INET, SOCK_STREAM,
IPPROTO_TCP)` and `closesocket(handle)` from source with no runtime helper beside it. It prints
`0 1` — startup answered 0, the handle was above zero and closed — from a 59,392 B image, and
gate 10 compiles it three ways and checks that number.

The literal slot is not a convenience: the call instruction carries the slot number, so a
variable cannot stand in for it. It is the one shape `__ws` refuses, by name, at check 61.

Measured: `bootstrap/karatn.ps1` **178/178**; stage 0 766,976 B (309 fn, 728 strings); fixpoint
**985,600 B** from 14,221 lines; `karat build` route 786,823 B; `gui-demo` 70,144 B with eight
`--shot` frames still byte-identical to `karat run`; `bare.exe` still 5,632 B, status 4950.
## v0.93 — connect and inet_pton: the socket table is now ten calls

Rung D's table was two calls short of a conversation: a client needs `connect`, and an address
needs a parser. The `ws2_32.dll` block is renumbered in one pass — 54 `WSAStartup`, 55 `socket`,
56 `connect`, 57 `bind`, 58 `listen`, 59 `accept`, 60 `recv`, 61 `send`, 62 `closesocket`,
63 `inet_pton` — so `NWSA = 10` and `NIMP = 64`. Nothing in the compiler called any of the eight
slots before this version, which is why the renumbering cost one block of `imp_name` and no
fixups; `build` and the import-block offsets were left alone again.

`inet_pton` is the address half of IPv6: one call turns `127.0.0.1`, `::1` and `fe80::1:2:3:4`
into the 4 or 16 bytes a `sockaddr_in` or a `sockaddr_in6` holds, so the fixture that fills a
socket address carries no hand-written parser and does not have to know which family it is
holding. The gate asserts the shape: 120 B of descriptors, five DLLs in order, 64 hint/name
rows.

Measured: `bootstrap/karatn.ps1` **175/175**; stage 0 762,368 B (309 fn, 727 strings); fixpoint
**979,968 B** from 14,146 lines; `karat build` route 783,751 B; `gui-demo` 70,144 B with its
eight `--shot` frames still byte-identical to `karat run`.
## v0.92 — the fifth DLL, and nothing calling it yet

Rung D of the ladder starts with a table rather than a socket: a socket call is a slot number, and
a slot number is a row in `imp_name`. `ws2_32.dll` is now the fifth DLL, `NWSA = 8` appended at
54–61 — `WSAStartup`, `socket`, `bind`, `listen`, `accept`, `recv`, `send`, `closesocket` — with no
existing slot renumbered and no line added to `build`, because every offset in the import block is
a prefix sum over that one list (`12 § 8.71`).

Gate 10 now asserts sixty-two slots instead of fifty-four: five descriptors and a 20-byte
terminator in **120 B**, each descriptor naming its own DLL in order — kernel32, user32, gdi32,
ucrtbase, ws2_32 — and sixty-two hint/name entries in slot order with every ILT slot mirrored in
the IAT. The `.rdata` import block grew and `gui-demo`'s 69,632 B did not, because that block sits
below a page boundary the image already paid for.

**What this is not.** Sockets. Nothing calls these eight slots: `vendor/net` is still a declared
surface whose bodies are stubs and `examples/http-demo` still stops at the socket. Rung D's exit
criterion is unchanged — `WSAStartup` and six calls made from Karat, a `Conn` that reads and writes,
and a gate running a client against a server on loopback — and this version is the numbering and
the structural gate that those will be asserted by, not the calls.

Measured: stage 0 **762,368 B** (309 fn, 725 strings); fixpoint **979,456 B** from 14,140 lines,
byte-identical from the pipe and from an argument; `karat build` route **783,751 B**; `karatc`'s C
for `karatn` **498,534 B**; gate 10 **175/175**.
## v0.91 — an image that asks the loader for nothing

Rung F of the ladder opened with one measured step rather than a paragraph: `--bare`. Every image
`karatn` wrote until today names four DLLs and ends in `ExitProcess`; this one names none. The
import directory is an RVA of zero and a size of zero, the descriptor trim, both ILT runs, the
hint/name block and the four DLL names are absent, and `.rdata` starts at the first string object
because there is nothing before it (`obj_base`, `ilt_bytes`, `hn_bytes` and `dll_names_bytes`
answer 0 and the three fill loops are skipped). The thirty-eight runtime routines are not emitted
either: every one of them ends in an import.

Two things had to be said out loud rather than papered over. **A print in a bare image is
refused by name** — `karatn: bare: a print needs \`WriteFile\`, and a bare image has no import
table`, exit 65 — because a call site into an import directory that is not there is a crash and not
a program; and the window prelude is not prepended, since it is Karat whose bodies end in GDI and
user32 calls. **An image cannot end by returning.** Measured here: a `return 7;` image with a
`leave; ret` epilogue outlived its return with four threads waiting, because Windows ends a process
when its *last* thread exits and a host that injects a DLL leaves threads of its own. The exit that
needs no import is the one the import would have ended in — `NtTerminateProcess(0, status)`, `0x2C`
on x86-64 — so the epilogue is nine instructions and `main`'s value becomes the process's status.

`examples/bare.krt` is `1 + 2 + … + 99` through a call and a loop: 5,632 B, import RVA 0 / size 0, no
`KERNEL32.dll`/`user32.dll`/`gdi32.dll`/`ucrtbase.dll` anywhere in the file, and status **4950**
when run. Gate 10 reads **175/175**. What rung F still wants — a heap the program supplies, a
caller-named entry, an image format our own loader defines — is stated in `00 § Path` and not
claimed here.

Measured: stage 0 **761,344 B** (309 fn, 729,041 B of x86-64, 716 strings); the fixpoint moved with
the source and still closes — stage 1 and stage 2 both write **978,432 B** from the same 14,103
lines, byte for byte; gate 10 reads 175/175.

## v0.90 — a collection you can empty, and a path that says where an OS is

`a.push(v)` had a buffer that could double; nothing could take it back. `a.clear()` is one
instruction — `mov qword ptr [rcx], 0`, the length word of `[capacity][length][elements]` — and
the capacity word at `[rcx-8]` is left alone, so a program that fills one array per frame or per
request allocates once and never again. `examples/clear.krt` is the fixture: three numbers pushed,
read, cleared, two more into the *same* buffer, a double clear, then a `[str]` cleared and read
after; six lines, identical from stages 0, 1 and 2, against an expectation written from the spec
before the image existed (`12 § 8.69`). Gate 10 reads **172/172**.

`pop` is deliberately *not* in this version, and the reason is a language question rather than a
missing opcode: `karat run` answers unit for a `pop` on an empty array, an image has no unit kind,
and a `pop` that answered 0 would print `0` where the evaluator prints nothing. That decision is
rung A of the new `00 § Path to applications and an OS`, which is the other half of this version:
six rungs — collections, text, files, sockets, threads, freestanding — each with what exists
today (measured) and the exit criterion that would move it. It says out loud what the ambition
costs: "any application and an OS" is M3, M6, M7 and M10 of `00 § Milestones`, about 46 of its
116 weeks, and the two rungs that matter most are sockets (a program that cannot open one cannot
be a service) and a target with **zero imports** (nothing `karatn` writes today is free of
`kernel32`).

Measured: stage 0 **757,760 B** (308 fn, 725,699 B of x86-64, 714 strings), the fixpoint
**972,288 B** byte for byte from the pipe, from an argument, from the compiler's own write and
from the C route (**781,486 B** of exe); `check` 20 crates / 22 files, `diff` 69 files / 159,281
tokens, `shape` 69 files / 1,103 items, `census` 708 functions / 15,098 statements, `native`
26/26, `proofs` 113 comparisons, `ladder` 7/7 (495,216 B of C for `karatn`, `karatc` as machine
code 339,456 B), `subset` 9/9 + 3 refused, `gui` 21/21, `karatn` 172/172.
## v0.89 — a window that stays

`§ 8.68` closed with a compiled `gui-demo` that opened a window, drew two frames and exited 0. A
reader who double-clicked the image saw a flash and their desktop again, because the image drew
**one** frame and returned: `__run_body` handed `__window` the value `1` where `--frames` had not
been named, and `ui.rs` reads an absent `--frames` as `frames: None`, whose comment is *"until the
window is closed"*. The same program answered a different question on the two engines — rule 14's
shape exactly — and the answer is one argument and one loop shape:

- `__run_body` passes `__flagnum("--frames", 0)` into `__window`; a `total` of 0 or less is *no
  budget*. `--frames 2` still draws two and exits 0 in 0.4 s; no argument keeps the window until it
  is closed, which is what `karat run examples/gui-demo` does and what `AGENTS.md` promises.
- The loop is `while quit == 0 … decreases { 2147483647 - f }` with the budget applied *after* the
  draw (`if total > 0 && f >= total { quit = 2; }`). The number is the variant a terminating loop
  needs when it has no bound of its own; it is not a frame ceiling, and no document calls it one
  (rule 10).

Gate 10 grew the claim that this is not a regression: the image is started with no arguments,
left alone for 3 s, and must still be running — a gate cannot press the close box, so the process
is then ended from the gate, but a program that returns after one frame cannot pass. `169/169`.

Measured: stage 0 **756,224 B** (308 fn, 724,440 B of x86-64, 713 strings), the fixpoint
**970,752 B** byte for byte from the pipe, from an argument, from the compiler's own write and from
the C route (**780,462 B** of exe), `gui-demo`'s image **69,632 B**; eight `--shot` frames are
1,170,653 B each and identical to `karat run`'s (`D2933FE7708AFD55…`, `E6A9E9125E091813…`); the
fifteen gates are green with `check` 20 crates / 22 files, `diff` 68 files / 158,946 tokens,
`shape` 1,102 items, `census` 707 functions / 15,064 statements, `native` 26/26, `proofs` 113
comparisons, `ladder` 7/7 (494,502 B of C for `karatn`, `karatc` as machine code 339,456 B),
`subset` 9/9 + 3 refused, `gui` 21/21, `karatn` 169/169.
## v0.88 — an image that draws, and a window it opens itself

`§ 8.67` grew the import table to three DLLs and said nothing called a `gdi32` slot yet. This
version calls them: `bootstrap/karatn` compiles `examples/gui-demo` — the crate that draws — into a
**69,120 B** PE32+ with no C anywhere, and the image it writes renders the same 780×500 frames the
evaluator renders, byte for byte, and opens a window of its own when there is no `--shot`.

The shape of the answer is one sentence: **the prelude is Karat source, and `karatn` compiles it like
any other crate in the unit.** `ui_prelude()` returns 777 lines of Karat — the `BITMAPINFOHEADER`,
`__surface` on `CreateDIBSection`, `impl Canvas` with the host's method table in the host's order,
one `__txt` through `CreateFontW`/`TextOutW`, the stored-deflate PNG writer, `__wndproc` and
`__window` — prepended to the crate being compiled, so a `Canvas` method is compiled by the same
path as the crate's own methods and a `fill_rect` in the prelude is checked like a `fill_rect` in a
program. Everything the `ui` layer needs that is not a new instruction is a function in that block.
Four things were missing, and each is a fixup, a builtin or an instruction:

- `FIX_GCON` and a global word area: a crate-level struct constant used to be built into a *local*
  slot of `main`'s frame, which no other function can name — `canvas.round_rect(r, 10, PANEL)`
  stopped at byte 18,052 with `check 21`. `.rdata` ends with `GCON_WORDS = 512` words and the
  constant is a global; `sconst_crate` compares the name byte by byte, because the first version
  compared offsets and answered `-1` for every name.
- `FIX_ABSL` and `__caddr(name)`: a window procedure needs the *address* of Karat code in an
  `imm64` — image base + `.text` RVA + the label's offset — so a name, not an expression, is
  resolved by `fn_find` and emitted with `mov rax, imm64` plus that fixup.
- `__pokeq(p, i, v)`: `__poke` writes a dword, and `WNDCLASSEXW.lpfnWndProc` is eight bytes wide.
  The first bridge stored the low half of `__wndproc`'s address, `CreateWindowExW` sent
  `WM_NCCREATE` to `0x0000xxxx`, and the process died with `0xC000041D`,
  `STATUS_FATAL_USER_CALLBACK_EXCEPTION` — inside the API, before it returned, with no window and
  nothing printed. `__pokeq` is the same store with `REX.W`.
- `sin`/`cos` imported from `ucrtbase.dll`: `is_f64_at` did not list them, so `sin(0.5) * 26.0`
  printed `9223372036854775.808` and the waveform in the demo was a flat line. Slots 52 and 53 are
  the Win64 `ucrtbase` routines Rust's `f64::sin` calls; x87's `fsin` is not correctly rounded.

`ui_rewrite` turns `app.on_draw(|canvas: &mut Canvas| { … })` into `fn __draw0(canvas: Canvas) { … }`
appended to the end of the source — *the end*, because a body that builds a `Rect` before `struct
Rect` is declared is `check 21`. Its scan skips line comments, nested block comments and string
bodies now: the compiler's own source contains the literal `.on_draw(`, so the first version cut a
hole in itself and the self-compile stopped at byte 521,230 with `check 20` — a bug that made the
fixpoint hang rather than fail. A window is `RegisterClassExW` with `__caddr(__wndproc)`, twelve
`CreateWindowExW` arguments, an `AdjustWindowRect` `RECT` read as four `i32`, and a `PeekMessage`
loop that draws, `BitBlt`s and spins 14 ms on `GetTickCount64`, because `Sleep` is not in the table.

The gate also found a pre-existing quadratic. `krt_byte_at` called `strlen(s)` on every read, and a
lexer reads one byte at three or four places per character, so the C route compiling `karatn`'s own
500 KB source was 10^12 byte comparisons: it never finished, in v0.87 either. One cached
`(pointer, length)` pair — a `str` is immutable here and the arena never frees, so the answer is true
for every string — took that compile from *over five minutes, no image* to **48.3 s, 969,728 bytes**,
and those bytes are the image `karatn` itself writes: the C route and the direct backend produce one
compiler byte for byte through three paths.

Measured, all fourteen gates green: stage 0 **756,224 B** (308 fn, 724,382 B of x86-64, 711
strings), the fixpoint **969,728 B** identical from the pipe, from an argument, from the compiler's
own write and from the C route (**779,950 B** of exe); `gui.exe` **69,120 B**, eight frames of
**1,170,653 B** identical to `karat run --shot`'s, and a window that opens, runs its loop and exits 0
with an empty stderr. `check` 20 crates / 22 files / 638 fn / 383 goals; `run` 6/6; `agree` 19 checks
/ 0 failures; `diff` 68 files / 158,934 tokens; `shape` 1,102 items / 1 skipped form; `census` 707 fn
/ 15,062 statements; `selfhost` 158,912 B of C, FNV `1DC04031E6BEE7B9`, 4/4; `karatn` **168/168**
with the import section reading 54 slots across four DLLs; `native` 26/26 (328,704 B); `proofs` 11
crates / 113 comparisons / 0; `bench` inside every ceiling; `subset` 9/9 and 3 refused; `gui` 21/21;
`ladder` 7/7 — 421,699 B `karatc` → **494,201 B** of C for `karatn` → one `cc -O2` → 522,805 B → a
969,728 B image → the same 969,728 B from the compiler that image is → `karatc` as machine code at
339,456 B → the same 494,201 B of C out of it.

`docs/00 § Open` closes: the last item was the no-C `ui` backend, its five layers are landed and
named in `§ 8.68`, and the table above is what it measures.

## v0.87 — the import table names every DLL the window needs

`§ 8.61` made the import table a table, and `docs/00 § Open` layer 1 asked for "more than one DLL
descriptor (`user32.dll`, `gdi32.dll`)". v0.81 shipped two. The drawing half was still in
`tools/karat/src/ui.rs` and nowhere else, which is why a crate that draws could only be compiled by
a compiler that owns a C compiler.

The rows exist now: `NDLL` is 3, `NUSER` is 1, `NGDI` is 19, `NIMP` is 30, and `imp_name` carries
slots 10 to 29 as rows — `CreateCompatibleDC` through `SetTextAlign`, in the order the C host calls
them. `imp_dll`, `dll_file`, `dll_count` and `dll_first` follow, and every offset, block size,
descriptor and terminator is still a prefix sum over those rows, so the table's shape is the only
thing that moved. An image now carries three descriptors and thirty hint/name entries, each ILT
slot mirrored in the IAT, each entry a zero hint and a NUL.

The mistake is worth the paragraph. Rewriting the tail of `imp_name` dropped the `idx == 9` row, so
`GetActiveProcessorCount` fell through to the final `"SetTextAlign"` — a real export, of the wrong
DLL, asked of `kernel32`. The compiler accepted it. The structure check accepted it: thirty rows,
in order, mirrored. The image did not start: `0xC0000139`, `STATUS_ENTRYPOINT_NOT_FOUND`. A table
with a fallback row has one failure mode and it is silent on this side of the loader; naming thirty
rows instead of eleven is what caught it.

Measured, all fourteen gates green: stage 0 **686,080 B** (304 fn, 679,756 B of x86-64,
186 strings), the fixpoint **825,344 B** identical from the pipe, from an argument, from the
compiler's own write and from the C route (**711,773 B**). `check` 20 crates / 22 files, 634 fn,
380 goals; `run` 6/6; `agree` 19 checks / 0 failures; `diff` 68 files / 151,475 tokens; `shape`
1,092 items / 1 skip; `census` 703 fn / 13,971 statements; `selfhost` 158,912 B of C, FNV
`1DC04031E6BEE7B9`, 4/4; `karatn` **166/166** with the import section reading the image's
own directory — 80 B, three descriptors, thirty rows — and `native` 26/26; `proofs` 11 crates /
113 comparisons / 0; `bench` both engines agree; `subset` 9/9 and 3 refused; `gui` 21/21; `ladder`
7/7 — 417,507 B `karatc` → **433,265 B** of C → one `cc -O2` → 458,662 B → an 825,344 B image →
the same 825,344 B from the compiler that image is → `karatc` as machine code at 293,376 B
→ the same 433,265 B of C out of it.

What is still open is everything that *calls* a `gdi32` slot: `Canvas` is a Rust value type, `App::
on_draw` takes a closure, and a window needs `RegisterClassExW` with a callback address and a
message loop. `docs/00 § Open` keeps the item, moves layer 1 to done, and names layer 2's first
data — the `BITMAPINFOHEADER` and the `RECT` field order — as the next slice.

## v0.86 — a value with no slot can be a receiver

`§ 8.65` ended by writing down what its own probe found: `Body { n: 4 }.twice()` was `check 63` in
`karatn`, while `karat run` and `karat build` both printed `8`. The sentence said what it would take
— the call has to take the block the literal just built — and that part was already true. The block
is in `rax`, which is where a method reads its receiver. What the literal did not have was a *kind*
for the `.` to be answered with.

`expr_prim` reads a primary and loops on `.`, asking `rt_method_kind` what the receiver is. A
literal has no slot, so nothing said. It says now: `expr_struct_new` ends with `S[S_MK] =
KIND_STRUCT + sd`, `expr_assoc` ends with `S[S_MK] = fn_ret_kind(S, lbl)` — so `Body::new(5).twice()`
is the same shape — and the loop has a branch that hands a struct kind to `expr_member`, the walker
a bound local already used.

The same shape has a second face, in the binding. `let b = Body { n: 4 }.twice();` asked
`expr_struct_kind` what `b` holds, and that function answered `KIND_STRUCT + sd` at the literal and
stopped reading: `b` was a struct, `{}` walked `8` as a block address, and the image died where the
interpreter printed `8`. The repair is `chain_kind`, which walks `.field` and `.method(..)` hops from
a struct id and answers what the chain ends on. The literal branch steps over its `}` first,
counting nested literals and skipping string bodies, so `S { name: "}", k: 2 }.k` is not cut at the
quote; the associated-call branch steps over its argument list, then walks the same helper.

One write was tried and removed: `S[S_MK]` set at both ends of `expr_member`. `S[S_MK]` is a single
scratch word, so a field read *inside an argument* — `len(p.v).to_string()` in `strmeth` — wrote the
argument's kind into the receiver's slot, and two fixtures printed the wrong bytes until the write
was taken out rather than guarded.

What is still refused, by number: a method that answers a number, followed by `.to_string()`, in a
chain that started at a literal — `P { x: 4 }.sum().to_string()` is `check 55` where the interpreter
prints `4`. `rt_is_str` stops its scan at a `{`, so a literal receiver cannot be known to end on
text, and a printer that guessed would write the string's address instead of its bytes.

`bootstrap/karatn/examples/literal-receiver.krt` is the thirty-seventh fixture — 13,312 B of image,
15 B of output, `3`, `10`, `26`, `10`, `2`, `9` — with a `}` inside a string field on purpose.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **166/166**; stage 0 **684,544 B** (304
fn, 678,558 B of x86-64, 166 strings); the fixpoint **822,272 B**, identical from the pipe, from an
argument, from the compiler's own file write and from the C route (**710,697 B**). `check` 20
crates, 22 files, 634 fn, 380 goals; `run` 6/6; `agree` 19 checks, 0 failures; `diff` 68 files /
151,475 tokens; `shape` 1,092 items, 1 skip; `census` 703 functions / 13,971 statements; `selfhost`
417,507 B `karatc` → 158,912 B of C → 4/4, FNV `1DC04031E6BEE7B9`; `ladder` 7/7 — 417,507 B `karatc`
→ 431,732 B of C → one `cc -O2` → 457,638 B → an 822,272 B image → the same 822,272 B from the
compiler that image is → `karatc` as machine code at 292,864 B → the same 431,732 B of C out of it;
`native` 26/26, 328,704 B; `proofs` 11 crates, 113 comparisons, 0 failures; `bench` both engines
agree; `subset` 9/9 and 3 refused by name; `gui` 21/21.
## v0.85 — a `const` inside an `impl` holding a number is a value

v0.84 made `Type::NAME` a value in all three engines and, one paragraph later, wrote down what it
still refused: a constant inside an `impl` whose value is a number or a string is `check 94` in
`karatn`. Half of that row is empty now. A number is a value in all three compilers; a `str` or an
`f64` is still refused, and the reason is the same one in both rows — the key.

`S_CONST`, `S_TCONST` and `S_FCONST` are indexed by the packed name of the constant and nothing
else. A crate-level constant can be indexed that way because there is exactly one of each name; an
`impl` constant cannot, because two `impl`s may declare `SIDES` with different values and
`const_find` answered the first row that matched. `struct Ring { r: i64 } impl Ring { pub const
SIDES: i64 = 7; }` beside `impl Body { pub const SIDES: i64 = 3; }` read `3` for `Ring::SIDES` and
said nothing. The value was never the problem — the row had no owner to compare.

So `S_CONST` entries are three words, not two: packed name, value, and the declaration's owner, the
same `S[S_CURSD]` that `S_SCONST` grew in v0.84 and that `scan_impl`/`parse_impl` write. `const_find`
takes a fourth argument and compares it; `expr_prim` passes `0` for a crate-level read, which is
also the owner every crate-level constant is stored under. Rows widened from 2 words to 3 and the
table's span did not move — 1,024 words, 341 entries instead of 512, a capacity that is now written
down in `12 § 8.65` rather than implied by arithmetic.

A number has no slot to load, so the read is folded: `assoc_const` looks for a struct constant and,
finding none, hands the name to a new `assoc_number`, which walks the same owner-and-name key and
emits `mov_imm` with the value. `Body::SIDES * 2` is two instructions and a multiply; the constant
never becomes a local.

The old guard in `parse_const` refused every initialiser that started with a digit, a quote, a
minus or a plus once `S_CURSD` was non-zero. It is now two guards: the quote and the two signs stay
at the top, and the float branch refuses inside itself, at the point where it has decided the
initialiser is a float. One guard would have let `1.5` through into the crate-level float path,
where `frac` is the fractional part and `ffrac > 0` is the test — a float inside an `impl` would
have compiled with the wrong owner and printed the right answer by luck.

`bootstrap/karatn/examples/impl-number.krt` is the thirty-sixth fixture — 12,288 B of image, 11 B of
output, expectation taken from `karat run` first: a constant bound to a local, the same name
multiplied at the read, the same name read inside a method body, and a second `impl` declaring
`SIDES` with a different value so the owner word cannot be decorative. `7 10` is the last line and
it fails without the owner.

The probe that wrote the fixture found one gap this version does not close. `Body { n: 4 }.twice()`
— a struct literal as a method receiver — is `check 63` in `karatn` (byte 326), while `karat run`
and `karat build` both accept it. The fixture binds a local first, and the deviation is written in
`12 § 8.65`, in `12 § 8.8` and in Pass 109 as `kept`, because a version is one shape.

What is still `check 94` is the other half of the row, and it is one missing word short of the
number case twice over: a `str` needs its kind track (`S_SFLAG`) set at the fold before `{}` can
print it, and an `f64` needs `S_FCONST` to carry an owner the same way `S_CONST` just learned to.
Both rows now say so by name instead of sharing a sentence with a whole class.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **163/163**; stage 0 **679,424 B** (303
fn, 673,478 B of x86-64, 166 strings); the fixpoint **816,640 B**, identical from the pipe, from an
already-built compiler and from the C route, and the C route itself **709,111 B** — `cc -O2` of
158,912 B of C. `check` 20 crates, 22 files, 633 fn, 376 goals; `run` 6/6; `agree` 19 checks, 0
failures; `diff` 67 files / 150,456 tokens; `shape` 1,087 items, 1 skip; `census` 698 functions /
13,868 statements; `selfhost` 417,507 B `karatc` → 158,912 B of C → 4/4, FNV
`1DC04031E6BEE7B9`; `ladder` 7/7 — 417,507 B `karatc` → 426,612 B of C → one `cc -O2` →
456,557 B → an 816,640 B image → the same 816,640 B from the compiler that image is →
`karatc` as machine code at 292,864 B, and stage 0b writing the same 426,612 B; `karatn`
163/163 and the same image from the C route (709,111 B); `native` 26/26, 328,704 B; `proofs` 11
crates, 113 comparisons, 0 failures; `bench` both engines agree; `subset` 9/9 and 3 refused by
name; `gui` 21/21.
## v0.84 — a `const` inside an `impl` is a value, in all three compilers

`vendor/ui` declares `Color` and `Rect` as value types with constructors (v0.83), and three
constants beside them:

    impl Color {
        pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };
        pub const BLACK: Color = Color { r: 0, g: 0, b: 0 };
        pub const GRAY: Color = Color { r: 128, g: 128, b: 128 };
    }

`01 § 3` makes that an item wherever it is written. No engine here could compile a program that
used one, and each engine refused it its own way. `karat run` answered `P::ZERO` with
``runtime: undefined name `P::ZERO` `` for a struct a crate declared itself, and `Color::WHITE` only
because `Expr::Path` had three strings hardcoded in it. `karat build` said ``cannot infer the type
of `Color::WHITE` ``. `karatn` refused the name by scanning the source for it. `karat native` said
``the name `ZERO` in value position is not in the direct subset yet (docs/12 § 8.8); `karat build`
lowers it via C`` — true of `V::assoc(..)` and false of an `impl` constant, which the `c` backend
refused one line later.

Four refusals of one shape is one missing shape, so it is `Type::NAME` in value position in all
three compilers now, for any type a crate declares.

- the evaluator walks `prog.impls[].consts` after the crate's constants and inserts each as
  `Type::NAME`, the key `Expr::Path` builds from a path;
- the `c` backend emits `static const C_<T>_<NAME>` in `collect`, before the `native_ty` skip, and
  `ui_const_ty` supplies the three `ui` names with the compound literal `Color::rgb` already uses;
- `karatn`'s `S_SCONST` entry is six words, not four: the declaration's owner and the slot the
  value landed in. `S_CURSD` — declared in v0.43 and never written until now — says which `impl`
  is being read; `struct_consts` fills the slot and `assoc_const` loads it, handing a trailing `.`
  to `expr_member`; `expr_struct_kind` reads the value's kind from the same table, so
  `let w = Color::WHITE;` keeps it.

Two refusals replace one miscompile and one false promise. `println!("{}", w)` on a `Color` used to
emit `krt_put_s(w_1, 0, 0)` — `krt_put_s` takes a `krt_str`, and the "diagnostic" was `cc`'s — so
the format slot refuses the type by name now, with the rendering it would take written beside it in
`12 § 8.8`. A number-or-string constant inside an `impl` is `check 94` in `karatn`, and its row
names the three name-keyed tables (`S_CONST`, `S_TCONST`, `S_FCONST`) it would take.

`ui_white` and its fourth refusal code are deleted. The scan existed to find the one name the
compiler could not lower, and it had no subject left; keeping it would mean refusing a program for
a name the compiler now understands. The prelude declares WHITE, BLACK and GRAY itself — twenty-seven
lines, 535 B, and every byte offset a `ui` crate reports moves by the 182 B they add.

`bootstrap/karatn/examples/assoc-const.krt` is the thirty-fifth fixture — 12,800 B of image, 15 B
of output, expectation taken from `karat run` first: a constant read as a whole value, its field
through the path, a method called on it, a second type's constant, and a crate-level constant in
the same program so the owner word cannot become mandatory by accident. `ui-types` grew four lines
and 132 B of output that assert the constants print — `255 255`, `128 0` — in place of the refusal
it used to assert.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **158/158**; stage 0 **677,376 B** (302
fn, 671,586 B of x86-64, 166 strings); the fixpoint **815,104 B**, identical from the pipe, from an
argument, from the compiler's own `write_bytes` and from the C route (**708,599 B**); `karatc` as
machine code **292,864 B**, writing C byte-identical to the C-built `karatc`'s — 2,044 B for
`n10-primes`, 158,912 B for its own source, **425,439 B** for `karatn`; `check` 632 fn / 375 goals
over 20 crates / 22 files; `selfhost` 158,912 B / FNV-1a `1DC04031E6BEE7B9` / 4/4; `native` 26/26
over 328,704 B; `proofs` 11 crates / 113 comparisons / 0 failures; `bench` both engines agree inside
their ceilings; `subset` 9/9 + 3 refused; `gui` 21/21; `run` 6/6; `agree` 19/0; `diff` 66 files /
150,135 tokens; `shape` 1,081 items; `census` 695 functions / 13,848 statements; `ladder` 7/7 —
417,507 B `karatc` → 425,439 B of C → one `cc -O2` → 455,987 B → an 815,104 B image → the same
815,104 B from the compiler that image is → `karatc` as machine code at 292,864 B, and stage 0b
(240,640 B, no C anywhere) writing the same 425,439 B.

## v0.83 — `ui` answers by name, and two of its names are values

`ui` is the window module, and until this version both Karat-written compilers refused the whole
module in one sentence. The sentence was honest but blunt: `examples/gui-demo` needs `App`, and a
crate that wanted three bytes of colour got the same answer a crate that wanted a window got. Two of
the module's five names are not a window at all — `Color` is three components, `Rect` is four
numbers, and their constructors are ordinary `impl` functions.

So `karatn` reads the import now and answers each name. `Color` and `Rect` are lowered: `ui_prelude`
prepends the twenty-four lines those four items would have been (two structs, two constructors), so a
crate that imports them compiles exactly like one that had declared them; `Color::rgb` truncates with
`r & 255`, which is `as u8` in two's complement, and `Color::rgb(300, -1, 7)` prints `44 255 7` the
way the interpreter does. `App`, `Canvas`, `Exit`, `use ui;` and `ui::*` are refused by name, and
`Color::WHITE` in code is too, because no engine here lowers an `impl` constant (`check 80`).

That last check reads code only. `examples/gui-demo` is documented in the sentences that mention the
name, so a scan over the whole file refused the crate for its own comments — the same false refusal
v0.43 shipped once (`07` Pass 67, R67-08). The scan now skips `//`, `/* */` and string literals, and
the gate compiles a file that mentions the name in a comment and does not use it.

Four bugs came out of writing the paths down as fixtures, all of them in the new reader: `App` was
matched with a two-byte length; `use ui::*;` fell into the else branch and passed; the driver's
`if ui > 0` swallowed the "no import" answer and refused ordinary crates; and the `Color::WHITE` scan
was the comment bug above. The gate had two more: `-like` treats a backtick as a wildcard escape, so
patterns quoting a diagnostic matched nothing, and the comment check read the compiler's stdout
instead of the program's.

`bootstrap/karatn/examples/ui-types.krt` is the thirty-fourth fixture — 15,872 B of image — and
prints the same `118 B` that `karat run` prints, byte for byte. Four refusal checks, one per row of
`12 § 8.63`'s table, assert exit 65 and an empty image. Prepending the prelude moves every byte
offset the parser reports by 353 B, which is why the refusals here name types and not positions.

The Rust direct backend does not follow: `karat native` still refuses `ui` whole, and the reason is
not the `ui` gate — it refuses a struct parameter and an `impl` associated function on their own
(`§ 8.8`). The change that would have switched it on was written, measured against those two
refusals, and reverted; `12 § 8.63` records the asymmetry and leaves `§ 8.25`'s sentence alone.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **155/155**; stage 0 **673,792 B** (302
fn, 667,963 B of x86-64, 164 strings); the fixpoint **811,520 B**; the C route **707,063 B**; `diff`
65 files / 149,585 tokens; `shape` 1,075 items; `census` 693 functions / 13,813 statements; `check`
632 fn / 377 goals; `selfhost` 158,912 B / FNV-1a `1DC04031E6BEE7B9`; `native` 26/26 over 328,704 B;
`proofs` 11 crates / 113 comparisons; `agree` 19/0; `subset` 9/9 + 3 refused; `gui` 21/21; `run` 6/6;
`bench` four kernels inside their ceilings; `ladder` 7/7 — 423,169 B of C for `karatn`, 454,963 B
after one `cc -O2`, 811,520 B from stages 3 and 4, `karatc` as machine code at 292,864 B, stage 0b at
240,640 B writing the same 423,169 B.
## v0.82 — `.len()` as a method, in every engine

`karat native` refused *every* method call with one phrase, `a method call`, so `s.len()` did not
compile in the Rust direct backend while `len(s)` did. Found the way the useful gaps here are found:
by writing the compiler. During v0.81 two `nm.len()` calls went into `bootstrap/karatn`'s own source,
`karat native bootstrap/karatn` answered `error[E-0001]: direct backend: this expression form is not
in the direct subset yet`, and the lines were rewritten as `len(nm)` to open the gate.

A `str` is `[u64 length][bytes…]`, a `[i64]` is `[i64 count][elements…]`, and a `bytes` is the
string's shape with bytes in it, so `.len()` is one load of the word in front of the data — the same
instruction the builtin lowers to. The load means "length" only when the receiver's declared type
says so, which is why `.len()` on an `i64` is refused at the call site (`12 § 8.62`), and every
other method is now refused *by name* — ``the method `push` `` — instead of as "a method call".

Writing the fixture found two engines out of step. `b.len()` on a `bytes` was refused by the `c`
backend (`len` is not a method it implements, because its table keys on `Ty::Arr(_)` while a `bytes`
is `Ty::Bytes`) and by the interpreter, while `karatn` had answered it since v0.76 and the direct
backend — which cannot tell a `bytes` from a `[i64]` and answered `16` — gave what the layout says.
So the `c` backend
gained `(Ty::Bytes, "len") => krt_bytes_len(..)`, the function the builtin `len(b)` already used, and
the interpreter gained a `Value::Bytes` arm. The fixture puts a NUL in front of the buffer with
`set_byte(b, 0, 0)` before asking, so an answer from `strlen` would be 0.

`tests/native/n26-strlen` prints nine lines — literal, `let`, parameter, call result, empty string,
two strings added, an array from `zeros`, a buffer from `bytes`, two lengths added — and its
expectation was written from the spec before the tool ran. Measured, all fourteen gates green:
`tests/native.ps1` **26/26** over **328,704 B** of image (`n26-strlen` 5,120 B, 3 fns, 3,020 B of
x86-64, 19 strings); `bootstrap/karatn.ps1` **148/148**; stage 0 unchanged at **666,112 B** and the
fixpoint at **802,816 B**; `diff` 64 files / 148,362 tokens; `shape` 1,068 items; `census` 686
functions / 13,687 statements; `selfhost` 158,912 B / FNV-1a `1DC04031E6BEE7B9`; `ladder` 7/7;
`proofs` 11 crates; `agree` 19/0; `subset` 9/9 + 3 refused; `gui` 21/21; `run` 6/6; `bench` four
kernels inside their ceilings.
## v0.81 — the import table, as a table

Ten imports were ten hand-numbered slots and five numbers written down beside them — `OBJ_BASE = 40`,
`ILT_SIZE = 96`, `HN_SIZE = 158` with its sum spelled out in a comment, `DLL_SIZE = 13` — and an
eleventh import from a *second* DLL would have meant a second descriptor, a second DLL name and a
hand-checked offset for every entry after the insertion point. The table now answers two questions —
which DLL a slot comes from, and what that slot is called — and every number is a prefix sum over
those answers: `obj_base() = (NDLL + 1) * 20`, `dll_ilt_off(d)` (each DLL gets its own contiguous
ILT run, its own zero terminator, and the IAT the same offset), `slot_off(idx)` (what `FIX_IAT`
patches — `call_iat` still takes a slot number, so no call site changed), `hn_off(idx)` (an even
offset, a two-byte ordinal, the name, its NUL) and `dll_name_off(d)`.

Two measured facts came out of writing it down. The old table was **two bytes wrong**:
`VirtualAlloc`'s entry needs 16 bytes and had 14, and it worked only because the next entry's
two-byte hint supplied the missing NUL. And the plan in `00 § Open` predicted `OBJ_BASE` would become
64 for two DLLs; the arithmetic says **60**, because two descriptors and a terminator is three rows
of twenty — which is the argument for making it a formula.

The second DLL is `user32.dll` with `GetSystemMetrics`, the metric layer 2 of the `ui` work will ask
for first. It has no call site yet, and the gate is structural and says so: `bootstrap/karatn.ps1`
section 4a reads `bootstrap/karatn/examples/imports.krt`'s image and asserts two descriptors followed
by twenty zero bytes, both DLL names, eleven hint/name entries in slot order, every ILT slot mirrored
in the IAT, and ordinal 0 plus a NUL on every entry. Parity is impossible there — `karat run` has no
Win32 face — so the loader is the second opinion: an image naming an export its DLL does not have
does not start, and all 33 output fixtures run.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **148/148** (`imports` is 11,776 B of
image and 17 B of output); stage 0 **666,112 B** (297 fn, 661,033 B of x86-64, 134 strings); the
fixpoint **802,816 B**, identical from the pipe, an argument, the compiler's own `write_bytes` and the
C route, which is **704,506 B** of exe; `diff` 64 files / **148,362 tokens**; `shape` **1,068
items**; `census` **686 fn / 13,687 statements**, 0 mismatches; `karat check` 20 crates / 22 files /
**627 fn / 369 goals**; `selfhost` **158,912 B** and FNV-1a `1DC04031E6BEE7B9` unmoved, 4/4;
`ladder` **7/7** — 417,507 B `karatc`, **416,602 B** of C for `karatn`, 452,281 B after one
`cc -O2`, the 802,816 B image from stages 3 and 4, `karatc` as machine code at 292,864 B; `native`
25/25 over 323,584 B; `proofs` 11 crates / 113 comparisons; `agree` 19/0; `subset` 9/9 + 3 refused;
`gui` 21/21; `run` 6/6; `bench` four kernels inside their ceilings. `gui-demo` is still refused by
name: this is layer 1 of five, and `docs/00 § Open` now says so instead of describing it as planned.
## v0.80 — ten shapes a probe batch did not have to fix, and the ones it recorded

No compiler code changed. The batch asked the two engines ten shapes that are easy to get wrong
quietly — division and modulo with both signs, unary minus on a field and on a call, a function whose
body is an `if`, two compound assignments on fields, a nested loop whose `continue` is in the outer
and whose `break` is in the inner, the four bit operators, the three escapes, `.len()` on a binding
and on a literal, a comparison stored in a `let`, and two casts — and the image printed exactly the
interpreter's lines, byte for byte, on the first compile.

Two of them are worth pinning. `-7 / 2` is `-3` and `-7 % 2` is `-1` in both engines: `idiv`
truncates toward zero, which is what Rust's `/` and `%` do, and the remainder's sign is the
dividend's — a floor-division language would need a routine on both sides of that line.
`-1 as u8 as i64` is `-1` from both: a chain nobody writes on purpose, kept because it catches a
backend that reinterprets a value instead of converting it.

`bootstrap/karatn/examples/ops.krt` is the thirty-second example — 131 B of output and 14,848 B of
image, the same from stages 0, 1 and 2 — and pins all ten. Its expected bytes came from `karat run`
first, and `bootstrap/karatn.ps1` names it in both places that name a fixture.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **141/141** (three new checks, no size
moved); `diff` 63 files / **148,220 tokens**; `shape` **1,055 items**; `census` **672 fn / 13,646
statements**, all 0 mismatches; `karat check` 20 crates / 22 files / **614 fn / 363 goals** — the
output fixtures live beside a crate rather than inside one, which is why the census rose by three
functions and the check did not; stage 0 **668,160 B**, fixpoint **805,376 B**, C route **705,467 B**,
`selfhost` 158,912 B / FNV-1a `1DC04031E6BEE7B9`, `ladder` 7/7, `agree` 19/0, `native` 25/25
(323,584 B), `proofs` 11 crates / 113 comparisons, `subset` 9/9 + 3 refused, `gui` 21/21, `run` 6/6,
`bench` inside every ceiling.

The next slice is the `ui` direct backend (`00 § Open`), starting with the import table: a row per
function instead of ten hand-numbered slots, one descriptor per DLL, and the hint/name block built
from a prefix sum.

## v0.79 — an empty literal learns at its first `push`, and a chain does not stop at a struct

Three shapes from one probe batch, three disagreements with `karat run`.

`let mut bs = []; bs.push(P { x: 2.0 }); println!("{}", bs[0].x)` was `check 63`. `[]` records the
integer array kind, because an integer is the only element this compiler loads without being told
what it is; `push` stored the value and answered unit without touching the flag, so `bs[0]` was a
number and the `.` on a number is `expr_prim`'s refusal. `push_kind` asks the argument *before* `expr`
moves past its first token — the struct walk, then `expr_is_str`, then `is_f64_at` — and `rt_method`
upgrades the slot only while it still carries the plain array kind, so a declared element type is not
overruled by a later `push`. The same fix is why `bs.push(2.0)` and then `bs[0]` prints `2.0` and not
`4611686018427387904`: v0.78's `[f64]` reached a literal and a declared `[f64]`, not a pushed double.

`let d = b[i].p.sub(&s[i].p).length();` printed `V { x: 1` and then took an access violation
(`0xC0000005`) where `karat run` prints `0.000`: `expr_struct_kind` returned the struct at `sub` and
stopped, so `d` was bound as a struct and `{}` dereferenced a double's bits. The scan now walks past
the matching `)` and reads the `.name(` after it — a struct answer continues the walk, `KIND_F64` and
`KIND_STR` end it.

`names[0].text` printed `5368725640` where the interpreter prints `ab`: `operand_is_str` answered for
a slot, for `name.field`, for a method and for an element of `[str]`, and not for *an element of a
struct array and then a `str` field*. The new branch takes the array's element struct, scans to the
matching `]`, and asks the field table. And `let q = p; q.x` was the same refusal's other face — a bare
name holding a struct had no kind at all, only a literal, an associated call, a call and a chain did.

`bootstrap/karatn/examples/arrels.krt` is the thirty-first example — 1,215 B, 38 lines, **46 B** of
output and **14,336 B** of image from stages 0, 1 and 2, entry at `0x354f` — and its expected bytes
were taken from `karat run` first.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **138/138** — stage 0 **668,160 B** (284
fn), fixpoint **805,376 B**, C route **705,467 B**; `karat check` 20 crates / **614 fn / 363 goals**
(`karatn` 284 fn / 137 goals, **12,183 lines**); `diff` 62 files / **147,908 tokens**, `shape` **1,051
items**, `census` **669 fn / 13,617 statements**, all 0 mismatches; `selfhost` 158,912 B and FNV-1a
`1DC04031E6BEE7B9` unmoved, 4/4; `agree` 19/0, `native` 25/25 (323,584 B), `proofs` 11 crates / 113
comparisons, `subset` 9/9 + 3 refused, `gui` 21/21, `run` 6/6; `ladder` 7/7 — `karatc` 417,507 B, the
direct backend's **240,640 B** of machine code writing the same **416,069 B** of C, 453,144 B after
one `cc -O2`, the 805,376 B image from stages 3 and 4, `karatc` as machine code at **292,864 B**
writing the same C.

## v0.78 — a `[f64]` is an array of doubles, `[v; n]` is a literal, and an arm need not be braced

Twenty probe shapes, three disagreements. `let v = [1.0, 2.5]; println!("{}", v[0])` printed `1.0`
from `karat run` and `4607182418800017408` from an image: the slot's kind was the integer array
kind, so the reader loaded the double's bits and the printer wrote them as an integer.
`KIND_ARR_F64` (7) is the element kind now — set by `arr_lit_f64` (answered by the `is_f64_at` that
already knew `1.0`), by a declared `[f64]` in `ty_kind`, and by both `let` inference and the
printer's fresh-buffer path. `{}` and `.join` convert first, through `LBL_AFBUF` (one `F2SH` per
element into a `[str]` of the same length) and then `LBL_ASTR` or `LBL_JOIN`.

`let mut a = [0; 3];` was `check 20`. The repeat form is one value and a *literal* count — `karat
run` refuses an expression there in its own words — so `arr_repeat_count` scans the bracket at depth
zero, skipping string bodies, and `array_repeat` emits `zeros(n)`, the value once, and one store per
element.

`match n { 1 => println!("one"), … }` was `check 70`: the arm parser demanded `{`. A `{` still
starts a block; anything else is one statement from `one_stmt`, the dispatcher `compile_body` itself
now uses — extracted so the two cannot drift — and a print statement in that position stops at the
arm's `,` instead of demanding `;`.

Running the same shapes through the `c` backend found two gaps in its own method table: `join` on a
number array read every element as a `char*` (an access violation where the interpreter printed
`312`), and `.len()` on an array was not implemented. `krt_join_i64` / `krt_join_f64` format each
element with the routine `{}` uses, and `(Ty::Arr(_), "len")` is `arr.n`.

Three labels carry the `[f64]` conversion, so `LBL_FIRST` moved **215 → 218**. The thirtieth
example, `bootstrap/karatn/examples/arms.krt`, is the fixture: a `match` on a number, a `match` in a
`for` with one braced and one unbraced arm, `[0; 3]` written and read, and a `[f64]` indexed,
printed whole and joined — **39 B** of output, **13,312 B** of image, the same from stages 0, 1 and 2.

The statement census had to learn the same rule. The Rust walker counts an arm body as a block, so
an unbraced arm is one statement and one expression to `bootstrap/lexer --census` too — that was the
one mismatch the batch found (`arms.krt`: 14 statements in `main` against 10), and it is 0 again.

Measured, all twelve gates green plus `karatn`: `bootstrap/karatn.ps1` **135/135** — stage 0
**664,576 B** (283 fn), fixpoint **801,792 B**, C route **704,443 B**; `karat check` 20 crates /
**613 fn / 361 goals** (`karatn` 283 fn / 135 goals, **12,079 lines**); `diff` 61 files / **147,166
tokens**, `shape` **1,046 items**, `census` **665 fn / 13,543 statements**, all 0 mismatches;
`selfhost` 158,912 B and FNV-1a `1DC04031E6BEE7B9` unmoved, 4/4; `agree` 19/0, `native` 25/25
(323,584 B), `proofs` 11 crates / 113 comparisons, `subset` 9/9 + 3 refused, `gui` 21/21, `run`
6/6; `ladder` 7/7 — `karatc` 417,507 B, **412,496 B** of C for `karatn`, 452,632 B after one
`cc -O2`, the 801,792 B image from stages 3 and 4, `karatc` as machine code at 292,864 B writing the
same C.
## v0.77 — `[i64].join` prints each number, and a bracket is a string

The next probe was nineteen shapes and two of them came out differently from `karat run`.
`[3, 1, 2].push(9).join("")` printed `3129` from the interpreter and *nothing* from an image:
`LBL_JOIN` reads every element as a string object, so it took the number `3` for a length word and
loaded from address 3. `LBL_JNUM` now sits beside it — the array in `rcx`, the separator in `rdx`,
`zeros(n)` for a `[str]` of the same length, one `I2S` per element into it, then `LBL_JOIN` — and
`rt_method_kind` picks it from the receiver's kind, so `.join` on a `[str]` is unchanged.

`(c + dd).len()` was `check 63`: the `(` branch parsed its inner expression and never said what it
answered. It says so through two questions that already existed — `has_plus` (a `+` at the piece's
own level, stopping at the bracket, the semicolon, the comma, the brace) and `expr_is_str` — and
`(5).len()` is still refused rather than read as an object.

Three labels carry the routine, so `LBL_FIRST` (the first label user code may take) moved
**212 → 215**. `fmt.krt` gained `numjoin [312] [3,1,2]` and `paren [2] [abc]` — 20 shapes,
**2,451 B** — and its image is **21,504 B** printing **463 B**.

Measured, all fourteen gates green: `bootstrap/karatn.ps1` **132/132** — stage 0 **650,240 B**
(278 fn), fixpoint **784,896 B**, C route **696,512 B**; `karat check` 20 crates / **608 fn / 357
goals** (`karatn` **278 fn** / 131 goals, **11,812 lines**); `diff` 60 files / **145,258 tokens**,
`shape` **1,036 items**, `census` **659 fn / 13,354 statements**, all 0 mismatches; `selfhost`
**158,912 B** and FNV-1a `1DC04031E6BEE7B9` unmoved; `agree` 19/0, `native` 25/25, `proofs` 11
crates / 113 comparisons, `subset` 9/9 + 3 refused, `gui` 21/21, `run` 6/6; `ladder` 7/7 —
`karatc` 417,507 B, **403,770 B** of C for `karatn`, 449,115 B after one `cc -O2`, the 784,896 B
image, `karatc` as machine code at 292,864 B writing the same C.
## v0.76 — what a call answers: `{:^w}`, `.len()`, and `3.5.to_string()`

A probe crate — twenty shapes, each printed by `karat run` and by an image `karatn` wrote — left
three disagreements, and all three were the same question asked one step late: what does this call
answer? `{:^5}` was `check 98`, a slot the printer could not read; `"ab".repeat(3).len()` was
`check 63`, a `.` on a piece nobody had given a kind; `3.5.to_string()` was refused by name while
the shortest-decimal printer `{}` uses was already in the image.

`{:^w}` is the pad routine twice: first to `len + (w - len) / 2` with the spaces in front, then to
`w` with them behind, so Rust's odd byte goes to the right — `[  9  ]`, `[  ab  ]`, `[abcdef ]`.
The halves come from the length word the object carries at print time, not from a count the
compiler guessed.

A method now answers a kind. `rt_method_kind` writes what it produced into `S[S_MK]` — `KIND_STR`
for `to_string`/`repeat`/`to_fixed`/`join`/`trim`/`to_lower`/`to_upper`, `KIND_BOOL` for
`starts_with`/`contains`, `KIND_ARRSTR` for `split` — and `expr_prim` hands it to the next
`.name(..)`, resetting it at every primary so a stale answer cannot turn a `.` into a parse. `.len()`
itself was missing: on a `str`, a `[i64]`, a `[str]`, a `[Struct]` and a `bytes` it is one load of
the length word. Its print half was the visible one — `let s = "ab"; println!("{}", s.len());`
printed an *empty line*, because the piece was still a `str` and the `2` was read as an object
address; `rt_is_num` names `len` beside `parse` now. `3.5.to_string()` is one call to `LBL_F2SH`,
and an array remains refused rather than lied about.

The fourth defect was in the kind inference, not in codegen: `rt_is_split` scanned an initializer
for `.split(` without skipping a quoted run, so the `,` of `split(",")` ended the piece and the
binding stayed `KIND_STR` — `let p = "a,b,c".split(","); p.join("-")` was `check 63` while
`karat run` printed `a-b-c`. The scan skips a literal whole now, the way `lit_count` already did.

`bootstrap/karatn/examples/fmt.krt` grew from 14 shapes to 18 and 322 → **2,072 B**, every byte
written down from `karat run` first; `bootstrap/karatn.ps1` is still **132/132** and its `fmt`
image is **19,968 B** printing **425 B**.

Measured: `bootstrap/karatn.ps1` **132/132** — stage 0 **645,120 B** (277 fn, 640,030 B of x86-64),
fixpoint **778,240 B**, C route **691,854 B**; `bootstrap/ladder.ps1` **7/7** (**400,607 B** of C
for `karatn`, **447,579 B** stage 2, `karatc` **292,352 B** as machine code that writes the same
C); `karat check` 20 crates / 22 files / **607 fn / 356 goals** (`karatn` **11,709 lines** / 277 fn);
`diff`/`shape`/`census` **60 files / 144,507 tokens / 1,032 items / 658 functions / 13,274
statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B** (FNV-1a `1DC04031E6BEE7B9`) 4/4;
`agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons / 0 failures, `subset` 9/9 + 3
named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
## v0.75 — `to_fixed(0)` has no point to print

A probe the day after v0.74 found the second half of the same story. `to_fixed(0)` on `0.5` printed
`0.` from an image and `0` from `karat run`: `LBL_F2S` wrote the point unconditionally and only then
copied N fraction digits, so a request for no places still paid one byte for it. `LBL_KFIX` had
tested N before writing its point since it was written — which is exactly how the two paths came to
disagree about one call.

`LBL_F2S` tests N too now: `LBL_F2S_NODOT` keeps the point out of the length, `LBL_F2S_NOPNT` out of
the text. The `{}` path is unaffected because its N == 0 branch only ever *dropped* a trailing point,
so a string that never had one passes through it and the `.0` of an integral double is still
appended after. `bootstrap/karatn/examples/fmt.krt` gained the line
`fixed0 [0] [2] [7]` — written down from `karat run` first — and is now 14 shapes and 322 bytes.

Measured: `bootstrap/karatn.ps1` **132/132** — stage 0 **640,512 B**, fixpoint **773,120 B**, C
route **688,782 B**; `bootstrap/ladder.ps1` **7/7** (**397,628 B** of C for `karatn`, **446,504 B**
stage 2, `karatc` **240,640 B** as machine code from `karat native` and **292,352 B** from
`karatn`); `karat check` 20 crates / 22 files / **607 fn / 356 goals** (`karatn` **11,611 lines** /
277 fn); `diff`/`shape`/`census` **60 files / 143,878 tokens / 1,031 items / 658 functions /
13,205 statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`) 4/4; `agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons / 0
failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
## v0.74 — a fixed-point print that rounds the exact value, in the x87

`{:.2}` on `91.895` printed `91.89` from `karat run` and `91.90` from an image. Rust's
`format!("{:.2}")` rounds the exact value, which is 91.89499999999999602…, down to 9189; the image
multiplied by 100 in `double`, and that product rounds to exactly 9189.5, so round-half-to-even
answered 9190. The rounding mode was never wrong — the intermediate was 53 bits wide.

The fix is the x87, and then the control word it inherits: a Windows process starts with `FNSTCW`
reading `0x027F` (precision control = double), so `FLD`/`FMUL`/`FISTP` alone still rounded at 53
bits. The printer now saves the word, `OR AX, 0x300` for the 64-bit significand, loads it, scales and
rounds, and restores it — because the control word is process state and a printer that leaves it
extended changes every `f64` in its caller. Eight encoders carry the sequence (`x_fld`, `x_fmul`,
`x_fistp`, `x_fnstcw`, `x_fldcw`, and the `0x66`-prefixed `x_load16_ax`/`x_store16`/`x_or16_ax`), at
both sites that scale — `LBL_F2S` and `LBL_KFIX`, the first of which `to_fixed` calls.

One bug on the way: `x_store`'s `disp8` is written unsigned, so scratch slot 160 became `[rbp+96]`
and overwrote the caller's return address. The first build exited `0xC0000005` at a `ret` whose
`[rsp]` had become `10.0`. Slots are 1..128 and the doc comment says so.

`bootstrap/karatn/examples/fmt.krt` is 16 `println!` shapes whose 303 bytes came from `karat run`
before the image existed (rule 9); `bootstrap/karatn.ps1` grew three checks and is **132/132**.

Measured: `bootstrap/karatn.ps1` **132/132** — stage 0 **640,000 B**, fixpoint **772,608 B**, C
route **688,782 B**; `bootstrap/ladder.ps1` **7/7** (**397,198 B** of C for `karatn`, **446,504 B**
stage 2, `karatc` **240,640 B** as machine code from `karat native` and **292,352 B** from
`karatn`); `karat check` 20 crates / 22 files / **607 fn / 356 goals** (`karatn` **11,598 lines** /
277 fn); `diff`/`shape`/`census` **60 files / 143,765 tokens / 1,029 items / 658 functions /
13,196 statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`) 4/4; `agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons / 0
failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
## v0.73 — a PNG written by the compiler with no C, and the `>>` that printed as a word

The offscreen half of `ui` is two pieces in Rust: the frame as pixels and the pixels as a file.
The second piece needs no device context, so it is the first part of the window path a compiler
with one import table can own. `bootstrap/karatn/examples/png.krt` is that encoder in the subset —
148 lines, five functions, one stored-deflate `IDAT`, CRC-32 bit by bit, Adler-32, and `arg(0)` for
the path — and it writes 1,108 bytes for a 16×16 RGBA frame.

It could not be written before one bug was fixed. `expr_shift` was already in the chain and its
code was right: `x >> 8` through a function call answered `4660`. But `let y = x >> 8;` printed
`true`, because `cmp_is_bool` tested `(c == 60 || c == 62) && d != c`, skipped the first `>` of the
pair, advanced one byte, and then read the second `>` against a space as a comparison. One branch
now advances two bytes on a pair, so the kind of a shift is a number and the printer says so.

`bootstrap/karatn.ps1` grew five checks: three stages write the same image; all three print
`png 16 16 1040 1108` (16 rows of 1+64 bytes, and 8 + 25 + (12 + 11 + 1040) + 12 file bytes, both
written down from the format first, rule 9); `karat run` writes the same 1,108 bytes; and the file
passes a check made outside the compiler — every chunk CRC, the zlib inflate, the Adler-32 and all
1,040 pixel bytes are recomputed by the gate, so two engines agreeing on a *wrong* encoder would
still fail.

Measured: `bootstrap/karatn.ps1` **129/129** — stage 0 **636,928 B**, fixpoint **768,512 B**, C
route **685,877 B**; `bootstrap/ladder.ps1` **7/7** (**395,013 B** of C for `karatn`, **445,598 B**
stage 2, `karatc` **240,640 B** as machine code from `karat native` and **292,352 B** from
`karatn`); `karat check` 20 crates / 22 files / **599 fn / 356 goals** (`karatn` **11,507 lines** /
269 fn); `diff`/`shape`/`census` **59 files / 143,047 tokens / 1,019 items / 649 functions /
13,142 statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B** (FNV-1a
`1DC04031E6BEE7B9`) 4/4; `agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons / 0
failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
The `ui` module itself is still refused by name (`docs/12 § 8.25`); what landed is layer 5 of
`docs/00 § Open`, minus the DIB. Mechanism: `docs/12-backend.md § 8.54`.
## v0.72 — `str.to_upper` in the compiler with no C backend

`karat run` and the `c` backend have answered `s.to_upper()` since the method table was written;
`karatn` had `to_lower` and not its mirror, so the call was `cannot parse near byte …`. `emit_upper`
is `emit_lower` with the byte range `97..122` and the fold `+224` where the other has `65..90` and
`+32` — `+224` because `add al, 224` is `add al, -32` in a byte and the encoder has `x_add8` and no
`x_sub8`. Four labels (208–211) move `LBL_FIRST` to 212.

A string-returning method is one `if` in the dispatch and one name in each of three scanners —
`expr_is_str`'s two and `rt_is_str`'s one — and all four gained `to_upper` here. A method missing
from a scanner compiles and prints an address instead of text, which is how `12 § 8.33` was found.

`bootstrap/karatn/examples/strmeth.krt` gained one line covering the three cases: a mixed-case
string through `to_upper`, the same through `to_lower`, and `""` through `to_upper` — `MIXED 42!
mixed 42! ` with a trailing space, expected from `karat run` first (rule 9). The compiled fixture
prints 117 B.

Measured: `bootstrap/karatn.ps1` **124/124** — stage 0 **636,928 B**, fixpoint **768,512 B**, C
route **685,365 B**; `bootstrap/ladder.ps1` **7/7** (**394,889 B** of C for `karatn`, **445,086 B**
stage 2, `karatc` **292,352 B** machine code); `karat check` 20 crates / 22 files / **599 fn / 356
goals** (`karatn` 11,502 lines / 269 fn); `diff`/`shape`/`census` 58 files / **142,031 tokens /
1,014 items / 644 functions / 13,047 statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B**
(FNV-1a `1DC04031E6BEE7B9`) 4/4; `agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons /
0 failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
Mechanism: `docs/12-backend.md § 8.53`.
## v0.71 — `str.contains` in the compiler with no C backend

`contains` was specified in `docs/01-language.md`, answered by `karat run` and lowered by the `c`
backend; `karatn` still stopped at the call with `cannot parse near byte … (check 63)`. It is a
machine-code routine now, and the fixture that covers the string methods covers it.

`emit_contains` (`bootstrap/karatn/src/main.krt`) takes the hay in `rcx` and the needle in `rdx` —
length in the first eight bytes, bytes after — and runs the two loops of naive substring search:
an empty needle is true at position 0, a needle longer than the hay is false up front, and every
other start position is compared byte for byte. The seven fixed labels are 201–207 and
`LBL_FIRST` moves from 200 to 208. The bool-method type predicate `rt_is_starts_with` becomes
`rt_is_bool_method` and matches both names, so `contains` is typed as a bool in `{}` slots and in
string-context questions alike; dispatch reuses `rt_arg_call` with `LBL_CONTAINS`.

`bootstrap/karatn/examples/strmeth.krt` gained two lines (`true false true`, then `true false` for
the empty and over-long needle), expected from `karat run` before the image ran (rule 9); the
compiled fixture prints 96 bytes. No new proof obligation and no new dependency: the reads are
bounded by the same length counters `starts_with` relies on.

Measured: `bootstrap/karatn.ps1` **124/124** — stage 0 **631,808 B** (268 fn), fixpoint
**761,856 B**, C route **681,731 B**; `bootstrap/ladder.ps1` **7/7** (**392,145 B** of C for
`karatn`, **444,015 B** stage 2, `karatc` **292,352 B** machine code); `karat check` 20 crates /
22 files / **598 fn / 356 goals**; `diff`/`shape`/`census` 58 files / **141,358 tokens / 1,009
items / 643 functions / 12,986 statements / 0 mismatches**; `selfhost` C fixpoint **158,912 B**
(FNV-1a `1DC04031E6BEE7B9`) 4/4; `agree` 19/0, `native` 25/25, `proofs -Fuzz 30` 113 comparisons /
0 failures, `subset` 9/9 + 3 named refusals, `gui` 21/21, `run` 6/6, `bench` inside every ceiling.
The mechanism is recorded in `docs/12-backend.md § 8.52`.
## v0.70 — a sized literal is one token, and `gui-app` draws on three engines

`examples/gui-app` is 62 lines and the smallest window this repository draws. Until today it had never
run on any engine, and the four reasons were four different species of bug: a manifest that pulled a
module no executable subset can parse into every engine's front end; two constructors (`Color::rgb_u24`,
`Color::gray`) that the evaluator had and neither C backend did; a literal reader that copied a suffix's
digits into a hex literal; and a machine-code compiler that did not know a suffix existed. All four are
closed, and the frames `karat run`, `karat build` and `karatc → cc` draw are byte-identical.

**The manifest.** `gui-app/Karat.toml` named `ui = { path = "../../vendor/ui" }`, so the evaluator, the
`c` backend and `karatc` each parsed `vendor/ui/src/lib.krt` before the program and stopped at line 56
on `(self.w, self.h)` — `expected ) found ,`, in a file the crate never mentions. `ui` is supplied by
the runtime as a native module (`12 § 8.23`); `gui-demo`'s manifest says so and `gui-app`'s says so now.

**Two constructors, one gap.** `Color::rgb_u24(0xff5f57)` and `Color::gray(n)` existed only in
`interp.rs`. `cgen`'s `ui_static` and `karatc`'s `emit_native_new` knew `Color::rgb`, `Rect::new`,
`App::new`, `Exit::Close` and nothing else, so `karatc` refused the line by name — ``a constructor this
compiler does not lower (at `;`)``. Both emit `krt_color_u24` / `krt_color_gray` now, one definition per
platform branch of the C runtime, and both arity tables gained the two rows.

**A suffix is not a digit.** With the constructor lowered the C was legal, ran, and drew a different
picture — the same 1,015,813 bytes, the wrong colours. `print_num` copied the literal's *text*:
`0xff5f57u32` became `0xff5f5732`, which is a perfectly good C integer, so `cc` said nothing. It stops
at the first `u`/`U`/`i`/`I` in hex and the first `f`/`F` in decimal now (`12 § 8.51`). `cgen` never had
the bug — it parses to an `i64` and prints `16736087LL`.

**`karatn` learns the suffix.** `42u32` was `cannot parse near byte 26 (check 32)`. `skip_suffix` asks
`ident_end` where the name after a number ends and, if it is one of the twelve (`u8 … f64`), puts
`S[S_POS]` past it; both exits of `expr_term` go through it. New fixture `tests/native/n25-sized`:
four sized literals on a line, then `a * 2u32`, `c / 1000u32`, `d - 1usize` — 38 B, expectation taken
from `karat run` first (rule 9), with no `f64` literal, array literal or format spec in it on purpose.

**Two gates grew the row that matters.** `bootstrap/subset.ps1` is **9/9 + 3 refused**: `gui-app` left
the refusal table it had been in since v0.44, and what remains there is the language-level three.
`bootstrap/gui.ps1` is **21/21**, its section 6 comparing two `gui-app` frames three ways — the check
that would have caught the hex-suffix bug, because a wrong colour is a byte difference and nothing else
in this repository reads a pixel.

**Measured.** `karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates / 22 files /
**597 functions / 356 goals** (`karatc` is 4,554 lines / 136 fn / 79 goals, `karat native
bootstrap/karatc` **240,640 B**); `bootstrap/selfhost.ps1` the C fixpoint at **158,912 B** (`stage2.c ==
stage1.c`, FNV-1a `1DC04031E6BEE7B9`), stage 2 348,762 B, 4/4; `bootstrap/karatn.ps1` **124/124** (stage
0 625,664 B, fixpoint 753,664 B, `karatn-c.exe` 676,558 B); `bootstrap/ladder.ps1` **7/7** (388,870 B of
C, 442,866 B stage 2, `karatc` as 292,352 B of machine code); `bootstrap/subset.ps1` 9/9 + 3 refused;
`bootstrap/gui.ps1` 21/21; `tests/agree.ps1` 19 checks / 10 crates inside the subset; `tests/native.ps1`
**25/25** over 323,584 B of image; `tests/proofs.ps1 -Fuzz 30` 11 crates / 113 comparisons; `tests/run.ps1`
6/6; `tests/bench.ps1` inside every ceiling; `diff`/`shape`/`census` 58 files / 140,532 tokens / 1,001
items / 642 functions / 12,911 statements / 0 mismatches.
## v0.69 — the third engine prints a struct too, and refuses by name what it cannot render

v0.68 taught two of the three engines to print `P { x: 1, y: 2 }`. The third — `karatc`, the compiler
the fixpoint in this repository runs through — answered **exit 0** with 603 bytes of C containing no
print at all: `println!("{}", p)` fell through `put_head`'s chain of type tests into the integer
printer and became `krt_put_i64(p_1, 0, 0)`, a block handed to an `int64_t` parameter. The crate did
not build, and nothing had said so. It renders now, it refuses by name the fields it cannot render,
and the fixture that proves it (`bootstrap/karatc/tests/t03-struct.krt`) is six lines of nested
block, `[i64]`, `[str]`, `bytes`, `{:?}` and a width — taken from `karat run` before either Karat
compiler ran.

**One renderer per struct.** `emit_shows` writes `static krt_str krt_show_S_<n>(struct S_<n> self)` —
every prototype first, because a field may name a struct declared further down — as `krt_buf_init`,
the name, `" { "`, one `krt_buf_*` per field chosen by its `TY_*` (`krt_buf_f64`, `krt_bool_str`, the
object itself for a `str`, `krt_show_bytes`, a recursive `krt_show_S_<m>`, or one of
`krt_show_i64_arr`/`f64_arr`/`str_arr`), `" }"`, `krt_buf_take`. Literals go through `buf_lit`, which
emits `krt_buf_add(&b, "…", N)` with `N` counted at emission time: `karatc` already holds each
literal's bytes, so the runtime is never asked for a length and no escape rule is written twice.

**What has no rendering is refused, and the sentence names the field.** `Color`, `Rect`, a window
handle, an array whose element type has no array renderer, and a struct outside the table all reach
`show_refuse`, which prints ``karatc: a printed struct field `bg`: a Color or a Rect has no rendering
here (12 § 8.50)`` and ends the compile with `N error(s) — no C written`, exit 65. That is the
difference between the two backends in kind: `cgen` refuses in Rust, `karatc` refuses in the words it
prints, and the words have to be the whole answer because there is no code registry to look up.

**Three branches on `put_head`, and one predicate for the parenthesis.** A struct, a `bytes` and a
whole array are rendered values whose head is `krt_put_s(krt_show_…(` and whose tail is `), w, p);`.
`put_tail` decided the closing `)` by asking whether the argument was a `str`; four more kinds make
that a list, so the list is `paren_ty` and every call site asks it. A width on a struct prints the
text unpadded, which is what `karat run` prints.

**Two traps worth the paragraph.** A `{` in `karatc`'s own source is a format slot — this file is
compiled by `karat build`, whose format parser read `print!(" {")` as a slot that never closes — so
the renderer writes `print_char(123)`/`print_char(125)` with the reason beside them. And `gcc`
reported `krt_show_i64_arr` as an implicit declaration with the definition in the header, because
`#include "krt_runtime.h"` searches the *includer's* directory first and `%TEMP%` held a
37,481-byte copy of that header from 12/21: a diagnostic naming a symbol the header defines is a
question about which header.

**Measured.** `karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates /
22 files / **596 functions / 355 goals** (`karatc` is 4,515 lines / 136 fn / 78 goals); `karat build
bootstrap/karatc` writes a 407 KB exe, `karat native bootstrap/karatc` **238,080 B**;
`bootstrap/selfhost.ps1` the C fixpoint at **157,828 B** (`stage2.c == stage1.c`, FNV-1a
`C55417AFB415C650`), stage 2 348,250 B, 4/4; `bootstrap/karatn.ps1` **124/124** (stage 0 624,128 B,
fixpoint 751,616 B, `karatn-c.exe` 675,995 B); `bootstrap/ladder.ps1` **7/7**; `bootstrap/subset.ps1`
8/8 + 4 refused; `tests/agree.ps1` 19 checks / 9 crates inside the subset; `tests/native.ps1` 24/24;
`tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons; `bootstrap/gui.ps1` 14/14; `tests/run.ps1`
6/6; `tests/bench.ps1` inside every ceiling; `diff`/`shape`/`census` 58 files / 140,107 tokens /
1,000 items / 641 functions / 12,875 statements / 0 mismatches.

## v0.68 — a whole struct prints, and the three engines say the same sentence

`karat run` prints `P { x: 1, y: 2 }` for `{}` on a struct. Two engines could not, and only one of
them said so. `karatn` refused it by number (`check 100`, `12 § 8.37`); `karat build` — the backend
this repository has been built with since it landed — emitted `krt_put_s(p_2, 0, 0)`, a `struct S_P`
handed to a function that takes a `krt_str`, which is not a refusal but a `cc` error in the middle of
a build. Both render it now, and the fixture that was the gate's refusal row (`struct-print.krt`) is
a byte-for-byte row with eight lines including a nested block, a `[i64]` field, a `[str]` field, and
`{:?}`.

**The image writes the rendering in pieces.** `struct_sd_at` answers which `struct` an expression
names and `struct_render` writes `Name`, `" { "`, each `name: value` and `" }"` straight to the
stream through `__wstr`, one object at a time — no concatenation, so no address can reach the line
even if a converter is wrong. A field that is itself a block moves into `bs + 8*(depth+1)` and
recurses, eight levels deep, and the bound is `check 100` rather than a stack overflow.

**Two field kinds were lies.** `ty_kind` answered `KIND_ARR` for `[str]` and for `bytes`: the first
printed `Names { names: [5368730200, 5368730216], n: 2 }` — element addresses in the shape of
numbers — and the second printed a buffer's elements where `karat run` prints `[3 bytes]`. They are
`KIND_ARRSTR` and `KIND_BYTES` now, and the moment `[str]` told the truth `s.push("ka")` stopped
parsing (`check 63`) because `sym_arr` answered a three-answer question with two; it answers three
now.

**`{:?}` is Display.** The spec parser accepted a width and a precision and refused everything else
with `check 98`, `?` included — and `println!("{:?}", p)` is the form a reader reaches for first.
The interpreter prints the same text for both, so `?` is the empty spec. A *width* on a struct is
still refused, by number, and gate 9 says so on a named row.

**The `c` backend, and the array it could not print either.** `show_structs` writes one
`krt_show_S_<n>` per struct with the string builder `format!` already has — prototypes first, so a
field may be of a type declared further down — and `str_of` names the struct, array and `bytes`
renderings, so `{}`, `format!` and `{:<40}` all reach them. `{}` on a whole array was the same
defect, one hour old: `[1, 2, 3]` where `cc` had been handed a `krt_arr`.

**And the sentence about a double.** `{}` on an `f64` is `fmt_float`: an integral value below `1e15`
keeps its `.0`. The image had that rule since § 8.43; the `c` backend printed `1 2.5 100` where
`karat run` prints `1.0 2.5 100.0`. `krt_f64_disp` is that rule in one place and all three printers
call it, which moved `bootstrap/karatc/tests/t03-struct.expected` from `len2 25` to `len2 25.0` —
the old text pinned a wrong answer, and the new text was taken from `karat run` first (rule 9).

**The bug worth remembering printed the right thing.** The first version wrote the rendering and then
fell through to the object path, handing the block to `__wstr` as if it were a string object: every
byte of `P { x: 7 }` was correct and the process died with `0xC0000005` afterwards. What found it was
`objdump -d` on a three-line fixture — after the last `call __wstr` the code went on into
`mov [rbp-16], rax` with `rax` holding the byte count.

Measured: `bootstrap/karatn` is 11,317 lines / 266 functions / 130 goals; stage 0 is 624,128 B (266
fns, 619,177 B of x86-64, 127 strings) through `karat native`; the fixpoint is 751,616 B from the
pipe, an argument, the compiler's own `write_bytes` and the C route (`karatn-c.exe` 675,995 B);
`karatc` writes 388,098 B of C for `karatn` and is 278,528 B as machine code; gate 9 is **124/124**;
`bootstrap/selfhost.ps1` the C fixpoint at 149,493 B and 4/4; `bootstrap/ladder.ps1` 7/7;
`bootstrap/subset.ps1` 8/8 + 4 refused; `tests/agree.ps1` 19 checks; `bootstrap/gui.ps1` 14/14;
`tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons / 0 failures; `check` exits 0 over 20 crates
/ 22 files / 589 functions / 352 goals; `diff`/`shape`/`census` 58 files / 138,679 tokens / 991 items
/ 634 functions / 12,722 statements / 0 mismatches.
## v0.67 — `karatn` reaches `compute` and `accel`: the accelerator builtins, with no threads and no loader

Gate 9 is **121/121** with two rows that did not exist: `examples/compute` — `vendor/math` plus a
fixed-point Mandelbrot — and `examples/accel` are now compiled by the compiler this repository
writes in Karat, into an image with no C anywhere, and they print what `karat run` prints.
`compute`'s eight lines are byte for byte; `accel`'s agree on the one number the crate is about,
with the `device` line masked on the row and the reason written there.

Four names, and `12 § 9` asks all of them for one integer. `cores()` is
`GetActiveProcessorCount(ALL_PROCESSOR_GROUPS)` — the tenth kernel32 import, `ILT_SIZE` 80 → 96 and
`HN_SIZE` 132 → 158 — because a number a program prints about the machine should be the machine's
answer. `par_run(lo, hi, n, work)` and `gpu_run(...)` lower to the *same* loop: `work` over each of
the `n` pieces of `[lo, hi)`, added up, split by `chunk_bounds`'s own expression — the one-operand
`imul` gives the 128-bit product and `idiv` divides that pair, so a span near `2^63` times `n`
cannot wrap into a different number. The fourth argument stays a name: the emitter resolves it with
`fn_find` and emits `call rel32`, because a language with no function values cannot pass one.

**The deviation is stated.** The pieces run one after another: an image has no `CreateThread`
runtime and no `dlopen`. The sum does not depend on whether the pieces ran at once — `12 § 9`
requires the decomposition to belong to the program and not to the machine — so `seq`, `par` and
`gpu` are the same integer here too, and `accel`'s `agree` line still passes. `gpu_device()` answers
`none (karatn)`, the truth about this engine, where the evaluator answers `none (interpreter)` and a
`karat build` binary names the GPU it found.

**One defect, of a species this project has met before.** `println!("device   {}",
gpu_device())` printed `123404416` — the address of the string object — because `{}` decides between
bytes and numbers by scanning the piece and the scan did not know `gpu_device`. It knows it now
(`operand_is_str`); this is R57-01 again, one missing name turning a string into a pointer with no
diagnostic at all.

Measured: `karatn` is 11,194 lines / 262 functions / 129 goals; stage 0 is 617,984 B through
`karat native`; the fixpoint is 744,960 B from the pipe, an argument, the compiler's own
`write_bytes` and the C route (`karatn-c.exe` 671,724 B); `karatc` writes 383,623 B of C for
`karatn`; `check` exits 0 over 20 crates / 22 files / 585 functions / 351 goals (582 and 350 until the
three functions and the goal above landed).

## v0.66 — `karatc` reaches `compute` and `accel`: the table of crates only the `c` backend builds is empty

Gate 13 is **8/8 with nothing left over**: the two accelerator crates were the last rows of its
`$built` table, both refused for one reason — `karatc` lowered neither `par_run` nor `gpu_run` — and
both are now compiled by `bootstrap/karatc`, linked once by `gcc -std=c11 -O2`, and run beside
`karat run`. `compute` prints the same eight lines from both engines **with no mask at all**; `accel`
prints the same nine, with `device` masked on the row and its reason written there. Four crates stay
refused by name (`12 § 8.47`).

Three calls and one type did it. `cores()` → `krt_cores()`, `par_run(lo, hi, n, work)` →
`krt_par_run(lo, hi, n, fx_<file>work)`, `gpu_run(lo, hi, n, work)` → `krt_gpu_run(lo, hi, n, "",
fx_<file>work)`, `gpu_device()` → `krt_gpu_device()`, and `ty_of` gained `par_run | gpu_run ->
TY_I64` so the sum prints as the integer it is. The fourth argument of a call is the chain's head
(`emit_list` prints `nd_b` first and the head last), so `nth_arg(N, head, i)` walks down to element
`i`, and `emit_fn_ref` writes the callee name the way a direct call does.

**The kernel is the one named deviation.** `gpu_run` hands the runtime an empty program:
`krt_gpu_run` tries `krt_ocl_start("")`, finds nothing, and falls back to `krt_par_run` — the
behaviour `12 § 9` already documents for a machine with no device, and the reason `KARAT_OCL_LOG=1`
exists. The answer is the same number over every core, which is what `accel`'s last line has always
demanded (`agree    one answer, three engines`). Translating a Karat kernel to OpenCL at token level
is what `karatc` does not do, and the refusal is deliberate: without a type for a `let` it would
emit a comparison that compiles and returns a different number — the one failure this project cannot
recover from. The device path stays in `karat build`.

Gate 13's summary line learned the same lesson: with `$built` empty, `0/0 built by the c backend`
reads like a check that did not run, so the clause is printed only while the table has a row in it.

Measured: `karatc` writes 13,661 B of C for `compute` (`vendor/math` + main) and 10,319 B for
`accel`; `check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates / 22 files / 582
functions / 350 goals; `karatc` is 4,293 lines / 129 functions / 75 goals; `karatc.exe` 411,118 B on
the C route.
## v0.65 — the compiler reaches `raytracer`, and an image learns to spell a brace

Gate 13 is **6/6**: `examples/raytracer` — `vendor/math` plus a 240 × 135 picture — is now compiled by
`bootstrap/karatc`, linked once by `cc`, and writes the same 379,621 B of P3 to stdout that
`karat run` writes, byte for byte. Two crates are still built only by the Rust `c` backend (`compute`,
`accel`, both waiting on `par_run`/`gpu_run`) and four are still refused by name.

The crate needed a closure and an array. `let mut img = [];` is typed `[i64]` because a literal with
no elements needs some type, so `let v = img[k]; v.x` emitted `(v).x` and gcc refused it: `learn()`
refines the nearest binding in place when the first `push` says what the element is. And
`|canvas: &mut Canvas| { … }` reading `img`, `w`, `canvas_h` from the frame it is written in was three
undeclared names inside `krt_draw_1`, because C has no closures and `krt_app_on_draw` takes a function
pointer with no context. A file-scope `union krt_cap_u` names every type a capture can have, one
`static krt_cap_u krt_cap_<closure>_<k>` per possible capture follows it, the call site becomes a
comma expression that fills the slots, and the body opens with one local copy per slot. A capture the
body *writes* writes the copy and not the slot, and a captured reference is refused by name — both
written down rather than discovered (`12 § 8.45`).

Gate 11 then found the second bug in the same delivery, which is what a self-hosting gate is for:
`karatc`'s own source writes `print!(" }} krt_cap_u;")`, the C route turned the pair into `}` and the
direct route into `}}`, so `gui-demo`'s C came out 12,593 B from one build of the compiler and
12,592 B from the other. The escape belongs to `karat run` (`{{` and `}}` are one brace each) and the
image never learned it: its reader met `{{`, noted "text, not a slot", skipped both bytes and copied
the pair. The piece for an escaped brace is the first byte of the pair now, one branch for both
doublings, and `bootstrap/karatn/examples/braces.krt` is the fixture that prints `a{b}c`, `{7}`,
`{}`, `x } y {lit}` and `{{7}}` identically from stage 0, stage 1, stage 2 and the interpreter
(`12 § 8.46`).

`karatc` writes 20,678 B of C for `raytracer` and 146,998 B for itself; `karatn`'s fixpoint is
729,088 B, byte for byte from the pipe, from an argument, from the compiler's own file write and from
the C route; `bootstrap/ladder.ps1` is 7/7, `bootstrap/gui.ps1` 14/14, `tests/agree.ps1` 19 checks /
0 failures, `tests/native.ps1` 24 fixtures, `tests/bench.ps1` inside every ceiling.

## v0.64 — the C backend reaches `physics` and `http-demo`

Gate 13 stops saying 3/3. `examples/physics` (three files, 6,326 RK4 steps) and `examples/http-demo`
(two files, 33 lines of request table) are now compiled by `bootstrap/karatc`, linked once by `cc`,
and print what `karat run` prints — `max |dE/E| 1.46e-13` included. Five crates in the subset, three
still built only by the Rust `c` backend, four refused by name.

The first defect was an encoding collision: `[Body]` is `TY_ARR + TY_STRUCT` = 3000 + id and `TY_REF`
was 3000, so an array of structs was read as a reference and `positions(bodies: [Body])` was declared
`krt_str* bodies`. `TY_REF` is 100000, `&[T]` prints as the array itself, and the three lowerings
that followed are `push` (width from the pushed value), a receiver whose tag carries its file prefix
plus `self: &Self`, and `&expr` of a temporary as `&(T[1]){expr}[0]` — the brace form is refused by
gcc for a struct. `min`/`max`/`pow`/`contains`/`starts_with` are inlined the way `cgen.rs` inlines
them, and `abs` on an `f64` is `fabs`, which is why the drift column reads `1.46e-13` and not `0`
(`12 § 8.44`, Pass 88).

`karatc` writes 137,796 B of C for itself now (was 134,455) and still 375,957 B for `karatn`, so the
C route and the direct route remain byte-identical: `tests/agree.ps1` 19 checks / 0 failures,
`bootstrap/karatn.ps1` 116/116. One gate rule changed with the delivery and is written down: two
refusals agree when both exit 65 and both say why, because the two engines are two front ends and do
not share a vocabulary — one engine accepting what the other refuses is still a failure.
## v0.63 — the second generation

The gate proved one compiler agrees with itself; it did not prove the chain closes across two
builds. Section 8b: the C that `karatc` — itself built by `karatn`, no C compiler anywhere in that
build — wrote for `karatn` is compiled once by `cc`, and the `karatn` that comes out must write the
same **728,064 B** image stage 0 writes. It does (`karatn: 116/116`).

Two things this row measured rather than assumed. The intermediate compiler's tables were sized by
reading a 259-function file, so this is the only gate row that runs the enlarged `karatc` layout and
then uses what came out of it; a table one function short of its largest input fails here and not at
`karatc`'s own 117 (`12 § 8.43`). And the second generation is **156 s** on this box against stage 0's
two, because `karatc` writes the checked arithmetic and the `krt_at` calls `karatn` proves away —
`CompileToPath` grew a limit parameter for it rather than the gate growing a lie. Same source, slower
compiler, same bytes.
## v0.62 — the largest source in the gate

`bootstrap/karatn.ps1` compared the C the karatn-built `karatc` writes on a 2 KB fixture and on
`karatc`'s own 134,455-byte source, but not on `karatn`: the 259-function, 375,957-byte input whose
function table overflow produced the v0.61 `index 6400 is out of bounds for length 6400`. A table
sized from the largest file read is exactly the bug those two smaller inputs cannot see, so the gate
now emits `karatn`'s source with both compilers and requires byte-identical C. The first run of the
new row failed for a test-only reason — the row reused `$p`, which the cc-fixpoint check after it
also reads, so the fixpoint compiled 375,957 bytes where it expected 134,455; the two outputs now use
separate names. `karatn: 115/115`. No compiler source changed.

## v0.61 — `bodies[i].p`, `{}` on a double, and the two crates it lets the direct backend compile

`examples/physics` reads a field of an array element — `bodies[j].p.x`, `out.push(bodies[i].p)` —
and `karatn` answered `check 63`, "that is not a struct", because an array carried no idea what its
elements were. `examples/http-demo` needs the same read after `split`: `parts[0].trim().to_lower()`.
Both crates compile with no C in the build now, and both print the interpreter's bytes.

- `KIND_ARR_SD = 1000 + sd`: an array whose elements are struct `sd`. Four producers — a declared
  parameter `[Body]`, a literal `[Body { … }]`, a call whose return type is `[Body]`
  (`figure_eight()`), and an element that is a call or an associated form (`V::assoc(..)`).
  `expr_prim0` hands the element id to `expr_member` when a `.` follows the `]`; `expr_member`'s
  field branch peeks for the dot instead of recursing unconditionally, which is what turned
  `bs[0].p` at a line end into `check 63`.
- `{}` on an `f64` was `check 25`. `LBL_F2SH` (164–171) prints the shortest decimal that reads back
  as the same eight bytes — a round trip, not a digit count — and appends `.0` when the value is
  integral below `1e15`, because that is what `fmt_float` in `interp.rs` prints: `1.0`, not `1`.
- Two bugs under it, both found by fixtures rather than by reading: `LBL_F2S`'s digit buffer was
  `[rsp + 168]`, one word below the *bits* slot, so sixteen digits ran over slots 16 and 24 and
  `2.718281828459045` printed `.281828459045` (`to_fixed(15)` had been wrong since it was written);
  and `LBL_F2SH_DONE` took id 172, which `LBL_TRIM` already had, so the first `.0` crashed on `0.5`.
- `bootstrap/karatn.ps1` compiles `examples/physics` (three files, 100 RK4 steps) and
  `examples/http-demo` (two files) and compares them with `karat run`, wall-clock numbers aside:
  **114/114**. `arrstruct.krt` pins `{}` on `1.0 / 0.0 / 100.0`.
- `bootstrap/karatc`'s function table was 1,280 words at five words a function and `karatn` now
  declares 259 functions, so the table ran into the const table: `karatc` stopped at
  `index 6400 is out of bounds for length 6400`, the end of `S`. The layout is `SYM 16 / SF 8208 /
  FD 8720 / FN 10768 / CN 16912 / FT 18960 / CLS 18976 / NS 20512` and `karatc` writes 375,957 B of
  C for `karatn` again.
- Numbers: stage 0 (Rust-direct) 604,672 B; the fixpoint 728,064 B; the C route 664,975 B; `karatc`
  as machine code 252,416 B and the same 375,957 B of C out of it; the C fixpoint 134,455 B
  (FNV-1a `A88F0B7B05407547`). `check` 20 crates / 22 files / 0 error 0 warning; diff 65 files /
  133,343 tokens; shape 976 items; census 625 fn / 12,248 statements — 0 mismatch. `tests/native.ps1`
  24/24, `tests/proofs.ps1 -Fuzz 30` 10 crates / 112 comparisons / 0 failures, `tests/agree.ps1` 19
  checks / 0 failures (6 crates inside `karatc`'s subset), `bootstrap/ladder.ps1` 7/7,
  `bootstrap/subset.ps1` 3/3 + 5/5 with 4 refused by name, `bootstrap/selfhost.ps1` 4/4, `tests/run.ps1`
  6/6. Docs `12 § 8.43`, Pass 85.

## v0.60 — `push`, and the capacity word it needed

`examples/physics` grows an array of struct addresses while the loop runs, and `.push` fell
through `rt_method_kind` as `check 63`, "that is not a struct". Both full engines already accept
it — `karat run` and the `c` backend — so by the alias stance in `12 § 8.7` the direct backend
was the one out of step, not the language.

- An array object is `[capacity][length][elements]` now, and the pointer every reader holds is the
  **length** word, so `len`, `a[i]`, `a[i] = v` and a `for` over the array kept their encodings
  byte for byte. `zeros(n)` and `[...]` allocate one word more and write the capacity.
- `LBL_PUSH` (160–163) takes the array in `rcx` and the value in `rdx`, writes in place when
  `length < capacity`, and otherwise grows to `cap*2 + 4`, allocates a fresh zeroed buffer, copies
  the old elements and appends. Nothing is freed: the arena is a bump allocator, the same stance
  every string this compiler builds already takes.
- `push` is the only method whose receiver changes identity, so `rt_method` handles it at the emit
  site: it stores the pointer `LBL_PUSH` answers back into the receiver's slot and leaves `0` in
  `rax`, because `push` answers unit in both full engines. Every other method still goes through
  `rt_method_kind` unchanged.
- One bug, and it is the shape of every hand-written encoding here: the copy loop loaded the old
  element with modrm `0x44` (`mov rax, …`) while the next instruction stored `rdx`. The fixture
  printed `0 1 2 3 104 105` — the *indices* — because the element slot received the loop counter.
  `objdump -d -M intel` on the emitted image found the `mov [rbp-0x30],rdx` beside it; one byte,
  `0x44` → `0x54`, and the source reading was right six ways while the machine code was not.
- New `bootstrap/karatn/examples/push.krt`: one hundred `i*i` pushes from an empty array (five
  doublings), `len`, three reads across the doublings, then two string pushes and `.join("-")`.
  Expected output taken from `karat run` first: `100 / 0 / 2500 / 9801 / ka-rat / 2`.
- `bootstrap/karatn.ps1` **106/106**, the fixpoint **654,336 B** byte for byte from the pipe, from
  a filename argument, from the compiler's own `write_bytes`, from the compiler built from that
  image, and from the C route (`karatn-c.exe` 626,463 B); Rust-direct stage 0 **545,280 B** (249 fn
  / 116 goals, 9,979 lines); `bootstrap/ladder.ps1` 7/7 (`karatc` as machine code 250,880 B, and the
  same 338,673 B of C out of it); `bootstrap/selfhost.ps1` the C fixpoint at 134,450 B and 4/4;
  `tests/agree.ps1` 19 checks / 0 failures; `tests/native.ps1` 24/24 over 319,488 B; `tests/run.ps1`
  6/6.
- `check` 20 crates / 22 files / 560 fn / 325 goals; diff 63 files / 125,176 tokens; shape 923
  items / 1 skipped form; census 610 fn / 11,452 statements — all 0 mismatch. Docs `12 § 8.42`,
  Pass 84.
## v0.59 — array-of-struct annotations parse in signatures

`physics` writes `fn positions(bodies: [Body]) -> [Vec3]`, and the return type was one identifier
scan that stopped at `[`, so the body brace failed as `check 83`. `type_end`/`group_end` now skip a
whole annotation — references, outer `[T]`/`(T,…)` groups, `::` paths and balanced `<…>` generics —
at all three signature sites. This is the grammar boundary only; struct-element indexing and
`push` are the next row.

- New `bootstrap/karatn/examples/arrtype.krt`: an identity fn over `[Body]`, `len` of its result,
  `0` from both engines. `karatn.ps1` **103/103**, fixpoint **641,024 B** from the pipe, argument,
  self-write and C route; Rust-direct stage 0 **535,040 B** (248 fn / 116 goals, 9,831 lines).
- `check` 20 crates / 559 fn / 325 goals; diff 62 files / 123,778 tokens; shape 917; census
  608 fn / 11,310 statements, all 0 mismatch. Docs `12 § 8.41`, Pass 83.
## v0.58 — named `f64` constants, and a negative immediate decoded as unsigned

`examples/physics` opens with `const G: f64 = 1.0;`, and a float constant was the one const shape
the table could not hold. It has its own region now, and the negative case in the fixture found a
codegen bug no positive constant could.

- `S_FCONST` is three words a row — packed name, decimal mantissa, fractional digits — with
  `S_NFCONST = 27` and `S_CAP` moved from 147008 to 147392. `parse_const` reads an optional sign,
  the integer run and the fractional run; a read emits `emit_f64_const`, and `is_f64_at` answers
  for the name so `{:.2}` and float arithmetic take the double path. Exponent notation stays a named
  `check 93` (`12 § 8.40`).
- `mov64` split its immediate with `/`, which truncates toward zero: `-25` became high word `0`,
  low word `0xFFFFFFE7`, and zero-extended to `4294967271`. It extracts with `& 0xFFFFFFFF` and an
  arithmetic `>> 32` now, as `mov_imm` already did. Non-negative encodings are unchanged.
- `bootstrap/karatn/examples/fconst.krt` pins six lines taken from `karat run`; `karatn.ps1` reports
  **100/100**, the fixpoint is byte for byte at **638,464 B**, and `karat check bootstrap/karatn
  --deny-warnings` reports 246 functions / 113 goals. `physics` advances to its next wall: the
  `[Body]` / `[Vec3]` array-of-struct type in a signature (`check 83`) and `bodies[i].m`.
## v0.57 — `str.parse()`, and the printer that called a number a string

`examples/accel` and `examples/compute` take their sizes from the command line, so the first thing
each does is `arg(1).parse()` — and that method was the wall behind `vendor/math`. It is lowered now,
and the accident it exposed is worth more than the method: `"42".parse()` printed one Unicode
character from `karat run` and died with `0xC0000005` from an image, because the *piece* begins with
a string literal and `expr_is_str` believed the literal.

- `LBL_PARSE` (labels 154–159): leading spaces, one optional `-`, then digits until a byte that is
  not one. That is `str::trim().parse::<i64>()` for every argument this compiler is handed;
  `parse(10)` (a radix) and a `0x` prefix are refused by name rather than guessed.
- `rt_is_num` is the same scan `rt_is_str` already does, with one name in it, and `expr_is_str` asks
  it first: a method's answer is not its receiver's kind. Without it the slot printed an `i64` as an
  object — `[7 + 8]` — and the image died on the first `println!` of a program the interpreter ran.
- The accelerator builtins (`gpu_run`, `par_run`, `cores`) are refused **by name** at the call site,
  like `ui`: `karatn: the accelerator builtins are not in this compiler's subset`. `accel` and
  `compute` used to stop at `cannot parse near byte 9408 (check 21)`, which names nothing.
- `bootstrap/karatn/examples/parse.krt` pins it — a literal, a `let`, a sign, spaces on both sides, a
  division of the answer, and `.to_string().parse()` — with the expectation taken from `karat run`
  first. `bootstrap/karatn.ps1` reports **97/97** (94 before), the fixpoint is **634,368 B**, and
  `karat check examples vendor bootstrap --deny-warnings` exits 0 over 20 crates.

## v0.56 — `vendor/math` compiles: an attribute, a contract, a chained call, five float builtins

The library every example imports — `Vec3`, `Ray`, `Rng`, `clamp`, `gamma` — is inside the direct
backend's subset. `karatn vendor/math/src/lib.krt examples/index/src/main.krt out.exe` compiles a
two-file unit and prints `index`'s four lines, and `examples/accel`'s first refusal moved out of
`vendor/math` and into its own `.parse()`.

- `#![no_std]` is skipped by `skip_attr`, which counts the bracket. The first attempt used
  `skip_block`, which looks for the first `{` and therefore skipped the `struct Vec3` behind the
  attribute — a one-line bug that cost a build to see (`12 § 8.38`).
- `scan_method` now skips `-> T` and then each `req`/`ens` clause before `skip_block`. Without it a
  contract-bearing method ended the `impl` at the clause's closing brace, so **every method written
  after `Vec3::scale` was missing from the method table** and the failure surfaced one method later
  as `check 64`, "no such method", on `length`'s `self.dot(self)`.
- A call that answers a struct may be followed by `.`: `a.sub(b).length()` — the postfix loop only
  knew how to continue a name, which is why `vendor/math`'s one-line `dist` was `check 63`.
- Five float builtins, each lowered to what the machine has: `sqrt` (`sqrtsd`), `abs` (`shl`/`shr`
  on the sign bit for a double, `sar`/`xor`/`sub` for an integer), `min`/`max` (`minsd`/`maxsd`,
  `cmp`+`cmov` on integers), and `pow` — x87 `fyl2x`, `frndint`, `f2xm1`, `fscale` in the sixteen
  bytes an expression borrows below `rsp`. `pow` is the one named deviation: the x87 unit and libm's
  `powf` can differ in the last bit, so a double printed to seventeen places may disagree between
  the engine and an image.
- `is_f64_at` learned the same five names, because the *printer* asks it: `sqrt(16.0)` used to print
  `92233720368547758.08` — the bits of `4.0` read as an integer.
- `bootstrap/karatn/examples/math-shapes.krt` pins all of it in one file; the gate reports **94/94**
  (91 before), `tests/native.ps1` 24/24, `tests/proofs.ps1 -Fuzz 30` 112 comparisons, `tests/agree`
  19 checks, `bootstrap/ladder.ps1` 7/7, and `karat check examples vendor bootstrap --deny-warnings`
  exits 0 over 20 crates.

## v0.55 — a number array prints, and a `bytes` says how many

`{}` on a number array was the last refusal in this compiler's own list, and v0.54 made the other
two renderings work. It prints now, `[e0, e1, …]`, byte for byte what `karat run` prints — and so
does `{}` on a `bytes`, which is `[N bytes]` and not the N zeros it holds.

- `__anum` (labels 142–150): `__astr` with eight-byte elements. Both passes go through `__i2s` —
  the first to learn each decimal's length, the second to copy it — so a five-element array converts
  ten times and drops five. One arena; a dropped object costs the bytes it took.
- `KIND_BYTES`, the sixth kind, recorded by `bytes_is_buf`: `zeros(n)` and `bytes(n)` are the same
  buffer shape and print differently, so the word beside the name has to say which it is.
  `__bshow` (labels 151–153) writes `[`, the count through `__i2s`, then ` bytes]` as seven
  immediates — a routine has no source text to intern a literal from.
- The three array kinds are asked of the **expression**, not only of the slot. `whole_arr_kind`
  answers for a bare name, so `println!("{}", zeros(3))` fell through to the number printer and
  printed `123076608`: an address in the shape of a number, exit 0.
- `{}` on a whole **struct** value is refused by name: `check 100`, exit 65, no image.
  `karat run` writes `P { x: 1, y: 2 }`; here a struct is a block of one-word fields with no names
  in the image, so `p.x` prints and `p` does not — and the address of the block is not an answer.

Three bugs, two of which printed a wrong answer rather than dying:

- `__bshow` filled the object from position zero, so the digits overwrote the `[` and the line came
  out `123011072 bytes]`. Wrong by one byte is the kind of wrong that reads like a formatting quirk.
- `__i2s` reads its argument in `rcx`; `__bshow` left the count in `rax` and the buffer in `rcx`, so
  the count that printed was the buffer's address in decimal. `__anum` got away with the same call
  only because it had the element in both registers.
- Label 151 was already `LBL_BYTES`, the `bytes(n)` constructor. Two `mark` calls for one number
  meant the call went to the constructor and printed a buffer's contents as its own count. The fix
  is a name — `LBL_BSHOW` — and the reason the label space has a list.

The gate moved with the code: `examples/arrays-num.krt` was the refusal row and is a byte-for-byte
row now (six lines), and `examples/struct-print.krt` is the refusal row that has a number on it.
`bootstrap/karatn.ps1` reports **91/91**; `diff`/`shape`/`census` report 58 files / 118,681 tokens /
891 items / 590 functions / 10,809 statements / 0 mismatches; `ladder.ps1` **7/7**. `12 § 8.37` is
the section.

## v0.54 — cli-demo compiles with no C

The crate this line of work existed for compiles with no C anywhere and prints the interpreter's 36
lines. `karatn vendor/cli/src/lib.krt examples/cli-demo/src/main.krt cli-demo.exe` writes the image
itself; once the wall-clock columns are masked, every line is `karat run examples/cli-demo`'s line.

Six shapes and one builtin got it there, all of them rows that were named in `12 § 8.34`:

- `..=`: a closed range. `stmt_for` asks for the `=` after the `..` and breaks on `CC_G` instead of
  `CC_GE`. The first version used `CC_L` and the loop body never ran — `jl` is the opposite question.
- `match` as a value (`expr_match`): the scrutinee is evaluated once into a slot of the current
  depth, one compare-and-branch per arm, `_` for the arm with no compare, each `=> { … }` a body
  whose last expression is the value. Named bindings, ranges, enums and tuple patterns are refused
  by name (`check 96`, `check 97`).
- A `str` constant: `S_TCONST`/`S_NTCONST`, folded to the object a literal there would have built.
  Found by text, not by offset — the offset version never found `const RULE: str` and said `check 21`.
- `__pad` (110), `__b2s` (119), `__join` (122): three runtime routines emitted as assembly, for the
  reason v0.53 gives — a prelude in Karat would move every diagnostic byte offset in the file.
- `now_ms()`: `GetTickCount64`, the ninth import. `ILT_SIZE` 72 → 80, `HN_SIZE` 114 → 132.
- `300 as u8` is 44 now, not 300.

Three bugs, each printing a wrong answer that looked like a right one:

- `print_slot` tried "is a boolean" before "is a string", so `b.to_string()` — a string object even
  though `b` is a boolean — was handed to the word printer, and every `false` printed `true`. The
  whole `is_prime(n)` column of cli-demo's table was `true`.
- `as` recorded a width and emitted nothing. It narrows: `and eax, 0xff` (zero-extending into `rax`
  by itself) for the unsigned widths, `movsx`/`movsxd` for the signed ones, after the `f64`
  conversion when there is one.
- `(1 > 2).to_string()` printed 0: `cmp_is_bool` looks for a comparison at bracket depth zero and the
  outer bracket hides it, so the receiver was read as a number.

A `[str]` is a kind now, not a buffer that happens to hold addresses. `KIND_ARRSTR = 5` is recorded by
`stmt_let` when the initializer is a literal whose first element is a string (`str_arr_is_lit`),
`operand_is_str` answers for `names[i]` when the slot carries it, and `.join` accepts it beside
`KIND_ARR`. `names[0]` prints `a` instead of `5368721448`. `{}` on the array itself is the
interpreter's rendering — `[a, bc, ]` — through `__astr` (labels 133–141), the fourth routine emitted
as assembly: two passes, one allocation, the length word written before the first element byte.
`{}` on a **number** array is refused by name (`check 99`, exit 65, no image,
`examples/arrays-num.krt`), because `__i2s` per element and `, ` between them is a composition this
compiler does not have yet and one address is not an answer.

Two bugs came with it, and the second is the interesting one: `mov rax, [rcx]` was emitted with ModRM
`0x00` (`[rax]`), which faulted; then the routine was called before the stream handle was read, and
`__astr` writes `rdx` on its way through, so both lines printed blank — `WriteFile` was handed what
the routine left there. Object first, handle second.

Measured after all of it: `check` over 20 crates / 22 files / 549 functions / 316 goals, 0 errors;
`karat native bootstrap/karatn` 473,088 B; that compiler writes a 564,736-byte image from its own
8,800-line source; `karatn` builds `karatc` as a 249,344-byte image with no C, and the C that
`karatc` writes for its own source is 134,450 B either way; `bootstrap/karatn.ps1` 88/88;
`diff`/`shape`/`census` 57 files / 115,298 tokens / 872 items / 585 functions / 10,475 statements,
0 mismatches.

`HN_SIZE` 130 — one byte short of `GetTickCount64` and its NUL — made every image die at startup
with `0xC0000139`, `STATUS_ENTRYPOINT_NOT_FOUND`. A table sized by hand is a table whose last byte is
checked by running it.

`bootstrap/karatn/examples/slots.krt` is the new fixture: nine lines covering all of it, expectation
taken from `karat run` first. `bootstrap/karatn.ps1` check 15 compiles cli-demo's two-file unit with
stage 0 and diffs 36 lines, because a count of constructs is a claim and a diff is a measurement.
## v0.53 — four methods, and where a digit may live

`vendor/cli` is a table formatter, and a table is written as `.to_string()`, `.repeat(n)` and
`.to_fixed(n)`. `karatn` refused all three, so it refused `examples/cli-demo`. Three of them are
lowered now, `.to_string()` on a string being the identity.

- `rt_method` / `rt_method_kind` / `rt_arg_call`: one dispatch for a slot receiver and a literal
  receiver — `2.5.to_fixed(3)` has no slot, so its kind comes from the first byte of the piece.
- `__i2s`: divide by ten, write the digits back to front, `i64::MIN` included (the division is
  unsigned, so `9223372036854775808` survives).
- `rt_is_str`: `{}` now knows that a method answers a string, which is what stopped
  `println!("{}", 2.5.to_fixed(3))` from being refused as `{}` on a double.
- The runtime's labels take 20–39 and 100–109; a program's own labels start at 200, so two names
  can never share a number.

The first `__i2s` wrote its twelve bytes of digits into its own stack frame and every image printed
`[` followed by two NULs and `]`: correct where written, zero where read. The digits live in the
object being returned now. A routine that writes to the stack and then calls the allocator is
relying on something this backend cannot check, so it does not.

`bootstrap/karatn/examples/methods.krt` is thirteen lines — zero, a positive, `i64::MIN`, a negative,
a three-character repeat, an empty one, three doubles at three precisions, and receivers reached
through a function, a `let` and a `mut`. Stage 0, stage 1, stage 2 and the interpreter print the same
thirteen lines. Still refused by name: `.join(sep)` and a `[str]` literal, which is what the rest of
`vendor/cli` wants (`12 § 8.34`).

`bootstrap/karatn.ps1` reports 81/81; stage 0 is 412,672 B, the fixpoint 488,448 B, the C route
526,321 B. `main.krt` is 7,843 lines, 229 functions. The other eleven gates are green.

## v0.52 — "greater" is not "different"

`0.0 > 0.5` printed `true`. `>` passed the integer `setg` to the double path, and `ucomisd` leaves
`sf` and `of` clear, so `setg` degenerated into "not equal" — and `<` (`setl`) into "never". A
comparison is the one place where a wrong answer is not a wrong number but a wrong branch, and this
one had been wrong since doubles arrived.

- The four relational operators translate into what `ucomisd` actually sets: `>` is `seta`, `>=` is
  `setae`, `<` is `setb`, `<=` is `setbe`.
- `<` and `<=` are `and`ed with `setnp`, so an unordered pair answers `false` for all four.
- Found from a fixed-point formatter written in Karat: `2.5` with three places came out `2.501`
  because round-half-even asked `r > 0.5` and was told `true`.

`bootstrap/karatn/examples/f64cmp.krt` prints all six operators for two pairs, through a function and
through two `if` branches. `bootstrap/karatn.ps1` reports 78/78; stage 0 is 380,416 B, the fixpoint
446,976 B, the C route 500,207 B. The other eleven gates are green.
## v0.51 — a cast in brackets is still a double

`let q = (n as f64);` stored the right eight bytes and recorded the wrong kind. `{:.3}` therefore took
the integer path, converted the bits of `100.0` and printed `9223372036854775.808` — no refusal, no
crash, fourteen orders of magnitude.

`f64_scan` walks a `let`'s initializer at bracket depth zero, so a leading `(` raised the depth before
the first primary was seen and every byte of the group went unasked. `tail_cast_f64` now recognises a
cast at the end of a group, and `f64_scan` treats a group as one primary whose type is the answer
inside it — while a call's parentheses are still a call's, because `f(2.5, 3)` is a double only if `f`
answers one.

`bootstrap/karatn/examples/parencast.krt` holds the case; stage 0, stage 1 and the interpreter print
`100.000 / 2400.000 / 10.000 0.000 / 1.500`. `bootstrap/karatn.ps1` reports **75/75**.
## v0.50 — `if` is a value, and a cast belongs to its operand

Three refusals that were one shape: a name standing where a value or a type was expected.

`if` now answers. `fn mean(&self) -> f64 { if c == 0 { 0.0 } else { self.sum as f64 / c as f64 } }`
is how a function says "one of these", and this compiler had `if` only as a statement. The value form
is the statement's three labels: each branch is a block, and this backend already leaves a block's
last expression in `rax`. The one thing a value needs that a statement does not is an answer for the
arm that has none — `0`, which is what an `if` without `else` has always been worth here.

A cast belongs to the operand it follows. `self.sum / self.count as f64` printed `0.000` where the
interpreter printed `2.500`, because `is_f64_at` asked about the *member* `self.count` and never saw
the `as f64` after it. `member_chain_end` and `paren_end` now find the end of an operand —
`.name`, `.name(args)`, `f(x)`, `(a + b)` — so the cast is asked for in the right place.

`self.count += 1;` was `check 20`: `field_store_at` knew `v.x = e` and not `v.x op= e`, so `+` was
read as addition and `= 1` as its right operand. It is a read-modify-write now, the shape
`a[i] op= v` already had.

And the two kind questions look inside an `if`: `let m = if n > 5 { 1 } else { 2 };` printed `true`
because the `>` in the condition was taken for the value.

`bootstrap/karatn/examples/ifcast.krt` is the fixture — `if` in return position, in an `else if`
chain, as the right side of `+=`, and as a `let` value, plus a struct whose `add` compounds two
fields and whose `mean` casts them. Stage 0, stage 1 and the interpreter print the same six lines.
`bootstrap/karatn.ps1` reports **72/72**. Still refused on this path, by name: `str.repeat`,
`i64.to_string`, `f64.to_fixed`, `arr.join` — the four runtime methods `examples/cli-demo` and
`vendor/cli` are written in.

One bug came from the release itself, and it is the best argument for the gate that compiles the
compiler with the compiler: `deq` answers about a prefix, so `deq(src, p, "if")` said yes to
`if_branch_open`, and stage 0 refused its own source at `check 21` — at a call site where nothing
looked like a keyword. `kw_at` asks for the word boundary; `kw` was right all along, it was the five
callers that had never been asked to spell a name beginning with `if`.

## v0.49 — a range is a counter and a bound, and the bound has no name

`for i in 0..len(xs)` is the loop every crate in this repository is written in, so a compiler that
could not lower it could not lower a crate. It is four instructions: jump to the test, increment at
the bottom, compare `i` with `hi` and leave when `i >= hi`. `lo` and `hi` are each evaluated once,
before the first test; `continue` goes to the increment so it still counts, `break` goes past the
test, through the same `loop_push` the `while` loop already used.

The bound needed a slot and must not need a name. Registering it under the loop variable's own text
range looked free — `sym_find` returns the first match, and the counter is declared first — but
`sym_find` answers the **last** declaration of a name, so the body's `i` read the bound: the loop
printed `4 4 4 4` where the interpreter printed `0 1 2 3`, walked one element past the end, and the
trap it raised (`index 4 is out of bounds for length 4`) named a fault in the comparison that was not
there. `slot_new` allocates a slot whose name range is `(0, 0)`; a name has at least one byte, so no
identifier can match it.

`examples/index` also carries `req`/`ens` blocks, and this backend proves nothing (`12 § 8`), so a
`{…}` that follows `req` or `ens` is stepped over — in the function parser and in the pass that finds
function bodies, where its `{` had been taken for the body's.

Measured: `bootstrap/karatn.ps1` 69/69. `examples/index` — contracts, three array reads, `for i in
0..len(xs)` — now compiles with no C anywhere and prints the interpreter's four lines
(`by_constant 90 / by_loop 36 / by_argument 12 / total 138`), from stage 0 and from stage 1; it is the
first crate under `examples/` that this compiler compiles. `bootstrap/karatn/examples/for.krt` adds
the five cases (`sum 6 / walk 10 / nested 6 / break 3 / empty 0`) to the fixtures. `karatn` is 6,974
lines / 216 functions; stage 0 is 364,544 B of image, the fixpoint is 429,056 B (493,771 B through
the C route).

## v0.48 — an array literal is one allocation, so its count is read first

`[10, 20, 30]` is the shape `zeros(n)` already built — `[i64 n][e0][e1][e2]` (`01 § 19`) — so
`len`, `a[i]` and a `while` over it needed no new code at all. The buffer is one allocation, so its
length word has to be written before the first element compiles, and the elements are expressions
that may call. `lit_count` reads the count off the source (skipping string literals whole, so a `,`
inside one is not a separator); one `zeros(n)` writes the buffer; the base pointer waits on this
compiler's own stack (`push rax` … `pop rax`) while each element evaluates, because a call is free to
use every register; each value is stored at `8 + 8k` through `[rsp]`.

`["a", "b"]` is refused at `check 94`: an array here is eight-byte words with no element type, so a
`str` element would be stored as an address and `{}` on a read would print it where the interpreter
prints the text — two engines answering the same program differently, which is the one thing this
project does not do. The gate asserts the refusal with its number.

Measured: `bootstrap/karatn.ps1` 65/65 — `arrays.krt` prints the five lines the interpreter prints,
identical from stages 0, 1 and 2; `arrays-str.krt` is refused by all three. `karatn` is 6,829 lines /
213 functions; stage 0 is 357,888 B of image and the fixpoint is 421,376 B (491,825 B through the C
route); `arrays.krt` compiles to a 6,656-byte image that prints 15 bytes.

## v0.47 — a unit, not a file

`karatn` read one file. Every crate outside `bootstrap/` is two or three — `use math::Vec3`,
`use cli::{row, rule}` — so a compiler that could only be handed a file could never be handed the
crate it exists to serve. The driver now takes a **unit**:

```
karatn dep.krt … root.krt out.exe
```

Last argument is the output, every earlier one an input, so `karatn src.krt out.exe` and
`karatn src.krt` keep their meaning and no caller has to change. The files are read in order,
separated by a newline, and compiled as one buffer: `01 § 3` makes every item visible in its crate
whatever order it is written in, so a unit is a concatenation and a name in a dependency is visible
in the root because it is visible everywhere.

Four things had to stop being parse errors for that to be true, and each was found by compiling a
real two-file crate rather than a test:

- `use …;` is skipped to its `;` by the item loop (it asked for `fn` and answered `check 80`);
  `ui` still never reaches the loop, because `uses_ui` refuses it by name first.
- `pub fn`, `pub const`, `pub struct` — the `pub` word is skipped and the item behind it is parsed.
- `let b = scaled(a, 2);` followed by `b.x` was `check 63`, "a `.` on something that is not a
  struct": a local only counted as a struct when it was built by a literal or by `V::assoc(..)`.
  `expr_struct_kind` now asks a plain call's declared answer, so a struct that came back from a
  function is a struct.
- `const G: f64 = 1.0;` was `check 0` — an error with no reason in it at all, because the digit loop
  stopped at the `.` and `;` was not there. It is `check 93` now, the same refusal a float constant
  got in v0.46, for the same reason: the constant table holds one word and no type beside it.

New fixture `bootstrap/karatn/examples/unit-math.krt` + `unit.krt`: the dependency declares a struct,
its `impl`, a constant and a free function, and the root declares `main` and names all four. The
two files compile to a 7,168-byte PE32+ that prints the four lines the interpreter prints for the
same two files, identical from stage 0, stage 1 and stage 2.

**Still refused, by name:** a struct with a lifetime parameter (`check 60` — a borrowed slice is not
one word), and a `.field` on the *result of a call* (`Vec2::new(1, 2).y`), because the value is in
`rax` and the postfix path wants a slot. `gui-demo` remains outside the subset for the three reasons
in `12 § 8.25`, and the types row is still where the next release starts.

Measured: `bootstrap/karatn` is 6,713 lines and 210 functions (88 goals); stage 0 is 352,256 B
of image, the fixpoint is 415,232 B and the gate is 61/61.

## v0.46 — a `const` that holds a struct

`gui-demo` opens with nine constants, the first of them
`const BG_TOP: Color = Color::rgb(19, 26, 43);`, and `karatn` refused every one of them. v0.45 made
that refusal say *why*; this release removes half of the reason. A constant may now hold a **struct
value**, built by a declared constructor, and the shape is compiled rather than refused.

The two kinds of constant are different objects and cannot share a mechanism. A number constant is
folded — `const N = 7;` puts `7` in a table and every use emits `7`. A struct constant is a pointer
to `n` words, a pointer needs a frame, and the parser has no frame. So the item is recorded where it
is written (`parse_const` puts four byte offsets in `S_SCONST`) and built where a frame exists:
`compile_body`, on entry to `main` only, walks that table in source order, compiles each initializer
with the same `expr` a `let` uses, allocates through the same `LBL_ALLOC`, and stores the result in a
hidden local carrying the constant's name. After that the name *is* a local, so `BASE.x`,
`BASE.sum()` and `BASE.x + ORIGIN.y + 10` need no second rule and no second table — and a constant
whose initializer names an earlier one works, because the walk is in source order.

The new refusal is `check 93`: the first token after `=` must start a struct literal (`V { … }`) or an
associated call whose declared answer is a struct (`V::new(…)`) — the same question `expr_struct_kind`
already answers for `let`. Anything else is refused, and `const PI: f64 = 3.14;` is in that
"anything else" on purpose: `const_find` answers one word with no type beside it, and an `f64` shares
that word with an integer, so folding a float would be right in one context and wrong in the other.
A silent miscompile is the one failure this repository does not ship.

New fixture `bootstrap/karatn/examples/sconsts.krt` — `Vec2`, its `impl`, two struct constants, field
access, a method on a constant, mixed arithmetic, and a loop that accumulates through both — prints
its six lines identically from the interpreter, from stage 0, from stage 1 and from stage 2. Gate
`bootstrap/karatn.ps1` is **59/59**, stage 0 is 350,208 B and the fixpoint is **413,696 B** from the
pipe, from a filename argument, from the compiler's own `write_bytes` and from the C route.

**`gui-demo` still does not compile here, and the row that blocks it is unchanged.** Its constants
are `Color`s, and `Color` is a `ui` type: no declaration, no field list, no lowering for
`Color::rgb`, and no host behind `Canvas`. v0.46 removes the parser's objection and leaves the table
in `12 § 8.25` standing — types, closures, host, in that order. The next release starts at types.
## v0.45 — the boundary says its name

`karatn` cannot compile `ui`, and until this release it said so in the least useful way available:
`karatn: cannot parse near byte 478 (check 92)`. Byte 478 is the offset of the first `const` in
`examples/gui-demo/src/main.krt` — `const BG_TOP: Color = Color::rgb(19, 26, 43);` — so the
diagnostic pointed at a byte a reader cannot see and named a check that is about integer literals,
for a program whose actual problem is that the compiler has no `Color`, no `Canvas`, no `App`, no
`on_draw` and no window host behind any of them (`12 § 8.24`, `12 § 8.25`). A subset boundary is a
fact about the compiler; a diagnostic that hides it behind a byte offset is a diagnostic that
costs the reader an hour to rediscover the boundary.

`uses_ui` scans **line starts** for `use` followed by `ui`. Not a substring search: `karatc`'s own
source mentions `ui` in comments, and a comment is not an import (`07` Pass 67, R67-08 — the same
class of mistake, found the same way). When it matches, the driver prints one sentence and exits
65, the "data error" code it already uses for source it will not compile:

```
karatn: the window module `ui` is not in this compiler's subset (docs/12 § 8.25)
```

`bootstrap/karatc` is still accepted and still compiles to 247,296 B, so the scan does not
over-reach, and `bootstrap/karatn.ps1` asserts both directions — the sentence plus exit 65 plus no
image for `gui-demo`, and a clean stage-0 build of `karatc` — for **56/56**.

**What this release does not do, stated because the table is the point.** `gui-demo` runs as a
compiled binary today only through `karatc`: Karat source → C → `cc` (`12 § 8.24`). Compiling it
with `karatn` needs three layers that are not there yet, and their sizes are not guesses:

| layer | what is missing | size of the work |
|---|---|---|
| types | typed `const` with a constructor value; five `ui` type codes, four constructors, 21 method rows | `bootstrap/karatc` learned exactly this in v0.43 and is the porting blueprint |
| closures | `app.on_draw(|canvas: &mut Canvas| { … })` — `karatn` has no closures at all; it needs a function pointer plus a capture | small, but it moves the calling convention |
| host | `cgen.rs`'s `UI_RUNTIME`: 3,109 lines of C — Win32 window, GDI double buffer, PNG writer — re-expressed as emitted instructions with `user32`/`gdi32` imports | the largest piece; 3,109 lines of C become machine code |

So the sentence this release adds is truthful and the compiler is still short of the crate. The
next release that touches `ui` starts at the types row.

**The loop that the new function needed.** The inner scan was written as a `while` with no
`invariant` and no `decreases`, which `--deny-warnings` refuses (`W-0501`, `W-0502`). It is a
`loop invariant { j >= i + 3 }` with a `break` now — the same shape as `skipws`, which is the
function in this compiler that has been scanning whitespace since stage 0. The gate that caught it
is the gate that keeps the compiler's own source inside the discipline it asks of its users.

Measured: `karat check bootstrap/karatn --deny-warnings` — 207 functions, 83 goals, 0 errors,
0 warnings from 6,566 lines. `bootstrap/karatn.ps1` — **56/56**. `karat native` stage 0 —
346,624 B; the fixpoint — **409,600 B**, byte for byte across the pipe, the filename argument,
`write_bytes` and the C route.

## v0.44 — a struct, an `impl` and `f64`, in the compiler that has no C behind it

`bootstrap/karatn` is the compiler written in Karat that emits x86-64 and a PE32+ image with
nothing between it and the loader. It could compile `bootstrap/karatc` (`8.11`) and it could not
compile a point: no struct, no `f64`, so `examples/raytracer`, `examples/physics` and
`examples/compute` were outside the subset for the same two reasons, and a subset that excludes
the types a program is *written in* is a subset that only accepts programs shaped to flatter it.
It takes both now, and `bootstrap/karatn.ps1` reports **55/55** with a nine-line fixture whose nine
lines are printed byte for byte by three compilers: a three-field value built by an associated
function and by a literal, a method that reads `&self`, a method that writes three fields through
`&mut self`, a struct inside a struct, a free function taking and answering an `f64`, and
`{:.N}` on every answer (`12 § 8.25`).

**`f64` is a word, not a box.** One 64-bit word holding a double's bit pattern, moved by `movq`,
passed in the same integer registers as everything else and stored in the same 8-byte array slots.
`addsd`/`subsd`/`mulsd`/`divsd` are opcodes 88/92/89/94; comparison is `ucomisd` plus a `setcc`,
with `setnp`/`setp` around it so a NaN answers `false` to `==` and `<` the way the interpreter
does.

**A literal is computed, and that is the point.** `2.25` arrives as text; the emitter splits the
mantissa and emits `mant / 10^p` against an exact `10.0` multiplied `p` times, and one `divsd` is
IEEE correctly rounded — so the bits in the image are the bits `strtod` produces, out of arithmetic
the image performs on itself. A `f64_bits` builtin was written first and deleted: a constant with
two representations is a constant that will eventually disagree with itself.

**`{:.N}` is exact; the three shapes that cannot be exact are refused by name.** Multiply by
`10^N`, `cvtsd2si` (round-half-to-even, which is Rust's rule, which is why `sum 15.000` agrees
digit for digit), sign from bit 63, `[-]int.frac` assembled in the frame, one `WriteFile`. `{}` on
an `f64` needs shortest-round-trip `dtoa` and is refused; `%` on two doubles is refused; `{:.N}`
with `N > 9` is refused. Each refusal is a row in `12 § 8.25`, because a fixed `%.15g` would be a
*different answer* from the interpreter's, and the one failure this repository does not ship is a
wrong answer with no diagnostic.

**A struct is a pointer and `n` words of eight bytes; a method is a function with a receiver.**
`V { x: 1, y: 2 }` allocates `n*8` through the arrays' own `LBL_ALLOC` and writes each field; a
field the literal omits is an error (`check 69`), because a zero-filled field is a silent wrong
value. `impl` adds no vtable and no calling convention: `a.dot(b)` and `dot(a, b)` are the same
call, and `V::new(…)` is a static resolved through the method table. Three tables hold it — `S_SD`,
`S_SFLD`, `S_MT` — in the one `S` array the compiler's whole state lives in.

**The type is a scan of the source, and the scan's three edge cases were the bugs.** `karatn` keeps
one bit of type per symbol and no type per expression, so "is this an `f64`" is answered by reading
the text: `is_f64_at`, `operand_is_f64`, `primary_is_f64`, `f64_scan` (two stopping modes and the
bracket depth), `member_is_f64`, `cast_end_at`. Three defects came out of the fixture, all of them
wrong answers rather than crashes: `cast_end_at` encoded "float cast" as `b + 1024` and "other
cast" as `b + 2048`, so a real byte offset past 1024 collided with the tag and **every literal in a
file larger than 1 KB was read as a double** (which surfaced sixty lines away as
`cannot parse near byte 1454 (check 25)`); the integer `idiv` for `/` was still emitted after the
`f64` branch, so `x / 2.0` divided `1.5` by `0x4000000000000000` and answered `0`; and the right
operand of an `f64` term arrives in `rcx` while the helper read `rdx`. The encoding is signed now
(no cast `i`, float `-2*b`, other `-(2*b+1)`), the integer sequences moved into the `else`, and one
`mov` fixed the third.

**The inversion, recorded rather than hidden.** `karat native` — the Rust direct backend — still
refuses an `f64` parameter by name (`E-0001`, exit 3), so the compiler written in Karat now accepts
a language the Rust backend does not. That is why the fixture is `bootstrap/karatn/examples/
structs.krt` and measured by gate 9, not by `tests/native.ps1`: a fixture belongs to the engine that
can compile it. The row in `8.9`'s table is left exactly as it was — it is still true of
`karat native` — and closing it is a Rust pass, not a document edit.

Measured, all fourteen gates green:

  check examples vendor bootstrap --deny-warnings   20 crates / 22 files, 517 functions, 290 goals
  tests/run.ps1                                     6/6
  tests/agree.ps1                                   19 checks, 0 failures — 6 crates inside
                                                    karatc's subset, 9 refused by name
  bootstrap/diff.ps1                                45 files / 96,945 tokens / 0
  bootstrap/shape.ps1                               45 files / 741 items / 0
  bootstrap/census.ps1                              45 files / 527 fn / 8,619 st / 0
  bootstrap/selfhost.ps1                            fixpoint 134,450 B,
                                                    FNV AC0C91F7E158B3EB, stage 2 335,400 B, 4/4
  bootstrap/karatn.ps1                              55/55 — stage 0 344,576 B (native) and
                                                    487,512 B (C), fixpoint 408,064 B
  tests/native.ps1                                  24/24, 319,488 B of image
  tests/proofs.ps1 -Fuzz 30                         10 crates / 122 comparisons / 0 failures
  tests/bench.ps1                                   every kernel inside its ceiling (sieve was
                                                    114 ms against a 65 ms baseline on a box that had
                                                    been building for an hour, and 66 ms re-run)
  bootstrap/ladder.ps1                              7/7 — karatc 396,487 B → 220,437 B of C →
                                                    cc 365,128 B → a 408,064 B image → the same
                                                    image from it → karatc as machine code at
                                                    247,296 B → the same 220,437 B of C from it
  bootstrap/subset.ps1                              3/3 by karatc, 5/5 by `karat build`,
                                                    4 refused by name
  bootstrap/gui.ps1                                 14/14

Docs: `12 § 8.25` (the struct, the `impl` and `f64`, with the three refusals and the inversion),
`00 § Canonical numbers` (including a selfhost figure that did not reproduce and is now recorded
from a measurement), `README`, `AGENTS`, and review log Pass 68.

## v0.43 — the compiler written in Karat draws

v0.42 gave the *Rust* backend the window host, so `karat build examples/gui-demo` drew. The
compiler written in Karat did not: `bootstrap/karatc` answered `examples/gui-demo` with 28 errors
and exit 65 and emitted 2,193 bytes of nothing. It draws now, and the pixels are the evaluator's,
byte for byte — 6,062 bytes of C, one `cc`, three `frame_*.png` at 1,170,653 bytes each, identical
to `karat run`'s. That is the difference between "self-hosted" as a claim about a compiler and
"self-hosted" as a claim about a toolchain: the same source that the Rust front end accepts is now
accepted by the compiler that front end built, all the way to a window (`12 § 8.24`).

**Five runtime types, by the numbers the emitter already had.** `Color`/`Rect`/`Canvas`/`App`/
`Exit` are `TY_COLOR 8 … TY_EXIT 12`, under `TY_STRUCT 1000`, so a source struct is still
`1000 + n` and no table grew. A constructor on one of them is encoded `-(100 + ty)` — negative, so
it cannot collide with a source struct's static call — and `emit_native_new` writes
`(krt_color){…}`, `(krt_rect){…}`, `krt_app_new`, `0`/`2` for `Exit`. A borrow of a handle is the
handle: `&mut Canvas` is `krt_canvas*`, not `krt_canvas**`.

**The methods are a table, not a guess.** `width height frame fps bounds fill clear fill_rect
vgrad round_rect circle ring line text text_centered text_at run on_draw title` each name their C
call and its result type; `line` with five arguments fills in the width `1`, because `emit_list_k`
writes the first *k* only. `Rect`'s fields (`bar.x`) type as `i64` and emit as `(recv).x`, which
the field rule already had.

**Closures, found by a token scan rather than a parser.** `on_draw(|canvas| { … })` is the one
closure position `karatc` lowers, so `scan_closures` looks for `|` `ident` `:` as a token triple
and records the `{` that follows; `emit_closures`, after every function, writes each body as
`static void krt_draw_N(krt_canvas* canvas)`, with a prototype in the declaration list so the call
site can name it. Parameters are fixed at one `Canvas` — a second capture is refused, not
approximated.

**Two older defects came out of the same hole, and they were hiding each other.** `primary`'s `::`
branch stored the *call node* `call_args` returned where an argument list belonged, so every
constructor and static call carried a trailing `0` (`m_S_Stats_new(1,2,3,0)`); and `print_params`
gave every `impl` function a `self` it had not declared. The extra `0` exactly offset the extra
`self`, so fixing either alone produced `too few arguments`. Both are fixed, and `takes_self` now
counts the receiver from the declaration.

**A comment is not an import.** `karat native` refused any crate whose *text* contained `use ui` or
`ui::` — and this delivery's own compiler source contains the sentence "`use ui::{…}` is …" in a
comment, which turned the Rust direct backend's refusal into a false one and stopped
`karat native bootstrap/karatc` building a compiler it had built since v0.24. The test is on the
token stream now (`lex::lex`, `id("ui")` followed by `::` or `;`).

**`+` on two strings, in the direct backend.** That comment was not the only thing the ladder's
new rung found: `karatc` has read a multi-file unit since v0.41 (`src = src + one`), `karatn`
lowered the operator since v0.36, and `karat native` still answered `` the operator `+` on `str` ``
— so the two "direct" paths disagreed about an operator, which is the one thing `12 § 8.8` exists
to keep visible. `rt_cat` allocates one object whose length word is the sum and copies both bodies
into it; `ty_of`'s `+` arm now answers `Str` when both sides are text, which is the other half of
the bug — the first run printed the *address* of the new object (`122880000`) where the evaluator
printed `karat`, because a format slot decides what to print from the type alone. `tests/native`
`n24-cat` is the fixture: empty strings, a three-term chain, a comparison of the result, 40
concatenations in a loop (the shape the compiler's own reader has), and two lengths.

**`bootstrap/ladder.ps1` is 7/7** with one new rung: stage 0b builds `karatc` with `karat native`
— 206,336 bytes of machine code, 117 functions, no C compiler in the path — and requires it to
write the same 163,148 bytes of C for `karatn` as the C-route `karatc` writes. That rung is what
found both of the defects above.

Measured, all fourteen gates green:

  check examples vendor bootstrap --deny-warnings   20 crates / 22 files, 459 functions, 260 goals
  tests/run.ps1                                     6/6
  tests/agree.ps1                                   19 checks, 0 failures — 6 crates inside
                                                    karatc's subset, 9 refused by name
  bootstrap/diff.ps1                                44 files / 85,731 tokens / 0
  bootstrap/shape.ps1                               44 files / 654 items / 0
  bootstrap/census.ps1                              44 files / 463 fn / 7,512 st / 0
  bootstrap/selfhost.ps1                            fixpoint 133,591 B,
                                                    FNV 5949FDF6E9D6DC07, stage 2 334,888 B, 4/4
  bootstrap/karatn.ps1                              52/52
  tests/native.ps1                                  24/24, 319,488 B of image
  tests/proofs.ps1 -Fuzz 30                         10 crates / 112 comparisons / 0 failures
  tests/bench.ps1                                   every kernel inside its ceiling
  bootstrap/ladder.ps1                              7/7 — karatc 396,487 B → 163,148 B of C →
                                                    cc 345,599 B → a 316,416 B image → the same
                                                    image from it → karatc as machine code at
                                                    246,784 B → the same 163,148 B of C from it,
                                                    plus stage 0b's 206,336 B of machine code
  bootstrap/subset.ps1                              3/3 by karatc, 5/5 by `karat build`,
                                                    4 refused by name
  bootstrap/gui.ps1                                 14/14 — and 3 of those 14 are a
                                                    Karat-built compiler's frames

Docs: `12 § 8.24` (the window host, when the compiler is Karat's), `12 § 8.9`'s `str` row and image
sizes, `00 § Canonical numbers`, `README`, `AGENTS`, and review log Pass 67.

## v0.42 — the window, in the binary

`karat run` could open a window and `karat build` could not. That is not a feature difference, it is
a capability difference: two crates in `examples/` — `gui-demo` and `raytracer` — were refused at
the crate level, and the honest sentence was "the window host is the evaluator's". It is C now
(`12 § 8.23`), and the two engines draw the same bytes.

**Five names are the runtime's.** `Color`, `Rect`, `Canvas`, `App`, `Exit`: `vendor/ui` declares
them and spells no fields (`09 § 10`), so the emitter has a type map instead of a declaration —
`krt_color` and `krt_rect` by value, `krt_canvas*` and `krt_app*` as handles, `int64_t` for `Exit`
("the window closed" is a process status). A borrow of a handle is the handle: `&mut Canvas` is
`krt_canvas*`, not `krt_canvas**`, because a canvas already is an address.

**`on_draw` takes a closure with captures.** In C a callback is a function pointer, so the closure
becomes `static void krt_draw_N(krt_canvas* canvas)`, emitted beside the crate with a prototype in
the crate's own declaration list. What it captures cannot be a pointer into the frame that wrote it
— that frame is gone by the second frame — so every name the body reads from outside itself is
copied into a file-scope slot at the call site, and the call becomes a comma expression:

```c
(krt_cap_1_img = img, krt_cap_1_w = w, krt_app_on_draw(app, krt_draw_1))
```

`raytracer` is the crate that needed this: its `on_draw` reads `img`, `w` and `canvas_h`. The
element type of a captured array is the one `push` taught the emitter, and a name that is a
constant or a function is not a capture at all.

**The pixels are ported, not approximated.** `krt_surf` is a top-down 32-bit DIB and a memory DC;
`vgrad` interpolates in `float` and not `double` for the same reason `ui.rs` does; the PNG writer is
a port of `png.rs` — stored deflate, filter 0, CRC-32, Adler-32 — because a byte-identical file is
the only comparison that does not need a tolerance. A crate that draws links `-lgdi32 -luser32`
*after* the source file, because a linker keeps only the symbols it has already missed.

`bootstrap/gui.ps1` is the fourteenth gate, and it is 10 checks of the strongest kind: `gui-demo`
built, 6 frames every 2 requested from both engines, and the three `frame_*.png` must be identical
(1,170,653 bytes each); `raytracer` at 240×135×3 from both engines and the 379,621 bytes of P3 must
be identical; and a binary with `--frames` and no `--shot` must render offscreen and exit 0.

**Two front-end lines fell out of the same work.** `a -> b` parses as the contract implication
(`01 § 12`) — `hello-os` no longer dies on its own `ens` clause — and `let v = img[k]` types the
element from what `push` said rather than from the empty literal, which is what made `raytracer`'s
pixels an `i64` and its C uncompilable. And the `c` backend now accepts `main() -> Exit` as
`return (int)fn_main();`, which is the shape a drawing crate has.

Measured, all fourteen gates green:

  check examples vendor bootstrap --deny-warnings   20 crates / 22 files, 446 functions, 253 goals
  tests/run.ps1                                     6/6
  tests/agree.ps1                                   19 checks, 0 failures
  bootstrap/diff.ps1                                44 files / 82,476 tokens / 0
  bootstrap/shape.ps1                               44 files / 633 items / 0
  bootstrap/census.ps1                              44 files / 450 fn / 7,238 st / 0
  bootstrap/selfhost.ps1                            fixpoint 118,097 B,
                                                    FNV 9B04E316039B9192, 4/4
  bootstrap/karatn.ps1                              52/52
  tests/native.ps1                                  23/23, 309,760 B of image
  tests/proofs.ps1 -Fuzz 30                         10 crates / 112 comparisons / 0 failures
  tests/bench.ps1                                   every kernel inside its ceiling
  bootstrap/ladder.ps1                              6/6
  bootstrap/subset.ps1                              2/2 by karatc, 5/5 by `karat build`,
                                                    4 refused by name
  bootstrap/gui.ps1                                 10/10, the same bytes from both engines

`bootstrap/subset.ps1` also stopped putting words in the tool's mouth: the four crates `karatc`
refuses are printed with the compiler's own first line, and the table of what `karat build` accepts
now lists `compute`, `raytracer` and `accel` — the last one with one masked line, the device name,
because the interpreter has no device.

Docs: `12 § 8.23`, `12 § 4` and `12 § 8.8`'s refusal rows, `12 § 5`'s `main` row, `00 § Canonical
numbers`, `README`, `AGENTS`, and review log Pass 66.

## v0.41 — a borrow, a growable array, and the two crates those unlocked

`karat build` refused three of the twelve crates in `examples/`, and refused them with the same two
words: `&Vec3`. A physics demo takes a 24-byte vector by address, and a provision that can only pass
values by copy could not compile one. This release lowers the borrow, the growable array and
`str.split` — and two more crates now print, from the compiled binary, what `karat run` prints, line
for line.

**`&T` is a level the backend adds, not a level the program writes** (`12 § 8.20`). `ty_text` strips
`&`, then `mut`, then a lifetime, and `Ty::Ref(inner)` prints `inner*`. A call site that passes a
value to a parameter declared `&T` gets the `&` it did not write — `arg_for`, driven by a new `ptys`
table of every function's declared parameter types — and a call site that passes an address where a
value is wanted gets `(*x)`. A field read through a borrow is `v->x`; a method on a borrow is the
borrowed type's method with the address it already has, rather than `&(&v)`.

**A growable array, and the proof withdrawn when its length changes** (`12 § 8.21`). `krt_arr` gained
a third word — the capacity — and `krt_arr_push` doubles it, so `n` pushes cost `n` copies. `let mut
out = [];` records its element type at the first `push`, because an empty literal has no element to
inspect and `[i64]` would be a guess. And the rule that keeps `12 § 8.7` true: **`push` removes the
binding from `arrlen` and sets its range to `TOP` in the statement it emits**, so every later `v[i]`
is checked and every earlier one was proved against a length that was still true. `physics` reports
`index: 0 proved, 29 kept, 1 assumed` — that count is the price, paid in branches.

Elements that are not `i64` are the same obligation with a stride: `krt_at(a, i, sizeof(T))` and
`krt_at_mut` answer a pointer after the same `E-0700` check, and a proved index is still a plain load.

**`str.split`** (`12 § 8.22`), following Rust's `str::split` to the letter — including the empty last
part for a trailing separator and `len + 2` parts for an empty separator, the two cases a second
implementation gets wrong.

Two smaller things that were silently wrong: `abs(x)` on an `f64` emitted `krt_abs`, an *integer*
absolute value, which made `physics` report `max |dE/E| 0` where the interpreter reported `1.46e-13`
— physics's drift is computed as `abs(dE) / abs(e0)`, and two integer zeros divide to zero. And
`println!()` with no arguments — a blank line — demanded a string literal it could not find.

Measured, all thirteen gates green:

  check examples vendor bootstrap --deny-warnings   20 crates / 22 files, 446 functions, 253 goals
  tests/run.ps1                                     6/6
  tests/agree.ps1                                   19 checks, 0 failures
  bootstrap/diff.ps1                                44 files / 82,476 tokens / 0
  bootstrap/shape.ps1                               44 files / 633 items / 0
  bootstrap/census.ps1                              44 files / 450 fn / 7,238 st / 0
  bootstrap/selfhost.ps1                            fixpoint 118,097 B,
                                                    FNV 9B04E316039B9192, 4/4
  bootstrap/karatn.ps1                              52/52
  tests/native.ps1                                  23/23, 309,760 B of image
  tests/proofs.ps1 -Fuzz 30                         8 crates / 110 comparisons / 0 failures
  tests/bench.ps1                                   every kernel inside its ceiling
  bootstrap/ladder.ps1                              6/6
  bootstrap/subset.ps1                              2/2 by karatc, 2/2 by `karat build`,
                                                    8 refused by name

`physics` prints its 20 lines and `http-demo` its 33 from both engines, identical once the wall-clock
numbers are masked — and `subset.ps1` now measures that for the crates `karatc` cannot compile yet,
so the gap between the two engines is a table in a gate instead of a sentence in a document.

Docs: `12 § 8.20`–`8.22`, `12 § 4` and `12 § 8.8`'s refusal rows, `00 § Canonical numbers`,
`README`, `AGENTS`, and review log Pass 65.
## v0.40 — the compiler can compile a demo, and the demo prints the same table

`bootstrap/karatc` read one file and lowered one file's worth of the language. Three of the
fifteen Karat sources in this repository were inside its subset, and all three were compilers. This
release makes it a compiler for the programs in `examples/` — and the first of them prints a table
of columns, which turned out to be the hardest part.

**A unit, not a file.** `karatc a.krt b.krt … root.krt` reads every file, concatenates them into one
translation unit with a `\n` between, and records the first line of each in `FT`. `line_file` and
`line_in` turn a line back into `<path>: line N`, so a diagnostic names the file the mistake is in.
One C namespace for several files needs distinct names, so `print_pfx` emits `f<k>_` for a name
written in a non-root file and nothing for a name written in the root — which means **a one-file unit
emits exactly the bytes it emitted before**, and the fixpoint in `12 § 8.11` survives byte for byte.
`FN` grew from four words to five (name, return type, owner, **file**), `SF`'s fourth word became the
file, and `emit_call` prefixes with the *callee's* file.

**The static pass grew the shapes a demo is written in.** `&T` / `&mut T` as `TY_REF + inner` (with
`o->f`, `&(x)` and a receiver that is already an address); `Type::name(..)` with the owner in the call
node's `c`; `if` and `match` as values; `pub` fields; `Vec3 { x, y, z }` shorthand; `println!()` with
no format string; `.repeat`, `.join`, `.to_string`, `.to_fixed`, `.parse`; `+` on two strings as
`krt_str_concat`.

**The format slot, which is where the columns were wrong.** `{}`, `{name}`, `{:>8}`, `{:<12}`,
`{:.3}`, `{x:>4}`, `{{`, `}}` — the interpreter's whole little language (`11`), because two engines
that print different tables are two engines that disagree. Each wrong column was a bug with a name:
`print_i64` was `print!("{}", v)`, a slot with no argument, so `{RULE}` in a demo came out as five
letters; `{:.2}` on `91.89` printed `91.00` because `x as f64` was emitted as an `int64_t` cast;
`300 as u8` printed 300 because the cast's width was in the type and the type had already forgotten
it. The fixes are a real `print_i64`, `((double)(v))` for a cast whose target is `f64`, and
`ty_narrow` for every other cast, which asks the *token* the source wrote.

**`karatn` gained `%`.** `karatc`'s source is compiled by `karatn`, so `print_i64`'s `v % 10` made
the whole file unparseable at byte 68,994 with `cannot parse near byte N (check 0)`. `expr_term`
accepted `*` and `/`; the modulo is the same `idiv` with `mov rax, rdx` after it, and the remainder
is the half the quotient throws away. Two `if`-expressions in `karatc` became statements for the same
reason — `if` used as a value is a named deviation of `karatn`'s subset (`12 § 8.19`), not a hole.

**Gate 13, `bootstrap/subset.ps1`.** For every crate it lists, assemble the unit, run `karatc`, hand
the C to `cc`, run the binary, and compare with `karat run`: same exit status, and the same stdout
once wall-clock numbers are masked. It also asserts that each crate *not* in the table is still
refused, with the reason written beside it, because a boundary that is a row in a script cannot
quietly move. Today: `index` and `cli-demo` compile and agree line for line, 37 lines of `cli-demo`
including every column of its table; `physics` (`out.push`), `raytracer`/`gui-demo`/`gui-app`
(`vendor/ui` has no bodies), `http-demo` (`str.split`), `accel`/`compute`/`gpu-kernel` (the device
path) and `hello-os`/`net-service` (`vendor/core`, `vendor/net`) are refused by name.

Numbers this state: `karatc` 3,316 lines, 104 fn, 353 KB, C for itself 325,281 B (FNV `9B04E316039B9192`),
C for `karatn` 163,148 B; ladder 6/6 with `karatc` as machine code at 216,576 B and the same
163,148 B of C out of it; `karatn` 4,860 lines, 263,680 B, image 316,416 B, 52/52; `diff` 44 files /
82,476 tokens, `shape` 633 items, `census` 450 functions / 7,238 statements, 0 mismatches; check
20 crates / 22 files / 0 errors, 446 functions, 253 goals; run 6/6; agree 19 checks / 0 failures;
native 23/23; proofs 108 comparisons / 0 failures; bench inside every ceiling.

## v0.39.1 — a `const` is an item, wherever it is written

The last Open item in `docs/00-task.md` was written down as "a constant in an argument list, in one
place, desynchronizes the parser": with `tb(S, C, R_CX);` inside `index_read`, `karatn` printed
`cannot parse near byte N (check 21)` and the workaround that shipped was three raw byte numbers
(`tb(S, C, 72); tb(S, C, 137); tb(S, C, 193)`).

Nothing was desynchronized. `const R_CX = 1;` is written 200 lines *below* `index_read`, and this
compiler's first pass — `scan_fns`, which registers every function so a call may name one written
further down — skipped every `const` line by jumping to the `;`. So a name that the language says is
an item, and therefore order-independent (`01 § 3`), was unknown at the point of use, and an unknown
name in an argument list reports the parser error `expr_prim` gives.

`scan_fns` registers constants now: it calls `parse_const` instead of skipping the line, and
`parse_const` no longer re-appends a name the first pass already entered (a table is not a set).
`index_read` writes `tb(S, C, 192 + R_CX)` again — the constant, not its value.

`bootstrap/karatn/examples/consts.krt` is the fixture: `main` names `WIDE` before it is declared,
uses `192 + WIDE` in an argument, and calls a function that names a third constant declared below
everything. Stage 0, stage 1 and stage 2 must write the same 5,120 B image and print `1 193` and
`42`, taken from `karat run` first: `bootstrap/karatn.ps1` is **52/52**.

Numbers this state: `karatn` 262,656 B (148 fn, 258,993 B of x86-64, 77 strings); the fixpoint
315,904 B; `karatc`'s C for `karatn` 162,788 B; `cc -O2` 345,856 B; `karatc` as machine code
179,200 B. `diff` 44 files / 77,965 tokens, `shape` 610 items, `census` 437 functions / 6,802
statements, 0 mismatches. Ladder 6/6, agree 19 checks / 0 failures, native 23/23, selfhost fixpoint
+ 4/4, check 20 crates / 0 errors, run 6/6.
## v0.39 — `true` is a word in an image, and `0x` is a literal

The last open item of the "the interpreter and the compiler disagree" class: `println!("{}", a == b)`
printed `true` from `karat run` and `1` from an image `karatn` wrote. `karatc` had emitted
`krt_bool_str(...)` all along — the open item's claim that the C route printed `1` was a claim about
one program, not about its lowering.

So `karatn` learned to print a boolean, which meant it had to know one when it saw one. A third kind
(`KIND_BOOL`), a routine `LBL_KBOOL` that builds `true` or `false` in its own frame (four or five
bytes at `[rbp-64]`, a length, one `WriteFile`, no string object and no fixup), and one predicate
`expr_is_bool` with four sources: the literals and `!x`; the kind a `let` recorded; a function's
declared `-> bool`, which is a new value in `S_FN`'s fourth word (`ret_kind` decides it, `fn_ret_bool`
asks it); and a comparison at the piece's own bracket depth, found by scanning for `==`, `!=`, `<`,
`>`, `<=`, `>=` and excluding `<<`/`>>`.

Two bugs came out of it. The text scan did not stop at `;`, so `let a = 3;` read on into the next
line, found the `<` of `let ok = a < 5;`, and marked `a` as a boolean: a program with no boolean in it
printed `true true` where the interpreter printed `10 3`. And `karatn` could not read a hexadecimal
literal — `expr_term` took the leading `0` as a complete number and refused the `x` — which is why the
new printer, written as `t32(S, C, 0x65757274)`, first broke the compiler's own fixpoint with
`cannot parse near byte 67592 (check 61)`. `01 § 3` has radix prefixes; `karatc` has had them since
v0.27 and the Rust lexer from the start. `expr_term` reads `0x`/`0X` now.

Guards. `bootstrap/karatn/examples/bool.krt` reaches a boolean four ways and the gate requires stage
0, stage 1 and stage 2 to write the same 6,144-byte image and print the same 47 bytes, taken from
`karat run` first: `bootstrap/karatn.ps1` is **49/49**. `11 § 2` states the rule.

This state's numbers: `karatn` 263,168 B (259,202 B of x86-64, 148 functions, 77 strings); the C
`karatc` writes for `karatn` 162,960 B; `cc -O2` of that C 345,801 B; the image it writes 315,904 B,
identical from the native build, from the C route, from the pipe, from an argument and from the
compiler's own file write; `karatc` as machine code 179,200 B and it writes the same 162,960 B.
`diff` 43 files / 77,937 tokens, `shape` 606 items, `census` 435 functions / 6,803 statements, all
with 0 mismatches. Ladder 6/6, agree 19 checks / 0 failures, native 23/23, selfhost fixpoint + 4/4,
proofs 0 failures, bench inside its baseline.
## v0.38 — one byte, and the ladder that is now all claim

Rung 5b of `bootstrap/ladder.ps1` was failing with `0xC0000005` after writing the right bytes, at a
different byte every run, and never under `gdb`. The fault was one byte of machine code in
`karatn`'s allocator, emitted as `C7 00` where the comment said `mov dword [rcx], magic`: `C7 00`
is `mov dword [rax]`. The arena's magic word therefore landed in the first four bytes of the chunk
instead of in the header, so every allocation took the init rung and leaked a 256 MiB
`VirtualAlloc`, and `karatc` — which builds a string per identifier while it emits — ran the commit
charge out and stored through the null the allocator finally returned.

Found with a 13-line Python `ctypes` debugger rather than a debugger suite: `CreateProcessW` with
`DEBUG_ONLY_THIS_PROCESS`, the child's `stdout` on a file handle so the environment matched, and on
the first-chance fault `ExceptionAddress`, the access type, the faulting address, the faulting
frame's five words and the arena header. Every run printed `rip=0x140001B3B write addr=0x0`, and
the frame said a 17-byte allocation had failed.

Also: `LBL_ALLOC_SLOW` now exits **70** instead of returning 0, so an exhausted address space names
itself instead of turning into a wild write three frames away.

The ladder is **6/6 with nothing recorded as a known defect**, and `tests/agree.ps1` is 19 checks /
0 failures / 0 known. Numbers this state: `karatn` 252,928 B (249,145 B of x86-64, 142 functions);
the C `karatc` writes for `karatn` 156,358 B; `cc -O2` of that C 343,076 B; the image it writes
303,616 B, identical from both stages; `karatc` as machine code 179,200 B and it writes the same
156,358 B. `diff` 42 files / 76,465 tokens, `shape` 594 items, `census` 427 functions / 6,650
statements, all with 0 mismatches.
## v0.37.1 — the ladder, and the defect the ladder found

`bootstrap/ladder.ps1` is the twelfth gate and the first one that starts at a Rust-built binary and
then never touches Rust again: 346,168 B `karatc` → 156,070 B of C for `karatn` → one `cc -O2` →
343,076 B `karatn2` → a 303,104 B image → the same 303,104 B from the compiler that image is →
179,200 B `karatc` as machine code. Rungs 0–5 pass.

Rung 5b found R60-01: that 179,200 B `karatc` writes the same 156,070 B of C for `karatn`'s source
that the C route writes, and then exits `0xC0000005` — one run in three it dies partway through the
output instead, at a different byte each time, and under `gdb` it exits normally.

Rather than hide it or let a red gate sit in the tree, `tests/agree.ps1` grew a third verdict:
a crate with a **recorded** known defect is reported as `known`, and the row goes red if the defect
changes shape — which is the only way an entry leaves that table. This run: `19 check(s),
0 failure(s), 3 within the subset, 12 refused by name, 0 known reproduced, 0 too slow` (the
intermittent half did not happen). `docs/07-review-log.md` R60-01..03 and `docs/00-task.md § Open`
carry every number and the three plans.
# Changelog

Karat is pre-1.0 and says so everywhere. This file records what changed *between deliveries
of this repository*, in the order the documents and the tool changed. It is not a promise
about the language; the language's own stability rules are `04 § 2` (editions) and
`03 § 7.1` (ABI).

## v0.37 (this repository state) — two compilers, each compiling the other

**`karatc` reads `karatn`.** The C-emitting Karat compiler now reads the 32,660-token source of the
machine-code-emitting Karat compiler and prints 156,070 bytes of C for it. In the other direction
`karatn` compiles `karatc` into 95,478 bytes of C. Feed the first through `cc` and you get a working
`karatn` — one that produces the same 303,104-byte image as the native one, byte for byte, which
means one C compile is enough to go from "a compiler written in Karat" to "a self-reproducing
compiler written in Karat". The Rust backend is needed to build the *first* `karatc` and nothing
after that. `tests/agree.ps1` checks it as three new lines ("the ladder").

**What it took, in the order the diagnostics gave them.** `karatc` had been trapping on the source
with `E-0700: index 98304 is out of bounds for length 98304` and no line number, which is why the
earlier note called it a defect and not a gap. It was five, and each one is the same species —
a table sized for the only file that had ever been fed to it:

  * `T` held 24,576 tokens and `push_tok` **stopped at the cap, counted a silent error, and let the
    parser walk off the end of the table**: the trap. It is 65,536 now and exceeding it is a
    sentence and status 65. `bootstrap/karatn`'s source is 32,660 tokens, so the old cap truncated
    it at three quarters and the rest of the diagnosis was noise.
  * `N` held 32,768 nodes and `node()` **returned 0 for the node it could not store**, so the
    parser kept going on a node that did not exist. 131,072 now, same sentence.
  * `const CC_B = 130;` — a `const` with no `: type` — was a parse error, because `karatc`
    required the annotation it never used itself. The literal decides the type now
    (`const_ty_of`), which is what the rest of the repository writes.
  * `& | ^ << >>` were not binary operators at all. They are, at Rust's precedence, with every
    level of `prec_of` doubled so a level can be inserted without renumbering.
  * `bytes` had no type code, no `krt_bytes_new`, no `len` and no `write_bytes`. `TY_BYTES` is 7,
    below the aggregate ranges so `>= TY_ARR` keeps meaning "known layout", and the three builtins
    are lowered. And the general hole behind them: any free function the runtime provides came out
    as `fn_<name>` and `cc` answered "implicit declaration" — `krt_builtin_p` is the list, and the
    prefix follows it.

**The ladder, measured.** `karatc` (C route) → 156,070 B of C → `cc -O2` → a `karatn` → run it on
its own source → 303,104 B, equal to the image the native `karatn` writes. And that image, run as
an executable, writes the same 303,104 B again. `agree.ps1` is **19 checks, 0 failures: 3 crates
within the subset, 12 refused by name, 0 too slow** — `gpu-kernel` and `net-service` used to sit in
"too slow" and are now refused early, which is a side effect of the error cap.

**Numbers.** `karatc`'s own C 95,478 B (was 91,164 B), the selfhost fixpoint `stage2.c == stage1.c`
byte for byte (FNV-1a `981B1AB0E4359A36`), 4/4 test programs; C-route `karatc` binary 346,168 B,
stage 2 binary 315,356 B; `karatn` 252,416 B and its fixpoint 303,104 B unmoved; diff 42 files /
76,404 tokens / 0 mismatch; shape 593 items / 0 mismatch; census 427 fn / 6,644 stmt / 0 mismatch;
karatn 46/46; native 23/23 at 309,760 B.

## v0.36 — a compiler that refuses, and two builds that agree on what

**`karatc` reported errors and exited 0.** `karatc: 52 error(s)` on the way out, status 0, a `.c`
on stdout with `(void)();` where a statement it could not lower had been, and `int64_t d = ;` where
an expression had been. `make` reads that as success. It now prints `karatc: N error(s) — no C
written`, writes no `main`, and exits 65 — the status `karatn` already used for the same reason.

**What that revealed is the size of the subset.** Those errors were always there; they were just
invisible. With the refusal in place, over the twelve example crates and the three bootstrap
sources:

| crate | before | after |
|---|---|---|
| `index`, `bootstrap/karatc` | C written, exit 0 | C written, exit 0 (2,311 B; 91,164 B) |
| accel, cli-demo, compute, gui-app, gui-demo, hello-os, http-demo, physics, raytracer | C written with holes, exit 0 | refused, exit 65, every construct named |
| `bootstrap/lexer` | C written with holes, exit 0 | refused, exit 65 |
| `bootstrap/karatn` | C written with holes, exit 0 | **traps, exit 70** — an out-of-bounds read inside `karatc`, filed as `00 § Open` |
| gpu-kernel, net-service | minutes | minutes (the emitter is quadratic in nesting depth) |

So the honest statement about `bootstrap/karatc` is narrower than "it compiles the examples": it
compiles *itself* and `index`, and it refuses everything else by name. The examples run through
`karat build` and `karat native`, which are the Rust emitters and a different, larger subset. What
changed here is that the compiler no longer claims what it does not do.

**A new gate holds the agreement, because the fixpoint cannot.** `tests/agree.ps1` compiles one
source two ways — `karat build bootstrap/karatc` (through C) and `karatn` (straight to machine code)
— and runs both binaries over every example crate and every bootstrap compiler, requiring the same
exit status, the same stdout bytes and the same stderr text. Fourteen checks, zero failures: two
crates written, ten refused with the same named errors, two too slow to compare. That gate would
have caught the `str`-parameter bug of v0.35 in one line (`karatc: line 2: 5368879664` is not
`karatc: line 2: a method karatc does not lower`), and it is the only gate here that compares the
two compilers on inputs that are *not* their own source.

**The correction to v0.35's table.** The nine crates it called byte-identical were byte-identical
*and* invalid: both builds agreed because both emitted the same `(void)();`. Agreement on wrong
output is not a property worth claiming, and the claim is now made only where a unit was actually
written — which is what the table above says.

**A refusal has to be lowerable itself.** `exit(65)` came out as `fn_exit(65)` — `karatc`'s own C
emitter did not know `exit`, so `stage1.c` did not compile and the compiler that refuses a source
could not be built. `emit_call` now emits `exit(...)`, which is libc's and is included by
`krt_runtime.h`. Five lines, and the gate that found it was `selfhost.ps1` rather than
`agree.ps1` — which is the useful part: the refusal path is exercised by the fixpoint too, because
the compiler that reproduces itself contains the refusal.

**Numbers.** `karatc`'s own C is 91,164 B (was 90,734 B; the refusal costs 430 bytes) and the
selfhost fixpoint still holds 4/4; `karatn` 252,416 B and its fixpoint 303,104 B byte-identical from
stage 1 and stage 2 are unmoved; the C-route `karatc` is 343,530 B and the direct one 169,472 B.

## v0.35 — a `str` parameter is a string, and that was the bug

**Six lines, two answers.** `fn show(x: str) { println!("{}", x); } fn main() { show("hello"); }`
printed `hello` from the interpreter and from `karat build`, and printed `5368717368` from the
image `karatn` produced. That number is the address of the string's first byte: the parameter was a
pointer to every operation that asked "is this a string", because in the direct backend the only
place that question is answered is the kind table, and `params` was writing a kind for `[i64]` and
`bytes` and nothing for `str`.

**Why the marking looked broken, and was not.** v0.33 shipped the `str` kind written behind
`if byte_at(src, w) == 1`, a condition on the byte after the type word that is never `1`, so the
marking was off — and the reason given for turning it off was that with it on, the `karatc` that
`karatn` built failed on example crates while the `karat build`-built `karatc` compiled them. That
comparison was made against crashes that never went away with the marking off: the `karatn`-built
`karatc` failed on four crates (gpu-kernel, gui-demo, net-service, physics) with the marking off and
on three (gpu-kernel, net-service, raytracer) with it on, because the *real* defect was the one
above — a wrong string in `karatc`'s own error message, not a crash in its emitter. The marking is
now unconditional, and the crashes are gone:

| crate | `karatn`-built `karatc` | `karat build`-built `karatc` |
|---|---|---|
| accel, cli-demo, compute, gui-app, hello-os, http-demo, index | same bytes | same bytes |
| gui-demo | 6,054 B | 6,054 B |
| physics | 7,696 B | 7,696 B |
| raytracer | 9,854 B | 9,854 B |
| gpu-kernel, net-service | not compared — both take minutes in the C route alone | — |

The nine crates in that table are byte-identical on stdout *and* stderr, from two builds of one
compiler. `gui-demo` (4,360 B then `0xC0000005`), `physics` (2,441 B then `0xC0000005`) and
`raytracer` (2,417 B then `0xC0000005`) now finish.

**v0.36 corrects what that agreement means.** Most of those bytes were C with `(void)();` holes in
it, which both builds emitted identically and neither should have emitted at all: agreement on wrong
output is not a property worth claiming. The table is a statement about the two compilers, not about
the examples; v0.36's table says which crates are actually written.

**What the message said instead of the message.** With the parameter unmarked, `karatc`'s own
`fail(src, T, S, msg)` — which prints `karatc: line N: <msg>` — printed the *address* of `msg`:
`karatc: line 2: 5368879664 (at ';')`. The sentence it should have printed was already in the
source, in the C, and in the binary; the fault was one symbol-table word. This is why the defect was
invisible from the C: both builds emit the identical C, and the difference is what the *compiler*
says while emitting it.

**The gate now holds the whole reading, not half of it.** `bootstrap/karatn.ps1` § 13 compiled one
probe through stage 0, stage 1 and the interpreter: `g(xs: [i64], i: i64) -> i64 { xs[i] }`,
`say(x: str) -> i64 { println!("{}", x); len(x) }`, `bang(x: str) -> str { x + "!" }`,
`first(x: str) -> str { x[0] }`. Three lines, three engines, one output — `9 4`, `param`, `hi! x` —
so the gate fails if a `str` parameter ever prints its address again, if `s[i]` on one stops being
one byte, or if `+` stops concatenating. 46/46.

**What did not change, and is the point.** The fixpoint is still 303,104 B byte for byte from stage
1 and stage 2, stage 0 is 252,416 B, `karatc` is 168,448 B, and the C `karatn`-built `karatc` writes
for its own source is still the C route's 90,734 B. A one-word fix in the compiler that compiles the
compiler changed none of the numbers that say it works — which is the check that separates a fix from
a coincidence.

**Corrected in place.** R56-05 in `07` claimed the marking was wrong at scale; it was measuring the
absence of this fix. The row is marked reverted and R57-01..R57-04 record what is true.

## v0.34 — the backend stops paying for its own procedure calls

**The argument of this change is one sentence long.** The direct backend was 12× slower than
`gcc -O3` on a loop of `* + / %`, and almost all of the difference was the backend calling
*itself*: `+` was a `call rt_add`, `a[i]` was a `call rt_index`, `byte_at` was a `call rt_byte_at`,
`/ 2` was an `idiv`, and every left operand of every binary node was written to a stack slot and
read back. None of that is an optimization opportunity; it is the absence of one, and a language
that intends to spend every cycle a processor has (`00 § AI compute`) cannot open with it.

**What is inline now, and what stayed in the runtime.** `+ - *` and unary `-` are one instruction
pair each, with the overflow check still on the `jo` that the called routine used to take — the
trap is preserved, the `call` is not. `a[i]` and `a[i] = v` are `mov` with `[base + index*8 + 8]`
plus the two comparisons that keep `E-0700`; `byte_at` and `set_byte` are `movzx`/`mov` with
`[base + index + 8]`. The *messages* stay in the runtime, one copy per image: inlining a check is
a decision about where the comparison lives, and moving the sentence into every site would have
made the image larger in exchange for nothing. `x / d` and `x % d` for a literal `d` no longer
reach `idiv` at all: the Granlund–Montgomery magic number is searched per `d`, self-checked
(`m*d - 2^(64+s) <= 2^s`), and used only when it certifies — `|d|` a power of two takes the
bias-and-shift form, and a `d` that does not certify still calls `rt_div`, because a fast wrong
division is worse than a slow right one.

**The fourth change is the one that made the first three add up.** When either side of a binary
node is a name, a literal, a string or a bool, its value is loaded straight into the register the
operator reads, and the spill-to-stack round trip never happens. That is most of what
`acc = acc + f(i)` was spending: before it, `+ - *` were inline and `arith` did not move; after it,
`arith` fell from 712 ms to 458 ms on its own.

**A trap path cannot assume a call frame.** Three fixture runs after the inlining, `n08-overflow`,
`n11-limits` and `n13-traps` died with `0xC0000005` instead of printing the interpreter's
`integer overflow in +` sentence — the fault block had always been reached through a `call`, so
its `sub rsp, 40` happened to leave the stack on a 16-byte boundary, and reached by a `jo` from
inside a body it did not. The block now aligns the stack itself (`and rsp, -16; sub rsp, 32`).
This is the kind of defect that only a fixture that *traps on purpose* can find, which is why
those three exist.

**Dead routines left the image.** `rt_add`, `rt_sub`, `rt_mul`, `rt_neg`, `rt_index`, `rt_store`,
`rt_byte_at` and `rt_set_byte` were deleted when their last caller was inlined, and the 23
fixture images together fell from 335,360 B to **309,760 B** — the same fixtures, the same
answers, fewer bytes. An optimization that grows a fixed-base image by more than it buys has to
say so in this file; this one did not need to.

**The measurement is now a gate, because a number nobody re-runs is a rumour.** `bench/` holds
four kernels — `arith` (60M iterations of `(i*3+7)/2 - i%5`), `sieve` (6M bytes through
`bytes`/`byte_at`/`set_byte`), `matmul` (128×128 fixed-point) and `calls` (`fib(31)`) — and
`tests/bench.ps1` builds each crate both ways, checks that the two engines print the same answer,
takes the minimum of N runs, and compares against `bench/baseline.txt` at a 1.25 tolerance.
`-Record` rewrites the baseline in the same commit that changes the code. Measured here, minimum
of five runs:

| Kernel | `gcc -O3 -march=native` | direct backend | ratio |
|---|---|---|---|
| `arith` | 126 ms | 458 ms | 3.6× |
| `sieve` | 65 ms | 130 ms | 2.0× |
| `matmul` | 23 ms | 30 ms | 1.3× |
| `calls` | 25 ms | 33 ms | 1.3× |

`arith` was **1,831 ms** before this change. It is 458 ms after it, which is 4.0×, and the
remaining gap has a name: one operand of the outermost `-` is still spilled, once per iteration.

**A new fixture pins the division table.** `tests/native/n23-divmod` divides 22 dividends
(including `i64::MIN`, `i64::MAX`, `±2^62`, `±2^31`, `0`, `±1`) by 18 divisors (powers of two,
`3, 5, 7, 10, 97, 1000003`, and their negations), each written as a literal so the optimized path
is the path taken — 828 printed lines, recomputed independently with `BigInteger.Divide`, 0
disagreements. A magic-number bug that rounds one dividend the wrong way in one case is exactly
what a hand-picked example misses and a table does not.

**The requirements are written down as requirements.** `12 § 10` states the speed target as
fourteen numbered requirements and their ceilings — seven met and measured, seven specified with
the acceptance test that would close them (`arith ≤ 1.5×`, `sieve ≤ 1.1×`, `matmul ≤ 1.1×`,
`calls ≤ 1.1×`), plus what is deliberately *not* required and why (no vectoriser of our own, no
whole-function allocator, no scheduler, no PGO). `03 § 5.2` says what each target rung owes in
the same currency. A ceiling in a document is a size a reader can hold the next change to; the
backend currently misses two of its four, and says so in both places.

## v0.33 — the type of a parameter is read, and memory is carved instead of mapped

**Two changes that are one argument.** The first reads a word the compiler had been skipping; the
second stops asking the kernel for a page every time the compiler needs a string. The first is
correctness, the second is the reason the first is affordable — and the second found a bug the
first had been hiding.

**The declaration carried a type that nothing read.** Every value in Karat is 64 bits, so the
compiler treated `x: str` and `x: i64` as the same thing: a number. That is right for arithmetic
and wrong for everything a string is, and it is why `00 § Open` carried this line —

```karat
fn f(x: str) -> str { x + "!" }        // pointer arithmetic on the callee's argument
```

— with the note that marking the parameter in the symbol table had broken the self-compile in
both forms that were tried, and with no explanation.

**What the type now decides, and where it stops.** `params` reads the type text it used to skip and
writes a kind for the two shapes it can act on today: `KIND_ARR` for `[i64]` and `bytes`, so that
`xs[i]` on a parameter stays an 8-byte element with its `E-0700` trap, and nothing for the numeric
types. For `str` the word is read and *not* written, and that is the honest state of this delivery:
with `str` parameters marked, `karatn`'s own `karatc` crashes on 2 of the 12 example crates and
hangs on a third, while the `karat build`-built `karatc` compiles the same sources; with the marking
off, six runs of the self-compile are byte-identical. The declaration is no longer thrown away, one
of its two uses is shipped, and the other is `00 § Open` with a reproducer instead of a shrug.

**Why the earlier attempts broke, and why this run found the reason.** The break was never the
marking *by itself*: the slot number restarts at 0 in every function, the kind words were never
cleared, and a parameter inherited the kind of the parameter in the same slot of the function above
it. v0.31 put `KIND_UNKNOWN` into every slot `sym_add` hands out and turned one "is it a string" bit
into a kind. What is left is a real defect in how a marked `str` parameter is lowered through some
construct inside `karatc`'s own bodies, and it is written down as such rather than as a mystery.

**The cost that turned up while measuring it.** `s[i]` on a `str` returns a one-byte string, and
every string in a karatn image was its own `VirtualAlloc`. So marking parameters made the compiler
itself take a kernel call per character it copied — `karatn` compiling `karatc` ran past twenty
minutes without finishing, at 13 s of user time, which is what a program that spends its life in
`VirtualAlloc` looks like. The fix is an arena: one `VirtualAlloc` of 256 MiB at start-up, a bump
pointer, and nothing else. Every string-producing point — `substr`, `+`, `arg`, `read_file`,
`zeros`, `bytes`, the one-byte slice of `s[i]` — now calls `LBL_ALLOC`, which hands out 64-byte
carved objects, and takes another 256 MiB chunk when the one it is in is full.

**Four things the arena had to learn.** Objects are carved on a 64-byte boundary, because a program
that writes a few bytes past its own buffer must not corrupt the object behind it, and that slack
used to come free with every fresh page. `zeros` and `bytes` must clear their own memory, because an
arena hands back bytes someone else has already used. A full chunk has to be *followed* by another
chunk rather than answered by a kernel call, because a compiler builds strings without bound. And
each object carries a four-byte tail word just past its own last byte: before handing out the next
object the allocator reads it, and exits 77 if it is gone — a written-past buffer now names itself
instead of landing in unrelated code three allocations later.

**What the arena broke, and how it was read.** With a 64 MiB arena in place, `karatn`'s own `karatc`
came out 168,448 B and then read its source into 50,283 B of C and crashed, while the same `karatc`
built by the C route produced 90,734 B; at 16-byte carving the same image produced 0 B. The sizes
were the allocator's, not the compiler's: the emitter allocates through `s[i]` and `+`, so it runs
through hundreds of megabytes on a 150 KB source, and everything past the first chunk was being
answered one exact allocation at a time. Chunks that follow each other took the whole-file result to
90,734 B on every run.

Measured: `karatn` 252,416 B (248,795 B of x86-64, 142 fn, 76 strings), fixpoint 303,104 B byte for
byte from stage 1 and stage 2, `karatc` 168,448 B, its C for `n10-primes` 2,044 B with the C route's
copy byte-identical, and its own C 90,734 B, byte-identical to the C route's on six consecutive
runs, `main.krt` 4,611 lines, karatn gate 46/46 (the new check is a `[i64]` parameter that is
indexed, three engines, one output; the `str` half of the same check is off with the marking that
would need it), compiling the compiler in 0.1 s where the same source took 30 s before the arena and
twenty minutes during it.

## v0.32 — the AI-compute goal, stated as five claims a gate can refute

No new engine in this delivery, and no new byte in any image: what changes is what the repository
says it is *for*, and the honesty rules that go with saying it. Karat is for AI compute — one
source running on the CPU cores and on the GPU, NPU and TPU beside them, with no framework between
the program and the silicon — and that goal is now written down where it can be checked rather
than admired.

- **`docs/00-task.md § AI compute`** states the goal as five claims (one language and one AST for
  host and device code; no interpreted layer; the launch contract as a proof obligation; memory
  spaces as types; every processor used by default), each with what it buys and where it stands —
  *partly real*, *design only*, or *nothing*, per claim.

- **A table by device class, with the missing column filled in.** CPU: `par_run`, `cores()`,
  `now_ms()`, two example crates, the shapes fuzzed by `tests/proofs.ps1` — and no SIMD, no
  work-stealing pool, no atomics, no NUMA placement. GPU: one measured path, `gpu_run` → one
  OpenCL 1.2 program, the loader taking a GPU then a `CL_DEVICE_TYPE_ACCELERATOR`, then falling
  back to `par_run`. NPU: nothing but that second tier, which is empty on this box. TPU: nothing,
  and a reason worth writing down — a systolic array is programmed by handing a graph to a
  compiler that owns the schedule, so that rung is a bridge to a vendor graph compiler, not an
  emitter we could write.

- **The rule, written beside the numbers:** a device class is claimed only when a gate measures it
  on hardware that exists here. An absent accelerator is reported as absent, and a rung that has
  never run is a design however detailed — `docs/03-targets.md § 5.1` says so for each of the four.

- **Milestone M10** is the exit criterion: one source → a CPU binary and a device program with
  identical results; `#[kernel]` → SPIR-V 1.6 that `spirv-val` accepts, with `grid` coverage and
  host/device separation as obligations; one `accel_run` call that picks the fastest available rung,
  prints which and why, and names every rung it skipped; self-reported throughput, so "faster"
  is a number the user reproduces; and a receipt that says `proved launch contract, unproved
  numerics` per kernel. `docs/00 § Milestones` sums to 116 weeks for that reason.

- **What did not change:** every number in `§ Canonical numbers` about the compiler, the fixpoint,
  the census and the gates — except the token and item counts, which moved by five and one because
  the constant block above grew three names and a comment.

## v0.31 — `s[i]` on a string is one byte, and the kind table that had been lying across function boundaries

`"abcdef"[0]` is `a` — one byte, as a string of length 1 — and `s[9]` traps with `E-0700` and status
70, in both full engines. The direct backend read *eight* bytes there: right for an element of a
`[i64]`, wrong for a byte of a string, so the value it loaded was the text itself and
`println!("{}", s[0])` printed a pointer or faulted. That is what this delivery fixes, and the way it
had to be fixed is the interesting part.

- **The branch.** Twenty-four bytes: park the index in `r9`, load the object, `call LBL_ICHK` with
  the index where a store puts it (out of range is `E-0700` and 70, the same words a store prints),
  then `call LBL_SUBSTR` on `[rdx, rdx+1)`. `"abcdef"` rebuilt one byte at a time comes back equal to
  itself and `s[3]` on `"abc"` stops the program — from stage 0, from stage 1 and from the
  interpreter, the same three lines each time.

- **It broke the compiler that compiles the compiler.** With the branch in place, stage 0 compiled
  `bootstrap/karatc` to 168,448 B (from 167,936) and the product then trapped at run time:
  `error[E-0700]: index 5776 is out of bounds for length 5776`, its C output stopping after 273 B.

- **The diagnosis came from refusing the read by name.** `S[S_ERR] = 45` instead of a lowering made
  the compiler report the position: `cannot parse near byte 13779 (check 45)`, which is
  `bootstrap/karatc/src/main.krt:490` —

  ```
  fn struct_index(src: str, S: [i64], name: str) -> i64 {
      let n = S[S_NSTRUCT];      // the object is the array S; the kind word said "str"
  ```

  A trace at the same place named it: `str index [S] … (slot 1)`, with the table holding exactly
  three symbols — `src`, `S`, `name` — and the kind words reading `0 1`.

- **The cause is the symbol table, not the branch.** A function's symbols begin at slot 0 —
  `S[S_NSYM] = 0` at the top of each definition — but the kind words were never cleared, so slot 1 of
  this function read the kind slot 1 of the *previous* one, `fn out_line(S: [i64], s: str)`, where
  slot 1 is the string `s`. Every array read whose slot had been a string in the function above it was
  therefore lowered as a string read. `sym_add` now clears the kind of the slot it hands out, and a
  declaration starts unknown instead of inheriting.

- **The kind table itself is now a kind.** One word per variable: `KIND_STR`, `KIND_ARR` for a
  `zeros(n)` or `bytes(n)` buffer (new `let_is_arr`), `0` for a number. It was a single "is it a
  `str`" bit, and a bit cannot answer the question `s[i]` asks — *element or byte?*

- **The vocabulary had to be declared above its first use.** The compiler reads its own source in
  one pass, so `S[S_SFLAG + n] = KIND_UNKNOWN` inside `sym_add` — which sits near the top of the
  file — names a constant the scanner has not reached yet, and stage 0 refused its own source at
  byte 14075: `cannot parse near byte 14075 (check 21)`. The three `KIND_*` names now stand with
  the other constants, above every function that uses them. A forward reference is not a feature of
  this subset, and the compiler is written in this subset; the fix is the ordering, not a workaround.

Numbers after this delivery: `karatn` 229,888 B (225,850 B of x86-64, 141 functions, 76 strings),
fixpoint through `karatn` 284,672 B byte for byte from stage 1, stage 2 and the C route
(379,655 B), `karatc` 167,936 B and `stage1.c` 90,734 B unchanged, `main.krt` 4,351 lines, 42 files /
73,637 tokens / 573 items / 424 functions / 6,373 statements in the census, `karatn` gate **46/46**
(the two new checks are the string index and its trap), all nine gates green.

## v0.30 — `==` on two strings compares the bytes, and two holes the same probe found

The probe that found v0.29's `+` was widened to the rest of the operators on strings, which turned
up the worse half: `a == b` compared the two *pointers*, so the same text spelled twice answered
`false` in an image and `true` in the interpreter. A wrong number compiles, runs and exits 0 —
quieter than a crash and harder to notice.

- **`LBL_SEQ`.** `rcx`/`rdx` are the two objects; a different length word is a different string,
  and otherwise the bytes are walked in order. `!=` is the same routine's answer flipped.
  `expr_cmp` asks the operand question of each side, exactly as `expr_sum` does for `+`.

- **`expr_is_str` was answering two questions with one word.** It is now `operand_is_str` (does
  this operand's value come out a `str`?) and `expr_is_str` (is the *whole* expression a `str`?), and
  the second one also looks at what follows the identifier: a variable holding a string stops being
  a string expression the moment a comparison or an arithmetic operator follows it. Before the
  split, `println!("{}", a == b)` chose the string writer for a number, which is v0.29's crash one
  operator over. The operators use the operand question; `{}` uses the whole-expression one.

- **Two findings filed rather than fixed** (`00 § Open`): a `str`-typed parameter is not marked as
  holding a string, so `fn f(x: str) -> str { x + "!" }` still adds two pointers when compiled by
  `karatn` — and the obvious fix, marking the parameter while its `: str` is read, breaks the
  self-compile in both forms tried (the compiler that came out crashed on every input, and the
  cause is not yet known). And `{}` on a boolean prints `1`/`0` from an image where the
  interpreter prints `true`/`false`; the gate that compares the two therefore counts the answers
  instead of printing them.

- **Gate 41/41 → 43/43**, with the equality program written to print one number — `1101`, four
  comparisons folded into it — so stage 0, stage 1 and the interpreter are compared on the decision
  and not on its spelling. Everything else is unchanged: stage 0 226,816 B, the fixpoint 281,088 B
  and byte-identical from the pipe, an argument, the compiler's own file write and the C route
  (378,637 B of exe), `karatc` still 167,936 B, `stage1.c` still 90,734 B, the compiler 4,281 lines
  and 139 functions.

## v0.29 — `+` on two strings concatenates, in an image as in the interpreter

A one-line probe found this one: `let s = a + b;` printed from the interpreter and died with an
access violation from an image `karatn` wrote. The backend had no notion that `+` means two
different things depending on what it is given, so it added two pointers and the "length" of the
result was an address. Everything a program builds out of more than one piece of text — a path out
of its own arguments, a message out of a name and a colon — went through it.

- **One new routine, one decision at the operator.** `LBL_CAT` (mirroring the runtime's own
  concatenation) takes two objects in `rcx`/`rdx`, allocates `8 + n1 + n2 + 1`, writes the count
  word and copies both byte ranges in order. `expr_sum` decides once, from the text of the chain,
  whether the left side is a `str`, and asks the same question of each right operand: two strings
  meet through `+` and the answer is a new string, everything else is arithmetic exactly as before.
  The knowledge that a symbol holds a string already existed (`sym_str`, one word per variable,
  because `{}` has to know which printer to call); this uses it for the operator as well.

- **The gate got two checks, both three-engine.** `"ka" + "rat"` plus a three-term chain plus an
  empty string plus `arg(0) + "/" + arg(1)`: stage 0 and stage 1 print the two lines the
  interpreter prints, word for word. 39/39 -> 41/41.

- **Nothing else moved.** The fixpoint is 275,968 B and stage 1, stage 2 and the C route's stage 1
  are the same bytes; `karatc` still compiles to 167,936 B and its `stage1.c` is still 90,734 B.
  The compiler is 4,196 lines and 137 functions (`12 § 8.11` still lists what it does not do:
  warnings, separate compilation, a linker of its own, a type pass).

## v0.28 — the read is checked, and `byte_at` is the one read that is not

v0.27 closed the store. The read was the last named deviation in `12 § 8.11`: `a[i]` in an image
`karatn` wrote was a plain load, so reading past the end returned whatever followed the object,
while both `tools/karat` engines printed `E-0700` and exited 70. It is closed the same way the
store was — one test, one routine, the interpreter's sentence — and the interesting part is the
one load that *isn't* checked.

- **`a[i]` is checked; `byte_at` is total.** The language has two ways to read an indexed value and
  they answer an index off the end differently on purpose (`01 § 19`): `a[i]` is an obligation,
  `byte_at(b, i)` is a question with an answer, `0`, on both ends. The direct backend now emits a
  test for the first and a call to a new total reader (`LBL_BAT`, mirroring `rt_byte_at`) for the
  second. Gate: a read at 3 of a `zeros(3)` prints
  `error[E-0700]: index 3 is out of bounds for length 3` and exits 70 from the interpreter, from a
  stage-0 image and from a stage-1 image, *after* the line before it printed; `byte_at("abc", 0)`,
  `(…, 3)` and `(…, -2)` print `97 0 0` in the interpreter and in an image. 37/37 -> 39/39.

- **Which is why it took a version.** The compiler's own parser ends every loop on
  `byte_at(src, len(src)) == 0` — deliberately one byte past its data — so checking every load
  would have refused the idiom the compiler is written in. Teaching the backend the difference
  between the two forms, rather than adding a check to both, is what made the read check possible
  without a rewrite of the parser.

- **A harness bug, found by an image that got bigger.** `bootstrap/karatn.ps1`'s stdin form used
  `Start-Process -RedirectStandardInput`, which deadlocks once the child's image no longer fits the
  pipe buffer — it had been passing by luck, and the growing image spent that luck. The compiler
  named by an argument finished the same job in 0.85 s while the harness waited 120 s and killed
  it. The launcher is `cmd /c … < src > image 2> err` now: same compiler, same stdin, same files,
  and no flake.

- **Counts.** `karatn` 4,032 -> 4,078 lines / 135 -> 136 functions; its fixpoint 258,048 ->
  264,704 B; stage 0 214,016 B (direct) and 372,359 B (C route); `karatn` on `karatc` 166,400 ->
  167,936 B; `karat native karatc` and `stage1.c` unmoved at 140,288 B and 90,734 B; census 42
  files / 71,645 tokens / 556 items / 419 functions / 6,183 statements, 0 mismatches.

All nine gates green: check 20/22 0/0; run.ps1 6/6; diff 42/71,645/0; shape 42/556/0; census
42/419/6,183/0; selfhost fixpoint + 4/4; proofs 108/0; native 22/22; karatn 39/39.

## v0.27 — the trap says what it is, and a store off the end is a trap

v0.26 named one deviation in the last section of `12`: an image `karatn` wrote refused an index
off the end with status 70 and no words, because the compiler had no way to print `E-0700`, and
its `a[i] = v` did not check at all — a store past the end wrote into whatever followed the
object. Both are gone. The three engines now print the same sentence, on the same stream, with
the same status.

- **A trap printer built from nothing.** `karatn` has no string constant it can hand a *generated
  program*: its literals index the source it is reading. So the trap routine assembles the line in
  its own stack frame at run time — `error[E-0700]: index `, ` is out of bounds for length ` and a
  newline as byte stores, then two calls to the same decimal printer `{}` uses, one `WriteFile` per
  stretch on `GetStdHandle(-12)`. `tests` now run one program through `karat run`, an image from
  stage 0 and an image from stage 1 and assert all three print
  `error[E-0700]: index 3 is out of bounds for length 3` and exit 70; `set_byte` gets the same
  treatment at index 9 of a four-byte buffer. `bootstrap/karatn.ps1`: 35/35 → **37/37**.
- **`a[i] = v` and `a[i] op= v` check the index.** One routine, called with the index in `rcx` and
  the length word in `rdx`, compared **unsigned** (`jb`) so a negative index fails the same test a
  too-large one does, and entered without a pair of labels per store site. A store past the end now
  refuses instead of writing.
- **A latent bug found by the new caller.** The number printer loaded the stream from `rax` while
  its comment said `rdx` — `mov [rbp-24], rdx` was encoded with register field 0. Every existing
  caller held the same handle in both registers, so nothing noticed; the trap printer is the first
  one that does not, and its digits went to a wild handle (one engine crashed, the other printed
  the sentence with both numbers missing). Fixed at the encoding, with the story in the comment.
- **Reads are still unchecked, and named.** `a[i]`/`s[i]` are plain loads in `karatn`'s images.
  The check would be the same routine, but this compiler's parser reads the terminator at
  `byte_at(src, len(src))` — index `len` of an object whose length word is `len` — so a checked read
  would refuse the idiom every one of its loops ends on. Len-guarding the parser comes first; that
  is written down in `12 § 8.11` rather than claimed as done.
- Counts: `bootstrap/karatn/src/main.krt` 3,902 → **4,032 lines**, 129 → **135 functions**, 47 → 48
  goals; the karatn fixpoint 246,272 → **258,048 B**; stage 0 (direct) 211,968 B with 207,910 B of
  x86-64, stage 0 (C route) 370,774 B; `karatn` on `karatc` 164,351 → **166,400 B**;
  `karat native karatc` unchanged at 140,288 B and `stage1.c` unchanged at 90,734 B; census
  **42 files / 71,315 tokens / 553 items / 418 functions / 6,151 statements**, 0 mismatches; the
  eight other gates unmoved (`check` 20/22, `run.ps1` 6/6, `selfhost` fixpoint + 4/4, `native`
  22/22, `proofs -Fuzz 30` 108/0).

## v0.26 — `karatn` compiles `karatc`, and the chain closes

v0.25 left one sentence standing: the compiler written in Karat reproduced *itself*, which is a
statement about a 3,902-line subset compiler and not about the compiler this repository ships. The
real one, `bootstrap/karatc` (2,419 lines, three passes, a Pratt parser, a type pass and a C
emitter), could only be built by the C backend — so self-hosting still began with a C compiler.
This delivery removes that: `karatn` compiles `karatc`, and the C it writes is byte for byte the C
`karat build` writes.

- **`karat native bootstrap/karatc`** — 140,288 B, 89 functions, 132,122 B of x86-64, no `cc`.
  **`karatn` on `karatc/src/main.krt`** — a 164,351-byte PE32+. That compiler's output on
  `n10-primes` is 2,044 B and on its own source 90,734 B, both identical to the C-built `karatc`'s,
  and `cc` on the second reproduces it byte for byte. `bootstrap/karatn.ps1`: 30/30 → **35/35**.
- **Five parameters and beyond.** Both direct lowerings stopped at four because Win64 has four
  argument registers. The rest go on the stack — the caller writes `[rsp+32+8(i-4)]`, the callee
  reads `[rbp+48+8(i-4)]`: the return address, the 32-byte shadow space, the pushed `rbp`. The
  first attempt read `[rbp+16+…]` and answered `1234000` for `1234567`; `karatc`'s emitter reaches
  arity 7, which is what made the refusal a defect rather than a boundary. `tests/native/n21-args5`
  is the fixture (six, seven and ten parameters, plus calls whose stack arguments are themselves
  calls).
- **`a[i] op= v`** for all five operators, in the evaluator's siblings: the direct backend reads
  through the bounds check, applies the trap-checked arithmetic, and stores back, so an index off
  the end traps before anything is written. `karatn` does the same in place, with its existing
  unchecked index (a named deviation, `12 § 8.11`). `tests/native/n22-compound`.
- **`substr(s, from, to)`** in `karatn`: three arguments, three clamps, one allocation, a byte copy,
  a NUL. The evaluator and `cgen.rs` had it since v0.13; this compiler had never needed it until it
  had to compile a compiler that slices its own source.
- **A `str`-returning call is a `str`.** `karatn` decides string-vs-number from a flag written at
  every `let` and every `=`, and it had no way to know what a function answers. When the karatn-built
  `karatc` printed the token text it had just sliced out, the flag said "number" and the `.c` came
  out full of `fn_126222336`. `S_FN` is four words per function now; the fourth says the return type
  is `str`, and `expr_is_str` asks it when a name it cannot find is followed by `(`.
- **A typed `const`** (`const SYM: i64 = 16;`) parsed, and **`==` at the start of a statement** is no
  longer read as an assignment. The second is a real defect in `karatn` that its own source never
  triggered: `assign` was "the next byte is `=`", and `==` begins with `=`.
- **`bootstrap/karatc/src/main.krt`**: `args()` + `for` became `arg(0)` + a `len == 0` check (the
  direct subset has neither a string array nor `for` over one), and `ty_of` stopped calling `arg` an
  `i64` — it answers a `krt_str`, which `gcc` had been reporting as
  `int64_t path = krt_arg(0)` in the C path since the builtin landed.
- Counts: `tests/native` 20 → **22** fixtures (105,472 B of image); census **42 files / 70,473
  tokens / 539 items / 412 functions / 6,080 statements**; `tools/karat` 13,303 lines
  (`native.rs` 2,937); `karatc`'s `stage1.c` **90,734 B** (was 93,804), stage 2 313,308 B, the
  fixpoint hash `7FB061912C14CCC3…`; the karatn fixpoint 246,272 B (was 198,656 — 129 frames are
  now wide enough for stack parameters).

## v0.25 — `exit`, and a driver that says no

v0.24 ended with a compiler that could write its own image and still exit 0 after refusing a
program. `make` would have read that as a success that produced no file, and the gate could only
check "wrote no image", not "said no".

- **`exit(code)`** is a builtin in all three engines and in `karatn` itself: stop the process with
  this status, flushing both streams first, and answer `i64` so `return exit(65);` typechecks. It
  is the second half of the driver's interface — `fn main() -> i64` can only answer at the end, and
  a compiler that has already printed why it is refusing a program has to answer then.
- **`karatn` now has three statuses**: 65 (data error) for source it cannot parse and for source
  with no `main`, 73 (cannot create) for an image path that cannot be opened, 0 only when an image
  was written and verified. `bootstrap/karatn.ps1` asserts 65 at stage 0 *and* stage 1 and 73 for
  the unwritable path: 29/29 → **30/30**.
- **`tests/native/n20-exit`** is the fixture: a function that prints a refusal and calls `exit(3)`
  from inside a nested call, with a `println!` after it that must never appear. Expectation written
  before the tool ran (`ok: 5`, `negative: refusing`, status 3); `tests/native.ps1` 19/19 → **20/20**
  over 93,184 B of image, and `karat build` prints the same two lines and exits 3.
- The engines differ in *where* the flush happens and agree on what comes out: the evaluator
  flushes both streams because Rust's `process::exit` would not, the `c` runtime flushes because
  `exit` does not, and the direct backend has nothing to flush — every write there is a
  `WriteFile` with no buffer behind it. That is the same reason the byte-for-byte output check can
  exist at all (`12 § 8.8`).
- The value is passed through unchanged in all three; the platform keeps its low eight bits. No
  clamp here, because a status is a byte wherever a build system reads it, and inventing a range
  would be a third meaning.
- `docs/01 § 19`, `docs/11 § 4`, `docs/12 § 3`, the parity table in `§ 8.8` and `§ 8.11` name the
  builtin and the three statuses. `bootstrap/karatc/krt_runtime.h` regenerated (937 lines).

## v0.24 — `bytes`, and the compiler writes the file it names

v0.23 ended with a sentence that named the blocker instead of working around it: `karatn` wrote
its image to stdout because the language had no mutable byte string to hand `write_file`. This
delivery is that decision, taken and carried through three engines.

- **`bytes` is a type, not only a constructor.** `bytes(n)` gives *n* bytes (`n < 0` is none),
  `len(b)` is the count, `byte_at(b, i)` is byte `i` (`0` outside, like a `str`),
  `set_byte(b, i, v)` stores `v & 255` and traps with `E-0700`/70 outside — the `a[i] = v` rule —
  `write_bytes(path, b, n)` puts the first `n` bytes at a path and answers the count (`0` when the
  path cannot be created, `n` clamped to `len`), and `read_bytes(path)` reads a whole file with
  its real length. `bytes` also works as a parameter type, which is what a compiler's `build`
  function needs.
- **`read_bytes` was forced by a fixture, not invented.** `n19-bytes` first read its own output
  back with `read_file` and got `back 2 77 90 0` from the `c` engine against `back 4 77 90 44`
  from the other two: `krt_str` is measured with `strlen`, so a `0x00` in the middle ends the
  string there. A binary file always contains one. The fix is a second builtin, not a mask.
- **`karatn` builds its image in `bytes(2097152)`** (it was `zeros`, eight bytes per byte), writes
  it with one `write_bytes(out, M, total)` when a second argument names a path, and falls back to
  the byte-at-a-time pipe form when there is none. `karatn src.krt out.exe` — no shell, no
  redirection. The compilers it produces do the same, so the fixpoint now includes the writer:
  stage 1, stage 2, stage 3 and the `c` backend's product are **198,144 bytes, identical**.
  `bootstrap/karatn.ps1` is **29/29**, with two new assertions on the form that names its output.
- **Three bugs found by that work, all in `karatn`'s new lowerings**, and each is a comment in the
  source: `n <= len` written as a `CC_LE` that does not exist (`x_cmp` + `CC_GE` is the form the
  encoder has), a `mov r, [rbp+disp]` whose ModRM used `mod=01` with a four-byte displacement
  (stage 1 died on `ff ff ff` inside `.text`; `133 + (r&7)*8` is `mod=10`), and `rt_bytes_new`
  computing `n + 16` in `RAX` while `VirtualAlloc` reads `RDX` — which only `bytes(0)` could
  reach. The third is why the fixture tests an empty buffer.
- `tests/native/n19-bytes` is the fixture: fill, `len`, an out-of-range and a negative `byte_at`,
  a masked `300`, `write_bytes` with an honest count, with an over-long count (clamped), a
  `read_bytes` round trip, a path that cannot be created, and `bytes(0)`. `tests/native.ps1` is
  **19/19** over 89,600 B of image, and the same program through `karat build` prints the same
  lines.
- One named deviation: `karatn`'s own `set_byte` traps by exiting 70 with no message, because it
  carries no `E-0700` printer and its `a[i]` was already unchecked. The two `tools/karat` engines
  print the line. Same status, different stderr (`12 § 8.11`).
- `docs/01 § 19` is the normative section; `docs/11 § 4`, `docs/12 § 3`, the parity table in
  `docs/12 § 8.8` and `docs/12 § 8.11` name what each engine does. `bootstrap/karatc/krt_runtime.h`
  was regenerated (925 lines) in the same change, because the C runtime changed.

## v0.23 — a program can write a file, and the third engine has to agree

`read_file` existed in all three engines; `write_file` did not exist at all, which meant a Karat
program could read a source file and not write a result. A compiler's output is the result.

- `write_file(path, s) -> i64` — the byte count, or `0` when the path cannot be written. Failure
  is a number because the caller is a driver: `cannot write out.exe` is something a driver reports
  and decides about, not something that unwinds through a compiler with no handler.
- The evaluator writes with `std::fs::write`, the `c` backend with `fopen("wb")`/`fwrite`, the
  direct backend with `CreateFileA(GENERIC_WRITE, CREATE_ALWAYS)`/`WriteFile`/`CloseHandle` on a
  112-byte frame whose stack arguments do not collide with its locals.
- `tests/native/n18-file` is the fixture: it writes seven bytes, reads them back and prints the
  first one, then asks for a path in a directory that does not exist and must print `0`. The
  expectation was written down before the tool ran. `tests/native.ps1` is **18/18** over 82,432 B
  of image, and the same program through `karat build` prints the same three lines.
- `docs/11 § 4`, `docs/12 § 3` and the parity table in `docs/12 § 8.8` name the builtin and what
  each engine does with it.
- Not done, and now the shape of the next step rather than a guess: `karatn` still writes its
  image to stdout, because an image lives in its `[i64]` buffer one byte per word and the language
  has no mutable byte string to hand `write_file` — that is a language decision (`01`), not a
  lowering detail.
## v0.22 — the compiler opens the file it was told to compile

`karatn` could reproduce itself only because a shell handed it its own source on stdin. That
makes the fixpoint interesting but the compiler unusable: every real compiler is told *which
file* to compile, and a filter that can only read the pipe cannot say what it read. This
delivery gives it a driver's interface — `karatn src.krt > out.exe`, no `<` in sight — and the
fixpoint still holds, from the same compiler, byte for byte.

- **Three imports and a re-laid import table.** `CreateFileA`, `CloseHandle`, `GetCommandLineA`.
  The import lookup table and the IAT each go from 5 entries to 8 (`ILT_SIZE` 48 → 72), and the
  hint/name block from 68 to 114 bytes, because every `IMAGE_IMPORT_BY_NAME` starts at an even
  offset and the new names are 12, 14 and 18 bytes wide. The object table's base is unchanged.
- **Three runtime routines, emitted as instructions like everything else.** `kreadfile`
  (`VirtualAlloc`, `CreateFileA` with `GENERIC_READ` / `FILE_SHARE_READ|WRITE` / `OPEN_EXISTING`,
  `ReadFile`, `CloseHandle`; a `-1` handle answers an **empty string**, so an unreadable path is
  `len(s) == 0` and not an exception), `karg` (a quote-aware split of `GetCommandLineA`, the same
  algorithm as the evaluator's, which is how the two engines agree on what an argument is), and
  `kwstr` (a string object's bytes, with its own length word).
- **`read_file(x)` and `arg(i)` are lowered** by `karatn`, so the compiler's own driver is written
  in the language it compiles: `let a0 = arg(0); if len(a0) > 0 { read_file(a0) } else { read_stdin() }`.
- **`{}` works on a string now**, which needed one fact this compiler did not have: whether a slot
  holds a string or a number. `S_SFLAG` is one word per variable, written at every `let` and every
  plain `=` from the shape of the right-hand side and read once in `stmt_print` to choose `kwstr`
  or `kput`. No type pass, one bit — and the number that prints as `a0 []` now prints `a0 [one]`.
- **`bootstrap/karatn/examples/args-file.krt`** — the driver's two halves from the generated side:
  `arg(0)` names a 14-byte file, `arg(1)` is `two words` (so the split has to respect quotes),
  and a path that names nothing must print `missing 0`.
- **`bootstrap/karatn.ps1` grew to 27/27**: the fixpoint (182,784 B), the *same* image from the
  argument form as from the pipe, both backends' compilers writing the same image, the six
  fixtures, `stdin-echo`, `args-file`, and two refusals. Its total is counted, not hardcoded.
- **One engine bug, fixed in `tools/karat/src/native.rs`.** `arg(0)` in the direct backend was the
  program's own path (its counter started at 0 with `argv[0]`), while the evaluator and the `c`
  backend count from the first user argument. A program that printed its arguments said the
  length of `...\karatn.exe` where a filename was expected. `rt_arg` now starts its counter at
  `-1` and takes `rcx < 0` as "no such argument"; the ABI is "argument *i* is the one the user
  typed *i*-th", and all three engines mean it.

## v0.21 — an image compiled by `karatn` reads the pipe

The fixpoint rests on one fact that had only ever been exercised by the compiler itself:
`karatn` reads its own source from stdin. Nothing checked that a *generated* image does the same,
so a compiler whose `read_stdin` lowering was wrong could still reproduce itself, because it
would be wrong the same way at every stage.

- **`bootstrap/karatn/examples/stdin-echo.krt`** — reads stdin, prints `len {}`, then counts the
  newlines in it. Five bytes (`a\nbc\n`) must give `len 5` and `newlines 2`. The expectation was
  taken from `karat run` first, then from the `karatn`-built image, and only then written into
  the gate.
- **`bootstrap/karatn.ps1` is 18/18**: the new check compiles the fixture with stage 0, runs the
  image with the five bytes redirected in, and compares stdout byte for byte.
- Nothing else changed; the fixpoint is still 144,896 bytes from both backends.

## v0.20 — the fixpoint does not depend on one backend

v0.19 showed that `karatn` reproduces itself. That is a statement about *one* compiler writing
the same bytes twice, and it cannot see a backend that corrupts bytes on the way out. This
delivery compiles the same compiler with **both** backends and compares the images:

```
karat native bootstrap/karatn   -> 137,216 B   -> k0  -> image 144,896 B
karat build  bootstrap/karatn   -> 334,882 B   -> c0  -> image 144,896 B
                                                   k0's image == c0's image, byte for byte
```

- **The bug that check found.** `karat build bootstrap/karatn` had never been tried — the file
  declared `const S_CONST` and `const S_CAP` twice, which `karat check` accepted and `cc`
  rejected with two `C_S_CONST` definitions. With that fixed, the C-built compiler wrote
  `empty.krt`'s 2,048-byte image as **2,049 bytes**, and its `.text` had `0x0D` before every
  `0x0A`: the `c` runtime's `write_byte` used `fputc` on `stdout`, and a Windows text-mode
  stream inserts a carriage return before every newline. Every offset after the first newline
  byte had moved. `main` now calls `krt_binary_stdout()` (`_setmode(_fileno(stdout),
  _O_BINARY)`), which is what the evaluator and the direct backend already did.
- **`bootstrap/karatc` emits the same line**, or its own fixpoint breaks by 2,869 bytes: stage 2
  would run in text mode and write its `.c` back with CRLF. `stage1.c` is 91,013 bytes now
  (93,804 with the CRs), and `bootstrap/selfhost.ps1` is green again.
- **`bootstrap/karatn.ps1` grew to 17/17** in the process: stage 0 built by `karat native`,
  stage 0 built by `karat build`, the two images compared, then the fixpoint and the six
  fixtures as before.
## v0.19 — the fixpoint: `karatn` compiles `karatn`

`karat native bootstrap/karatn` gives a 137,216-byte compiler; that compiler reads its own
2,700-line source and writes a 144,896-byte PE32+ image with no C in the path; running *that*
image on the same source writes the same 144,896 bytes, byte for byte. Stage 1 equals stage 2,
which is what makes "Karat compiles Karat" a measurement rather than a diagram.

- **`bootstrap/karatn.ps1`** is now a ninth gate and takes the compiler's own interface: source
  on stdin, image on stdout. Fifteen checks — stage 0 built, the fixpoint, six fixtures compiled
  three ways (stage 0, 1, 2) to the same image, PE32+ headers, each fixture run and compared
  byte for byte against an expectation taken from `karat run`, and two pieces of bad source
  refused at both stages. Prints `karatn: 15/15`.
- **Four bugs**, each found by planting an `eprintln!` and reading which line printed last:
  the array index was scaled by 1 instead of 8 (`0x10` SIB byte on the `[i64]` path, so only
  constant indices — folded into the displacement — read the right word); `return` in `main`
  emitted `leave; ret` and returned into the PE entry stub, where this box's injected sandbox
  DLL blocks forever (`S_INMAIN` now routes it to `ExitProcess(0)`); statement dispatch treated
  any `[` as the start of `a[i] = v`, so `a[0] & 255` as a tail expression was a parse error
  (`index_store_at` requires a lone `=` after the brackets); `sym_find` scanned forward, so a
  block's own `let` read the outer variable's slot (newest-first now).
- **`bootstrap/lexer`'s item grammar** counted `>>` as two closers in *every* balanced group, so
  a `>>` inside a function body ended the body early and swallowed the item after it — five
  functions were missing from the item census of `bootstrap/karatn/src/main.krt`, which is why
  `bootstrap/shape.ps1` had been red. `skip_balanced` applies that rule only inside `<..>`.
- **`read_stdin`** is a builtin in `tools/karat` (`native.rs` and `interp.rs`), because the
  compiler has to read its input from a pipe and the subset has no `open`.
## v0.17 — karatn gains memory: `[i64]`, `str` values, and five builtins

A Karat value that is not a number is a pointer at machine level, and both shapes share one
layout: `[u64 len][elements...]`. That is the same object the interpreter builds, so one set of
loads serves both.

- **`zeros(n)`** allocates `8 + 8n` bytes with `VirtualAlloc(0, size, MEM_COMMIT|MEM_RESERVE,
  PAGE_READWRITE)` — a fourth import, one more hint/name entry, and pages the loader already
  zeroed, so nothing is memset. The count lands in word 0.
- **`len(x)`** is `mov rax, [rax]`; **`byte_at(s, i)`** is `movzx eax, byte [s + i + 8]`;
  **`a[i]`** is `mov rax, [a + i + 8]`; **`a[i] = v`** is `mov [a + i + 8], rcx` with three
  values parked in spill slots first.
- **A string literal is now an expression**: `lea rax, [rip + obj]`. That is what makes
  `let s = "hello"; len(s)` and `byte_at(s, 1) == 101` possible.
- **`write_byte(b)`** is a routine of its own, because `WriteFile` wants an address and the
  argument arrives in `rcx`.

Three bugs, all found by running the thing:

1. **`[rsp+32]` and the buffer were the same address.** The 5th argument slot of `WriteFile`
   sits 32 bytes above `rsp`; the digit buffer of `kput_i64` and the byte of `kwrite_byte` were
   at `rbp-64` with a 96-byte frame, which is exactly `rsp+32`. `write_byte(65)` printed `0`.
   Both frames are now 128 bytes and both buffers clear the slot.
2. **`sub rsp, imm8` sign-extends.** `48 83 EC 80` subtracts *minus* 128 — it moves `rsp` up
   into the caller's frame. `prologue` used the `imm32` form and was right; the new routine used
   `imm8` and was not. It is `48 81 EC 80 00 00 00` now.
3. **A type in a parameter list is not an identifier.** `fn fill(a: [i64], n: i64)` made the
   parser stop at `[`; the type is skipped to the next `,` or `)` instead of being read.

`bootstrap/karatn.ps1` is 8/8. `examples/memory.krt` fills five elements, sums them (30), reads
`a[4]` (16), asks `len("hello")` (5) and `byte_at("hello", 1)` (101), and writes a raw `A` — all
byte for byte. `karat check` 20 crates 0/0, `tests/native.ps1` 17/17, `tests/run.ps1` 6/6.

What is still missing before `karatn` compiles `karatn`: `read_file`, `arg`, `eprintln!`, and a
format string with more than one `{}`. Those are the last three items, and they are all I/O.
## v0.16 — karatn gains branches, loops, functions and calls

The Karat-written compiler now compiles programs that are programs: `fn` with parameters and a
return value, `if`/`else`, `while`, `loop`, `break`, `continue`, `return`, calls (including
recursive ones), and the comparison, logical and equality operators. The grammar at the top of
`bootstrap/karatn/src/main.krt` is the specification; it is printed there so it can be diffed
against the parser rather than believed.

```text
program := ("fn" name "(" params ")" ["->" type] block)*
params  := [name [":" type] ("," name [":" type])*]
stmt    := "let" "mut"? name "=" expr ";"
         | name "=" expr ";"
         | "if" expr block ("else" (block | "if" ...))?
         | "while" expr ["invariant" block] ["decreases" block] block
         | "loop" block | "break" ";" | "continue" ";" | "return" [expr] ";"
         | ("print" | "println") "!" "(" ... ")" ";"
         | expr [";"]
expr    := or ; or := and ("||" and)* ; and := cmp ("&&" cmp)*
cmp     := sum (("<"|"<="|">"|">="|"=="|"!=") sum)*
sum     := term (("+"|"-") term)* ; term := unary (("*"|"/") unary)*
unary   := "!" unary | "-" unary | prim
prim    := number | name | name "(" [expr ("," expr)*] ")" | "(" expr ")"
```

- **Calling convention.** Arguments go in `rcx`, `rdx`, `r8`, `r9` — four, no stack arguments —
  and the answer comes back in `rax`. Each function gets a fixed 1024-byte frame, so recursion
  costs 1 KB per level. `invariant`/`decreases` clauses are parsed and skipped: they are proof
  obligations, not run-time work.
- **`expr_call` evaluates arguments into spill slots first**, then loads the four registers, so a
  call inside an argument cannot clobber an earlier one.
- **`while` is `mark(continue); test; jz(break); body; jmp(continue); mark(break)`**, and a loop
  stack in the state array holds the two labels a `break` or `continue` needs at this depth.

Two bugs this delivery found, both of the kind only running finds:

1. **Frame slots were addressed with a positive displacement.** `mov [rbp+off]` reads *above* the
   frame, into the caller's; v0.15's examples passed anyway, which is exactly why the sign was
   never questioned. Every slot is now `[rbp-(128+8*i)]`, negative by construction.
2. **`GetStdHandle` overwrote the first parameter.** The prologue stored `rcx` into slot 0 *after*
   calling it, so `fib(n)` computed with the console handle as `n` and recursed until the stack
   faulted. Parameters are now stored before anything is called.

`bootstrap/karatn.ps1` is 7/7: `empty`, `strings`, `expr`, and `control` — recursive `fib(10)` =
55, `sum_to(100)` = 5050, a `loop` with `continue`/`break` summing 18, three classifications, and
a `while` printing `012!` — all byte for byte, plus a refusal that writes no image.

Still missing before `karatn` can compile `karatn`: `[i64]` values and indexing, `str` values
beyond literals, and the builtins the compiler itself uses (`len`, `byte_at`, `substr`,
`read_file`, `zeros`, `arg`, `write_byte`, `eprintln!`).
## v0.15 — karatn learns expressions

`bootstrap/karatn` is the compiler written in Karat that emits x86-64 and a PE32+ image with no C
and no `cc` (v0.14: string literals only). This delivery gives it variables and arithmetic, which
is what any real program — including itself — starts with. The language it accepts is now:

```text
stmt := ("let" "mut"?) name "=" expr ";"
      | name "=" expr ";"
      | ("print" | "println") "!" "(" ( str | "{}" "," expr ) ")" ";"
expr := term (("+" | "-") term)*
term := prim (("*" | "/") prim)*
prim := number | name | "(" expr ")" | "-" prim
```

- **A symbol table in the state array.** Names are stored as source ranges and compared byte by
  byte; a name resolves to a frame slot, and every local lives at `rbp - (128 + 8*slot)`, above
  the shadow space this time.
- **A spill slot per nesting level.** `a + b` evaluates the left side, parks it in the frame,
  evaluates the right side into `rax`, moves it to `rdx` (or `rcx` for `imul`/`idiv`), reloads the
  left side, and applies the operator. The frame is a fixed 1024 bytes, so the slot is a number
  the compiler computes without a stack.
- **`kput_i64`, emitted once.** `println!("{}", x)` needs a decimal printer at run time: fifteen
  instructions that divide by ten, build digits backwards into a 24-byte frame buffer, and finish
  with a single `WriteFile`. It is emitted at the front of `.text`, so the entry point is
  `0x1000 + S[S_MAIN]` rather than a fixed `0x1000` — the gate now checks the entry is inside
  `.text` instead of at its start.
- **Two more fixup kinds.** `call rel32`, `jmp rel32` and `jcc rel32` are patched from a label
  table after every function has been emitted, so a call may name a label that does not exist yet.
  The number printer is the first user of that, and control flow will be the second.

`bootstrap/karatn.ps1` is now 6/6: `empty`, `strings`, and `expr` (precedence, parentheses,
unary minus, division, reassignment) print byte for byte what they should, and `while` is still
refused with a check number and no image. `karat check` on 20 crates stays 0/0, `tests/native.ps1`
17/17, `tests/run.ps1` 6/6.

What this does not do yet: branches, loops, functions other than `main`, calls, arrays, and
`str` values. `karatn` still cannot compile `karatn`; that is the next delivery, and it needs
exactly those four things.
## v0.14

**A compiler for Karat, written in Karat, and the byte channel it needed**

`bootstrap/karatn` is a compiler written in Karat that emits x86-64 and a PE32+ image directly.
Its first stage accepts exactly this language and nothing else:

    program := "fn" "main" "(" ")" block
    block   := "{" (print | println)* "}"
    print   := ("print" | "println") "!" "(" string ")" ";"

and it produces a 2,048-byte console executable that runs and prints. `bootstrap/karatn.ps1` is
the ninth gate: it builds the compiler with the direct backend, compiles both examples, checks
each image is a PE32+ console executable with `.text` at RVA `0x1000`, runs them and compares
the bytes, and checks that source it cannot parse is refused with no image written. **5/5.**

Three language and runtime facts came out of building it, and none of them were optional:

- **`write_byte(b)`**, in the interpreter, the C backend and the direct backend. A `str` is
  text: `\xNN` is a code point, so `"\x86"` is the two bytes `C2 86` and a program made of `str`
  values alone cannot produce an image. `write_byte` is the missing half of `byte_at`, and it is
  what the compiler writes every byte of its output through. Measured: the three engines agree
  byte for byte on `tests/native/n17-bytes`.
- **`substr(s, a, b)`** in the direct backend, clamped the way the interpreter clamps it, so a
  compiler can cut a token out of a literal without a 256-way branch.
- **`rt_read_file` wrote its NUL at `obj + size` instead of `obj + 8 + size`**, which silently
  zeroed the byte at index `size - 8` of every file read. A 43-byte source file read correctly
  except at index 35. This is the bug that made the first real compiler run fail, and the gate
  that would have caught it (`n17`) did not exist yet.

Seven bugs in the emitted PE, found by running it (`docs/07` Pass 36): machine type `0x8674`
instead of `0x8664`; entry point written as `0` instead of the RVA `0x1000`; RIP displacements
that were addresses rather than distances, and then distances that forgot `.text`'s `0x1000`;
hint/name entries with one byte of slip because `GetStdHandle` is twelve letters, not thirteen;
the fifth argument of `WriteFile` never spilled to `[rsp+32]`; and a 32-byte frame whose locals
sat in the shadow space the callee owns, so the second write in a program wrote nothing.

Gate totals for this state: `karat check` 20 crates / 22 files / 0 errors / 0 warnings;
`tests/run.ps1` 6/6; `tests/native.ps1` **17/17** (77,824 B of image); `bootstrap/karatn.ps1`
5/5; `bootstrap/selfhost.ps1` (the C route) unchanged.

**What this is not yet:** `karatn` does not compile `karatn`. It has no lexer, no parser beyond
the pattern above, no expressions, no names, no control flow, no calls. The bootstrap is one
step in: a Karat program that emits Karat-designed machine code, compiled by the Rust backend.
Self-hosting needs the rest of the language in `karatn` first, and that is the next delivery.

## v0.13 (previous repository state)

**The direct backend learns `str` values, `[i64]` tables and `read_file` — the four things a
compiler needs to read its own source**

- **A `str` is one word: the address of `[u64 length][bytes…][NUL][pad]` in `.rdata`.** So `len`
  is a load, `byte_at` is a load with a bounds test that answers `0` outside the string exactly
  where `karat run` does, `==`/`!=` compare contents through a runtime loop rather than
  addresses, and a `str` parameter or return value needs no convention beyond "one register".
  `n14-strings` prints a literal, a file, a computed sum of bytes, a `str` parameter, a `str`
  return value and a `str` comparison, and all three engines agree.
- **`[i64]` is `[u64 length][words…]` from `VirtualAlloc`**: zeroed by the OS, never freed.
  `zeros(n)`, `a[i]`, `a[i] = v`, and `[i64]` as a parameter and a return type. An index outside
  the table prints ``error[E-0700]: index 3 is out of bounds for length 3`` and exits **70** —
  the interpreter's own message and status (`n16-bounds`).
- **`read_file(path)`** through `CreateFileA`/`GetFileSizeEx`/`ReadFile` on a `VirtualAlloc`
  buffer, with the NUL that a path needs emitted after every literal. A failure prints
  `karat: cannot read `path`` and exits 1.
- **The runtime and the import table are records of what a program calls.** `call_import` adds a
  name on first use, and `runtime()` emits `rt_str`, `rt_read_file`, `rt_zeros`, `rt_arg` and the
  three table routines only when the program reaches them — so a `hello` does not pay for a
  compiler's file reader. Imports per image: 3 … 8. This is why the functions are now emitted
  *before* the runtime, an order that is commented where it happens.
- **`arg(i)`**: one command-line argument as a `str`, split out of `GetCommandLineA` with quotes
  honoured (a Windows path with a space in it is not an edge case). A compiler written in Karat
  needs to be told which file to compile, and this is the smallest thing that answers it.
- **`tests/native` is 16 fixtures and 73,216 bytes of image** (was 86,528 before the runtime became on-demand; 47,616 at thirteen fixtures), code 963 …
  3,965 B per image. The gate now runs each fixture **with the crate as its working directory**,
  which is what makes `read_file("Karat.toml")` a portable expectation.
- **Five real bugs, all found by running the thing** (`07 § Pass 35`): a `str` object handed to
  `CreateFileA` starting with its own length word; `write_literal`, `rt_bool` and the fault
  messages writing the length prefix to the terminal because they still took the address of the
  object as if it were bytes; and the `[i64]` index path reusing `rcx` for the element pointer.
- **`docs/12 § 8.9`** gains the two shapes above, the trap row for `E-0700` and the honest list
  of what a Karat-written compiler for this subset still has to do by hand.

## v0.12

**The direct backend: AST → x86-64 → PE32+, with no C and no `cc` in between**

- **`tools/karat/src/native.rs` (1,656 lines) is a whole backend and nothing else.** An x86-64
  encoder written as small emitting functions (`mov`, `alu`, `imul`, `idiv`/`div`, `setcc`,
  `jcc`, `shl`/`sar` with `cl`, `call`, `lea`), a code generator that keeps every local and
  temporary in the frame (so `rsp % 16` never moves and `call` needs no alignment bookkeeping),
  a two-pass displacement patch, a PE32+ writer (DOS stub, COFF, optional header, two sections,
  import directory, IAT) and a runtime made of instructions rather than of C functions. Three
  kernel32 imports — `GetStdHandle`, `WriteFile`, `ExitProcess` — and no libc, no CRT, no
  unwind tables.
- **`karat native <crate> [--out FILE] [--run]`.** `hello` is 2,560 bytes and takes 0.1 ms to
  encode and write; the largest fixture here is 5,120 bytes. For scale, the same program through
  `karat build` is 93,804 bytes of C and a 343,159-byte executable.
- **`tests/native.ps1` is the eighth gate, and it compares three things**: for each of the 13
  crates under `tests/native`, the interpreter's stdout/stderr/status, the machine code's
  stdout/stderr/status, and a reviewed expectation in `tests/native/expected/`. Any two can
  agree by sharing a mistake; three cannot pass a shared misreading of the language.
- **The subset is a column, not a claim** (`12 § 8.9`): `i64` arithmetic with the trap texts
  copied from the interpreter, the bit operations and shifts with `& 63`/arithmetic `>>`,
  comparisons, short-circuit `&&`/`||`, `if` as a statement and as a value, `while`/`loop`/`for`
  over both range forms, `break`/`continue`/`return`, functions up to four parameters (four
  registers, and a fifth is refused by name), recursion, and `print!`/`println!`/`eprintln!`
  with `{}` over literals, numbers, booleans and `const` strings. Everything else — `f64`,
  `str` values, arrays, structs, methods, closures, `match`, `format!`, `ui` — is refused with
  `E-0001` and a `help:` line that names the section.
- **Four PE bugs that all presented as the same 193**, and the fixture that finds each class of
  regression: an import thunk with bit 63 set (that bit means "by ordinal"), `RELOCS_STRIPPED`
  written into `DllCharacteristics` instead of the COFF `Characteristics`, a `.bss` section with
  `VirtualSize == 0`, and the IAT inside a read-only `.rdata`. The image has no `.reloc`, so it
  loads at its preferred base by design; `12 § 8.9` says why that is the honest choice at this
  size.
- **Semantics that keep one truth.** The exit status is `karat run`'s (0 on success, even when
  `fn main` returns a value — `karat build` keeps C's rule, and `n07-exit` is the fixture that
  will notice when that changes); a trap prints the interpreter's exact wording and exits 1.
- **Not self-hosting, and not claimed to be.** Karat compiles itself through C byte-for-byte
  (`v0.11`, `12 § 7.3`); this backend compiles a subset of Karat to machine code directly. To
  compile `native.rs` with it would take owned strings and a heap, vectors, structs with field
  layout, enums with payloads, methods, and a `Result` error path. `12 § 8.9` lists them as
  sections, not as TODOs.

## v0.11

**Stage 3 of self-hosting: `karatc`, a Karat compiler written in Karat, and the fixpoint gate**

- **`bootstrap/karatc/src/main.krt` (2,416 lines, 89 functions, 44 goals) — a compiler, not a
  census.** It reads one `.krt` file and prints C: lexer, three passes (declarations, prototypes,
  bodies), a Pratt expression parser, a type-inference pass over its own node kinds, lvalue
  emission, format-string lowering and the C naming scheme. `karat build bootstrap/karatc` gives a
  343 KB `karatc.exe` that compiles itself into a 93,804-byte `stage1.c` with an empty stderr.
- **`bootstrap/selfhost.ps1` is the seventh gate, and it is a fixpoint.** Stage 1 (built by the
  Rust backend) emits `stage1.c`; `cc -std=c11 -O2` builds stage 2; stage 2 emits `stage2.c`; the
  two must be **byte-identical** — one 312,937-byte binary reproducing the other exactly. Then
  stage 2 compiles four test programs and each must print exactly its checked-in `.expected`:
  `sum 42 / negative -7 / float 1.5`, `false / 7`, `len2 25 / n 4`, `sum 140`.
- **The backend grew three things a compiler needs,** each of them a documented decision rather
  than a workaround: `[T]` as a struct field, a parameter and a return type (`ty_text`, one
  decision point, `12 § 2`); `[v; n]` expanded at parse time; and `zeros(n)`, heap-allocated, in
  all three engines — because `[0; 98304]` is a *value* and four of them put `fn_main`'s frame at
  1,914,336 bytes, past a 1 MB stack.
- **One real backend bug, found because a compiler needs stderr.** `eprintln!` sent its text to
  **stdout** and only the newline to stderr. `macro_call_slots` now takes `to_err`, and
  `krt_put_*_f` variants write to a `FILE*`.
- **One real emitter bug, recorded as a fact about C.** `(*(int64_t*)(a).p + (i))` casts the
  *sum*; `p` is `const void*`, so GCC scales by one byte. On the compiler's own source it wrote
  `S[0]` where it meant `S[3]`. The fix is `(*((int64_t*)(a).p + (i)))`, and `12 § 8.7` now says
  why — the fixpoint gate could not catch it, because both stages were equally wrong.
- **`karat build --emit-runtime [FILE]`** writes the fixed C runtime the emitted units include, so
  the Rust backend and the Karat compiler share one runtime text and the gate can hash it.
- **License: MIT + NO CLAUDE (`MITNC-1.0`).** `LICENSE` is the whole text, copyright
  `tpeng1977`: MIT-style permission for every person and entity, no rights at all for Anthropic,
  PBC and what it operates, and the text-and-data-mining rights reserved. README gains a
  `## License` section stating the two consequences — it is *source-available, not OSI open
  source* (OSD §5), so GitHub labels the repository `Other`; and it restricts use, not
  inspection, so the fixpoint stays checkable by anyone. CONTRIBUTING says what a contribution is
  offered under; `tools/karat/Cargo.toml` uses `license-file = "LICENSE"`, because `MITNC-1.0`
  is not a valid SPDX id (`LicenseRef-MITNC-1.0` is, and a bare `license = "MITNC-1.0"` would
  make `cargo` reject the manifest). Three review entries that had been waiting on an owner
  decision (R19-11, R20-20, R21-03) close with it (`07` Pass 33).
- **What `karatc` does not compile, by name:** `match`, closures, traits, generics, `enum`, `impl
  Trait for Type` and the `ui` module. Those are refused with a line number, not approximated
  (`12 § 7.3`, `§ 8.8`).

## v0.10

**Stage 2 of self-hosting: the statement grammar, and the four bugs it found**

- **`bootstrap/lexer/src/census.krt` (751 lines) — the statement grammar, in Karat.** The third
  stage after the lexer and the item grammar: it reads the *bodies* stage 1 skipped and prints
  what the Rust AST walk produces, per function — `fn name line stmts lets ifs whiles fors loops
  matches returns blocks assigns exprs`, then `stmts <total>`. Same crate, so the one exe gains a
  third mode, `--census <file>`. The crate is now 3 files / 1,626 lines / 58 functions / 45 goals;
  `karat build` reports 64 proved / 108 kept.
- **`karat census <file>` is the Rust side of that diff** — `StC` plus `census_of(&Program)` in
  `parse.rs`, a `cmd_census` in `main.rs` — and `bootstrap/census.ps1` is the sixth gate: **20
  files, 158 functions, 1,602 statements counted the same way, 0 mismatches**.
- **Four bugs, all found by the second parser.** Constants re-declared across one crate's files
  (one namespace, so the C side saw two `C_K_PUNCT`); a `while`/`fn` head scan that stopped only at
  `{` and therefore took an `ens { .. }` block for the body; a parameter named `req` read as a
  `req { .. }` clause until `peek_p("{")` looked one token ahead; and a `println!` with one `{}`
  too few, which showed up as two lines that looked identical and compared unequal. `12 § 7.2` and
  `07`'s Pass 31 record them; two of the four are *grammar* facts the Rust recursive descent had
  encoded implicitly.
- **What is still not self-hosted, stated as a number.** The census stops at expressions: a
  closure body, an `if` in expression position and a `match` inside a `let` are one expression
  each, on both sides. The rest of the parser needs `enum` lowering in `cgen.rs` and a symbol
  table for the checker (`12 § 6`, `§ 8.8`). `karat` still compiles itself through *statements*,
  not in full, and the three gates are the measure of the gap.

## v0.9

**Stage 1 of self-hosting, `substr`, and `len(str)` becomes bytes for real**

- **`bootstrap/lexer/src/shape.krt` (490 lines) — the item grammar, in Karat.** The second stage
  after the lexer: it scans the same bytes a second time and prints the *item census* a front end
  has after parsing — `kind name line` for every top-level `fn`, `struct`, `impl` and `const`, in
  source order, then `items <n>`. It is the same crate as the lexer (`Manifest::sources` merges
  `src/*.krt`), so one `karat build` produces one exe with two modes: `<file>` for the token
  census, `--shape <file>` for the item census.
- **`karat shape <file>` is the Rust side of that diff**, and `bootstrap/shape.ps1` is the fifth
  gate: it builds the crate, runs both front ends over every `.krt` file under `examples/`,
  `vendor/` and `bootstrap/`, and requires the two censuses to be equal line for line — **19
  files, 143 items, 0 mismatches**. `parse.rs` grew the `line` field on `StructDecl`/`ImplBlock`/
  `ConstDecl` and a `Program::shape()` that sorts the per-category vectors back into source order,
  because an item census is not a per-category one.
- **`substr(s, from, to) -> str`** in both engines — byte offsets, clamped. It exists because a
  front end that reports a name needs the bytes it saw, and the language had no way to get them:
  `byte_at` reads one byte, `split` needs a separator. `12 § 2` and `11 § 4` list it; `12 § 7.1`
  is where it is argued for.
- **`len(str)` is bytes in the interpreter too.** It counted characters while the `c` backend
  used `strlen`, which the lexer diff had already caught (`12 § 7`, finding 2) and the
  interpreter had not been fixed for. Stage 1 could not agree across engines on a source file
  containing `—` until the interpreter changed rather than the test: the spec already said bytes,
  so the engine was wrong.
- **What is still not self-hosted, stated as a number.** The census stops at item bodies: they
  are skipped by brace balance, not parsed. The parser proper needs `enum` and generics lowered,
  the checker needs a symbol table and `Vec<..>`-shaped storage, and `cgen` has neither
  (`12 § 6`, `§ 8.8`). One `enum`/`trait`/`extern`/`macro_rules!` form in the repository sits
  outside the census for that reason, and both gates print the count instead of hiding it.

## v0.8

**Two libraries, four demos, and a `[deps]` that resolves**

- **`[deps] path` now contributes sources.** Until this delivery the table was parsed and
  validated (`E-0601` on a missing path) and then ignored, which made `vendor/` documentation.
  `source_closure` in `main.rs` walks `path` dependencies depth-first, dependencies first, with a
  visited set, and splices every `src/*.krt` into the one flat namespace both engines already use.
  `karat check` deliberately still uses `Manifest::sources`, so a dependency's goals are not
  counted twice and `00 § Canonical numbers` stays comparable. No lockfile, no hash, no version
  negotiation: `04 § 3` now says exactly that in a paragraph instead of implying more.
- **Two vendor crates are real code.** `vendor/math` (29 functions: `Vec3`, `Ray`, `Rng`,
  `Disk`, `clamp`, `lerp`, `smoothstep`, `gamma`, `to_byte`, `rad`, `dist`) and `vendor/cli`
  (12: `arg_or`, `int_arg`, `pad_left/right`, `rule`, `row`, `num`, `fixed`, `sci`, `color`,
  `bold`, `bar`). The PRNG is a 31-bit Lehmer generator on purpose: Karat's integer arithmetic is
  checked, so a 64-bit multiply would trap on the first step (`11 § 3`). `vendor/core`, `net`
  and `ui` remain declarations, and `09 § 10` is the table that says which is which and what
  each is allowed to become.
- **`examples/compute`** — a fixed-point Mandelbrot (integer only, because the device dialect has
  no floating point) run through `mandel_chunk` on one core, on 32 chunks via `par_run`, and on
  the device via `gpu_run`. It **builds and runs**: the binary prints `116390` from all three
  engines on this box and then `agree`; the GPU column is an RTX 3060 and 16 ms against 1 ms on
  twelve threads for 4,608 pixels, which is the honest shape of a 4,608-pixel problem rather
  than a bandwidth claim. Timing is behind `-- 32 timing` and goes to stderr, because
  `tests/proofs.ps1` compares the interpreter's output with the `-ftrapv` binary's line for line
  and a clock in the answer stream would make every engine disagree by design.
- **`examples/raytracer`** — four spheres and a checkerboard plane, one shadow ray per hit, up to
  three mirror bounces, stratified samples, gamma at the end. `-- 240 135 3 ppm` writes a P3
  image on stdout (97,200 rays, 9.5 s); `--frames 3 --shot shots -- 120 68 1 window` draws the
  same pixels as 3×3 rects through `ui`, which is the only way a renderer is testable without a
  desktop. `karat build` refuses it — an array of structs is a layout the backend does not have
  (`12 § 4`) — and the crate says so in its own header.
- **`examples/physics`** — the Chenciner–Montgomery figure-eight, RK4 at `dt = 0.001`. After one
  period (6,326 steps, 2.1 s) the energy has moved by `1.46e-13` relative and the bodies are back
  within `1.09e-4`. Those are printed, not asserted; a demo of an integrator that did not print
  its energy would be a demo of a line of code.
- **`examples/http-demo`** — HTTP/1.1 request parsing, a three-route router, response
  serialisation, over a corpus of eight requests including a bad version, a missing body, an
  unknown method and a malformed header. It is the protocol half of a service; the four builtins
  a socket layer needs are named in `09 § 10`, and none of them exist, so nothing here pretends
  to listen.
- **A parser fix found by writing the demos.** `take_type` did not stop at `}`, so a struct whose
  last field had no trailing comma consumed the closing brace as part of the type and reported
  the *next* `{`. One token added to the stop set (`parse.rs`), and `struct S { c: i64, r: f64 }`
  now parses the way `01` writes it.
- Gates re-run: `check` **17 crates / 17 files / 136 fn / 102 goals, 0 error / 0 warning**;
  `tests/run.ps1` **6 fixtures failed exactly as specified**; `bootstrap/diff.ps1` **18 files /
  15,454 tokens / 0 mismatches**; `tests/proofs.ps1 -Fuzz 30` **108 comparisons / 0 failures over
  6 crates** (`physics` and `raytracer` are skipped as refused, which is a row the gate prints).
  `tools/karat` is 9,521 lines, 10 files, 0 dependencies.

## v0.7 (previous delivery)

**The name: Cairn → Karat, `.cai` → `.krt`, and everything derived from either**

- One rename, applied to source, documents, scripts and fixtures in the same pass, because a
  name that is right in `README` and wrong in `tests/proofs.ps1` is a gate that tests the old
  thing. Six tokens moved: `Cairn` → `Karat` (169), `cairn` → `karat` (460), `CAIRN_` → `KARAT_`
  (26, the four environment variables `CC`, `JOBS`, `OCL_LOG`, `RG_TRACE`), `.cai` → `.krt` (74),
  `cairnver` → `karatver` (39, the backend name in `03`/`04`/`12` and in three `[target.*]`
  tables), and `car_` → `krt_` (526) — the emitted C's runtime prefix, which was derived from the
  name and would otherwise be an acronym nobody could decode. 18 `.krt` files, 18 `Karat.toml`
  manifests, `tools/cairn` → `tools/karat`, 47 text files rewritten, 0 occurrences of any old
  spelling left anywhere outside this paragraph and the historical sections below.
- `bootstrap/lexer` is compiled by `karat build` and its census still equals the Rust front end's,
  which is the point: the lexer reads `.krt` files by extension and the gate enumerates the tree,
  so nothing in the differential test was hand-listed and nothing had to be.
- **What this does not mean.** No semantics changed, no diagnostic code changed, no count in a
  historical section was rewritten: `v0.3`'s "10 files, 6,533 tokens" is what that delivery
  measured, and the stale copy of it in `README` was the one place a present-tense claim had
  outlived its receipt — it now says 12 files / 7,296 tokens, which is what `diff.ps1` prints.
- Gates re-run, not assumed: `check` **11 crates / 11 files / 61 fn / 46 goals, 0 error / 0
  warning**; `tests/run.ps1` **6 fixtures failed exactly as specified**; `bootstrap/diff.ps1`
  **12 files / 7,296 tokens / 0 mismatches**; `tests/proofs.ps1` **137 comparisons / 0 failures**
  over 5 crates at `-Fuzz 60`, including section D's assertions on the *emitted C*, where
  `krt_get_i64` and `krt_assume` are now the strings the gate requires.
- `karat.exe` 912 KB, still 0 dependencies. The old `cairn.exe` in `target/release` was deleted
  rather than left beside it, because a stale binary with the old name is exactly the thing
  someone runs by accident.
- The working copy directory is now `karat` too — it was the last place the old name survived. The
  pre-rename tree was first copied out (82 files, no `target/`) and then archived as one file,
  `cairn-pre-rename-2026-12-20.zip`, one level above the repository, so the rollback point is a
  single archive instead of a live second copy of the tree. This repository has no VCS, so that
  archive is the only record of the state before the rename.
- Gates re-run from the new path after the move, because a relative path that only worked in the
  old directory would have been the interesting failure: `check` 11 crates / 11 files, 0 error /
  0 warning; `tests/run.ps1` 6 fixtures; `bootstrap/diff.ps1` 12 files / 7,296 tokens / 0
  mismatches; `tests/proofs.ps1 -Fuzz 15` 92 comparisons / 0 failures.

## v0.6 (previous delivery)

**The second obligation: `a[i]` (`12 § 8.7`)**

- `a[i]` is lowered by the `c` backend. The interpreter already evaluated it, so until now a
  program was legal under `karat run` and refused by `karat build` — a divergence with no test
  behind it. `examples/index` now prints the same three sums from both engines and from the
  device, and the fourth gate rebuilds it under `-ftrapv` like every other crate.
- The bounds check is a *decision*, not a fixed branch: `index()` proves `0 <= i < len` in the
  same interval domain that proves `+` cannot overflow, and emits a plain load when it can, one
  checked load when it cannot. Builds report both tallies:
  `arithmetic: 1 op(s) proved …, 7 check(s) kept · index: 5 proved, 1 kept, 1 assumed`.
- The length is known only where the compiler can see it: an array literal, or a binding
  initialised from one. The map is keyed by the *declared* name (so shadowing cannot inherit a
  neighbour's length) and dropped on assignment. `for i in 0..len(xs) { xs[i] }` is therefore
  proved with no new theory — it reuses § 8.3's trip count.
- A half-proved bound is not thrown away: `krt_assume(c)` — `((c) ? (void)0 :
  (__builtin_unreachable(), (void)0))` — hands the fact to gcc. This is the cheap version of
  owning a backend: the optimiser inherits the proof instead of re-deriving it, for one macro.
- The growing methods (`.push`, `.pop`, `.clear`) are refused by name, and `12 § 8.7` says why
  in the terms the request asked for: an array whose length can move under a proof is an array
  whose bounds proofs are conditional, and without a borrow model the honest move is to keep
  the *length* out of the emitted backend and refuse the rest. A program that grows an array is
  accepted by `karat run` and refused by `karat build`, with a line.
- `a[i] = v` is lowered, and `a[i] += v` with it. A store cannot change the length, so it does
  not disturb the premise the index proof rests on: proved stores become a plain `=` through
  the buffer, kept ones become `krt_set_i64`, with the same `E-0700` and the same exit 70 as a
  read. This also fixed an interpreter crash (`a[0] = 9` aborted with `RefCell already
  borrowed`, no diagnostic at all) and removed the last refusal that hid it.
- `rand` exists in the compiler. It was documented as a builtin of both engines (`11 § 4`) and
  had never been lowered; `krt_rand()` is now the evaluator's xorshift64\* with the same seed
  and the same shift, so both engines print the same numbers — which is what makes it testable.
- `12 § 8.8` is new: the list of what `karat run` accepts and `karat build` refuses (closures,
  `.push`/`.pop`/`.clear`, the `ui` module and effects), each row naming what it would take.
- The trap is the same trap in both engines: `karat run` now prints `error[E-0700]: index 3 is out
  of bounds for length 3` and exits 70, matching `krt_get_i64`. Before this, `$?` in a script
  could tell which engine it had run (`11 § 3`, `08 § Bands`).
- `12 § 8.7` is new; `§ 4` gained two rows; `§ 8.4` and `§ 8.6` carry the new receipts;
  `docs/07` has Pass 28. Gate: **137 comparisons, 0 failures** over 5 crates, 12 files /
  7,296 tokens in `diff.ps1`, 11 crates / 61 functions / 46 goals under `check`.

## v0.5 (previous delivery)

**Every core, and the device when there is one (`12 § 9`, `03 § 5`)**

- Four names join the language surface the backend lowers: `par_run(lo, hi, chunks, work)` runs
  a chunk function over `chunks` pieces of `[lo, hi)` on every core the host reports,
  `gpu_run(lo, hi, chunks, work)` runs the same pieces as OpenCL work-items, `cores()` is what
  the host reports, and `gpu_device()` is the device the loader picked. `arg(i)` reads one
  command-line argument without indexing an array, which `cgen` still refuses. `work` is a path,
  not a value: the language has no first-class functions the device could carry, so the callee
  is resolved at compile time on both sides.
- The split is `lo + (hi-lo)*i/chunks` in 128-bit arithmetic, computed by the same expression in
  the interpreter, in the thread runtime and on the host side of the dispatch — so the
  decomposition is a property of the program, not of the machine, and `karat run` and the binary
  still agree byte for byte on a crate that uses all of it.
- The device program is a translation unit, not a function: the emitter translates the chunk
  function and everything it reaches, in `dev` mode (plain operators, no runtime, `long` instead
  of `long long`, since OpenCL C has none). Recursion is refused by name — OpenCL has none — and
  so is a kernel that touches `println`, the clock or the heap. The runtime loads `OpenCL.dll` at
  run time, picks GPU → ACCELERATOR → CPU, and **falls back to `par_run` on any failure**: a
  program that can run on the CPU never fails because a driver was missing.
- `examples/accel` sums 200,000,000 Lehmer-ish values three ways and prints one number from all
  three: **236 ms** on one core, **47 ms** on twelve threads (5.0×; the body is three dependent
  multiplies, so twelve hyper-threads on six cores is not twelve times one), **3 ms** on the RTX
  3060 (~79×), identical digits everywhere. `--native` compiles with `-O3 -march=native` and is
  off by default, because a default that only runs on the machine that built it is not a default.
  No NPU is claimed: there is none on the box, the loader's ACCELERATOR tier is where one would
  appear, and `03 § 5` says exactly that.
- A new interval rule, paid for by three cases in the fourth gate: `a & m` with a non-negative
  mask is in `[0, m]`, which is what makes the arithmetic *after* a mask provable. `accel` went
  6 proved / 5 kept → **10 / 1**; the one remaining check is the sum accumulator.
- Two silent device bugs were caught by this work, both of the same shape: the device emitter
  first wrote `2147483647LL` (OpenCL C has no `long long`) and left `krt_missing_return`
  undeclared, so `clBuildProgram` failed — and a failed build is a *fallback*, so the program
  printed the right answer, on the CPU, while printing the GPU's name. `KARAT_OCL_LOG=1` prints
  the device compiler's own log, because silent fallback is the right behaviour and the wrong
  diagnosis.
- `tools/karat` grew 8,430 → 9,048 lines (`cgen.rs` 2,789 → 3,334, `interp.rs` 1,371 → 1,438,
  `main.rs` 1,035 → 1,041); `karat.exe` 839 → 894 KB; still zero dependencies. Fourth gate:
  **129 comparisons, 0 failures** over 38 named shapes and 6 engine shapes. `bootstrap/diff.ps1` now counts 11 files
  / 6,994 tokens, because `examples/accel` is a `.krt` file too.

## v0.4 (delivery before that)

**The overflow checks that `v0.3` deleted are now audited by something other than the analysis
(`12 § 8.6`)**

- New fourth gate, `tests/proofs.ps1`. It does not read the analysis; it forms an independent
  opinion of it. The emitted C of `examples/cli-demo` and `bootstrap/lexer` is recompiled with
  `gcc -O2 -ftrapv` — which aborts on any signed overflow, including the ones the analysis
  claimed away — and run: if one elided check was load-bearing, the process dies where the
  shipped binary would have printed a number. It also diffs `karat run` against the binary on
  60 generated programs, and asserts 35 named shapes, each declared `trap` or `agree` and each
  also built under `-ftrapv`. `-Fuzz 60` → **117 comparisons, 0 failures** in about two and a half minutes.
- The gate immediately found **five real silent miscompiles**, all now fixed and named as cases:
  a plain `x = …` that never rebound the analysed interval (so `v = 9e18; v = v + v` was
  "proved" and wrapped to `-446744073709551616`); `match` leaking its last arm's interval past
  the `match`; `krt_div`/`krt_rem` checking only for a zero divisor when `i64::MIN / -1` is the
  one quotient `i64` cannot hold (gcc lowers `a / -1` to a negation, so it wrapped silently);
  `assume` reading the emitter's current environment instead of the candidate one, letting a
  stale operand justify a bound; and — found only because the two runtimes disagreed, since
  `-ftrapv` does not watch shifts — `<<` emitted raw, so `1 << 70` printed `0` from the binary
  against `64` from `karat run`. Shifts, unary `-` and `abs` are now written in the well-defined
  wrapping form (`(int64_t)((uint64_t)a << (b & 63))`, `(int64_t)(0 - (uint64_t)x)`), which is
  what `11 § 2` always said they meant.
- Three proof-strength changes, each paid for by a case in the gate: division and remainder by a
  constant are now *exact* (truncation is monotone, or anti-monotone when the divisor is
  negative), `%` is bounded by the dividend rather than by the divisor, and loops get a
  three-stage treatment — 12 join rounds, then directional widening on whichever side moved
  (so a counter keeps its floor), then **narrowing**: `e' = e ∩ F(e)`, sound by monotonicity of
  `F`, at most 8 descending iterations. Narrowing is what proves `x = (x * 3) % 1000000007`
  stays in range, so the § 5 hot loop now emits `x = ((x * 3) % 1000000007);` with no helper.
- A **trip-count** rule bounds an accumulator by `n·e` when the loop has exactly one
  unconditional `c = c + k` (k > 0) and the addend is not written in the body and does not read
  the accumulator. `s += i` over 5M iterations is proved from `(hi-lo)/k + 1` and then folded by
  gcc to a closed form — 48 ms of checking goes to 0 ms.
- Tally moved accordingly: `examples/cli-demo` 11 proved / 7 kept → **12 / 6**; the § 5 loop
  crate 0 / 4 → **4 / 0**; `bootstrap/lexer` unchanged at 23 / 31 (its residue is parameters and
  hash mixing). The 100M-iteration loop now runs 268 ms median against 269 ms for `gcc -O2`,
  270 ms for hand-written `__builtin_*_overflow`, 331 ms for `rustc -O`, 314 ms for `-ftrapv`.
- `KARAT_RG_TRACE=1` prints the interval the analysis holds at every loop head — the debugging
  handle that produced this round's fixes, kept because the next one will need it.
- `tools/karat` grew 7,963 → 8,430 lines (all of it in `cgen.rs`, 2,322 → 2,789); `karat.exe`
  805 → 839 KB; still zero dependencies.

## v0.3 (two deliveries back)

**`karat build` produces a native executable (`docs/12`)**

- New `src/cgen.rs`: the AST is lowered to one readable C translation unit with a fixed C
  runtime embedded at its top, and the system C compiler (`cc`/`gcc`/`clang`, or `--cc`,
  or `KARAT_CC`) assembles and links it. No Cargo dependency was added: the backend is a
  string emitter, not a link to LLVM.
- `karat build <crate>` writes `<crate>/target/c/<name>.c` and `<crate>/target/c/<name>.exe`;
  `--emit c` stops after the C, `--out` moves the exe, `--run` executes it, and the exit status
  is `karat`'s.
- Integers stay checked in the emitted code — **unless the check is proved redundant**. Range
  analysis (`12 § 8`) tracks an interval per local, narrows it with `if` conditions, loop
  invariants and `req`, and emits a plain `+ - * / %` when the result provably fits in `i64`;
  otherwise the `__builtin_*_overflow` helper stays and aborts on overflow. Both `build` and
  `--emit c` print the tally: `arithmetic: 11 op(s) proved in range, 7 check(s) kept` for
  `examples/cli-demo`, `23 / 31` for `bootstrap/lexer`. `karat run` and the compiled binary
  still agree on every edge case, and the deliberate-overflow probe still traps in both.
- The safety tax moved from run time to compile time. On a 100M-iteration loop where every
  operation is provable, `karat build` now runs at 286 ms median against 280 ms for `gcc -O2`
  on the same source, 290 ms for the same loop with hand-written overflow guards (what Karat
  emitted before), 334 ms for `rustc -O` and 337 ms for `gcc -O2 -ftrapv`. **Recursion is not
  claimed**: `fib` from Karat and `fib` by hand differ 12× in gcc's inliner, which measures
  brace placement, not the language (`12 § 5`).
- Format strings are compiled to fixed `fputs`/`krt_put_i64`/`krt_put_s` call sequences; there
  is no varargs formatter and no run-time format parser in the output.
- Refused by name, with `E-0001` and a `help:` line: closures, indexing, the `ui` host,
  `asm!`, unknown macros, and any expression whose type cannot be inferred.
- Measured (this box, `cc -O2`): compile 0.44–0.67 s end to end (0.054 s for `--emit c`),
  against 3.5 s for a `cargo build --release` of a 12-line crate. `karat.exe` is 805 KB; no
  language with the same algorithm and optimiser beats `-O2` C, and the documents say so.

**Parser and front end**

- `parse.rs` now keeps parameter, return and field types (`take_type()`), which the backend
  needs to give every C variable a type.

**Stage 0 of self-hosting: a lexer written in Karat, compiled by Karat (`12 § 7`)**

- New crate `bootstrap/lexer` (364 lines of Karat): skips whitespace, `//` and nested `/* */`,
  reads strings with escapes, numbers on four radixes with `_`, fractions, exponents and type
  suffixes, identifiers, and every multi-character operator. `karat build bootstrap/lexer`
  produces a 265 KB `bootstrap/lexer/target/c/lexer.exe` in ~0.7 s.
- New gate `pwsh bootstrap/diff.ps1`: the Karat lexer and the Rust front end must print the same
  census line for every `.krt` file in `examples/`, `vendor/` and `bootstrap/` — 10 files,
  6,533 tokens, 0 mismatches.
- New commands and builtins, added because a lexer needs them: `karat tokens <file>` (the Rust
  census, as the diff oracle), `read_file(path)`, `byte_at(s, i)`, `args()`, and `--` argument
  pass-through in `karat run` / `karat build --run`.
- `len(str)` is bytes in both runtimes. It was characters in the evaluator and `strlen` in C,
  and the diff found it: one `───` literal made the two lexers disagree by one token.
- Language fact produced by the diff: `'` is punctuation, not a char literal. The Rust front end
  has no `Char` token, so the Karat lexer drops that branch and agrees with it.
- What this does **not** mean: "Karat compiles Karat" holds at the token level and stops there.
  The parser needs `enum` lowering in `cgen.rs`; `12 § 6` lists the rest.

## v0.2 (previous delivery)

**The executable core (`karat run`)**

- `karat run <crate>` lexes, parses and **evaluates** a `.krt` crate: `fn`/recursion, `let`,
  `if` as statement and expression, `while`/`loop`/`for`, `match`, `struct`+`impl`+`&mut self`,
  `const` (including `Color::rgb(..)` assoc consts), closures, `as` casts with width masking,
  arrays, strings, and the `println!/format!/vec!/assert!/panic!` macro set with
  `{}`/`{name}`/`{:>10}`/`{:<12}`/`{:^9}`/`{:.2}` specs.
- Integers are computed with `checked_*` and report overflow; division by zero is an error.
- Diagnostics are skipped at run time and still enforced by `check`: item bodies for
  `enum`/`trait`/`extern`/`macro_rules!`, `#[attr]`, `req`/`ens`, `where` and doc comments are
  parsed and dropped.
- `--time` prints `parsed in X ms, ran in Y ms`; `--ast` dumps the merged AST.
- Measured (release, this box): parse 0.6–0.9 ms; `fib(25)` ≈ 165 ms (242,785 calls);
  5M `while` iterations ≈ 720 ms (≈6.9M iter/s); whole `cli-demo` ≈ 0.9 s.
- Optimisation that produced that number: a scope is a `Vec` with linear search instead of a
  `HashMap`, and a `for`/`while` body reuses one scope per loop instead of allocating per
  iteration (measured: 5M loop 1,174 → 720 ms).
- Found by running the repository's own examples, and fixed:
  `fn f() -> T req { … }` lost its body — `skip_type` stopped at `{` but not at `req`, so the
  contract block became the function (this is why `gui-app` returned a `bool` where a `Rect`
  was expected); `0xfebc2e` was read as a float because `e` is a hex digit and also an
  exponent marker; `& 0x20 == 0` failed to parse because `& | ^ << >>` were missing from the
  precedence table; `unsafe(reason: "…") { … }` was parsed as a call; `karat run … | head`
  panicked on the closed pipe instead of stopping; a runtime error inside `on_draw` said
  "expected a Rect" without naming the method.

**The window host (`ui`)**

- The language emits a display list (`Fill`, `FillRect`, `VGrad`, `RoundRect`, `Circle`,
  `Ring`, `Line`, `Text`); `ui.rs` renders it either into a real Win32 window (`CreateWindowExW`
  + `AdjustWindowRect` + 32-bpp DIB + one `BitBlt` per frame, message pump at 60 Hz) or
  offscreen.
- `--shot DIR [--frames N] [--every K]` renders frames without a window and writes
  `frame_%04d.png` through `png.rs`, an 84-line PNG encoder (CRC-32, Adler-32, stored deflate).
  The GUI is therefore testable without a desktop.
- GDI brushes, pens and fonts are cached per colour/size and released on drop.

**Examples**

- `examples/cli-demo`: primes ≤ 200 in ten columns, `fib(25)`, a 5M-iteration contracted loop,
  string formatting, `match` as an expression, `300 as u8 == 44`, a three-column table.
- `examples/gui-demo`: a 780×500 window — gradient background, title, three cards, two rings,
  a three-body orbit, two sine waves, frame/fps footer, a 120-frame progress bar.
- `examples/gui-app` (already in the tree) now evaluates as well, so three of the six example
  crates run and the other three stop with a `help:` line naming `docs/11`.

**Documents**

- `docs/11-runtime.md`: the executable subset, the semantics where the evaluator is smaller
  than the spec, the two hosts, the measurements, and what this does not change.
- `docs/04 § 1`, `docs/10 § 8`: `run` is no longer reserved.
- `00 § Canonical numbers`: `tools/karat` is now 5,027 lines / 9 files / 0 dependencies.

## v0.1 (previous repository state)

**Tool (`tools/karat`, 1,887 lines, zero dependencies)**

- `new`, `check`, `prove`, `trust`, `target list` work; `build` and everything needing a
  backend exits 3 with `E-0001`.
- `check --json` is a stable interface: crates, `jobs`, `diagnostics` (the documented
  machine form of `08 § 2`), totals. Diagnostic order is deterministic.
- `-j`/`--jobs`/`KARAT_JOBS`: default is the host's thread count, clamped with a note.
- `prove --json` lists goals with stable IDs; every status is `inventory`.
- Fixed during review: `E-0102` lost its line number; a stray manifest key produced two
  diagnostics; `E-0201` had no fixture; `-j4` was rejected as an unknown flag; a Windows
  absolute path was parsed as a file name with a line number glued on; crate names in
  `--json` were not escaped.

**Documents**

- `docs/00`–`docs/10`: task, language, verification, targets, tooling, evidence, glossary,
  review log (21 passes, 420 comments), diagnostics, standard library, development.
- `docs/00 § Budget` separates the development quota from the product ceiling; `AGENTS.md`
  rules 10 and 11 make that and versatility reviewable.
- `docs/03 § 6` is a 32-row C++ parity matrix: 25 native, 3 bridge, 4 refuse, 3 `(M8)`.
- `docs/03 § 7` adds the ABI, FFI, mangling and panic policy that "no UB" requires.
- `docs/01 § 15–17` add the lexicon, pattern/exhaustiveness rules, and the explicit list of
  constructs the language does not have.

**Fixtures**

- 6 negative-path crates, each checked in both renderings (terminal and `--json`); the gate
  is `pwsh tests/run.ps1`.

## Pre-0.1 drafts

Not recorded. The review log (`docs/07`) is the record of how the documents got here, and it
is deliberately more detailed than a changelog: a changelog says what shipped, the log says
what was wrong and why.





