//! The direct backend: Karat AST -> x86-64 machine code -> a PE image, with no C and no `cc`.
//!
//! `karat build` lowers to C and lets the system compiler finish (`docs/12 § 2`). This module
//! is the other end of the same decision: it encodes instructions itself and writes the
//! executable container itself, so the only thing it asks the operating system for is three
//! kernel32 imports — `GetStdHandle`, `WriteFile`, `ExitProcess`. Nothing here parses C, and
//! nothing here links: the image is complete when `emit` returns.
//!
//! Why this is not a C compiler (`docs/12 § 8.9`): the input is our own AST, about twenty node
//! kinds whose meaning we defined. A C front end would have to accept C's declarator grammar —
//! the one part of C that is famously harder than the rest of it — in order to delete a 36 MB
//! `cc1.exe`. The AST route deletes the same dependency for a tenth of the work.
//!
//! The subset is small on purpose and named in `docs/12 § 8.8`, next to what the `c` backend
//! and the evaluator cover. Anything outside it is refused by name, not miscompiled: a backend
//! that silently emits the wrong answer for a feature it does not implement is worse than one
//! that says "not yet".
//!
//! Conventions used throughout, so a reader can check the code against the manuals:
//!
//! - Windows x64 ABI: integer arguments in `rcx`, `rdx`, `r8`, `r9`; return in `rax`;
//!   32 bytes of shadow space above the return address at every `call`; `rsp % 16 == 0` at
//!   the call site. Generated code touches only volatile registers (`rax`, `rcx`, `rdx`,
//!   `r8`–`r11`), so no function needs to save a callee-saved register.
//! - Every value is 64-bit. A `bool` is 0 or 1 in a full register; comparisons end with
//!   `setcc al` / `movzx eax, al` so the upper bits are defined, not stale.
//! - Locals and expression temporaries live in the frame, addressed from `rbp`. Nothing is
//!   pushed during expression evaluation, which is what keeps `rsp` 16-byte aligned at every
//!   call without a running count.
//! - Overflow is checked with the flags the arithmetic already sets (`jo`), not by a helper
//!   that recomputes it: a check deleted by an optimizer is a check that was not needed, and a
//!   check the hardware sets for free is a check that cannot be optimized away.

use crate::parse::{Block, Expr, FnDecl, Program, Stmt};
use std::collections::HashMap;

// ---- registers ----------------------------------------------------------------------

const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
const RBP: u8 = 5;
const RSP: u8 = 4;
const R8: u8 = 8;
const R9: u8 = 9;
const R10: u8 = 10;
const R11: u8 = 11;

// condition codes, as the low nibble of `jcc`/`setcc` (`0F 8x`, `0F 9x`)
const CC_E: u8 = 0x4;
const CC_NE: u8 = 0x5;
const CC_L: u8 = 0xC;
const CC_GE: u8 = 0xD;
const CC_LE: u8 = 0xE;
const CC_G: u8 = 0xF;

/// What a refused construct reports. The AST carries no line numbers (the parser is tolerant
/// and keeps only what it can run), so the message names the construct and the section that
/// lists it, which is what a reader needs to decide whether to wait for it or use `karat build`.
pub struct Refused(pub String);

impl Refused {
    fn new(what: impl AsRef<str>) -> Refused {
        Refused(format!(
            "{} is not in the direct subset yet (docs/12 § 8.8); `karat build` lowers it via C",
            what.as_ref()
        ))
    }
}

impl Refused {
    /// A builtin a program without an operating system cannot reach (`docs/12 § 8.88`). The
    /// sentence names the call and the reason, not that the subset is unfinished — a program
    /// that asks for `println` in a `--no-os` image is asking for a console that does not exist.
    fn no_os(what: &str) -> Refused {
        Refused(format!(
            "`{what}` needs an operating system, and `--no-os` builds an image with none (docs/12 § 8.88)"
        ))
    }
}

pub struct Stats {
    pub fns: usize,
    pub code: usize,
    pub strings: usize,
}

// ---- the machinery ------------------------------------------------------------------

/// One reference whose 32-bit displacement is not known until section addresses are.
///
/// There are exactly three, and the image has exactly two sections: every value a program can
/// name lives either in `.text` (code, labels) or in `.rdata` (byte strings, import tables).
/// There is no `.bss`, because the code generator keeps every local in the frame — and an
/// empty section is not free: a section with `VirtualSize == 0` makes the loader answer 193.
enum Fix {
    /// A code label: a `call` or a jump inside `.text`.
    Code(String),
    /// A byte string in `.rdata`.
    Data(String),
    /// An import slot: the IAT entry the loader fills with the real address.
    Iat(&'static str),
}

struct Emitter {
    code: Vec<u8>,
    labels: HashMap<String, usize>,
    fixups: Vec<(usize, Fix)>,
    /// Byte strings, in emission order; the name is the label the code refers to.
    data: Vec<u8>,
    data_at: HashMap<String, usize>,
    /// Content → label, so one literal is one object however many times it is written.
    dedup: HashMap<String, String>,
    /// Import names, in IAT order.
    imports: Vec<&'static str>,
}

impl Emitter {
    fn new() -> Emitter {
        Emitter {
            code: Vec::new(),
            labels: HashMap::new(),
            fixups: Vec::new(),
            data: Vec::new(),
            data_at: HashMap::new(),
            dedup: HashMap::new(),
            // Filled on demand by `call_import`: a program that never reads a file does not
            // carry `CreateFileA` in its import table.
            imports: Vec::new(),
        }
    }

    fn len(&self) -> usize {
        self.code.len()
    }

    fn raw(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    /// `0x40 | W:R:X:B`, emitted only when it says something (a bare `0x40` is a no-op prefix
    /// that some disassemblers print, which makes the output harder to read for no gain).
    fn rex(&mut self, w: bool, r: u8, b: u8) {
        let v = 0x40 | ((w as u8) << 3) | (((r >> 3) & 1) << 2) | ((b >> 3) & 1);
        if v != 0x40 {
            self.code.push(v);
        }
    }

    fn modrm(&mut self, md: u8, reg: u8, rm: u8) {
        self.code.push((md << 6) | ((reg & 7) << 3) | (rm & 7));
    }

    /// `rex` with the index bit: `base + index*scale` addressing has three registers to name,
    /// and `rex` as originally written had room for two.
    fn rex_x(&mut self, w: bool, r: u8, x: u8, b: u8) {
        let v = 0x40 | ((w as u8) << 3) | (((r >> 3) & 1) << 2) | (((x >> 3) & 1) << 1) | ((b >> 3) & 1);
        if v != 0x40 {
            self.code.push(v);
        }
    }

    /// The `SIB` byte: `scale` is the shift (0, 1, 2, 3 for 1, 2, 4, 8).
    fn sib(&mut self, scale: u8, index: u8, base: u8) {
        self.code.push((scale << 6) | ((index & 7) << 3) | (base & 7));
    }

    // ---- moves ---------------------------------------------------------------------

    fn mov_rr(&mut self, dst: u8, src: u8) {
        self.rex(true, src, dst);
        self.code.push(0x89);
        self.modrm(3, src, dst);
    }

    fn mov_ri64(&mut self, dst: u8, imm: i64) {
        self.rex(true, 0, dst);
        self.code.push(0xB8 + (dst & 7));
        self.raw(&imm.to_le_bytes());
    }

    fn mov_ri32(&mut self, dst: u8, imm: i32) {
        self.rex(false, 0, dst);
        self.code.push(0xB8 + (dst & 7));
        self.raw(&imm.to_le_bytes());
    }

    /// `mov dst, [rbp + disp]`
    fn load(&mut self, dst: u8, disp: i32) {
        self.rex(true, dst, RBP);
        self.code.push(0x8B);
        self.modrm(2, dst, RBP);
        self.raw(&disp.to_le_bytes());
    }

    /// `mov [rbp + disp], src`
    fn store(&mut self, src: u8, disp: i32) {
        self.rex(true, src, RBP);
        self.code.push(0x89);
        self.modrm(2, src, RBP);
        self.raw(&disp.to_le_bytes());
    }

    fn store_imm(&mut self, disp: i32, imm: i32) {
        self.rex(true, 0, RBP);
        self.code.push(0xC7);
        self.modrm(2, 0, RBP);
        self.raw(&disp.to_le_bytes());
        self.raw(&imm.to_le_bytes());
    }

    /// `mov qword [rsp + disp], imm32` — the fifth argument slot of a Win64 call.
    fn store_rsp_imm(&mut self, disp: i32, imm: i32) {
        self.rex(true, 0, RSP);
        self.code.push(0xC7);
        self.modrm(2, 0, RSP);
        self.code.push(0x24); // SIB: base rsp, no index
        self.raw(&disp.to_le_bytes());
        self.raw(&imm.to_le_bytes());
    }

    /// `mov qword [rsp + disp], src` — a fifth or later argument of a Win64 call, above the
    /// 32 bytes of shadow space that every frame already reserves.
    fn store_rsp_reg(&mut self, disp: i32, src: u8) {
        self.rex(true, src, RSP);
        self.code.push(0x89);
        self.modrm(2, src, RSP);
        self.code.push(0x24); // SIB: base rsp, no index
        self.raw(&disp.to_le_bytes());
    }

    /// `lea dst, [rbp + disp]`
    fn lea_rbp(&mut self, dst: u8, disp: i32) {
        self.rex(true, dst, RBP);
        self.code.push(0x8D);
        self.modrm(2, dst, RBP);
        self.raw(&disp.to_le_bytes());
    }

    /// `lea dst, [rip + disp32]`, patched once the section addresses are known.
    fn lea_rip(&mut self, dst: u8, fix: Fix) {
        self.rex(true, dst, 0);
        self.code.push(0x8D);
        self.modrm(0, dst, 5);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        self.fixups.push((site, fix));
    }

    // ---- arithmetic ----------------------------------------------------------------

    fn alu(&mut self, op: u8, dst: u8, src: u8) {
        self.rex(true, src, dst);
        self.code.push(op);
        self.modrm(3, src, dst);
    }

    fn add_rr(&mut self, dst: u8, src: u8) {
        self.alu(0x01, dst, src);
    }

    fn sub_rr(&mut self, dst: u8, src: u8) {
        self.alu(0x29, dst, src);
    }

    fn cmp_rr(&mut self, a: u8, b: u8) {
        self.alu(0x39, a, b);
    }

    /// `mov dst, [src]`
    fn mov_r_indirect(&mut self, dst: u8, src: u8) {
        self.rex(true, dst, src);
        self.code.push(0x8B);
        self.modrm(0, dst, src);
    }

    /// `mov byte [base], src` — only the low byte, which is what storing a byte means.
    fn mov_byte_indirect(&mut self, base: u8, src: u8) {
        self.rex(false, src, base);
        self.code.push(0x88);
        self.modrm(0, src, base);
    }

    /// `mov [base + disp8], src`
    fn mov_disp8_r(&mut self, base: u8, disp: u8, src: u8) {
        self.rex(true, src, base);
        self.code.push(0x89);
        self.modrm(1, src, base);
        self.code.push(disp);
    }

    /// `movzx dst, byte [base + disp8]` — a byte from a string object, zero-extended, because
    /// `byte_at` answers 0..255 and never a sign.
    fn movzx_disp8(&mut self, dst: u8, base: u8, disp: u8) {
        self.rex(true, dst, base);
        self.raw(&[0x0F, 0xB6]);
        self.modrm(1, dst, base);
        self.code.push(disp);
    }

    /// `lea dst, [base + disp8]`
    fn lea_disp8(&mut self, dst: u8, base: u8, disp: u8) {
        self.rex(true, dst, base);
        self.code.push(0x8D);
        self.modrm(1, dst, base);
        self.code.push(disp);
    }

    /// `add dst, imm8`
    fn add_imm8(&mut self, dst: u8, imm: i8) {
        self.rex(true, 0, dst);
        self.code.push(0x83);
        self.modrm(3, 0, dst);
        self.code.push(imm as u8);
    }

    fn xor_rr(&mut self, a: u8, b: u8) {
        self.alu(0x31, a, b);
    }

    fn and_rr(&mut self, dst: u8, src: u8) {
        self.alu(0x21, dst, src);
    }

    fn or_rr(&mut self, dst: u8, src: u8) {
        self.alu(0x09, dst, src);
    }

    /// `shl r, cl`. The count lives in `cl` because a 64-bit shift has no immediate form
    /// that takes a register operand pair; the caller masks it with 63, as `karat run` does.
    fn shl_cl(&mut self, r: u8) {
        self.rex(true, 0, r);
        self.raw(&[0xD3]);
        self.modrm(3, 4, r);
    }

    /// `sar r, cl` — arithmetic, because Karat's `>>` on `i64` is `wrapping_shr`.
    fn sar_cl(&mut self, r: u8) {
        self.rex(true, 0, r);
        self.raw(&[0xD3]);
        self.modrm(3, 7, r);
    }

    fn imul_rr(&mut self, dst: u8, src: u8) {
        self.rex(true, dst, src);
        self.raw(&[0x0F, 0xAF]);
        self.modrm(3, dst, src);
    }

    /// `shr dst, imm8` and `sar dst, imm8` — the constant-count forms of the two shifts above.
    /// A strength-reduced division needs a fixed count, and moving a count into `cl` would cost
    /// more than the division it is replacing.
    fn shr_imm(&mut self, dst: u8, k: u8) {
        self.rex(true, 0, dst);
        self.code.push(0xC1);
        self.modrm(3, 5, dst);
        self.code.push(k);
    }

    fn sar_imm(&mut self, dst: u8, k: u8) {
        self.rex(true, 0, dst);
        self.code.push(0xC1);
        self.modrm(3, 7, dst);
        self.code.push(k);
    }

    /// `and dst, imm32`, sign-extended to the operand size: the mask half of a power-of-two
    /// division, and the `& (d-1)` of a modulo.
    fn and_imm32(&mut self, dst: u8, imm: i32) {
        self.rex(true, 0, dst);
        self.code.push(0x81);
        self.modrm(3, 4, dst);
        self.raw(&imm.to_le_bytes());
    }

    /// `mul src` — the unsigned 128-bit multiply: `rdx:rax = rax * src`. The high half is what
    /// the magic-number division needs, and nothing else in this backend does.
    fn mul_rr(&mut self, src: u8) {
        self.rex(true, 0, src);
        self.code.push(0xF7);
        self.modrm(3, 4, src);
    }

    /// `mov dst, [base + index*8 + disp]` — one element of an `[i64]` at `base + disp + 8*index`.
    /// The shift and the add that computing the address would take are the scale and the base
    /// of the addressing mode instead, and neither needs a temporary.
    fn load_elem(&mut self, dst: u8, base: u8, index: u8, disp: u8) {
        self.rex_x(true, dst, index, base);
        self.code.push(0x8B);
        self.modrm(1, dst, 4);
        self.sib(3, index, base);
        self.code.push(disp);
    }

    /// `mov [base + index*8 + disp], src`
    fn store_elem(&mut self, base: u8, index: u8, src: u8, disp: u8) {
        self.rex_x(true, src, index, base);
        self.code.push(0x89);
        self.modrm(1, src, 4);
        self.sib(3, index, base);
        self.code.push(disp);
    }

    /// `movzx dst, byte [base + index + disp]` — one byte of a `bytes` buffer.
    fn load_byte(&mut self, dst: u8, base: u8, index: u8, disp: u8) {
        self.rex_x(true, dst, index, base);
        self.raw(&[0x0F, 0xB6]);
        self.modrm(1, dst, 4);
        self.sib(0, index, base);
        self.code.push(disp);
    }

    /// `mov [base + index + disp], srcb` — one byte, stored, from the low byte of `src`.
    fn store_byte(&mut self, base: u8, index: u8, src: u8, disp: u8) {
        self.rex_x(false, src, index, base);
        self.code.push(0x88);
        self.modrm(1, src, 4);
        self.sib(0, index, base);
        self.code.push(disp);
    }

    fn neg(&mut self, r: u8) {
        self.rex(true, 0, r);
        self.code.push(0xF7);
        self.modrm(3, 3, r);
    }

    fn test(&mut self, r: u8) {
        self.rex(true, r, r);
        self.code.push(0x85);
        self.modrm(3, r, r);
    }

    fn cmp_imm8(&mut self, r: u8, imm: i8) {
        self.rex(true, 0, r);
        self.code.push(0x83);
        self.modrm(3, 7, r);
        self.code.push(imm as u8);
    }

    /// `cmp qword [rbp + disp], imm8`
    fn cmp_mem_imm8(&mut self, disp: i32, imm: i8) {
        self.rex(true, 0, RBP);
        self.code.push(0x83);
        self.modrm(2, 7, RBP);
        self.raw(&disp.to_le_bytes());
        self.code.push(imm as u8);
    }

    fn cqto(&mut self) {
        self.raw(&[0x48, 0x99]);
    }

    fn idiv(&mut self, r: u8) {
        self.rex(true, 0, r);
        self.code.push(0xF7);
        self.modrm(3, 7, r);
    }

    fn div_unsigned(&mut self, r: u8) {
        self.rex(true, 0, r);
        self.code.push(0xF7);
        self.modrm(3, 6, r);
    }

    /// `setcc al` then `movzx eax, al`: a comparison leaves 0 or 1 in a *whole* register.
    fn setcc(&mut self, cc: u8) {
        self.raw(&[0x0F, 0x90 + cc, 0xC0]);
        self.raw(&[0x0F, 0xB6, 0xC0]);
    }

    // ---- control flow --------------------------------------------------------------

    fn label(&mut self, name: &str) {
        let at = self.code.len();
        self.labels.insert(name.to_string(), at);
    }

    fn jmp(&mut self, to: &str) {
        self.code.push(0xE9);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        self.fixups.push((site, Fix::Code(to.to_string())));
    }

    fn jcc(&mut self, cc: u8, to: &str) {
        self.raw(&[0x0F, 0x80 + cc]);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        self.fixups.push((site, Fix::Code(to.to_string())));
    }

    fn call(&mut self, to: &str) {
        self.code.push(0xE8);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        self.fixups.push((site, Fix::Code(to.to_string())));
    }

    /// `call qword ptr [rip + disp32]` — an import, through its IAT slot. The import is added to
    /// the table on first use, so the table is a record of what the program actually calls.
    fn call_import(&mut self, name: &'static str) {
        if !self.imports.contains(&name) {
            self.imports.push(name);
        }
        self.code.push(0xFF);
        self.modrm(0, 2, 5);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        self.fixups.push((site, Fix::Iat(name)));
    }

    fn ret(&mut self) {
        self.code.push(0xC3);
    }

    fn push_rbp(&mut self) {
        self.code.push(0x55);
    }

    fn pop_rbp(&mut self) {
        self.code.push(0x5D);
    }

    fn leave(&mut self) {
        self.raw(&[0x48, 0x89, 0xEC]); // mov rsp, rbp
        self.pop_rbp();
    }

    /// `and rsp, -16` — the frame base is aligned no matter what the caller did, so every
    /// `call` in this function is legal without a running alignment count.
    fn align_stack(&mut self) {
        self.raw(&[0x48, 0x83, 0xE4, 0xF0]);
    }

    /// `sub rsp, imm32`, with the immediate patched by `patch_frame` once the body is emitted.
    fn sub_rsp(&mut self) -> usize {
        self.raw(&[0x48, 0x81, 0xEC]);
        let site = self.code.len();
        self.raw(&[0, 0, 0, 0]);
        site
    }

    // ---- data ----------------------------------------------------------------------

    /// A string in `.rdata` as a **str object**: `[u64 length][bytes…]`, padded to 8. A `str`
    /// value is therefore one word — the address of such an object — exactly like an `i64`, and
    /// that is what makes `len`, `byte_at`, a parameter and a return value all one word wide.
    /// Deduplicated by content: two `"hello"` literals are one object.
    fn string(&mut self, s: &str) -> String {
        if let Some(l) = self.dedup.get(s) {
            return l.clone();
        }
        let label = format!("s{}", self.data_at.len());
        self.data_at.insert(label.clone(), self.data.len());
        self.dedup.insert(s.to_string(), label.clone());
        self.data.extend_from_slice(&(s.len() as u64).to_le_bytes());
        self.data.extend_from_slice(s.as_bytes());
        // One NUL after the bytes: `rt_str` never looks at it, but `CreateFileA` needs it, and a
        // string literal is the only thing that can be a path.
        self.data.push(0);
        while self.data.len() % 8 != 0 {
            self.data.push(0);
        }
        label
    }


}

// ---- the compiler --------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    Int,
    Bool,
    Str,
    Arr,
    Unit,
}

/// The signature of a builtin, or `None` if the name is not one.
fn builtin_ty(name: &str) -> Option<Ty> {
    match name {
        "len" | "byte_at" => Some(Ty::Int),
        // The two machine intrinsics (`docs/12 § 8.88`). They are typed here so that `--no-os`
        // images can call them; `builtin` refuses them again when there *is* an operating system,
        // because an address means nothing to a program the CRT handed a heap to.
        "__store8" => Some(Ty::Unit),
        "__load8" => Some(Ty::Int),
        "read_file" => Some(Ty::Str),
        "read_bytes" => Some(Ty::Arr),
        "write_file" => Some(Ty::Int),
        "read_stdin" => Some(Ty::Str),
        "arg" => Some(Ty::Str),
        "substr" => Some(Ty::Str),
        "zeros" => Some(Ty::Arr),
        "write_byte" => Some(Ty::Unit),
        // A byte buffer is a third kind of object here, not a fourth kind of value: it is
        // `[i64 count][bytes]` like a string and an array, so `len` and `byte_at` already mean
        // what they mean for both (`docs/01 § 19`). Only allocation, the store and the file
        // write need code of their own.
        "bytes" => Some(Ty::Arr),
        "set_byte" => Some(Ty::Unit),
        "write_bytes" => Some(Ty::Int),
        "exit" => Some(Ty::Int),
        _ => None,
    }
}

struct FnState {
    /// `(name, slot, type)`, innermost scope last; shadowing is a later entry.
    scopes: Vec<Vec<(String, usize, Ty)>>,
    /// Recycled temporary slots.
    temp_free: Vec<usize>,
    next_slot: usize,
    /// Highest slot index handed out: the frame size is `8 * max_slot` plus shadow space.
    max_slot: usize,
    /// A `break`/`continue` target pair: `(loop label, end label)`.
    loops: Vec<(String, String)>,
    epilogue: String,
    frame_at: usize,
    /// Bytes of stack arguments this function passes to the widest call it makes, above the
    /// shadow space: a Win64 call puts arguments five and later at `[rsp+32+8*i]`, so the frame
    /// has to be large enough to hold the widest one before the call happens.
    stack_args: i32,
}

/// The magic number for unsigned division by `d`, from Granlund and Montgomery, *Division by
/// invariant integers using multiplication* (PLDI 1994), Theorem 4.2: for the smallest `s` with
/// `M = floor(2^(64+s)/d) + 1 < 2^64` and `M*d - 2^(64+s) <= 2^s`, `floor(n/d) = mulhi(n, M) >> s`
/// for every `n < 2^64`.
///
/// The condition is checked here rather than assumed: a `d` for which no such `s` exists in
/// `0..=63` gets `None`, and the caller keeps `idiv`. That is the whole safety argument — this
/// function cannot return a pair that fails the paper's condition, and the paper's condition is
/// the proof.
fn magic_u64(d: u64) -> Option<(u64, u32)> {
    debug_assert!(d >= 2);
    let mut s = 0u32;
    while s < 64 {
        let num = 1u128 << (64 + s);
        let m = num / d as u128 + 1;
        if m < (1u128 << 64) && m * d as u128 - num <= (1u128 << s) {
            return Some((m as u64, s));
        }
        s += 1;
    }
    None
}

impl FnState {
    fn new() -> FnState {
        FnState {
            scopes: vec![Vec::new()],
            temp_free: Vec::new(),
            next_slot: 0,
            max_slot: 0,
            loops: Vec::new(),
            epilogue: String::new(),
            frame_at: 0,
            stack_args: 0,
        }
    }

