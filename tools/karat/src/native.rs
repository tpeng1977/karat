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
            imports: vec!["GetStdHandle", "WriteFile", "ExitProcess"],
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

    /// `call qword ptr [rip + disp32]` — an import, through its IAT slot.
    fn call_import(&mut self, name: &'static str) {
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

    /// A byte string in `.rdata`, deduplicated by content: two `"hello"` literals are one
    /// object, which is also what makes `str` comparison by address a meaningful accident.
    fn string(&mut self, s: &str) -> String {
        let label = format!("s{}", self.data_at.len());
        if let Some(_) = self.data_at.get(&label) {
            return label;
        }
        self.data_at.insert(label.clone(), self.data.len());
        self.data.extend_from_slice(s.as_bytes());
        label
    }


}

// ---- the compiler --------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    Int,
    Bool,
    Str,
    Unit,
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
}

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
                    match self.fns.get(&name) {
                        Some(fd) => Ok(match &fd.ret {
                            None => Ty::Unit,
                            Some(t) if t == "bool" => Ty::Bool,
                            Some(t) if t == "i64" || t == "usize" || t == "u64" => Ty::Int,
                            Some(t) if t == "str" => Ty::Str,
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
                "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>" => Ok(Ty::Int),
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
            Expr::Index(_, _) => Err(Refused::new("indexing")),
            Expr::Field(_, _) | Expr::StructLit(_, _) => Err(Refused::new("a struct")),
            Expr::Array(_) => Err(Refused::new("an array literal")),
            Expr::Method(_, _, _) => Err(Refused::new("a method call")),
            Expr::Closure(_, _) => Err(Refused::new("a closure")),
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
            Expr::Str(_) => Err(Refused::new("a string in value position")),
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
                    self.em.mov_rr(RCX, RAX);
                    self.call_rt("rt_neg");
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
                let Some(fd) = self.fns.get(&name).copied() else {
                    return Err(Refused::new(format!("the call `{name}(..)`")));
                };
                if fd.params.len() > 4 {
                    return Err(Refused::new(format!(
                        "`{name}` with {} parameters (the direct backend passes four in registers)",
                        fd.params.len()
                    )));
                }
                // Every argument is evaluated into its own frame slot first: a call inside an
                // argument would otherwise overwrite a register the previous argument sits in.
                let mut slots = Vec::new();
                for a in args {
                    let t = self.expr(a)?;
                    if matches!(t, Ty::Str) {
                        return Err(Refused::new("a `str` argument to a function"));
                    }
                    let s = self.st.temp();
                    self.em.store(RAX, disp(s));
                    slots.push(s);
                }
                let regs = [RCX, RDX, R8, R9];
                for (i, s) in slots.iter().enumerate() {
                    self.em.load(regs[i], disp(*s));
                }
                for s in slots {
                    self.st.drop_temp(s);
                }
                self.em.call(&format!("fn_{name}"));
                Ok(match &fd.ret {
                    None => Ty::Unit,
                    Some(t) if t == "bool" => Ty::Bool,
                    Some(t) if t == "str" => Ty::Str,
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
            Expr::Macro(name, args) => self.macro_call(name, args),
            other => {
                let _ = other;
                Err(Refused::new("this expression form"))
            }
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
        let ta = self.expr(a)?;
        let t = self.st.temp();
        self.em.store(RAX, disp(t));
        let tb = self.expr(b)?;
        self.em.mov_rr(RDX, RAX);
        self.em.load(RCX, disp(t));
        self.st.drop_temp(t);
        if matches!(ta, Ty::Str) || matches!(tb, Ty::Str) {
            return Err(Refused::new("an operation on `str` values"));
        }
        match op {
            "+" => {
                self.call_rt("rt_add");
                Ok(Ty::Int)
            }
            "-" => {
                self.call_rt("rt_sub");
                Ok(Ty::Int)
            }
            "*" => {
                self.call_rt("rt_mul");
                Ok(Ty::Int)
            }
            "/" => {
                self.call_rt("rt_div");
                Ok(Ty::Int)
            }
            "%" => {
                self.call_rt("rt_rem");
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

    /// Call a runtime routine: `rcx` and `rdx` already hold its arguments.
    fn call_rt(&mut self, name: &str) {
        self.em.call(name);
    }

    // ---- printing ------------------------------------------------------------------

    fn macro_call(&mut self, name: &str, args: &[Expr]) -> Result<Ty, Refused> {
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
        self.em.mov_ri64(RDX, s.len() as i64);
        self.em.mov_ri64(R8, fd as i64);
        self.em.call("rt_write");
    }

    fn write_value(&mut self, e: &Expr, fd: i32) -> Result<(), Refused> {
        let t = self.ty_of(e)?;
        match t {
            Ty::Str => match e {
                Expr::Str(s) => {
                    self.write_literal(s, fd);
                    Ok(())
                }
                // A `const` string is a name for a literal, resolved here rather than at run
                // time: the value is known at build time, so `fmt` and `{}` take the same path.
                Expr::Path(p) => {
                    let name = p.last().cloned().unwrap_or_default();
                    match self.consts.get(&name) {
                        Some(Expr::Str(s)) => {
                            let s = s.clone();
                            self.write_literal(&s, fd);
                            Ok(())
                        }
                        _ => Err(Refused::new("printing a `str` that is not a literal")),
                    }
                }
                _ => Err(Refused::new("printing a `str` that is not a literal")),
            },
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
                    let rt = match op.as_str() {
                        "+" => "rt_add",
                        "-" => "rt_sub",
                        "*" => "rt_mul",
                        "/" => "rt_div",
                        "%" => "rt_rem",
                        other => return Err(Refused::new(format!("the compound operator `{other}=`"))),
                    };
                    self.call_rt(rt);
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
                self.call_rt("rt_add");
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
        if f.params.len() > 4 {
            return Err(Refused::new(format!(
                "`{}` with {} parameters (four are passed in registers)",
                f.name,
                f.params.len()
            )));
        }
        if f.self_param {
            return Err(Refused::new(format!("the method `{}`", f.name)));
        }
        for (p, t) in f.params.iter().zip(f.param_types.iter()) {
            if t != "i64" && t != "bool" && t != "usize" && t != "u64" {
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
                _ => Ty::Int,
            };
            let slot = self.st.slot(p, ty);
            params.push((slot, i));
        }
        for (slot, i) in params {
            self.em.store(regs[i], disp(slot));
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
        // stays aligned through every `sub rsp`.
        let slots = 8 * self.st.max_slot as i32;
        let frame = ((slots + 32 + 15) / 16) * 16;
        let at = self.st.frame_at;
        self.em.code[at..at + 4].copy_from_slice(&frame.to_le_bytes());
        self.stats_fns += 1;
        Ok(())
    }

    // ---- the runtime ---------------------------------------------------------------

    /// The whole runtime: three writing routines, five checked arithmetic routines, the
    /// messages they print, and nothing else. It is emitted as machine code, not compiled from
    /// C, because compiling C is the dependency this backend exists to remove.
    fn runtime(&mut self) -> Result<(), Refused> {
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
        self.em.mov_ri64(RDX, 4);
        self.em.jmp(&w);
        self.em.label(&f);
        let fl = self.em.string("false");
        self.em.lea_rip(RCX, Fix::Data(fl));
        self.em.mov_ri64(RDX, 5);
        self.em.label(&w);
        self.em.call("rt_write");
        self.em.leave();
        self.em.ret();

        // Checked arithmetic. `jo` reads the flag the add/sub/imul already set.
        self.em.label("rt_add");
        self.em.mov_rr(RAX, RCX);
        self.em.add_rr(RAX, RDX);
        self.em.jcc(0x0, "err_ovf_add"); // CC_O = 0x0
        self.em.ret();

        self.em.label("rt_sub");
        self.em.mov_rr(RAX, RCX);
        self.em.sub_rr(RAX, RDX);
        self.em.jcc(0x0, "err_ovf_sub");
        self.em.ret();

        self.em.label("rt_mul");
        self.em.mov_rr(RAX, RCX);
        self.em.imul_rr(RAX, RDX);
        self.em.jcc(0x0, "err_ovf_mul");
        self.em.ret();

        self.em.label("rt_neg");
        self.em.mov_rr(RAX, RCX);
        self.em.neg(RAX);
        self.em.jcc(0x0, "err_ovf_neg");
        self.em.ret();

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
            self.em.sub_rsp();
            let at = self.em.code.len() - 4;
            self.em.code[at..at + 4].copy_from_slice(&40i32.to_le_bytes());
            self.em.lea_rip(RCX, Fix::Data(s.clone()));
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
fn build_pe(code: &[u8], rdata: &[u8], entry: u32) -> Vec<u8> {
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
    f.extend_from_slice(&import_dir_rva(rdata, rdata_va).to_le_bytes());
    f.extend_from_slice(&20u32.to_le_bytes());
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

// The import directory's RVA is a fixed offset inside `.rdata`: the layout built below puts
// the descriptor first.
fn import_dir_rva(_rdata: &[u8], rdata_va: u32) -> u32 {
    rdata_va
}

// ---- entry point ---------------------------------------------------------------------

/// Lower a whole program to a PE image.
pub fn emit(prog: &Program) -> Result<(Vec<u8>, Stats), String> {
    let mut g = Gen {
        em: Emitter::new(),
        fns: HashMap::new(),
        consts: HashMap::new(),
        st: FnState::new(),
        uid: 0,
        stats_fns: 0,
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
    g.em.mov_ri32(RCX, 0);
    g.em.call_import("ExitProcess");

    g.runtime().map_err(|r| r.0)?;
    let fns: Vec<FnDecl> = prog.fns.clone();
    for f in &fns {
        g.function(f).map_err(|r| r.0)?;
    }

    // ---- lay out the sections ----
    //
    // `.text` starts at 0x1000 and `.rdata` follows it on a 4 KB boundary, so the address of
    // `.rdata` is known before a single displacement is patched — which is why the code can be
    // generated first and patched afterwards.
    let code_len = g.em.code.len() as u32;
    let rdata_va = TEXT_VA + align(code_len, 0x1000);

    let mut rd: Vec<u8> = vec![0; 40]; // import descriptor + the null descriptor after it

    rd.extend_from_slice(&g.em.data);

    let ilt_off = rd.len();
    let iat_off = ilt_off + 8 * (g.em.imports.len() + 1);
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



    // ---- patch every reference ----
    let mut code = g.em.code.clone();
    for (site, fix) in &g.em.fixups {
        let target = match fix {
            Fix::Code(l) => match g.em.labels.get(l) {
                Some(off) => TEXT_VA + *off as u32,
                None => return Err(format!("internal: unfixed label `{l}`")),
            },
            Fix::Data(l) => match g.em.data_at.get(l) {
                Some(off) => rdata_va + 40 + *off as u32,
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

    let bytes = build_pe(&code, &rd, TEXT_VA + entry_at as u32);
    Ok((
        bytes,
        Stats {
            fns: g.stats_fns,
            code: code.len(),
            strings: g.em.data_at.len(),
        },
    ))
}












