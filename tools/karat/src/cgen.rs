//! `cgen` — the first real backend: Karat in, portable C out.
//!
//! This is not a second interpreter. It lowers the same AST `parse.rs` produces into C with
//! static types, and hands the result to the system C compiler, which is doing exactly what a
//! linker does in any other toolchain: turning the last mile. The output is readable on
//! purpose — `karat build --emit c` writes the file and stops there, so the code generator can
//! be reviewed instead of trusted.
//!
//! What it covers is `docs/12-backend.md § 2`, and what it refuses is § 4 with a `file:line`.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::parse::{Block, Expr, FnDecl, Pat, Program, Stmt};

#[derive(Clone, PartialEq, Debug)]
pub enum Ty {
    I64,
    F64,
    Bool,
    Str,
    /// A mutable byte buffer (`docs/01 § 19`): `krt_bytes` at run time, `[i64 count][bytes]`.
    Bytes,
    Unit,
    Struct(String),
    /// A fixed array literal: `(ptr, len)` at run time, element type known statically.
    Arr(Box<Ty>),
    /// `&T` / `&mut T`: a borrowed place, which C spells `T*`. This is a *layout*, not a borrow
    /// checker — `12 § 8.7` says so in as many words — and what it buys is the thing a 24-byte
    /// vector needs: a parameter that is an address, a field read through it (`v->x`), and a
    /// method whose receiver is not copied on the way in.
    Ref(Box<Ty>),
}

impl Ty {
    fn c(&self) -> String {
        match self {
            Ty::I64 => "int64_t".into(),
            Ty::F64 => "double".into(),
            Ty::Bool => "bool".into(),
            Ty::Str => "krt_str".into(),
            Ty::Bytes => "krt_bytes".into(),
            Ty::Unit => "void".into(),
            Ty::Struct(n) => format!("struct S_{n}"),
            Ty::Arr(_) => "krt_arr".into(),
            Ty::Ref(t) => format!("{}*", t.c()),
        }
    }

    fn zero(&self) -> Option<&'static str> {
        match self {
            Ty::I64 => Some("0"),
            Ty::F64 => Some("0.0"),
            Ty::Bool => Some("false"),
            Ty::Str => Some("\"\""),
            Ty::Ref(_) => Some("0"),
            Ty::Unit | Ty::Struct(_) | Ty::Arr(_) | Ty::Bytes => None,
        }
    }
}

#[derive(Debug)]
pub struct CErr {
    pub msg: String,
}

fn err<T>(msg: impl Into<String>) -> Result<T, CErr> {
    Err(CErr { msg: msg.into() })
}

type R<T> = Result<T, CErr>;

// ---- format strings -----------------------------------------------------------------

enum Seg {
    Text(String),
    Slot { key: String, width: i64, align: i64, prec: i64 },
}

/// Split `"a {x:<12} b {:.2}"` into literal text and slots. The same syntax `interp.rs`
/// implements at run time, resolved here at compile time — which is why the backend has no
/// varargs formatter and no runtime format parser.
/// A string as a C literal, for the one place the backend embeds a program inside a program:
/// the OpenCL source that `gpu_run` hands to the driver.
fn c_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\{:03o}", b)),
        }
    }
    out.push('"');
    out
}

fn split_format(s: &str) -> R<Vec<Seg>> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '{' if i + 1 < cs.len() && cs[i + 1] == '{' => {
                text.push('{');
                i += 2;
            }
            '}' if i + 1 < cs.len() && cs[i + 1] == '}' => {
                text.push('}');
                i += 2;
            }
            '{' => {
                let start = i + 1;
                let mut j = start;
                while j < cs.len() && cs[j] != '}' {
                    j += 1;
                }
                if j >= cs.len() {
                    return err("unterminated `{` in a format string");
                }
                let body: String = cs[start..j].iter().collect();
                let (key, spec) = match body.find(':') {
                    Some(p) => (body[..p].to_string(), body[p + 1..].to_string()),
                    None => (body.clone(), String::new()),
                };
                let (mut align, mut prec) = (0i64, -1i64);
                let mut sc = spec.chars().peekable();
                if let Some(&c) = sc.peek() {
                    if c == '<' || c == '>' || c == '^' {
                        align = match c {
                            '<' => 1,
                            '>' => 2,
                            _ => 3,
                        };
                        sc.next();
                    }
                }
                let mut digits = String::new();
                while let Some(&c) = sc.peek() {
                    if c.is_ascii_digit() {
                        digits.push(c);
                        sc.next();
                    } else {
                        break;
                    }
                }
                let width: i64 = digits.parse().unwrap_or(0);
                if let Some(&'.') = sc.peek() {
                    sc.next();
                    let mut d = String::new();
                    while let Some(&c) = sc.peek() {
                        if c.is_ascii_digit() {
                            d.push(c);
                            sc.next();
                        } else {
                            break;
                        }
                    }
                    prec = d.parse().unwrap_or(0);
                }
                if !text.is_empty() {
                    out.push(Seg::Text(std::mem::take(&mut text)));
                }
                out.push(Seg::Slot { key, width, align, prec });
                i = j + 1;
            }
            c => {
                text.push(c);
                i += 1;
            }
        }
    }
    if !text.is_empty() {
        out.push(Seg::Text(text));
    }
    Ok(out)
}

fn c_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\{:03o}", c as u32);
            }
            c if (c as u32) < 0x80 => o.push(c),
            c => {
                for b in c.to_string().as_bytes() {
                    let _ = write!(o, "\\x{b:02x}\"\"");
                }
            }
        }
    }
    o.push('"');
    o
}

// ---- code generator -----------------------------------------------------------------

/// How many integer operations the range analysis proved cannot overflow, and how many kept
/// their run-time check. Printed by `karat build`; `12 § 8`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    pub proved: usize,
    pub kept: usize,
    /// Index expressions whose bounds the analysis proved, and whose access is therefore a
    /// plain load (`12 § 8.7`). Counted apart from `proved` because the obligation is a
    /// different one: not "this cannot overflow" but "this is inside the array".
    pub idx_proved: usize,
    pub idx_kept: usize,
    /// Index accesses that kept their check but still handed one half of the bound to the C
    /// compiler as an `assume`. A proof the optimiser cannot see is a proof that buys nothing.
    pub assumed: usize,
}

/// A closed interval over integers, held in `i128` so a sum of two `i64` bounds is exact.
///
/// This is the whole of the "prove it, do not check it" machinery: if the interval of `a + b`
/// is inside `i64`, the C can be `a + b` and the overflow check is gone. The analysis is
/// conservative on purpose — a wrong interval here is a silent miscompile, which is the one
/// failure this repository cannot recover from (`AGENTS.md`), so every rule below widens rather
/// than guesses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rg {
    pub lo: i128,
    pub hi: i128,
}

impl Rg {
    pub const TOP: Rg = Rg { lo: i64::MIN as i128, hi: i64::MAX as i128 };

    fn lit(v: i64) -> Rg {
        Rg { lo: v as i128, hi: v as i128 }
    }

    fn is_top(&self) -> bool {
        *self == Rg::TOP
    }

    /// Intersection. An empty intersection is widened to `TOP`: the analysis never claims a
    /// contradiction, because a contradiction here means an assumption was wrong, not that the
    /// program is dead.
    fn meet(self, o: Rg) -> Rg {
        let lo = self.lo.max(o.lo);
        let hi = self.hi.min(o.hi);
        if lo > hi { Rg::TOP } else { Rg { lo, hi } }
    }

    fn hull(self, o: Rg) -> Rg {
        Rg { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }

    /// Push an interval back into the `i64` domain, widening to `TOP` if it left it.
    fn clamp(self) -> Rg {
        if self.lo >= Rg::TOP.lo && self.hi <= Rg::TOP.hi && self.lo <= self.hi {
            self
        } else {
            Rg::TOP
        }
    }

    /// "The result provably fits in `i64`." `TOP` is the whole `i64` range, so it is *not* a
    /// proof — that distinction is the difference between eliding a check and deleting it.
    fn fits_i64(&self) -> bool {
        *self != Rg::TOP
            && self.lo >= Rg::TOP.lo
            && self.hi <= Rg::TOP.hi
            && self.lo <= self.hi
    }
}

/// `a + b` over intervals. Exact in `i128`, so "fits" is a proof and not an estimate.
fn rg_add(a: Rg, b: Rg) -> Rg {
    Rg { lo: a.lo + b.lo, hi: a.hi + b.hi }.clamp()
}

fn rg_sub(a: Rg, b: Rg) -> Rg {
    Rg { lo: a.lo - b.hi, hi: a.hi - b.lo }.clamp()
}

fn rg_mul(a: Rg, b: Rg) -> Rg {
    // |x| > 2^62 on either side makes every product potentially outside `i128`; give up early
    // rather than compute a wrapped interval.
    const LIM: i128 = 1 << 62;
    let big = |r: Rg| r.lo <= -LIM || r.hi >= LIM;
    if big(a) || big(b) {
        return Rg::TOP;
    }
    let ps = [a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi];
    let lo = *ps.iter().min().unwrap();
    let hi = *ps.iter().max().unwrap();
    Rg { lo, hi }.clamp()
}

/// `a / d` for a known non-zero constant `d`. Truncating division by a positive number is
/// non-decreasing, and by a negative number non-increasing, so the endpoints decide the result
/// exactly; no widening is needed and nothing is lost at the boundary.
fn rg_div_const(a: Rg, d: i64) -> Rg {
    if d == 0 || d == i64::MIN {
        return Rg::TOP;
    }
    let tdiv = |x: i128, k: i128| if x >= 0 { x / k } else { -((-x) / k) };
    if d > 0 {
        let k = d as i128;
        Rg { lo: tdiv(a.lo, k), hi: tdiv(a.hi, k) }.clamp()
    } else {
        let k = -(d as i128);
        Rg { lo: tdiv(a.hi, k).wrapping_neg(), hi: tdiv(a.lo, k).wrapping_neg() }.clamp()
    }
}

/// The interval a `cast` can produce, from the width the cast truncates to.
fn cast_range(ty: &str) -> Rg {
    match ty.trim() {
        "u8" => Rg { lo: 0, hi: 255 },
        "i8" => Rg { lo: -128, hi: 127 },
        "u16" => Rg { lo: 0, hi: 65535 },
        "i16" => Rg { lo: -32768, hi: 32767 },
        "u32" => Rg { lo: 0, hi: 4_294_967_295 },
        "i32" => Rg { lo: -2_147_483_648, hi: 2_147_483_647 },
        _ => Rg::TOP,
    }
}

/// The opposite comparison, used when a branch is entered because the condition was false.
fn flip(op: &str) -> &'static str {
    match op {
        "<" => ">=",
        "<=" => ">",
        ">" => "<=",
        ">=" => "<",
        "==" => "!=",
        "!=" => "==",
        _ => "!=",
    }
}

/// The interval hull of two environments; a name known on one side only becomes `TOP`, because
/// a name present on one path and absent on the other is not a bound at all.
fn join_env(a: &HashMap<String, Rg>, b: &HashMap<String, Rg>) -> HashMap<String, Rg> {
    let mut out = a.clone();
    for (k, v) in b {
        match out.get(k) {
            Some(x) => {
                let h = x.hull(*v);
                out.insert(k.clone(), h);
            }
            None => {
                out.insert(k.clone(), Rg::TOP);
            }
        }
    }
    for (k, v) in a {
        if !b.contains_key(k) {
            out.insert(k.clone(), v.hull(Rg::TOP));
        }
    }
    out
}

pub struct Cg {
    pub out: String,
    ind: usize,
    pre: Vec<String>,
    scopes: Vec<Vec<(String, Ty, String)>>,
    n: usize,
    fns: HashMap<String, Ty>,
    assoc: HashMap<String, Ty>,
    methods: HashMap<String, Ty>,
    fields: HashMap<(String, String), Ty>,
    consts: HashMap<String, (Ty, Expr)>,
    structs: Vec<String>,
    ret: Ty,
    cur_fn: String,
    /// The interval environment: source name -> provable range, maintained as the emitter walks
    /// the function. Shadowing is handled by save/restore at block boundaries (`block_env`).
    env: HashMap<String, Rg>,
    stats: Stats,
    /// The `FnDecl` of every function, kept so `gpu_run` can translate the chunk function the
    /// program names into an OpenCL kernel (`12 § 9`).
    decl_of: HashMap<String, FnDecl>,
    /// Emitting device code rather than host C: operators are plain (the device has no checked
    /// arithmetic and no runtime), and anything the device cannot express is refused by name.
    dev: bool,
    /// While `dev` is set: the functions the kernel called, in call order. `opencl_program`
    /// drains this to decide what else the device translation unit has to define — the emitter
    /// is the reachability pass, so there is no second AST walk to keep in sync (`12 § 9`).
    dev_calls: Vec<String>,
    /// The length of an array binding whose initialiser was an array literal, keyed by the
    /// *declared C name* rather than the source name, so shadowing cannot confuse two bindings.
    /// An entry is dropped when the name is assigned, because the walk cannot follow a rebind
    /// (`12 § 8.7`). Length itself never changes: the arrays this backend emits are fixed, and
    /// the growing operations are refused by name.
    arrlen: HashMap<String, i64>,
    /// What a `push` said the element type of a binding is, keyed like `arrlen` by the *declared
    /// C name*. `let mut v = [];` has no element to inspect, so the first `push` into `v` is where
    /// the program says what `v` holds — and the element type decides the stride of every later
    /// `v[i]` (`12 § 8.17`).
    elems: HashMap<String, Ty>,
    /// The declared parameter types of every function the crate defines, keyed `name` for a free
    /// function and `T::name` for one in an `impl`. A parameter typed `&T` is an address in C, and
    /// a call site that wrote a value has to be given one — that is what `12 § 8.13` means by
    /// "a borrow is a level the emitter adds, not a level the program writes".
    ptys: HashMap<String, Vec<Ty>>,
}

impl Cg {
    fn new() -> Cg {
        Cg {
            out: String::new(),
            ind: 0,
            pre: Vec::new(),
            scopes: Vec::new(),
            n: 0,
            fns: HashMap::new(),
            assoc: HashMap::new(),
            methods: HashMap::new(),
            fields: HashMap::new(),
            consts: HashMap::new(),
            structs: Vec::new(),
            ret: Ty::Unit,
            cur_fn: String::new(),
            env: HashMap::new(),
            stats: Stats::default(),
            decl_of: HashMap::new(),
            dev: false,
            dev_calls: Vec::new(),
            arrlen: HashMap::new(),
            elems: HashMap::new(),
            ptys: HashMap::new(),
        }
    }
}

pub fn emit(prog: &Program, crate_name: &str) -> R<(String, Stats)> {
    let mut cg = Cg::new();
    let _ = writeln!(cg.out, "/* {} — generated by `karat build`; the karat is in docs/12. */", crate_name);
    cg.out.push_str(RUNTIME);
    cg.collect(prog)?;
    cg.decls(prog)?;
    cg.protos(prog);
    cg.bodies(prog)?;
    cg.entry(prog)?;
    Ok((cg.out, cg.stats))
}