    fn slot(&mut self, name: &str, ty: Ty) -> usize {
        let i = self.next_slot;
        self.next_slot += 1;
        self.max_slot = self.max_slot.max(i + 1);
        self.scopes.last_mut().unwrap().push((name.to_string(), i, ty));
        i
    }

    fn temp(&mut self) -> usize {
        if let Some(i) = self.temp_free.pop() {
            return i;
        }
        let i = self.next_slot;
        self.next_slot += 1;
        self.max_slot = self.max_slot.max(i + 1);
        i
    }

    fn drop_temp(&mut self, i: usize) {
        self.temp_free.push(i);
    }

    fn find(&self, name: &str) -> Option<(usize, Ty)> {
        for scope in self.scopes.iter().rev() {
            for (n, i, t) in scope.iter().rev() {
                if n == name {
                    return Some((*i, *t));
                }
            }
        }
        None
    }


}

/// `[rbp - 8*(slot+1)]`
fn disp(slot: usize) -> i32 {
    -8 * (slot as i32 + 1)
}

struct Gen<'a> {
    em: Emitter,
    fns: HashMap<String, &'a FnDecl>,
    consts: HashMap<String, &'a Expr>,
    st: FnState,
    /// Monotone counter for generated labels.
    uid: usize,
    /// Set while the emitted body is done, so the frame patch can be applied per function.
    stats_fns: usize,
    /// Which runtime routines the program actually reached. The runtime is emitted per routine
    /// rather than whole, because a `hello` that pays for `read_file` and command-line parsing
    /// is a 900-byte lie about what a `hello` costs.
    used: Usage,
    /// A program with no operating system behind it (docs/12 § 8.88).
    no_os: bool,
}

#[derive(Default, Clone, Copy)]
struct Usage {
    str: bool,
    read: bool,
    read_stdin: bool,
    write_file: bool,
    zeros: bool,
    arg: bool,
    index: bool,
    substr: bool,
    bytes_new: bool,
    set_byte: bool,
    write_bytes: bool,
}

/// What a program without an operating system may still call (`docs/12 § 8.88`): the machine,
/// and the two pure reads this language already had. Everything else is refused by name, because
/// everything else either prints, allocates, opens a socket, or starts a thread.
const NO_OS_BUILTINS: [&str; 4] = ["__store8", "__load8", "len", "byte_at"];

impl<'a> Gen<'a> {
    fn next(&mut self, tag: &str) -> String {
        self.uid += 1;
        format!(".{}#{}", tag, self.uid)
    }

    // ---- types ---------------------------------------------------------------------

    fn ty_of(&self, e: &Expr) -> Result<Ty, Refused> {
        match e {
            Expr::Int(_) => Ok(Ty::Int),
            Expr::Bool(_) => Ok(Ty::Bool),
            Expr::Str(_) => Ok(Ty::Str),
            Expr::Unit => Ok(Ty::Unit),
            Expr::Float(_) => Err(Refused::new("an `f64` literal")),
            Expr::Path(p) => {
                let name = p.last().map(|s| s.as_str()).unwrap_or("");
                if let Some((_, t)) = self.st.find(name) {
                    return Ok(t);
                }
                if let Some(c) = self.consts.get(name) {
                    return self.ty_of(c);
                }
                if self.fns.contains_key(name) {
                    return Ok(Ty::Unit);
                }
                Err(Refused::new(format!("the name `{name}` in value position")))
            }
            Expr::Call(f, _) => match &**f {
                Expr::Path(p) => {
                    let name = p.last().cloned().unwrap_or_default();
                    if let Some(t) = builtin_ty(&name) {
                        return Ok(t);
                    }
                    match self.fns.get(&name) {
                        Some(fd) => Ok(match &fd.ret {
                            None => Ty::Unit,
                            Some(t) if t == "bool" => Ty::Bool,
                            Some(t) if t == "i64" || t == "usize" || t == "u64" => Ty::Int,
                            Some(t) if t == "str" => Ty::Str,
                            Some(t) if t == "[i64]" => Ty::Arr,
                            Some(t) => return Err(Refused::new(format!("the return type `{t}`"))),
                        }),
                        None => Err(Refused::new(format!("the call `{name}(..)`"))),
                    }
                }
                _ => Err(Refused::new("a call through a value")),
            },
            Expr::Unary(op, a) => match op.as_str() {
                "!" => Ok(Ty::Bool),
                "-" => Ok(Ty::Int),
                other => {
                    let _ = a;
                    Err(Refused::new(format!("the unary operator `{other}`")))
                }
            },
            Expr::Binary(op, a, b) => match op.as_str() {
                // `+` on two strings is a concatenation (`01 § 5`), and a format slot decides how
                // to print a value from this type alone: answering `Int` here printed the address
                // of the new object (`122880000`) where the evaluator printed `karat`.
                "+" => {
                    let ta = self.ty_of(a).unwrap_or(Ty::Int);
                    let tb = self.ty_of(b).unwrap_or(Ty::Int);
                    if matches!(ta, Ty::Str) && matches!(tb, Ty::Str) {
                        Ok(Ty::Str)
                    } else if matches!(ta, Ty::Str) || matches!(tb, Ty::Str) {
                        Err(Refused::new("an operation between a `str` and a number"))
                    } else {
                        Ok(Ty::Int)
                    }
                }
                "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>" => Ok(Ty::Int),
                "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||" => Ok(Ty::Bool),
                other => {
                    let _ = (a, b);
                    Err(Refused::new(format!("the operator `{other}`")))
                }
            },
            Expr::If(_, t, f) => {
                let a = self.block_ty(t)?;
                let b = self.block_ty(f)?;
                if a != b {
                    return Err(Refused::new("an `if` whose arms have different types"));
                }
                Ok(a)
            }
            Expr::Macro(name, _) => match name.rsplit("::").next().unwrap_or(name) {
                "format" => Ok(Ty::Str),
                "println" | "print" | "eprintln" => Ok(Ty::Unit),
                _ => Err(Refused::new(format!("the macro `{name}!`"))),
            },
            Expr::Index(a, _) => match self.ty_of(a)? {
                Ty::Arr => Ok(Ty::Int),
                _ => Err(Refused::new("indexing something that is not a `[i64]`")),
            },
            Expr::Field(_, _) | Expr::StructLit(_, _) => Err(Refused::new("a struct")),
            Expr::Array(_) => Err(Refused::new("an array literal")),
            // `.len()` and the builtin `len(x)` are the same load off the object's length word
            // (`12 § 8.63`): `[u64 length][…]` for a `str`, `[i64 count][…]` for a `[i64]`, and
            // a `bytes` is the same shape as a string. The receiver's own type decides whether
            // the load means anything, so `.len()` on an `i64` is refused here rather than
            // compiled into a read of whatever the number happened to be.
            Expr::Method(recv, name, args) => {
                if name == "len" && args.is_empty() {
                    return match self.ty_of(recv)? {
                        Ty::Str | Ty::Arr => Ok(Ty::Int),
                        _ => Err(Refused::new(
                            "`.len()` on something that is not a `str`, a `[i64]` or a `bytes`",
                        )),
                    };
                }
                Err(Refused::new(format!("the method `{name}`")))
            }
            Expr::Closure(_, _, _) => Err(Refused::new("a closure")),
            Expr::Cast(_, _) => Err(Refused::new("an `as` cast")),
            Expr::Range(_, _, _) => Err(Refused::new("a range in value position")),
        }
    }

    fn block_ty(&self, b: &Block) -> Result<Ty, Refused> {
        match b.stmts.last() {
            Some(Stmt::Expr(e, _)) => self.ty_of(e),
            Some(_) => Ok(Ty::Unit),
            None => Ok(Ty::Unit),
        }
    }

    // ---- expressions ---------------------------------------------------------------

    /// The type of an expression that can be produced in a named register without any stack
    /// traffic: a literal, a string, or a load of a local. `None` means "emit it the general
    /// way", which is always correct and never wrong, only slower.
    fn leaf_ty(&self, e: &Expr) -> Option<Ty> {
        match e {
            Expr::Int(_) => Some(Ty::Int),
            Expr::Bool(_) => Some(Ty::Bool),
            Expr::Str(_) => Some(Ty::Str),
            Expr::Path(p) => {
                let name = p.last().map(|s| s.as_str()).unwrap_or("");
                self.st.find(name).map(|(_, t)| t)
            }
            _ => None,
        }
    }

    /// The same expression, emitted into `r`. Only called after `leaf_ty` said yes.
    fn leaf_emit(&mut self, e: &Expr, r: u8) {
        match e {
            Expr::Int(v) => self.em.mov_ri64(r, *v),
            Expr::Bool(b) => {
                if *b {
                    self.em.mov_ri32(r, 1);
                } else {
                    self.em.xor_rr(r, r);
                }
            }
            Expr::Str(s) => {
                let l = self.em.string(s);
                self.em.lea_rip(r, Fix::Data(l));
            }
            Expr::Path(p) => {
                let name = p.last().map(|s| s.as_str()).unwrap_or("");
                if let Some((slot, _)) = self.st.find(name) {
                    self.em.load(r, disp(slot));
                }
            }
            _ => {}
        }
    }

