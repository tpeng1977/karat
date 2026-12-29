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
    /// A function pointer: an opaque C declarator, because a closure is a name and not a shape.
    Fn(Box<Ty>, Vec<Ty>),
}

/// The names `vendor/ui` declares are the *platform's* names, not structs the backend lays out:
/// a window, a drawing surface, a colour and a rectangle live in the runtime, so a crate that
/// draws is the only crate whose C type names are these (`12 § 8.23`). `Exit` is the language's
/// name for "the window closed", which is a process status and so an `int64_t`.
fn native_ty(n: &str) -> Option<&'static str> {
    match n {
        "Color" => Some("krt_color"),
        "Rect" => Some("krt_rect"),
        // A window and a drawing surface are *handles*: the C type is already the address, so a
        // `&mut Canvas` is the same `krt_canvas*` and not a second level of indirection.
        "App" => Some("krt_app*"),
        "Canvas" => Some("krt_canvas*"),
        // `Exit` is the language's name for "the window closed", which is a process status.
        "Exit" => Some("int64_t"),
        _ => None,
    }
}

/// The fields a native type has, and the type of each. `vendor/ui` spells no fields, so this is
/// where `b.x` on a `Rect` learns that it is an `int64_t` and `canvas.fps` that it is not.
fn native_field(ty: &str, f: &str) -> Option<Ty> {
    match (ty, f) {
        ("Color", "r" | "g" | "b") => Some(Ty::I64),
        ("Rect", "x" | "y" | "w" | "h") => Some(Ty::I64),
        ("App", "title") => Some(Ty::Str),
        ("App", "w" | "h") => Some(Ty::I64),
        ("Canvas", "frame" | "w" | "h") => Some(Ty::I64),
        ("Canvas", "fps") => Some(Ty::F64),
        _ => None,
    }
}

/// The four constructors a crate that draws writes, and the type each one answers. They are
/// *static* methods in `vendor/ui` with no body to emit, so the type pass learns them here.
fn ui_static_ty(key: &str) -> Option<Ty> {
    match key {
        "Color::rgb" => Some(Ty::Struct("Color".into())),
        "Color::rgb_u24" => Some(Ty::Struct("Color".into())),
        "Color::gray" => Some(Ty::Struct("Color".into())),
        "Rect::new" => Some(Ty::Struct("Rect".into())),
        "App::new" => Some(Ty::Struct("App".into())),
        "Exit::Close" => Some(Ty::Struct("Exit".into())),
        _ => None,
    }
}

/// The three `Color` constants the runtime answers by name — `Color::WHITE`, `BLACK` and `GRAY`
/// are values, not calls, so they are not in `ui_static_ty`: a constant written `Type::NAME` is a
/// compound literal in C and a static in a crate that declares one (`12 § 8.64`).
fn ui_const_ty(key: &str) -> Option<(&'static str, i64, i64, i64)> {
    match key {
        "Color::WHITE" => Some(("Color", 255, 255, 255)),
        "Color::BLACK" => Some(("Color", 0, 0, 0)),
        "Color::GRAY" => Some(("Color", 128, 128, 128)),
        _ => None,
    }
}

/// What a canvas or an app answers, by name. `12 § 8.23` lists the surface; a name that is not
/// here is a name the backend has never heard of, and the error says so with the method's name.
fn ui_method_ty(rt: &Ty, name: &str) -> Option<Ty> {
    let base = match rt {
        Ty::Struct(t) => t.as_str(),
        Ty::Ref(inner) => match &**inner {
            Ty::Struct(t) => t.as_str(),
            _ => return None,
        },
        _ => return None,
    };
    match (base, name) {
        ("Canvas", "width") | ("Canvas", "height") | ("Canvas", "frame") => Some(Ty::I64),
        ("Canvas", "fps") => Some(Ty::F64),
        ("Canvas", "bounds") => Some(Ty::Struct("Rect".into())),
        ("Canvas", "fill" | "clear" | "fill_rect" | "vgrad" | "round_rect" | "circle" | "ring"
            | "line" | "text" | "text_centered" | "text_at") => Some(Ty::Unit),
        ("App", "run") => Some(Ty::Struct("Exit".into())),
        ("App", "title") => Some(Ty::Str),
        ("App", "on_draw") => Some(Ty::Unit),
        ("App", "size") => Some(Ty::Arr(Box::new(Ty::I64))),
        _ => None,
    }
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
            Ty::Struct(n) => match native_ty(n) {
                Some(c) => c.into(),
                None => format!("struct S_{n}"),
            },
            Ty::Arr(_) => "krt_arr".into(),
            // A function pointer is a return type and a parameter list, and C spells it as a
            // declarator: `int64_t (*)(int64_t, int64_t)` (`12 § 8.116`).
            Ty::Fn(r, ps) => format!(
                "{}(*)({})",
                r.c(),
                ps.iter().map(|t| t.c()).collect::<Vec<_>>().join(", ")
            ),
            Ty::Ref(t) => match &**t {
                // A borrow of a handle is the handle: `&mut Canvas` is `krt_canvas*`, not
                // `krt_canvas**`, because a canvas already *is* an address (`12 § 8.23`).
                Ty::Struct(n) if native_ty(n).map(|c| c.ends_with('*')).unwrap_or(false) => {
                    native_ty(n).unwrap().to_string()
                }
                _ => format!("{}*", t.c()),
            },
        }
    }

    /// The declaration of one name with this type. A function pointer cannot be written
    /// `<type> <name>` — C wants `int64_t (*f)(int64_t)` — so the name goes into the declarator.
    fn decl(&self, name: &str) -> String {
        match self {
            Ty::Fn(r, ps) => format!(
                "{}(*{})({})",
                r.c(),
                name,
                ps.iter().map(|t| t.c()).collect::<Vec<_>>().join(", ")
            ),
            _ => format!("{} {}", self.c(), name),
        }
    }

    fn zero(&self) -> Option<&'static str> {
        match self {
            Ty::I64 => Some("0"),
            Ty::F64 => Some("0.0"),
            Ty::Bool => Some("false"),
            Ty::Str => Some("\"\""),
            Ty::Ref(_) => Some("0"),
            Ty::Unit | Ty::Struct(_) | Ty::Arr(_) | Ty::Bytes | Ty::Fn(..) => None,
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
    /// `v[i]` (`12 § 8.21`).
    elems: HashMap<String, Ty>,
    /// The declared parameter types of every function the crate defines, keyed `name` for a free
    /// function and `T::name` for one in an `impl`. A parameter typed `&T` is an address in C, and
    /// a call site that wrote a value has to be given one — that is what `12 § 8.13` means by
    /// "a borrow is a level the emitter adds, not a level the program writes".
    ptys: HashMap<String, Vec<Ty>>,
    /// The C function each `on_draw` closure became, in the order `on_draw` sites reached them,
    /// and the file-scope slots their captures are copied into. A closure that outlives its frame
    /// cannot hold a pointer to it, so what it reads is copied into a `static` at the call site
    /// (`12 § 8.23`).
    side: String,
    caps: String,
    draw_n: usize,
    /// The count of general closures this crate writes as C functions (12 § 8.116).
    clo_n: usize,
    /// One prototype per closure, emitted before the bodies: a C function is used by a function
    /// written above it, and side is appended after them all.
    clo_protos: String,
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
            side: String::new(),
            caps: String::new(),
            draw_n: 0,
            clo_n: 0,
            clo_protos: String::new(),
        }
    }
}