impl Cg {
    fn line(&mut self, s: &str) {
        for _ in 0..self.ind {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn flush_pre(&mut self) {
        if self.pre.is_empty() {
            return;
        }
        let p: Vec<String> = self.pre.drain(..).collect();
        for l in p {
            self.line(&l);
        }
    }

    fn fresh(&mut self, base: &str) -> String {
        self.n += 1;
        let clean: String = base.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
        format!("{}_{}", clean.trim_start_matches('_'), self.n)
    }

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str, ty: Ty) -> String {
        let c = self.fresh(name);
        if let Some(s) = self.scopes.last_mut() {
            s.push((name.to_string(), ty, c.clone()));
        }
        c
    }

    fn lookup(&self, name: &str) -> Option<(Ty, String)> {
        for s in self.scopes.iter().rev() {
            for (n, t, c) in s.iter().rev() {
                if n == name {
                    return Some((t.clone(), c.clone()));
                }
            }
        }
        None
    }

    // ---- range analysis: prove it, then do not check it ------------------------------
    //
    // `12 § 8`. The rule the whole section exists for: an integer operation whose result
    // interval is inside `i64` is emitted as plain `+`/`-`/`*`, because there is nothing to
    // check. Only the residue the analysis cannot bound keeps `krt_add` and its branch.

    /// The interval of an expression, from literals, tracked locals, casts and the builtins
    /// whose range is known. Anything else is `TOP`, which is the safe answer.
    fn range_in(&self, e: &Expr, env: &HashMap<String, Rg>) -> Rg {
        match e {
            Expr::Int(v) => Rg::lit(*v),
            Expr::Path(p) if p.len() == 1 => {
                let n = &p[0];
                if n == "true" || n == "false" {
                    return Rg { lo: 0, hi: 1 };
                }
                if let Some(r) = env.get(n) {
                    return *r;
                }
                if let Some((_, ce)) = self.consts.get(n) {
                    return self.range_in(ce, env);
                }
                Rg::TOP
            }
            Expr::Unary(op, x) => match op.as_str() {
                "-" => {
                    let r = self.range_in(x, env);
                    Rg { lo: -r.hi, hi: -r.lo }.clamp()
                }
                _ => Rg::TOP,
            },
            Expr::Binary(op, a, b) => {
                let ra = self.range_in(a, env);
                let rb = self.range_in(b, env);
                match op.as_str() {
                    "+" => rg_add(ra, rb),
                    "-" => rg_sub(ra, rb),
                    "*" => rg_mul(ra, rb),
                    "/" => match b.as_ref() {
                        Expr::Int(d) => rg_div_const(ra, *d),
                        _ => Rg::TOP,
                    },
                    "%" => match (a.as_ref(), b.as_ref()) {
                        // `x % k` for a positive constant `k` is in `(-k, k)`, and no wider than
                        // `|x|` itself: the residue cannot exceed the dividend.
                        (_, Expr::Int(d)) if *d > 0 => {
                            let k = (*d).saturating_sub(1) as i128;
                            let m = ra.lo.abs().max(ra.hi.abs()).min(k);
                            Rg { lo: -m, hi: m }
                        }
                        _ => Rg::TOP,
                    },
                    // `a & m` with `m >= 0` clears every bit above `m`'s top bit, so the result is
                    // in `[0, m]` — and `[0, m]` is exactly the fact that makes the round after a
                    // mask provable. This is why § 8.1's table says a mask needs no check.
                    "&" => {
                        if rb.lo >= 0 {
                            Rg { lo: 0, hi: rb.hi }
                        } else if ra.lo >= 0 {
                            Rg { lo: 0, hi: ra.hi }
                        } else {
                            Rg::TOP
                        }
                    }
                    _ => Rg::TOP,
                }
            }
            Expr::Cast(x, ty) => {
                // `as u8` truncates; the result is inside the target width whatever came in.
                let r = self.range_in(x, env);
                let c = cast_range(ty);
                if c.is_top() { Rg::TOP } else { r.meet(c) }
            }
            Expr::Method(r, name, _) if name == "len" => match self.static_len(r) {
                Some(n) => Rg::lit(n),
                None => Rg { lo: 0, hi: i64::MAX as i128 },
            },
            Expr::If(c, a, b) => {
                let ta = self.range_in(&Self::last_expr(a).unwrap_or(Expr::Unit), env);
                let tb = self.range_in(&Self::last_expr(b).unwrap_or(Expr::Unit), env);
                let _ = c;
                ta.hull(tb)
            }
            Expr::Call(f, args) => {
                let name = match f.as_ref() {
                    Expr::Path(p) if p.len() == 1 => p[0].clone(),
                    _ => return Rg::TOP,
                };
                match name.as_str() {
                    "min" if args.len() == 2 => self.range_in(&args[0], env).meet(self.range_in(&args[1], env)),
                    "max" if args.len() == 2 => self.range_in(&args[0], env).hull(self.range_in(&args[1], env)),
                    "len" => match args.first().map(|a| self.static_len(a)) {
                        Some(Some(n)) => Rg::lit(n),
                        _ => Rg { lo: 0, hi: i64::MAX as i128 },
                    },
                    "byte_at" => Rg { lo: 0, hi: 255 },
                    "now_ms" => Rg { lo: 0, hi: i64::MAX as i128 },
        // xorshift64* shifted right by 11: the result has 53 significant bits and no sign.
        "rand" => Rg { lo: 0, hi: (1i128 << 53) - 1 },
                    "abs" if args.len() == 1 => {
                        let r = self.range_in(&args[0], env);
                        Rg { lo: 0, hi: r.lo.abs().max(r.hi.abs()) }.clamp()
                    }
                    _ => Rg::TOP,
                }
            }
            _ => Rg::TOP,
        }
    }

    /// The interval of an expression in the emitter's current environment.
    fn range_of(&self, e: &Expr) -> Rg {
        self.range_in(e, &self.env)
    }

    /// The length of an array expression, when the emitter knows it exactly.
    ///
    /// Two shapes only: an array literal, whose length is syntactic, and a path bound to one,
    /// tracked by *declared* name so a shadowed binding cannot inherit its neighbour's length.
    /// Everything else — a parameter, a return value, `args()` — is unknown, and an unknown
    /// length means the access keeps its check.
    fn static_len(&self, e: &Expr) -> Option<i64> {
        match e {
            Expr::Array(items) => Some(items.len() as i64),
            Expr::Path(p) if p.len() == 1 => {
                let (_, c) = self.lookup(&p[0])?;
                self.arrlen.get(&c).copied()
            }
            _ => None,
        }
    }

    /// The element type of an array expression, counting what `push` taught the emitter about a
    /// binding whose initialiser was `[]` — an empty literal says `[i64]` because it has no
    /// element to inspect, and the first `push` is where the program says what it meant.
    fn elem_of(&self, base: &Expr) -> R<Ty> {
        if let Expr::Path(p) = base {
            if p.len() == 1 {
                if let Some((_, c)) = self.lookup(&p[0]) {
                    if let Some(t) = self.elems.get(&c) {
                        return Ok(t.clone());
                    }
                }
            }
        }
        match self.ty(base)? {
            Ty::Arr(t) => Ok(*t),
            other => err(format!(
                "cannot index a value of type `{}`: only arrays are indexable (`12 § 8.7`)",
                other.c()
            )),
        }
    }

    /// `a[i]`, with the bounds check emitted only when the intervals cannot prove it safe.
    ///
    /// `int_op`'s rule applied to a different obligation (`12 § 8.7`): the proof is
    /// `0 <= i < len`, the check is one branch, and the elided form is a plain load. When only
    /// half the bound is known, the half that *is* known is handed to the C compiler as
    /// `krt_assume`, so the optimiser inherits the proof instead of re-deriving it.
    fn index(&mut self, base: &Expr, idx: &Expr) -> R<String> {
        let b = self.ex(base)?;
        let i = self.ex(idx)?;
        let elem = self.elem_of(base)?;
        if elem != Ty::I64 {
            // Every other element type: the same obligation, one load through a pointer whose
            // stride is the element's size. `str` and `[T]` elements are two words, a struct is
            // its own size, and the runtime check does not care which — it is the same branch and
            // the same `E-0700` sentence as `[i64]` (`12 § 8.7`).
            let c = elem.c();
            let ir = self.range_of(idx);
            if let Some(n) = self.static_len(base) {
                if ir.lo >= 0 && ir.hi < n as i128 {
                    self.stats.idx_proved += 1;
                    return Ok(format!("((const {c}*){b}.p)[{i}]"));
                }
            }
            if self.dev {
                return err(
                    "an index inside a `gpu_run` kernel needs a length the compiler knows: the \
                     device has no bounds check to fall back on (`12 § 9`)",
                );
            }
            self.stats.idx_kept += 1;
            return Ok(format!(
                "(*((const {c}*)krt_at({b}, {i}, (int64_t)sizeof({c}))))"
            ));
        }
        let len = self.static_len(base);
        let ir = self.range_of(idx);
        // Device code has no runtime to trap in, so a device access is either proved or refused.
        if self.dev {
            let Some(n) = len else {
                return err(
                    "an index inside a `gpu_run` kernel needs a length the compiler knows: the \
                     device has no bounds check to fall back on (`12 § 9`)",
                );
            };
            if ir.lo < 0 || ir.hi >= n as i128 {
                return err(format!(
                    "index range [{}, {}] is not inside a length of {n}: the device has no bounds \
                     check (`12 § 9`)",
                    ir.lo, ir.hi
                ));
            }
            self.stats.idx_proved += 1;
            return Ok(format!("((const int64_t*){b}.p)[{i}]"));
        }
        if let Some(n) = len {
            if ir.lo >= 0 && ir.hi < n as i128 {
                self.stats.idx_proved += 1;
                return Ok(format!("((const int64_t*){b}.p)[{i}]"));
            }
        }
        self.stats.idx_kept += 1;
        // Hand the optimiser whichever half is proved. A lower bound costs nothing to believe
        // and it is the half that lets gcc drop a sign extension or a compare.
        if ir.lo >= 0 {
            self.stats.assumed += 1;
            return Ok(format!("(krt_assume(({i}) >= 0), krt_get_i64({b}, {i}))"));
        }
        Ok(format!("krt_get_i64({b}, {i})"))
    }

    /// `a[i] = v`. The same decision as `index`, on the write side: a plain store when the bounds
    /// are proved, `krt_set_i64` when they are not. A store changes an element, never the length,
    /// so the proofs already made about this array stay true — which is exactly why the array is
    /// writable and the *length* is not.
    fn store_index(&mut self, base: &Expr, idx: &Expr, value: &Expr) -> R<()> {
        let b = self.ex(base)?;
        let i = self.ex(idx)?;
        let v = self.ex(value)?;
        let elem = self.elem_of(base)?;
        if elem != Ty::I64 {
            let c = elem.c();
            let ir = self.range_of(idx);
            if let Some(n) = self.static_len(base) {
                if ir.lo >= 0 && ir.hi < n as i128 {
                    self.stats.idx_proved += 1;
                    self.flush_pre();
                    self.line(&format!("(({c}*)(uintptr_t){b}.p)[{i}] = {v};"));
                    return Ok(());
                }
            }
            if self.dev {
                return err(
                    "a store inside a `gpu_run` kernel needs a length the compiler knows: the \
                     device has no bounds check to fall back on (`12 § 9`)",
                );
            }
            self.stats.idx_kept += 1;
            self.flush_pre();
            self.line(&format!(
                "(*(({c}*)krt_at_mut({b}, {i}, (int64_t)sizeof({c})))) = {v};"
            ));
            return Ok(());
        }
        let len = self.static_len(base);
        let ir = self.range_of(idx);
        self.flush_pre();
        if let Some(n) = len {
            if ir.lo >= 0 && ir.hi < n as i128 {
                self.stats.idx_proved += 1;
                self.line(&format!("(*((int64_t*)(uintptr_t)({b}).p + ({i}))) = {v};"));
                return Ok(());
            }
        }
        if self.dev {
            return err(
                "a store inside a `gpu_run` kernel needs a length the compiler knows: the device \
                 has no bounds check to fall back on (`12 § 9`)",
            );
        }
        self.stats.idx_kept += 1;
        self.line(&format!("krt_set_i64({b}, {i}, {v});"));
        Ok(())
    }

    /// Record what a place holds after an assignment. Anything that is not a plain tracked `i64`
    /// local — a field, an element, a float, a string — invalidates whatever the analysis knew
    /// about the name it is rooted at, because the walk cannot follow the write.
    fn note_assign(&mut self, place: &Expr, ty: &Ty, r: Rg) {
        match place {
            Expr::Path(p) if p.len() == 1 => {
                let v = if *ty == Ty::I64 { r } else { Rg::TOP };
                self.env.insert(p[0].clone(), v);
            }
            Expr::Path(p) if !p.is_empty() => {
                self.env.insert(p[0].clone(), Rg::TOP);
            }
            Expr::Field(b, _) | Expr::Index(b, _) | Expr::Method(b, _, _) => {
                if let Expr::Path(p) = b.as_ref() {
                    if let Some(n) = p.first() {
                        self.env.insert(n.clone(), Rg::TOP);
                    }
                }
            }
            _ => {
                // Nothing is known about where the write landed, so nothing is known at all.
                for v in self.env.values_mut() {
                    *v = Rg::TOP;
                }
            }
        }
    }

    /// Record what a `let` binding knows about an array's length, keyed by its declared name.
    fn learn_len(&mut self, c: &str, name: &str, ty: &Ty, e: &Expr) {
        if !matches!(ty, Ty::Arr(_)) {
            self.arrlen.remove(c);
            return;
        }
        match e {
            Expr::Array(items) => {
                self.arrlen.insert(c.to_string(), items.len() as i64);
            }
            // `let ys = xs` carries the length across, but only from a *different* binding: a
            // self-shadowing `let xs = xs` names the binding being created, so it is unknown.
            Expr::Path(p) if p.len() == 1 && p[0] != name => match self.lookup(&p[0]) {
                Some((_, src)) => match self.arrlen.get(&src).copied() {
                    Some(n) => {
                        self.arrlen.insert(c.to_string(), n);
                    }
                    None => {
                        self.arrlen.remove(c);
                    }
                },
                None => {
                    self.arrlen.remove(c);
                }
            },
            _ => {
                self.arrlen.remove(c);
            }
        }
    }

    /// An assignment invalidates the length fact for the binding it writes, because the walk
    /// cannot follow a rebind; a write through a field or an element invalidates the root.
    fn forget_len(&mut self, place: &Expr, ty: &Ty, value: &Expr) {
        match place {
            Expr::Path(p) if p.len() == 1 => {
                if let Some((_, c)) = self.lookup(&p[0]) {
                    let n = if matches!(ty, Ty::Arr(_)) {
                        match value {
                            Expr::Array(items) => Some(items.len() as i64),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    match n {
                        Some(n) => {
                            self.arrlen.insert(c, n);
                        }
                        None => {
                            self.arrlen.remove(&c);
                        }
                    }
                }
            }
            Expr::Path(p) => {
                if let Some(root) = p.first() {
                    if let Some((_, c)) = self.lookup(root) {
                        self.arrlen.remove(&c);
                    }
                }
            }
            Expr::Field(b, _) | Expr::Index(b, _) => {
                if let Expr::Path(p) = b.as_ref() {
                    if let Some(root) = p.first() {
                        if let Some((_, c)) = self.lookup(root) {
                            self.arrlen.remove(&c);
                        }
                    }
                }
            }
            _ => self.arrlen.clear(),
        }
    }

    fn last_expr(b: &Block) -> Option<Expr> {
        match b.stmts.last() {
            Some(Stmt::Expr(e, _)) => Some(e.clone()),
            _ => None,
        }
    }

    /// Refine an environment under the assumption that `cond` is `truth`. Only the shapes an
    /// optimiser can trust are handled; everything else returns the environment unchanged.
    fn assume(&self, cond: &Expr, truth: bool, env: &HashMap<String, Rg>) -> HashMap<String, Rg> {
        let mut out = env.clone();
        match cond {
            Expr::Binary(op, a, b) if op == "&&" && truth => {
                let o = self.assume(a, true, &out);
                return self.assume(b, true, &o);
            }
            Expr::Binary(op, a, b) if op == "||" && !truth => {
                let o = self.assume(a, false, &out);
                return self.assume(b, false, &o);
            }
            Expr::Unary(op, x) if op == "!" => return self.assume(x, !truth, &out),
            Expr::Binary(op, a, b) => {
                let (op, a, b) = match op.as_str() {
                    "<" => ("<", a, b),
                    "<=" => ("<=", a, b),
                    ">" => (">", a, b),
                    ">=" => (">=", a, b),
                    "==" => ("==", a, b),
                    "!=" => ("!=", a, b),
                    _ => return out,
                };
                let (op, a, b) = if truth { (op, a, b) } else { (flip(op), a, b) };
                // The operands are read in the environment being refined, never in the emitter's
                // current one: `y < n` must be narrowed with the `n` this candidate environment
                // knows, or a stale `n` would be allowed to justify a bound on `y`.
                let ra = self.range_in(a, env);
                let rb = self.range_in(b, env);
                if let Expr::Path(p) = a.as_ref() {
                    if p.len() == 1 {
                        let tighter = match op {
                            "<" => Some(Rg { lo: Rg::TOP.lo, hi: rb.hi.saturating_sub(1) }),
                            "<=" => Some(Rg { lo: Rg::TOP.lo, hi: rb.hi }),
                            ">" => Some(Rg { lo: rb.lo.saturating_add(1), hi: Rg::TOP.hi }),
                            ">=" => Some(Rg { lo: rb.lo, hi: Rg::TOP.hi }),
                            "==" => Some(rb),
                            "!=" => None,
                            _ => None,
                        };
                        if let Some(t) = tighter {
                            let cur = out.get(&p[0]).copied().unwrap_or(Rg::TOP);
                            // A contradiction means the branch is infeasible, not that the name
                            // is unbounded: keep what was known, and never widen to `TOP` here.
                            let lo = cur.lo.max(t.lo);
                            let hi = cur.hi.min(t.hi);
                            if lo <= hi {
                                out.insert(p[0].clone(), Rg { lo, hi });
                            }
                        }
                    }
                }
                if let Expr::Path(p) = b.as_ref() {
                    if p.len() == 1 {
                        let tighter = match op {
                            "<" => Some(Rg { lo: ra.lo.saturating_add(1), hi: Rg::TOP.hi }),
                            "<=" => Some(Rg { lo: ra.lo, hi: Rg::TOP.hi }),
                            ">" => Some(Rg { lo: Rg::TOP.lo, hi: ra.hi.saturating_sub(1) }),
                            ">=" => Some(Rg { lo: Rg::TOP.lo, hi: ra.hi }),
                            "==" => Some(ra),
                            _ => None,
                        };
                        if let Some(t) = tighter {
                            let cur = out.get(&p[0]).copied().unwrap_or(Rg::TOP);
                            let lo = cur.lo.max(t.lo);
                            let hi = cur.hi.min(t.hi);
                            if lo <= hi {
                                out.insert(p[0].clone(), Rg { lo, hi });
                            }
                        }
                    }
                }
                out
            }
            _ => out,
        }
    }

    /// Walk a statement for its side effects on the interval environment. No code is emitted.
    fn sim_stmt(&self, s: &Stmt, env: &mut HashMap<String, Rg>) {
        match s {
            Stmt::Let(n, e) => {
                let r = self.range_in(e, env);
                env.insert(n.clone(), r);
            }
            Stmt::Assign(place, op, v) => {
                if let Expr::Path(p) = place {
                    if p.len() == 1 {
                        let cur = env.get(&p[0]).copied().unwrap_or(Rg::TOP);
                        let vr = self.range_in(v, env);
                        let nr = match op.as_deref() {
                            None => vr,
                            Some("+") => rg_add(cur, vr),
                            Some("-") => rg_sub(cur, vr),
                            Some("*") => rg_mul(cur, vr),
                            Some("%") => Rg::TOP,
                            Some("/") => match v {
                                Expr::Int(d) => rg_div_const(cur, *d),
                                _ => Rg::TOP,
                            },
                            Some(_) => Rg::TOP,
                        };
                        env.insert(p[0].clone(), nr);
                        return;
                    }
                }
                // A write the walk cannot follow (`x.f = …`, `a[i] = …`, `p[0] = …`) means the
                // name it is rooted at is no longer bounded — the same rule the emitter applies.
                if let Expr::Path(p) = place {
                    if let Some(n) = p.first() {
                        env.insert(n.clone(), Rg::TOP);
                        return;
                    }
                }
                if let Expr::Field(b, _) | Expr::Index(b, _) = place {
                    if let Expr::Path(p) = b.as_ref() {
                        if let Some(n) = p.first() {
                            env.insert(n.clone(), Rg::TOP);
                            return;
                        }
                    }
                }
                for v in env.values_mut() {
                    *v = Rg::TOP;
                }
            }
            Stmt::If(c, th, el) => {
                let base = env.clone();
                let mut t = self.assume(c, true, &base);
                self.sim_block(th, &mut t);
                let mut f = self.assume(c, false, &base);
                if let Some(e) = el {
                    self.sim_stmt(e, &mut f);
                }
                *env = join_env(&t, &f);
            }
            Stmt::While(c, body, inv) => {
                let fixed = self.enter_while(c, inv, body);
                *env = self.leave_while(c, body, &fixed);
            }
            Stmt::Loop(body, _inv) => {
                let mut b = env.clone();
                self.sim_block(body, &mut b);
                let mut assigned = Vec::new();
                Self::assigned_names_body(body, &mut assigned);
                for n in assigned {
                    env.insert(n, Rg::TOP);
                }
            }
            Stmt::For(n, iter, body) => {
                let r = match iter {
                    Expr::Range(a, b, incl) => {
                        let lo = self.range_of(a).lo;
                        let hi = self.range_of(b).hi;
                        Rg { lo, hi: if *incl { hi } else { hi.saturating_sub(1) } }.clamp()
                    }
                    _ => Rg { lo: 0, hi: i64::MAX as i128 },
                };
                env.insert(n.clone(), r);
                let mut b = env.clone();
                self.sim_block(body, &mut b);
                let mut assigned = Vec::new();
                Self::assigned_names_body(body, &mut assigned);
                for n2 in assigned {
                    env.insert(n2, Rg::TOP);
                }
            }
            Stmt::Block(b) => {
                let mut e = env.clone();
                self.sim_block(b, &mut e);
                *env = e;
            }
            Stmt::Match(_, arms) => {
                let base = env.clone();
                let mut out: Option<HashMap<String, Rg>> = None;
                for (_, arm) in arms {
                    let mut e = base.clone();
                    self.sim_block(arm, &mut e);
                    out = Some(match out {
                        None => e,
                        Some(o) => join_env(&o, &e),
                    });
                }
                if let Some(o) = out {
                    *env = o;
                }
            }
            Stmt::Expr(..) | Stmt::Return(_) | Stmt::Break | Stmt::Continue => {}
        }
    }

    fn sim_block(&self, b: &Block, env: &mut HashMap<String, Rg>) {
        for s in &b.stmts {
            self.sim_stmt(s, env);
        }
    }

    /// The environment at the top of a `while` body: the condition assumed true, the invariants
    /// assumed true, and then a fixed point of the body.
    ///
    /// Two things have to be true at once here. The result must be *sound* — a name whose
    /// interval is still climbing when the round budget runs out is `TOP`, never its last
    /// estimate, because "I stopped looking" is not "it fits" (`s = s * 2 + i` doubles once per
    /// iteration and would otherwise keep a proof it has not earned). And it must be *useful* —
    /// `i = i + 1` under `i < 10` also climbs, by one per round, so a plain round limit would
    /// widen the induction variable of every loop in the language to `TOP` and every `i + 1`
    /// would keep its check.
    ///
    /// The resolution is one widening followed by re-narrowing: after six rounds, forget the
    /// names that are still moving, then let the loop test and the invariants narrow them again.
    /// `i < 10` bounds `i` no matter how it climbed, so the next round converges; `s` has no bound
    /// in either the test or the invariant, so it stays `TOP` and keeps its check. Widening alone
    /// would be sound and useless; narrowing alone would be useful and unsound.
    fn enter_while(&self, cond: &Expr, inv: &[Expr], body: &Block) -> HashMap<String, Rg> {
        let entry = |base: &HashMap<String, Rg>| {
            let mut e = self.assume(cond, true, base);
            for c in inv {
                e = self.assume(c, true, &e);
            }
            e
        };
        let mut e = entry(&self.env);
        let mut widened = false;
        let mut settled = false;
        for round in 0..12 {
            let mut b = e.clone();
            self.sim_block(body, &mut b);
            let n = entry(&b);
            let merged = join_env(&e, &n);
            if merged == e {
                settled = true;
                break;
            }
            if !widened && round >= 5 {
                widened = true;
                // Widen only the side that moved. A counter climbing from 0 has a stable lower
                // bound, and keeping it is what lets the trip count be read off the interval; a
                // plain `TOP` would throw away the floor along with the ceiling.
                let mut w = e.clone();
                for (k, v) in &merged {
                    match e.get(k) {
                        Some(old) if old == v => {}
                        Some(old) => {
                            let mut widen = *old;
                            if v.lo < old.lo {
                                widen.lo = Rg::TOP.lo;
                            }
                            if v.hi > old.hi {
                                widen.hi = Rg::TOP.hi;
                            }
                            w.insert(k.clone(), widen);
                        }
                        None => {
                            w.insert(k.clone(), Rg::TOP);
                        }
                    }
                }
                e = entry(&w);
                continue;
            }
            e = merged;
        }
        if !settled {
            // Twelve rounds and still moving: trust nothing that moved.
            let mut b = e.clone();
            self.sim_block(body, &mut b);
            let n = entry(&b);
            let mut out = e.clone();
            for (k, v) in join_env(&e, &n) {
                if e.get(&k) != Some(&v) {
                    out.insert(k, Rg::TOP);
                }
            }
            e = out;
        }
        // Narrowing. `e` is now an invariant, and the loop-transfer function is monotone, so
        // intersecting it with one more round is *still* an invariant — and it is how a bound the
        // widening threw away comes back: `x = (x * 3) % 1000000007` grows by a factor of three
        // per round, gives up its upper bound at round six, and one descending round recovers
        // `|x| <= 1000000006` from the residue rule alone.
        for _ in 0..8 {
            let mut b = e.clone();
            self.sim_block(body, &mut b);
            let n = entry(&b);
            let mut next = e.clone();
            let mut changed = false;
            for (k, v) in &e {
                let Some(w) = n.get(k) else { continue };
                let lo = v.lo.max(w.lo);
                let hi = v.hi.min(w.hi);
                // An empty intersection means the assumptions contradict each other; keeping the
                // wider interval is the sound answer, and `Rg::meet` would say `TOP` here.
                if lo <= hi && (lo != v.lo || hi != v.hi) {
                    next.insert(k.clone(), Rg { lo, hi });
                    changed = true;
                }
            }
            e = next;
            if !changed {
                break;
            }
        }
        // A fixed point of the body cannot bound an accumulator: `acc += i` grows every round, so
        // it ends at `TOP` however many rounds the search runs. The trip count can, and only the
        // trip count: with `i` climbing by a known step inside an interval the test already
        // bounds, the loop runs at most `n` times, so `acc` cannot leave `n * |e|` of its start.
        if let Some(n) = self.trip_count(body, &e) {
            for (name, b) in self.acc_bounds(body, &e, &self.env, n) {
                let cur = e.get(&name).copied().unwrap_or(Rg::TOP);
                let lo = cur.lo.max(b.lo);
                let hi = cur.hi.min(b.hi);
                if lo <= hi {
                    e.insert(name, Rg { lo, hi });
                }
            }
        }
        // `KARAT_RG_TRACE=1` prints the invariant the analysis settled on at each loop head. It is
        // the only window into the proof, and it exists so that a claim in `docs/12 § 8` can be
        // checked against the compiler's actual answer instead of being taken on faith.
        if std::env::var("KARAT_RG_TRACE").is_ok() {
            let mut keys: Vec<(&String, &Rg)> = e.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(b.0));
            eprintln!("rg head: {keys:?}");
        }
        e
    }

    /// The environment after the loop: the condition assumed false, plus a widening when the
    /// body contains `break`/`continue` (a `break` lands wherever it likes, so nothing the body
    /// changed may be trusted after it).
    fn leave_while(
        &self,
        cond: &Expr,
        body: &Block,
        fixed: &HashMap<String, Rg>,
    ) -> HashMap<String, Rg> {
        let mut e = self.assume(cond, false, fixed);
        if Self::has_exit(body) {
            let mut assigned = Vec::new();
            Self::assigned_names_body(body, &mut assigned);
            for n in assigned {
                e.insert(n, Rg::TOP);
            }
        }
        e
    }

    fn has_exit(b: &Block) -> bool {
        b.stmts.iter().any(|s| match s {
            Stmt::Break | Stmt::Continue | Stmt::Return(_) => true,
            Stmt::Block(x) => Self::has_exit(x),
            Stmt::If(_, t, e) => {
                Self::has_exit(t) || e.as_ref().map(|s| Self::has_exit_stmt(s)).unwrap_or(false)
            }
            _ => false,
        })
    }

    fn has_exit_stmt(s: &Stmt) -> bool {
        match s {
            Stmt::Break | Stmt::Continue | Stmt::Return(_) => true,
            Stmt::Block(b) => Self::has_exit(b),
            _ => false,
        }
    }

    /// Every name a block or a nested construct may write, and whether each write is reached
    /// unconditionally in this iteration (`top`) or sits behind a branch. A write that can be
    /// skipped cannot be used to count iterations, so the distinction is load-bearing.
    fn write_counts(b: &Block, top: bool, out: &mut HashMap<String, (usize, bool)>) {
        let note = |n: &str, top: bool, out: &mut HashMap<String, (usize, bool)>| {
            let e = out.entry(n.to_string()).or_insert((0, true));
            e.0 += 1;
            e.1 &= top;
        };
        for s in &b.stmts {
            match s {
                Stmt::Assign(Expr::Path(p), _, _) if p.len() == 1 => note(&p[0], top, out),
                Stmt::Let(n, _) => note(n, false, out),
                Stmt::Block(x) => Self::write_counts(x, top, out),
                Stmt::If(_, t, e) => {
                    Self::write_counts(t, false, out);
                    if let Some(x) = e {
                        Self::write_counts_stmt(x, out);
                    }
                }
                Stmt::While(_, t, _) | Stmt::Loop(t, _) | Stmt::For(_, _, t) => {
                    Self::write_counts(t, false, out)
                }
                Stmt::Match(_, arms) => {
                    for (_, a) in arms {
                        Self::write_counts(a, false, out)
                    }
                }
                _ => {}
            }
        }
    }

    fn write_counts_stmt(s: &Stmt, out: &mut HashMap<String, (usize, bool)>) {
        match s {
            Stmt::Assign(Expr::Path(p), _, _) if p.len() == 1 => {
                let e = out.entry(p[0].clone()).or_insert((0, true));
                e.0 += 1;
                e.1 = false;
            }
            Stmt::Block(b) => Self::write_counts(b, false, out),
            Stmt::If(_, t, e) => {
                Self::write_counts(t, false, out);
                if let Some(x) = e {
                    Self::write_counts_stmt(x, out);
                }
            }
            _ => {}
        }
    }

    /// True if the body contains a `continue` that belongs to *this* loop. A `continue` skips the
    /// rest of the iteration, which can skip an increment, so a body with one has no honest trip
    /// count. A `continue` inside a nested loop is that loop's, and is ignored.
    fn has_continue_here(b: &Block) -> bool {
        b.stmts.iter().any(|s| match s {
            Stmt::Continue => true,
            Stmt::Block(x) => Self::has_continue_here(x),
            Stmt::If(_, t, e) => {
                Self::has_continue_here(t)
                    || e.as_ref().map(|s| Self::has_continue_here_stmt(s)).unwrap_or(false)
            }
            _ => false,
        })
    }

    fn has_continue_here_stmt(s: &Stmt) -> bool {
        match s {
            Stmt::Continue => true,
            Stmt::Block(b) => Self::has_continue_here(b),
            Stmt::If(_, t, e) => {
                Self::has_continue_here(t)
                    || e.as_ref().map(|s| Self::has_continue_here_stmt(s)).unwrap_or(false)
            }
            _ => false,
        }
    }

    /// The names the body writes exactly once, unconditionally, in the shape `c = c + k` for a
    /// positive constant `k`. Such a name climbs by exactly `k` every iteration, so the head
    /// interval bounds the number of iterations even when it does not bound the value.
    fn steppers(b: &Block) -> Vec<(String, i64)> {
        let mut counts = HashMap::new();
        Self::write_counts(b, true, &mut counts);
        let mut out = Vec::new();
        for s in &b.stmts {
            let (name, step) = match s {
                Stmt::Assign(Expr::Path(p), op, v) if p.len() == 1 => {
                    let lhs = &p[0];
                    let step = match op.as_deref() {
                        Some("+") => match v {
                            Expr::Int(k) if *k > 0 => Some(*k),
                            _ => None,
                        },
                        None => match v {
                            Expr::Binary(o, a, bb) if o == "+" => match (a.as_ref(), bb.as_ref()) {
                                (Expr::Path(q), Expr::Int(k))
                                    if q.len() == 1 && q[0] == *lhs && *k > 0 =>
                                {
                                    Some(*k)
                                }
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    };
                    (lhs.clone(), step)
                }
                _ => (String::new(), None),
            };
            let Some(k) = step else { continue };
            if let Some((1, true)) = counts.get(&name) {
                out.push((name, k));
            }
        }
        out
    }

    /// Bound the trip count of `body` from a counter's head interval: `n` iterations at most, or
    /// `None` when the body has no counter the rule can trust.
    fn trip_count(&self, body: &Block, head: &HashMap<String, Rg>) -> Option<i128> {
        if Self::has_continue_here(body) {
            return None;
        }
        let mut best: Option<i128> = None;
        for (name, k) in Self::steppers(body) {
            let Some(r) = head.get(&name).copied() else { continue };
            if r.is_top() || r.lo > r.hi || r.lo < 0 {
                continue;
            }
            let k = k as i128;
            // `(r.hi - r.lo) / k + 1` heads: the first one is the entry value.
            let n = (r.hi - r.lo) / k + 1;
            if n <= 0 {
                continue;
            }
            best = Some(match best {
                None => n,
                Some(b) => b.min(n),
            });
        }
        best
    }

    /// Bound an accumulator from the trip count: a name written once per iteration as
    /// `a = a + e`, where `e` reads nothing the body writes (other than counters), grows by at
    /// most `n * |e|` over the whole loop. That is the one bound an interval domain can never
    /// reach by iterating, and it is what turns `acc += i` from a checked add into a plain one.
    fn acc_bounds(
        &self,
        body: &Block,
        head: &HashMap<String, Rg>,
        start: &HashMap<String, Rg>,
        n: i128,
    ) -> Vec<(String, Rg)> {
        let mut counts = HashMap::new();
        Self::write_counts(body, true, &mut counts);
        let counters: Vec<String> = Self::steppers(body).into_iter().map(|(s, _)| s).collect();
        let mut out = Vec::new();
        for s in &body.stmts {
            let (name, rhs) = match s {
                Stmt::Assign(Expr::Path(p), op, v) if p.len() == 1 => {
                    let lhs = &p[0];
                    match op.as_deref() {
                        Some("+") => (lhs.clone(), v),
                        None => match v {
                            Expr::Binary(o, a, bb) if o == "+" => match (a.as_ref(), bb.as_ref()) {
                                (Expr::Path(q), rest) if q.len() == 1 && q[0] == *lhs => {
                                    (lhs.clone(), rest)
                                }
                                _ => continue,
                            },
                            _ => continue,
                        },
                        _ => continue,
                    }
                }
                _ => continue,
            };
            let Some((1, _)) = counts.get(&name) else { continue };
            // A counter is not an accumulator: `i = i + 1` is the thing that *gives* the trip
            // count, and bounding it by its own trip count would be circular.
            if counters.contains(&name) {
                continue;
            }
            // The starting value comes from the loop entry, not from the head: after widening, the
            // head holds a placeholder ceiling (`TOP.hi`) that is not a value the accumulator ever
            // had. The entry is the real `acc = 0`.
            let Some(cur) = start
                .get(&name)
                .copied()
                .or_else(|| head.get(&name).copied())
            else {
                continue;
            };
            // `e` must be constant across the loop: every name it reads is either untouched by
            // the body or one of the counters.
            let mut reads = Vec::new();
            self.reads_of(rhs, &mut reads);
            let stable = reads
                .iter()
                .all(|r| !r.is_empty() && (counters.contains(r) || !counts.contains_key(r)));
            if !stable || reads.iter().any(|r| r == &name) {
                continue;
            }
            let er = self.range_in(rhs, head);
            if er.is_top() {
                continue;
            }
            let m = n; // the head can be visited once per iteration, and `n` is an upper bound
            let lo = if er.lo < 0 {
                match er.lo.checked_mul(m).and_then(|d| cur.lo.checked_add(d)) {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                cur.lo
            };
            let hi = if er.hi > 0 {
                match er.hi.checked_mul(m).and_then(|d| cur.hi.checked_add(d)) {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                cur.hi
            };
            let b = Rg { lo, hi }.clamp();
            if b.is_top() {
                continue;
            }
            out.push((name, b));
        }
        out
    }

    /// Every single-segment path an expression reads. Not a full free-variable walk — it is used
    /// only to decide "this expression cannot change during the loop", and a miss there would be
    /// an unsound answer, so anything unrecognised is reported as a name the caller must treat as
    /// unstable (`""`, which no environment ever contains).
    fn reads_of(&self, e: &Expr, out: &mut Vec<String>) {
        match e {
            Expr::Path(p) if p.len() == 1 => out.push(p[0].clone()),
            Expr::Path(_) => out.push(String::new()),
            Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Unit => {}
            Expr::Unary(_, x) | Expr::Cast(x, _) => self.reads_of(x, out),
            Expr::Binary(_, a, b) => {
                self.reads_of(a, out);
                self.reads_of(b, out);
            }
            Expr::Call(..) | Expr::Method(..) | Expr::Field(..) | Expr::Index(..) => {
                out.push(String::new())
            }
            _ => out.push(String::new()),
        }
    }

    fn assigned_names_body(b: &Block, out: &mut Vec<String>) {
        for s in &b.stmts {
            match s {
                Stmt::Assign(Expr::Path(p), _, _) if p.len() == 1 => out.push(p[0].clone()),
                Stmt::Block(x) => Self::assigned_names_body(x, out),
                Stmt::If(_, t, e) => {
                    Self::assigned_names_body(t, out);
                    if let Some(x) = e {
                        Self::assigned_stmt(x, out);
                    }
                }
                Stmt::While(_, t, _) | Stmt::Loop(t, _) | Stmt::For(_, _, t) => {
                    Self::assigned_names_body(t, out)
                }
                Stmt::Match(_, arms) => {
                    for (_, a) in arms {
                        Self::assigned_names_body(a, out)
                    }
                }
                _ => {}
            }
        }
    }

    fn assigned_stmt(s: &Stmt, out: &mut Vec<String>) {
        match s {
            Stmt::Assign(Expr::Path(p), _, _) if p.len() == 1 => out.push(p[0].clone()),
            Stmt::Block(b) => Self::assigned_names_body(b, out),
            Stmt::If(_, t, e) => {
                Self::assigned_names_body(t, out);
                if let Some(x) = e {
                    Self::assigned_stmt(x, out);
                }
            }
            _ => {}
        }
    }

    // ---- types ----------------------------------------------------------------------

    fn ty_text(&self, t: &str) -> R<Ty> {
        let t = t.trim();
        // `&T`, `&mut T`, `&'a T`: three spellings of one layout. A lifetime is not part of what
        // the machine sees, so it is dropped here rather than carried and ignored later.
        if let Some(rest) = t.strip_prefix('&') {
            let mut rest = rest.trim();
            if let Some(r) = rest.strip_prefix("mut") {
                if r.starts_with(char::is_whitespace) {
                    rest = r.trim();
                }
            }
            if rest.starts_with('\'') {
                rest = rest.split_whitespace().nth(1).unwrap_or("").trim();
            }
            let inner = self.ty_text(rest)?;
            if inner == Ty::Unit {
                return err("`&()` is not a type: a reference points at a sized value");
            }
            return Ok(Ty::Ref(Box::new(inner)));
        }
        match t {
            "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "usize" | "isize" => Ok(Ty::I64),
            "f32" | "f64" => Ok(Ty::F64),
            "bool" => Ok(Ty::Bool),
            "str" | "String" => Ok(Ty::Str),
            // `bytes` is a type name as well as a constructor: a function that fills a buffer
            // takes it as a parameter, and the C for that is the pointer the constructor returned
            // (`docs/01 § 19`).
            "bytes" => Ok(Ty::Bytes),
            "()" | "" => Ok(Ty::Unit),
            // `[T]` is an array of `T` wherever a type is written: a local, a parameter, a
            // struct field, a return type. `krt_arr` is `{ const void* p; int64_t n; }`, so a
            // field or a parameter of this type is two words and the buffer behind `p` is
            // shared, which is what makes an array a place to keep state rather than a value
            // to copy (`12 § 4.3`). The *length* is still written once — `a[i] = v` stores into
            // the buffer, `.push` is still refused by name — so `12 § 8.7`'s premise stands.
            t if t.starts_with('[') && t.ends_with(']') => {
                let inner = t[1..t.len() - 1].trim();
                if inner.is_empty() {
                    return err("`[]` is not a type: an array needs an element type (`12 § 4.3`)");
                }
                let elem = self.ty_text(inner)?;
                if elem == Ty::Unit {
                    return err("`[()]` is not a type: an array needs a sized element type");
                }
                Ok(Ty::Arr(Box::new(elem)))
            }
            other if self.structs.iter().any(|s| s == other) => {
                if self.dev {
                    // The device translation unit carries no struct declarations, so a struct
                    // would be an undeclared type there — a failed device build, i.e. a silent
                    // CPU fallback (`12 § 9`). Refused here, where the error can be read.
                    return err(format!(
                        "the device half of `gpu_run` has no layout for struct `{other}`: a kernel \
                         takes and returns numbers (docs/12 § 9)"
                    ));
                }
                Ok(Ty::Struct(other.to_string()))
            }
            other => err(format!("the `c` backend has no layout for type `{other}`")),
        }
    }

    fn fn_ret(&self, f: &FnDecl) -> R<Ty> {
        match &f.ret {
            Some(t) => self.ty_text(t),
            None => Ok(Ty::Unit),
        }
    }

    // ---- discovery pass -------------------------------------------------------------

    fn collect(&mut self, prog: &Program) -> R<()> {
        for s in &prog.structs {
            self.structs.push(s.name.clone());
        }
        for s in &prog.structs {
            for (f, t) in s.fields.iter().zip(s.field_types.iter()) {
                let ty = self.ty_text(t)?;
                self.fields.insert((s.name.clone(), f.clone()), ty);
            }
        }
        for c in &prog.consts {
            let ty = self.ty(&c.1)?;
            self.consts.insert(c.0.clone(), (ty, c.1.clone()));
        }
        for f in &prog.fns {
            let r = self.fn_ret(f)?;
            let mut ps = Vec::new();
            for t in &f.param_types {
                ps.push(self.ty_text(t)?);
            }
            self.ptys.insert(f.name.clone(), ps);
            self.fns.insert(f.name.clone(), r);
            self.decl_of.insert(f.name.clone(), f.clone());
        }
        for i in &prog.impls {
            for f in &i.fns {
                let r = self.fn_ret(f)?;
                let key = format!("{}::{}", i.ty, f.name);
                let mut ps = Vec::new();
                for t in &f.param_types {
                    ps.push(self.ty_text(t)?);
                }
                self.ptys.insert(key.clone(), ps);
                if f.self_param {
                    self.methods.insert(key, r);
                } else {
                    self.assoc.insert(key, r);
                }
            }
        }
        Ok(())
    }

    fn decls(&mut self, prog: &Program) -> R<()> {
        self.line("");
        for s in &prog.structs {
            if s.fields.is_empty() {
                continue;
            }
            let mut line = format!("struct S_{} {{", s.name);
            for f in &s.fields {
                let ty = self.ty_text(
                    &s.field_types
                        .get(s.fields.iter().position(|x| x == f).unwrap_or(0))
                        .cloned()
                        .unwrap_or_else(|| "i64".into()),
                )?;
                let _ = write!(line, " {} {};", ty.c(), f);
            }
            line.push_str(" };");
            self.line(&line);
        }
        let consts: Vec<(String, Ty, Expr)> =
            prog.consts.iter().map(|(n, e)| (n.clone(), Ty::I64, e.clone())).collect();
        for (name, _, e) in consts {
            let ty = self.ty(&e)?;
            let v = self.ex(&e)?;
            self.flush_pre();
            self.line(&format!("static const {} C_{} = {};", ty.c(), name, v));
        }
        Ok(())
    }

    fn protos(&mut self, prog: &Program) {
        self.line("");
        for f in &prog.fns {
            if let Ok(sig) = self.sig(f, None) {
                self.line(&format!("{sig};"));
            }
        }
        for i in &prog.impls {
            for f in &i.fns {
                if let Ok(sig) = self.sig(f, Some(&i.ty)) {
                    self.line(&format!("{sig};"));
                }
            }
        }
    }

    fn sig(&self, f: &FnDecl, owner: Option<&str>) -> R<String> {
        let name = match owner {
            None => format!("fn_{}", f.name),
            Some(t) if f.self_param => format!("m_{}_{}", t, f.name),
            Some(t) => format!("a_{}_{}", t, f.name),
        };
        let mut ps = Vec::new();
        if f.self_param {
            let t = owner.unwrap_or("");
            ps.push(format!("struct S_{t}* self"));
        }
        for (p, t) in f.params.iter().zip(f.param_types.iter()) {
            ps.push(format!("{} {}", self.ty_text(t)?.c(), p));
        }
        if ps.is_empty() {
            ps.push("void".into());
        }
        Ok(format!("static {} {}({})", self.fn_ret(f)?.c(), name, ps.join(", ")))
    }

    fn bodies(&mut self, prog: &Program) -> R<()> {
        for i in 0..prog.fns.len() {
            let f = prog.fns[i].clone();
            self.function(&f, None)?;
        }
        for i in 0..prog.impls.len() {
            let owner = prog.impls[i].ty.clone();
            for j in 0..prog.impls[i].fns.len() {
                let f = prog.impls[i].fns[j].clone();
                self.function(&f, Some(&owner))?;
            }
        }
        Ok(())
    }

    fn function(&mut self, f: &FnDecl, owner: Option<&str>) -> R<()> {
        let sig = self.sig(f, owner)?;
        self.ret = self.fn_ret(f)?;
        self.cur_fn = f.name.clone();
        self.env.clear();
        self.line("");
        self.line(&format!("{sig} {{"));
        self.ind += 1;
        self.push_scope();
        if f.self_param {
            if let Some(s) = self.scopes.last_mut() {
                s.push(("self".into(), Ty::Struct(owner.unwrap_or("").into()), "self".into()));
            }
        }
        for (p, t) in f.params.iter().zip(f.param_types.iter()) {
            let ty = self.ty_text(t)?;
            let c = self.declare(p, ty.clone());
            // Parameters arrive with their own names in the signature; alias them.
            if c != *p {
                self.line(&format!("{} {} = {};", ty.c(), c, p));
            }
            // A parameter starts unconstrained; `req` is what narrows it (`12 § 8`).
            self.env.insert(p.clone(), Rg::TOP);
        }
        for clause in &f.req {
            let e = self.assume(clause, true, &self.env);
            self.env = e;
        }
        let tail = if self.ret == Ty::Unit { None } else { Some(self.ret.clone()) };
        self.block_tail(&f.body, tail)?;
        if self.ret != Ty::Unit {
            self.line(&format!("krt_missing_return(\"{}\");", f.name));
        }
        self.pop_scope();
        self.ind -= 1;
        self.line("}");
        Ok(())
    }

    fn entry(&mut self, prog: &Program) -> R<()> {
        let main = prog.fns.iter().find(|f| f.name == "main");
        let Some(m) = main else {
            return err("no `fn main()` in this crate");
        };
        self.line("");
        match self.fn_ret(m)? {
            Ty::Unit => {
                self.line("int main(int argc, char** argv) {");
                self.line("    krt_binary_stdout();");
                self.line("    krt_args_v.p = (const void*)(argv + 1);");
                self.line("    krt_args_v.n = argc > 0 ? argc - 1 : 0;");
                self.line("    fn_main();");
                self.line("    return 0;");
                self.line("}");
            }
            other => {
                return err(format!(
                    "`main` returns `{}`; the `c` backend only builds a `main` that returns nothing (a window needs the `ui` host — docs/12 § 4)",
                    other.c()
                ))
            }
        }
        Ok(())
    }

    // ---- statements -----------------------------------------------------------------

    fn block(&mut self, b: &Block) -> R<()> {
        self.block_tail(b, None)
    }

    fn block_tail(&mut self, b: &Block, tail: Option<Ty>) -> R<()> {
        self.line("{");
        self.ind += 1;
        self.push_scope();
        // A `let` inside this block shadows a name from outside; at the `}` the outer range has
        // to come back, or the next statement would be optimised against the wrong interval.
        let outer = self.env.clone();
        let mut inner = Vec::new();
        Self::declared_names(b, &mut inner);
        let n = b.stmts.len();
        for (i, st) in b.stmts.iter().enumerate() {
            let last = i + 1 == n;
            if !last {
                self.stmt(st)?;
                continue;
            }
            match (st, tail.as_ref()) {
                (Stmt::Expr(e, false), Some(t)) => {
                    let ty = self.ty(e)?;
                    let v = self.ex(e)?;
                    self.flush_pre();
                    if *t != Ty::Unit && ty != Ty::Unit {
                        self.line(&format!("return {};", v));
                    } else if v != "((void)0)" {
                        self.line(&format!("(void)({});", v));
                    }
                }
                (Stmt::If(c, th, el), Some(t)) if *t != Ty::Unit => {
                    self.if_tail(c, th, el, Some(t.clone()))?;
                }
                (Stmt::Match(s, arms), Some(t)) if *t != Ty::Unit => {
                    let tmp = self.fresh("m");
                    let sty = self.ty(s)?;
                    let v = self.ex(s)?;
                    self.flush_pre();
                    self.line(&format!("{} {} = {};", sty.c(), tmp, v));
                    self.match_arms(&tmp, arms, Some((t.clone(), tmp.clone())))?;
                }
                _ => self.stmt(st)?,
            }
        }
        for n in &inner {
            match outer.get(n) {
                Some(r) => {
                    self.env.insert(n.clone(), *r);
                }
                None => {
                    self.env.remove(n);
                }
            }
        }
        self.pop_scope();
        self.ind -= 1;
        self.line("}");
        Ok(())
    }

    /// Names a block declares itself, recursively: `let x` and `for x in`.
    fn declared_names(b: &Block, out: &mut Vec<String>) {
        for s in &b.stmts {
            match s {
                Stmt::Let(n, _) => out.push(n.clone()),
                Stmt::For(n, _, body) => {
                    out.push(n.clone());
                    Self::declared_names(body, out);
                }
                Stmt::Block(x) => Self::declared_names(x, out),
                Stmt::If(_, t, e) => {
                    Self::declared_names(t, out);
                    if let Some(x) = e {
                        if let Stmt::Block(xb) = &**x {
                            Self::declared_names(xb, out);
                        }
                    }
                }
                Stmt::While(_, t, _) | Stmt::Loop(t, _) => Self::declared_names(t, out),
                Stmt::Match(_, arms) => {
                    for (_, a) in arms {
                        Self::declared_names(a, out)
                    }
                }
                _ => {}
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) -> R<()> {
        match s {
            Stmt::Let(name, e) => {
                let ty = self.ty(e)?;
                let v = self.ex(e)?;
                self.flush_pre();
                let c = self.declare(name, ty.clone());
                self.line(&format!("{} {} = {};", ty.c(), c, v));
                // A static length survives a `let` only when the initialiser is a literal, or a
                // binding this walk already knows the length of. `let xs = f()` is unknown, and
                // an unknown length keeps every access checked (`12 § 8.7`).
                self.learn_len(&c, name, &ty, e);
                let r = if ty == Ty::I64 { self.range_of(e) } else { Rg::TOP };
                self.env.insert(name.to_string(), r);
            }
            Stmt::Assign(Expr::Index(base, idx), op, value) => {
                // `a[i] = v` and `a[i] += v` are statements here, not C lvalues: the buffer is
                // reached through `const void*`, and a checked store is a function call.
                let b = self.ex(base)?;
                let i = self.ex(idx)?;
                match op {
                    None => self.store_index(base, idx, value)?,
                    Some(o) => {
                        // Read-modify-write through the same two decision points as a plain store
                        // and a plain load; the load's proof (`12 § 8.7`) covers the store's bound,
                        // because a store cannot change the length.
                        let cur = self.index(base, idx)?;
                        let v = self.ex(value)?;
                        let cur_r = self.range_of(&Expr::Index(base.clone(), idx.clone()));
                        let vr = self.range_of(value);
                        let t = self.int_op(o, cur_r, vr, &cur, &v);
                        let sum = format!("{t}");
                        self.flush_pre();
                        let len = self.static_len(base);
                        let ir = self.range_of(idx);
                        if let Some(n) = len {
                            if ir.lo >= 0 && ir.hi < n as i128 {
                                self.stats.idx_proved += 1;
                                self.line(&format!(
                                    "(*((int64_t*)(uintptr_t)({b}).p + ({i}))) = {sum};"
                                ));
                            } else {
                                self.stats.idx_kept += 1;
                                self.line(&format!("krt_set_i64({b}, {i}, {sum});"));
                            }
                        } else {
                            self.stats.idx_kept += 1;
                            self.line(&format!("krt_set_i64({b}, {i}, {sum});"));
                        }
                    }
                }
            }
            Stmt::Assign(place, op, value) => {
                let ty = self.ty(place)?;
                let lv = self.lvalue(place)?;
                let v = self.ex(value)?;
                self.flush_pre();
                match op {
                    None => {
                        // Read the right-hand side's interval *before* the name is rebound: the
                        // interval of `x` in `x = x - 1` is the old `x`, not the new one.
                        let r = if ty == Ty::I64 { self.range_of(value) } else { Rg::TOP };
                        self.line(&format!("{} = {};", lv, v));
                        self.note_assign(place, &ty, r);
                        self.forget_len(place, &ty, value);
                    }
                    Some(o) => {
                        let (text, r) = if ty == Ty::Str && o == "+" {
                            (format!("{} = krt_str_concat({}, {});", lv, lv, v), Rg::TOP)
                        } else if ty == Ty::F64 {
                            (format!("{} = {} {} {};", lv, lv, o, v), Rg::TOP)
                        } else {
                            // Same proof as a binary expression: `x += 1` in a loop whose
                            // bound is known becomes `x = x + 1`.
                            let cur = self.range_of(place);
                            let vr = self.range_of(value);
                            let t = self.int_op(o, cur, vr, &lv, &v);
                            let r = match o.as_str() {
                                "+" => rg_add(cur, vr),
                                "-" => rg_sub(cur, vr),
                                "*" => rg_mul(cur, vr),
                                "/" => match value {
                                    Expr::Int(d) => rg_div_const(cur, *d),
                                    _ => Rg::TOP,
                                },
                                _ => Rg::TOP,
                            };
                            (format!("{} = {};", lv, t), r)
                        };
                        self.line(&text);
                        self.note_assign(place, &ty, r);
                    }
                }
            }
            // `v.push(x)` is a *statement*: it grows the array's buffer and writes one element at
            // the end, and the length it changes is exactly the premise an index proof rests on.
            // So the emitter forgets what it knew about that binding's length, and every later
            // `v[i]` in the same function pays for a check again — the proof is not deleted, it is
            // withdrawn the moment something writes what it assumed (`12 § 8.7`).
            Stmt::Expr(Expr::Method(recv, name, args), _) if name == "push" && args.len() == 1 => {
                let et = self.ty(&args[0])?;
                let lv = self.lvalue(recv)?;
                let v = self.ex(&args[0])?;
                self.flush_pre();
                let tmp = self.fresh("pushv");
                let c = et.c();
                self.line(&format!(
                    "{{ {c} {tmp} = {v}; krt_arr_push(&{lv}, &{tmp}, (int64_t)sizeof({c})); }}"
                ));
                if let Expr::Path(p) = &**recv {
                    if p.len() == 1 {
                        self.elems.insert(lv.clone(), et);
                        self.arrlen.remove(&lv);
                        self.env.insert(p[0].clone(), Rg::TOP);
                    }
                }
            }
            Stmt::Expr(e, _) => {
                let v = self.ex(e)?;
                self.flush_pre();
                if v != "((void)0)" {
                    self.line(&format!("(void)({});", v));
                }
            }
            Stmt::Block(b) => self.block(b)?,
            Stmt::If(c, th, el) => self.if_tail(c, th, el, None)?,
            Stmt::While(c, body, inv) => {
                let body_env = self.enter_while(c, inv, body);
                let exit_env = self.leave_while(c, body, &body_env);
                let cond = self.ex(c)?;
                self.flush_pre();
                self.line(&format!("while ({}) {{", cond));
                self.ind += 1;
                self.push_scope();
                let saved = self.env.clone();
                self.env = body_env;
                for st in &body.stmts {
                    self.stmt(st)?;
                }
                self.env = exit_env;
                let _ = saved;
                self.pop_scope();
                self.ind -= 1;
                self.line("}");
            }
            Stmt::Loop(body, inv) => {
                let pinned = self.enter_while(&Expr::Bool(true), inv, body);
                self.line("for (;;) {");
                self.ind += 1;
                self.push_scope();
                let saved = self.env.clone();
                self.env = pinned;
                for st in &body.stmts {
                    self.stmt(st)?;
                }
                self.env = saved;
                let mut assigned = Vec::new();
                Self::assigned_names_body(body, &mut assigned);
                for n in assigned {
                    self.env.insert(n, Rg::TOP);
                }
                self.pop_scope();
                self.ind -= 1;
                self.line("}");
            }
            Stmt::For(name, iter, body) => self.for_loop(name, iter, body)?,
            Stmt::Return(e) => match e {
                Some(e) => {
                    let v = self.ex(e)?;
                    self.flush_pre();
                    self.line(&format!("return {};", v));
                }
                None => self.line("return;"),
            },
            Stmt::Break => self.line("break;"),
            Stmt::Continue => self.line("continue;"),
            Stmt::Match(scrut, arms) => {
                let sty = self.ty(scrut)?;
                let v = self.ex(scrut)?;
                self.flush_pre();
                let tmp = self.fresh("sw");
                self.line(&format!("{} {} = {};", sty.c(), tmp, v));
                self.match_arms(&tmp, arms, None)?;
            }
        }
        Ok(())
    }

    fn if_tail(&mut self, c: &Expr, th: &Block, el: &Option<Box<Stmt>>, tail: Option<Ty>) -> R<()> {
        let base = self.env.clone();
        let cond = self.take_ex(c)?;
        let then_env = self.assume(c, true, &base);
        let else_env = self.assume(c, false, &base);
        self.line(&format!("if ({}) {{", cond));
        self.ind += 1;
        self.env = then_env;
        self.block_tail(th, tail.clone())?;
        self.ind -= 1;
        let after_then = self.env.clone();
        let after_else = if let Some(e) = el {
            self.line("} else {");
            self.ind += 1;
            self.env = else_env;
            match &**e {
                Stmt::If(c2, th2, el2) => self.if_tail(c2, th2, el2, tail)?,
                Stmt::Block(b) => self.block_tail(b, tail)?,
                other => self.stmt(other)?,
            }
            self.ind -= 1;
            self.env.clone()
        } else {
            else_env
        };
        self.line("}");
        self.env = join_env(&after_then, &after_else);
        Ok(())
    }

    /// Emit an expression in a context that has already been analysed: the interval walk needs
    /// the text, and the text needs `flush_pre`, so both orders are used in different places.
    fn take_ex(&mut self, e: &Expr) -> R<String> {
        let s = self.ex(e)?;
        self.flush_pre();
        Ok(s)
    }

    fn match_arms(&mut self, tmp: &str, arms: &[(Pat, Block)], value: Option<(Ty, String)>) -> R<()> {
        // Arms are sibling branches. The environment after the `match` is the join of what every
        // arm leaves behind — the same hull the analyser takes in `sim_stmt`, so the two walks
        // cannot drift. Names an arm declares are dropped: they are not in `base`, and they are
        // out of scope here.
        let base = self.env.clone();
        let mut acc: Option<HashMap<String, Rg>> = None;
        let mut first = true;
        let mut had_wild = false;
        for (pat, body) in arms {
            let test = match pat {
                Pat::Wild => {
                    had_wild = true;
                    None
                }
                Pat::Name(_) => {
                    had_wild = true;
                    None
                }
                Pat::Lit(Expr::Str(_)) => {
                    let c = self.ex(match pat {
                        Pat::Lit(e) => e,
                        _ => unreachable!(),
                    })?;
                    Some(format!("strcmp({}, {}) == 0", tmp, c))
                }
                Pat::Lit(_) => {
                    let c = self.ex(match pat {
                        Pat::Lit(e) => e,
                        _ => unreachable!(),
                    })?;
                    Some(format!("{} == {}", tmp, c))
                }
            };
            match &test {
                Some(t) if first => {
                    self.line(&format!("if ({}) {{", t));
                    first = false;
                }
                Some(t) => self.line(&format!(" else if ({}) {{", t)),
                None if first => {
                    self.line("{");
                    first = false;
                }
                None => self.line(" else {"),
            }
            self.ind += 1;
            self.push_scope();
            self.env = base.clone();
            if let Pat::Name(n) = pat {
                if n != "_" {
                    let ty = self.ty(&Expr::Path(vec![n.clone()])).unwrap_or(Ty::I64);
                    let c = self.declare(n, ty.clone());
                    self.line(&format!("{} {} = {};", ty.c(), c, tmp));
                }
            }
            match &value {
                Some((t, v)) => {
                    self.block_tail(body, Some(t.clone()))?;
                    let _ = v;
                }
                None => {
                    for st in &body.stmts {
                        self.stmt(st)?;
                    }
                }
            }
            self.pop_scope();
            self.ind -= 1;
            self.line("}");
            acc = Some(match acc {
                None => self.env.clone(),
                Some(o) => join_env(&o, &self.env),
            });
            if had_wild {
                break;
            }
        }
        if !had_wild && value.is_some() {
            self.line(&format!("krt_panic(\"no `match` arm matched\");"));
        }
        match acc {
            Some(a) => {
                let mut out = base;
                for (k, v) in a {
                    if out.contains_key(&k) {
                        out.insert(k, v);
                    }
                }
                self.env = out;
            }
            None => self.env = base,
        }
        Ok(())
    }

    fn for_loop(&mut self, name: &str, iter: &Expr, body: &Block) -> R<()> {
        match iter {
            Expr::Range(a, b, incl) => {
                let av = self.ex(a)?;
                let bv = self.ex(b)?;
                self.flush_pre();
                let c = self.declare(name, Ty::I64);
                let lo = self.range_of(a).lo;
                let hi = self.range_of(b).hi;
                let r = Rg { lo, hi: if *incl { hi } else { hi.saturating_sub(1) } }.clamp();
                self.line(&format!(
                    "for (int64_t {c} = {av}; {c} {} {bv}; {c} += 1) {{",
                    if *incl { "<=" } else { "<" }
                ));
                self.ind += 1;
                self.push_scope();
                self.env.insert(name.to_string(), r);
                for st in &body.stmts {
                    self.stmt(st)?;
                }
                self.env.remove(name);
                let mut assigned = Vec::new();
                Self::assigned_names_body(body, &mut assigned);
                for n in assigned {
                    self.env.insert(n, Rg::TOP);
                }
                self.pop_scope();
                self.ind -= 1;
                self.line("}");
            }
            other => {
                let elem = self.elem_of(other)?;
                let av = self.ex(iter)?;
                self.flush_pre();
                let arr = self.fresh("arr");
                let k = self.fresh("i");
                self.line(&format!("krt_arr {arr} = {av};"));
                self.line(&format!("for (int64_t {k} = 0; {k} < {arr}.n; {k} += 1) {{"));
                self.ind += 1;
                let c = self.declare(name, elem.clone());
                self.line(&format!(
                    "{} {} = ((const {}*){}.p)[{}];",
                    elem.c(),
                    c,
                    elem.c(),
                    arr,
                    k
                ));
                self.push_scope();
                for st in &body.stmts {
                    self.stmt(st)?;
                }
                self.pop_scope();
                self.ind -= 1;
                self.line("}");
            }
        }
        Ok(())
    }

    // ---- expressions ----------------------------------------------------------------

    fn lvalue(&mut self, e: &Expr) -> R<String> {
        match e {
            Expr::Path(p) if p.len() == 1 => {
                if p[0] == "self" {
                    return Ok("(*self)".into());
                }
                match self.lookup(&p[0]) {
                    Some((_, c)) => Ok(c),
                    None => err(format!("undefined name `{}`", p[0])),
                }
            }
            Expr::Field(b, f) => match &**b {
                Expr::Path(p) if p.len() == 1 && p[0] == "self" => Ok(format!("self->{f}")),
                other => {
                    let by_ref = matches!(self.ty(other), Ok(Ty::Ref(_)));
                    let r = self.ex(other)?;
                    if by_ref {
                        Ok(format!("({})->{}", r, f))
                    } else {
                        Ok(format!("({}).{}", r, f))
                    }
                }
            },
            // A store through an index is a store into a buffer, not a change to the array's
            // length, so it does not disturb the premise the index proof rests on: `n` is still
            // written once. `krt_arr.p` is `const void*`, so the store cannot be an lvalue in C;
            // it is a statement, and `Stmt::Assign` routes `a[i] = v` here rather than through
            // `lvalue` (`12 § 8.7`).
            Expr::Index(..) => err(
                "an array element is not an assignable place through this path (`12 § 8.7`)",
            ),
            other => err(format!("cannot assign to `{}`", describe(other))),
        }
    }

    fn ex(&mut self, e: &Expr) -> R<String> {
        Ok(match e {
            Expr::Unit => "((void)0)".into(),
            Expr::Int(v) => {
                // OpenCL C has no `long long`: `int64_t` there is `long`, and the `LL` suffix is
                // a build error, which is how a device program fails *silently* if you get it
                // wrong (`KARAT_OCL_LOG=1` is what shows it).
                let suf = if self.dev { "L" } else { "LL" };
                if *v == i64::MIN {
                    format!("(-9223372036854775807{suf} - 1)")
                } else {
                    format!("{v}{suf}")
                }
            }
            Expr::Float(v) => {
                let s = format!("{v:?}");
                if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") { s } else { format!("{s}.0") }
            }
            Expr::Str(s) => c_string(s),
            Expr::Bool(b) => if *b { "true".into() } else { "false".into() },
            Expr::Path(p) => self.path(p)?,
            Expr::Call(callee, args) => self.call(callee, args)?,
            Expr::Method(recv, name, args) => self.method(recv, name, args)?,
            Expr::Field(b, f) => match &**b {
                Expr::Path(p) if p.len() == 1 && p[0] == "self" => format!("self->{f}"),
                other => {
                    // `v.x` where `v` is `&Vec3` is a field of the place `v` borrows, i.e. `v->x`.
                    let by_ref = matches!(self.ty(other), Ok(Ty::Ref(_)));
                    let r = self.ex(other)?;
                    if by_ref {
                        format!("({})->{}", r, f)
                    } else {
                        format!("({}).{}", r, f)
                    }
                }
            },
            Expr::Index(base, idx) => self.index(base, idx)?,
            Expr::Unary(op, x) => {
                let v = self.ex(x)?;
                match op.as_str() {
                    // `run` negates by wrapping (`i64::MIN` negates to itself), so the C must
                    // say that. `-x` is undefined for `INT64_MIN`, and gcc is entitled to fold
                    // it into a constant; the subtraction on unsigned values is not.
                    "-" => {
                        if self.ty(x)? == Ty::F64 {
                            format!("(-{})", v)
                        } else {
                            format!("((int64_t)(0 - (uint64_t){0}))", v)
                        }
                    }
                    "!" => format!("(!{})", v),
                    // `&x` is the address of the place, and `&v` where `v` is already `&T` is `v`:
                    // taking the address of a borrow is what a method body does when it forwards
                    // its receiver, and C must not end up with a `T**` there.
                    "&" => {
                        if matches!(self.ty(x), Ok(Ty::Ref(_))) {
                            v
                        } else {
                            match &**x {
                                Expr::Path(_) | Expr::Field(..) => format!("&({})", self.lvalue(x)?),
                                other => {
                                    let ty = self.ty(other)?;
                                    let tmp = self.fresh("ref");
                                    self.pre.push(format!("{} {} = {};", ty.c(), tmp, v));
                                    format!("&{tmp}")
                                }
                            }
                        }
                    }
                    _ => v,
                }
            }
            Expr::Binary(op, a, b) => self.binary(op, a, b)?,
            Expr::StructLit(name, fields) => {
                let mut parts = Vec::new();
                for (f, v) in fields {
                    let val = self.ex(v)?;
                    parts.push(format!(".{} = {}", f, val));
                }
                format!("((struct S_{}){{ {} }})", name, parts.join(", "))
            }
            Expr::Array(items) => {
                let ty = if items.is_empty() { Ty::I64 } else { self.ty(&items[0])? };
                let mut vals = Vec::new();
                for it in items {
                    vals.push(self.ex(it)?);
                }
                format!(
                    // Not `const`: the buffer is an ordinary object, and a program may store into
                    // it (`a[i] = v`). `krt_arr.p` stays `const void*` for reads; the one place
                    // that writes casts the constness off, which is defined precisely because the
                    // object itself was never const (`12 § 8.7`). The compound literal is only the
                    // *source*: `krt_arr_lit` copies it, because a literal that escapes the frame
                    // it was written in must outlive it (`12 § 4.3`).
                    "krt_arr_lit((const void*)({}[]){{ {} }}, {}, (int64_t)sizeof({}))",
                    ty.c(),
                    vals.join(", "),
                    items.len(),
                    ty.c()
                )
            }
            Expr::Closure(..) => {
                return err(format!(
                    "closures are not implemented by the `c` backend ({} uses one — docs/12 § 4)",
                    self.cur_fn
                ))
            }
            Expr::Cast(x, t) => {
                let v = self.ex(x)?;
                let ty = self.ty_text(t)?;
                match t.trim() {
                    "u8" => format!("((int64_t)(uint8_t)({}))", v),
                    "u16" => format!("((int64_t)(uint16_t)({}))", v),
                    "u32" => format!("((int64_t)(uint32_t)({}))", v),
                    "u64" => format!("((int64_t)(uint64_t)({}))", v),
                    "i8" => format!("((int64_t)(int8_t)({}))", v),
                    "i16" => format!("((int64_t)(int16_t)({}))", v),
                    "i32" => format!("((int64_t)(int32_t)({}))", v),
                    _ => format!("(({})({}))", ty.c(), v),
                }
            }
            Expr::Range(..) => return err("a range is only valid as a `for` iterable"),
            Expr::Macro(name, args) => self.macro_call(name, args)?,
            Expr::If(c, th, el) => {
                let ty = self.ty(e)?;
                let cond = self.ex(c)?;
                let tmp = self.fresh("if");
                self.pre.push(format!("{} {} = {};", ty.c(), tmp, ty.zero().unwrap_or("0")));
                self.pre.push(format!("if ({}) {{", cond));
                let a = self.ex_tail(th, &ty)?;
                self.pre.push(format!("    {} = {};", tmp, a));
                // `el` is an empty block when the source had no `else`.
                if !el.stmts.is_empty() {
                    self.pre.push("} else {".to_string());
                    let b = self.ex_tail(el, &ty)?;
                    self.pre.push(format!("    {} = {};", tmp, b));
                }
                self.pre.push("}".to_string());
                tmp
            }
        })
    }

    /// Evaluate a block as a value (the tail expression), for `if`/`match` in value position.
    fn ex_tail(&mut self, b: &Block, ty: &Ty) -> R<String> {
        if let Some(Stmt::Expr(e, false)) = b.stmts.last() {
            // Emit the leading statements, then the tail expression.
            let n = b.stmts.len();
            for st in &b.stmts[..n - 1] {
                let line = self.stmt_to_line(st)?;
                self.pre.push(line);
            }
            return self.ex(e);
        }
        let _ = ty;
        err("this branch does not end in an expression, so it has no value")
    }

    fn stmt_to_line(&mut self, s: &Stmt) -> R<String> {
        // A statement used inside a value-position block: emit it into `pre` verbatim.
        let saved = std::mem::take(&mut self.out);
        let saved_ind = self.ind;
        self.ind += 1;
        self.stmt(s)?;
        self.flush_pre();
        self.ind = saved_ind;
        let produced = std::mem::replace(&mut self.out, saved);
        Ok(produced.trim_end().to_string())
    }

    fn path(&mut self, p: &[String]) -> R<String> {
        if p.len() == 1 {
            if let Some((_, c)) = self.lookup(&p[0]) {
                return Ok(c);
            }
            if self.consts.contains_key(&p[0]) {
                return Ok(format!("C_{}", p[0]));
            }
            if self.fns.contains_key(&p[0]) {
                return err(format!("`{}` is a function; call it", p[0]));
            }
            return err(format!("undefined name `{}`", p[0]));
        }
        let joined = p.join("::");
        if self.consts.contains_key(&joined) {
            return Ok(format!("C_{}", joined.replace("::", "_")));
        }
        err(format!("`{joined}` is not a value the `c` backend knows"))
    }

    /// One call argument, borrowed or dereferenced so that it matches the parameter the callee
    /// declared. `v.dot(w)` is written in Karat and `dot` takes `&Vec3`, so C needs `&(w)`; the
    /// program never writes the `&`, which is what makes a 24-byte vector a value at the source
    /// and an address in the frame (`12 § 8.13`).
    fn arg_for(&mut self, want: Option<&Ty>, a: &Expr) -> R<String> {
        let have = self.ty(a);
        match (want, &have) {
            (Some(Ty::Ref(_)), Ok(have)) if !matches!(have, Ty::Ref(_)) => match a {
                Expr::Path(_) | Expr::Field(..) => Ok(format!("&({})", self.lvalue(a)?)),
                other => {
                    let t = self.ty(other)?;
                    let v = self.ex(other)?;
                    let tmp = self.fresh("arg");
                    self.pre.push(format!("{} {} = {};", t.c(), tmp, v));
                    Ok(format!("&{tmp}"))
                }
            },
            (Some(Ty::Ref(_)), Ok(Ty::Ref(_))) => self.ex(a),
            (Some(_), Ok(Ty::Ref(_))) => {
                let v = self.ex(a)?;
                Ok(format!("(*({}))", v))
            }
            _ => self.ex(a),
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) -> R<String> {
        if let Expr::Path(p) = callee {
            if p.len() == 1 && (p[0] == "par_run" || p[0] == "gpu_run") {
                return self.accel_call(&p[0], args);
            }
        }
        let key = match callee {
            Expr::Path(p) if p.len() == 1 => Some(p[0].clone()),
            Expr::Path(p) if p.len() == 2 => Some(format!("{}::{}", p[0], p[1])),
            _ => None,
        };
        let pty = key.as_ref().and_then(|k| self.ptys.get(k)).cloned();
        // `abs` is two functions wearing one name: `krt_abs` on an `i64` and `fabs` on an `f64`.
        // The choice needs the argument's type, which is still known here and is not known to
        // `builtin` — which is why this one is answered before the arguments are rendered.
        if let Some(k) = &key {
            if k == "abs" && args.len() == 1 && !self.fns.contains_key("abs") {
                if self.ty(&args[0])? == Ty::F64 {
                    let a = self.ex(&args[0])?;
                    return Ok(format!("fabs({})", a));
                }
            }
        }
        let mut vals = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let w = pty.as_ref().and_then(|v| v.get(i));
            vals.push(self.arg_for(w, a)?);
        }
        let join = vals.join(", ");
        // `len(x)` means "number of elements" for an array and "number of bytes" for a `str`,
        // as it does in the interpreter (`11 § 4`). The C differs, so the choice is made here,
        // where the argument's type is still known.
        if let Expr::Path(p) = callee {
            if p.len() == 1 && p[0] == "len" && args.len() == 1 && matches!(self.ty(&args[0])?, Ty::Arr(_)) {
                return Ok(format!("((int64_t)({}).n)", vals[0]));
            }
            // A `bytes` is a third kind of `len`: the count in front of the data, not `strlen`,
            // because a byte buffer holds NUL bytes and `strlen` would stop at the first one
            // (`docs/01 § 19`).
            if p.len() == 1 && p[0] == "len" && args.len() == 1 && matches!(self.ty(&args[0])?, Ty::Bytes) {
                return Ok(format!("krt_bytes_len({})", vals[0]));
            }
            if p.len() == 1 && p[0] == "byte_at" && args.len() == 2 && matches!(self.ty(&args[0])?, Ty::Bytes) {
                return Ok(format!("krt_bytes_at({}, {})", vals[0], vals[1]));
            }
        }
        match callee {
            Expr::Path(p) if p.len() == 1 => {
                let name = &p[0];
                if self.fns.contains_key(name) {
                    if self.dev {
                        self.dev_calls.push(name.clone());
                    }
                    return Ok(format!("fn_{}({})", name, join));
                }
                self.builtin(name, &vals)
            }
            Expr::Path(p) if p.len() == 2 => {
                let key = format!("{}::{}", p[0], p[1]);
                if self.assoc.contains_key(&key) {
                    return Ok(format!("a_{}_{}({})", p[0], p[1], join));
                }
                self.builtin(&key, &vals)
            }
            other => err(format!("cannot call `{}`", describe(other))),
        }
    }

    /// `par_run(lo, hi, chunks, work)` and `gpu_run(lo, hi, chunks, work)`: run `work(chunk_lo,
    /// chunk_hi)` over `chunks` pieces of `[lo, hi)` and sum the results. The third name is a
    /// *path*, not a value — the language has no first-class functions the device could carry
    /// (`12 § 9`), so the callee is resolved at compile time on both sides.
    fn accel_call(&mut self, which: &str, args: &[Expr]) -> R<String> {
        if args.len() != 4 {
            return err(format!("`{which}` takes (lo, hi, chunks, work)"));
        }
        let lo = self.ex(&args[0])?;
        let hi = self.ex(&args[1])?;
        let n = self.ex(&args[2])?;
        let name = match &args[3] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            other => {
                return err(format!(
                    "the last argument of `{which}` must be a function name, not {}",
                    describe(other)
                ))
            }
        };
        match self.fns.get(&name) {
            None => return err(format!("`{which}` names `{name}`, which this crate does not define")),
            Some(t) if *t != Ty::I64 => {
                return err(format!("`{name}` returns `{}`; a `{which}` chunk function returns `i64`", t.c()))
            }
            Some(_) => {}
        }
        let Some(decl) = self.decl_of.get(&name).cloned() else {
            return err(format!("`{name}` has no body in this crate"));
        };
        if decl.params.len() != 2 {
            return err(format!("`{name}` must take (chunk_lo, chunk_hi): two `i64` parameters"));
        }
        for t in &decl.param_types {
            if !matches!(self.ty_text(t)?, Ty::I64) {
                return err(format!(
                    "`{name}` must take (chunk_lo, chunk_hi): two `i64` parameters, not `{t}`"
                ));
            }
        }
        if which == "par_run" {
            return Ok(format!("krt_par_run({lo}, {hi}, {n}, fn_{name})"));
        }
        let src = self.opencl_program(&decl)?;
        let var = self.fresh("ocl");
        self.pre.push(format!("static const char {}[] = {};", var, c_literal(&src)));
        Ok(format!("krt_gpu_run({lo}, {hi}, {n}, {var}, fn_{name})"))
    }

    /// The device half of a `gpu_run`: the chunk function, every function it reaches, and the
    /// one `__kernel` wrapper the runtime knows how to launch. A device program is a
    /// translation unit, so a kernel may call the pure functions of its own crate; what it may
    /// not do is recurse (OpenCL forbids it) or touch the runtime (`12 § 9`).
    fn opencl_program(&self, f: &FnDecl) -> R<String> {
        let mut cg = Cg::new();
        cg.dev = true;
        cg.fns = self.fns.clone();
        cg.consts = self.consts.clone();
        let mut protos = String::new();
        let mut defs = String::new();
        let mut emitted: Vec<String> = Vec::new();
        let mut pending: Vec<FnDecl> = vec![f.clone()];
        while let Some(g) = pending.pop() {
            if emitted.iter().any(|e| *e == g.name) {
                continue;
            }
            protos.push_str(&format!("{};\n", cg.sig(&g, None)?));
            emitted.push(g.name.clone());
            let mark = cg.out.len();
            cg.function(&g, None)?;
            defs.push_str(&cg.out[mark..]);
            for callee in std::mem::take(&mut cg.dev_calls) {
                if callee == f.name && !emitted.is_empty() {
                    return err(format!(
                        "a `gpu_run` kernel cannot be recursive: `{}` calls itself, and OpenCL \
                         has no recursion (docs/12 § 9)",
                        f.name
                    ));
                }
                if emitted.iter().any(|e| *e == callee) {
                    continue;
                }
                // A name `call()` resolved is either a function of this crate (translate it) or
                // a builtin, which `builtin()` already accepted or refused.
                if let Some(d) = self.decl_of.get(&callee) {
                    pending.push(d.clone());
                }
            }
        }
        Ok(format!(
            "typedef long int64_t;\n\
             static void krt_missing_return(constant char* w) {{ (void)w; }}\n\
             {protos}{defs}\n__kernel void krt_kernel(__global const long* bounds, __global long* out, long n) {{\n    long stride = (long)get_global_size(0);\n    for (long g = (long)get_global_id(0); g < n; g += stride)\n        out[g] = (long)fn_{}(bounds[2 * g], bounds[2 * g + 1]);\n}}\n",
            f.name
        ))
    }

    fn builtin(&mut self, name: &str, args: &[String]) -> R<String> {
        let a0 = args.first().cloned().unwrap_or_default();
        let a1 = args.get(1).cloned().unwrap_or_default();
        if self.dev {
            // The device program is one function and no runtime: only the arithmetic builtins
            // survive. Anything that reaches stdio, the clock or the heap is refused by name.
            return Ok(match name {
                "abs" => format!("(({0} < 0) ? -{0} : {0})", a0),
                "min" => format!("(({} < {}) ? {} : {})", a0, a1, a0, a1),
                "max" => format!("(({} > {}) ? {} : {})", a0, a1, a0, a1),
                other => {
                    return err(format!(
                        "`{other}()` is not available inside a `gpu_run` kernel: the device has \
                         no runtime (docs/12 § 9)"
                    ))
                }
            });
        }
        Ok(match name {
            "len" => format!("((int64_t)strlen({}))", a0),
            "abs" => format!("krt_abs({})", a0),
            "min" => format!("(({} < {}) ? {} : {})", a0, a1, a0, a1),
            "max" => format!("(({} > {}) ? {} : {})", a0, a1, a0, a1),
            "sqrt" => format!("sqrt({})", a0),
            "sin" => format!("sin({})", a0),
            "cos" => format!("cos({})", a0),
            "tan" => format!("tan({})", a0),
            "atan2" => format!("atan2({}, {})", a0, a1),
            "floor" => format!("floor({})", a0),
            "ceil" => format!("ceil({})", a0),
            "round" => format!("round({})", a0),
            "pow" => format!("pow({}, {})", a0, a1),
            "now_ms" => "krt_now_ms()".to_string(),
            // `zeros(n)`: a buffer, not a value on the stack (`12 § 4.3`). Same meaning in both
            // engines: `n` zeroed `i64`s.
            "zeros" => format!("krt_zeros({})", a0),
            "sleep_ms" => format!("krt_sleep_ms({})", a0),
            "read_file" => format!("krt_read_file({})", a0),
            "read_bytes" => format!("krt_read_bytes({})", a0),
            "write_file" => format!("krt_write_file({}, {})", a0, a1),
            "bytes" => format!("krt_bytes_new({})", a0),
            "set_byte" => format!("krt_set_byte({}, {}, {})", a0, a1, args.get(2).cloned().unwrap_or_default()),
            "write_bytes" => format!(
                "krt_write_bytes({}, {}, {})",
                a0,
                a1,
                args.get(2).cloned().unwrap_or_else(|| format!("krt_bytes_len({a1})"))
            ),
            "read_stdin" => "krt_read_stdin()".to_string(),
            "byte_at" => format!("krt_byte_at({}, {})", a0, a1),
            // `exit(code)`: the process stops with this status, after both streams are flushed —
            // a driver's second answer, and the only way a Karat program can say it (`01 § 19`).
            "exit" => format!("krt_exit({})", a0),
            "write_byte" => format!("krt_write_byte({})", a0),
            // `substr` is bytes, like `byte_at` and unlike `len` on a string: a lexer that
            // reports a name needs the bytes it saw, not the codepoints it decoded.
            "substr" => format!("krt_substr({}, {}, {})", a0, a1, args.get(2).cloned().unwrap_or_default()),
            "args" => "krt_args()".to_string(),
            "rand" => "krt_rand()".to_string(),
            "arg" => format!("krt_arg({})", a0),
            "cores" => "krt_cores()".to_string(),
            "gpu_device" => "krt_gpu_device()".to_string(),
            other => return err(format!("`{other}` is not a builtin the `c` backend implements")),
        })
    }

    /// Emit an integer operation, checked only if the intervals do not already prove it safe.
    /// This is the one place the `12 § 8` rule is applied; every `+ - * / %` on integers in
    /// expressions and in compound assignments goes through here.
    fn int_op(&mut self, op: &str, ra: Rg, rb: Rg, l: &str, r: &str) -> String {
        // Device code has no runtime, so the choice is not "plain or checked" but "plain":
        // the ranges the host proved are not carried across the launch, which is exactly the
        // numerics gap `12 § 9` states rather than hides.
        if self.dev {
            return format!("({l} {op} {r})");
        }
        let proved = |cg: &mut Cg, s: String| {
            cg.stats.proved += 1;
            s
        };
        let kept = |cg: &mut Cg, s: String| {
            cg.stats.kept += 1;
            s
        };
        match op {
            "+" => {
                let s = rg_add(ra, rb);
                if s.fits_i64() {
                    proved(self, format!("({l} + {r})"))
                } else {
                    kept(self, format!("krt_add({l}, {r})"))
                }
            }
            "-" => {
                let s = rg_sub(ra, rb);
                if s.fits_i64() {
                    proved(self, format!("({l} - {r})"))
                } else {
                    kept(self, format!("krt_sub({l}, {r})"))
                }
            }
            "*" => {
                let s = rg_mul(ra, rb);
                if s.fits_i64() {
                    proved(self, format!("({l} * {r})"))
                } else {
                    kept(self, format!("krt_mul({l}, {r})"))
                }
            }
            "/" | "%" => {
                // Two things to prove here: the divisor is not zero (else the operation traps
                // anyway, and C would make it undefined), and `MIN / -1` cannot happen.
                let nonzero = rb.lo > 0 || rb.hi < 0;
                let no_min_by_one =
                    !(ra.lo <= i64::MIN as i128 && rb.lo <= -1 && rb.hi >= -1);
                if nonzero && no_min_by_one {
                    proved(self, format!("({l} {op} {r})"))
                } else if op == "/" {
                    kept(self, format!("krt_div({l}, {r})"))
                } else {
                    kept(self, format!("krt_rem({l}, {r})"))
                }
            }
            _ => format!("({l} {op} {r})"),
        }
    }

    fn binary(&mut self, op: &str, a: &Expr, b: &Expr) -> R<String> {
        let l = self.ex(a)?;
        let r = self.ex(b)?;
        let ta = self.ty(a)?;
        let tb = self.ty(b)?;
        if op == "&&" || op == "||" {
            return Ok(format!("({} {} {})", l, op, r));
        }
        if matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
            let cmp = match (op, ta == Ty::Str || tb == Ty::Str) {
                (_, true) => {
                    let base = format!("strcmp({}, {})", l, r);
                    let zero = match op {
                        "==" => " == 0",
                        "!=" => " != 0",
                        "<" => " < 0",
                        ">" => " > 0",
                        "<=" => " <= 0",
                        _ => " >= 0",
                    };
                    format!("({}{})", base, zero)
                }
                _ => format!("({} {} {})", l, op, r),
            };
            return Ok(cmp);
        }
        if op == "+" && (ta == Ty::Str || tb == Ty::Str) {
            return Ok(format!("krt_str_concat({}, {})", l, r));
        }
        let float = ta == Ty::F64 || tb == Ty::F64;
        if float {
            return Ok(format!("({} {} {})", l, op, r));
        }
        // `11 § 2` defines `<<`/`>>` as wrapping shifts with the count masked to 63 — the same
        // thing Rust's `wrapping_shl`/`wrapping_shr` do. C says `<<` is undefined when the count
        // is out of range and when the result is not representable, and no sanitizer covers it,
        // so the mask and the truncation are written out: the emitted code then *is* the
        // semantics, not a hope about gcc. `>>` on a negative value is implementation-defined
        // rather than undefined, and every compiler this backend supports shifts arithmetically,
        // which is what the interpreter does.
        match op {
            "<<" => return Ok(format!("((int64_t)((uint64_t){} << ({} & 63)))", l, r)),
            ">>" => return Ok(format!("({} >> ({} & 63))", l, r)),
            _ => {}
        }
        if !matches!(op, "+" | "-" | "*" | "/" | "%") {
            return Ok(format!("({} {} {})", l, op, r));
        }
        let ra = self.range_of(a);
        let rb = self.range_of(b);
        Ok(self.int_op(op, ra, rb, &l, &r))
    }

    fn method(&mut self, recv: &Expr, name: &str, args: &[Expr]) -> R<String> {
        let rt = self.ty(recv)?;
        // The method's declared parameter types drive the argument form: `sub(&self, o: &Vec3)`
        // called as `a.sub(b)` needs `&(b)`, and the source never says so (`12 § 8.13`).
        let mkey = match &rt {
            Ty::Struct(t) => Some(format!("{}::{}", t, name)),
            Ty::Ref(i) => match &**i {
                Ty::Struct(t) => Some(format!("{}::{}", t, name)),
                _ => None,
            },
            _ => None,
        };
        let pty = mkey.as_ref().and_then(|k| self.ptys.get(k)).cloned();
        let mut vals = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let w = pty.as_ref().and_then(|v| v.get(i));
            vals.push(self.arg_for(w, a)?);
        }
        if let Ty::Struct(t) = &rt {
            let key = format!("{}::{}", t, name);
            if !self.methods.contains_key(&key) {
                return err(format!("`{t}` has no method `{name}` the `c` backend knows"));
            }
            let self_arg = match recv {
                Expr::Path(p) if p.len() == 1 && p[0] == "self" => "self".to_string(),
                Expr::Path(_) | Expr::Field(..) => format!("&({})", self.lvalue(recv)?),
                other => {
                    let v = self.ex(other)?;
                    let tmp = self.fresh("recv");
                    self.pre.push(format!("{} {} = {};", rt.c(), tmp, v));
                    format!("&{}", tmp)
                }
            };
            let mut all = vec![self_arg];
            all.extend(vals);
            return Ok(format!("m_{}_{}({})", t, name, all.join(", ")));
        }
        // A method on `&T` is the same method: the receiver already *is* the address the callee
        // wants, so it is passed as it stands rather than borrowed a second time.
        if let Ty::Ref(inner) = &rt {
            if let Ty::Struct(t) = &**inner {
                let key = format!("{}::{}", t, name);
                if !self.methods.contains_key(&key) {
                    return err(format!("`{t}` has no method `{name}` the `c` backend knows"));
                }
                let self_arg = match recv {
                    Expr::Path(p) if p.len() == 1 && p[0] == "self" => "self".to_string(),
                    _ => self.ex(recv)?,
                };
                let mut all = vec![self_arg];
                all.extend(vals);
                return Ok(format!("m_{}_{}({})", t, name, all.join(", ")));
            }
        }
        let a0 = vals.first().cloned().unwrap_or_default();
        let r = self.ex(recv)?;
        if self.dev {
            // The device has no `strlen`, no formatter and no allocator, so a method that reaches
            // one would emit a call the device compiler rejects — and a rejected device program is
            // a *silent* CPU fallback (`12 § 9`). Only `abs` survives, in the device's own form.
            return match (rt, name) {
                (Ty::I64, "abs") => Ok(format!("(({0} < 0) ? -{0} : {0})", r)),
                (t, m) => err(format!(
                    "`{m}()` on `{}` is not available inside a `gpu_run` kernel: the device has no \
                     runtime (docs/12 § 9)",
                    t.c()
                )),
            };
        }
        Ok(match (rt, name) {
            (Ty::Str, "len") => format!("((int64_t)strlen({}))", r),
            (Ty::Str, "to_string") => r,
            (Ty::Str, "to_upper") => format!("krt_upper({})", r),
            (Ty::Str, "to_lower") => format!("krt_lower({})", r),
            (Ty::Str, "trim") => format!("krt_trim({})", r),
            (Ty::Str, "repeat") => format!("krt_str_repeat({}, {})", r, a0),
            (Ty::Str, "contains") => format!("(strstr({}, {}) != NULL)", r, a0),
            (Ty::Str, "starts_with") => format!("(strncmp({}, {}, strlen({})) == 0)", r, a0, a0),
            (Ty::Str, "parse") => format!("krt_parse_i64({})", r),
            (Ty::Str, "split") => format!("krt_str_split({}, {})", r, a0),
            (Ty::I64, "to_string") => format!("krt_i64_str({})", r),
            (Ty::I64, "abs") => format!("krt_abs({})", r),
            (Ty::F64, "to_string") => format!("krt_f64_str({})", r),
            (Ty::F64, "to_fixed") => format!("krt_f64_fixed({}, {})", r, a0),
            (Ty::F64, "abs") => format!("fabs({})", r),
            (Ty::F64, "floor") => format!("floor({})", r),
            (Ty::Bool, "to_string") => format!("krt_bool_str({})", r),
            (Ty::Str, "join") | (Ty::I64, "join") => {
                return err("`join` is only implemented on an array literal")
            }
            (Ty::Arr(_), "join") => format!("krt_join((const char* const*){}.p, {}.n, {})", r, r, a0),
            (_, other) => return err(format!("`{other}` is not a method the `c` backend implements")),
        })
    }

    fn macro_call_slots(&mut self, args: &[Expr], to_buf: Option<&str>, to_err: bool) -> R<Vec<String>> {
        let mut lines = Vec::new();
        let stream = if to_err { "stderr" } else { "stdout" };
        // `println!()` — no format string at all — is an empty line, and it is how a demo puts a
        // blank between two blocks. There is no argument to read a string literal from, so this
        // has to be answered before the literal is demanded.
        if args.is_empty() {
            return Ok(lines);
        }
        let Some(Expr::Str(fmt)) = args.first() else {
            return err("the first argument of a print macro must be a string literal");
        };
        let segs = split_format(fmt)?;
        let mut rest = args[1..].to_vec();
        let mut positional = 0usize;
        for seg in segs {
            match seg {
                Seg::Text(t) => match to_buf {
                    Some(buf) => lines.push(format!("krt_buf_str(&{}, {});", buf, c_string(&t))),
                    None => lines.push(format!("fputs({}, {stream});", c_string(&t))),
                },
                Seg::Slot { key, width, align, prec } => {
                    let (ty, val) = if key.is_empty() || key.chars().all(|c| c.is_ascii_digit()) {
                        let idx = if key.is_empty() {
                            positional
                        } else {
                            key.parse::<usize>().unwrap_or(0)
                        };
                        positional += 1;
                        let Some(e) = rest.get(idx).cloned() else {
                            return err(format!("format string wants argument {idx}, which is missing"));
                        };
                        let ty = self.ty(&e)?;
                        (ty, self.ex(&e)?)
                    } else if let Some((_, c)) = self.lookup(&key) {
                        let ty = self.ty(&Expr::Path(vec![key.clone()]))?;
                        (ty, c)
                    } else if self.consts.contains_key(&key) {
                        let ty = self.ty(&Expr::Path(vec![key.clone()]))?;
                        (ty, format!("C_{key}"))
                    } else {
                        return err(format!("format string names `{key}`, which is not in scope"));
                    };
                    lines.push(print_call_io(ty, &val, width, align, prec, to_buf, stream));
                }
            }
        }
        let _ = &mut rest;
        Ok(lines)
    }

    fn macro_call(&mut self, name: &str, args: &[Expr]) -> R<String> {
        let short = name.rsplit("::").next().unwrap_or(name);
        if self.dev {
            // No stdio, no `krt_fatal`, no heap. A macro that emitted one would fail the device
            // build, and a failed device build is a silent fallback to the CPU (`12 § 9`).
            return err(format!(
                "`{short}!` is not available inside a `gpu_run` kernel: the device has no \
                 runtime (docs/12 § 9)"
            ));
        }
        match short {
            "println" | "print" | "eprintln" => {
                let err_out = short == "eprintln";
                let mut lines = self.macro_call_slots(args, None, err_out)?;
                if short == "println" {
                    lines.push("fputc('\\n', stdout);".into());
                } else if err_out {
                    lines.push("fputc('\\n', stderr);".into());
                }
                for l in lines {
                    self.pre.push(l);
                }
                Ok("((void)0)".into())
            }
            "format" => {
                let buf = self.fresh("buf");
                self.pre.push(format!("krt_buf {}; krt_buf_init(&{});", buf, buf));
                let lines = self.macro_call_slots(args, Some(&buf), false)?;
                for l in lines {
                    self.pre.push(l);
                }
                Ok(format!("krt_buf_take(&{})", buf))
            }
            "vec" => {
                let ty = if args.is_empty() { Ty::I64 } else { self.ty(&args[0])? };
                let mut vals = Vec::new();
                for a in args {
                    vals.push(self.ex(a)?);
                }
                Ok(format!("((const {}[]){{ {} }})", ty.c(), vals.join(", ")))
            }
            "assert" | "assert_eq" | "panic" => {
                let msg = if short == "assert" {
                    let cond = args.first().map(|e| self.ex(e)).transpose()?.unwrap_or_else(|| "false".into());
                    format!("if (!({})) krt_panic(\"assertion failed\");", cond)
                } else if short == "assert_eq" {
                    let a = args.first().map(|e| self.ex(e)).transpose()?.unwrap_or_default();
                    let b = args.get(1).map(|e| self.ex(e)).transpose()?.unwrap_or_default();
                    format!("if (!(({}) == ({}))) krt_panic(\"assert_eq! failed\");", a, b)
                } else {
                    let m = args.first().map(|e| self.ex(e)).transpose()?.unwrap_or_else(|| "\"panic\"".into());
                    format!("krt_panic({});", m)
                };
                self.pre.push(msg);
                Ok("((void)0)".into())
            }
            other => err(format!("macro `{other}!` is not implemented by the `c` backend")),
        }
    }

    // ---- types (inference over the subset the backend accepts) -----------------------

    fn ty(&self, e: &Expr) -> R<Ty> {
        Ok(match e {
            Expr::Unit => Ty::Unit,
            Expr::Int(_) => Ty::I64,
            Expr::Float(_) => Ty::F64,
            Expr::Str(_) => Ty::Str,
            Expr::Bool(_) => Ty::Bool,
            Expr::Path(p) => {
                if p.len() == 1 {
                    if let Some((t, _)) = self.lookup(&p[0]) {
                        return Ok(t);
                    }
                    if let Some((t, _)) = self.consts.get(&p[0]) {
                        return Ok(t.clone());
                    }
                }
                return err(format!("cannot infer the type of `{}`", p.join("::")));
            }
            Expr::Call(callee, args) => match &**callee {
                Expr::Path(p) if p.len() == 1 => match self.fns.get(&p[0]) {
                    Some(t) => t.clone(),
                    None => match p[0].as_str() {
                        "len" => Ty::I64,
                        "abs" => args.first().map(|a| self.ty(a)).transpose()?.unwrap_or(Ty::I64),
                        "min" | "max" => args.first().map(|a| self.ty(a)).transpose()?.unwrap_or(Ty::I64),
                        "sqrt" | "sin" | "cos" | "tan" | "atan2" | "floor" | "ceil" | "round" | "pow" => Ty::F64,
                        "now_ms" => Ty::I64,
                        "rand" => Ty::I64,
                        "sleep_ms" => Ty::Unit,
                        "read_file" => Ty::Str,
                        "read_bytes" => Ty::Bytes,
                        "write_file" => Ty::I64,
                        "bytes" => Ty::Bytes,
                        "set_byte" => Ty::Unit,
                        "write_bytes" => Ty::I64,
                        // `exit` answers `i64` so it composes: `return exit(65);` typechecks in a
                        // function that returns a number, and nothing after it runs.
                        "exit" => Ty::I64,
                        "read_stdin" => Ty::Str,
                        "byte_at" => Ty::I64,
                        "substr" => Ty::Str,
                        "arg" => Ty::Str,
                        "cores" => Ty::I64,
                        "gpu_device" => Ty::Str,
                        "par_run" | "gpu_run" => Ty::I64,
                        "args" => Ty::Arr(Box::new(Ty::Str)),
                        "zeros" => Ty::Arr(Box::new(Ty::I64)),
                        other => return err(format!("cannot infer the type of `{other}()`")),
                    },
                },
                Expr::Path(p) if p.len() == 2 => {
                    let key = format!("{}::{}", p[0], p[1]);
                    match self.assoc.get(&key) {
                        Some(t) => t.clone(),
                        None => return err(format!("cannot infer the type of `{key}()`")),
                    }
                }
                _ => return err("cannot infer the type of this call"),
            },
            Expr::Method(recv, name, _) => {
                let rt = self.ty(recv)?;
                match &rt {
                    Ty::Struct(t) => match self.methods.get(&format!("{}::{}", t, name)) {
                        Some(x) => x.clone(),
                        None => return err(format!("cannot infer the type of `{t}::{name}`")),
                    },
                    // A method on a borrow is the method of the borrowed type: `&Vec3` has
                    // `Vec3`'s methods, which is what makes `12 § 8.13`'s `->` usable at all.
                    Ty::Ref(inner) => match &**inner {
                        Ty::Struct(t) => match self.methods.get(&format!("{}::{}", t, name)) {
                            Some(x) => x.clone(),
                            None => return err(format!("cannot infer the type of `{t}::{name}`")),
                        },
                        other => {
                            return err(format!(
                                "cannot infer the type of `{}::{name}`",
                                other.c()
                            ))
                        }
                    },
                    Ty::Str => match name.as_str() {
                        "len" => Ty::I64,
                        "to_string" | "to_upper" | "to_lower" | "trim" | "repeat" => Ty::Str,
                        "contains" | "starts_with" | "ends_with" => Ty::Bool,
                        "parse" => Ty::I64,
                        "split" => Ty::Arr(Box::new(Ty::Str)),
                        _ => return err(format!("cannot infer the type of `str::{name}`")),
                    },
                    Ty::Arr(_) => match name.as_str() {
                        "join" => Ty::Str,
                        "len" => Ty::I64,
                        "push" => Ty::Unit,
                        _ => return err(format!("cannot infer the type of `[..]::{name}`")),
                    },
                    Ty::I64 => match name.as_str() {
                        "to_string" => Ty::Str,
                        "abs" => Ty::I64,
                        _ => return err(format!("cannot infer the type of `i64::{name}`")),
                    },
                    Ty::F64 => match name.as_str() {
                        "to_string" | "to_fixed" => Ty::Str,
                        "abs" | "floor" => Ty::F64,
                        _ => return err(format!("cannot infer the type of `f64::{name}`")),
                    },
                    Ty::Bool => Ty::Str,
                    Ty::Unit => return err("cannot infer the type of a method on `()`"),
                    // A `bytes` is not a `str` and gains no string methods by accident: `len` is
                    // the only one it shares, and the engine answers it from the count in front
                    // of the data (`docs/01 § 19`).
                    Ty::Bytes => match name.as_str() {
                        "len" => Ty::I64,
                        _ => return err(format!("cannot infer the type of `bytes::{name}`")),
                    },
                }
            }
            Expr::Field(b, f) => {
                // A field of a borrow is a field of the borrowed place: `&Req` has `Req`'s fields.
                let base = match self.ty(b)? {
                    Ty::Ref(inner) => *inner,
                    t => t,
                };
                match base {
                    Ty::Struct(t) => match self.fields.get(&(t.clone(), f.clone())) {
                        Some(x) => x.clone(),
                        None => return err(format!("`{t}` has no field `{f}`")),
                    },
                    other => return err(format!("cannot take field `{f}` of `{}`", other.c())),
                }
            }
            Expr::Unary(op, x) => {
                if op == "!" {
                    Ty::Bool
                } else if op == "&" {
                    // `&mut v` on a `&T` is that same `&T`: the emitter does not add a level, and
                    // the type must not either, or `12 § 8.7`'s `a[i]` proof would be made about a
                    // pointer to a pointer.
                    match self.ty(x)? {
                        r @ Ty::Ref(_) => r,
                        t => Ty::Ref(Box::new(t)),
                    }
                } else {
                    self.ty(x)?
                }
            }
            Expr::Binary(op, a, b) => match op.as_str() {
                "&&" | "||" | "==" | "!=" | "<" | ">" | "<=" | ">=" => Ty::Bool,
                "+" => {
                    let (ta, tb) = (self.ty(a)?, self.ty(b)?);
                    if ta == Ty::Str || tb == Ty::Str {
                        Ty::Str
                    } else if ta == Ty::F64 || tb == Ty::F64 {
                        Ty::F64
                    } else {
                        Ty::I64
                    }
                }
                _ => {
                    let (ta, tb) = (self.ty(a)?, self.ty(b)?);
                    if ta == Ty::F64 || tb == Ty::F64 {
                        Ty::F64
                    } else {
                        Ty::I64
                    }
                }
            },
            Expr::StructLit(n, _) => Ty::Struct(n.clone()),
            Expr::Array(items) => {
                if items.is_empty() {
                    Ty::Arr(Box::new(Ty::I64))
                } else {
                    Ty::Arr(Box::new(self.ty(&items[0])?))
                }
            }
            Expr::Cast(_, t) => self.ty_text(t)?,
            Expr::Index(b, _) => match self.ty(b)? {
                Ty::Arr(t) => *t,
                _ => return err("cannot index a value that is not an array (`12 § 8.7`)"),
            },
            Expr::If(_, th, _) => self.tail_ty(th)?.unwrap_or(Ty::Unit),
            Expr::Macro(name, _) => {
                let short = name.rsplit("::").next().unwrap_or(name);
                if short == "format" {
                    Ty::Str
                } else {
                    Ty::Unit
                }
            }
            Expr::Closure(..) => return err("closures are not implemented by the `c` backend"),
            Expr::Range(..) => return err("cannot infer the type of this expression"),
        })
    }

    fn tail_ty(&self, b: &Block) -> R<Option<Ty>> {
        match b.stmts.last() {
            Some(Stmt::Expr(e, false)) => Ok(Some(self.ty(e)?)),
            Some(Stmt::If(_, th, _)) => self.tail_ty(th),
            Some(Stmt::Block(b)) => self.tail_ty(b),
            Some(Stmt::Match(_, arms)) => {
                for (_, body) in arms {
                    if let Some(t) = self.tail_ty(body)? {
                        return Ok(Some(t));
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

fn print_call_io(ty: Ty, val: &str, width: i64, align: i64, prec: i64, buf: Option<&str>, stream: &str) -> String {
    match (ty.clone(), buf) {
        (Ty::I64, Some(b)) => format!("krt_buf_i64(&{}, {}, {}, {});", b, val, width, align),
        (Ty::F64, Some(b)) => format!("krt_buf_f64(&{}, {}, {}, {}, {});", b, val, width, align, prec),
        (_, Some(b)) => format!("krt_buf_pad(&{}, {}, {}, {});", b, str_of(&ty, val), width, align),
        (Ty::I64, None) if stream == "stderr" => format!("krt_put_i64_f({}, {}, {}, stderr);", val, width, align),
        (Ty::F64, None) if stream == "stderr" => format!("krt_put_f64_f({}, {}, {}, {}, stderr);", val, width, align, prec),
        (_, None) if stream == "stderr" => format!("krt_put_s_f({}, {}, {}, stderr);", str_of(&ty, val), width, align),
        (Ty::I64, None) => format!("krt_put_i64({}, {}, {});", val, width, align),
        (Ty::F64, None) => format!("krt_put_f64({}, {}, {}, {});", val, width, align, prec),
        (_, None) => format!("krt_put_s({}, {}, {});", str_of(&ty, val), width, align),
    }
}

fn str_of(ty: &Ty, val: &str) -> String {
    match ty {
        Ty::Bool => format!("krt_bool_str({})", val),
        _ => val.to_string(),
    }
}

fn describe(e: &Expr) -> String {
    match e {
        Expr::Closure(..) => "a closure".into(),
        Expr::Array(_) => "an array".into(),
        Expr::Index(..) => "an index expression".into(),
        Expr::Range(..) => "a range".into(),
        Expr::Macro(n, _) => format!("`{n}!`"),
        _ => "this expression".into(),
    }
}

/// The runtime preamble of every `c` output, as a standalone header (`karat build
/// --emit-runtime`). One text, two consumers: the backend prepends it to every translation unit it
/// emits, and a program that emits C itself (the compiler in `bootstrap/karatc`) `#include`s it.
/// That is what makes "the two backends share one runtime" a fact a gate can check rather than a
/// claim in prose (`12 § 7.3`).
pub fn runtime_header() -> String {
    let mut s = String::new();
    s.push_str("/* krt_runtime.h — generated by `karat build --emit-runtime`; do not edit. */\n");
    s.push_str("#ifndef KRT_RUNTIME_H\n#define KRT_RUNTIME_H\n");
    s.push_str(RUNTIME);
    s.push_str("\n#endif /* KRT_RUNTIME_H */\n");
    s
}

const RUNTIME: &str = r#"
/* ---- runtime: stdio, checked integers, strings, padding. no dependencies. ---- */
#define _POSIX_C_SOURCE 200809L
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <time.h>
#if defined(_WIN32)
#include <fcntl.h>
#include <io.h>
#endif

typedef const char* krt_str;
/* A byte buffer: `[int64_t count][bytes...]`, the pointer aimed at the count. `docs/01 § 19`. */
typedef void* krt_bytes;

static void krt_fatal(const char* msg) {
    fflush(stdout);
    fprintf(stderr, "error: runtime: %s\n", msg);
    exit(1);
}

static void krt_panic(const char* msg) {
    fflush(stdout);
    fprintf(stderr, "error: runtime: panic: %s\n", msg ? msg : "");
    exit(1);
}

static void krt_missing_return(const char* f) {
    fflush(stdout);
    fprintf(stderr, "error: runtime: `%s` reached its end without a value\n", f);
    exit(1);
}

static int64_t krt_add(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_add_overflow(a, b, &r)) krt_fatal("integer overflow in `+`");
    return r;
}
static int64_t krt_sub(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_sub_overflow(a, b, &r)) krt_fatal("integer overflow in `-`");
    return r;
}
static int64_t krt_mul(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_mul_overflow(a, b, &r)) krt_fatal("integer overflow in `*`");
    return r;
}
static int64_t krt_div(int64_t a, int64_t b) {
    if (b == 0) krt_fatal("division by zero");
    /* `MIN / -1` is the one quotient `i64` cannot hold. gcc turns a division by -1 into a
       negation, so without this test it wraps silently instead of trapping. */
    if (b == -1 && a == INT64_MIN) krt_fatal("integer overflow in `/`");
    return a / b;
}
static int64_t krt_rem(int64_t a, int64_t b) {
    if (b == 0) krt_fatal("division by zero");
    if (b == -1 && a == INT64_MIN) krt_fatal("integer overflow in `%`");
    return a % b;
}
static int64_t krt_abs(int64_t a) { return a < 0 ? (int64_t)(0 - (uint64_t)a) : a; }

/* ---- accelerator: every core, and an OpenCL device when the box has one ----
   `par_run(lo, hi, chunks, work)` splits a range into `chunks` pieces, runs `work` on each
   and sums the results. The split is the interpreter's split, expression for expression, so
   the two runtimes agree on the *decomposition* and not only on the answer. Everything below
   is one runtime's opinion of the hardware; the language above it never sees a device. */

#ifdef _WIN32
#include <windows.h>
#else
#include <pthread.h>
#include <unistd.h>
#endif

static char* krt_alloc(size_t n);   /* defined below, with the string helpers */

static int64_t krt_cores(void) {
#ifdef _WIN32
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    return si.dwNumberOfProcessors > 0 ? (int64_t)si.dwNumberOfProcessors : 1;
#else
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    return n > 0 ? (int64_t)n : 1;
#endif
}

/* Part `i` of `n` over [lo, hi): 128-bit in the middle so a span near 2^63 times `n` cannot
   wrap before the division. Truncating division on both sides, so the split is identical in
   the interpreter (`12 § 9`). */
static void krt_chunk(int64_t lo, int64_t hi, int64_t n, int64_t i, int64_t* a, int64_t* b) {
#if defined(__SIZEOF_INT128__)
    __int128 span = (__int128)hi - (__int128)lo;
    *a = (int64_t)((__int128)lo + span * (__int128)i / (__int128)n);
    *b = (int64_t)((__int128)lo + span * (__int128)(i + 1) / (__int128)n);
#else
    long double span = (long double)hi - (long double)lo;
    *a = (int64_t)((long double)lo + span * (long double)i / (long double)n);
    *b = (int64_t)((long double)lo + span * (long double)(i + 1) / (long double)n);
#endif
}

typedef int64_t (*krt_work_fn)(int64_t, int64_t);

typedef struct {
    int64_t lo, hi, n, first, last;
    krt_work_fn fn;
    uint64_t sum;   /* unsigned on purpose: the total wraps like `i64` instead of being UB */
} krt_par_job;

static void krt_par_body(krt_par_job* j) {
    uint64_t acc = 0;
    for (int64_t i = j->first; i < j->last; i++) {
        int64_t a, b;
        krt_chunk(j->lo, j->hi, j->n, i, &a, &b);
        acc += (uint64_t)j->fn(a, b);
    }
    j->sum = acc;
}

#ifdef _WIN32
static DWORD WINAPI krt_par_thread(LPVOID p) { krt_par_body((krt_par_job*)p); return 0; }
#else
static void* krt_par_thread(void* p) { krt_par_body((krt_par_job*)p); return NULL; }
#endif

/* One contiguous slice of chunks per thread: no atomics, no work stealing, and the same
   arithmetic whoever runs it. `chunks` is the caller's, so a program that wants fine-grained
   balance asks for more chunks than threads. */
static int64_t krt_par_run(int64_t lo, int64_t hi, int64_t n, krt_work_fn fn) {
    if (n <= 0) return 0;
    /* The thread count is the host's, and the arrays are the host's size too: a fixed pool of 64
       would be a quota compiled into the product (`AGENTS.md` rule 10), invisible on this box and
       wrong on a 128-core one. The only hard limit is arithmetic: `n * 16` bytes of bounds. */
    if ((uint64_t)n > (uint64_t)SIZE_MAX / 16) krt_fatal("`par_run` chunk count does not fit in memory");
    int64_t t = krt_cores();
    if (t > n) t = n;
    if (t <= 1) {
        krt_par_job j = { lo, hi, n, 0, n, fn, 0 };
        krt_par_body(&j);
        return (int64_t)j.sum;
    }
    krt_par_job* jobs = (krt_par_job*)krt_alloc((size_t)t * sizeof(krt_par_job));
#ifdef _WIN32
    HANDLE* th = (HANDLE*)krt_alloc((size_t)t * sizeof(HANDLE));
#else
    pthread_t* th = (pthread_t*)krt_alloc((size_t)t * sizeof(pthread_t));
#endif
    /* Chunk indices split `n` across `t` threads without `n * k`: with `n` near 2^60 the obvious
       `n * (k + 1) / t` overflows before it divides. `base` and `rem` are both at most `n`. */
    int64_t base = n / t, rem = n % t;
    for (int64_t k = 0; k < t; k++) {
        jobs[k].lo = lo; jobs[k].hi = hi; jobs[k].n = n; jobs[k].sum = 0; jobs[k].fn = fn;
        jobs[k].first = k * base + (k < rem ? k : rem);
        jobs[k].last = jobs[k].first + base + (k < rem ? 1 : 0);
        th[k] = 0;
    }
    for (int64_t k = 1; k < t; k++) {
#ifdef _WIN32
        th[k] = CreateThread(NULL, 0, krt_par_thread, &jobs[k], 0, NULL);
#else
        if (pthread_create(&th[k], NULL, krt_par_thread, &jobs[k]) != 0) th[k] = 0;
#endif
        /* A thread the OS refused is this thread's work, not a dropped slice: skipping it would
           return a sum of fewer chunks and call that the answer. */
        if (!th[k]) krt_par_body(&jobs[k]);
    }
    krt_par_body(&jobs[0]);
    for (int64_t k = 1; k < t; k++) {
#ifdef _WIN32
        if (th[k]) { WaitForSingleObject(th[k], INFINITE); CloseHandle(th[k]); }
#else
        if (th[k]) pthread_join(th[k], NULL);
#endif
    }
    uint64_t total = 0;
    for (int64_t k = 0; k < t; k++) total += jobs[k].sum;
    free(jobs);
    free(th);
    return (int64_t)total;
}

/* ---- the OpenCL device, when there is one ----
   Loaded at run time, so an executable built here still starts on a machine with no driver.
   Every failure path falls back to `krt_par_run`: a GPU is an accelerator, not a requirement. */

typedef int32_t krt_cl_int;
typedef uint32_t krt_cl_uint;
typedef uint64_t krt_cl_bitf;

static void* krt_ocl_sym(void* lib, const char* name) {
#ifdef _WIN32
    return (void*)(uintptr_t)GetProcAddress((HMODULE)lib, name);
#else
    (void)lib; (void)name; return NULL;
#endif
}

static void* krt_ocl_lib(void) {
#ifdef _WIN32
    static void* lib = NULL;
    static int tried = 0;
    if (!tried) {
        tried = 1;
        lib = (void*)LoadLibraryA("OpenCL.dll");
    }
    return lib;
#else
    return NULL;
#endif
}

#define CAR_CL_TRIES 16
static void* krt_cl_fn[CAR_CL_TRIES];
enum {
    CAR_CL_GET_PLATFORMS, CAR_CL_GET_DEVICES, CAR_CL_GET_DEVICE_INFO, CAR_CL_GET_PLATFORM_INFO,
    CAR_CL_CREATE_CONTEXT, CAR_CL_CREATE_QUEUE, CAR_CL_CREATE_PROGRAM, CAR_CL_BUILD_PROGRAM,
    CAR_CL_GET_PROGRAM_INFO, CAR_CL_CREATE_KERNEL, CAR_CL_CREATE_BUFFER, CAR_CL_SET_ARG,
    CAR_CL_ENQUEUE, CAR_CL_FINISH, CAR_CL_READ_BUFFER, CAR_CL_RELEASE
};
static int krt_cl_ready = 0;

static int krt_cl_load(void) {
    if (krt_cl_ready) return krt_cl_ready > 0;
    krt_cl_ready = -1;
    void* lib = krt_ocl_lib();
    if (!lib) return 0;
    krt_cl_fn[CAR_CL_GET_PLATFORMS] = krt_ocl_sym(lib, "clGetPlatformIDs");
    krt_cl_fn[CAR_CL_GET_DEVICES] = krt_ocl_sym(lib, "clGetDeviceIDs");
    krt_cl_fn[CAR_CL_GET_DEVICE_INFO] = krt_ocl_sym(lib, "clGetDeviceInfo");
    krt_cl_fn[CAR_CL_GET_PLATFORM_INFO] = krt_ocl_sym(lib, "clGetPlatformInfo");
    krt_cl_fn[CAR_CL_CREATE_CONTEXT] = krt_ocl_sym(lib, "clCreateContext");
    krt_cl_fn[CAR_CL_CREATE_QUEUE] = krt_ocl_sym(lib, "clCreateCommandQueue");
    krt_cl_fn[CAR_CL_CREATE_PROGRAM] = krt_ocl_sym(lib, "clCreateProgramWithSource");
    krt_cl_fn[CAR_CL_BUILD_PROGRAM] = krt_ocl_sym(lib, "clBuildProgram");
    krt_cl_fn[CAR_CL_GET_PROGRAM_INFO] = krt_ocl_sym(lib, "clGetProgramBuildInfo");
    krt_cl_fn[CAR_CL_CREATE_KERNEL] = krt_ocl_sym(lib, "clCreateKernel");
    krt_cl_fn[CAR_CL_CREATE_BUFFER] = krt_ocl_sym(lib, "clCreateBuffer");
    krt_cl_fn[CAR_CL_SET_ARG] = krt_ocl_sym(lib, "clSetKernelArg");
    krt_cl_fn[CAR_CL_ENQUEUE] = krt_ocl_sym(lib, "clEnqueueNDRangeKernel");
    krt_cl_fn[CAR_CL_FINISH] = krt_ocl_sym(lib, "clFinish");
    krt_cl_fn[CAR_CL_READ_BUFFER] = krt_ocl_sym(lib, "clEnqueueReadBuffer");
    krt_cl_fn[CAR_CL_RELEASE] = krt_ocl_sym(lib, "clReleaseMemObject");
    for (int i = 0; i < CAR_CL_TRIES; i++) if (!krt_cl_fn[i]) return 0;
    krt_cl_ready = 1;
    return 1;
}

typedef krt_cl_int (*krt_f_get_platforms)(krt_cl_uint, void**, krt_cl_uint*);
typedef krt_cl_int (*krt_f_get_devices)(void*, krt_cl_bitf, krt_cl_uint, void**, krt_cl_uint*);
typedef krt_cl_int (*krt_f_device_info)(void*, krt_cl_uint, size_t, void*, size_t*);
typedef void* (*krt_f_create_context)(const void*, krt_cl_uint, const void**, void*, void*, krt_cl_int*);
typedef void* (*krt_f_create_queue)(void*, void*, krt_cl_bitf, krt_cl_int*);
typedef void* (*krt_f_create_program)(void*, krt_cl_uint, const char**, const size_t*, krt_cl_int*);
typedef krt_cl_int (*krt_f_build_program)(void*, krt_cl_uint, const void**, const char*, void*, void*);
typedef krt_cl_int (*krt_f_program_info)(void*, void*, krt_cl_uint, size_t, void*, size_t*);
typedef void* (*krt_f_create_kernel)(void*, const char*, krt_cl_int*);
typedef void* (*krt_f_create_buffer)(void*, krt_cl_bitf, size_t, void*, krt_cl_int*);
typedef krt_cl_int (*krt_f_set_arg)(void*, krt_cl_uint, size_t, const void*);
typedef krt_cl_int (*krt_f_enqueue)(void*, void*, krt_cl_uint, const size_t*, const size_t*, const size_t*, krt_cl_uint, const void*, const void*);
typedef krt_cl_int (*krt_f_finish)(void*);
typedef krt_cl_int (*krt_f_read)(void*, void*, krt_cl_uint, size_t, size_t, void*, krt_cl_uint, const void*, void*);
typedef krt_cl_int (*krt_f_release)(void*);

typedef struct {
    void* dev;
    void* ctx;
    void* queue;
    void* program;
    void* kernel;
    const char* src;      /* the program is rebuilt only when the kernel source changes */
    char name[128];
    int state;            /* 0 = not looked at, 1 = ready, -1 = no device / build failed */
} krt_ocl_state;

static krt_ocl_state krt_ocl = { 0, 0, 0, 0, 0, NULL, "", 0 };

#define CAR_CL_DEVICE_TYPE_CPU         (1u << 1)
#define CAR_CL_DEVICE_TYPE_GPU         (1u << 2)
#define CAR_CL_DEVICE_TYPE_ACCELERATOR (1u << 3)
#define CAR_CL_DEVICE_NAME             0x102B
#define CAR_CL_MAX_WORK_ITEM_SIZES     0x1004
#define CAR_CL_BUILD_LOG               0x1183
#define CAR_CL_PROGRAM_BUILD_LOG       0x1183
#define CAR_CL_MEM_READ_ONLY           (1u << 2)
#define CAR_CL_MEM_WRITE_ONLY          (1u << 1)
#define CAR_CL_MEM_COPY_HOST_PTR       (1u << 5)
#define CAR_CL_TRUE                    1

/* GPU first, then an accelerator (an NPU shows up here when a driver exposes it through
   OpenCL), then a CPU device. Never a guess: whichever answers is named by `gpu_device()`. */
static void* krt_ocl_pick_device(void) {
    krt_f_get_platforms gp = (krt_f_get_platforms)krt_cl_fn[CAR_CL_GET_PLATFORMS];
    krt_f_get_devices gd = (krt_f_get_devices)krt_cl_fn[CAR_CL_GET_DEVICES];
    const krt_cl_bitf kinds[3] = { CAR_CL_DEVICE_TYPE_GPU, CAR_CL_DEVICE_TYPE_ACCELERATOR, CAR_CL_DEVICE_TYPE_CPU };
    void* plats[8];
    krt_cl_uint np = 0;
    if (gp(8, plats, &np) != 0 || np == 0) return NULL;
    for (int k = 0; k < 3; k++) {
        for (krt_cl_uint p = 0; p < np && p < 8; p++) {
            void* dev = NULL;
            krt_cl_uint nd = 0;
            if (gd(plats[p], kinds[k], 1, &dev, &nd) == 0 && nd > 0 && dev) return dev;
        }
    }
    return NULL;
}

/* When a device build is rejected, say why: `KARAT_OCL_LOG=1` prints the compiler's own
   message. Silent fallback to the CPU is the right *behaviour* (the device is an accelerator,
   not a prerequisite) and the wrong *diagnosis*, so the log is opt-in and always available. */
static void krt_ocl_blog(void* program) {
    if (!getenv("KARAT_OCL_LOG")) return;
    krt_f_program_info pi = (krt_f_program_info)krt_cl_fn[CAR_CL_GET_PROGRAM_INFO];
    char buf[8192];
    size_t got = 0;
    if (!pi || pi(program, krt_ocl.dev, CAR_CL_BUILD_LOG, sizeof buf, buf, &got) != 0 || !got) {
        fprintf(stderr, "opencl: build failed, no log\n");
        return;
    }
    fprintf(stderr, "opencl: build log\n%.*s\n", (int)got, buf);
}

static int krt_ocl_start(const char* src) {    if (!krt_cl_load()) return 0;
    if (krt_ocl.state == 1 && krt_ocl.src == src) return 1;
    if (krt_ocl.state == 1) {
        /* A different kernel source: tear the program down and build the new one. */
        krt_ocl.kernel = NULL;
        krt_ocl.program = NULL;
    }
    if (krt_ocl.state == -1 && krt_ocl.src == src) return 0;
    krt_ocl.src = src;
    if (!krt_ocl.dev) {
        krt_ocl.dev = krt_ocl_pick_device();
        if (!krt_ocl.dev) { krt_ocl.state = -1; return 0; }
        krt_f_device_info di = (krt_f_device_info)krt_cl_fn[CAR_CL_GET_DEVICE_INFO];
        krt_ocl.name[0] = 0;
        if (di) di(krt_ocl.dev, CAR_CL_DEVICE_NAME, sizeof krt_ocl.name, krt_ocl.name, NULL);
        if (!krt_ocl.name[0]) snprintf(krt_ocl.name, sizeof krt_ocl.name, "unknown OpenCL device");
    }
    krt_cl_int e = 0;
    if (!krt_ocl.ctx) {
        krt_f_create_context cc = (krt_f_create_context)krt_cl_fn[CAR_CL_CREATE_CONTEXT];
        const void* devs[1] = { krt_ocl.dev };
        krt_ocl.ctx = cc ? cc(NULL, 1, devs, NULL, NULL, &e) : NULL;
        if (!krt_ocl.ctx || e != 0) { krt_ocl.state = -1; return 0; }
    }
    if (!krt_ocl.queue) {
        krt_f_create_queue cq = (krt_f_create_queue)krt_cl_fn[CAR_CL_CREATE_QUEUE];
        krt_ocl.queue = cq ? cq(krt_ocl.ctx, krt_ocl.dev, 0, &e) : NULL;
        if (!krt_ocl.queue || e != 0) { krt_ocl.state = -1; return 0; }
    }
    if (!krt_ocl.program) {
        krt_f_create_program cp = (krt_f_create_program)krt_cl_fn[CAR_CL_CREATE_PROGRAM];
        krt_f_build_program bp = (krt_f_build_program)krt_cl_fn[CAR_CL_BUILD_PROGRAM];
        const char* srcs[1] = { src };
        krt_ocl.program = cp ? cp(krt_ocl.ctx, 1, srcs, NULL, &e) : NULL;
        if (!krt_ocl.program || e != 0) { krt_ocl.state = -1; return 0; }
        const void* devs[1] = { krt_ocl.dev };
        if (bp && bp(krt_ocl.program, 1, devs, "", NULL, NULL) != 0) {
            krt_ocl_blog(krt_ocl.program);
            krt_ocl.program = NULL;
            krt_ocl.state = -1;
            return 0;
        }
    }
    if (!krt_ocl.kernel) {
        krt_f_create_kernel ck = (krt_f_create_kernel)krt_cl_fn[CAR_CL_CREATE_KERNEL];
        krt_ocl.kernel = ck ? ck(krt_ocl.program, "krt_kernel", &e) : NULL;
        if (!krt_ocl.kernel || e != 0) { krt_ocl.state = -1; return 0; }
    }
    krt_ocl.state = 1;
    return 1;
}

static krt_str krt_gpu_device(void) {
    if (krt_ocl.state == 1) return krt_ocl.name;
    if (!krt_cl_load()) return "none (no OpenCL runtime)";
    void* dev = krt_ocl_pick_device();
    if (!dev) return "none (no OpenCL device)";
    char buf[128];
    krt_f_device_info di = (krt_f_device_info)krt_cl_fn[CAR_CL_GET_DEVICE_INFO];
    buf[0] = 0;
    if (di) di(dev, CAR_CL_DEVICE_NAME, sizeof buf, buf, NULL);
    snprintf(krt_ocl.name, sizeof krt_ocl.name, "%s", buf[0] ? buf : "unknown OpenCL device");
    krt_ocl.dev = dev;
    return krt_ocl.name;
}

/* `par_run`'s contract on the device: chunk `g` of `n` is computed by work-item `g`. The
   bounds are computed on the host with the same 128-bit expression, so the device sees exactly
   the decomposition the CPU would have used. `base` carries the first chunk index of the
   launch, so a chunk count larger than the device's work-item limit is sent in several
   launches instead of being refused. */
static int64_t krt_gpu_run(int64_t lo, int64_t hi, int64_t n, const char* src, krt_work_fn fn) {
    if (n <= 0) return 0;
    /* No arbitrary ceiling: the chunk count costs 16 bytes of bounds and 8 bytes of output each,
       so the only limit is whether that allocation is expressible. */
    if ((uint64_t)n > (uint64_t)SIZE_MAX / 16) return krt_par_run(lo, hi, n, fn);
    if (!krt_ocl_start(src)) return krt_par_run(lo, hi, n, fn);

    int64_t* bounds = (int64_t*)krt_alloc((size_t)(16 * n));
    for (int64_t i = 0; i < n; i++) krt_chunk(lo, hi, n, i, &bounds[2 * i], &bounds[2 * i + 1]);
    int64_t* out = (int64_t*)krt_alloc((size_t)(8 * n));

    krt_f_create_buffer cb = (krt_f_create_buffer)krt_cl_fn[CAR_CL_CREATE_BUFFER];
    krt_f_set_arg sa = (krt_f_set_arg)krt_cl_fn[CAR_CL_SET_ARG];
    krt_f_enqueue en = (krt_f_enqueue)krt_cl_fn[CAR_CL_ENQUEUE];
    krt_f_finish fi = (krt_f_finish)krt_cl_fn[CAR_CL_FINISH];
    krt_f_read rd = (krt_f_read)krt_cl_fn[CAR_CL_READ_BUFFER];
    krt_f_release rl = (krt_f_release)krt_cl_fn[CAR_CL_RELEASE];
    if (!cb || !sa || !en || !fi || !rd) { free(bounds); free(out); return krt_par_run(lo, hi, n, fn); }

    krt_cl_int e = 0;
    void* b_in = cb(krt_ocl.ctx, CAR_CL_MEM_READ_ONLY | CAR_CL_MEM_COPY_HOST_PTR, (size_t)(16 * n), bounds, &e);
    void* b_out = cb(krt_ocl.ctx, CAR_CL_MEM_WRITE_ONLY, (size_t)(8 * n), NULL, &e);
    if (!b_in || !b_out) {
        if (b_in && rl) rl(b_in);
        if (b_out && rl) rl(b_out);
        free(bounds); free(out);
        return krt_par_run(lo, hi, n, fn);
    }
    if (sa(krt_ocl.kernel, 0, sizeof b_in, &b_in) != 0 || sa(krt_ocl.kernel, 1, sizeof b_out, &b_out) != 0) {
        if (rl) { rl(b_in); rl(b_out); }
        free(bounds); free(out);
        return krt_par_run(lo, hi, n, fn);
    }
    if (sa(krt_ocl.kernel, 2, sizeof n, &n) != 0) {
        if (rl) { rl(b_in); rl(b_out); }
        free(bounds); free(out);
        return krt_par_run(lo, hi, n, fn);
    }

    /* One work-item per chunk, and if the device refuses that many, one work-item per grid slot
       that walks the rest by stride. The pre-computed bounds mean either grid computes the same
       chunks; only the width differs. */
    size_t global = (size_t)n;
    if (en(krt_ocl.queue, krt_ocl.kernel, 1, NULL, &global, NULL, 0, NULL, NULL) != 0) {
        krt_f_device_info di = (krt_f_device_info)krt_cl_fn[CAR_CL_GET_DEVICE_INFO];
        size_t dims[3] = {0, 0, 0};
        if (di && di(krt_ocl.dev, CAR_CL_MAX_WORK_ITEM_SIZES, sizeof dims, dims, NULL) == 0 && dims[0] > 0
            && (uint64_t)dims[0] < (uint64_t)global) {
            global = dims[0];
        }
        if (en(krt_ocl.queue, krt_ocl.kernel, 1, NULL, &global, NULL, 0, NULL, NULL) != 0) {
            if (rl) { rl(b_in); rl(b_out); }
            free(bounds); free(out);
            return krt_par_run(lo, hi, n, fn);
        }
    }
    fi(krt_ocl.queue);
    if (rd(krt_ocl.queue, b_out, CAR_CL_TRUE, 0, (size_t)(8 * n), out, 0, NULL, NULL) != 0) {
        if (rl) { rl(b_in); rl(b_out); }
        free(bounds); free(out);
        return krt_par_run(lo, hi, n, fn);
    }
    if (rl) { rl(b_in); rl(b_out); }
    uint64_t total = 0;
    for (int64_t i = 0; i < n; i++) total += (uint64_t)out[i];
    free(bounds);
    free(out);
    return (int64_t)total;
}

static int64_t krt_now_ms(void) {
    static int64_t base = -1;
    struct timespec ts;
    timespec_get(&ts, TIME_UTC);
    int64_t now = (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
    if (base < 0) base = now;
    return now - base;
}
// xorshift64*, seeded with the same constant as the evaluator, so `rand()` produces the same
// sequence in `karat run` and in the binary and a differential test can compare them (12 § 6).
static uint64_t krt_rng = 0x2545F4914F6CDD1DULL;
static int64_t krt_rand(void) {
    uint64_t x = krt_rng;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    krt_rng = x;
    return (int64_t)((x * 0x2545F4914F6CDD1DULL) >> 11);
}
static void krt_sleep_ms(int64_t ms) {
    if (ms <= 0) return;
    struct timespec ts;
    ts.tv_sec = (time_t)(ms / 1000);
    ts.tv_nsec = (long)((ms % 1000) * 1000000);
    nanosleep(&ts, 0);
}

static char* krt_alloc(size_t n) {
    char* p = (char*)malloc(n ? n : 1);
    if (!p) krt_fatal("out of memory");
    return p;
}

/* An array: `(ptr, len, capacity)`. The element type is static, so nothing is boxed; the third
   word is what `push` grows against, and an array that has never been pushed to is exact (`c == n`).
   A `push` may reallocate, which is why an array is a place rather than a value: `12 § 4.3`. */
typedef struct { const void* p; int64_t n; int64_t c; } krt_arr;

/* An array literal is a *fresh* buffer per evaluation. The compound literal the values are
   written in has automatic storage, so returning its address — `fn mk() -> [i64] { [1, 2, 3] }`
   — or storing it in a struct that outlives the frame would read a dead object. The copy is
   what makes `[1, 2, 3]` a value whose lifetime the language promises, and a returned array a
   real array rather than a dangling pointer (`12 § 4.3`). */
/* `zeros(n)`: `n` zeroed i64 words, allocated. The reason this exists is that a repeated
   array literal is a compound literal, i.e. a temporary on the *stack*; four tables of ten
   thousand words each overflow the default 1 MB Windows stack. A compiler's tables must not be
   a stack frame (`12 § 4.3`). */
static krt_arr krt_zeros(int64_t n) {
    krt_arr a;
    a.n = n;
    a.c = n;
    a.p = calloc((size_t)(n > 0 ? n : 1), sizeof(int64_t));
    if (!a.p) krt_fatal("out of memory in `zeros`");
    return a;
}

static krt_arr krt_arr_lit(const void* src, int64_t n, int64_t esz) {
    krt_arr a;
    void* p = malloc((size_t)(n > 0 ? n : 1) * (size_t)esz);
    if (!p) krt_fatal("out of memory");
    if (n > 0) memcpy(p, src, (size_t)n * (size_t)esz);
    a.p = p;
    a.n = n;
    a.c = n > 0 ? n : 0;
    return a;
}

/* `v.push(x)`: one element at the end, doubling the buffer when it is full. The doubling is why
   the capacity is in the struct rather than inferred: `n` pushes cost `n` copies, not `n²`, and a
   physics demo pushes tens of thousands of vectors into a trajectory (`12 § 8.17`). */
static void krt_arr_push(krt_arr* a, const void* src, int64_t esz) {
    if (a->n >= a->c) {
        int64_t cap = a->c > 0 ? a->c * 2 : 4;
        void* p = malloc((size_t)cap * (size_t)esz);
        if (!p) krt_fatal("out of memory in `push`");
        if (a->n > 0) memcpy(p, a->p, (size_t)a->n * (size_t)esz);
        free((void*)(uintptr_t)a->p);
        a->p = p;
        a->c = cap;
    }
    memcpy((char*)(uintptr_t)a->p + a->n * (int64_t)esz, src, (size_t)esz);
    a->n += 1;
}

/* A proof the C compiler cannot see is a proof that buys nothing. `krt_assume` hands one fact
   the analysis established to gcc/clang so that the optimiser inherits it instead of
   re-deriving it (`12 § 8.7`). It is an expression, so it can sit in a comma operator. */
#if defined(__GNUC__) || defined(__clang__)
#define krt_assume(c) ((c) ? (void)0 : (__builtin_unreachable(), (void)0))
#else
#define krt_assume(c) ((void)0)
#endif

/* `bytes`: a mutable buffer of `n` bytes, with the count in front of them. The layout is the one
   the direct backend uses for every object — `[i64 count][bytes]` — so `len` and `byte_at` mean
   the same thing in both engines and `write_bytes` can hand the same pointer to `fwrite` or to
   `WriteFile` without a copy (`docs/01 § 19`, `docs/12 § 8.11`). */
static krt_bytes krt_bytes_new(int64_t n) {
    int64_t* p;
    if (n < 0) n = 0;
    p = (int64_t*)krt_alloc((size_t)n + 16);
    p[0] = n;
    return (krt_bytes)p;
}

static int64_t krt_bytes_len(krt_bytes b) { return ((int64_t*)b)[0]; }

/* A file as bytes, with its real length. `read_file` answers a `krt_str`, which this engine
   measures with `strlen`, so a file containing a NUL comes back shorter than it is — that is
   the one thing a binary file always has. This returns the same `[i64 count][bytes]` object as
   `bytes(n)` and copies the file into it (`docs/01 § 19`). */
static krt_bytes krt_read_bytes(krt_str path) {
    FILE* f = fopen(path, "rb");
    long n;
    size_t got;
    krt_bytes b;
    if (!f) krt_fatal("cannot read the file named by `read_bytes`: open failed");
    if (fseek(f, 0, SEEK_END) != 0) krt_fatal("cannot seek in the file named by `read_bytes`");
    n = ftell(f);
    if (n < 0) krt_fatal("cannot measure the file named by `read_bytes`");
    rewind(f);
    b = krt_bytes_new((int64_t)n);
    got = n ? fread((unsigned char*)b + 8, 1, (size_t)n, f) : 0;
    fclose(f);
    ((int64_t*)b)[0] = (int64_t)got;
    return b;
}

/* The same `0` outside the buffer that `byte_at` gives for a string, for the same reason: a
   reader that is still looking for the end of the data must not have to check first. */
static int64_t krt_bytes_at(krt_bytes b, int64_t i) {
    if (i < 0 || i >= krt_bytes_len(b)) return 0;
    return (int64_t)((unsigned char*)b)[8 + i];
}

/* A store is the other half of the read, and it keeps the read's promise: the same message, the
   same exit status as `a[i]` (`12 § 8.7`). */
static void krt_set_byte(krt_bytes b, int64_t i, int64_t v) {
    int64_t n = krt_bytes_len(b);
    if (i < 0 || i >= n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)n);
        exit(70);
    }
    ((unsigned char*)b)[8 + i] = (unsigned char)(v & 255);
}

/* The first `n` bytes of the buffer, or 0 when the path cannot be written. The count is what the
   caller knows and the buffer does not: an image is usually shorter than the space reserved for
   it. */
static int64_t krt_write_bytes(krt_str path, krt_bytes b, int64_t n) {
    FILE* f = fopen(path, "wb");
    size_t put;
    int64_t have = krt_bytes_len(b);
    if (n < 0) n = 0;
    if (n > have) n = have;
    if (!f) return 0;
    put = n ? fwrite((unsigned char*)b + 8, 1, (size_t)n, f) : 0;
    if (fclose(f) != 0) return 0;
    return (int64_t)put;
}

/* The checked form of `a[i]`: one branch, and a message that names the two numbers. */
static int64_t krt_get_i64(krt_arr a, int64_t i) {
    if (i < 0 || i >= a.n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a.n);
        exit(70);
    }
    return ((const int64_t*)a.p)[i];
}

/* The checked form of `a[i]` for an element type that is not `i64`: same branch, same sentence,
   same status, and a stride the caller passes because the element knows its own size and the
   runtime does not (`12 § 8.7`). */
static const void* krt_at(krt_arr a, int64_t i, int64_t esz) {
    if (i < 0 || i >= a.n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a.n);
        exit(70);
    }
    return (const char*)a.p + i * esz;
}

static void* krt_at_mut(krt_arr a, int64_t i, int64_t esz) {
    if (i < 0 || i >= a.n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a.n);
        exit(70);
    }
    return (char*)(uintptr_t)a.p + i * esz;
}

/* The checked form of `a[i] = v`. Same branch, same code, same status as the read: a store is
   the other half of the same obligation, and a program that hits it should not have to learn a
   second diagnostic. */
static void krt_set_i64(krt_arr a, int64_t i, int64_t v) {
    if (i < 0 || i >= a.n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a.n);
        exit(70);
    }
    ((int64_t*)(uintptr_t)a.p)[i] = v;
}

/* The three builtins a compiler component written in Karat needs: read a file, index its
   bytes, and see the command line. All three fail loudly rather than return half a value. */
static krt_str krt_read_file(krt_str path) {
    FILE* f = fopen(path, "rb");
    if (!f) krt_fatal("cannot read the file named by `read_file`: open failed");
    if (fseek(f, 0, SEEK_END) != 0) krt_fatal("cannot seek in the file named by `read_file`");
    long n = ftell(f);
    if (n < 0) krt_fatal("cannot measure the file named by `read_file`");
    rewind(f);
    char* p = krt_alloc((size_t)n + 1);
    size_t got = fread(p, 1, (size_t)n, f);
    fclose(f);
    p[got] = 0;
    return p;
}

/* The other half of `read_file`, and what a compiler needs before its output stops being stdout:
   `write_file(path, text)` answers the byte count, or 0 when the path cannot be written — a
   compiler that cannot write a file reports it as a number, not as a trap (`12 § 8.11`). */
static int64_t krt_write_file(krt_str path, krt_str text) {
    FILE* f = fopen(path, "wb");
    if (!f) return 0;
    size_t n = strlen(text);
    size_t put = n ? fwrite(text, 1, n, f) : 0;
    if (fclose(f) != 0) return 0;
    return (int64_t)put;
}

/* The same bytes from the pipe instead of a path: what a compiler that is handed its source on
   stdin reads (`12 § 8.11`). One megabyte, the same bound the direct backend allocates, so the
   two engines truncate at the same place rather than one of them growing without end. */
static krt_str krt_read_stdin(void) {
#if defined(_WIN32)
    /* `fread` on `stdin` in text mode turns CRLF into LF, so a 524-byte source arrived as 523
       bytes and the two engines disagreed about `len`. The stream is switched to binary, which
       is what the direct backend's `ReadFile` path gives it. */
    _setmode(_fileno(stdin), _O_BINARY);
#endif
    size_t cap = (size_t)1 << 20;
    char* p = krt_alloc(cap + 1);
    size_t got = fread(p, 1, cap, stdin);
    p[got] = 0;
    return p;
}

static int64_t krt_byte_at(krt_str s, int64_t i) {
    if (!s || i < 0) return 0;
    size_t n = strlen(s);
    if ((size_t)i >= n) return 0;
    return (int64_t)(unsigned char)s[i];
}

/* `write_byte(b)`: one raw byte to stdout, the low eight bits of `b`. A `str` here is a C
   string of text, so this is the only door out for bytes that are not UTF-8 — an image, a
   compressed stream, a protocol hello. It pairs with `byte_at`, which reads one. The stream is
   binary, which `main` arranged: in text mode the CRT writes 0x0D before every 0x0A, so a
   program emitting a PE image emitted one with a stray byte before every newline in `.text`
   and every offset after it moved — the images `karat build bootstrap/karatn` produced were
   2,049 bytes where 2,048 were meant, and nothing said so (`12 § 8.11`). */
static void krt_binary_stdout(void) {
#if defined(_WIN32)
    static int done = 0;
    if (!done) {
        _setmode(_fileno(stdout), _O_BINARY);
        done = 1;
    }
#endif
}

static int64_t krt_write_byte(int64_t b) {
    fputc((int)(b & 255), stdout);
    return 0;
}

/* `exit(code)`: stop the process with this status. Both streams are flushed first, because the
   output a program produced before deciding to fail is usually the reason it decided; `exit`
   itself does not flush. The value is passed through unchanged and the platform keeps the low
   eight bits, in this engine and in the direct one: a status is a byte everywhere a build system
   reads it, and inventing a range here would be a third meaning nobody asked for. */
static int64_t krt_exit(int64_t code) {
    fflush(stdout);
    fflush(stderr);
    exit((int)code);
    return 0; /* not reached: xit does not return, and C wants a value */
}

/* `substr(s, from, to)`: byte offsets, clamped, so a lexer can name a token it found. Splitting
   a UTF-8 sequence yields the bytes as they are; the language has no `char` for it to break. */
static char* krt_substr(krt_str s, int64_t from, int64_t to) {
    if (!s) return "";
    size_t n = strlen(s);
    if (from < 0) from = 0;
    if ((size_t)from > n) from = (int64_t)n;
    if (to < from) to = from;
    if ((size_t)to > n) to = (int64_t)n;
    size_t m = (size_t)(to - from);
    char* p = krt_alloc(m + 1);
    memcpy(p, s + from, m);
    p[m] = 0;
    return p;
}

/* `s.split(sep)`: the parts, in order, with the separator's text dropped — the shape an HTTP
   parser needs and the shape `run` has. It follows Rust's `str::split` to the letter, including
   the two cases nothing else would agree on: a string that ends with the separator has an empty
   last part, and an empty separator yields an empty part, one part per byte, and an empty part —
   `len + 2` of them. Two engines that disagree about how many words a header has disagree about
   the header (`12 § 8.17`). */
static krt_arr krt_str_split(krt_str s, krt_str sep) {
    int64_t sl = s ? (int64_t)strlen(s) : 0;
    int64_t pl = sep ? (int64_t)strlen(sep) : 0;
    int64_t cap = 8, n = 0;
    const char** v = (const char**)malloc((size_t)cap * sizeof(char*));
    if (!v) krt_fatal("out of memory in `split`");
    if (pl == 0) {
        int64_t k;
        cap = sl + 2;
        v = (const char**)realloc((void*)(uintptr_t)v, (size_t)cap * sizeof(char*));
        if (!v) krt_fatal("out of memory in `split`");
        v[n++] = krt_substr(s, 0, 0);
        for (k = 0; k < sl; k += 1) v[n++] = krt_substr(s, k, k + 1);
        v[n++] = krt_substr(s, sl, sl);
    } else {
        int64_t start = 0, i = 0;
        for (;;) {
            int hit = i + pl <= sl && memcmp(s + i, sep, (size_t)pl) == 0;
            if (hit) {
                if (n == cap) {
                    cap *= 2;
                    v = (const char**)realloc((void*)(uintptr_t)v, (size_t)cap * sizeof(char*));
                    if (!v) krt_fatal("out of memory in `split`");
                }
                v[n++] = krt_substr(s, start, i);
                i += pl;
                start = i;
            } else if (i + pl > sl) {
                if (n == cap) {
                    cap *= 2;
                    v = (const char**)realloc((void*)(uintptr_t)v, (size_t)cap * sizeof(char*));
                    if (!v) krt_fatal("out of memory in `split`");
                }
                v[n++] = krt_substr(s, start, sl);
                break;
            } else {
                i += 1;
            }
        }
    }
    {
        krt_arr a;
        a.p = v;
        a.n = n;
        a.c = cap;
        return a;
    }
}

static krt_arr krt_args_v;
static krt_arr krt_args(void) { return krt_args_v; }static krt_str krt_arg(int64_t i) {
    if (i < 0 || i >= krt_args_v.n || !krt_args_v.p) return "";
    return ((const char* const*)krt_args_v.p)[i];
}

static krt_str krt_bool_str(bool b) { return b ? "true" : "false"; }

static char* krt_str_concat(krt_str a, krt_str b) {
    if (!a) a = "";
    if (!b) b = "";
    size_t n = strlen(a), m = strlen(b);
    char* p = krt_alloc(n + m + 1);
    memcpy(p, a, n);
    memcpy(p + n, b, m + 1);
    return p;
}

static char* krt_str_repeat(krt_str s, int64_t n) {
    if (!s) return krt_alloc(1);
    size_t l = strlen(s);
    if (n < 0) n = 0;
    if (l && (size_t)n > (SIZE_MAX - 1) / l) krt_fatal("`repeat` count overflows the buffer size");
    size_t total = l * (size_t)n;
    char* p = krt_alloc(total + 1);
    for (int64_t i = 0; i < n; i++) memcpy(p + (size_t)i * l, s, l);
    p[total] = 0;
    return p;
}

static char* krt_i64_str(int64_t v) {
    char* p = krt_alloc(24);
    snprintf(p, 24, "%lld", (long long)v);
    return p;
}

static char* krt_f64_str(double v) {
    char* p = krt_alloc(40);
    snprintf(p, 40, "%.15g", v);
    return p;
}

static char* krt_f64_fixed(double v, int64_t prec) {
    char* p = krt_alloc(96);
    snprintf(p, 96, "%.*f", (int)(prec < 0 ? 0 : prec), v);
    return p;
}

static char* krt_upper(krt_str s) {
    size_t n = strlen(s);
    char* p = krt_alloc(n + 1);
    for (size_t i = 0; i <= n; i++) p[i] = (char)((s[i] >= 'a' && s[i] <= 'z') ? s[i] - 32 : s[i]);
    return p;
}

static char* krt_lower(krt_str s) {
    size_t n = strlen(s);
    char* p = krt_alloc(n + 1);
    for (size_t i = 0; i <= n; i++) p[i] = (char)((s[i] >= 'A' && s[i] <= 'Z') ? s[i] + 32 : s[i]);
    return p;
}

static char* krt_trim(krt_str s) {
    while (*s == ' ' || *s == '\t' || *s == '\n' || *s == '\r') s++;
    size_t n = strlen(s);
    while (n > 0 && (s[n-1] == ' ' || s[n-1] == '\t' || s[n-1] == '\n' || s[n-1] == '\r')) n--;
    char* p = krt_alloc(n + 1);
    memcpy(p, s, n);
    p[n] = 0;
    return p;
}

static int64_t krt_parse_i64(krt_str s) {
    return (int64_t)strtoll(s, NULL, 10);
}

static char* krt_join(const char* const* xs, int64_t n, krt_str sep) {
    if (n <= 0) return krt_alloc(1);
    if (!sep) sep = "";
    size_t total = 1, sl = strlen(sep);
    for (int64_t i = 0; i < n; i++) total += strlen(xs[i] ? xs[i] : "") + (i ? sl : 0);
    char* p = krt_alloc(total);
    size_t at = 0;
    for (int64_t i = 0; i < n; i++) {
        if (i) { memcpy(p + at, sep, sl); at += sl; }
        size_t l = strlen(xs[i] ? xs[i] : "");
        memcpy(p + at, xs[i], l);
        at += l;
    }
    p[at] = 0;
    return p;
}

/* align: 0 = default (numbers right, text left), 1 = left, 2 = right, 3 = centre */
/* every printer comes in two forms: the plain one writes to stdout, and `_f` names the stream.
   `eprintln!` needs the second, because a compiler's diagnostics are not its output (`12 § 8.8`). */
static void krt_pad_f(const char* s, int64_t width, int64_t align, int64_t default_align, FILE* f) {
    int64_t n = (int64_t)strlen(s);
    if (width <= n) { fputs(s, f); return; }
    int64_t pad = width - n;
    int64_t a = align ? align : default_align;
    int64_t left = (a == 2) ? pad : (a == 3) ? pad / 2 : 0;
    for (int64_t i = 0; i < left; i++) fputc(' ', f);
    fputs(s, f);
    for (int64_t i = 0; i < pad - left; i++) fputc(' ', f);
}

static void krt_pad(const char* s, int64_t width, int64_t align, int64_t default_align) {
    krt_pad_f(s, width, align, default_align, stdout);
}

static void krt_put_s_f(krt_str s, int64_t width, int64_t align, FILE* f) {
    krt_pad_f(s ? s : "", width, align, 1, f);
}

static void krt_put_s(krt_str s, int64_t width, int64_t align) {
    krt_pad(s ? s : "", width, align, 1);
}

static void krt_put_i64_f(int64_t v, int64_t width, int64_t align, FILE* f) {
    char b[24];
    snprintf(b, sizeof b, "%lld", (long long)v);
    krt_pad_f(b, width, align, 2, f);
}

static void krt_put_i64(int64_t v, int64_t width, int64_t align) {
    char b[24];
    snprintf(b, sizeof b, "%lld", (long long)v);
    krt_pad(b, width, align, 2);
}

static void krt_put_f64_f(double v, int64_t width, int64_t align, int64_t prec, FILE* f) {
    char b[96];
    if (prec >= 0) snprintf(b, sizeof b, "%.*f", (int)prec, v);
    else snprintf(b, sizeof b, "%.15g", v);
    krt_pad_f(b, width, align, 2, f);
}

static void krt_put_f64(double v, int64_t width, int64_t align, int64_t prec) {
    char b[96];
    if (prec >= 0) snprintf(b, sizeof b, "%.*f", (int)prec, v);
    else snprintf(b, sizeof b, "%.15g", v);
    krt_pad(b, width, align, 2);
}

/* ---- string builder, for `format!` ---- */
typedef struct { char* p; size_t n, cap; } krt_buf;

static void krt_buf_init(krt_buf* b) {
    b->cap = 64;
    b->n = 0;
    b->p = krt_alloc(b->cap);
    b->p[0] = 0;
}

static void krt_buf_add(krt_buf* b, const char* s, size_t len) {
    while (b->n + len + 1 > b->cap) {
        b->cap *= 2;
        char* q = (char*)realloc(b->p, b->cap);
        if (!q) krt_fatal("out of memory");
        b->p = q;
    }
    memcpy(b->p + b->n, s, len);
    b->n += len;
    b->p[b->n] = 0;
}

static void krt_buf_str(krt_buf* b, krt_str s) {
    if (s) krt_buf_add(b, s, strlen(s));
}

static void krt_buf_pad(krt_buf* b, krt_str s, int64_t width, int64_t align) {
    if (!s) s = "";
    int64_t n = (int64_t)strlen(s);
    if (width <= n) { krt_buf_add(b, s, (size_t)n); return; }
    int64_t pad = width - n;
    int64_t a = align ? align : 1;
    int64_t left = (a == 2) ? pad : (a == 3) ? pad / 2 : 0;
    for (int64_t i = 0; i < left; i++) krt_buf_add(b, " ", 1);
    krt_buf_add(b, s, (size_t)n);
    for (int64_t i = 0; i < pad - left; i++) krt_buf_add(b, " ", 1);
}

static void krt_buf_i64(krt_buf* b, int64_t v, int64_t width, int64_t align) {
    char t[24];
    snprintf(t, sizeof t, "%lld", (long long)v);
    krt_buf_pad(b, t, width, align ? align : 2);
}

static void krt_buf_f64(krt_buf* b, double v, int64_t width, int64_t align, int64_t prec) {
    char t[96];
    if (prec >= 0) snprintf(t, sizeof t, "%.*f", (int)prec, v);
    else snprintf(t, sizeof t, "%.15g", v);
    krt_buf_pad(b, t, width, align ? align : 2);
}

static krt_str krt_buf_take(krt_buf* b) { return b->p; }
"#;