    /// Emit code that leaves the value in `rax`.
    fn expr(&mut self, e: &Expr) -> Result<Ty, Refused> {
        match e {
            Expr::Int(v) => {
                self.em.mov_ri64(RAX, *v);
                Ok(Ty::Int)
            }
            Expr::Bool(b) => {
                self.em.mov_ri64(RAX, if *b { 1 } else { 0 });
                Ok(Ty::Bool)
            }
            Expr::Float(_) => Err(Refused::new("an `f64` literal")),
            // A string is the address of its object: `[len][bytes…]` in `.rdata`.
            Expr::Str(s) => {
                let l = self.em.string(s);
                self.em.lea_rip(RAX, Fix::Data(l));
                Ok(Ty::Str)
            }
            Expr::Unit => {
                self.em.xor_rr(RAX, RAX);
                Ok(Ty::Unit)
            }
            Expr::Path(p) => {
                let name = p.last().map(|s| s.as_str()).unwrap_or("");
                if let Some((slot, t)) = self.st.find(name) {
                    self.em.load(RAX, disp(slot));
                    return Ok(t);
                }
                if let Some(c) = self.consts.get(name) {
                    let c = *c;
                    return self.expr(c);
                }
                Err(Refused::new(format!("the name `{name}` in value position")))
            }
            Expr::Unary(op, a) => match op.as_str() {
                "!" => {
                    self.expr(a)?;
                    self.em.mov_ri32(RCX, 1);
                    self.em.xor_rr(RAX, RCX);
                    Ok(Ty::Bool)
                }
                "-" => {
                    self.expr(a)?;
                    self.em.neg(RAX);
                    self.em.jcc(0x0, "err_ovf_neg");
                    Ok(Ty::Int)
                }
                other => Err(Refused::new(format!("the unary operator `{other}`"))),
            },
            Expr::Binary(op, a, b) => self.binary(op, a, b),
            Expr::Call(f, args) => {
                let Expr::Path(p) = &**f else {
                    return Err(Refused::new("a call through a value"));
                };
                let name = p.last().cloned().unwrap_or_default();
                if builtin_ty(&name).is_some() {
                    return self.builtin(&name, args);
                }
                let Some(fd) = self.fns.get(&name).copied() else {
                    return Err(Refused::new(format!("the call `{name}(..)`")));
                };
                // Every argument is evaluated into its own frame slot first: a call inside an
                // argument would otherwise overwrite a register the previous argument sits in.
                let mut slots = Vec::new();
                for a in args {
                    self.expr(a)?;
                    let s = self.st.temp();
                    self.em.store(RAX, disp(s));
                    slots.push(s);
                }
                if slots.len() > args.len() {
                    return Err(Refused::new("a call with more slots than arguments"));
                }
                let regs = [RCX, RDX, R8, R9];
                // Arguments five and later travel on the stack, at `[rsp+32+8*i]`; the frame
                // reserves the widest such block before any call in this body is made.
                let extra = slots.len().saturating_sub(regs.len()) as i32 * 8;
                if extra > self.st.stack_args {
                    self.st.stack_args = extra;
                }
                for (i, s) in slots.iter().enumerate() {
                    if i < regs.len() {
                        self.em.load(regs[i], disp(*s));
                    } else {
                        self.em.load(RAX, disp(*s));
                        self.em.store_rsp_reg(32 + 8 * (i as i32 - 4), RAX);
                    }
                }
                for s in slots {
                    self.st.drop_temp(s);
                }
                self.em.call(&format!("fn_{name}"));
                Ok(match &fd.ret {
                    None => Ty::Unit,
                    Some(t) if t == "bool" => Ty::Bool,
                    Some(t) if t == "str" => Ty::Str,
                    Some(t) if t == "[i64]" => Ty::Arr,
                    Some(_) => Ty::Int,
                })
            }
            Expr::If(c, t, f) => {
                let else_l = self.next("else");
                let end_l = self.next("endif");
                self.expr(c)?;
                self.em.test(RAX);
                self.em.jcc(CC_E, &else_l);
                self.block(t)?;
                self.em.jmp(&end_l);
                self.em.label(&else_l);
                self.block(f)?;
                self.em.label(&end_l);
                self.block_ty(t)
            }
            Expr::Index(a, i) => {
                // Bounds are checked against the object's own length word, so an index that
                // walks off a table traps with the interpreter's message instead of reading
                // whatever the heap put next to it.
                self.expr(a)?;
                let t = self.st.temp();
                self.em.store(RAX, disp(t));
                self.expr(i)?;
                self.em.mov_rr(RDX, RAX);
                self.em.load(RCX, disp(t));
                self.st.drop_temp(t);
                self.used.index = true;
                self.index_load();
                Ok(Ty::Int)
            }
            Expr::Macro(name, args) => self.macro_call(name, args),
            // `.len()` is the builtin `len` spelled as a method, and it is one load: the word
            // in front of the bytes or the elements (`12 § 8.63`). Everything else a method can
            // be is refused by *name*, because "a method call" told a reader nothing: the two
            // that were missing here were found by writing `.len()` in this compiler's own
            // source and reading the refusal.
            Expr::Method(recv, name, args) => {
                if name != "len" {
                    return Err(Refused::new(format!("the method `{name}`")));
                }
                if !args.is_empty() {
                    return Err(Refused::new("`.len()` with an argument"));
                }
                let t = self.expr(recv)?;
                if t != Ty::Str && t != Ty::Arr {
                    return Err(Refused::new(
                        "`.len()` on something that is not a `str`, a `[i64]` or a `bytes`",
                    ));
                }
                self.em.mov_r_indirect(RAX, RAX); // `[obj]` is the length word
                Ok(Ty::Int)
            }
            other => {
                let _ = other;
                Err(Refused::new("this expression form"))
            }
        }
    }

    // ---- builtins ------------------------------------------------------------------

    /// The builtins a program needs to read its own source and say something about it. Three,
    /// and each one is a load or a thread of two loads: `len` is `[obj]`, `byte_at` is a byte at
    /// `obj+8+i` with the out-of-range answer `0` that `karat run` gives, and `read_file` is the
    /// one call in the language that is not a pure function of its arguments.
    fn builtin(&mut self, name: &str, args: &[Expr]) -> Result<Ty, Refused> {
        if self.no_os && !NO_OS_BUILTINS.contains(&name) {
            return Err(Refused::no_os(name));
        }
        match name {
            // ---- the machine (`docs/12 § 8.88`) ----------------------------------------
            // `__store8(addr, v)` stores one byte at an address the program names, and
            // `__load8(addr)` reads one back. No bounds check: on a machine with no OS an address
            // is the program's claim, and the only thing that can disagree with it is the harness
            // that mapped the image. The evaluator does check, because its machine is 1 MiB of
            // its own rather than an address space.
            "__store8" => {
                if !self.no_os {
                    return Err(Refused(format!(
                        "`__store8` writes to an address, and this image has an operating system (docs/12 § 8.88)"
                    )));
                }
                let (Some(a), Some(v)) = (args.first(), args.get(1)) else {
                    return Err(Refused::new("`__store8` with fewer than two arguments"));
                };
                self.expr(a)?;
                let t = self.st.temp();
                self.em.store(RAX, disp(t));
                self.expr(v)?;
                self.em.mov_rr(RCX, RAX);
                self.em.load(RAX, disp(t));
                self.st.drop_temp(t);
                self.em.raw(&[0x88, 0x08]); // mov [rax], cl
                Ok(Ty::Unit)
            }
            "__load8" => {
                if !self.no_os {
                    return Err(Refused(format!(
                        "`__load8` reads an address, and this image has an operating system (docs/12 § 8.88)"
                    )));
                }
                let Some(a) = args.first() else {
                    return Err(Refused::new("`__load8` with no address"));
                };
                self.expr(a)?;
                self.em.raw(&[0x0F, 0xB6, 0x00]); // movzx eax, byte ptr [rax]
                Ok(Ty::Int)
            }
            "len" => {
                let Some(a) = args.first() else {
                    return Err(Refused::new("`len` with no argument"));
                };
                self.expr(a)?;
                self.em.mov_r_indirect(RAX, RAX); // [obj] is the length, for a str or an array
                Ok(Ty::Int)
            }
            "byte_at" => {
                let Some(s) = args.first() else {
                    return Err(Refused::new("`byte_at` with no string"));
                };
                let Some(i) = args.get(1) else {
                    return Err(Refused::new("`byte_at` with no index"));
                };
                self.expr(s)?;
                let t = self.st.temp();
                self.em.store(RAX, disp(t));
                self.expr(i)?;
                self.em.mov_rr(RCX, RAX);
                self.em.load(RAX, disp(t));
                self.st.drop_temp(t);
                self.em.mov_rr(RDX, RCX);
                self.em.mov_rr(RCX, RAX);
                self.byte_load();
                Ok(Ty::Int)
            }
            "exit" => {
                // `exit(code)`: the status is whatever the caller computed, in `rcx`, and the
                // process stops there. Nothing to flush in this engine — every write is a
                // `WriteFile` with no buffer behind it — which is why the three engines agree
                // about what a program printed before it exited (`12 § 8.8`).
                let Some(c) = args.first() else {
                    return Err(Refused::new("`exit` with no status"));
                };
                self.expr(c)?;
                self.em.mov_rr(RCX, RAX);
                self.em.call_import("ExitProcess");
                Ok(Ty::Int)
            }
            "write_byte" => {
                // One byte out: store the value, hand `rt_write` its address and a length of one.
                // The store is a machine word; the byte written is its lowest one, which is what
                // `& 255` means everywhere else in the language.
                let Some(b) = args.first() else {
                    return Err(Refused::new("`write_byte` with no byte"));
                };
                self.expr(b)?;
                let t = self.st.temp();
                self.em.store(RAX, disp(t));
                self.em.lea_rbp(RCX, disp(t));
                self.em.mov_ri32(RDX, 1);
                self.em.mov_ri32(R8, 1); // stdout
                self.call_rt("rt_write");
                self.st.drop_temp(t);
                Ok(Ty::Unit)
            }
            "read_file" => {
                let Some(p) = args.first() else {
                    return Err(Refused::new("`read_file` with no path"));
                };
                self.expr(p)?;
                self.em.mov_rr(RCX, RAX);
                self.used.read = true;
                self.used.str = true;
                self.call_rt("rt_read_file");
                Ok(Ty::Str)
            }
            "read_bytes" => {
                // The same object `rt_read_file` builds — `[i64 count][bytes]` with the count
                // being what was read — read as a buffer rather than as a string. The count was
                // never `strlen` here, so nothing is lost by taking the other name for it; the
                // type is what changes, and with it the callers that may touch it.
                let Some(p) = args.first() else {
                    return Err(Refused::new("`read_bytes` with no path"));
                };
                self.expr(p)?;
                self.em.mov_rr(RCX, RAX);
                self.used.read = true;
                self.used.str = true;
                self.call_rt("rt_read_file");
                Ok(Ty::Arr)
            }
            "write_file" => {
                let (Some(p), Some(t)) = (args.first(), args.get(1)) else {
                    return Err(Refused::new("`write_file` needs a path and a string"));
                };
                self.expr(p)?;
                let slot = self.st.temp();
                self.em.store(RAX, disp(slot));
                self.expr(t)?;
                self.em.mov_rr(RDX, RAX);
                self.em.load(RCX, disp(slot));
                self.st.drop_temp(slot);
                self.used.write_file = true;
                self.used.str = true;
                self.call_rt("rt_write_file");
                Ok(Ty::Int)
            }
            "read_stdin" => {
                self.used.read_stdin = true;
                self.used.str = true;
                self.call_rt("rt_read_stdin");
                Ok(Ty::Str)
            }
            "zeros" => {
                let Some(n) = args.first() else {
                    return Err(Refused::new("`zeros` with no length"));
                };
                self.expr(n)?;
                self.em.mov_rr(RCX, RAX);
                self.used.zeros = true;
                self.call_rt("rt_zeros");
                Ok(Ty::Arr)
            }
            "bytes" => {
                let Some(n) = args.first() else {
                    return Err(Refused::new("`bytes` with no length"));
                };
                self.expr(n)?;
                self.em.mov_rr(RCX, RAX);
                self.used.bytes_new = true;
                self.call_rt("rt_bytes_new");
                Ok(Ty::Arr)
            }
            "set_byte" => {
                // `set_byte(b, i, v)`: the store half of `byte_at`, with the same bounds rule as
                // `a[i] = v` — an index outside the buffer is `E-0700` and status 70, not a
                // silent write into the page after it.
                let (Some(b), Some(i), Some(v)) = (args.first(), args.get(1), args.get(2)) else {
                    return Err(Refused::new("`set_byte` needs a buffer, an index and a value"));
                };
                self.expr(b)?;
                let buf = self.st.temp();
                self.em.store(RAX, disp(buf));
                self.expr(i)?;
                let idx = self.st.temp();
                self.em.store(RAX, disp(idx));
                self.expr(v)?;
                self.em.mov_rr(R8, RAX);
                self.em.load(RDX, disp(idx));
                self.em.load(RCX, disp(buf));
                self.st.drop_temp(idx);
                self.st.drop_temp(buf);
                self.used.set_byte = true;
                self.byte_store();
                Ok(Ty::Unit)
            }
            "write_bytes" => {
                // `write_bytes(path, b, n)`: the first `n` bytes of the buffer. `n` is clamped to
                // `len(b)` inside the runtime, because an image is usually shorter than the space
                // reserved for it and asking for more than the buffer holds is not an error to
                // the caller — it is the count that got written.
                let (Some(p), Some(b)) = (args.first(), args.get(1)) else {
                    return Err(Refused::new("`write_bytes` needs a path and a buffer"));
                };
                self.expr(p)?;
                let path = self.st.temp();
                self.em.store(RAX, disp(path));
                self.expr(b)?;
                let buf = self.st.temp();
                self.em.store(RAX, disp(buf));
                match args.get(2) {
                    Some(n) => {
                        self.expr(n)?;
                        self.em.mov_rr(R8, RAX);
                    }
                    None => {
                        self.em.load(R8, disp(buf));
                        self.em.mov_r_indirect(R8, R8);
                    }
                }
                self.em.load(RDX, disp(buf));
                self.em.load(RCX, disp(path));
                self.st.drop_temp(buf);
                self.st.drop_temp(path);
                self.used.write_bytes = true;
                self.call_rt("rt_write_bytes");
                Ok(Ty::Int)
            }
            "arg" => {
                let Some(i) = args.first() else {
                    return Err(Refused::new("`arg` with no index"));
                };
                self.expr(i)?;
                self.em.mov_rr(RCX, RAX);
                self.used.arg = true;
                self.call_rt("rt_arg");
                Ok(Ty::Str)
            }
            "substr" => {
                let (Some(s), Some(a), Some(b)) = (args.first(), args.get(1), args.get(2)) else {
                    return Err(Refused::new("`substr` with three arguments"));
                };
                self.expr(s)?;
                let t = self.st.temp();
                self.em.store(RAX, disp(t));
                self.expr(a)?;
                let t2 = self.st.temp();
                self.em.store(RAX, disp(t2));
                self.expr(b)?;
                self.em.mov_rr(R8, RAX);
                self.em.load(RDX, disp(t2));
                self.em.load(RCX, disp(t));
                self.st.drop_temp(t2);
                self.st.drop_temp(t);
                self.used.substr = true;
                self.call_rt("rt_substr");
                Ok(Ty::Str)
            }
            other => Err(Refused::new(format!("the builtin `{other}`"))),
        }
    }