pub fn emit(prog: &Program, crate_name: &str, ui: bool) -> R<(String, Stats)> {
    let mut cg = Cg::new();
    let _ = writeln!(cg.out, "/* {} — generated by `karat build`; the karat is in docs/12. */", crate_name);
    // One runtime text, two shapes: a crate that draws defines `KRT_UI` and gets the window
    // host; every other crate's C is byte for byte what it was before the host existed.
    if ui {
        cg.out.push_str("#define KRT_UI 1\n");
    }
    cg.out.push_str(RUNTIME);
    if ui {
        cg.out.push_str(UI_RUNTIME);
    }
    cg.collect(prog)?;
    cg.decls(prog)?;
    cg.protos(prog);
    // Where the bodies begin: the capture slots a draw function reads are discovered while those
    // bodies are written, and they have to be declared before them, not after.
    let mark = cg.out.len();
    cg.bodies(prog)?;
    let caps = std::mem::take(&mut cg.caps);
    let protos = std::mem::take(&mut cg.clo_protos);
    cg.out.insert_str(mark, &format!("{caps}{protos}"));
    let side = std::mem::take(&mut cg.side);
    cg.out.push_str(&side);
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

    /// The annotation text a closure writes, as a type this backend can name (`12 § 8.116`).
    /// A closure here is a C function pointer, so its parameter list has to be a list of C
    /// types; anything richer than a scalar is refused by name rather than half-lowered.
    fn closure_ty(t: &str) -> Option<Ty> {
        match t.trim() {
            "i64" => Some(Ty::I64),
            "f64" => Some(Ty::F64),
            "bool" => Some(Ty::Bool),
            "str" => Some(Ty::Str),
            "()" => Some(Ty::Unit),
            _ => None,
        }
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
        // The parser hands a reference along as `&mut T` when it saw the `&`, and as `mut T`
        // when the `&` was already consumed by the caller. Both name one layout.
        if let Some(r) = t.strip_prefix("mut") {
            if r.is_empty() || r.starts_with(char::is_whitespace) || !r.starts_with(char::is_lowercase)
            {
                return self.ty_text(r.trim());
            }
        }
        // `&T`, `&mut T`, `&'a T`: three spellings of one layout. A lifetime is not part of what
        // the machine sees, so it is dropped here rather than carried and ignored later.
        if let Some(rest) = t.strip_prefix('&') {
            let mut rest = rest.trim();
            if let Some(r) = rest.strip_prefix("mut") {
                // `&mut T` reaches this function as `&mut T` or as `&mutT`: `take_type` in the
                // parser joins tokens with no space, so the separator may not be there.
                if r.is_empty() || r.starts_with(char::is_whitespace) || !r.starts_with(char::is_lowercase)
                {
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
            // A native type is one the runtime owns: `Color`, `Rect`, `Canvas`, `App`, `Exit`.
            // Its name never enters `structs`, because the crate that declares it declares no
            // fields either (`09 § 10`).
            other if native_ty(other).is_some() => Ok(Ty::Struct(other.to_string())),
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
            if native_ty(&s.name).is_some() {
                // `Color`, `Rect`, `App`, `Canvas` and `Exit` are the runtime's types; the
                // declarations in `vendor/ui` are the *names* the language writes, and a name
                // that already means something in the runtime is not laid out twice.
                continue;
            }
            self.structs.push(s.name.clone());
        }
        for s in &prog.structs {
            if native_ty(&s.name).is_some() {
                continue;
            }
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
            // An associated constant is a value with a two-segment name, so it goes in the same
            // table a crate constant does — the key is what differs (`12 § 8.64`). This runs
            // *before* the `native_ty` skip below, because `Color::WHITE` is exactly a constant
            // in an `impl` the runtime already owns: the bodies are the runtime's, the value is
            // the crate's.
            for (name, e) in &i.consts {
                let ty = self.ty(e)?;
                self.consts.insert(format!("{}::{}", i.ty, name), (ty, e.clone()));
            }
        }
        for i in &prog.impls {
            if native_ty(&i.ty).is_some() {
                // The bodies in `vendor/ui` are `{}` by design (`09 § 10`): the method a crate
                // calls is a runtime function, so there is nothing here to emit and nothing to
                // resolve. `method()` and `call()` answer those names directly.
                continue;
            }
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

    /// One `krt_show_S_<n>` per struct the crate declares: the text `{}` prints for a value of
    /// that type, built with the same string builder `format!` uses, so a struct inside a struct
    /// and an array inside a struct render as the block and the array they are — the strings
    /// `karat run` prints, byte for byte (`12 § 8.50`). Prototypes first, because a field may be
    /// of a type declared further down.
    fn show_structs(&mut self, prog: &Program) -> R<()> {
        let mut protos: Vec<String> = Vec::new();
        let mut bodies: Vec<String> = Vec::new();
        for s in &prog.structs {
            if s.fields.is_empty() || native_ty(&s.name).is_some() {
                continue;
            }
            protos.push(format!(
                "static krt_str krt_show_S_{0}(struct S_{0} self);",
                s.name
            ));
            let mut b = String::new();
            b.push_str(&format!(
                "static krt_str krt_show_S_{0}(struct S_{0} self) {{\n    krt_buf b; krt_buf_init(&b);",
                s.name
            ));
            let open = format!("{} {{ ", s.name);
            b.push_str(&format!(
                "\n    krt_buf_add(&b, \"{open}\", {});",
                open.chars().count()
            ));
            for (i, f) in s.fields.iter().enumerate() {
                let ty = match s.field_types.get(i) {
                    Some(t) => self.ty_text(t)?,
                    None => Ty::I64,
                };
                if i > 0 {
                    b.push_str("\n    krt_buf_add(&b, \", \", 2);");
                }
                let lab = format!("{f}: ");
                b.push_str(&format!(
                    "\n    krt_buf_add(&b, \"{lab}\", {});",
                    lab.chars().count()
                ));
                b.push_str(&format!("\n    {}", show_add(&ty, &format!("self.{f}"))?));
            }
            b.push_str("\n    krt_buf_add(&b, \" }\", 2);\n    return krt_buf_take(&b);\n}");
            bodies.push(b);
        }
        for p in &protos {
            self.line(p);
        }
        for b in &bodies {
            for l in b.lines() {
                self.line(l);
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
            if native_ty(&s.name).is_some() {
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
        self.show_structs(prog)?;
        let consts: Vec<(String, Ty, Expr)> =
            prog.consts.iter().map(|(n, e)| (n.clone(), Ty::I64, e.clone())).collect();
        for (name, _, e) in consts {
            let ty = self.ty(&e)?;
            let v = self.ex(&e)?;
            self.flush_pre();
            self.line(&format!("static const {} C_{} = {};", ty.c(), name, v));
        }
        // The associated constants, under the name `Cg::path` asks for: `Color::WHITE` is
        // `C_Color_WHITE`, one static each, emitted where a crate constant's static is (`12 § 8.64`).
        let assoc: Vec<(String, Ty, Expr)> = prog
            .impls
            .iter()
            .flat_map(|i| {
                i.consts
                    .iter()
                    .map(move |(n, e)| (format!("{}::{}", i.ty, n), Ty::I64, e.clone()))
            })
            .collect();
        for (key, _, e) in assoc {
            let ty = self.ty(&e)?;
            let v = self.ex(&e)?;
            self.flush_pre();
            let cname = key.replace("::", "_");
            self.line(&format!("static const {} C_{} = {};", ty.c(), cname, v));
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
            if native_ty(&i.ty).is_some() {
                continue;
            }
            for f in &i.fns {
                if let Ok(sig) = self.sig(f, Some(&i.ty)) {
                    self.line(&format!("{sig};"));
                }
            }
        }
        // The draw functions are defined beside the crate and called from inside it, so the one
        // thing the caller needs is a prototype — and the count comes from the same walk that
        // numbers them (`12 § 8.23`).
        for k in 1..=Self::draw_count(prog) {
            self.line(&format!("static void krt_draw_{k}(krt_canvas* canvas);"));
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

    // ---- the one closure the backend takes ------------------------------------------
    //
    // `app.on_draw(|canvas| { .. })` is a *callback*: the runtime calls it once per frame. In C
    // that is a function pointer, so the closure becomes a `static void krt_draw_N(krt_canvas*)`
    // and everything it reads from the enclosing frame is copied into a file-scope slot at the
    // call site — the frame it was written in is long gone by the time the host draws the second
    // frame (`12 § 8.23`). The definition is emitted beside the crate rather than inside it,
    // because a C function definition cannot sit inside another function.

    /// How many `on_draw` sites the crate has, in the order emission will reach them: this is
    /// what gives `protos` its list, since a prototype has to arrive before the caller.
    fn draw_count(prog: &Program) -> usize {
        let mut found = Vec::new();
        for f in &prog.fns {
            Self::find_draws_block(&f.body, &mut found);
        }
        for i in &prog.impls {
            for f in &i.fns {
                Self::find_draws_block(&f.body, &mut found);
            }
        }
        found.len()
    }

    /// The names a closure body reads from outside itself, in the order it reads them.
    fn free_in_block(b: &Block, bound: &mut Vec<String>, out: &mut Vec<String>) {
        for s in &b.stmts {
            match s {
                Stmt::Let(n, e) => {
                    Self::free_in_expr(e, bound, out);
                    bound.push(n.clone());
                }
                Stmt::Expr(e, _) => Self::free_in_expr(e, bound, out),
                Stmt::Assign(t, _, e) => {
                    Self::free_in_expr(t, bound, out);
                    Self::free_in_expr(e, bound, out);
                }
                Stmt::Return(Some(e)) => Self::free_in_expr(e, bound, out),
                Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
                Stmt::Block(x) => Self::free_in_block(x, bound, out),
                Stmt::If(c, a, b) => {
                    Self::free_in_expr(c, bound, out);
                    Self::free_in_block(a, bound, out);
                    if let Some(x) = b {
                        Self::free_in_stmt(x, bound, out);
                    }
                }
                Stmt::While(c, x, _) => {
                    Self::free_in_expr(c, bound, out);
                    Self::free_in_block(x, bound, out);
                }
                Stmt::For(n, c, x) => {
                    Self::free_in_expr(c, bound, out);
                    bound.push(n.clone());
                    Self::free_in_block(x, bound, out);
                    bound.pop();
                }
                Stmt::Loop(x, _) => Self::free_in_block(x, bound, out),
                Stmt::Match(e, arms) => {
                    Self::free_in_expr(e, bound, out);
                    for (_, a) in arms {
                        Self::free_in_block(a, bound, out);
                    }
                }
            }
        }
    }

    fn free_in_stmt(s: &Stmt, bound: &mut Vec<String>, out: &mut Vec<String>) {
        Self::free_in_block(&Block { stmts: vec![s.clone()] }, bound, out);
    }

    fn free_in_expr(e: &Expr, bound: &mut Vec<String>, out: &mut Vec<String>) {
        match e {
            Expr::Path(p) => {
                if p.len() == 1 && !bound.contains(&p[0]) && !out.contains(&p[0]) {
                    out.push(p[0].clone());
                }
            }
            Expr::Closure(ps, _, _) => bound.extend(ps.iter().map(|(n, _)| n.clone())),
            Expr::Call(c, args) => {
                Self::free_in_expr(c, bound, out);
                for a in args {
                    Self::free_in_expr(a, bound, out);
                }
            }
            Expr::Method(r, _, args) => {
                Self::free_in_expr(r, bound, out);
                for a in args {
                    Self::free_in_expr(a, bound, out);
                }
            }
            Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::Range(a, b, _) => {
                Self::free_in_expr(a, bound, out);
                Self::free_in_expr(b, bound, out);
            }
            Expr::Unary(_, a) | Expr::Cast(a, _) | Expr::Field(a, _) => {
                Self::free_in_expr(a, bound, out)
            }
            Expr::Array(items) | Expr::Macro(_, items) => {
                for a in items {
                    Self::free_in_expr(a, bound, out);
                }
            }
            Expr::StructLit(_, fs) => {
                for (_, a) in fs {
                    Self::free_in_expr(a, bound, out);
                }
            }
            Expr::If(c, a, b) => {
                Self::free_in_expr(c, bound, out);
                Self::free_in_block(a, bound, out);
                Self::free_in_block(b, bound, out);
            }
            _ => {}
        }
    }

    /// Emit `f` into a separate buffer: the draw function it writes goes beside the crate, not
    /// into the frame it was written in. The scope stack and the range environment are the
    /// caller's and are restored, because the body being written belongs to another function.
    fn deferred<F>(&mut self, f: F) -> R<String>
    where
        F: FnOnce(&mut Self) -> R<()>,
    {
        let saved_out = std::mem::take(&mut self.out);
        let saved_ind = self.ind;
        let saved_env = std::mem::take(&mut self.env);
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_ret = self.ret.clone();
        let saved_fn = std::mem::replace(&mut self.cur_fn, String::new());
        self.ind = 0;
        self.push_scope();
        let r = f(self);
        self.pop_scope();
        let text = std::mem::replace(&mut self.out, saved_out);
        self.ind = saved_ind;
        self.env = saved_env;
        self.scopes = saved_scopes;
        self.ret = saved_ret;
        self.cur_fn = saved_fn;
        r?;
        Ok(text)
    }

    /// `krt_app_on_draw(app, krt_draw_N)`, with the copies that make the captures survive the
    /// frame: `(krt_cap_1_img = img, krt_app_on_draw(..))`.
    fn on_draw(&mut self, app: String, arg: &Expr) -> R<String> {
        let Expr::Closure(params, _ret, body) = arg else {
            return err(
                "`on_draw` takes a closure written where it is used: a named function has no \
                 canvas parameter and no captures (`12 § 8.23`)",
            );
        };
        let names: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
        if params.len() != 1 {
            return err("`on_draw` takes a closure with one parameter: the canvas (`12 § 8.23`)");
        }
        self.draw_n += 1;
        let n = self.draw_n;
        let name = format!("krt_draw_{n}");
        // Reads the body takes from the enclosing frame: resolved here, where that frame's names
        // still mean something, and copied into a slot that outlives it.
        let mut bound = vec![names[0].clone()];
        let mut free = Vec::new();
        Self::free_in_block(body, &mut bound, &mut free);
        let mut copies = Vec::new();
        let mut slots: Vec<(String, Ty, String)> = Vec::new();
        for f in &free {
            let Some((ty, c)) = self.lookup(f) else {
                continue; // a constant or a function: not captured, just named
            };
            let slot = format!("krt_cap_{n}_{}", f);
            // An array captured out of a frame keeps the element type `push` taught the emitter,
            // because the slot is a new binding and the stride of `img[j]` is read from it.
            let ty = match (&ty, self.elems.get(&c).cloned()) {
                (Ty::Arr(e), Some(t)) if **e == Ty::I64 => {
                    self.elems.insert(slot.clone(), t.clone());
                    Ty::Arr(Box::new(t))
                }
                _ => ty,
            };
            self.caps.push_str(&format!("static {} {};\n", ty.c(), slot));
            copies.push(format!("{} = {}", slot, c));
            slots.push((f.clone(), ty, slot));
        }
        let body = body.clone();
        let param = names[0].clone();
        let text = self.deferred(|cg| {
            cg.line("");
            cg.line(&format!("static void {}(krt_canvas* canvas) {{", name));
            cg.ind += 1;
            // The canvas, and one alias per capture: the body names them, the slots hold them.
            cg.scopes
                .last_mut()
                .unwrap()
                .push(("canvas".into(), Ty::Ref(Box::new(Ty::Struct("Canvas".into()))), "canvas".into()));
            cg.scopes
                .last_mut()
                .unwrap()
                .push((param.clone(), Ty::Ref(Box::new(Ty::Struct("Canvas".into()))), "canvas".into()));
            for (f, t, slot) in &slots {
                cg.scopes.last_mut().unwrap().push((f.clone(), t.clone(), slot.clone()));
            }
            cg.block_inner(&body)?;
            cg.ind -= 1;
            cg.line("}");
            Ok(())
        })?;
        self.side.push_str(&text);
        let mut pre = String::new();
        for c in &copies {
            pre.push_str(c);
            pre.push_str(", ");
        }
        Ok(format!(
            "({}krt_app_on_draw({}, {}))",
            pre, app, name
        ))
    }

    fn find_draws_block(b: &Block, out: &mut Vec<(usize, Vec<String>, Block)>) {
        for s in &b.stmts {
            Self::find_draws_stmt(s, out);
        }
    }

    fn find_draws_stmt(s: &Stmt, out: &mut Vec<(usize, Vec<String>, Block)>) {
        match s {
            Stmt::Let(_, e) | Stmt::Expr(e, _) | Stmt::Assign(_, _, e) => Self::find_draws_expr(e, out),
            Stmt::Return(Some(e)) => Self::find_draws_expr(e, out),
            Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
            Stmt::Block(b) => Self::find_draws_block(b, out),
            Stmt::If(c, a, b) => {
                Self::find_draws_expr(c, out);
                Self::find_draws_block(a, out);
                if let Some(s) = b {
                    Self::find_draws_stmt(s, out);
                }
            }
            Stmt::While(c, b, _) | Stmt::For(_, c, b) => {
                Self::find_draws_expr(c, out);
                Self::find_draws_block(b, out);
            }
            Stmt::Loop(b, _) => Self::find_draws_block(b, out),
            Stmt::Match(e, arms) => {
                Self::find_draws_expr(e, out);
                for (_, b) in arms {
                    Self::find_draws_block(b, out);
                }
            }
        }
    }

    fn find_draws_expr(e: &Expr, out: &mut Vec<(usize, Vec<String>, Block)>) {
        match e {
            // Only a closure written as the argument of `on_draw` becomes a `krt_draw_N`: every
            // other closure is a plain function pointer and is emitted as one (`12 § 8.116`).
            Expr::Closure(..) => {}
            Expr::Call(c, args) => {
                Self::find_draws_expr(c, out);
                for a in args {
                    Self::find_draws_expr(a, out);
                }
            }
            Expr::Method(r, name, args) => {
                Self::find_draws_expr(r, out);
                if name == "on_draw" {
                    if let Some(Expr::Closure(params, _ret, b)) = args.first() {
                        out.push((
                            args.first().unwrap() as *const Expr as usize,
                            params.iter().map(|(n, _)| n.clone()).collect(),
                            b.clone(),
                        ));
                    }
                }
                for a in args {
                    Self::find_draws_expr(a, out);
                }
            }
            Expr::Binary(_, a, b) => {
                Self::find_draws_expr(a, out);
                Self::find_draws_expr(b, out);
            }
            Expr::Unary(_, a) | Expr::Cast(a, _) | Expr::Field(a, _) => Self::find_draws_expr(a, out),
            Expr::Index(a, b) | Expr::Range(a, b, _) => {
                Self::find_draws_expr(a, out);
                Self::find_draws_expr(b, out);
            }
            Expr::Array(items) | Expr::Macro(_, items) => {
                for a in items {
                    Self::find_draws_expr(a, out);
                }
            }
            Expr::StructLit(_, fs) => {
                for (_, a) in fs {
                    Self::find_draws_expr(a, out);
                }
            }
            Expr::If(c, a, b) => {
                Self::find_draws_expr(c, out);
                Self::find_draws_block(a, out);
                Self::find_draws_block(b, out);
            }
            _ => {}
        }
    }

    fn bodies(&mut self, prog: &Program) -> R<()> {
        // The program is emitted in place: a closure is turned into a function where `on_draw`
        // names it, and that site needs the enclosing scope's types, which only exist while the
        // enclosing function is being written (`12 § 8.23`).
        for f in &prog.fns {
            self.function(f, None)?;
        }
        for i in &prog.impls {
            if native_ty(&i.ty).is_some() {
                continue;
            }
            for f in &i.fns {
                self.function(f, Some(&i.ty))?;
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
            // `main() -> Exit` is the shape a crate that opens a window has, and the status it
            // answers is the process status (`12 § 8.23`): `Exit::Close()` is 0.
            Ty::Struct(t) if t == "Exit" => {
                self.line("int main(int argc, char** argv) {");
                self.line("    krt_binary_stdout();");
                self.line("    krt_args_v.p = (const void*)(argv + 1);");
                self.line("    krt_args_v.n = argc > 0 ? argc - 1 : 0;");
                self.line("    return (int)fn_main();");
                self.line("}");
            }
            other => {
                return err(format!(
                    "`main` returns `{}`; the `c` backend builds a `main` that returns nothing, or `Exit` (docs/12 § 8.23)",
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

    /// The statements of a block, with no braces of its own: the caller wrote the opening `{`
    /// (a draw function's signature has to carry it, or C reads the parameter as a K&R list).
    fn block_inner(&mut self, b: &Block) -> R<()> {
        if b.stmts.is_empty() {
            self.line("(void)0;");
        }
        for st in &b.stmts {
            self.stmt(st)?;
        }
        Ok(())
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
                self.line(&format!("{} = {};", ty.decl(&c), v));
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
            Expr::Closure(params, ret, body) => {
                // A closure that captures nothing *is* a function pointer (`12 § 8.116`); one that
                // captures is refused by the names it reads, because a C function has no frame to
                // read them out of and `on_draw` is the one position where the backend copies
                // them into file-scope slots — the host outlives that frame (`12 § 8.23`).
                let mut bound: Vec<String> = params.iter().map(|(n, _)| n.clone()).collect();
                let mut free = Vec::new();
                Self::free_in_block(body, &mut bound, &mut free);
                for f in &free {
                    if self.lookup(f).is_some() {
                        return err(format!(
                            "a closure that captures `{f}` has no lowering in the `c` backend: \
                             a closure value there is a function pointer, so it captures nothing \
                             (`12 § 8.116`)"
                        ));
                    }
                }
                let mut ptys: Vec<(String, Ty)> = Vec::new();
                for (pn, pt) in params {
                    let Some(t) = pt.as_deref().and_then(Self::closure_ty) else {
                        return err(format!(
                            "a closure parameter needs a type this backend can name (`i64`, \
                             `f64`, `bool`, `str`): write `|{pn}: i64|` (`12 § 8.116`)"
                        ));
                    };
                    ptys.push((pn.clone(), t));
                }
                let Some(rt) = ret.as_deref().and_then(Self::closure_ty) else {
                    return err(
                        "a closure needs a return type in the `c` backend: write \
                         `|x: i64| -> i64 { .. }` (`12 § 8.116`)",
                    );
                };

                self.clo_n += 1;
                let n = self.clo_n;
                let fname = format!("krt_clo_{n}");
                let body = body.clone();
                let ret_ty = rt.clone();
                let text = self.deferred(|cg| {
                    cg.scopes.push(Vec::new());
                    let mut sig = Vec::new();
                    for (pn, pt) in &ptys {
                        let c = cg.declare(pn, pt.clone());
                        sig.push(pt.decl(&c));
                    }
                    cg.ret = ret_ty.clone();
                    cg.line("");
                    cg.line(&format!("static {} {}({}) {{", ret_ty.c(), fname, sig.join(", ")));
                    cg.ind += 1;
                    // A closure's last expression is its value, the same rule a `fn` body
                    // follows: write it as a `return` rather than a statement.
                    let mut b = body.clone();
                    let tail = match b.stmts.last() {
                        Some(Stmt::Expr(e, false)) => {
                            let e = e.clone();
                            b.stmts.pop();
                            Some(e)
                        }
                        _ => None,
                    };
                    cg.block_inner(&b)?;
                    if let Some(e) = tail {
                        let v = cg.ex(&e)?;
                        cg.flush_pre();
                        cg.line(&format!("return {v};"));
                    }
                    cg.ind -= 1;
                    cg.line("}");
                    cg.scopes.pop();
                    Ok(())
                })?;
                self.side.push_str(&text);
                self.clo_protos.push_str(&format!("static {} {}({});\n", ret_ty.c(), fname, ptys.iter().map(|(_, t)| t.c()).collect::<Vec<_>>().join(", ")));
                fname
            }
            Expr::Call(callee, args) => self.call(callee, args)?,
            Expr::Method(recv, name, args) => self.method(recv, name, args)?,
            Expr::Field(b, f) => match &**b {
                Expr::Path(p) if p.len() == 1 && p[0] == "self" => format!("self->{f}"),
                other => {
                    // A field of a native type is a field of the C struct the runtime declares
                    // (`krt_rect.x`, `krt_rect.y`, …), and a native *handle* is already an
                    // address, so `app.w` takes the arrow (`12 § 8.23`).
                    let ty = self.ty(other).ok();
                    let native = match &ty {
                        Some(Ty::Struct(n)) => native_ty(n).map(|c| c.ends_with('*')),
                        Some(Ty::Ref(i)) => match &**i {
                            Ty::Struct(n) => native_ty(n).map(|c| c.ends_with('*')),
                            _ => None,
                        },
                        _ => None,
                    };
                    // `v.x` where `v` is `&Vec3` is a field of the place `v` borrows, i.e. `v->x`.
                    let by_ref = matches!(ty, Some(Ty::Ref(_)));
                    let r = self.ex(other)?;
                    if native == Some(true) || (by_ref && native.is_none()) {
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
                // A struct has no scalar zero, and `= 0` on a `struct S_Vec3` is not C: the
                // declaration is left open and every arm writes it (`12 § 8.13`).
                match ty.zero() {
                    Some(z) => self.pre.push(format!("{} {} = {};", ty.c(), tmp, z)),
                    None => self.pre.push(format!("{} {};", ty.c(), tmp)),
                }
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
        if let Some((ty, r, g, b)) = ui_const_ty(&joined) {
            return Ok(format!("(({}){{(int64_t){r}, (int64_t){g}, (int64_t){b}}})", native_ty(ty).unwrap_or("krt_color")));
        }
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

    /// Every argument of a call or a method, rendered left to right, with the reads of the
    /// earlier ones taken *before* any statement a later one emitted (`12 § 8.111`). A call's
    /// arguments become one C expression, and C evaluates that expression after everything
    /// hoisted above it — so `mix(v.len(), v.pop())` used to pass the length the vector had
    /// *after* the pop. A temp inserted at the point where the argument's own statements ended
    /// puts the read back where the source wrote it.
    fn args_ordered(&mut self, args: &[Expr], pty: Option<&Vec<Ty>>) -> R<Vec<String>> {
        let mut vals = Vec::new();
        let mut marks = Vec::new();
        for (i, a) in args.iter().enumerate() {
            marks.push(self.pre.len());
            let w = pty.and_then(|v| v.get(i));
            vals.push(self.arg_for(w, a)?);
        }
        marks.push(self.pre.len());
        let total = self.pre.len();
        for i in (0..args.len()).rev() {
            if total <= marks[i + 1] {
                continue;
            }
            let v = vals[i].clone();
            if v.starts_with('&') || v.starts_with("(*(") {
                continue;
            }
            let ty = self.ty(&args[i])?;
            if matches!(ty, Ty::Unit) {
                continue;
            }
            let c = ty.c();
            let t = self.fresh("arg");
            self.pre.insert(marks[i + 1], format!("{c} {t} = {v};"));
            vals[i] = t;
        }
        Ok(vals)
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) -> R<String> {
        if let Expr::Path(p) = callee {
            if p.len() == 1 && (p[0] == "par_run" || p[0] == "gpu_run") {
                return self.accel_call(&p[0], args);
            }
            if p.len() == 1 && p[0] == "thread_start" {
                return self.thread_call(args);
            }
            // A call whose callee is a local of function type goes through the pointer: there is
            // no name for this backend to resolve, because the value is the function
            // (`12 § 8.116`).
            if p.len() == 1 && !self.fns.contains_key(&p[0]) {
                if let Some((Ty::Fn(..), _)) = self.lookup(&p[0]) {
                    let vals = self.args_ordered(args, None)?;
                    let c = self.path(p)?;
                    self.flush_pre();
                    return Ok(format!("{}({})", c, vals.join(", ")));
                }
            }
            // `sched_submit` takes a *path* for the same reason `thread_start` does: the language
            // still has no first-class functions (`12 § 8.87`).
            if p.len() == 1 && p[0] == "sched_submit" {
                return self.sched_call(args);
            }            // The four constructors `vendor/ui` declares. Each one is a compound literal or a
            // runtime allocation, and none of them has a body in the crate that names it.
            if p.len() == 2 {
                let key = format!("{}::{}", p[0], p[1]);
                if ui_static_ty(&key).is_some() {
                    return self.ui_static(&key, args);
                }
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
        let vals = self.args_ordered(args, pty.as_ref())?;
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
    /// `thread_start(work, arg)`: a thread the program holds a handle for, joined by
    /// `thread_join(h)` (`12 § 8.83`). The callee is a *path* for the same reason `par_run`'s is:
    /// the language has no first-class functions. A thread takes one `i64` and answers one `i64`,
    /// which is the shape the runtime's table can carry across a thread's stack.
    fn thread_call(&mut self, args: &[Expr]) -> R<String> {
        if args.len() != 2 {
            return err("`thread_start` takes (work, arg)");
        }
        let name = match &args[0] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            _ => return err("the first argument of `thread_start` must be a function name"),
        };
        match self.fns.get(&name) {
            None => return err(format!("`thread_start` names `{name}`, which this crate does not define")),
            Some(t) if *t != Ty::I64 => {
                return err(format!("`{name}` returns `{}`; a thread's function returns `i64`", t.c()))
            }
            Some(_) => {}
        }
        let Some(decl) = self.decl_of.get(&name).cloned() else {
            return err(format!("`{name}` has no body in this crate"));
        };
        if decl.params.len() != 1 {
            return err(format!("`{name}` must take one `i64`: `thread_start` hands a thread one argument"));
        }
        if !matches!(self.ty_text(&decl.param_types[0])?, Ty::I64) {
            return err(format!("`{name}` must take one `i64`, not `{}`", decl.param_types[0]));
        }
        let a = self.ex(&args[1])?;
        Ok(format!("krt_thread_start(fn_{name}, {a})"))
    }

    /// `sched_submit(sched, work, arg)`: hand one job to a scheduler. The job is a *path*, resolved
    /// at compile time, for the reason `thread_start` takes one — a job is not a value this
    /// language can carry (`12 § 8.87`).
    fn sched_call(&mut self, args: &[Expr]) -> R<String> {
        if args.len() != 3 {
            return err("`sched_submit` takes (scheduler, work, arg)");
        }
        let name = match &args[1] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            _ => return err("the second argument of `sched_submit` must be a function name"),
        };
        match self.fns.get(&name) {
            None => return err(format!("`sched_submit` names `{name}`, which this crate does not define")),
            Some(t) if *t != Ty::I64 => {
                return err(format!("`{name}` returns `{}`; a job returns `i64`", t.c()))
            }
            Some(_) => {}
        }
        let Some(decl) = self.decl_of.get(&name).cloned() else {
            return err(format!("`{name}` has no body in this crate"));
        };
        if decl.params.len() != 1 {
            return err(format!("`{name}` must take one `i64`: a job is handed one argument"));
        }
        if !matches!(self.ty_text(&decl.param_types[0])?, Ty::I64) {
            return err(format!("`{name}` must take one `i64`, not `{}`", decl.param_types[0]));
        }
        let h = self.ex(&args[0])?;
        let a = self.ex(&args[2])?;
        Ok(format!("krt_sched_submit({h}, fn_{name}, {a})"))
    }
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
            // `thread_join(h)`: waits for the thread and answers the number its function
            // returned. A handle is never reused, so a second join answers the same number
            // (`12 § 8.83`).
            "thread_join" => format!("krt_thread_join({})", a0),
            // ---- channels (`docs/12 § 8.84`) ---------------------------------------------
            // Three builtins and three C functions: a handle from `chan_new`, one number appended
            // by `chan_send`, and one number waited for by `chan_recv`.
            "chan_new" => {
                if !args.is_empty() { return err("`chan_new` takes no arguments"); }
                "krt_chan_new()".to_string()
            }
            "chan_send" => {
                if args.len() != 2 { return err("`chan_send` takes (handle, value)"); }
                format!("krt_chan_send({}, {})", a0, a1)
            }
            "chan_recv" => {
                if args.len() != 1 { return err("`chan_recv` takes (handle)"); }
                format!("krt_chan_recv({})", a0)
            }
            // ---- thread-local storage (`docs/12 § 8.85`) -------------------------------
            // A slot number is process-wide; the value in it is per thread. Three builtins, so a
            // program can keep a counter or a cache that every thread owns a copy of.
            "tls_new" => {
                if !args.is_empty() { return err("`tls_new` takes no arguments"); }
                "krt_tls_new()".to_string()
            }
            "tls_set" => {
                if args.len() != 2 { return err("`tls_set` takes (slot, value)"); }
                format!("krt_tls_set({}, {})", a0, a1)
            }
            "tls_get" => {
                if args.len() != 1 { return err("`tls_get` takes (slot)"); }
                format!("krt_tls_get({})", a0)
            }
            // ---- a heap two threads can name (`docs/12 § 8.86`) --------------------------
            // One growable block per handle, one lock per block: two threads pushing at the same
            // moment both land, and the length is what the block holds rather than what one thread
            // thinks it holds. Four builtins, no `heap_free` — the answer `§ 8.84` gave a channel.
            "heap_new" => {
                if !args.is_empty() { return err("`heap_new` takes no arguments"); }
                "krt_heap_new()".to_string()
            }
            "heap_push" => {
                if args.len() != 2 { return err("`heap_push` takes (heap, value)"); }
                format!("krt_heap_push({}, {})", a0, a1)
            }
            "heap_len" => {
                if args.len() != 1 { return err("`heap_len` takes (heap)"); }
                format!("krt_heap_len({})", a0)
            }
            "heap_at" => {
                if args.len() != 2 { return err("`heap_at` takes (heap, index)"); }
                format!("krt_heap_get({}, {})", a0, a1)
            }            // ---- a scheduler (`docs/12 § 8.87`) ------------------------------------------
            // `sched_new` starts the workers, `sched_submit` (special-cased above) appends a job,
            // `sched_wait` waits for the queue to empty and answers how many ran, `sched_stop`
            // drains it and joins the workers.
            "sched_new" => {
                if args.len() != 1 { return err("`sched_new` takes (workers)"); }
                format!("krt_sched_new({})", a0)
            }
            "sched_wait" => {
                if args.len() != 1 { return err("`sched_wait` takes (scheduler)"); }
                format!("krt_sched_wait({})", a0)
            }
            "sched_stop" => {
                if args.len() != 1 { return err("`sched_stop` takes (scheduler)"); }
                format!("krt_sched_stop({})", a0)
            }            "gpu_device" => "krt_gpu_device()".to_string(),
            // ---- sockets (`docs/12 § 8.81`) ---------------------------------------------
            // The same six builtins the interpreter has, lowered to six C functions that call
            // winsock. A `bytes` buffer is the `[int64_t count][bytes]` the runtime already
            // hands out, so `tcp_read` fills the same buffer `set_byte` writes into.
            "tcp_listen" => format!("krt_tcp_listen({}, 0)", a0),
            "tcp_listen6" => format!("krt_tcp_listen({}, 1)", a0),
            "tcp_connect" => format!("krt_tcp_connect({}, 0)", a0),
            "tcp_connect6" => format!("krt_tcp_connect({}, 1)", a0),
            "tcp_accept" => format!("krt_tcp_accept({})", a0),
            "tcp_read" => format!("krt_tcp_read({}, {}, {})", a0, a1, args.get(2).cloned().unwrap_or_else(|| format!("krt_bytes_len({a1})"))),
            "tcp_write" => format!("krt_tcp_write({}, {})", a0, a1),
            "tcp_close" => format!("krt_tcp_close({})", a0),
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
        let mut l = self.ex(a)?;
        let mark = self.pre.len();
        let r = self.ex(b)?;
        // `12 § 8.111`: if the right operand emitted statements, the left read has to be taken
        // before them, at its own position. The temp is inserted at `mark` — after the left
        // side's own statements and before the right side's — so the three run in source order.
        if self.pre.len() > mark && !l.starts_with('&') && !l.starts_with("(*(") {
            let t = self.fresh("lhs");
            let ta = self.ty(a)?;
            if !matches!(ta, Ty::Unit) {
                let c = ta.c();
                self.pre.insert(mark, format!("{c} {t} = {l};"));
                l = t;
            }
        }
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

    /// `Color::rgb`, `Rect::new`, `App::new`, `Exit::Close`: four names the type pass already
    /// answered, emitted as the compound literal or runtime allocation each one means.
    fn ui_static(&mut self, key: &str, args: &[Expr]) -> R<String> {
        let mut v = Vec::new();
        for a in args {
            v.push(self.ex(a)?);
        }
        match (key, v.len()) {
            ("Color::rgb", 3) => Ok(format!(
                "((krt_color){{(int64_t)({}), (int64_t)({}), (int64_t)({})}})",
                v[0], v[1], v[2]
            )),
            ("Color::rgb_u24", 1) => Ok(format!("krt_color_u24({})", v[0])),
            ("Color::gray", 1) => Ok(format!("krt_color_gray({})", v[0])),
            ("Rect::new", 4) => Ok(format!(
                "((krt_rect){{(int64_t)({}), (int64_t)({}), (int64_t)({}), (int64_t)({})}})",
                v[0], v[1], v[2], v[3]
            )),
            ("App::new", 3) => Ok(format!("krt_app_new({}, {}, {})", v[0], v[1], v[2])),
            ("Exit::Close", 0) => Ok("0".into()),
            (k, n) => err(format!("`{k}` takes {} argument(s), not {n} (`12 § 8.23`)", match k {
                "Color::rgb" => 3,
                "Color::rgb_u24" => 1,
                "Color::gray" => 1,
                "Rect::new" => 4,
                "App::new" => 3,
                _ => 0,
            })),
        }
    }

    /// The canvas and the app: names that are runtime calls, because the crate that declares
    /// them declares no bodies (`09 § 10`, `12 § 8.23`).
    fn ui_method(&mut self, rt: &Ty, recv: &Expr, name: &str, args: &[Expr]) -> R<String> {
        let base = match rt {
            Ty::Struct(t) => t.clone(),
            Ty::Ref(inner) => match &**inner {
                Ty::Struct(t) => t.clone(),
                _ => return err(format!("`{name}` on a reference that is not a ui type")),
            },
            _ => return err(format!("`{name}` is not a ui method")),
        };
        let me = self.ex(recv)?;
        if base == "App" {
            return match name {
                "on_draw" => {
                    let Some(arg) = args.first() else {
                        return err("`on_draw` needs a closure (`12 § 8.23`)");
                    };
                    self.on_draw(me, arg)
                }
                "run" => Ok(format!("krt_app_run({})", me)),
                "title" => Ok(format!("({})->title", me)),
                "size" => err("`App::size` answers a tuple, which the `c` backend has no layout for"),
                other => err(format!("`App` has no method `{other}` the `c` backend knows")),
            };
        }
        // Canvas: every argument is a value, and the colour is a colour and not a pointer, so
        // there is nothing here for `arg_for` to bridge.
        let mut v = Vec::new();
        for a in args {
            v.push(self.ex(a)?);
        }
        let call = |n: &str, extra: &[String]| -> String {
            let mut all = vec![me.clone()];
            all.extend(extra.iter().cloned());
            format!("krt_canvas_{}({})", n, all.join(", "))
        };
        Ok(match name {
            "width" => call("width", &[]),
            "height" => call("height", &[]),
            "frame" => call("frame", &[]),
            "fps" => call("fps", &[]),
            "bounds" => call("bounds", &[]),
            "fill" => call("fill", &v),
            "clear" => call("fill", &v),
            "fill_rect" => call("fill_rect", &v),
            "vgrad" => call("vgrad", &v),
            "round_rect" => call("round_rect", &v),
            "circle" => call("circle", &v),
            "ring" => call("ring", &v),
            "line" => {
                // `line(x1, y1, x2, y2, colour, width)`, and the width defaults to 1 exactly as
                // it does in the evaluator (`12 § 8.23`).
                if v.len() < 5 {
                    return err("`line` needs five arguments: two points and a colour");
                }
                let mut a: Vec<String> = v[..5].to_vec();
                a.push(if v.len() > 5 { v[5].clone() } else { "1".into() });
                call("line", &a)
            }
            "text" => call("text", &v),
            "text_centered" => call("text_centered", &v),
            "text_at" => call("text_at", &v),
            other => return err(format!("`Canvas` has no method `{other}` the `c` backend knows")),
        })
    }

    fn method(&mut self, recv: &Expr, name: &str, args: &[Expr]) -> R<String> {
        let rt = self.ty(recv)?;
        // A vector that shrinks (`12 § 8.110`). Both of these write the receiver's length word,
        // so both need the *place* rather than the value — the same reason `push` is handled as
        // a statement — and both revoke the length fact a later `v[i]` would rest on, because
        // `arrlen` is a premise about `n` and these are the two ways `n` goes down. Revoking the
        // proof is the only safe move: nothing here proves the new length, so the next index is
        // kept as a check, exactly as it is after a `push`.
        if let Ty::Arr(et) = &rt {
            // `insert` and `remove` move the length too, in both directions, and the middle of
            // the buffer with it (`12 § 8.112`). Same interception, same revocation, same
            // sentence on a bad index — the only new thing is that the element that moves is a
            // copy, so `remove` answers through a slot the emitter declares and `insert` reads
            // the value into one before the shift starts.
            if args.len() == 2 && name == "insert" {
                let lv = self.lvalue(recv)?;
                let vals = self.args_ordered(args, None)?;
                if let Expr::Path(p) = recv {
                    if p.len() == 1 {
                        self.arrlen.remove(&lv);
                        self.env.insert(p[0].clone(), Rg::TOP);
                    }
                }
                let c = (**et).clone().c();
                let tmp = self.fresh("insv");
                self.pre.push(format!("{c} {tmp} = {};", vals[1]));
                self.pre.push(format!(
                    "krt_arr_insert(&{lv}, (int64_t)({}), &{tmp}, (int64_t)sizeof({c}));",
                    vals[0]
                ));
                return Ok("((void)0)".to_string());
            }
            if args.len() == 1 && name == "remove" {
                let lv = self.lvalue(recv)?;
                let i = self.ex(&args[0])?;
                if let Expr::Path(p) = recv {
                    if p.len() == 1 {
                        self.arrlen.remove(&lv);
                        self.env.insert(p[0].clone(), Rg::TOP);
                    }
                }
                let c = (**et).clone().c();
                let tmp = self.fresh("rmv");
                self.pre.push(format!("{c} {tmp};"));
                self.pre.push(format!(
                    "krt_arr_remove(&{lv}, (int64_t)({i}), &{tmp}, (int64_t)sizeof({c}));"
                ));
                return Ok(tmp);
            }
            if args.is_empty() && (name == "pop" || name == "clear") {
                let lv = self.lvalue(recv)?;
                if let Expr::Path(p) = recv {
                    if p.len() == 1 {
                        self.arrlen.remove(&lv);
                        self.env.insert(p[0].clone(), Rg::TOP);
                    }
                }
                if name == "clear" {
                    self.pre.push(format!("krt_arr_clear(&{});", lv));
                    return Ok("((void)0)".to_string());
                }
                let c = (**et).clone().c();
                let tmp = self.fresh("pop");
                self.pre.push(format!(
                    "{c} {tmp} = (*(({c}*)krt_arr_pop(&{lv}, (int64_t)sizeof({c}))));"
                ));
                return Ok(tmp);
            }
        }
        if let Some(base) = match &rt {
            Ty::Struct(t) => Some(t.as_str()),
            Ty::Ref(inner) => match &**inner {
                Ty::Struct(t) => Some(t.as_str()),
                _ => None,
            },
            _ => None,
        } {
            if base == "App" || base == "Canvas" {
                return self.ui_method(&rt, recv, name, args);
            }
        }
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
        let vals = self.args_ordered(args, pty.as_ref())?;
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
            // Inlined rather than a helper: `ends_with` is one comparison and the empty needle
            // falls out of it (a suffix of length zero is a suffix, which is Rust's answer).
            (Ty::Str, "ends_with") => format!(
                "(strlen({0}) >= strlen({1}) && strcmp({0} + strlen({0}) - strlen({1}), {1}) == 0)",
                r, a0
            ),
            (Ty::Str, "find") => format!("krt_str_find({}, {})", r, a0),
            (Ty::Str, "replace") => format!(
                "krt_str_replace({}, {}, {})",
                r,
                a0,
                vals.get(1).cloned().unwrap_or_default()
            ),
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
            (Ty::Arr(_), "len") => format!("{}.n", r),
            // A `bytes` counts its own count word, not `strlen`, for the reason `8 § 19` gives:
            // a buffer holds NUL bytes and `strlen` would stop at the first one. The builtin
            // `len(b)` already took this route (`krt_bytes_len`); `.len()` is the same question
            // spelled as a method, and it refused here while the interpreter and the direct
            // backend both answered (`12 § 8.62`).
            (Ty::Bytes, "len") => format!("krt_bytes_len({})", r),
            (Ty::Arr(e), "join") => match &*e {
                // A number array joins its decimals, not the addresses of its words: the
                // elements are the same text `{}` prints, one allocation each and then the
                // same joiner a `[str]` uses (`12 § 8.58`).
                Ty::I64 => format!("krt_join_i64({}.p, {}.n, {})", r, r, a0),
                Ty::F64 => format!("krt_join_f64({}.p, {}.n, {})", r, r, a0),
                _ => format!("krt_join((const char* const*){}.p, {}.n, {})", r, r, a0),
            },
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
                    if let Ty::Struct(n) = &ty {
                        // `Color` and `Rect` are the two runtime types that are *values*: the
                        // runtime declares them and the runtime renders them, so the slot is an
                        // ordinary `krt_put_s` of `krt_show_nv_…` (`12 § 8.113`). What is left
                        // under this branch is a handle — `App`, `Canvas` — whose C type is
                        // already an address and whose `karat run` rendering is a `<…>` form; a
                        // crate that holds one is a `ui` crate, which this backend refuses before
                        // it gets here (`12 § 8.8`, `§ 8.23`).
                        if native_ty(n).is_some()
                            && !matches!(n.as_str(), "Color" | "Rect")
                        {
                            return err(format!(
                                "`{{}}` on a `{n}`: this runtime type is a handle, and a handle \
                                 has no rendering in the `c` backend; `karat run` prints it as a \
                                 `<…>` form (docs/12 § 8.8)"
                            ));
                        }
                    }
                    // `12 § 8.111`: a slot's own side effects run *here* — between the text
                    // before it and the text after it — and its value is read here too. Without
                    // this the statements sat above every `fputs`, so an argument that mutated
                    // something printed its digits before the literal that preceded it.
                    let val = if self.pre.is_empty() {
                        val
                    } else {
                        for p in self.pre.drain(..) {
                            lines.push(p);
                        }
                        if matches!(ty, Ty::Unit) || val.starts_with('&') || val.starts_with("(*(") {
                            val
                        } else {
                            let t = self.fresh("slot");
                            let c = ty.c();
                            lines.push(format!("{c} {t} = {val};"));
                            t
                        }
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
                // The declaration goes to `pre` *after* the lines are built, and that order is
                // the fix for a defect v1.30's slot-hoisting introduced: a slot drains `pre` into
                // its own position, so a declaration pushed before the first slot was emitted
                // *after* the literal text that preceded it — `krt_buf_str(&buf, "in a format! ")`
                // on the line above `krt_buf buf;`, which `cc` answers with `undeclared`
                // (`12 § 8.114`). Nothing had exercised `format!` with text before a slot until
                // v1.32's colour rendering needed one.
                let lines = self.macro_call_slots(args, Some(&buf), false)?;
                self.pre.push(format!("krt_buf {}; krt_buf_init(&{});", buf, buf));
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
                // `Color::WHITE` — a constant the crate wrote as `Type::NAME` (`12 § 8.64`).
                if let Some((t, _, _, _)) = ui_const_ty(&p.join("::")) {
                    return Ok(Ty::Struct(t.to_string()));
                }
                if let Some((t, _)) = self.consts.get(&p.join("::")) {
                    return Ok(t.clone());
                }
                return err(format!("cannot infer the type of `{}`", p.join("::")));
            }
            Expr::Call(callee, args) => {
                // A call through a value: the callee is a local of function type, and the
                // annotation its closure carries is the only signature there is (`12 § 8.116`).
                if let Expr::Path(p) = &**callee {
                    if p.len() == 1 {
                        if let Some((Ty::Fn(r, _), _)) = self.lookup(&p[0]) {
                            return Ok(*r);
                        }
                    }
                }
                match &**callee {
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
                        // A socket is a number in both engines (`12 § 8.81`).
                        "tcp_listen" | "tcp_listen6" | "tcp_connect" | "tcp_connect6"
                        | "tcp_accept" | "tcp_read" | "tcp_write" | "tcp_close" => Ty::I64,
                        "par_run" | "gpu_run" => Ty::I64,
                        "thread_start" | "thread_join" => Ty::I64,
            "chan_new" | "chan_send" | "chan_recv" => Ty::I64,
            "tls_new" | "tls_set" | "tls_get" => Ty::I64,
            "heap_new" | "heap_push" | "heap_len" | "heap_at" => Ty::I64,
            "sched_new" | "sched_submit" | "sched_wait" | "sched_stop" => Ty::I64,
                        "args" => Ty::Arr(Box::new(Ty::Str)),
                        "zeros" => Ty::Arr(Box::new(Ty::I64)),
                        other => return err(format!("cannot infer the type of `{other}()`")),
                    },
                },
                Expr::Path(p) if p.len() == 2 => {
                    let key = format!("{}::{}", p[0], p[1]);
                    if let Some(t) = ui_static_ty(&key) {
                        return Ok(t);
                    }
                    match self.assoc.get(&key) {
                        Some(t) => t.clone(),
                        None => return err(format!("cannot infer the type of `{key}()`")),
                    }
                }
                _ => return err("cannot infer the type of this call"),
                }
            },
            Expr::Method(recv, name, _args) => {
                let rt = self.ty(recv)?;
                if let Some(t) = ui_method_ty(&rt, name) {
                    return Ok(t);
                }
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
                    // A function pointer has no methods: the value *is* the function, so a call
                    // through it is a call and not a method (`12 § 8.116`).
                    Ty::Fn(..) => return err(format!("a function pointer has no method `{name}`")),
                    Ty::Str => match name.as_str() {
                        "len" => Ty::I64,
                        "to_string" | "to_upper" | "to_lower" | "trim" | "repeat" => Ty::Str,
                        // `ends_with` was named here since this table existed and lowered by
                        // neither engine until v1.33: a table that answers for a method the
                        // backend then refuses is the same species of defect as `§ 8.113`'s
                        // typedef (`12 § 8.115`).
                        "contains" | "starts_with" | "ends_with" => Ty::Bool,
                        "find" => Ty::I64,
                        "replace" => Ty::Str,
                        "parse" => Ty::I64,
                        "split" => Ty::Arr(Box::new(Ty::Str)),
                        _ => return err(format!("cannot infer the type of `str::{name}`")),
                    },
                    // `pop` answers the element type, which is why it is the one array method
                    // whose type cannot be written without the receiver's (`12 § 8.110`).
                    Ty::Arr(e) => match name.as_str() {
                        "join" => Ty::Str,
                        "len" => Ty::I64,
                        "push" => Ty::Unit,
                        "clear" => Ty::Unit,
                        "pop" => (**e).clone(),
                        "insert" => Ty::Unit,
                        "remove" => (**e).clone(),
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
                    // The fields a native type has are the fields the runtime's C struct has
                    // (`12 § 8.23`); they are not in `fields`, because no crate spells them.
                    Ty::Struct(t) if native_field(&t, f).is_some() => {
                        native_field(&t, f).unwrap()
                    }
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
            Expr::Index(b, _) => self.elem_of(b)?,
            Expr::If(_, th, _) => self.tail_ty(th)?.unwrap_or(Ty::Unit),
            Expr::Macro(name, _) => {
                let short = name.rsplit("::").next().unwrap_or(name);
                if short == "format" {
                    Ty::Str
                } else {
                    Ty::Unit
                }
            }
            Expr::Closure(params, ret, _body) => {
                let mut pt = Vec::new();
                for (n, t) in params {
                    let Some(text) = t.as_deref() else {
                        return err(format!(
                            "cannot infer the type of this closure: annotate `{n}`'s type \
                             (`12 § 8.116`)"
                        ));
                    };
                    let Some(t) = Self::closure_ty(text) else {
                        return err(format!(
                            "a closure parameter of type `{text}`: the backend knows `i64`, \
                             `f64`, `bool`, `str` and `()` (`12 § 8.116`)"
                        ));
                    };
                    pt.push(t);
                }
                let Some(text) = ret.as_deref() else {
                    return err(
                        "cannot infer the type of this closure: annotate its return type \
                         (`12 § 8.116`)",
                    );
                };
                let Some(rt) = Self::closure_ty(text) else {
                    return err(format!(
                        "a closure returning `{text}`: the backend knows `i64`, `f64`, `bool`, \
                         `str` and `()` (`12 § 8.116`)"
                    ));
                };
                Ty::Fn(Box::new(rt), pt)
            }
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
        Ty::Bool => format!("krt_bool_str({val})"),
        Ty::Bytes => format!("krt_show_bytes({val})"),
        Ty::Arr(e) => match arr_kind(e) {
            Ok(k) => format!("krt_show_{k}_arr({val})"),
            // An element kind the renderer does not name stays as it was: `{}` on it is then a
            // `cc` error, which is loud and local rather than a silent address.
            Err(_) => val.to_string(),
        },
        Ty::Struct(n) if native_ty(n).is_none() => format!("krt_show_S_{n}({val})"),
        // The two runtime types that are values have the runtime's printer, and it is named for
        // the runtime so a crate's own `struct Color` keeps `krt_show_S_Color` (`12 § 8.113`).
        Ty::Struct(n) => match n.as_str() {
            "Color" => format!("krt_show_nv_Color({val})"),
            "Rect" => format!("krt_show_nv_Rect({val})"),
            _ => val.to_string(),
        },
        _ => val.to_string(),
    }
}

/// The one C statement that appends a value of type `t` (the expression `v`) to the string builder
/// `b` a struct's rendering owns. The scalar kinds go to their own printer; a block, an array and
/// a buffer go to the whole-value rendering of that kind, which is what makes a nested struct and
/// an array field print as `karat run` prints them (`12 § 8.50`).
fn show_add(t: &Ty, v: &str) -> R<String> {
    Ok(match t {
        Ty::I64 => format!("krt_buf_i64(&b, {v}, -1, 0);"),
        Ty::F64 => format!("krt_buf_f64(&b, {v}, -1, 0, -1);"),
        Ty::Bool => format!("krt_buf_str(&b, krt_bool_str({v}));"),
        Ty::Str => format!("krt_buf_str(&b, {v});"),
        Ty::Bytes => format!("krt_buf_str(&b, krt_show_bytes({v}));"),
        Ty::Arr(e) => format!("krt_buf_str(&b, krt_show_{}_arr({v}));", arr_kind(e)?),
        Ty::Struct(n) if native_ty(n).is_none() => {
            format!("krt_buf_str(&b, krt_show_S_{n}({v}));")
        }
        // A field that is a runtime *value* — a `Color` in a struct the crate declares — renders
        // with the runtime's printer, so a theme struct prints as `karat run` prints it
        // (`12 § 8.113`). A field that is a handle is the one shape still refused.
        Ty::Struct(n) => match n.as_str() {
            "Color" => format!("krt_buf_str(&b, krt_show_nv_Color({v}));"),
            "Rect" => format!("krt_buf_str(&b, krt_show_nv_Rect({v}));"),
            _ => {
                return err(&format!(
                    "`{{}}` on a struct field of type `{n}`: a handle has no rendering in the \
                     `c` backend (docs/12 § 8.8)"
                ))
            }
        },
        _ => {
            return err(&format!(
                "`{{}}` on a struct field of type `{}`: the `c` backend renders words, doubles, \
                 booleans, strings, buffers, arrays of numbers and strings, and structs",
                t.c()
            ))
        }
    })
}

/// The element kinds the whole-array rendering names: `krt_show_i64_arr`, `krt_show_f64_arr`,
/// `krt_show_str_arr` (`12 § 8.50`).
fn arr_kind(e: &Ty) -> R<&'static str> {
    Ok(match e {
        Ty::I64 => "i64",
        Ty::F64 => "f64",
        Ty::Str => "str",
        _ => {
            return err(&format!(
                "`{{}}` on an array of `{}`: the `c` backend renders arrays of numbers and of strings",
                e.c()
            ))
        }
    })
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
    s.push_str(UI_RUNTIME);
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
/* Before `windows.h`, always: `windows.h` pulls in the old `winsock.h` unless this header's
   guard is already set, and then `WSAStartup` is an undeclared identifier. */
#include <winsock2.h>
#include <ws2tcpip.h>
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

/* One layer of nesting, the rule the evaluator states with its IN_WORKER flag: a `par_run`
   reached inside a `par_run` chunk runs its chunks in place. A pool that spawns pools multiplies
   threads by threads, and a program that asked for `cores()` did not ask for cores squared. */
/* `__thread` where the compiler has it (mingw included, whose `__declspec(thread)` gcc ignores
   with a warning of its own); `__declspec(thread)` only where the compiler is MSVC. One macro,
   because `12 § 8.85` needs the same class for a program's own slots. */
#if defined(_MSC_VER)
#define KRT_THREAD_LOCAL __declspec(thread)
#else
#define KRT_THREAD_LOCAL __thread
#endif
static KRT_THREAD_LOCAL int krt_in_worker;

typedef struct {
    int64_t lo, hi, n, first, last;
    krt_work_fn fn;
    uint64_t sum;   /* unsigned on purpose: the total wraps like `i64` instead of being UB */
} krt_par_job;

static void krt_par_body(krt_par_job* j) {
    uint64_t acc = 0;
    /* This thread is inside a chunk for the length of the loop, so a `par_run` the chunk itself
       reaches is handled in place. Saved and restored rather than cleared: a chunk that calls back
       into this function (through the sequential branch of the nested run) must not unmark the
       thread on its way out. */
    int was_worker = krt_in_worker;
    krt_in_worker = 1;
    for (int64_t i = j->first; i < j->last; i++) {
        int64_t a, b;
        krt_chunk(j->lo, j->hi, j->n, i, &a, &b);
        acc += (uint64_t)j->fn(a, b);
    }
    krt_in_worker = was_worker;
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
    /* A nested run is the caller's own thread: no new threads, no new stack, and the same chunk
       arithmetic. 
 <= 0 already returned, so 
 here is positive and the single job covers
       [0, n) whole (12 § 8.83). */
    if (krt_in_worker) {
        krt_par_job j = { lo, hi, n, 0, n, fn, 0 };
        krt_par_body(&j);
        return (int64_t)j.sum;
    }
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

/* ---- a thread of the program's own (`12 § 8.83`) ---------------------------------------
   `thread_start(work, arg)` makes a thread a value the program holds: the handle is a number,
   `thread_join(h)` waits on it and answers the number `work(arg)` returned. It is not
   `par_run`'s pool — the count is the program's, the argument is one `i64`, and a joined handle
   keeps its answer, so a second join reads the same number instead of "no such thread". The
   table is the host's size and grows: a fixed quota here would be a limit compiled into the
   product (`AGENTS.md` rule 10). */
typedef int64_t (*krt_thr_fn)(int64_t);

typedef struct {
    int64_t state;      /* 0 = never handed out, 1 = running, 2 = joined */
    int64_t value;      /* what `work` returned, valid at state 2 */
    int64_t arg;
    krt_thr_fn fn;
    int started;        /* 1 when the OS really created a thread */
#ifdef _WIN32
    HANDLE h;
#else
    pthread_t h;
#endif
} krt_thr_slot;

static krt_thr_slot* krt_thr_tab;
static int64_t krt_thr_cap;
static int64_t krt_thr_len;

#ifdef _WIN32
static DWORD WINAPI krt_thr_tramp(LPVOID p) {
#else
static void* krt_thr_tramp(void* p) {
#endif
    krt_thr_slot* s = (krt_thr_slot*)p;
    s->value = s->fn(s->arg);
#ifdef _WIN32
    return 0;
#else
    return NULL;
#endif
}

static void krt_thr_grow(void) {
    int64_t cap = krt_thr_cap ? krt_thr_cap * 2 : 64;
    krt_thr_slot* t = (krt_thr_slot*)krt_alloc((size_t)cap * sizeof(krt_thr_slot));
    for (int64_t i = 0; i < cap; i++) {
        if (i < krt_thr_cap) { t[i] = krt_thr_tab[i]; }
        else { t[i].state = 0; t[i].value = 0; t[i].arg = 0; t[i].fn = 0; t[i].started = 0; t[i].h = 0; }
    }
    if (krt_thr_tab) free(krt_thr_tab);
    krt_thr_tab = t;
    krt_thr_cap = cap;
}

static int64_t krt_thread_start(krt_thr_fn fn, int64_t arg) {
    if (krt_thr_len >= krt_thr_cap) krt_thr_grow();
    krt_thr_slot* s = &krt_thr_tab[krt_thr_len];
    s->state = 1; s->value = 0; s->arg = arg; s->fn = fn; s->started = 0; s->h = 0;
    krt_thr_len += 1;
#ifdef _WIN32
    s->h = CreateThread(NULL, 0, krt_thr_tramp, s, 0, NULL);
    if (s->h) s->started = 1;
#else
    if (pthread_create(&s->h, NULL, krt_thr_tramp, s) == 0) s->started = 1;
#endif
    /* A thread the OS refused runs here, now, and its handle is already answerable: the program
       asked for a thread, and a thread whose answer is computed is still that program. */
    if (!s->started) { s->value = fn(arg); s->state = 2; }
    return krt_thr_len;    /* the handle: 1-based, and never reused */
}

static int64_t krt_thread_join(int64_t h) {
    if (h < 1 || h > krt_thr_len) krt_fatal("unknown thread handle");
    krt_thr_slot* s = &krt_thr_tab[h - 1];
    if (s->started) {
#ifdef _WIN32
        WaitForSingleObject(s->h, INFINITE);
        CloseHandle(s->h);
#else
        pthread_join(s->h, NULL);
#endif
        s->started = 0;
        s->h = 0;
    }
    s->state = 2;
    return s->value;
}

/* ---- a channel: the smallest thing one thread can give another (`12 § 8.84`) ----
   `chan_new()` answers a handle, `chan_send(h, v)` appends one number, `chan_recv(h)` blocks until
   there is one. One lock and one condition variable per channel, a ring that doubles when it fills
   (rule 10: a capacity a program can exceed, never one written into a program), and no `chan_close`
   — a program that stops reading leaves its queue to the process, which is what a thread's own
   stack already does when it ends. */
#ifdef _WIN32
typedef CRITICAL_SECTION krt_lock;
typedef CONDITION_VARIABLE krt_cv;
static void krt_lock_init(krt_lock* l) { InitializeCriticalSection(l); }
static void krt_lock_enter(krt_lock* l) { EnterCriticalSection(l); }
static void krt_lock_leave(krt_lock* l) { LeaveCriticalSection(l); }
static void krt_cv_init(krt_cv* c) { InitializeConditionVariable(c); }
static void krt_cv_wait(krt_cv* c, krt_lock* l) { SleepConditionVariableCS(c, l, INFINITE); }
static void krt_cv_wake(krt_cv* c) { WakeConditionVariable(c); }
static void krt_cv_wake_all(krt_cv* c) { WakeAllConditionVariable(c); }
#else
typedef pthread_mutex_t krt_lock;
typedef pthread_cond_t krt_cv;
static void krt_lock_init(krt_lock* l) { pthread_mutex_init(l, NULL); }
static void krt_lock_enter(krt_lock* l) { pthread_mutex_lock(l); }
static void krt_lock_leave(krt_lock* l) { pthread_mutex_unlock(l); }
static void krt_cv_init(krt_cv* c) { pthread_cond_init(c, NULL); }
static void krt_cv_wait(krt_cv* c, krt_lock* l) { pthread_cond_wait(c, l); }
static void krt_cv_wake(krt_cv* c) { pthread_cond_signal(c); }
static void krt_cv_wake_all(krt_cv* c) { pthread_cond_broadcast(c); }
#endif

typedef struct {
    krt_lock lock;
    krt_cv cv;
    int64_t* buf;      /* a ring of `cap` numbers; `head` is the oldest */
    int64_t cap, head, count;
} krt_chan;

static void krt_chan_grow(krt_chan* c) {
    int64_t cap = c->cap ? c->cap * 2 : 64;
    int64_t* b = (int64_t*)krt_alloc((size_t)cap * sizeof(int64_t));
    for (int64_t i = 0; i < c->count; i++) b[i] = c->buf[(c->head + i) % c->cap];
    if (c->buf) free(c->buf);
    c->buf = b; c->cap = cap; c->head = 0;
}

static krt_chan** krt_chan_tab;
static int64_t krt_chan_cap, krt_chan_len;

static int64_t krt_chan_new(void) {
    if (krt_chan_len >= krt_chan_cap) {
        int64_t cap = krt_chan_cap ? krt_chan_cap * 2 : 64;
        krt_chan** t = (krt_chan**)krt_alloc((size_t)cap * sizeof(krt_chan*));
        for (int64_t i = 0; i < krt_chan_len; i++) t[i] = krt_chan_tab[i];
        if (krt_chan_tab) free(krt_chan_tab);
        krt_chan_tab = t; krt_chan_cap = cap;
    }
    krt_chan* c = (krt_chan*)krt_alloc(sizeof(krt_chan));
    c->buf = NULL; c->cap = 0; c->head = 0; c->count = 0;
    krt_lock_init(&c->lock); krt_cv_init(&c->cv);
    krt_chan_tab[krt_chan_len] = c;
    krt_chan_len += 1;
    return krt_chan_len;    /* 1-based, and never reused, like a thread handle */
}

static krt_chan* krt_chan_at(int64_t h) {
    if (h < 1 || h > krt_chan_len) krt_fatal("unknown channel handle");
    return krt_chan_tab[h - 1];
}

static int64_t krt_chan_send(int64_t h, int64_t v) {
    krt_chan* c = krt_chan_at(h);
    krt_lock_enter(&c->lock);
    if (c->count == c->cap) krt_chan_grow(c);
    c->buf[(c->head + c->count) % c->cap] = v;
    c->count += 1;
    krt_lock_leave(&c->lock);
    krt_cv_wake(&c->cv);
    return 0;
}

static int64_t krt_chan_recv(int64_t h) {
    krt_chan* c = krt_chan_at(h);
    krt_lock_enter(&c->lock);
    while (c->count == 0) krt_cv_wait(&c->cv, &c->lock);
    int64_t v = c->buf[c->head];
    c->head = (c->head + 1) % c->cap;
    c->count -= 1;
    krt_lock_leave(&c->lock);
    return v;
}
/* ---- thread-local storage: one slot number, one copy per thread (`12 § 8.85`) ----
   A slot is allocated process-wide and never reused, like a channel handle; the value in it
   belongs to the thread that wrote it. `tls_get` on a slot this thread has never written answers
   0 — a program that needs "unset" to differ from 0 writes something else first, because one
   number per call is all this runtime has. The storage grows by doubling from 16, per thread, so
   how many slots a program takes does not matter (rule 10). */
/* The slot count is the one word two threads may hold at once: `tls_new` is an interlocked
   increment, so a slot may be taken from any thread. The reads below are plain loads, and the
   worst a race there can do is answer "unknown thread-local slot" for a handle another thread
   allocated in the same instant — a diagnostic, not a wrong value. */
static volatile int64_t krt_tls_slots;
static KRT_THREAD_LOCAL int64_t* krt_tls_vals;
static KRT_THREAD_LOCAL int64_t krt_tls_cap;

static void krt_tls_ensure(int64_t n) {
    if (n <= krt_tls_cap) return;
    int64_t cap = krt_tls_cap ? krt_tls_cap : 16;
    while (cap < n) cap *= 2;
    int64_t* b = (int64_t*)krt_alloc((size_t)cap * (int64_t)sizeof(int64_t));
    for (int64_t i = 0; i < cap; i++) b[i] = 0;
    for (int64_t i = 0; i < krt_tls_cap; i++) b[i] = krt_tls_vals[i];
    if (krt_tls_vals) free(krt_tls_vals);
    krt_tls_vals = b; krt_tls_cap = cap;
}

static int64_t krt_tls_new(void) {
#ifdef _WIN32
    return (int64_t)InterlockedIncrement64((volatile LONG64*)&krt_tls_slots);
#else
    return __atomic_add_fetch(&krt_tls_slots, 1, __ATOMIC_RELAXED);
#endif
}

static int64_t krt_tls_set(int64_t h, int64_t v) {
    if (h < 1 || h > krt_tls_slots) krt_fatal("unknown thread-local slot");
    krt_tls_ensure(h);
    krt_tls_vals[h - 1] = v;
    return 0;
}

static int64_t krt_tls_get(int64_t h) {
    if (h < 1 || h > krt_tls_slots) krt_fatal("unknown thread-local slot");
    if (h > krt_tls_cap) return 0;
    return krt_tls_vals[h - 1];
}
/* ---- a heap two threads can name: one block, one lock, one length (`12 § 8.86`) ----
   `heap_new` answers a handle that is never reused, `heap_push` appends one i64 and answers the
   new length, `heap_len` answers what the block holds and `heap_at` reads one element. The block
   doubles from 8 under a lock the handle owns, so two threads pushing at the same moment both
   land and the length counts both — a capacity a program cannot exceed is exactly what rule 10
   forbids. There is no `heap_free`, for the reason `§ 8.84` gave a channel: a block no program can
   see is a block the process reclaims when it ends. The handle table is guarded by a spin word
   rather than a lock, because the table is touched only while a heap is being created. */
typedef struct { krt_lock lock; int64_t* buf; int64_t len; int64_t cap; } krt_heap;

static krt_heap** krt_heaps;
static int64_t krt_heap_cap;
static int64_t krt_heap_n;
/* One spin word for both handle tables (heaps and schedulers): they are touched only while a
   handle is being created, so a word is enough and a lock would be a lock nothing contends for. */
static volatile int64_t krt_tab_guard;

static void krt_tab_take(void) {
#ifdef _WIN32
    while (InterlockedCompareExchange64((volatile LONG64*)&krt_tab_guard, 1, 0) != 0) { }
#else
    while (__sync_lock_test_and_set(&krt_tab_guard, 1)) { }
#endif
}

static void krt_tab_drop(void) {
#ifdef _WIN32
    InterlockedExchange64((volatile LONG64*)&krt_tab_guard, 0);
#else
    __sync_lock_release(&krt_tab_guard);
#endif
}

static krt_heap* krt_heap_of(int64_t h) {
    if (h < 1 || h > krt_heap_n) krt_fatal("unknown heap handle");
    return krt_heaps[h - 1];
}

static int64_t krt_heap_new(void) {
    krt_tab_take();
    if (krt_heap_n == krt_heap_cap) {
        int64_t cap = krt_heap_cap ? krt_heap_cap : 8;
        while (cap <= krt_heap_n) cap *= 2;
        krt_heap** t = (krt_heap**)krt_alloc((size_t)cap * (int64_t)sizeof(krt_heap*));
        for (int64_t i = 0; i < cap; i++) t[i] = NULL;
        for (int64_t i = 0; i < krt_heap_n; i++) t[i] = krt_heaps[i];
        if (krt_heaps) free(krt_heaps);
        krt_heaps = t; krt_heap_cap = cap;
    }
    krt_heap* b = (krt_heap*)krt_alloc((int64_t)sizeof(krt_heap));
    b->len = 0; b->cap = 8;
    b->buf = (int64_t*)krt_alloc((size_t)8 * (int64_t)sizeof(int64_t));
    for (int64_t i = 0; i < 8; i++) b->buf[i] = 0;
    krt_lock_init(&b->lock);
    krt_heaps[krt_heap_n] = b;
    krt_heap_n += 1;
    int64_t h = krt_heap_n;
    krt_tab_drop();
    return h;
}

static int64_t krt_heap_push(int64_t h, int64_t v) {
    krt_heap* b = krt_heap_of(h);
    krt_lock_enter(&b->lock);
    if (b->len == b->cap) {
        int64_t cap = b->cap * 2;
        int64_t* t = (int64_t*)krt_alloc((size_t)cap * (int64_t)sizeof(int64_t));
        for (int64_t i = 0; i < cap; i++) t[i] = 0;
        for (int64_t i = 0; i < b->len; i++) t[i] = b->buf[i];
        free(b->buf);
        b->buf = t; b->cap = cap;
    }
    b->buf[b->len] = v;
    b->len += 1;
    int64_t n = b->len;
    krt_lock_leave(&b->lock);
    return n;
}

static int64_t krt_heap_len(int64_t h) {
    krt_heap* b = krt_heap_of(h);
    krt_lock_enter(&b->lock);
    int64_t n = b->len;
    krt_lock_leave(&b->lock);
    return n;
}

static int64_t krt_heap_get(int64_t h, int64_t i) {
    krt_heap* b = krt_heap_of(h);
    krt_lock_enter(&b->lock);
    if (i < 0 || i >= b->len) {
        krt_lock_leave(&b->lock);
        krt_fatal("heap index out of range");
    }
    int64_t v = b->buf[i];
    krt_lock_leave(&b->lock);
    return v;
}
/* ---- a scheduler: jobs a program hands to threads it did not start (`12 § 8.87`) ----
   `sched_new(n)` starts `n` worker threads (`n <= 0` means this machine's cores), `sched_submit`
   appends one (function, argument) pair, `sched_wait` waits until every submitted job has finished
   and answers how many finished since the last wait, and `sched_stop` drains the queue and joins
   the workers. The queue doubles from 64 under the scheduler's own lock, and the length of the
   queue is the only thing the lock is for — rule 10, once more. A job's answer is not the
   scheduler's to keep: a program that wants one writes it into a heap handle (`§ 8.86`) or a
   channel (`§ 8.84`), which is what those two are for. */
typedef int64_t (*krt_job_fn)(int64_t);

typedef struct {
    krt_lock lock;
    krt_cv job_cv;     /* the workers wait here for work */
    krt_cv idle_cv;    /* `sched_wait` waits here for the last job to finish */
    krt_job_fn* fns;
    int64_t* args;
    int64_t cap, head, count;
    int64_t live;      /* submitted and not yet finished */
    int64_t done;      /* finished since the last `sched_wait` */
    int64_t stop;
    int64_t workers;
#ifdef _WIN32
    HANDLE* th;
#else
    pthread_t* th;
#endif
} krt_sched;

static krt_sched** krt_scheds;
static int64_t krt_sched_cap;
static int64_t krt_sched_n;

static krt_sched* krt_sched_of(int64_t h) {
    if (h < 1 || h > krt_sched_n) krt_fatal("unknown scheduler handle");
    return krt_scheds[h - 1];
}

static void krt_sched_work(krt_sched* s) {
    for (;;) {
        krt_lock_enter(&s->lock);
        while (s->count == 0 && !s->stop) krt_cv_wait(&s->job_cv, &s->lock);
        if (s->count == 0) { krt_lock_leave(&s->lock); return; }
        int64_t i = s->head;
        krt_job_fn f = s->fns[i];
        int64_t a = s->args[i];
        s->head = (s->head + 1) % s->cap;
        s->count -= 1;
        krt_lock_leave(&s->lock);
        f(a);
        krt_lock_enter(&s->lock);
        s->live -= 1;
        s->done += 1;
        if (s->live == 0) krt_cv_wake_all(&s->idle_cv);
        krt_lock_leave(&s->lock);
    }
}

#ifdef _WIN32
static DWORD WINAPI krt_sched_thread(LPVOID p) { krt_sched_work((krt_sched*)p); return 0; }
#else
static void* krt_sched_thread(void* p) { krt_sched_work((krt_sched*)p); return NULL; }
#endif

static int64_t krt_sched_new(int64_t n) {
    if (n <= 0) n = krt_cores();
    krt_sched* s = (krt_sched*)krt_alloc((int64_t)sizeof(krt_sched));
    krt_lock_init(&s->lock);
    krt_cv_init(&s->job_cv);
    krt_cv_init(&s->idle_cv);
    s->cap = 64;
    s->head = 0; s->count = 0; s->live = 0; s->done = 0; s->stop = 0; s->workers = 0;
    s->fns = (krt_job_fn*)krt_alloc((size_t)s->cap * sizeof(krt_job_fn));
    s->args = (int64_t*)krt_alloc((size_t)s->cap * sizeof(int64_t));
    for (int64_t i = 0; i < s->cap; i++) { s->fns[i] = NULL; s->args[i] = 0; }
#ifdef _WIN32
    s->th = (HANDLE*)krt_alloc((size_t)n * sizeof(HANDLE));
#else
    s->th = (pthread_t*)krt_alloc((size_t)n * sizeof(pthread_t));
#endif
    for (int64_t i = 0; i < n; i++) {
#ifdef _WIN32
        HANDLE h = CreateThread(NULL, 0, krt_sched_thread, s, 0, NULL);
        if (h) { s->th[s->workers] = h; s->workers += 1; }
#else
        pthread_t t;
        if (pthread_create(&t, NULL, krt_sched_thread, s) == 0) { s->th[s->workers] = t; s->workers += 1; }
#endif
    }
    /* A worker the OS refused is a job the submitting thread runs itself — the rule `krt_par_run`
       already uses — so `workers` counts the threads that really exist, and zero is a legal count. */
    krt_tab_take();
    if (krt_sched_n == krt_sched_cap) {
        int64_t cap = krt_sched_cap ? krt_sched_cap : 8;
        while (cap <= krt_sched_n) cap *= 2;
        krt_sched** t = (krt_sched**)krt_alloc((size_t)cap * (int64_t)sizeof(krt_sched*));
        for (int64_t i = 0; i < cap; i++) t[i] = NULL;
        for (int64_t i = 0; i < krt_sched_n; i++) t[i] = krt_scheds[i];
        if (krt_scheds) free(krt_scheds);
        krt_scheds = t; krt_sched_cap = cap;
    }
    krt_scheds[krt_sched_n] = s;
    krt_sched_n += 1;
    int64_t h = krt_sched_n;
    krt_tab_drop();
    return h;
}

static int64_t krt_sched_submit(int64_t h, krt_job_fn f, int64_t a) {
    krt_sched* s = krt_sched_of(h);
    krt_lock_enter(&s->lock);
    if (s->count == s->cap) {
        int64_t cap = s->cap * 2;
        krt_job_fn* nf = (krt_job_fn*)krt_alloc((size_t)cap * sizeof(krt_job_fn));
        int64_t* na = (int64_t*)krt_alloc((size_t)cap * sizeof(int64_t));
        for (int64_t i = 0; i < cap; i++) { nf[i] = NULL; na[i] = 0; }
        for (int64_t i = 0; i < s->count; i++) {
            int64_t j = (s->head + i) % s->cap;
            nf[i] = s->fns[j];
            na[i] = s->args[j];
        }
        free(s->fns); free(s->args);
        s->fns = nf; s->args = na; s->cap = cap; s->head = 0;
    }
    int64_t i = (s->head + s->count) % s->cap;
    s->fns[i] = f; s->args[i] = a;
    s->count += 1;
    s->live += 1;
    int64_t alone = s->workers == 0;
    krt_lock_leave(&s->lock);
    if (!alone) { krt_cv_wake(&s->job_cv); return 0; }
    /* No worker exists: this thread is the worker. */
    krt_lock_enter(&s->lock);
    int64_t j = s->head;
    krt_job_fn g = s->fns[j];
    int64_t b = s->args[j];
    s->head = (s->head + 1) % s->cap;
    s->count -= 1;
    krt_lock_leave(&s->lock);
    g(b);
    krt_lock_enter(&s->lock);
    s->live -= 1;
    s->done += 1;
    if (s->live == 0) krt_cv_wake_all(&s->idle_cv);
    krt_lock_leave(&s->lock);
    return 0;
}

static int64_t krt_sched_wait(int64_t h) {
    krt_sched* s = krt_sched_of(h);
    krt_lock_enter(&s->lock);
    while (s->live != 0) krt_cv_wait(&s->idle_cv, &s->lock);
    int64_t n = s->done;
    s->done = 0;
    krt_lock_leave(&s->lock);
    return n;
}

static int64_t krt_sched_stop(int64_t h) {
    krt_sched* s = krt_sched_of(h);
    krt_lock_enter(&s->lock);
    s->stop = 1;
    krt_lock_leave(&s->lock);
    krt_cv_wake_all(&s->job_cv);
    for (int64_t k = 0; k < s->workers; k++) {
#ifdef _WIN32
        if (s->th[k]) { WaitForSingleObject(s->th[k], INFINITE); CloseHandle(s->th[k]); }
#else
        if (s->th[k]) pthread_join(s->th[k], NULL);
#endif
        s->th[k] = 0;
    }
    s->workers = 0;
    return 0;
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

/* One element more, which needs room: the buffer doubles, and the length and capacity words are
   the only state that moves. Two callers need this (`push` at the end, `insert` in the middle),
   and both must see the same growth rule or a vector would have two capacities depending on how
   it was filled (`12 § 8.21`, `12 § 8.112`). */
static void krt_arr_grow(krt_arr* a, int64_t esz) {
    int64_t cap = a->c > 0 ? a->c * 2 : 4;
    void* p = malloc((size_t)cap * (size_t)esz);
    if (!p) krt_fatal("out of memory in `push`");
    if (a->n > 0) memcpy(p, a->p, (size_t)a->n * (size_t)esz);
    free((void*)(uintptr_t)a->p);
    a->p = p;
    a->c = cap;
}

/* `v.push(x)`: one element at the end, doubling the buffer when it is full. The doubling is why
   the capacity is in the struct rather than inferred: `n` pushes cost `n` copies, not `n²`, and a
   physics demo pushes tens of thousands of vectors into a trajectory (`12 § 8.21`). */
static void krt_arr_push(krt_arr* a, const void* src, int64_t esz) {
    if (a->n >= a->c) krt_arr_grow(a, esz);
    memcpy((char*)(uintptr_t)a->p + a->n * (int64_t)esz, src, (size_t)esz);
    a->n += 1;
}

/* `v.insert(i, x)`: one element in the middle, and everything from `i` moves up by one slot
   (`12 § 8.112`). The bound is `0 <= i <= n` — `i == n` is an append and takes the same path —
   and anything else is the index obligation `12 § 8.7`, so it answers that obligation's sentence
   with its own two numbers rather than a new code. */
static void krt_arr_insert(krt_arr* a, int64_t i, const void* src, int64_t esz) {
    if (i < 0 || i > a->n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a->n);
        fflush(stderr);
        exit(70);
    }
    if (a->n >= a->c) krt_arr_grow(a, esz);
    char* p = (char*)(uintptr_t)a->p;
    memmove(p + (i + 1) * esz, p + i * esz, (size_t)(a->n - i) * (size_t)esz);
    memcpy(p + i * esz, src, (size_t)esz);
    a->n += 1;
}

/* `v.remove(i)`: the element at `i` comes out and the tail moves down one slot. The element is
   copied into the caller's slot *before* the shift, because after it the slot holds its
   neighbour — which is the whole reason this takes an `out` pointer rather than answering one
   like `pop` does: any width comes out intact, a struct included (`12 § 8.112`). */
static void krt_arr_remove(krt_arr* a, int64_t i, void* out, int64_t esz) {
    if (i < 0 || i >= a->n) {
        fprintf(stderr, "error[E-0700]: index %lld is out of bounds for length %lld\n",
                (long long)i, (long long)a->n);
        fflush(stderr);
        exit(70);
    }
    char* p = (char*)(uintptr_t)a->p;
    memcpy(out, p + i * esz, (size_t)esz);
    memmove(p + i * esz, p + (i + 1) * esz, (size_t)(a->n - i - 1) * (size_t)esz);
    a->n -= 1;
}

/* `v.pop()`: the last element, and the length drops by one (`12 § 8.110`). The element stays in
   the buffer, so the pointer handed back is still readable — it is the *length* that moved. An
   empty array is the read at `n - 1`, i.e. `a[i]` with `i < 0`, and it traps with the same
   sentence the index check does, because the interpreter settled that this is not a question
   with an answer. */
static const void* krt_arr_pop(krt_arr* a, int64_t esz) {
    if (a->n <= 0) {
        fprintf(stderr, "error[E-0700]: index -1 is out of bounds for length 0\n");
        fflush(stderr);
        exit(70);
    }
    a->n -= 1;
    return (const char*)(uintptr_t)a->p + a->n * esz;
}

/* `v.clear()`: the length word goes to zero and the capacity stays, so a `clear` then a `push`
   does not reallocate — `12 § 8.110`. */
static void krt_arr_clear(krt_arr* a) { a->n = 0; }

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
    /* `01 § 19` says `n` *zero* bytes, and the allocator hands out recycled memory: without
       this the buffer's first bytes are whatever the previous occupant left. `no-os.ps1` found
       it — two builds of one crate differed at byte 2 of the image, three bytes of a freed
       source buffer (`12 § 8.102`). */
    memset(p + 1, 0, (size_t)n);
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

/* ---- sockets (`docs/12 § 8.81`) --------------------------------------------------------
   Eight functions, and the same handle table the interpreter keeps: a socket is an `int64_t`
   the program cannot forge, an `accept` answers a new one, a `close` forgets one, and a handle
   that was never handed out is a runtime error naming it rather than a bad file descriptor.
   Loopback only, because a program that talks to itself is a test that runs on a machine with
   no network; a routable address and a family argument are `__ws`'s business (`12 § 8.73`).
   The table grows and handles are never reused, so no count of sockets is a count the product
   decided (`AGENTS.md` rule 10). */
#if defined(_WIN32)
static uint64_t* krt_sock_tab = NULL;
static int64_t krt_sock_cap = 0;
static int64_t krt_sock_next = 1;
static int krt_sock_up = 0;

static int krt_sock_start(void) {
    WSADATA w;
    if (krt_sock_up) return 1;
    if (WSAStartup(MAKEWORD(2, 2), &w) != 0) return 0;
    krt_sock_up = 1;
    return 1;
}

static void krt_sock_no(int64_t h, const char* what) {
    fflush(stdout);
    fprintf(stderr, "error: runtime: `%lld` is not %s\n", (long long)h, what);
    exit(1);
}

static int64_t krt_sock_put(uint64_t fd) {
    int64_t h = krt_sock_next;
    if (h >= krt_sock_cap) {
        int64_t cap = krt_sock_cap ? krt_sock_cap * 2 : 8;
        uint64_t* t = (uint64_t*)realloc(krt_sock_tab, (size_t)(cap + 1) * sizeof(uint64_t));
        int64_t i;
        if (!t) krt_fatal("sockets: out of memory for the handle table");
        for (i = 0; i <= cap; i++) t[i] = 0;
        krt_sock_tab = t;
        krt_sock_cap = cap;
    }
    krt_sock_tab[h] = fd;
    krt_sock_next = h + 1;
    return h;
}

/* The `0` in the table is "no socket", and no SOCKET value is 0 on Windows, so one word can
   hold both "which socket" and "closed". */
static uint64_t krt_sock_of(int64_t h) {
    if (h < 1 || h >= krt_sock_next) return 0;
    return krt_sock_tab[h];
}

static struct sockaddr_storage krt_sock_addr(int64_t port, int64_t v6, int* len) {
    struct sockaddr_storage ss;
    memset(&ss, 0, sizeof(ss));
    if (v6) {
        struct sockaddr_in6* a6 = (struct sockaddr_in6*)&ss;
        a6->sin6_family = AF_INET6;
        a6->sin6_port = htons((unsigned short)port);
        a6->sin6_addr.s6_addr[0] = 0;
        a6->sin6_addr.s6_addr[15] = 1;   /* ::1 */
        *len = (int)sizeof(*a6);
    } else {
        struct sockaddr_in* a4 = (struct sockaddr_in*)&ss;
        a4->sin_family = AF_INET;
        a4->sin_port = htons((unsigned short)port);
        a4->sin_addr.s_addr = htonl(0x7F000001u);   /* 127.0.0.1 */
        *len = (int)sizeof(*a4);
    }
    return ss;
}

static void krt_sock_port_check(int64_t port) {
    if (port < 0 || port > 65535) {
        fflush(stdout);
        fprintf(stderr, "error: runtime: port %lld is not in 0..=65535\n", (long long)port);
        exit(1);
    }
}

static int64_t krt_tcp_listen(int64_t port, int64_t v6) {
    int len = 0;
    struct sockaddr_storage ss;
    SOCKET s;
    int on = 1;
    krt_sock_port_check(port);
    if (!krt_sock_start()) return 0;
    ss = krt_sock_addr(port, v6, &len);
    s = socket(v6 ? AF_INET6 : AF_INET, SOCK_STREAM, 0);
    if (s == INVALID_SOCKET) return 0;
    /* A test that runs twice in a row must not fail because the last run's connection is in
       TIME_WAIT, so every listener is reusable. */
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, (const char*)&on, sizeof(on));
    if (bind(s, (const struct sockaddr*)&ss, len) != 0 ||
        listen(s, 16) != 0) {
        closesocket(s);
        return 0;
    }
    return krt_sock_put((uint64_t)s);
}

static int64_t krt_tcp_connect(int64_t port, int64_t v6) {
    int len = 0;
    struct sockaddr_storage ss;
    SOCKET s;
    krt_sock_port_check(port);
    if (!krt_sock_start()) return 0;
    ss = krt_sock_addr(port, v6, &len);
    s = socket(v6 ? AF_INET6 : AF_INET, SOCK_STREAM, 0);
    if (s == INVALID_SOCKET) return 0;
    if (connect(s, (const struct sockaddr*)&ss, len) != 0) {
        closesocket(s);
        return 0;
    }
    return krt_sock_put((uint64_t)s);
}

static int64_t krt_tcp_accept(int64_t h) {
    SOCKET s = (SOCKET)krt_sock_of(h);
    SOCKET c;
    if (!s) krt_sock_no(h, "a listening socket");
    c = accept(s, NULL, NULL);
    if (c == INVALID_SOCKET) return 0;
    return krt_sock_put((uint64_t)c);
}

/* One read, never more than `n` and never more than `len(buf)`: what one `recv` returned. The
   count is the answer, 0 is the peer closing, -1 is an error — the same three answers the
   interpreter gives, because a program that frames its own messages has to tell them apart. */
static int64_t krt_tcp_read(int64_t h, krt_bytes b, int64_t n) {
    SOCKET s = (SOCKET)krt_sock_of(h);
    int64_t len, got;
    if (!s) krt_sock_no(h, "a connected socket");
    len = krt_bytes_len(b);
    if (n < 0) n = 0;
    if (n > len) n = len;
    got = recv(s, (char*)b + 8, (int)n, 0);
    if (got == 0) return 0;
    if (got < 0) return -1;
    return (int64_t)got;
}

/* Every byte of `s`, and how many went out. A partial send is a write that finished: that is
   what the count is for. -1 when the send failed. */
static int64_t krt_tcp_write(int64_t h, krt_str s) {
    SOCKET k = (SOCKET)krt_sock_of(h);
    int64_t n = (int64_t)strlen(s);
    int64_t sent = 0;
    if (!k) krt_sock_no(h, "a connected socket");
    while (sent < n) {
        int put = send(k, s + sent, (int)(n - sent), 0);
        if (put <= 0) return -1;
        sent += (int64_t)put;
    }
    return sent;
}

static int64_t krt_tcp_close(int64_t h) {
    uint64_t s = krt_sock_of(h);
    if (!s) return -1;
    krt_sock_tab[h] = 0;
    closesocket((SOCKET)s);
    return 0;
}
#else
static int64_t krt_tcp_listen(int64_t port, int64_t v6) { (void)port; (void)v6; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
static int64_t krt_tcp_connect(int64_t port, int64_t v6) { (void)port; (void)v6; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
static int64_t krt_tcp_accept(int64_t h) { (void)h; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
static int64_t krt_tcp_read(int64_t h, krt_bytes b, int64_t n) { (void)h; (void)b; (void)n; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
static int64_t krt_tcp_write(int64_t h, krt_str s) { (void)h; (void)s; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
static int64_t krt_tcp_close(int64_t h) { (void)h; krt_fatal("sockets: `_WIN32` only so far (docs/12 8.81)"); return 0; }
#endif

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
    static krt_str last = 0;
    static size_t lastlen = 0;
    if (!s || i < 0) return 0;
    if (s != last) { last = s; lastlen = strlen(s); }
    if ((size_t)i >= lastlen) return 0;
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
        /* And the error stream, for the same reason one line up: `eprintln!` on a text-mode stream
           writes 0x0D before every 0x0A, while the direct backend's `WriteFile` and the evaluator
           both write the bytes the program asked for. A program that prints its own diagnostic
           therefore printed 28 bytes through two engines and 29 through this one, and `12 § 8.93`
           compares both streams byte for byte (`12 § 8.11`). */
        _setmode(_fileno(stderr), _O_BINARY);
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
   the header (`12 § 8.22`). */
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

static void krt_f64_disp(char* b, size_t cap, double v);

static char* krt_f64_join_str(double v) {
    char b[96];
    krt_f64_disp(b, sizeof b, v);
    size_t l = strlen(b) + 1;
    char* p = krt_alloc(l);
    memcpy(p, b, l);
    return p;
}

static char* krt_join_i64(const int64_t* xs, int64_t n, krt_str sep) {
    if (n <= 0) return krt_alloc(1);
    const char** ys = (const char**)krt_alloc(sizeof(char*) * (size_t)n);
    for (int64_t i = 0; i < n; i++) ys[i] = krt_i64_str(xs[i]);
    return krt_join(ys, n, sep);
}

static char* krt_join_f64(const double* xs, int64_t n, krt_str sep) {
    if (n <= 0) return krt_alloc(1);
    const char** ys = (const char**)krt_alloc(sizeof(char*) * (size_t)n);
    for (int64_t i = 0; i < n; i++) ys[i] = krt_f64_join_str(xs[i]);
    return krt_join(ys, n, sep);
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

/* `{}` on a double is `fmt_float` in `interp.rs`: an integral value below 1e15 keeps its `.0`,
   so `1.0` does not print as `1`. This is the one sentence three engines have to agree on, and
   it is here rather than in each printer because all three printers call it (`12 § 8.50`). */
static void krt_f64_disp(char* b, size_t cap, double v) {
    if (v == trunc(v) && fabs(v) < 1e15) snprintf(b, cap, "%.1f", v);
    else snprintf(b, cap, "%.15g", v);
}

static void krt_put_f64_f(double v, int64_t width, int64_t align, int64_t prec, FILE* f) {
    char b[96];
    if (prec >= 0) snprintf(b, sizeof b, "%.*f", (int)prec, v);
    else krt_f64_disp(b, sizeof b, v);
    krt_pad_f(b, width, align, 2, f);
}

static void krt_put_f64(double v, int64_t width, int64_t align, int64_t prec) {
    char b[96];
    if (prec >= 0) snprintf(b, sizeof b, "%.*f", (int)prec, v);
    else krt_f64_disp(b, sizeof b, v);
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


/* A literal's length, counted once by the compiler. The printers below used to pass a number beside
   a literal — `krt_buf_add(&b, "Rect { x: ", 10)` — and `11` for a ten-byte string reads one byte
   past it, which printed `Rect { x:           ]` before v1.32's gate saw it (`12 § 8.113`). A
   length that has to be counted by a person is a length that will be counted wrong. */
static void krt_buf_lit(krt_buf* b, const char* s) {
    krt_buf_add(b, s, strlen(s));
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
    else krt_f64_disp(t, sizeof t, v);
    krt_buf_pad(b, t, width, align ? align : 2);
}

static krt_str krt_buf_take(krt_buf* b) { return b->p; }

/* The whole-value renderings `{}` prints, one per element kind: `[1, 2, 3]`, `[a, b]`,
   `[3 bytes]` — the text `karat run` prints for a buffer, never the address of one. A struct's
   rendering is one function per type, written where the type is declared (`12 § 8.50`). */
/* `find` answers a byte offset, or -1 for a needle that is not there: the total answer a program
   can test without a `None` variant, the same shape `byte_at` answers for an index out of range.
   `replace` follows `str::replace`, its empty needle included — `to` before the first byte,
   between every pair, after the last — because the two engines have to print the same text and
   Rust's reading is the one this language's `str` already speaks (`12 § 8.115`). */
static int64_t krt_str_find(krt_str s, krt_str n) {
    const char* hit = strstr(s, n);
    return hit ? (int64_t)(hit - s) : -1;
}

static krt_str krt_str_replace(krt_str s, krt_str from, krt_str to) {
    krt_buf b;
    size_t n = strlen(s), f = strlen(from), t = strlen(to), i = 0;
    krt_buf_init(&b);
    if (f == 0) {
        krt_buf_add(&b, to, t);
        for (i = 0; i < n; i += 1) {
            krt_buf_add(&b, s + i, 1);
            krt_buf_add(&b, to, t);
        }
        return krt_buf_take(&b);
    }
    while (i <= n) {
        const char* hit = strstr(s + i, from);
        if (!hit) {
            krt_buf_add(&b, s + i, n - i);
            break;
        }
        krt_buf_add(&b, s + i, (size_t)(hit - s) - i);
        krt_buf_add(&b, to, t);
        i = (size_t)(hit - s) + f;
    }
    return krt_buf_take(&b);
}

static krt_str krt_show_i64_arr(krt_arr a) {
    krt_buf b; krt_buf_init(&b);
    krt_buf_add(&b, "[", 1);
    for (int64_t i = 0; i < a.n; i++) {
        if (i) krt_buf_add(&b, ", ", 2);
        krt_buf_i64(&b, ((const int64_t*)a.p)[i], -1, 0);
    }
    krt_buf_add(&b, "]", 1);
    return krt_buf_take(&b);
}

static krt_str krt_show_f64_arr(krt_arr a) {
    krt_buf b; krt_buf_init(&b);
    krt_buf_add(&b, "[", 1);
    for (int64_t i = 0; i < a.n; i++) {
        if (i) krt_buf_add(&b, ", ", 2);
        krt_buf_f64(&b, ((const double*)a.p)[i], -1, 0, -1);
    }
    krt_buf_add(&b, "]", 1);
    return krt_buf_take(&b);
}

static krt_str krt_show_str_arr(krt_arr a) {
    krt_buf b; krt_buf_init(&b);
    krt_buf_add(&b, "[", 1);
    for (int64_t i = 0; i < a.n; i++) {
        if (i) krt_buf_add(&b, ", ", 2);
        krt_buf_str(&b, ((krt_str*)a.p)[i]);
    }
    krt_buf_add(&b, "]", 1);
    return krt_buf_take(&b);
}

static krt_str krt_show_bytes(krt_bytes x) {
    char t[64];
    snprintf(t, sizeof t, "[%lld bytes]", (long long)((const int64_t*)x)[0]);
    krt_buf b; krt_buf_init(&b);
    krt_buf_add(&b, t, strlen(t));
    return krt_buf_take(&b);
}

/* A `Color` and a `Rect` are values before they are pixels (`12 § 8.113`). These two typedefs
   used to live inside the window runtime, which is only compiled into a crate that says
   `use ui` — so a crate that computed a colour and never opened a window emitted C naming
   `krt_color`, and `cc` answered `unknown type name 'krt_color'`, which is the backend's own
   words about the backend's own bug (`12 § 4`). `Color::WHITE.r` reproduces that in four lines.
   The window runtime uses these types and now finds them already defined. */
typedef struct { int64_t r, g, b; } krt_color;
typedef struct { int64_t x, y, w, h; } krt_rect;

/* `{}` on one of them is the runtime's rendering, not a crate's: `karat run` prints
   `Color { r: 1, g: 2, b: 3 }`, and a struct a crate declares gets its rendering from the crate
   (`12 § 8.50`) while these get theirs from here, because the value is the runtime's
   `krt_color` and the crate never wrote a field list (`12 § 8.64`, `12 § 8.113`). */
static krt_str krt_show_nv_Color(krt_color v) {
    krt_buf b; krt_buf_init(&b);
    krt_buf_lit(&b, "Color { r: ");
    krt_buf_i64(&b, v.r, -1, 0);
    krt_buf_lit(&b, ", g: ");
    krt_buf_i64(&b, v.g, -1, 0);
    krt_buf_lit(&b, ", b: ");
    krt_buf_i64(&b, v.b, -1, 0);
    krt_buf_lit(&b, " }");
    return krt_buf_take(&b);
}

static krt_str krt_show_nv_Rect(krt_rect v) {
    krt_buf b; krt_buf_init(&b);
    krt_buf_lit(&b, "Rect { x: ");
    krt_buf_i64(&b, v.x, -1, 0);
    krt_buf_lit(&b, ", y: ");
    krt_buf_i64(&b, v.y, -1, 0);
    krt_buf_lit(&b, ", w: ");
    krt_buf_i64(&b, v.w, -1, 0);
    krt_buf_lit(&b, ", h: ");
    krt_buf_i64(&b, v.h, -1, 0);
    krt_buf_lit(&b, " }");
    return krt_buf_take(&b);
}
"#;

/// The window host, as C. Only a crate that draws pulls it in: `karat build` writes
/// `#define KRT_UI 1` before the runtime when the crate says `use ui`, links `gdi32` and
/// `user32`, and every other crate's C is byte for byte what it was (`12 § 8.23`).
///
/// The display list is not a list here: a `Canvas` method draws straight onto the surface,
/// because C has no reason to build the frame twice. The *surface* is the thing the two
/// hosts share — a 32-bit DIB — so a frame that goes to a window and the same frame written
/// to a PNG are the same pixels by construction, which is what gate 14 measures.
const UI_RUNTIME: &str = r#"
#ifdef KRT_UI
/* ---- the window host: a display list in, a window or a PNG out ---- */
#if defined(_WIN32)
#include <windows.h>
#include <direct.h>

typedef struct krt_surf {
    HDC dc;
    HBITMAP bmp;
    HGDIOBJ old;
    uint32_t* px;
    int64_t w, h;
    HFONT font;
    int64_t font_px, font_wt;
    HBRUSH brush;
    uint32_t brush_key;
    int brush_set;
    HPEN pen;
    uint32_t pen_key;
    int64_t pen_w;
    int pen_set;
} krt_surf;

typedef struct krt_canvas {
    krt_surf* s;
    int64_t frame;
    double fps;
} krt_canvas;

typedef struct krt_app {
    krt_str title;
    int64_t w, h;
    void (*draw)(krt_canvas*);
} krt_app;

static krt_surf* krt_surf_new(int64_t w, int64_t h) {
    HDC screen = GetDC(NULL);
    if (!screen) krt_fatal("no screen: GDI has no device context");
    HDC dc = CreateCompatibleDC(screen);
    BITMAPINFO bi;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = (LONG)w;
    bi.bmiHeader.biHeight = (LONG)(-h);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    bi.bmiHeader.biSizeImage = (DWORD)(w * h * 4);
    void* bits = NULL;
    HBITMAP bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!bmp || !bits) { ReleaseDC(NULL, screen); krt_fatal("CreateDIBSection failed"); }
    HGDIOBJ old = SelectObject(dc, bmp);
    ReleaseDC(NULL, screen);
    krt_surf* s = (krt_surf*)calloc(1, sizeof(krt_surf));
    if (!s) krt_fatal("out of memory");
    s->dc = dc; s->bmp = bmp; s->old = old; s->px = (uint32_t*)bits; s->w = w; s->h = h;
    s->font_px = -1; s->font_wt = -1;
    return s;
}

static void krt_surf_free(krt_surf* s) {
    if (!s) return;
    if (s->font) DeleteObject(s->font);
    if (s->brush_set) DeleteObject(s->brush);
    if (s->pen_set) DeleteObject(s->pen);
    SelectObject(s->dc, s->old);
    DeleteObject(s->bmp);
    DeleteDC(s->dc);
    free(s);
}

static krt_color krt_color_u24(int64_t n) {
    krt_color c;
    c.r = (n >> 16) & 0xFF;
    c.g = (n >> 8) & 0xFF;
    c.b = n & 0xFF;
    return c;
}

static krt_color krt_color_gray(int64_t n) {
    krt_color c;
    c.r = n & 0xFF;
    c.g = c.r;
    c.b = c.r;
    return c;
}

static uint32_t krt_rgb(krt_color c) {
    return (uint32_t)(c.r & 0xFF) | ((uint32_t)(c.g & 0xFF) << 8) | ((uint32_t)(c.b & 0xFF) << 16);
}

static void krt_fill_all(krt_surf* s, krt_color c) {
    uint32_t v = 0xFF000000u | ((uint32_t)(c.r & 0xFF) << 16) | ((uint32_t)(c.g & 0xFF) << 8) | (uint32_t)(c.b & 0xFF);
    int64_t n = s->w * s->h, i;
    for (i = 0; i < n; i++) s->px[i] = v;
}

static void krt_fill_rect(krt_surf* s, krt_rect r, krt_color c) {
    int64_t x0 = r.x < 0 ? 0 : r.x;
    int64_t y0 = r.y < 0 ? 0 : r.y;
    int64_t x1 = r.x + r.w < s->w ? r.x + r.w : s->w;
    int64_t y1 = r.y + r.h < s->h ? r.y + r.h : s->h;
    uint32_t v = 0xFF000000u | ((uint32_t)(c.r & 0xFF) << 16) | ((uint32_t)(c.g & 0xFF) << 8) | (uint32_t)(c.b & 0xFF);
    int64_t y, x;
    for (y = y0; y < y1; y++) {
        uint32_t* row = s->px + y * s->w;
        for (x = x0; x < x1; x++) row[x] = v;
    }
}

/* The gradient is `f32` arithmetic on both sides, in this order, because the pixels are
   compared byte for byte: `12 § 8.23` says the rounding is part of the contract. */
static void krt_vgrad(krt_surf* s, krt_rect r, krt_color top, krt_color bottom) {
    int64_t y0 = r.y < 0 ? 0 : r.y;
    int64_t y1 = r.y + r.h < s->h ? r.y + r.h : s->h;
    float span = (float)((r.h - 1) < 1 ? 1 : (r.h - 1));
    int64_t y;
    for (y = y0; y < y1; y++) {
        float t = (float)(y - r.y) / span;
        if (t < 0.0f) t = 0.0f;
        if (t > 1.0f) t = 1.0f;
        krt_color c;
        c.r = (uint8_t)((float)top.r + ((float)bottom.r - (float)top.r) * t);
        c.g = (uint8_t)((float)top.g + ((float)bottom.g - (float)top.g) * t);
        c.b = (uint8_t)((float)top.b + ((float)bottom.b - (float)top.b) * t);
        krt_rect one;
        one.x = r.x; one.y = y; one.w = r.w; one.h = 1;
        krt_fill_rect(s, one, c);
    }
}

static HBRUSH krt_brush(krt_surf* s, krt_color c) {
    uint32_t k = krt_rgb(c);
    if (s->brush_set && s->brush_key == k) return s->brush;
    HBRUSH b = CreateSolidBrush((COLORREF)k);
    s->brush = b; s->brush_key = k; s->brush_set = 1;
    return b;
}

static HPEN krt_pen(krt_surf* s, krt_color c, int64_t w) {
    uint32_t k = krt_rgb(c);
    if (w < 1) w = 1;
    if (s->pen_set && s->pen_key == k && s->pen_w == w) return s->pen;
    HPEN p = CreatePen(PS_SOLID, (int)w, (COLORREF)k);
    s->pen = p; s->pen_key = k; s->pen_w = w; s->pen_set = 1;
    return p;
}

static HFONT krt_font(krt_surf* s, int64_t size) {
    int64_t px = size * 4 / 3;
    if (px < 8) px = 8;
    int64_t weight = size >= 26 ? 600 : 400;
    if (s->font && s->font_px == px && s->font_wt == weight) return s->font;
    if (s->font) DeleteObject(s->font);
    s->font = CreateFontW((int)(-px), 0, 0, 0, (int)weight, 0, 0, 0, 1, 5, 0, 4, 0, L"Segoe UI");
    s->font_px = px; s->font_wt = weight;
    return s->font;
}

/* `str` is UTF-8 and GDI wants UTF-16, so the one place the language's text meets the
   platform's is this function. It is also the only place a `·` in a demo title is decoded. */
static int krt_utf16(const char* s, WCHAR* out, int cap) {
    const unsigned char* p = (const unsigned char*)s;
    int n = 0;
    while (p && *p) {
        unsigned cp = *p;
        if (cp < 0x80) { p += 1; }
        else if ((cp & 0xE0) == 0xC0) { cp = ((cp & 0x1Fu) << 6) | (p[1] & 0x3Fu); p += 2; }
        else if ((cp & 0xF0) == 0xE0) { cp = ((cp & 0x0Fu) << 12) | ((p[1] & 0x3Fu) << 6) | (p[2] & 0x3Fu); p += 3; }
        else { cp = ((cp & 0x07u) << 18) | ((p[1] & 0x3Fu) << 12) | ((p[2] & 0x3Fu) << 6) | (p[3] & 0x3Fu); p += 4; }
        if (cp < 0x10000u) {
            if (n < cap) out[n] = (WCHAR)cp;
            n++;
        } else {
            cp -= 0x10000u;
            if (n < cap) out[n] = (WCHAR)(0xD800u + (cp >> 10));
            n++;
            if (n < cap) out[n] = (WCHAR)(0xDC00u + (cp & 0x3FFu));
            n++;
        }
    }
    if (n < cap) out[n] = 0;
    return n;
}

static void krt_draw_text(krt_surf* s, krt_rect r, krt_str text, int64_t size, krt_color c, int centered) {
    WCHAR w[1024];
    int n = krt_utf16(text, w, 1023);
    HFONT f = krt_font(s, size);
    HGDIOBJ oldf = SelectObject(s->dc, f);
    SetTextColor(s->dc, (COLORREF)krt_rgb(c));
    SetBkMode(s->dc, TRANSPARENT);
    SetTextAlign(s->dc, 0);
    SIZE sz;
    sz.cx = 0; sz.cy = 0;
    GetTextExtentPoint32W(s->dc, w, n, &sz);
    int64_t x = centered ? r.x + (r.w - sz.cx) / 2 : r.x;
    int64_t y = r.h > 0 ? r.y + (r.h - sz.cy) / 2 : r.y;
    TextOutW(s->dc, (int)x, (int)y, w, n);
    SelectObject(s->dc, oldf);
}

/* ---- canvas: the methods the language calls, one function each ---- */

static int64_t krt_canvas_width(krt_canvas* c) { return c->s->w; }
static int64_t krt_canvas_height(krt_canvas* c) { return c->s->h; }
static int64_t krt_canvas_frame(krt_canvas* c) { return c->frame; }
static double krt_canvas_fps(krt_canvas* c) { return c->fps; }

static krt_rect krt_canvas_bounds(krt_canvas* c) {
    krt_rect r;
    r.x = 0; r.y = 0; r.w = c->s->w; r.h = c->s->h;
    return r;
}

static void krt_canvas_fill(krt_canvas* c, krt_color col) { krt_fill_all(c->s, col); }
static void krt_canvas_fill_rect(krt_canvas* c, krt_rect r, krt_color col) { krt_fill_rect(c->s, r, col); }
static void krt_canvas_vgrad(krt_canvas* c, krt_rect r, krt_color a, krt_color b) { krt_vgrad(c->s, r, a, b); }

static void krt_canvas_round_rect(krt_canvas* c, krt_rect r, int64_t radius, krt_color col) {
    krt_surf* s = c->s;
    HBRUSH b = krt_brush(s, col);
    HGDIOBJ oldb = SelectObject(s->dc, b);
    HGDIOBJ oldp = SelectObject(s->dc, GetStockObject(NULL_PEN));
    int64_t rr = radius < 0 ? 0 : radius;
    RoundRect(s->dc, (int)r.x, (int)r.y, (int)(r.x + r.w), (int)(r.y + r.h), (int)(rr * 2), (int)(rr * 2));
    SelectObject(s->dc, oldp);
    SelectObject(s->dc, oldb);
}

static void krt_canvas_circle(krt_canvas* c, int64_t x, int64_t y, int64_t r, krt_color col) {
    krt_surf* s = c->s;
    HBRUSH b = krt_brush(s, col);
    HGDIOBJ oldb = SelectObject(s->dc, b);
    HGDIOBJ oldp = SelectObject(s->dc, GetStockObject(NULL_PEN));
    int64_t rad = r < 1 ? 1 : r;
    Ellipse(s->dc, (int)(x - rad), (int)(y - rad), (int)(x + rad), (int)(y + rad));
    SelectObject(s->dc, oldp);
    SelectObject(s->dc, oldb);
}

static void krt_canvas_ring(krt_canvas* c, int64_t x, int64_t y, int64_t r, int64_t w, krt_color col) {
    krt_surf* s = c->s;
    HPEN p = krt_pen(s, col, w);
    HGDIOBJ oldp = SelectObject(s->dc, p);
    HGDIOBJ oldb = SelectObject(s->dc, GetStockObject(NULL_BRUSH));
    Ellipse(s->dc, (int)(x - r), (int)(y - r), (int)(x + r), (int)(y + r));
    SelectObject(s->dc, oldb);
    SelectObject(s->dc, oldp);
}

static void krt_canvas_line(krt_canvas* c, int64_t x1, int64_t y1, int64_t x2, int64_t y2, krt_color col, int64_t w) {
    krt_surf* s = c->s;
    HPEN p = krt_pen(s, col, w);
    HGDIOBJ oldp = SelectObject(s->dc, p);
    MoveToEx(s->dc, (int)x1, (int)y1, NULL);
    LineTo(s->dc, (int)x2, (int)y2);
    SelectObject(s->dc, oldp);
}

static void krt_canvas_text(krt_canvas* c, krt_rect r, krt_str t, int64_t size, krt_color col) {
    krt_draw_text(c->s, r, t, size, col, 0);
}
static void krt_canvas_text_centered(krt_canvas* c, krt_rect r, krt_str t, int64_t size, krt_color col) {
    krt_draw_text(c->s, r, t, size, col, 1);
}
static void krt_canvas_text_at(krt_canvas* c, int64_t x, int64_t y, krt_str t, int64_t size, krt_color col) {
    krt_rect r;
    r.x = x; r.y = y; r.w = 0; r.h = 0;
    krt_draw_text(c->s, r, t, size, col, 0);
}

/* ---- PNG: CRC-32, Adler-32 and stored deflate, the same writer as `png.rs` ----
   The bytes are compared, not the picture, so this is a port and not a reimplementation. */
static uint32_t krt_crc32(const unsigned char* d, size_t n) {
    uint32_t c = 0xFFFFFFFFu;
    size_t i;
    int k;
    for (i = 0; i < n; i++) {
        c ^= d[i];
        for (k = 0; k < 8; k++) c = (c & 1u) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
    }
    return c ^ 0xFFFFFFFFu;
}

static uint32_t krt_adler32(const unsigned char* d, size_t n) {
    uint32_t a = 1, b = 0;
    size_t i;
    for (i = 0; i < n; i++) {
        a = (a + d[i]) % 65521u;
        b = (b + a) % 65521u;
    }
    return (b << 16) | a;
}

static void krt_be32(unsigned char* p, uint32_t v) {
    p[0] = (unsigned char)(v >> 24);
    p[1] = (unsigned char)(v >> 16);
    p[2] = (unsigned char)(v >> 8);
    p[3] = (unsigned char)v;
}

static void krt_png(const char* path, int64_t w, int64_t h, const unsigned char* rgb) {
    size_t rawlen = (size_t)(w * h * 3 + h);
    unsigned char* raw = (unsigned char*)malloc(rawlen ? rawlen : 1);
    if (!raw) krt_fatal("out of memory");
    size_t o = 0;
    int64_t y;
    for (y = 0; y < h; y++) {
        raw[o++] = 0;
        memcpy(raw + o, rgb + (size_t)(y * w * 3), (size_t)(w * 3));
        o += (size_t)(w * 3);
    }
    size_t zcap = rawlen + rawlen / 65535 * 5 + 16;
    unsigned char* z = (unsigned char*)malloc(zcap);
    if (!z) krt_fatal("out of memory");
    size_t zn = 0, i = 0;
    z[zn++] = 0x78; z[zn++] = 0x01;
    if (rawlen == 0) {
        z[zn++] = 0x01; z[zn++] = 0x00; z[zn++] = 0x00; z[zn++] = 0xFF; z[zn++] = 0xFF;
    }
    while (i < rawlen) {
        size_t n = rawlen - i < 65535 ? rawlen - i : 65535;
        int last = (i + n == rawlen);
        uint16_t nn = (uint16_t)n, inv = (uint16_t)(~nn);
        z[zn++] = (unsigned char)(last ? 1 : 0);
        z[zn++] = (unsigned char)(nn & 0xFF); z[zn++] = (unsigned char)(nn >> 8);
        z[zn++] = (unsigned char)(inv & 0xFF); z[zn++] = (unsigned char)(inv >> 8);
        memcpy(z + zn, raw + i, n);
        zn += n;
        i += n;
    }
    krt_be32(z + zn, krt_adler32(raw, rawlen));
    zn += 4;

    FILE* f = fopen(path, "wb");
    if (!f) { free(raw); free(z); krt_fatal("cannot write the PNG frame"); }
    static const unsigned char sig[8] = { 0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A };
    fwrite(sig, 1, 8, f);
    unsigned char ihdr[13];
    krt_be32(ihdr, (uint32_t)w);
    krt_be32(ihdr + 4, (uint32_t)h);
    ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
    unsigned char len[4];
    unsigned char crcbuf[4];
    krt_be32(len, 13);
    fwrite(len, 1, 4, f);
    fwrite("IHDR", 1, 4, f);
    fwrite(ihdr, 1, 13, f);
    {
        unsigned char* tmp = (unsigned char*)malloc(17);
        memcpy(tmp, "IHDR", 4);
        memcpy(tmp + 4, ihdr, 13);
        krt_be32(crcbuf, krt_crc32(tmp, 17));
        free(tmp);
    }
    fwrite(crcbuf, 1, 4, f);
    krt_be32(len, (uint32_t)zn);
    fwrite(len, 1, 4, f);
    fwrite("IDAT", 1, 4, f);
    fwrite(z, 1, zn, f);
    {
        unsigned char* tmp = (unsigned char*)malloc(zn + 4);
        memcpy(tmp, "IDAT", 4);
        memcpy(tmp + 4, z, zn);
        krt_be32(crcbuf, krt_crc32(tmp, zn + 4));
        free(tmp);
    }
    fwrite(crcbuf, 1, 4, f);
    krt_be32(len, 0);
    fwrite(len, 1, 4, f);
    fwrite("IEND", 1, 4, f);
    krt_be32(crcbuf, krt_crc32((const unsigned char*)"IEND", 4));
    fwrite(crcbuf, 1, 4, f);
    fclose(f);
    free(raw);
    free(z);
}

/* ---- the frame loop: the same one `ui.rs` runs ---- */

static LRESULT CALLBACK krt_wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_DESTROY: PostQuitMessage(0); return 0;
    case WM_CLOSE: DestroyWindow(hwnd); return 0;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        BeginPaint(hwnd, &ps);
        EndPaint(hwnd, &ps);
        return 0;
    }
    default: return DefWindowProcW(hwnd, msg, wp, lp);
    }
}

static void krt_mkdir(const char* path) {
    char buf[1024];
    size_t n = strlen(path), i;
    if (n >= sizeof buf) n = sizeof buf - 1;
    memcpy(buf, path, n);
    buf[n] = 0;
    for (i = 1; i < n; i++) {
        if (buf[i] == '/' || buf[i] == '\\') {
            char keep = buf[i];
            buf[i] = 0;
            _mkdir(buf);
            buf[i] = keep;
        }
    }
    _mkdir(buf);
}

/* `--frames N`, `--shot DIR`, `--every M`, read off the command line the binary was given.
   The interpreter takes them as `karat run` flags; a binary has only its own argv, which is
   the one difference `12 § 8.23` writes down. */
static int64_t krt_ui_opts(int64_t* frames, const char** shot, int64_t* every) {
    int64_t i, n = krt_args_v.n;
    *frames = -1; *shot = NULL; *every = 1;
    for (i = 0; i + 1 < n; i++) {
        const char* a = ((const char* const*)krt_args_v.p)[i];
        const char* b = ((const char* const*)krt_args_v.p)[i + 1];
        if (strcmp(a, "--frames") == 0) { *frames = krt_parse_i64(b); i++; }
        else if (strcmp(a, "--shot") == 0) { *shot = b; i++; }
        else if (strcmp(a, "--every") == 0) { *every = krt_parse_i64(b); i++; }
    }
    if (*every < 1) *every = 1;
    return 0;
}

static void krt_shot_frame(krt_surf* s, const char* dir, int64_t f) {
    unsigned char* rgb = (unsigned char*)malloc((size_t)(s->w * s->h * 3));
    if (!rgb) krt_fatal("out of memory");
    int64_t i, n = s->w * s->h;
    for (i = 0; i < n; i++) {
        uint32_t v = s->px[i];
        rgb[i * 3 + 0] = (unsigned char)((v >> 16) & 0xFF);
        rgb[i * 3 + 1] = (unsigned char)((v >> 8) & 0xFF);
        rgb[i * 3 + 2] = (unsigned char)(v & 0xFF);
    }
    char path[1200];
    snprintf(path, sizeof path, "%s/frame_%04d.png", dir, (int)f);
    char shown[1200];
    size_t k;
    for (k = 0; k < sizeof shown - 1 && path[k]; k++) shown[k] = path[k] == '\\' ? '/' : path[k];
    shown[k] = 0;
    krt_png(path, s->w, s->h, rgb);
    printf("wrote %s\n", shown);
    fflush(stdout);
    free(rgb);
}

static krt_app* krt_app_new(krt_str title, int64_t w, int64_t h) {
    krt_app* a = (krt_app*)calloc(1, sizeof(krt_app));
    if (!a) krt_fatal("out of memory");
    a->title = title; a->w = w; a->h = h; a->draw = NULL;
    return a;
}

static void krt_app_on_draw(krt_app* a, void (*draw)(krt_canvas*)) { a->draw = draw; }

static int64_t krt_app_run(krt_app* a) {
    int64_t frames = -1, every = 1;
    const char* shot = NULL;
    krt_ui_opts(&frames, &shot, &every);
    krt_canvas cv;
    cv.frame = 0;
    cv.fps = 60.0;
    cv.s = krt_surf_new(a->w, a->h);

    if (shot) {
        int64_t total = frames < 0 ? 1 : frames;
        int64_t f;
        krt_mkdir(shot);
        for (f = 0; f < total; f++) {
            cv.frame = f;
            cv.fps = 60.0;
            krt_fill_all(cv.s, (krt_color){0, 0, 0});
            if (a->draw) a->draw(&cv);
            if (f % every == 0) krt_shot_frame(cv.s, shot, f);
        }
        krt_surf_free(cv.s);
        return 0;
    }

    SetProcessDPIAware();
    WNDCLASSEXW wc;
    memset(&wc, 0, sizeof wc);
    wc.cbSize = sizeof wc;
    wc.lpfnWndProc = krt_wnd_proc;
    wc.hCursor = LoadCursorW(NULL, (LPCWSTR)(intptr_t)32512);
    wc.lpszClassName = L"KaratWindow";
    if (!RegisterClassExW(&wc)) { krt_surf_free(cv.s); krt_fatal("RegisterClassExW failed"); }
    RECT wr;
    wr.left = 0; wr.top = 0; wr.right = (LONG)a->w; wr.bottom = (LONG)a->h;
    AdjustWindowRect(&wr, WS_OVERLAPPEDWINDOW, 0);
    WCHAR title[1024];
    krt_utf16(a->title, title, 1023);
    HWND hwnd = CreateWindowExW(0, L"KaratWindow", title, WS_OVERLAPPEDWINDOW, 120, 90,
                                wr.right - wr.left, wr.bottom - wr.top,
                                NULL, NULL, NULL, NULL);
    if (!hwnd) { krt_surf_free(cv.s); krt_fatal("CreateWindowExW failed (is there an interactive desktop?)"); }
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    SetForegroundWindow(hwnd);

    LARGE_INTEGER freq, last;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&last);
    int64_t done = 0;
    while (1) {
        MSG msg;
        int quit = 0;
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) { quit = 1; break; }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if (quit) break;
        krt_fill_all(cv.s, (krt_color){0, 0, 0});
        if (a->draw) a->draw(&cv);
        HDC dc = GetDC(hwnd);
        if (dc) {
            BitBlt(dc, 0, 0, (int)a->w, (int)a->h, cv.s->dc, 0, 0, SRCCOPY);
            ReleaseDC(hwnd, dc);
        }
        LARGE_INTEGER now;
        QueryPerformanceCounter(&now);
        double dt = (double)(now.QuadPart - last.QuadPart) / (double)freq.QuadPart;
        if (dt > 0.0) cv.fps = cv.fps * 0.88 + (1.0 / dt) * 0.12;
        last = now;
        cv.frame++;
        done++;
        if (frames >= 0 && done >= frames) break;
        Sleep(14);
    }
    DestroyWindow(hwnd);
    krt_surf_free(cv.s);
    return 0;
}

#else  /* not Windows: the same honest sentence `ui.rs` gives */

typedef struct { int64_t r, g, b; } krt_color;
typedef struct { int64_t x, y, w, h; } krt_rect;
typedef struct krt_canvas { int64_t frame; double fps; } krt_canvas;

static krt_color krt_color_u24(int64_t n) {
    krt_color c;
    c.r = (n >> 16) & 0xFF;
    c.g = (n >> 8) & 0xFF;
    c.b = n & 0xFF;
    return c;
}

static krt_color krt_color_gray(int64_t n) {
    krt_color c;
    c.r = n & 0xFF;
    c.g = c.r;
    c.b = c.r;
    return c;
}
typedef struct krt_app { krt_str title; int64_t w, h; } krt_app;

static krt_app* krt_app_new(krt_str title, int64_t w, int64_t h) {
    (void)title; (void)w; (void)h;
    krt_fatal("the window host is Windows-only in v0.2; use `--shot` on a host with GDI");
    return NULL;
}
static void krt_app_on_draw(krt_app* a, void (*draw)(krt_canvas*)) { (void)a; (void)draw; }
static int64_t krt_app_run(krt_app* a) { (void)a; return 0; }

#endif /* _WIN32 */
#endif /* KRT_UI */
"#;