    fn binary(&mut self, op: &str, a: &Expr, b: &Expr) -> Result<Ty, Refused> {
        match op {
            "&&" | "||" => {
                // Short-circuit, so `b` is not evaluated when `a` decides: that is the
                // operator's meaning in `karat run`, and both engines must agree on it.
                let short = self.next("short");
                let end = self.next("endand");
                self.expr(a)?;
                self.em.test(RAX);
                if op == "&&" {
                    self.em.jcc(CC_E, &short);
                } else {
                    self.em.jcc(CC_NE, &short);
                }
                self.expr(b)?;
                self.em.test(RAX);
                self.em.setcc(CC_NE);
                self.em.jmp(&end);
                self.em.label(&short);
                self.em.mov_ri64(RAX, if op == "&&" { 0 } else { 1 });
                self.em.label(&end);
                return Ok(Ty::Bool);
            }
            _ => {}
        }
        // One side of a binary node is very often a name or a literal. When it is, its value is
        // loaded straight into the register the operator reads, and the spill-to-stack round trip
        // that a nested expression needs never happens — which is most of what this backend was
        // spending on `acc = acc + f(i)`.
        let (ta, tb) = if let Some(ta) = self.leaf_ty(a) {
            let tb = self.expr(b)?;
            self.em.mov_rr(RDX, RAX);
            self.leaf_emit(a, RCX);
            (ta, tb)
        } else {
            let ta = self.expr(a)?;
            match self.leaf_ty(b) {
                Some(tb) => {
                    self.em.mov_rr(RCX, RAX);
                    self.leaf_emit(b, RDX);
                    (ta, tb)
                }
                None => {
                    let t = self.st.temp();
                    self.em.store(RAX, disp(t));
                    let tb = self.expr(b)?;
                    self.em.mov_rr(RDX, RAX);
                    self.em.load(RCX, disp(t));
                    self.st.drop_temp(t);
                    (ta, tb)
                }
            }
        };
        if matches!(ta, Ty::Str) || matches!(tb, Ty::Str) {
            // Strings compare by value — length, then bytes — not by address. `==` and `!=`
            // only: ordering two texts is not something the language defines.
            if !matches!(ta, Ty::Str) || !matches!(tb, Ty::Str) {
                return Err(Refused::new("an operation between a `str` and a number"));
            }
            return match op {
                "==" => {
                    self.used.str = true;
                    self.call_rt("rt_str_eq");
                    Ok(Ty::Bool)
                }
                "!=" => {
                    self.used.str = true;
                    self.call_rt("rt_str_eq");
                    self.em.mov_ri32(RCX, 1);
                    self.em.xor_rr(RAX, RCX);
                    Ok(Ty::Bool)
                }
                "+" => {
                    // Concatenation: a new object with the two lengths summed and both bodies
                    // copied. This was the one operator `karatn` lowered and this backend refused,
                    // which is why `karat native bootstrap/karatc` stopped building the compiler
                    // once that compiler read a multi-file unit (`src = src + one`). Two engines
                    // that both call themselves direct cannot disagree about `+` on text.
                    self.used.str = true;
                    self.call_rt("rt_cat");
                    Ok(Ty::Str)
                }
                other => Err(Refused::new(format!("the operator `{other}` on `str`"))),
            };
        }
        match op {
            "+" => {
                // Inline, but still checked: the overflow flag goes to the same message and the
                // same status 1 that `rt_add` used to reach through a call. `rcx` and `rdx` are
                // untouched on that path, so the fault text prints exactly what it printed before.
                self.em.mov_rr(RAX, RCX);
                self.em.add_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_add");
                Ok(Ty::Int)
            }
            "-" => {
                self.em.mov_rr(RAX, RCX);
                self.em.sub_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_sub");
                Ok(Ty::Int)
            }
            "*" => {
                self.em.mov_rr(RAX, RCX);
                self.em.imul_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_mul");
                Ok(Ty::Int)
            }
            "/" | "%" => {
                // A constant divisor is strength-reduced here; a computed one still goes to
                // `rt_div`/`rt_rem`, which own the two traps and the `idiv`.
                if let Expr::Int(d) = b {
                    if self.const_div(op, *d).is_some() {
                        return Ok(Ty::Int);
                    }
                }
                self.call_rt(if op == "/" { "rt_div" } else { "rt_rem" });
                Ok(Ty::Int)
            }
            "==" | "!=" | "<" | "<=" | ">" | ">=" => {
                // `cmp r/m, r` compares the left operand with the right, so `a < b` is
                // `cmp a, b` + `setl` — the same direction the interpreter uses.
                self.em.cmp_rr(RCX, RDX);
                let cc = match op {
                    "==" => CC_E,
                    "!=" => CC_NE,
                    "<" => CC_L,
                    "<=" => CC_LE,
                    ">" => CC_G,
                    _ => CC_GE,
                };
                self.em.setcc(cc);
                Ok(Ty::Bool)
            }
            "&" | "|" | "^" => {
                match op {
                    "&" => self.em.and_rr(RCX, RDX),
                    "|" => self.em.or_rr(RCX, RDX),
                    _ => self.em.xor_rr(RCX, RDX),
                }
                self.em.mov_rr(RAX, RCX);
                Ok(Ty::Int)
            }
            "<<" | ">>" => {
                // `karat run` is `wrapping_shl(y as u32 & 63)` and `wrapping_shr(...)`: the count
                // is masked, the left shift wraps, the right shift is arithmetic because the
                // value is an `i64`. `shl`/`sar` with an explicit `& 63` is exactly that.
                self.em.mov_rr(RAX, RCX);
                self.em.mov_rr(RCX, RDX);
                self.em.mov_ri32(RDX, 63);
                self.em.and_rr(RCX, RDX);
                if op == "<<" {
                    self.em.shl_cl(RAX);
                } else {
                    self.em.sar_cl(RAX);
                }
                Ok(Ty::Int)
            }
            other => Err(Refused::new(format!("the operator `{other}`"))),
        }
    }

    /// `rax = rcx <op> rdx` for `+ - * / %`: three inlined with their overflow check still on
    /// the `jo` that `rt_add` and friends used to take, two kept as calls because `/` and `%`
    /// own the divide-by-zero and `i64::MIN / -1` traps and the `idiv` itself.
    fn arith(&mut self, op: &str) -> Result<(), Refused> {
        match op {
            "+" => {
                self.em.mov_rr(RAX, RCX);
                self.em.add_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_add");
            }
            "-" => {
                self.em.mov_rr(RAX, RCX);
                self.em.sub_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_sub");
            }
            "*" => {
                self.em.mov_rr(RAX, RCX);
                self.em.imul_rr(RAX, RDX);
                self.em.jcc(0x0, "err_ovf_mul");
            }
            "/" => self.call_rt("rt_div"),
            "%" => self.call_rt("rt_rem"),
            other => return Err(Refused::new(format!("the operator `{other}`"))),
        }
        Ok(())
    }

    /// `/ d` and `% d` for a constant `d`, with no `idiv`.
    ///
    /// `idiv` is the slowest scalar instruction on x86-64 — twenty to forty cycles, and it
    /// blocks the divider's neighbours — so a loop whose body divides by a literal spends most
    /// of its time there. Three cases, in the order they are decided:
    ///
    /// - `d == 0` or `d == -1`: not handled here. Those two are the trap owners (`division by
    ///   zero`, and `MIN / -1`), and `rt_div`/`rt_rem` keep them, message for message.
    /// - `|d|` a power of two: a shift, with the bias `(x >> 63) & (d-1)` added first so an
    ///   arithmetic shift rounds toward zero the way truncation does rather than toward minus
    ///   infinity. `%` is the same bias followed by a mask and a subtraction.
    /// - any other `d`: `|x| * M >> (64 + s)`, then the sign put back. `M` and `s` come from
    ///   `magic_u64`, which checks its own answer against Granlund and Montgomery's condition
    ///   before returning it and answers `None` rather than a guess — in which case this
    ///   function declines and the caller leaves `idiv` in place. A wrong quotient is worse
    ///   than a slow one.
    ///
    /// `x` arrives in `rcx`; the answer leaves in `rax`, which is where every other operator
    /// in this backend leaves it. Nothing here traps, because none of these cases can.
    fn const_div(&mut self, op: &str, d: i64) -> Option<()> {
        if d == 0 || d == -1 {
            return None;
        }
        let neg_d = d < 0;
        let magnitude = d.unsigned_abs();
        if op == "/" && d == 1 {
            self.em.mov_rr(RAX, RCX);
            return Some(());
        }
        if op == "%" && (d == 1 || d == -1) {
            self.em.xor_rr(RAX, RAX);
            return Some(());
        }
        let power = magnitude.is_power_of_two();
        if power {
            let k = magnitude.trailing_zeros() as u8; // 1..=63; 1 is `d == ±2`
            self.em.mov_rr(RAX, RCX);
            self.em.mov_rr(R9, RAX);
            self.em.sar_imm(R9, 63); // all ones when the dividend is negative, else zero
            if op == "/" {
                if k == 0 {
                    // `d == ±1` was answered above, so this is unreachable; keeping the
                    // identity here rather than panicking keeps the emitter total.
                } else {
                    self.bias(R9, k);
                    self.em.add_rr(RAX, R9);
                    self.em.sar_imm(RAX, k);
                }
                if neg_d {
                    self.em.neg(RAX);
                }
                return Some(());
            }
            // `%`: `((x + bias) & (|d|-1)) - bias`, which is `x - (x/|d|)*|d|` without the
            // multiply, and has the sign of the dividend as truncation requires.
            self.bias(R9, k);
            self.mask_const(k);
            self.em.add_rr(RAX, R9);
            self.em.and_rr(RAX, R10);
            self.em.sub_rr(RAX, R9);
            return Some(());
        }
        if op == "%" && magnitude == 1 {
            self.em.xor_rr(RAX, RAX);
            return Some(());
        }
        let (magic, shift) = magic_u64(magnitude)?;
        // `rax = |x|`, exactly, including for `i64::MIN`: `(x ^ m) - m` with `m` all ones is
        // `~x + 1`, which is 2^63 in a 64-bit register and is what the unsigned divide wants.
        self.em.mov_rr(RAX, RCX);
        self.em.mov_rr(R9, RAX);
        self.em.sar_imm(R9, 63);
        self.em.xor_rr(RAX, R9);
        self.em.sub_rr(RAX, R9);
        self.em.mov_ri64(R10, magic as i64);
        self.em.mul_rr(R10); // rdx:rax = |x| * M, unsigned
        self.em.mov_rr(RAX, RDX);
        if shift > 0 {
            self.em.shr_imm(RAX, shift as u8);
        }
        // Put the sign back: the quotient is negative iff exactly one of `x`, `d` is.
        if neg_d {
            self.em.mov_ri64(R10, -1);
            self.em.xor_rr(R9, R10);
        }
        self.em.xor_rr(RAX, R9);
        self.em.sub_rr(RAX, R9);
        if op == "/" {
            return Some(());
        }
        // `x % d = x - (x / d) * d`, and `q * d` cannot overflow because `|q*d| <= |x|`.
        self.em.mov_ri64(R10, d);
        self.em.imul_rr(RAX, R10);
        self.em.mov_rr(R11, RCX);
        self.em.sub_rr(R11, RAX);
        self.em.mov_rr(RAX, R11);
        Some(())
    }

    /// `r &= (1 << k) - 1`, for the bias of a power-of-two division.
    fn bias(&mut self, r: u8, k: u8) {
        let mask = (1u64 << k) - 1;
        if k <= 31 {
            self.em.and_imm32(r, mask as i32);
        } else {
            self.em.mov_ri64(R10, mask as i64);
            self.em.and_rr(r, R10);
        }
    }

    /// `r10 = (1 << k) - 1`, the mask a power-of-two modulo needs twice.
    fn mask_const(&mut self, k: u8) {
        self.em.mov_ri64(R10, ((1u64 << k) - 1) as i64);
    }

    /// Call a runtime routine: `rcx` and `rdx` already hold its arguments.
    fn call_rt(&mut self, name: &str) {
        self.em.call(name);
    }

    /// A checked element read, inline: `rcx` names the array, `rdx` the index, the answer lands
    /// in `rax`. This replaces a call to `rt_index` — same two comparisons, same message, four
    /// instructions fewer on the path that succeeds, and an addressing mode instead of a shift
    /// and an add. The trap is still the runtime's: the slow path walks into `err_bounds` with
    /// the two registers it already expects, so a bad index reads exactly what it read before.
    fn index_load(&mut self) {
        let slow = self.next("ix_slow");
        let done = self.next("ix_done");
        self.em.mov_r_indirect(R8, RCX); // [obj] is the length
        self.em.test(RDX);
        self.em.jcc(CC_L, &slow);
        self.em.cmp_rr(RDX, R8);
        self.em.jcc(CC_GE, &slow);
        self.em.load_elem(RAX, RCX, RDX, 8);
        self.em.jmp(&done);
        self.em.label(&slow);
        self.em.mov_rr(RCX, RDX);
        self.em.mov_rr(RDX, R8);
        self.em.jmp("err_bounds");
        self.em.label(&done);
    }

    /// A checked element write, inline: `rcx` the array, `rdx` the index, `r8` the value. The
    /// length word is read into `r9`, not `r8`, because `r8` is the value and a register is
    /// cheaper than a temporary.
    fn index_store(&mut self) {
        let slow = self.next("is_slow");
        let done = self.next("is_done");
        self.em.mov_r_indirect(R9, RCX);
        self.em.test(RDX);
        self.em.jcc(CC_L, &slow);
        self.em.cmp_rr(RDX, R9);
        self.em.jcc(CC_GE, &slow);
        self.em.store_elem(RCX, RDX, R8, 8);
        self.em.jmp(&done);
        self.em.label(&slow);
        self.em.mov_rr(RCX, RDX);
        self.em.mov_rr(RDX, R9);
        self.em.jmp("err_bounds");
        self.em.label(&done);
    }

    /// One byte, inline: `rcx` the buffer, `rdx` the index, the answer in `rax`. Out of range is
    /// zero, not a trap — that is `byte_at`'s contract, and it is what lets a scanner read one
    /// byte past the end and stop on the sentinel instead of on a branch of its own.
    fn byte_load(&mut self) {
        let zero = self.next("bt_zero");
        let done = self.next("bt_done");
        self.em.test(RDX);
        self.em.jcc(CC_L, &zero);
        self.em.mov_r_indirect(R8, RCX);
        self.em.cmp_rr(RDX, R8);
        self.em.jcc(CC_GE, &zero);
        self.em.load_byte(RAX, RCX, RDX, 8);
        self.em.jmp(&done);
        self.em.label(&zero);
        self.em.xor_rr(RAX, RAX);
        self.em.label(&done);
    }

    /// One byte, inline, checked: `rcx` the buffer, `rdx` the index, `r8` the value. A write is
    /// the half of `byte_at` that cannot answer 0, so it traps like `a[i] = v` does.
    fn byte_store(&mut self) {
        let slow = self.next("bs_slow");
        let done = self.next("bs_done");
        self.em.mov_r_indirect(R9, RCX);
        self.em.test(RDX);
        self.em.jcc(CC_L, &slow);
        self.em.cmp_rr(RDX, R9);
        self.em.jcc(CC_GE, &slow);
        self.em.store_byte(RCX, RDX, R8, 8);
        self.em.jmp(&done);
        self.em.label(&slow);
        self.em.mov_rr(RCX, RDX);
        self.em.mov_rr(RDX, R9);
        self.em.jmp("err_bounds");
        self.em.label(&done);
    }

    // ---- printing ------------------------------------------------------------------

    fn macro_call(&mut self, name: &str, args: &[Expr]) -> Result<Ty, Refused> {
        // A print is a console, and a console is an operating system: in an image built with
        // `--no-os` there is no `WriteFile` to reach, so the refusal names the print and says why
        // rather than leaving an unfixed `rt_write` behind (`docs/12 § 8.88`, `§ 8.93`).
        if self.no_os {
            return Err(Refused::no_os("print"));
        }
        let short = name.rsplit("::").next().unwrap_or(name);
        let (newline, fd) = match short {
            "println" => (true, 1),
            "print" => (false, 1),
            "eprintln" => (true, 2),
            "format" => return Err(Refused::new("`format!`")),
            other => return Err(Refused::new(format!("the macro `{other}!`"))),
        };
        let Some((fmt, rest)) = args.split_first() else {
            if newline {
                self.write_literal("\n", fd);
            }
            return Ok(Ty::Unit);
        };
        let text = self.format_string(fmt)?;
        let mut next_arg = 0usize;
        let mut chunk = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' => {
                    if chars.peek() == Some(&'{') {
                        chars.next();
                        chunk.push('{');
                        continue;
                    }
                    // `{}` only. A width or a name would need the interpreter's formatter,
                    // and a half-implemented one is worse than a refusal (`docs/12 § 8.8`).
                    if chars.peek() != Some(&'}') {
                        return Err(Refused::new("a format spec (only `{}` is in the subset)"));
                    }
                    chars.next();
                    if !chunk.is_empty() {
                        let s = std::mem::take(&mut chunk);
                        self.write_literal(&s, fd);
                    }
                    let Some(a) = rest.get(next_arg) else {
                        return Err(Refused::new("a `{}` with no argument for it"));
                    };
                    next_arg += 1;
                    self.write_value(a, fd)?;
                }
                '}' => {
                    if chars.peek() == Some(&'}') {
                        chars.next();
                    }
                    chunk.push('}');
                }
                other => chunk.push(other),
            }
        }
        if !chunk.is_empty() {
            self.write_literal(&chunk, fd);
        }
        if newline {
            self.write_literal("\n", fd);
        }
        let _ = fd;
        Ok(Ty::Unit)
    }

    /// The format string: a literal, or a `const` that names one.
    fn format_string(&mut self, e: &Expr) -> Result<String, Refused> {
        match e {
            Expr::Str(s) => Ok(s.clone()),
            Expr::Path(p) => {
                let name = p.last().cloned().unwrap_or_default();
                match self.consts.get(&name) {
                    Some(Expr::Str(s)) => Ok(s.clone()),
                    Some(_) => Err(Refused::new("a `const` that is not a string")),
                    None => Err(Refused::new(format!("the format string `{name}`"))),
                }
            }
            _ => Err(Refused::new("a computed format string")),
        }
    }

    fn write_literal(&mut self, s: &str, fd: i32) {
        if s.is_empty() {
            return;
        }
        let label = self.em.string(s);
        self.em.lea_rip(RCX, Fix::Data(label));
        // Past the length word: `rt_write` is given bytes and a count, not an object.
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, s.len() as i64);
        self.em.mov_ri64(R8, fd as i64);
        self.em.call("rt_write");
    }

    fn write_value(&mut self, e: &Expr, fd: i32) -> Result<(), Refused> {
        let t = self.ty_of(e)?;
        match t {
            Ty::Str => {
                // Any `str` value is one word: the address of a `[len][bytes…]` object, so
                // printing one is a load of the length and a write of the bytes behind it.
                match e {
                    Expr::Str(s) => {
                        self.write_literal(s, fd);
                        Ok(())
                    }
                    Expr::Path(p)
                        if p.last().map(|n| self.consts.contains_key(n)).unwrap_or(false) =>
                    {
                        let name = p.last().cloned().unwrap_or_default();
                        match self.consts.get(&name) {
                            Some(Expr::Str(s)) => {
                                let s = s.clone();
                                self.write_literal(&s, fd);
                                Ok(())
                            }
                            _ => Err(Refused::new("printing a `const` that is not a string")),
                        }
                    }
                    _ => {
                        self.expr(e)?;
                        self.em.mov_rr(RCX, RAX);
                        self.em.mov_ri64(R8, fd as i64);
                        self.em.call("rt_str");
                        Ok(())
                    }
                }
            }
            Ty::Bool => {
                self.expr(e)?;
                self.em.mov_rr(RCX, RAX);
                self.em.mov_ri64(R8, fd as i64);
                self.em.call("rt_bool");
                Ok(())
            }
            Ty::Int => {
                self.expr(e)?;
                self.em.mov_rr(RCX, RAX);
                self.em.mov_ri64(R8, fd as i64);
                self.em.call("rt_i64");
                Ok(())
            }
            Ty::Unit => Err(Refused::new("printing `()`")),
            Ty::Arr => Err(Refused::new("printing a `[i64]`")),
        }
    }

    // ---- statements ----------------------------------------------------------------

    fn block(&mut self, b: &Block) -> Result<(), Refused> {
        self.st.scopes.push(Vec::new());
        let mut result = Ok(());
        for s in &b.stmts {
            result = self.stmt(s);
            if result.is_err() {
                break;
            }
        }
        self.st.scopes.pop();
        result
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), Refused> {
        match s {
            Stmt::Let(name, e) => {
                let t = self.expr(e)?;
                let slot = self.st.slot(name, t);
                self.em.store(RAX, disp(slot));
                Ok(())
            }
            Stmt::Assign(place, op, value) => {
                if let Expr::Index(base, idx) = place {
                    if op.is_none() {
                        // `a[i] = v`: the base, the index and the value are each evaluated once,
                        // in source order, into slots — an index expression may itself read a
                        // table.
                        self.expr(base)?;
                        let b = self.st.temp();
                        self.em.store(RAX, disp(b));
                        self.expr(idx)?;
                        let i = self.st.temp();
                        self.em.store(RAX, disp(i));
                        let t = self.expr(value)?;
                        if t != Ty::Int {
                            return Err(Refused::new("storing a non-integer in a `[i64]`"));
                        }
                        self.em.mov_rr(R8, RAX);
                        self.em.load(RDX, disp(i));
                        self.em.load(RCX, disp(b));
                        self.st.drop_temp(i);
                        self.st.drop_temp(b);
                        self.used.index = true;
                        self.index_store();
                        return Ok(());
                    }
                    // `a[i] op= v`: the base and the index are evaluated once, the element is
                    // read through the same bounds-checked helper as `a[i]`, the right-hand side
                    // goes through the same helper as `x op= v`, and the answer is written back
                    // the way `a[i] = v` writes it. Nothing here is a second decision point, so
                    // a table read and a table write keep exactly the semantics they have alone.
                    let op = op.clone().unwrap_or_default();
                    let t = self.expr(base)?;
                    if t != Ty::Arr {
                        return Err(Refused::new("indexing something that is not a `[i64]`"));
                    }
                    let b = self.st.temp();
                    self.em.store(RAX, disp(b));
                    let t = self.expr(idx)?;
                    if t != Ty::Int {
                        return Err(Refused::new("a non-integer index"));
                    }
                    let i = self.st.temp();
                    self.em.store(RAX, disp(i));
                    self.em.load(RCX, disp(b));
                    self.em.load(RDX, disp(i));
                    self.used.index = true;
                    self.index_load();
                    let e = self.st.temp();
                    self.em.store(RAX, disp(e));
                    let t2 = self.expr(value)?;
                    if t2 != Ty::Int {
                        return Err(Refused::new("a compound assignment with a non-integer"));
                    }
                    self.em.mov_rr(RDX, RAX);
                    self.em.load(RCX, disp(e));
                    self.arith(&op)?;
                    self.em.mov_rr(R8, RAX);
                    self.em.load(RDX, disp(i));
                    self.em.load(RCX, disp(b));
                    self.st.drop_temp(e);
                    self.st.drop_temp(i);
                    self.st.drop_temp(b);
                    self.index_store();
                    return Ok(());
                }
                let Expr::Path(p) = place else {
                    return Err(Refused::new("assignment to something other than a name"));
                };
                let name = p.last().cloned().unwrap_or_default();
                let Some((slot, t)) = self.st.find(&name) else {
                    return Err(Refused::new(format!("assignment to `{name}`, which is not a local")));
                };
                if let Some(op) = op {
                    // `x += e` is `x = x + e`, and it goes through the same checked helper as
                    // `x + e` — there is one arithmetic decision point, not two. The bit
                    // operations have no helper because they cannot trap, so they are inlined
                    // exactly as `binary` inlines them.
                    //
                    // The right-hand side is evaluated *first*: an expression is free to use
                    // `rcx` for its own reasons (`a * b` loads its left operand through
                    // `rcx`), so loading `x` before it would hand the helper the wrong left
                    // operand — `t += k * k` would compute `k + k * k` and still look plausible.
                    let t2 = self.expr(value)?;
                    if t2 != Ty::Int || t != Ty::Int {
                        return Err(Refused::new("a compound assignment on a non-integer"));
                    }
                    self.em.mov_rr(RDX, RAX);
                    self.em.load(RCX, disp(slot));
                    if matches!(op.as_str(), "&" | "|" | "^") {
                        match op.as_str() {
                            "&" => self.em.and_rr(RCX, RDX),
                            "|" => self.em.or_rr(RCX, RDX),
                            _ => self.em.xor_rr(RCX, RDX),
                        }
                        self.em.mov_rr(RAX, RCX);
                        self.em.store(RAX, disp(slot));
                        return Ok(());
                    }
                    self.arith(op.as_str())?;
                    self.em.store(RAX, disp(slot));
                    return Ok(());
                }
                let t2 = self.expr(value)?;
                if t2 != t {
                    return Err(Refused::new(format!("assigning a {t2:?} to `{name}`, a {t:?}")));
                }
                self.em.store(RAX, disp(slot));
                Ok(())
            }
            Stmt::Expr(e, _) => {
                self.expr(e)?;
                Ok(())
            }
            Stmt::Block(b) => self.block(b),
            Stmt::If(c, t, e) => {
                let else_l = self.next("else");
                let end_l = self.next("endif");
                self.expr(c)?;
                self.em.test(RAX);
                self.em.jcc(CC_E, &else_l);
                self.block(t)?;
                match e {
                    Some(_) => self.em.jmp(&end_l),
                    None => {}
                }
                self.em.label(&else_l);
                if let Some(e) = e {
                    self.stmt(e)?;
                }
                if e.is_some() {
                    self.em.label(&end_l);
                }
                Ok(())
            }
            Stmt::While(c, body, _) => {
                // The `invariant`/`decreases` clauses are `check`'s business: the evaluator
                // ignores them, and so does this backend, because a clause that changes the
                // answer would be a clause the other two engines also honour.
                let top = self.next("while");
                let end = self.next("endwhile");
                self.em.label(&top);
                self.expr(c)?;
                self.em.test(RAX);
                self.em.jcc(CC_E, &end);
                self.st.loops.push((top.clone(), end.clone()));
                let r = self.block(body);
                self.st.loops.pop();
                r?;
                self.em.jmp(&top);
                self.em.label(&end);
                Ok(())
            }
            Stmt::Loop(body, _) => {
                let top = self.next("loop");
                let end = self.next("endloop");
                self.em.label(&top);
                self.st.loops.push((top.clone(), end.clone()));
                let r = self.block(body);
                self.st.loops.pop();
                r?;
                self.em.jmp(&top);
                self.em.label(&end);
                Ok(())
            }
            Stmt::For(name, iter, body) => {
                let Expr::Range(lo, hi, incl) = iter else {
                    return Err(Refused::new("a `for` over something other than a range"));
                };
                self.expr(lo)?;
                let slot = self.st.slot(name, Ty::Int);
                self.em.store(RAX, disp(slot));
                let hi_slot = self.st.temp();
                self.expr(hi)?;
                self.em.store(RAX, disp(hi_slot));
                let top = self.next("for");
                let end = self.next("endfor");
                self.em.label(&top);
                self.em.load(RCX, disp(slot));
                self.em.load(RDX, disp(hi_slot));
                self.em.cmp_rr(RCX, RDX);
                // `a..b` stops when `i >= b`; `a..=b` stops when `i > b`. The flags are the
                // opposite way round from the spelling, which is exactly the sort of thing a
                // fixture that prints the loop variable catches and an "it ran" does not.
                self.em.jcc(if *incl { CC_G } else { CC_GE }, &end);
                self.st.loops.push((top.clone(), end.clone()));
                let saved_temp_hi = hi_slot;
                let r = self.block(body);
                self.st.loops.pop();
                if let Err(e) = r {
                    self.st.drop_temp(saved_temp_hi);
                    return Err(e);
                }
                // `i += 1`, through the checked helper: a loop that runs past `i64::MAX`
                // traps in both engines instead of wrapping.
                self.em.load(RCX, disp(slot));
                self.em.mov_ri64(RDX, 1);
                self.arith("+")?;
                self.em.store(RAX, disp(slot));
                self.em.jmp(&top);
                self.em.label(&end);
                self.st.drop_temp(saved_temp_hi);
                Ok(())
            }
            Stmt::Return(v) => {
                match v {
                    Some(e) => {
                        self.expr(e)?;
                    }
                    None => {
                        self.em.xor_rr(RAX, RAX);
                    }
                }
                let ep = self.st.epilogue.clone();
                self.em.jmp(&ep);
                Ok(())
            }
            Stmt::Break => match self.st.loops.last() {
                Some((_, end)) => {
                    let end = end.clone();
                    self.em.jmp(&end);
                    Ok(())
                }
                None => Err(Refused::new("`break` outside a loop")),
            },
            Stmt::Continue => match self.st.loops.last() {
                Some((top, _)) => {
                    let top = top.clone();
                    self.em.jmp(&top);
                    Ok(())
                }
                None => Err(Refused::new("`continue` outside a loop")),
            },
            Stmt::Match(_, _) => Err(Refused::new("`match`")),
        }
    }

    // ---- functions -----------------------------------------------------------------

    fn function(&mut self, f: &FnDecl) -> Result<(), Refused> {
        if f.self_param {
            return Err(Refused::new(format!("the method `{}`", f.name)));
        }
        for (p, t) in f.params.iter().zip(f.param_types.iter()) {
            if t != "i64" && t != "bool" && t != "usize" && t != "u64" && t != "str" && t != "[i64]"
                && t != "bytes"
            {
                return Err(Refused::new(format!("the parameter type `{t}` of `{p}`")));
            }
        }
        self.st = FnState::new();
        self.em.label(&format!("fn_{}", f.name));
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.st.frame_at = self.em.sub_rsp();

        let regs = [RCX, RDX, R8, R9];
        let mut params = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let ty = match f.param_types.get(i).map(|s| s.as_str()) {
                Some("bool") => Ty::Bool,
                Some("str") => Ty::Str,
                Some("[i64]") => Ty::Arr,
                // A `bytes` parameter is a pointer to `[i64 count][bytes]`, which is the same
                // one word as an array and the same object `len` already reads: the type is
                // accepted here so a function that fills a buffer can be written in this subset
                // at all (`docs/01 § 19`).
                Some("bytes") => Ty::Arr,
                _ => Ty::Int,
            };
            let slot = self.st.slot(p, ty);
            params.push((slot, i));
        }
        for (slot, i) in params {
            if i < regs.len() {
                self.em.store(regs[i], disp(slot));
            } else {
                // The fifth and later parameters are above the return address, at
                // `[rbp + 48 + 8*(i-4)]`: eight bytes of return address, 32 of shadow space
                // and the pushed `rbp` sit between the caller's slot and this frame.
                self.em.load(RAX, 48 + 8 * (i as i32 - 4));
                self.em.store(RAX, disp(slot));
            }
        }

        let epilogue = self.next("ret");
        self.st.epilogue = epilogue.clone();
        let declared = f.ret.is_some();
        self.block(&f.body)?;
        if !declared {
            self.em.xor_rr(RAX, RAX);
        }
        self.em.label(&epilogue);
        self.em.leave();
        self.em.ret();

        // The frame is known only now, and it must be a multiple of 16 so the aligned `rsp`
        // stays aligned through every `sub rsp`. The 32 bytes above the frame are the shadow
        // space, and `stack_args` on top of it is where this body's widest call puts its fifth
        // and later arguments.
        let slots = 8 * self.st.max_slot as i32;
        let frame = ((slots + 32 + self.st.stack_args + 15) / 16) * 16;
        let at = self.st.frame_at;
        self.em.code[at..at + 4].copy_from_slice(&frame.to_le_bytes());
        self.stats_fns += 1;
        Ok(())
    }

    // ---- the runtime ---------------------------------------------------------------

    /// The whole runtime: three writing routines, five checked arithmetic routines, the
    /// messages they print, and nothing else. It is emitted as machine code, not compiled from
    /// C, because compiling C is the dependency this backend exists to remove.
    /// `rt_div(rcx = a, rdx = b)` → `rax`, and `rt_rem` → `rax`: the two traps `idiv` cannot
    /// express (`b == 0`, and `MIN / -1`) checked before the division, so a quotient that the
    /// hardware would fault on becomes a jump to `err_divzero`/`err_ovf_div` instead
    /// (`docs/12 § 8.9`).
    fn rt_div_rem(&mut self) {
        self.em.label("rt_div");
        self.em.test(RDX);
        self.em.jcc(CC_E, "err_divzero");
        self.em.cmp_imm8(RDX, -1);
        let ok = self.next("divok");
        self.em.jcc(CC_NE, &ok);
        self.em.mov_ri64(RAX, i64::MIN);
        self.em.cmp_rr(RAX, RCX);
        self.em.jcc(CC_E, "err_ovf_div");
        self.em.label(&ok);
        self.em.mov_rr(RAX, RCX);
        self.em.mov_rr(R9, RDX);
        self.em.cqto();
        self.em.idiv(R9);
        self.em.ret();

        self.em.label("rt_rem");
        self.em.test(RDX);
        self.em.jcc(CC_E, "err_divzero");
        self.em.cmp_imm8(RDX, -1);
        let ok = self.next("remok");
        self.em.jcc(CC_NE, &ok);
        self.em.mov_ri64(RAX, i64::MIN);
        self.em.cmp_rr(RAX, RCX);
        self.em.jcc(CC_E, "err_ovf_rem");
        self.em.label(&ok);
        self.em.mov_rr(RAX, RCX);
        self.em.mov_rr(R9, RDX);
        self.em.cqto();
        self.em.idiv(R9);
        self.em.mov_rr(RAX, RDX);
        self.em.ret();
    }

    fn runtime(&mut self) -> Result<(), Refused> {
        // A `--no-os` image needs no runtime: every routine below reaches a `kernel32` entry point
        // sooner or later, and the two things the machine does offer are single instructions that
        // `builtin` emits inline instead (`docs/12 § 8.88`).
        if self.no_os {
            // The arithmetic still checks: `add`/`sub`/`mul`/`neg`/`/`/`%` and a bounds test jump to
            // one of eight labels when the answer would be wrong. What a machine with no operating
            // system does about that is `ud2` — the fault is the message, because there is nobody
            // here to print one to (`docs/12 § 8.88`).
            for t in [
                "err_ovf_add",
                "err_ovf_sub",
                "err_ovf_mul",
                "err_ovf_neg",
                "err_ovf_div",
                "err_ovf_rem",
                "err_divzero",
                "err_bounds",
            ] {
                self.em.label(t);
                self.em.raw(&[0x0F, 0x0B]); // ud2
            }
            // `/` and `%` by a variable are still checked, and still by `idiv`; the two routines
            // reach nothing but the traps above, so they are the one part of the runtime a
            // freestanding image keeps (`docs/12 § 8.88`).
            self.rt_div_rem();
            return Ok(());
        }

        // `rt_write(rcx = bytes, rdx = len, r8 = fd)`
        self.em.label("rt_write");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&64i32.to_le_bytes());
        self.em.store(RCX, -8);
        self.em.store(RDX, -16);
        self.em.store(R8, -24);
        self.em.store_imm(-32, 0);
        self.em.mov_ri32(RCX, -11);
        self.em.cmp_mem_imm8(-24, 2);
        let out = self.next("stdout");
        let got = self.next("handle");
        self.em.jcc(CC_NE, &out);
        self.em.mov_ri32(RCX, -12);
        self.em.jmp(&got);
        self.em.label(&out);
        self.em.mov_ri32(RCX, -11);
        self.em.label(&got);
        self.em.call_import("GetStdHandle");
        self.em.store(RAX, -40);
        self.em.load(RCX, -40);
        self.em.load(RDX, -8);
        self.em.load(R8, -16);
        self.em.lea_rbp(R9, -32);
        self.em.store_rsp_imm(32, 0);
        self.em.call_import("WriteFile");
        self.em.leave();
        self.em.ret();

        // `rt_i64(rcx = value, r8 = fd)`: unsigned division by 10 on the magnitude, which is
        // exactly right for `i64::MIN` (its magnitude is 2^63, which `neg` leaves intact).
        self.em.label("rt_i64");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.sub_rsp();
        // Frame: 88 bytes, so `rsp % 16 == 0` at the `call rt_write` below. The digit buffer is
        // `[rbp-8 .. rbp-64)` and the descriptor sits at `-72`, clear of it: writing the digits
        // downward must not run into the handle being saved for the write.
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&88i32.to_le_bytes());
        // The descriptor goes in a frame slot before `r8` becomes the buffer cursor: reading it
        // back out of a register it was never in is the class of bug that would print the
        // number to the wrong handle and still look right on a terminal.
        self.em.store(R8, -72);
        self.em.lea_rbp(R8, -8);
        self.em.mov_rr(RAX, RCX);
        self.em.xor_rr(R9, R9);
        self.em.test(RAX);
        let pos = self.next("pos");
        self.em.jcc(CC_GE, &pos);
        self.em.mov_ri64(R9, 1);
        self.em.neg(RAX);
        self.em.label(&pos);
        self.em.mov_ri64(R10, 10);
        let digits = self.next("digits");
        self.em.label(&digits);
        self.em.xor_rr(RDX, RDX);
        self.em.div_unsigned(R10);
        self.em.raw(&[0x80, 0xC2, 0x30]); // add dl, '0'
        self.em.raw(&[0x49, 0xFF, 0xC8]); // dec r8
        self.em.raw(&[0x41, 0x88, 0x10]); // mov [r8], dl
        self.em.test(RAX);
        self.em.jcc(CC_NE, &digits);
        self.em.test(R9);
        let sign_done = self.next("sign");
        self.em.jcc(CC_E, &sign_done);
        self.em.raw(&[0x49, 0xFF, 0xC8]); // dec r8
        self.em.raw(&[0x41, 0xC6, 0x00, b'-' as u8]); // mov byte [r8], '-'
        self.em.label(&sign_done);
        self.em.lea_rbp(RDX, -8);
        self.em.sub_rr(RDX, R8);
        self.em.mov_rr(RCX, R8);
        self.em.load(R8, -72);
        // `call`, not a tail call: the digits live in this frame, and `rt_write` pushes its own
        // frame onto the same stack. Leaving first would hand it a buffer inside its own frame.
        self.em.call("rt_write");
        self.em.leave();
        self.em.ret();

        // `rt_bool(rcx = 0|1, r8 = fd)`
        self.em.label("rt_bool");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.test(RCX);
        let f = self.next("bfalse");
        let w = self.next("bwrite");
        self.em.jcc(CC_E, &f);
        let t = self.em.string("true");
        self.em.lea_rip(RCX, Fix::Data(t));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, 4);
        self.em.jmp(&w);
        self.em.label(&f);
        let fl = self.em.string("false");
        self.em.lea_rip(RCX, Fix::Data(fl));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, 5);
        self.em.label(&w);
        self.em.call("rt_write");
        self.em.leave();
        self.em.ret();

        // `rt_str(rcx = str object, r8 = fd)`: the length is the object's first word and the
        // bytes follow it, so printing a string is three instructions and a write.
        self.em.label("rt_str");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&32i32.to_le_bytes());
        self.em.mov_r_indirect(RDX, RCX);
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.call("rt_write");
        self.em.leave();
        self.em.ret();

        // `rt_str_eq(rcx, rdx)`: equal length, then equal bytes. Address equality is not string
        // equality — that accident is exactly why the runtime compares contents.
        self.em.label("rt_str_eq");
        self.em.cmp_rr(RCX, RDX);
        let same = self.next("seq_same");
        let differ = self.next("seq_diff");
        let loop_at = self.next("seq_loop");
        self.em.jcc(CC_E, &same);
        self.em.mov_r_indirect(R8, RCX);
        self.em.mov_r_indirect(R9, RDX);
        self.em.cmp_rr(R8, R9);
        self.em.jcc(CC_NE, &differ);
        self.em.xor_rr(R10, R10);
        self.em.label(&loop_at);
        self.em.cmp_rr(R10, R8);
        self.em.jcc(CC_GE, &same);
        self.em.mov_rr(RAX, RCX);
        self.em.add_rr(RAX, R10);
        self.em.movzx_disp8(RAX, RAX, 8);
        self.em.mov_rr(R9, RDX);
        self.em.add_rr(R9, R10);
        self.em.movzx_disp8(R9, R9, 8);
        self.em.cmp_rr(RAX, R9);
        self.em.jcc(CC_NE, &differ);
        self.em.add_imm8(R10, 1);
        self.em.jmp(&loop_at);
        self.em.label(&same);
        self.em.mov_ri64(RAX, 1);
        self.em.ret();
        self.em.label(&differ);
        self.em.xor_rr(RAX, RAX);
        self.em.ret();

        // `rt_cat(rcx = a, rdx = b)` → a new string object: one length word, the two bodies in
        // order, and a tail that is already zero because `VirtualAlloc` hands back zeroed pages.
        // The only failure is a heap that will not grow, and it exits 1 rather than hand back
        // half a string.
        self.em.label("rt_cat");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&64i32.to_le_bytes());
        self.em.store(RCX, -8);
        self.em.store(RDX, -16);
        self.em.mov_r_indirect(R8, RCX); // len a
        self.em.mov_r_indirect(R9, RDX); // len b
        self.em.add_rr(R8, R9);
        self.em.store(R8, -32); // total
        // VirtualAlloc(NULL, total + 16, MEM_COMMIT|MEM_RESERVE, PAGE_READWRITE)
        self.em.xor_rr(RCX, RCX);
        self.em.mov_rr(RDX, R8);
        self.em.add_imm8(RDX, 16);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.test(RAX);
        let cat_ok = self.next("cat_ok");
        let cat_bad = self.next("cat_bad");
        self.em.jcc(CC_NE, &cat_ok);
        self.em.jmp(&cat_bad);
        self.em.label(&cat_ok);
        self.em.store(RAX, -40); // the object
        self.em.load(RCX, -32);
        self.em.mov_disp8_r(RAX, 0, RCX); // [obj] = total
        // The body of `a`.
        self.em.load(RCX, -8);
        self.em.mov_r_indirect(R8, RCX);
        self.em.lea_disp8(R10, RCX, 8);
        self.em.load(R11, -40);
        self.em.lea_disp8(R11, R11, 8);
        self.em.xor_rr(R9, R9);
        let cat_a = self.next("cat_a");
        let cat_a_done = self.next("cat_a_done");
        self.em.label(&cat_a);
        self.em.cmp_rr(R9, R8);
        self.em.jcc(CC_GE, &cat_a_done);
        self.em.movzx_disp8(RAX, R10, 0);
        self.em.mov_byte_indirect(R11, RAX);
        self.em.add_imm8(R10, 1);
        self.em.add_imm8(R11, 1);
        self.em.add_imm8(R9, 1);
        self.em.jmp(&cat_a);
        self.em.label(&cat_a_done);
        // The body of `b`, continuing where `a` stopped: `r11` is still the write cursor.
        self.em.load(RCX, -16);
        self.em.mov_r_indirect(R8, RCX);
        self.em.lea_disp8(R10, RCX, 8);
        self.em.xor_rr(R9, R9);
        let cat_b = self.next("cat_b");
        let cat_b_done = self.next("cat_b_done");
        self.em.label(&cat_b);
        self.em.cmp_rr(R9, R8);
        self.em.jcc(CC_GE, &cat_b_done);
        self.em.movzx_disp8(RAX, R10, 0);
        self.em.mov_byte_indirect(R11, RAX);
        self.em.add_imm8(R10, 1);
        self.em.add_imm8(R11, 1);
        self.em.add_imm8(R9, 1);
        self.em.jmp(&cat_b);
        self.em.label(&cat_b_done);
        self.em.load(RAX, -40);
        self.em.leave();
        self.em.ret();
        self.em.label(&cat_bad);
        self.em.mov_ri32(RCX, 1);
        self.em.call_import("ExitProcess");
        self.em.ret();

        if self.used.read {
            // `rt_read_file(rcx = path object)` → a new string object holding the bytes, allocated
        // from the heap `VirtualAlloc` gives us. This is the only routine here that can fail
        // for a reason the programmer does not control, so it is the only one with an exit.
        self.em.label("rt_read_file");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&112i32.to_le_bytes());
        self.em.store(RCX, -8); // path object, for the error message
        // `CreateFileA` wants the bytes, not the object: the first word is the length.
        self.em.add_imm8(RCX, 8);
        // CreateFileA(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, NORMAL, NULL)
        self.em.mov_ri64(RDX, 0x8000_0000);
        self.em.mov_ri64(R8, 1);
        self.em.xor_rr(R9, R9);
        self.em.store_rsp_imm(32, 3);
        self.em.store_rsp_imm(40, 0x80);
        self.em.store_rsp_imm(48, 0);
        self.em.call_import("CreateFileA");
        self.em.cmp_imm8(RAX, -1);
        let got = self.next("rf_got");
        let bad = self.next("rf_bad");
        self.em.jcc(CC_NE, &got);
        self.em.jmp(&bad);
        self.em.label(&got);
        self.em.store(RAX, -16); // handle
        // GetFileSizeEx(handle, &size)
        self.em.mov_rr(RCX, RAX);
        self.em.lea_rbp(RDX, -32);
        self.em.call_import("GetFileSizeEx");
        self.em.test(RAX);
        let sized = self.next("rf_sized");
        self.em.jcc(CC_NE, &sized);
        self.em.jmp(&bad);
        self.em.label(&sized);
        self.em.load(RAX, -32);
        self.em.store(RAX, -40); // size
        // VirtualAlloc(NULL, size + 16, MEM_COMMIT|MEM_RESERVE, PAGE_READWRITE)
        self.em.xor_rr(RCX, RCX);
        self.em.mov_rr(RDX, RAX);
        self.em.add_imm8(RDX, 16);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.test(RAX);
        let alloc = self.next("rf_alloc");
        self.em.jcc(CC_NE, &alloc);
        self.em.jmp(&bad);
        self.em.label(&alloc);
        self.em.store(RAX, -48); // object
        self.em.load(RCX, -40);
        self.em.mov_disp8_r(RAX, 0, RCX); // [obj] = size
        // ReadFile(handle, obj + 8, size, &read, NULL)
        self.em.load(RCX, -16);
        self.em.load(RDX, -48);
        self.em.add_imm8(RDX, 8);
        self.em.load(R8, -40);
        self.em.lea_rbp(R9, -56);
        self.em.store_rsp_imm(32, 0);
        self.em.call_import("ReadFile");
        self.em.test(RAX);
        let read = self.next("rf_read");
        self.em.jcc(CC_NE, &read);
        self.em.jmp(&bad);
        self.em.label(&read);
        // NUL after the last byte, so a file read here can be handed to anything that wants a
        // C string, and `byte_at` still stops at the length it was given.
        self.em.load(RCX, -48);
        self.em.load(RDX, -40);
        self.em.add_rr(RCX, RDX);
        self.em.add_imm8(RCX, 8); // past the length word, then past the last byte
        self.em.xor_rr(RAX, RAX);
        self.em.mov_byte_indirect(RCX, RAX);
        self.em.add_imm8(RCX, 1);
        self.em.mov_byte_indirect(RCX, RAX);
        self.em.load(RCX, -16);
        self.em.call_import("CloseHandle");
        self.em.load(RAX, -48);
        self.em.leave();
        self.em.ret();

        // The failure: say which file, on the error stream, and stop. `karat run` raises the
        // same condition; a machine-code program has no unwinding to raise it to.
        self.em.label(&bad);
        let lead = self.em.string("karat: cannot read `");
        self.em.lea_rip(RCX, Fix::Data(lead));
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_str");
        self.em.load(RCX, -8);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_str");
        let tail = self.em.string("`\n");
        self.em.lea_rip(RCX, Fix::Data(tail));
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_str");
        self.em.mov_ri32(RCX, 1);
        self.em.call_import("ExitProcess");
        self.em.ret();
        }

        if self.used.write_file {
        // `rt_write_file(rcx = path object, rdx = text object)` → the byte count, or 0 when the
        // path cannot be written. A program that cannot create a file reports it as a number: the
        // same stance `rt_read_file` takes on a failed open, and what a compiler needs so that
        // "cannot write out.exe" is not a crash (`12 § 8.11`).
        self.em.label("rt_write_file");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&112i32.to_le_bytes());
        self.em.store(RCX, -8); // the two objects, parked
        self.em.store(RDX, -16);
        // CreateFileA(path + 8, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, NORMAL, NULL)
        self.em.load(RCX, -8);
        self.em.add_imm8(RCX, 8);
        self.em.mov_ri64(RDX, 0x4000_0000);
        self.em.xor_rr(R8, R8);
        self.em.xor_rr(R9, R9);
        self.em.store_rsp_imm(32, 2);
        self.em.store_rsp_imm(40, 0x80);
        self.em.store_rsp_imm(48, 0);
        self.em.call_import("CreateFileA");
        self.em.cmp_imm8(RAX, -1);
        let zero = self.next("wf_zero");
        let have = self.next("wf_have");
        self.em.jcc(CC_NE, &have);
        self.em.jmp(&zero);
        self.em.label(&have);
        self.em.store(RAX, -24); // handle
        // WriteFile(handle, text + 8, [text], &written, NULL)
        self.em.mov_rr(RCX, RAX);
        self.em.load(RDX, -16);
        self.em.add_imm8(RDX, 8);
        self.em.load(R8, -16);
        self.em.mov_r_indirect(R8, R8); // [text] — the length word
        self.em.lea_rbp(R9, -32);
        self.em.store_rsp_imm(32, 0);
        self.em.call_import("WriteFile");
        self.em.test(RAX);
        let wrote = self.next("wf_wrote");
        self.em.jcc(CC_NE, &wrote);
        self.em.jmp(&zero);
        self.em.label(&wrote);
        self.em.load(RCX, -24);
        self.em.call_import("CloseHandle");
        self.em.load(RAX, -32); // the byte count WriteFile reported
        self.em.leave();
        self.em.ret();
        // Nothing to write to, or nothing written: 0 is the answer, and a caller that cares
        // compares it with the length it asked for.
        self.em.label(&zero);
        self.em.load(RCX, -24);
        self.em.call_import("CloseHandle");
        self.em.xor_rr(RAX, RAX);
        self.em.leave();
        self.em.ret();
        }

        if self.used.bytes_new {
            // `rt_bytes_new(rcx = n)` → a buffer of `n` bytes, laid out as every other object
            //  — zeroed, and zeroed by the operating system rather than by this routine: `VirtualAlloc`
            // with `MEM_COMMIT` promises zeroed pages (`01 § 19`). That is a promise, not luck, and it
            // is written here because the C runtime was answering the same call with recycled memory
            // and nothing said which of the two was the definition (`12 § 8.102`).
            // here: `[i64 count][bytes]`, the pointer aimed at the count. `VirtualAlloc` hands
            // back zeroed pages, so the body is already `n` zero bytes and there is no memset
            // (`docs/01 § 19`).
            self.em.label("rt_bytes_new");
            self.em.push_rbp();
            self.em.mov_rr(RBP, RSP);
            self.em.align_stack();
            self.em.sub_rsp();
            let at = self.em.code.len() - 4;
            self.em.code[at..at + 4].copy_from_slice(&64i32.to_le_bytes());
            self.em.store(RCX, -8); // n, kept for the header
            // A negative length is zero bytes, not a wild allocation.
            self.em.xor_rr(RAX, RAX);
            self.em.cmp_rr(RCX, RAX);
            let ok = self.next("bn_ok");
            let have = self.next("bn_have");
            self.em.jcc(CC_GE, &ok);
            self.em.store_imm(-8, 0);
            self.em.label(&ok);
            self.em.xor_rr(RCX, RCX);
            self.em.load(RDX, -8);
            // The size goes in `rdx` because that is the register `VirtualAlloc` reads; computing
            // it in `rax` and forgetting to move it asked for a zero-byte reservation, which
            // fails, which is why `bytes(0)` was the case that found this (`docs/01 § 19`).
            self.em.add_imm8(RDX, 16);
            self.em.mov_ri64(R8, 0x3000);
            self.em.mov_ri64(R9, 4);
            self.em.call_import("VirtualAlloc");
            self.em.test(RAX);
            self.em.jcc(CC_NE, &have);
            // No memory: the program cannot continue, and a buffer of length 0 would make it
            // carry on writing into nothing. Say so and stop, as `rt_read_file` does.
            self.em.mov_ri32(RCX, 1);
            self.em.call_import("ExitProcess");
            self.em.label(&have);
            self.em.load(RCX, -8);
            self.em.mov_disp8_r(RAX, 0, RCX); // [obj] = n
            self.em.leave();
            self.em.ret();
        }

        if self.used.write_bytes {
            // `rt_write_bytes(rcx = path, rdx = buffer, r8 = n)` → the count written, or 0 when
            // the path cannot be created. `n` is clamped to `[buf]`: the caller knows how long
            // the image is, the buffer knows how much room there was, and asking for more than
            // it holds is answered with what is there rather than an error.
            self.em.label("rt_write_bytes");
            self.em.push_rbp();
            self.em.mov_rr(RBP, RSP);
            self.em.align_stack();
            self.em.sub_rsp();
            let at = self.em.code.len() - 4;
            self.em.code[at..at + 4].copy_from_slice(&112i32.to_le_bytes());
            self.em.store(RCX, -8); // path object
            self.em.store(RDX, -16); // buffer object
            self.em.store(R8, -24); // n
            self.em.mov_r_indirect(R9, RDX); // [buf]
            self.em.xor_rr(RAX, RAX);
            self.em.cmp_rr(R8, RAX);
            let nok = self.next("wb_nok");
            let clamp_hi = self.next("wb_clamp");
            let ready = self.next("wb_ready");
            self.em.jcc(CC_GE, &nok);
            self.em.store_imm(-24, 0);
            self.em.jmp(&ready);
            self.em.label(&nok);
            self.em.cmp_rr(R8, R9);
            self.em.jcc(CC_LE, &ready);
            self.em.label(&clamp_hi);
            self.em.store(R9, -24);
            self.em.label(&ready);
            // CreateFileA(path + 8, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, NORMAL, NULL)
            self.em.load(RCX, -8);
            self.em.add_imm8(RCX, 8);
            self.em.mov_ri64(RDX, 0x4000_0000);
            self.em.xor_rr(R8, R8);
            self.em.xor_rr(R9, R9);
            self.em.store_rsp_imm(32, 2);
            self.em.store_rsp_imm(40, 0x80);
            self.em.store_rsp_imm(48, 0);
            self.em.call_import("CreateFileA");
            self.em.cmp_imm8(RAX, -1);
            let zero = self.next("wb_zero");
            let have = self.next("wb_have");
            self.em.jcc(CC_NE, &have);
            self.em.jmp(&zero);
            self.em.label(&have);
            self.em.store(RAX, -32); // handle
            // WriteFile(handle, buf + 8, n, &written, NULL)
            self.em.mov_rr(RCX, RAX);
            self.em.load(RDX, -16);
            self.em.add_imm8(RDX, 8);
            self.em.load(R8, -24);
            self.em.lea_rbp(R9, -40);
            self.em.store_rsp_imm(32, 0);
            self.em.call_import("WriteFile");
            self.em.test(RAX);
            let wrote = self.next("wb_wrote");
            self.em.jcc(CC_NE, &wrote);
            self.em.jmp(&zero);
            self.em.label(&wrote);
            self.em.load(RCX, -32);
            self.em.call_import("CloseHandle");
            self.em.load(RAX, -40);
            self.em.leave();
            self.em.ret();
            self.em.label(&zero);
            self.em.load(RCX, -32);
            self.em.call_import("CloseHandle");
            self.em.xor_rr(RAX, RAX);
            self.em.leave();
            self.em.ret();
        }

        if self.used.read_stdin {
            // `rt_read_stdin()` → a string object holding every byte on stdin. One megabyte is
            // the working ceiling and a short read is the length: a compiler that reads its own
            // source through this never needs more, and a larger stream is a refusal, not a
            // truncation. GetStdHandle(-10) is stdin; ReadFile needs a handle, not a stream.
            self.em.label("rt_read_stdin");
            self.em.push_rbp();
            self.em.mov_rr(RBP, RSP);
            self.em.align_stack();
            self.em.sub_rsp();
            let at = self.em.code.len() - 4;
            self.em.code[at..at + 4].copy_from_slice(&64i32.to_le_bytes());
            self.em.xor_rr(RCX, RCX);
            self.em.mov_ri64(RDX, 1_048_576 + 16);
            self.em.mov_ri64(R8, 0x3000);
            self.em.mov_ri64(R9, 4);
            self.em.call_import("VirtualAlloc");
            self.em.store(RAX, -8); // object
            self.em.mov_ri32(RCX, -10);
            self.em.call_import("GetStdHandle");
            self.em.store(RAX, -16); // stdin
            self.em.mov_rr(RCX, RAX);
            self.em.load(RDX, -8);
            self.em.add_imm8(RDX, 8);
            self.em.mov_ri64(R8, 1_048_576);
            self.em.lea_rbp(R9, -24);
            self.em.store_rsp_imm(32, 0);
            self.em.store_rsp_imm(40, 0);
            self.em.call_import("ReadFile");
            self.em.load(RCX, -8);
            self.em.load(RDX, -24);
            self.em.mov_disp8_r(RCX, 0, RDX); // [obj] = bytes read
            // A NUL past the last byte, so what was read can be handed to anything that wants
            // a C string; `byte_at` still stops at the length word.
            self.em.load(RCX, -8);
            self.em.add_rr(RCX, RDX);
            self.em.add_imm8(RCX, 8);
            self.em.xor_rr(RAX, RAX);
            self.em.mov_byte_indirect(RCX, RAX);
            self.em.load(RAX, -8);
            self.em.leave();
            self.em.ret();
        }

        if self.used.zeros {
        // `rt_zeros(rcx = n)` → an array object `[length][n words]`. `VirtualAlloc` hands back
        // zeroed pages, so the zeros cost nothing to write, and the memory is never freed —
        // `zeros` is how a program asks for a table that outlives its frame, not a scratch pad.
        self.em.label("rt_zeros");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&48i32.to_le_bytes());
        self.em.store(RCX, -8);
        self.em.test(RCX);
        let ok = self.next("z_ok");
        let bad = self.next("z_bad");
        self.em.jcc(CC_GE, &ok);
        self.em.jmp(&bad);
        self.em.label(&ok);
        self.em.xor_rr(RCX, RCX);
        self.em.load(RDX, -8);
        self.em.raw(&[0x48, 0xC1, 0xE2, 0x03]); // shl rdx, 3
        self.em.add_imm8(RDX, 8);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.load(RCX, -8);
        self.em.mov_disp8_r(RAX, 0, RCX);
        self.em.leave();
        self.em.ret();
        self.em.label(&bad);
        let zmsg = self.em.string("error: runtime: `zeros` needs a non-negative length\n");
        self.em.lea_rip(RCX, Fix::Data(zmsg));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, 53);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_write");
        self.em.mov_ri32(RCX, 1);
        self.em.call_import("ExitProcess");
        self.em.ret();
        }

        if self.used.arg {
        // `rt_arg(rcx = index)` → a string object holding one command-line argument, or an
        // empty string when the index is past the end. `GetCommandLineA` gives the whole line
        // as one NUL-terminated buffer; the arguments are split here, with quotes honoured
        // because a path with a space in it is not an edge case on Windows.
        self.em.label("rt_arg");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&80i32.to_le_bytes());
        let eof = self.next("arg_eof");
        self.em.store(RCX, -8); // wanted index
        // The command line starts with the program's own path, and `arg(0)` is the *first
        // argument*, the way it is in the evaluator and in the C runtime: the program's path is
        // index -1, so a negative index falls out as the empty string (`12 § 8.8`).
        self.em.cmp_imm8(RCX, 0);
        self.em.jcc(CC_L, &eof);
        self.em.call_import("GetCommandLineA");
        self.em.store(RAX, -16); // cursor
        self.em.store_imm(-24, 0 - 1); // current index: the program's path is -1
        self.em.label("arg_skip"); // at a space, looking for the next argument
        self.em.load(RCX, -16);
        self.em.movzx_disp8(RAX, RCX, 0);
        let at_arg = self.next("arg_at");
        self.em.test(RAX);
        self.em.jcc(CC_E, &eof);
        self.em.cmp_imm8(RAX, ' ' as i8);
        self.em.jcc(CC_E, "arg_adv");
        self.em.cmp_imm8(RAX, 9);
        self.em.jcc(CC_E, "arg_adv");
        self.em.jmp(&at_arg);
        self.em.label("arg_adv");
        self.em.add_imm8(RCX, 1);
        self.em.store(RCX, -16);
        self.em.jmp("arg_skip");
        self.em.label(&at_arg);
        // An argument starts here. Quoted? Then it ends at the next quote; otherwise at the
        // next space or tab (or the end of the line).
        self.em.movzx_disp8(RAX, RCX, 0);
        let plain = self.next("arg_plain");
        let scan = self.next("arg_scan");
        let have = self.next("arg_have");
        self.em.store(RCX, -32); // start
        self.em.cmp_imm8(RAX, '"' as i8);
        self.em.jcc(CC_NE, &plain);
        self.em.add_imm8(RCX, 1);
        self.em.store(RCX, -32);
        self.em.label(&scan);
        self.em.movzx_disp8(RAX, RCX, 0);
        self.em.test(RAX);
        self.em.jcc(CC_E, &have);
        self.em.cmp_imm8(RAX, '"' as i8);
        self.em.jcc(CC_E, &have);
        self.em.add_imm8(RCX, 1);
        self.em.jmp(&scan);
        self.em.label(&plain);
        self.em.label("arg_scan2");
        self.em.movzx_disp8(RAX, RCX, 0);
        self.em.test(RAX);
        self.em.jcc(CC_E, &have);
        self.em.cmp_imm8(RAX, ' ' as i8);
        self.em.jcc(CC_E, &have);
        self.em.cmp_imm8(RAX, 9);
        self.em.jcc(CC_E, &have);
        self.em.add_imm8(RCX, 1);
        self.em.jmp("arg_scan2");
        self.em.label(&have);
        self.em.store(RCX, -40); // end
        self.em.load(RAX, -24);
        self.em.load(RCX, -8);
        self.em.cmp_rr(RAX, RCX);
        let mine = self.next("arg_mine");
        self.em.jcc(CC_E, &mine);
        self.em.load(RAX, -24);
        self.em.add_imm8(RAX, 1);
        self.em.store(RAX, -24);
        // Step over whatever ended the argument — a space, a tab or the closing quote. Stopping
        // *on* the quote would make the next scan start inside the previous argument.
        self.em.load(RAX, -40);
        self.em.movzx_disp8(RDX, RAX, 0);
        let no_adv = self.next("arg_noadv");
        self.em.test(RDX);
        self.em.jcc(CC_E, &no_adv);
        self.em.add_imm8(RAX, 1);
        self.em.label(&no_adv);
        self.em.store(RAX, -16);
        self.em.jmp("arg_skip");
        self.em.label(&mine);
        // Copy [start, end) into a fresh object.
        self.em.load(RAX, -40);
        self.em.load(RCX, -32);
        self.em.sub_rr(RAX, RCX);
        self.em.store(RAX, -48); // length
        self.em.store_imm(-56, 0);
        self.em.xor_rr(RCX, RCX);
        self.em.mov_rr(RDX, RAX);
        self.em.add_imm8(RDX, 16);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.store(RAX, -64); // object
        self.em.load(RCX, -48);
        self.em.mov_disp8_r(RAX, 0, RCX);
        self.em.label("arg_copy");
        self.em.load(RDX, -56);
        self.em.load(RCX, -48);
        self.em.cmp_rr(RDX, RCX);
        let copied = self.next("arg_copied");
        self.em.jcc(CC_GE, &copied);
        self.em.load(RCX, -32);
        self.em.add_rr(RCX, RDX);
        self.em.movzx_disp8(RAX, RCX, 0);
        self.em.load(RCX, -64);
        self.em.add_rr(RCX, RDX);
        self.em.mov_disp8_r(RCX, 8, RAX);
        self.em.load(RAX, -56);
        self.em.add_imm8(RAX, 1);
        self.em.store(RAX, -56);
        self.em.jmp("arg_copy");
        self.em.label(&copied);
        self.em.load(RAX, -64);
        self.em.leave();
        self.em.ret();
        // Past the end of the command line: an empty string, because every caller treats a
        // missing argument as "nothing was said" rather than as a fault.
        self.em.label(&eof);
        self.em.xor_rr(RCX, RCX);
        self.em.mov_ri64(RDX, 16);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.mov_ri64(RCX, 0);
        self.em.mov_disp8_r(RAX, 0, RCX);
        self.em.leave();
        self.em.ret();


        }

        if self.used.substr {
        // `rt_substr(rcx = s, rdx = a, r8 = b)` → a new object holding `s[a..b]`, with both ends
        // clamped the way the interpreter clamps them (`a` to `0..=len`, then `b` to `a..=len`).
        // A copy, not a window: a `str` is immutable and has no owner to point back at.
        self.em.label("rt_substr");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&80i32.to_le_bytes());
        self.em.store(RCX, -8); // s
        self.em.store(RDX, -16); // a
        self.em.store(R8, -24); // b
        self.em.mov_r_indirect(RAX, RCX);
        self.em.store(RAX, -32); // len
        // a = max(0, min(a, len))
        self.em.load(RDX, -16);
        self.em.test(RDX);
        let a_ok = self.next("sub_a");
        self.em.jcc(CC_GE, &a_ok);
        self.em.xor_rr(RDX, RDX);
        self.em.label(&a_ok);
        self.em.load(RAX, -32);
        self.em.cmp_rr(RDX, RAX);
        let a_in = self.next("sub_ain");
        self.em.jcc(CC_LE, &a_in);
        self.em.mov_rr(RDX, RAX);
        self.em.label(&a_in);
        self.em.store(RDX, -16);
        // b = max(a, min(b, len))
        self.em.load(R8, -24);
        self.em.cmp_rr(R8, RDX);
        let b_hi = self.next("sub_bhi");
        self.em.jcc(CC_GE, &b_hi);
        self.em.mov_rr(R8, RDX);
        self.em.label(&b_hi);
        self.em.load(RAX, -32);
        self.em.cmp_rr(R8, RAX);
        let b_in = self.next("sub_bin");
        self.em.jcc(CC_LE, &b_in);
        self.em.mov_rr(R8, RAX);
        self.em.label(&b_in);
        self.em.store(R8, -24);
        self.em.load(RAX, -24);
        self.em.sub_rr(RAX, RDX);
        self.em.store(RAX, -40); // n
        self.em.xor_rr(RCX, RCX);
        self.em.mov_rr(RDX, RAX);
        self.em.add_imm8(RDX, 16);
        self.em.mov_ri64(R8, 0x3000);
        self.em.mov_ri64(R9, 4);
        self.em.call_import("VirtualAlloc");
        self.em.store(RAX, -48); // object
        self.em.load(RCX, -40);
        self.em.mov_disp8_r(RAX, 0, RCX);
        self.em.store_imm(-56, 0);
        self.em.label("sub_copy");
        self.em.load(RDX, -56);
        self.em.load(RCX, -40);
        self.em.cmp_rr(RDX, RCX);
        let copied = self.next("sub_copied");
        self.em.jcc(CC_GE, &copied);
        self.em.load(RCX, -8);
        self.em.add_rr(RCX, RDX);
        self.em.load(RAX, -16);
        self.em.add_rr(RCX, RAX);
        self.em.movzx_disp8(RAX, RCX, 8);
        self.em.load(RCX, -48);
        self.em.add_rr(RCX, RDX);
        self.em.mov_disp8_r(RCX, 8, RAX);
        self.em.load(RAX, -56);
        self.em.add_imm8(RAX, 1);
        self.em.store(RAX, -56);
        self.em.jmp("sub_copy");
        self.em.label(&copied);
        self.em.load(RAX, -48);
        self.em.leave();
        self.em.ret();
        }

        // The bounds trap, shared: `a[i]` and `set_byte` both reach it from inline checks, so the
        // words and the status 70 exist once however many reads and writes a program has.
        if self.used.index || self.used.set_byte {        // `err_bounds(rcx = index, rdx = length)`: the interpreter's own words, and its own
        // status 70, so a program that walks off a table fails the same way in both engines.
        self.em.label("err_bounds");
        self.em.push_rbp();
        self.em.mov_rr(RBP, RSP);
        self.em.align_stack();
        self.em.sub_rsp();
        let at = self.em.code.len() - 4;
        self.em.code[at..at + 4].copy_from_slice(&48i32.to_le_bytes());
        self.em.store(RCX, -8);
        self.em.store(RDX, -16);
        let lead = "error[E-0700]: index ";
        let mid = " is out of bounds for length ";
        let l = self.em.string(lead);
        self.em.lea_rip(RCX, Fix::Data(l));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, lead.len() as i64);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_write");
        self.em.load(RCX, -8);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_i64");
        let m = self.em.string(mid);
        self.em.lea_rip(RCX, Fix::Data(m));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, mid.len() as i64);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_write");
        self.em.load(RCX, -16);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_i64");
        let nl = self.em.string("\n");
        self.em.lea_rip(RCX, Fix::Data(nl));
        self.em.lea_disp8(RCX, RCX, 8);
        self.em.mov_ri64(RDX, 1);
        self.em.mov_ri64(R8, 2);
        self.em.call("rt_write");
        self.em.mov_ri32(RCX, 70);
        self.em.call_import("ExitProcess");
        self.em.ret();
        }

        self.rt_div_rem();

        // Fault paths: the same text the interpreter prints, then exit 1 — the status the C
        // runtime uses, so a trap is not confusable with a usage error in the third engine too.
        let faults: [(&str, &str); 7] = [
            ("err_ovf_add", "integer overflow in `+`"),
            ("err_ovf_sub", "integer overflow in `-`"),
            ("err_ovf_mul", "integer overflow in `*`"),
            ("err_ovf_neg", "integer overflow in unary `-`"),
            ("err_ovf_div", "integer overflow in `/`"),
            ("err_ovf_rem", "integer overflow in `%`"),
            ("err_divzero", "division by zero"),
        ];
        for (label, msg) in faults {
            let label = label.to_string();
            self.em.label(&label);
            let text = format!("error: runtime: {msg}\n");
            let s = self.em.string(&text);
            // The trap is now reached straight from a function body, with no call frame in
            // between, so the stack pointer is not where a callee would leave it. Two
            // instructions put it on a 16-byte boundary and reserve the shadow space, which is
            // all these two calls need — the message is a `rip`-relative address, not a stack
            // one.
            self.em.raw(&[0x48, 0x83, 0xE4, 0xF0]); // and rsp, -16
            self.em.raw(&[0x48, 0x83, 0xEC, 0x20]); // sub rsp, 32
            self.em.lea_rip(RCX, Fix::Data(s.clone()));
            self.em.lea_disp8(RCX, RCX, 8);
            self.em.mov_ri64(RDX, text.len() as i64);
            self.em.mov_ri64(R8, 2);
            self.em.call("rt_write");
            self.em.mov_ri32(RCX, 1);
            self.em.call_import("ExitProcess");
            self.em.ret();
        }
        Ok(())
    }
}

// ---- the PE image --------------------------------------------------------------------

const TEXT_VA: u32 = 0x1000;

fn align(x: u32, a: u32) -> u32 {
    (x + a - 1) / a * a
}

/// Build a PE32+ image: DOS stub, COFF header, optional header, three sections, and an import
/// directory that names exactly three kernel32 routines.
///
/// Deliberately: no `.reloc` section and `IMAGE_FILE_RELOCS_STRIPPED` set, which is what a
/// fixed-base image is. Every reference in the code is `rip`-relative and every pointer in the
/// data is written by the loader (the IAT), so there is nothing to relocate. The cost is that
/// the image must load at its preferred base; the alternative is a relocation table that
/// would have to be correct in a way nothing here tests.
fn build_pe(code: &[u8], rdata: &[u8], entry: u32, import_dir: (u32, u32)) -> Vec<u8> {
    let text_raw = align(code.len() as u32, 0x200);
    let rdata_raw = align(rdata.len() as u32, 0x200);
    let size_headers = 0x400u32;
    let text_off = size_headers;
    let rdata_off = text_off + text_raw;
    let text_va = TEXT_VA;
    let rdata_va = text_va + align(code.len() as u32, 0x1000);
    let image = align(rdata_va + rdata.len() as u32, 0x1000);

    let mut f = Vec::new();
    // DOS header: `MZ`, and `e_lfanew` at 0x3C pointing at the PE signature.
    f.extend_from_slice(&[b'M', b'Z']);
    let mut dos = vec![0u8; 0x3C - 2];
    f.append(&mut dos);
    f.extend_from_slice(&0x40u32.to_le_bytes());
    f.extend_from_slice(b"PE\0\0");
    // COFF file header
    f.extend_from_slice(&0x8664u16.to_le_bytes()); // machine: x86-64
    f.extend_from_slice(&2u16.to_le_bytes()); // sections: .text, .rdata
    f.extend_from_slice(&0u32.to_le_bytes()); // timestamp: reproducible
    f.extend_from_slice(&0u32.to_le_bytes()); // symbol table
    f.extend_from_slice(&0u32.to_le_bytes()); // symbols
    f.extend_from_slice(&0xF0u16.to_le_bytes()); // optional header size (PE32+)
    // executable | large address aware | relocations stripped. The last flag lives *here*,
    // in the COFF characteristics — putting it in DllCharacteristics sets a reserved bit and
    // the loader answers 193 (`not a valid application for this OS platform`).
    f.extend_from_slice(&0x0022u16.to_le_bytes());
    // optional header
    f.extend_from_slice(&0x20Bu16.to_le_bytes()); // PE32+
    f.push(0); // linker major
    f.push(1); // linker minor — ours, not `cc`'s, so it says so
    f.extend_from_slice(&text_raw.to_le_bytes()); // size of code
    f.extend_from_slice(&rdata_raw.to_le_bytes()); // size of initialised data
    f.extend_from_slice(&0u32.to_le_bytes()); // size of uninitialised data: none, see `Fix`
    f.extend_from_slice(&entry.to_le_bytes()); // entry point
    f.extend_from_slice(&text_va.to_le_bytes()); // base of code
    f.extend_from_slice(&0x140000000u64.to_le_bytes()); // image base
    f.extend_from_slice(&0x1000u32.to_le_bytes()); // section alignment
    f.extend_from_slice(&0x200u32.to_le_bytes()); // file alignment
    f.extend_from_slice(&6u16.to_le_bytes()); // OS major
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&0u16.to_le_bytes()); // image version
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&6u16.to_le_bytes()); // subsystem version
    f.extend_from_slice(&0u16.to_le_bytes());
    f.extend_from_slice(&0u32.to_le_bytes()); // win32 version
    f.extend_from_slice(&image.to_le_bytes()); // size of image
    f.extend_from_slice(&size_headers.to_le_bytes()); // size of headers
    f.extend_from_slice(&0u32.to_le_bytes()); // checksum: none
    f.extend_from_slice(&3u16.to_le_bytes()); // subsystem: console
    f.extend_from_slice(&0u16.to_le_bytes()); // dll characteristics: fixed base, no ASLR
    // stack: reserve 8 MB, commit one page; heap: reserve 64 MB for `zeros` later
    f.extend_from_slice(&0x00800000u64.to_le_bytes());
    f.extend_from_slice(&0x00001000u64.to_le_bytes());
    f.extend_from_slice(&0x04000000u64.to_le_bytes());
    f.extend_from_slice(&0x00001000u64.to_le_bytes());
    f.extend_from_slice(&0u32.to_le_bytes()); // loader flags
    f.extend_from_slice(&16u32.to_le_bytes()); // number of data directories
    // data directories: export, import, then fourteen empty
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&import_dir.0.to_le_bytes());
    f.extend_from_slice(&import_dir.1.to_le_bytes());
    for _ in 0..14 {
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
    }
    // section headers
    let section = |name: &str, vsize: u32, va: u32, raw: u32, rawptr: u32, ch: u32, f: &mut Vec<u8>| {
        let mut n = [0u8; 8];
        for (i, b) in name.as_bytes().iter().take(8).enumerate() {
            n[i] = *b;
        }
        f.extend_from_slice(&n);
        f.extend_from_slice(&vsize.to_le_bytes());
        f.extend_from_slice(&va.to_le_bytes());
        f.extend_from_slice(&raw.to_le_bytes());
        f.extend_from_slice(&rawptr.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(&0u16.to_le_bytes());
        f.extend_from_slice(&0u16.to_le_bytes());
        f.extend_from_slice(&ch.to_le_bytes());
    };
    section(".text", code.len() as u32, text_va, text_raw, text_off, 0x6000_0020, &mut f);
    // `.rdata` holds the strings, the import tables and the IAT, so it must be writable: the
    // loader writes resolved function addresses into the IAT, which lives here.
    section(".rdata", rdata.len() as u32, rdata_va, rdata_raw, rdata_off, 0xC000_0040, &mut f);

    while f.len() < size_headers as usize {
        f.push(0);
    }
    f.extend_from_slice(code);
    while f.len() < (text_off + text_raw) as usize {
        f.push(0);
    }
    f.extend_from_slice(rdata);
    while f.len() < (rdata_off + rdata_raw) as usize {
        f.push(0);
    }
    f
}


// ---- entry point ---------------------------------------------------------------------

/// Lower a whole program to a PE image.
pub fn emit(prog: &Program, no_os: bool) -> Result<(Vec<u8>, Stats), String> {
    let mut g = Gen {
        em: Emitter::new(),
        fns: HashMap::new(),
        consts: HashMap::new(),
        st: FnState::new(),
        uid: 0,
        stats_fns: 0,
        used: Usage::default(),
        no_os,
    };
    for f in &prog.fns {
        g.fns.insert(f.name.clone(), f);
    }
    for (n, e) in &prog.consts {
        g.consts.insert(n.clone(), e);
    }
    if !g.fns.contains_key("main") {
        return Err("this crate has no `fn main`".into());
    }

    // Entry: the loader calls here with an aligned stack; call `fn main`, then exit with its
    // value when `main` declares one, and 0 when it does not — the same choice a C `int main`
    // makes, so the two backends agree on the exit status of the same program.
    // Entry: the loader calls here with an aligned stack. Call `fn main`, then exit 0.
    //
    // Not `main`'s value, even when it declares one: `karat run` discards it and exits 0 on
    // success, and two engines that disagree about the exit status of the same program are
    // two languages. (The `c` backend keeps C's `int main` rule; that divergence is older
    // than this backend and is recorded in `docs/12 § 8.9` rather than fixed here.)
    let entry_at = g.em.len();
    g.em.push_rbp();
    g.em.mov_rr(RBP, RSP);
    g.em.align_stack();
    g.em.call("fn_main");
    if no_os {
        // A machine hands the program control and the program hands it back: no `ExitProcess`
        // to call, because there is no process — the harness that mapped the image and called
        // this address is the machine (`docs/12 § 8.88`).
        g.em.mov_rr(RSP, RBP);
        g.em.pop_rbp();
        g.em.ret();
    } else {
        g.em.mov_ri32(RCX, 0);
        g.em.call_import("ExitProcess");
    }

    // The functions are emitted *before* the runtime, because the runtime is emitted per
    // routine and the functions are what says which routines are needed. Labels and fixups are
    // resolved after everything is in place, so the order of emission is not the order of the
    // image — only the order of `.text`.
    let fns: Vec<FnDecl> = prog.fns.clone();
    for f in &fns {
        g.function(f).map_err(|r| r.0)?;
    }
    g.runtime().map_err(|r| r.0)?;

    if no_os && !g.em.imports.is_empty() {
        let names: Vec<&str> = g.em.imports.clone();
        return Err(format!(
            "a `--no-os` image may import nothing, and this program reached {} (docs/12 § 8.88)",
            names.join(", ")
        ));
    }

    // ---- lay out the sections ----
    //
    // `.text` starts at 0x1000 and `.rdata` follows it on a 4 KB boundary, so the address of
    // `.rdata` is known before a single displacement is patched — which is why the code can be
    // generated first and patched afterwards.
    let code_len = g.em.code.len() as u32;
    let rdata_va = TEXT_VA + align(code_len, 0x1000);

    // A `--no-os` image has no import table at all, and the descriptor that the other images keep
    // at offset 0 of `.rdata` is 40 bytes of nothing a program could name — so it is not there
    // (`docs/12 § 8.88`).
    let import_prefix = if no_os { 0usize } else { 40 };
    let mut rd: Vec<u8> = vec![0; import_prefix];

    rd.extend_from_slice(&g.em.data);

    let mut import_dir: (u32, u32) = (0, 0);
    let mut iat_off: usize = 0;
    if !no_os {
    let ilt_off = rd.len();
    iat_off = ilt_off + 8 * (g.em.imports.len() + 1);
    let names_off = iat_off + 8 * (g.em.imports.len() + 1);
    let mut hint_blob: Vec<u8> = Vec::new();
    let mut hint_offsets = Vec::new();
    for imp in &g.em.imports {
        hint_offsets.push(names_off + hint_blob.len());
        hint_blob.extend_from_slice(&0u16.to_le_bytes()); // hint: by name, not by ordinal
        hint_blob.extend_from_slice(imp.as_bytes());
        hint_blob.push(0);
        if hint_blob.len() % 2 == 1 {
            hint_blob.push(0);
        }
    }
    let dll_offset = names_off + hint_blob.len();
    let dll_name = b"kernel32.dll\0";

    // The descriptor, at offset 0 of `.rdata`, which is what the import directory points at.
    let mut descriptor = Vec::with_capacity(20);
    descriptor.extend_from_slice(&(rdata_va + ilt_off as u32).to_le_bytes());
    descriptor.extend_from_slice(&0u32.to_le_bytes());
    descriptor.extend_from_slice(&0u32.to_le_bytes());
    descriptor.extend_from_slice(&(rdata_va + dll_offset as u32).to_le_bytes());
    descriptor.extend_from_slice(&(rdata_va + iat_off as u32).to_le_bytes());
    rd[0..20].copy_from_slice(&descriptor);
    // The ILT and the IAT hold the same thunks: the loader reads the first and writes the second.
    for _table in 0..2 {
        for h in &hint_offsets {
            // A by-name thunk is a plain RVA to its hint/name entry. Setting bit 63 would
            // mean "import by ordinal", and the loader would look for ordinal 0x218E.
            let v = (rdata_va + *h as u32) as u64;
            rd.extend_from_slice(&v.to_le_bytes());
        }
        rd.extend_from_slice(&0u64.to_le_bytes());
    }
    rd.extend_from_slice(&hint_blob);
    rd.extend_from_slice(dll_name);
    import_dir = (rdata_va, 20);
    }

    // ---- patch every reference ----
    let mut code = g.em.code.clone();
    for (site, fix) in &g.em.fixups {
        let target = match fix {
            Fix::Code(l) => match g.em.labels.get(l) {
                Some(off) => TEXT_VA + *off as u32,
                None => return Err(format!("internal: unfixed label `{l}`")),
            },
            Fix::Data(l) => match g.em.data_at.get(l) {
                Some(off) => rdata_va + import_prefix as u32 + *off as u32,
                None => return Err(format!("internal: unfixed string `{l}`")),
            },

            Fix::Iat(name) => {
                let idx = g
                    .em
                    .imports
                    .iter()
                    .position(|n| n == name)
                    .ok_or_else(|| format!("internal: unknown import `{name}`"))?;
                rdata_va + iat_off as u32 + 8 * idx as u32
            }
        };
        let disp = target as i64 - (TEXT_VA as i64 + *site as i64 + 4);
        let at = *site;
        code[at..at + 4].copy_from_slice(&(disp as i32).to_le_bytes());
    }

    let bytes = build_pe(&code, &rd, TEXT_VA + entry_at as u32, import_dir);
    Ok((
        bytes,
        Stats {
            fns: g.stats_fns,
            code: code.len(),
            strings: g.em.data_at.len(),
        },
    ))
}













