//! The core evaluator: values, scopes, calls, and the native `ui` surface.
//!
//! This is a tree-walking interpreter over the AST `parse.rs` produces. It is small on
//! purpose — one file, no passes, no IR — because the point of `karat run` is to make the
//! language executable today, not to be a compiler. `docs/11-runtime.md` states exactly
//! which semantics are real here and which are still the front end's business.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use crate::parse::{Block, Expr, FnDecl, Pat, Program, Stmt};
use crate::ui::{self, Cmd, Color, Rect, UiOpts};

// ---- control flow ------------------------------------------------------------------

pub enum Ctl {
    Err(String),
    Ret(Value),
    Brk,
    Cont,
}

pub type R<T> = Result<T, Ctl>;

thread_local! {
    /// Set in a `par_run` worker: a chunk that itself calls `par_run` runs its own chunks in
    /// order rather than spawning threads from a thread. One level of nesting is the shape the
    /// language offers, and a worker that spawned workers would be a thread pool nobody asked for.
    static IN_WORKER: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

fn err<T>(msg: impl Into<String>) -> R<T> {
    Err(Ctl::Err(msg.into()))
}

// A runtime fault that has a published diagnostic code (`docs/08`). The process exits with the
// same status the emitted binary uses for that fault, so a trap is distinguishable from a usage
// error in either engine (`docs/11 § 4`).
fn coded<T>(code: &str, msg: impl Into<String>) -> R<T> {
    Err(Ctl::Err(format!("{code}: {}", msg.into())))
}

// ---- values ------------------------------------------------------------------------

#[derive(Clone)]
pub enum Value {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<String>),
    /// A mutable byte buffer: what a code generator needs and a `str` cannot give it, because a
    /// `str` is immutable and a program that produces an executable produces bytes in order
    /// (`docs/01 § 15`, `docs/12 § 8.11`).
    Bytes(Rc<RefCell<Vec<u8>>>),
    Arr(Rc<RefCell<Vec<Value>>>),
    Obj(Rc<ObjVal>),
    Closure(Rc<ClosureVal>),
    Native(Native),
}

pub struct ObjVal {
    pub name: String,
    pub fields: RefCell<Vec<(String, Value)>>,
}

impl ObjVal {
    pub fn get(&self, name: &str) -> Option<Value> {
        self.fields.borrow().iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }
    pub fn set(&self, name: &str, v: Value) {
        let mut f = self.fields.borrow_mut();
        if let Some(slot) = f.iter_mut().find(|(k, _)| k == name) {
            slot.1 = v;
        } else {
            f.push((name.to_string(), v));
        }
    }
}

pub struct ClosureVal {
    pub params: Vec<String>,
    pub body: Block,
    pub env: Env,
}

#[derive(Clone)]
pub enum Native {
    App(Rc<RefCell<AppState>>),
    Canvas(Rc<RefCell<CanvasState>>),
}

pub struct AppState {
    pub title: String,
    pub w: i32,
    pub h: i32,
    pub draw: Option<Rc<ClosureVal>>,
}

pub struct CanvasState {
    pub cmds: Vec<Cmd>,
    pub rect: Rect,
    pub frame: u64,
    pub fps: f64,
}

impl Value {
    pub fn render(&self) -> String {
        match self {
            Value::Unit => "()".to_string(),
            Value::Int(n) => n.to_string(),
            Value::Float(f) => fmt_float(*f),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => (**s).clone(),
            Value::Bytes(b) => format!("[{} bytes]", b.borrow().len()),
            Value::Arr(a) => {
                let items: Vec<String> = a.borrow().iter().map(|v| v.render()).collect();
                format!("[{}]", items.join(", "))
            }
            Value::Obj(o) => {
                let fs: Vec<String> = o
                    .fields
                    .borrow()
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.render()))
                    .collect();
                format!("{} {{ {} }}", o.name, fs.join(", "))
            }
            Value::Closure(_) => "<closure>".to_string(),
            Value::Native(Native::App(a)) => format!("<app {}>", a.borrow().title),
            Value::Native(Native::Canvas(_)) => "<canvas>".to_string(),
        }
    }

    pub fn as_int(&self) -> R<i64> {
        match self {
            Value::Int(n) => Ok(*n),
            Value::Float(f) => Ok(*f as i64),
            Value::Bool(b) => Ok(*b as i64),
            other => err(format!("expected a number, found {}", other.type_name())),
        }
    }

    pub fn as_f64(&self) -> R<f64> {
        match self {
            Value::Int(n) => Ok(*n as f64),
            Value::Float(f) => Ok(*f),
            other => err(format!("expected a number, found {}", other.type_name())),
        }
    }

    pub fn as_bool(&self) -> R<bool> {
        match self {
            Value::Bool(b) => Ok(*b),
            other => err(format!("expected a condition, found {}", other.type_name())),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Unit => "()",
            Value::Int(_) => "i64",
            Value::Float(_) => "f64",
            Value::Bool(_) => "bool",
            Value::Str(_) => "str",
            Value::Bytes(_) => "bytes",
            Value::Arr(_) => "array",
            Value::Obj(_) => "struct",
            Value::Closure(_) => "closure",
            Value::Native(_) => "ui",
        }
    }
}

/// Floats print shortest-round-trip with at most three decimals removed, so a table of
/// measurements lines up without the caller doing string surgery.
fn fmt_float(f: f64) -> String {
    if f == f.trunc() && f.abs() < 1e15 {
        return format!("{f:.1}");
    }
    let s = format!("{f}");
    s
}

fn eqv(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Unit, Value::Unit) => true,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) | (Value::Float(y), Value::Int(x)) => (*x as f64) == *y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Arr(x), Value::Arr(y)) => Rc::ptr_eq(x, y),
        (Value::Obj(x), Value::Obj(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

// ---- scopes ------------------------------------------------------------------------

pub type Env = Rc<RefCell<Scope>>;

/// A scope is a small vector, not a map: a function has a handful of locals, and linear
/// search over a 4-entry Vec beats hashing — measurably, on the 5M-iteration loop in
/// `examples/cli-demo`, which is the workload the runtime is tuned against.
pub struct Scope {
    vars: Vec<(String, Rc<RefCell<Value>>)>,
    parent: Option<Env>,
}

/// Part `i` of `n` over `[lo, hi)`, in 128-bit arithmetic so a span near `2^63` times `n`
/// cannot wrap, truncating toward zero. `cgen`'s `krt_chunk` is the same expression in C.
pub fn chunk_bounds(lo: i64, hi: i64, n: i64, i: i64) -> (i64, i64) {
    let span = hi as i128 - lo as i128;
    let a = lo as i128 + span * i as i128 / n as i128;
    let b = lo as i128 + span * (i as i128 + 1) / n as i128;
    (a as i64, b as i64)
}

fn new_env(parent: Option<Env>) -> Env {
    Rc::new(RefCell::new(Scope { vars: Vec::new(), parent }))
}

pub fn env_get(env: &Env, name: &str) -> Option<Rc<RefCell<Value>>> {
    let s = env.borrow();
    for (k, v) in s.vars.iter().rev() {
        if k == name {
            return Some(v.clone());
        }
    }
    match &s.parent {
        Some(p) => env_get(p, name),
        None => None,
    }
}

pub fn env_declare(env: &Env, name: &str, v: Value) {
    let mut s = env.borrow_mut();
    for (k, cell) in s.vars.iter_mut().rev() {
        if k == name {
            *cell.borrow_mut() = v;
            return;
        }
    }
    s.vars.push((name.to_string(), Rc::new(RefCell::new(v))));
}

// ---- sockets -------------------------------------------------------------------------
//
// A socket is an `i64`, because that is the only handle the language has, and the table below
// is what makes the number unforgeable: a handle the table does not know is a runtime
// error rather than a crash, and an `accept` answers a *new* handle instead of the listener's. Eight builtins,
// all blocking and all loopback, because what they are for is a program that talks to itself —
// deterministically, under both engines, on any machine (`docs/12 § 8.81`). A routable address
// and a family argument are `__ws`'s job (`12 § 8.73`), where the ten Win32 calls already
// exist.
enum NetSlot {
    Listener(std::net::TcpListener),
    Stream(std::net::TcpStream),
}

struct NetTable {
    next: i64,
    slots: HashMap<i64, NetSlot>,
}

// ---- the interpreter ---------------------------------------------------------------

/// One `thread_start` handle (`docs/12 § 8.83`). `Done` keeps its value, because a handle in this
/// language is never reused and a second `thread_join` must answer the first one's number.
enum ThreadSlot {
    Done(i64),
    Running(std::thread::JoinHandle<Result<i64, String>>),
}

/// One channel (`docs/12 § 8.84`): a queue one thread appends to and another waits on. It lives
/// behind an `Arc` because the worker threads get their own `Interp` — an evaluator is `Rc` and
/// cannot cross a thread, but a channel is the one thing that must.
struct Chan {
    q: Mutex<VecDeque<i64>>,
    cv: Condvar,
}
/// One shared heap (`docs/12 § 8.86`): a growable block two threads may both push into. It lives
/// behind an `Arc<Mutex<…>>` for the reason a channel does — a worker is a fresh `Interp`, so
/// anything two evaluators must share has to be cloned into the worker.
type HeapRef = Arc<Mutex<Vec<i64>>>;

/// One scheduler (docs/12 § 8.87): a queue of (function name, argument) jobs a program hands to
/// threads it did not start. The evaluator cannot hand a job to another evaluator — an Interp is
/// Rc/RefCell — so sched_wait runs the queued jobs on the calling thread, one after another.
/// The values agree with the compiled engine; the clock is not the claim.
struct Sched {
    q: Mutex<VecDeque<(String, i64)>>,
}
/// A program compiled with `--no-os` writes to an address it names (`docs/12 § 8.88`). The
/// evaluator has no address space, so the machine is 1 MiB it owns at the same base the gate
/// maps the image at — the same picture, one is memory and one is a buffer.
const MACH_BASE: i64 = 0x0000_2000_0000_0000;
const MACH_SIZE: usize = 1 << 20;
type SchedRef = Arc<Sched>;

thread_local! {
    /// One `Vec<i64>` per OS thread: the values of the thread-local slots this thread has written
    /// (`docs/12 § 8.85`). The slot count is process-wide; the storage is not.
    static TLS_VALS: RefCell<Vec<i64>> = RefCell::new(Vec::new());
}

pub struct Interp {
    fns: HashMap<String, Rc<FnDecl>>,
    methods: HashMap<(String, String), Rc<FnDecl>>,
    assoc: HashMap<(String, String), Rc<FnDecl>>,
    consts: HashMap<String, Value>,
    pub globals: Env,
    depth: usize,
    start: Instant,
    rng: u64,
    pub ui_opts: UiOpts,
    /// Arguments after -- on the command line; rgs() sees these.
    pub argv: Vec<String>,
    /// Open sockets, by handle (`docs/12 § 8.81`).
    net: NetTable,
    /// The parsed program, kept so that `par_run` can hand a worker thread its own evaluator
    /// over the same tree (`docs/12 § 9`: every core, in the evaluator too).
    prog: Arc<Program>,
    /// Threads this program started, by handle (`docs/12 § 8.83`). The index is the handle and no
    /// index is ever handed out twice, so `thread_join(3)` after the thread finished is still the
    /// thread that was started third.
    threads: Vec<ThreadSlot>,
    /// Channels this program opened, shared with every thread it starts (`docs/12 § 8.84`).
    chans: Arc<Mutex<Vec<Arc<Chan>>>>,
    /// How many thread-local slots exist: process-wide, shared with every thread.
    tls_slots: Arc<AtomicUsize>,
    /// Shared heaps this program named, by handle, shared with every thread it starts
    /// (`docs/12 § 8.86`). The handle is an index and no index is ever reused.
    heaps: Arc<Mutex<Vec<HeapRef>>>,
    /// Schedulers this program made, by handle, shared with every thread it starts
    /// (docs/12 § 8.87).
    scheds: Arc<Mutex<Vec<SchedRef>>>,
    /// The machine a --no-os program writes into (docs/12 § 8.88).
    machine: Vec<u8>,
}


impl Interp {
    pub fn new(prog: Arc<Program>, ui_opts: UiOpts) -> Interp {
        let mut it = Interp {
            fns: HashMap::new(),
            methods: HashMap::new(),
            assoc: HashMap::new(),
            consts: HashMap::new(),
            globals: new_env(None),
            depth: 0,
            start: Instant::now(),
            rng: 0x2545F4914F6CDD1D,
            argv: Vec::new(),
            ui_opts,
            net: NetTable { next: 1, slots: HashMap::new() },
            prog: prog.clone(),
            threads: Vec::new(),
            chans: Arc::new(Mutex::new(Vec::new())),
            tls_slots: Arc::new(AtomicUsize::new(0)),
            heaps: Arc::new(Mutex::new(Vec::new())),
            scheds: Arc::new(Mutex::new(Vec::new())),
            machine: vec![0; MACH_SIZE],
        };

        for f in &prog.fns {
            it.fns.insert(f.name.clone(), Rc::new(f.clone()));
        }
        for imp in &prog.impls {
            for f in &imp.fns {
                if f.self_param {
                    it.methods.insert((imp.ty.clone(), f.name.clone()), Rc::new(f.clone()));
                } else {
                    it.assoc.insert((imp.ty.clone(), f.name.clone()), Rc::new(f.clone()));
                }
            }
        }
        it
    }

    /// The crate's constants, evaluated into this evaluator. `run` does this before `main`, and a
    /// `par_run` worker needs the same prelude: without it every `const` in the crate is an
    /// undefined name inside a chunk (`12 § 9`). `examples/compute` is the crate that found it —
    /// `GRID_W` is a `const`, and `par_run` had never been asked to read one from a worker.
    fn prelude(&mut self) -> R<()> {
        let prog = self.prog.clone();
        let globals = self.globals.clone();
        for (name, e) in &prog.consts {
            let v = self.eval(e, &globals)?;
            self.consts.insert(name.clone(), v);
        }
        // An associated constant is a crate constant whose key carries the type it belongs to:
        // `impl Color { pub const WHITE: Color = … }` is read as `Color::WHITE`, and that is the
        // shape `01 § 3` gives every item — where it is written does not decide whether a name
        // exists (`12 § 8.64`). `Color::WHITE` also has a native answer above, for a crate that
        // imports `ui` without carrying `vendor/ui`'s text; this is the general form of it.
        for imp in &prog.impls {
            for (name, e) in &imp.consts {
                let v = self.eval(e, &globals)?;
                self.consts.insert(format!("{}::{}", imp.ty, name), v);
            }
        }
        Ok(())
    }

    pub fn run(&mut self, _prog: &Program) -> Result<(), String> {
        self.prelude().map_err(|c| self.describe(c))?;
        let Some(main) = self.fns.get("main").cloned() else {
            return Err("no `fn main()` in this crate".to_string());
        };
        self.call_decl(&main, Vec::new(), None).map_err(|c| self.describe(c))?;
        self.dump_machine();
        Ok(())
    }

    /// `KARAT_MACHINE_DUMP=<path>`: the 1 MiB window a `--no-os` program writes into, as it stands
    /// when the run ends (`docs/12 § 8.91`). The evaluator's window is a `Vec` that dies with the
    /// process, and a gate that compares an image's bytes with a written expectation has no other
    /// way to ask this engine what it wrote — so the three-way agreement is one variable away.
    fn dump_machine(&self) {
        let Some(path) = std::env::var_os("KARAT_MACHINE_DUMP") else { return };
        let _ = std::fs::write(path, &self.machine);
    }

    /// The shared heap a handle names (`docs/12 § 8.86`). A handle is an index that is never
    /// reused, so an unknown one is a diagnostic rather than a fresh block.
    fn heap_of(&self, h: i64) -> R<HeapRef> {
        let t = match self.heaps.lock() {
            Ok(g) => g,
            Err(_) => return err("a heap lock was poisoned"),
        };
        if h < 1 || h as usize > t.len() {
            return err(format!("unknown heap handle {h}"));
        }
        Ok(t[h as usize - 1].clone())
    }

    fn describe(&self, c: Ctl) -> String {
        match c {
            Ctl::Err(m) => m,
            Ctl::Ret(_) => "`return` outside a function".to_string(),
            Ctl::Brk => "`break` outside a loop".to_string(),
            Ctl::Cont => "`continue` outside a loop".to_string(),
        }
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }

    // ---- calls ---------------------------------------------------------------------

    fn call_decl(&mut self, f: &Rc<FnDecl>, args: Vec<Value>, selfv: Option<Value>) -> R<Value> {
        if self.depth > 2000 {
            return err(format!("call depth exceeded in `{}` (2000 frames)", f.name));
        }
        let globals = self.globals.clone();
        let scope = new_env(Some(globals));
        if f.self_param {
            env_declare(&scope, "self", selfv.unwrap_or(Value::Unit));
        }
        for (i, p) in f.params.iter().enumerate() {
            env_declare(&scope, p, args.get(i).cloned().unwrap_or(Value::Unit));
        }
        self.depth += 1;
        let r = self.block(&f.body, &scope);
        self.depth -= 1;
        match r {
            Ok(v) => Ok(v),
            Err(Ctl::Ret(v)) => Ok(v),
            Err(other) => Err(other),
        }
    }

    fn call_closure(&mut self, c: &Rc<ClosureVal>, args: Vec<Value>) -> R<Value> {
        if self.depth > 2000 {
            return err("call depth exceeded in a closure (2000 frames)");
        }
        let scope = new_env(Some(c.env.clone()));
        for (i, p) in c.params.iter().enumerate() {
            env_declare(&scope, p, args.get(i).cloned().unwrap_or(Value::Unit));
        }
        self.depth += 1;
        let r = self.block(&c.body, &scope);
        self.depth -= 1;
        match r {
            Ok(v) => Ok(v),
            Err(Ctl::Ret(v)) => Ok(v),
            Err(other) => Err(other),
        }
    }

    // ---- accelerator entry points --------------------------------------------------------
    //
    // `par_run(lo, hi, chunks, work)` and `gpu_run(lo, hi, chunks, work)`: split `[lo, hi)`
    // into `chunks` pieces, call `work` on each, sum the results. The interpreter evaluates
    // them one after another — it has no threads and no device — but it uses *this* split, the
    // same 128-bit expression the C runtime uses, so a program's answer does not depend on
    // which runtime produced it. That is the whole reason `chunks` is an argument instead of
    // "as many as the machine has": a decomposition nobody can reproduce is not a contract.
    fn accel(&mut self, which: &str, args: &[Expr], env: &Env) -> R<Value> {
        if args.len() != 4 {
            return err(format!("`{which}` takes (lo, hi, chunks, work)"));
        }
        let lo = self.eval(&args[0], env)?.as_int()?;
        let hi = self.eval(&args[1], env)?.as_int()?;
        let n = self.eval(&args[2], env)?.as_int()?;
        let name = match &args[3] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            _ => return err(format!("the last argument of `{which}` must be a function name")),
        };
        let Some(f) = self.fns.get(&name).cloned() else {
            return err(format!("`{which}` names `{name}`, which this crate does not define"));
        };
        if n <= 0 {
            return Ok(Value::Int(0));
        }
        // The same shape the backend demands, checked here too: a chunk function is
        // `(i64, i64) -> i64`, and an interpreter that accepted another shape would disagree
        // with the compiled binary about which programs exist (`12 § 9`).
        if f.params.len() != 2 {
            return err(format!("`{name}` must take (chunk_lo, chunk_hi): two `i64` parameters"));
        }
        // Every core, in the evaluator too (`12 § 9`). Until v1.04 this loop ran the chunks in
        // order, which made `par_run` mean "the same answer, slower" in `karat run` and "the same
        // answer, in parallel" in the compiled binary — the one thing a parity claim cannot have.
        // A worker gets its own `Interp` over the same `Arc<Program>`, because the evaluator's
        // environment is `Rc`/`RefCell` and cannot be shared across threads; the sum is a
        // wrapping add, so the order the chunks finish in cannot change the answer.
        if which == "par_run" && n > 1 && !IN_WORKER.with(|b| b.get()) {
            let cores = std::thread::available_parallelism().map(|c| c.get() as i64).unwrap_or(1);
            if cores > 1 {
                let threads = n.min(cores);
                let mut handles = Vec::new();
                for t in 0..threads {
                    let prog = self.prog.clone();
                    let opts = self.ui_opts.clone();
                    let name = name.clone();
                    let chans = self.chans.clone();
                    let tls_slots = self.tls_slots.clone();
                    let heaps = self.heaps.clone();
                    let scheds = self.scheds.clone();
                    handles.push(std::thread::spawn(move || -> Result<i64, String> {
                        IN_WORKER.with(|b| b.set(true));
                        let mut it = Interp::new(prog, opts);
                        it.chans = chans;
                        it.tls_slots = tls_slots;
                        it.heaps = heaps;
                        it.scheds = scheds;
                        if let Err(c) = it.prelude() {
                            return Err(it.describe(c));
                        }
                        let Some(f) = it.fns.get(&name).cloned() else {
                            return Err(format!("`par_run` names `{name}`, which this crate does not define"));
                        };
                        let mut part: u64 = 0;
                        let mut i = t;
                        while i < n {
                            let (a, b) = chunk_bounds(lo, hi, n, i);
                            match it.call_decl(&f, vec![Value::Int(a), Value::Int(b)], None) {
                                Ok(v) => match v.as_int() {
                                    Ok(x) => part = part.wrapping_add(x as u64),
                                    Err(e) => return Err(it.describe(e)),
                                },
                                Err(c) => return Err(it.describe(c)),
                            }
                            i += threads;
                        }
                        Ok(part as i64)
                    }));
                }
                let mut total: u64 = 0;
                for h in handles {
                    match h.join() {
                        Ok(Ok(v)) => total = total.wrapping_add(v as u64),
                        Ok(Err(m)) => return err(m),
                        Err(_) => return err("a `par_run` worker thread panicked"),
                    }
                }
                return Ok(Value::Int(total as i64));
            }
        }
        let mut total: u64 = 0;
        for i in 0..n {
            let (a, b) = chunk_bounds(lo, hi, n, i);
            let v = self.call_decl(&f, vec![Value::Int(a), Value::Int(b)], None)?;
            total = total.wrapping_add(v.as_int()? as u64);
        }
        Ok(Value::Int(total as i64))
    }

    /// `thread_start(work, arg)`: a thread of the program's own, joined by `thread_join(h)`
    /// (`12 § 8.83`). The worker is built exactly like a `par_run` worker — a fresh evaluator over
    /// the same immutable program, its own globals, the crate's prelude — because this evaluator's
    /// environments are `Rc`/`RefCell` and cannot be shared across threads. It differs from
    /// `par_run` in the two ways that matter to a program: it runs *one* call with the argument it
    /// was given and hands that call's number back, and the program decides how many exist.
    ///
    /// Inside a `par_run` chunk the thread runs on the thread that asked for it: the machine is
    /// already busy to its core count, and a chunk that spawned more would multiply it. A thread
    /// this program started may itself ask for `par_run`'s cores — that is the program's decision,
    /// and the language does not parenthesise it.
    /// The scheduler a handle names (docs/12 § 8.87).
    fn sched_of(&self, h: i64) -> R<SchedRef> {
        let t = match self.scheds.lock() {
            Ok(g) => g,
            Err(_) => return err("a scheduler lock was poisoned"),
        };
        if h < 1 || h as usize > t.len() {
            return err(format!("unknown scheduler handle {h}"));
        }
        Ok(t[h as usize - 1].clone())
    }

    /// sched_submit(sched, work, arg): append one job. The job is a path, resolved here, because
    /// a function is not a value this language carries (12 § 8.87).
    fn sched_submit(&mut self, args: &[Expr], env: &Env) -> R<Value> {
        if args.len() != 3 {
            return err("sched_submit takes (scheduler, work, arg)");
        }
        let name = match &args[1] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            _ => return err("the second argument of sched_submit must be a function name"),
        };
        let Some(f) = self.fns.get(&name).cloned() else {
            return err(format!("sched_submit names {name}, which this crate does not define"));
        };
        if f.params.len() != 1 {
            return err(format!("{name} must take one i64: a job is handed one argument"));
        }
        let h = self.eval(&args[0], env)?.as_int()?;
        let a = self.eval(&args[2], env)?.as_int()?;
        let s = self.sched_of(h)?;
        let mut q = match s.q.lock() {
            Ok(g) => g,
            Err(_) => return err("a scheduler lock was poisoned"),
        };
        q.push_back((name, a));
        Ok(Value::Int(0))
    }

    fn thread_start(&mut self, args: &[Expr], env: &Env) -> R<Value> {
        if args.len() != 2 {
            return err("`thread_start` takes (work, arg)");
        }
        let name = match &args[0] {
            Expr::Path(p) if p.len() == 1 => p[0].clone(),
            _ => return err("the first argument of `thread_start` must be a function name"),
        };
        let Some(f) = self.fns.get(&name).cloned() else {
            return err(format!("`thread_start` names `{name}`, which this crate does not define"));
        };
        if f.params.len() != 1 {
            return err(format!("`{name}` must take one `i64`: `thread_start` hands a thread one argument"));
        }
        let a = self.eval(&args[1], env)?.as_int()?;
        if IN_WORKER.with(|b| b.get()) {
            let v = self.call_decl(&f, vec![Value::Int(a)], None)?;
            self.threads.push(ThreadSlot::Done(v.as_int()?));
            return Ok(Value::Int(self.threads.len() as i64));
        }
        let prog = self.prog.clone();
        let opts = self.ui_opts.clone();
        let chans = self.chans.clone();
        let tls_slots = self.tls_slots.clone();
        let heaps = self.heaps.clone();
        let scheds = self.scheds.clone();
        let body = std::thread::spawn(move || -> Result<i64, String> {
            // A thread the program started is not a `par_run` chunk: it may ask for the cores
            // itself, which is exactly what clearing this flag says.
            IN_WORKER.with(|b| b.set(false));
            let mut it = Interp::new(prog, opts);
            it.chans = chans;
            it.tls_slots = tls_slots;
            it.heaps = heaps;
            it.scheds = scheds;
            if let Err(c) = it.prelude() {
                return Err(it.describe(c));
            }
            let Some(f) = it.fns.get(&name).cloned() else {
                return Err(format!("`thread_start` names `{name}`, which this crate does not define"));
            };
            match it.call_decl(&f, vec![Value::Int(a)], None) {
                Ok(v) => v.as_int().map_err(|c| it.describe(c)),
                Err(c) => Err(it.describe(c)),
            }
        });
        self.threads.push(ThreadSlot::Running(body));
        Ok(Value::Int(self.threads.len() as i64))
    }

    fn call_path(&mut self, path: &[String], args: Vec<Value>, env: &Env) -> R<Value> {
        if path.len() == 1 {
            let name = path[0].as_str();
            if let Some(f) = self.fns.get(name).cloned() {
                return self.call_decl(&f, args, None);
            }
            if let Some(v) = env_get(env, name) {
                let v = v.borrow().clone();
                if let Value::Closure(c) = v {
                    return self.call_closure(&c, args);
                }
                return err(format!("`{name}` is not callable"));
            }
            return self.builtin(name, args);
        }
        let ty = path[..path.len() - 1].join("::");
        let name = path[path.len() - 1].clone();
        if let Some(v) = self.native_assoc(&ty, &name, &args)? {
            return Ok(v);
        }
        if let Some(f) = self.assoc.get(&(ty.clone(), name.clone())).cloned() {
            return self.call_decl(&f, args, None);
        }
        if let Some(f) = self.methods.get(&(ty.clone(), name.clone())).cloned() {
            return self.call_decl(&f, args, None);
        }
        err(format!("no function `{ty}::{name}`"))
    }

    // ---- builtins ------------------------------------------------------------------

    fn builtin(&mut self, name: &str, args: Vec<Value>) -> R<Value> {
        let a0 = args.first().cloned().unwrap_or(Value::Unit);
        match name {
            "len" => match &a0 {
                // Bytes, not chars: a `str` is a UTF-8 byte sequence, `byte_at` indexes it by
                // byte, and the `c` backend's `len` is `strlen`. One meaning, two runtimes.
                Value::Str(s) => Ok(Value::Int(s.len() as i64)),
                Value::Bytes(b) => Ok(Value::Int(b.borrow().len() as i64)),
                Value::Arr(v) => Ok(Value::Int(v.borrow().len() as i64)),
                other => err(format!("`len` needs a string or an array, found {}", other.type_name())),
            },
            "abs" => match a0 {
                Value::Int(n) => Ok(Value::Int(n.abs())),
                Value::Float(f) => Ok(Value::Float(f.abs())),
                other => err(format!("`abs` needs a number, found {}", other.type_name())),
            },
            // `zeros(n)`: `n` zeroed `i64`s. The reason it exists is that `[0; n]` is a *value* —
            // the `c` backend materialises it as a compound literal on the stack, which a program
            // with four tables of ten thousand words (a compiler) cannot afford. `zeros` asks the
            // runtime for a buffer instead, so the size of a table stops being a size of a stack
            // frame (`12 § 4.3`).
            "zeros" => {
                let n = a0.as_int()?;
                if n < 0 {
                    return err("`zeros` needs a non-negative length");
                }
                Ok(Value::Arr(Rc::new(RefCell::new(vec![Value::Int(0); n as usize]))))
            }
            "sqrt" => Ok(Value::Float(a0.as_f64()?.sqrt())),
            "sin" => Ok(Value::Float(a0.as_f64()?.sin())),
            "cos" => Ok(Value::Float(a0.as_f64()?.cos())),
            "tan" => Ok(Value::Float(a0.as_f64()?.tan())),
            "atan2" => Ok(Value::Float(a0.as_f64()?.atan2(args.get(1).cloned().unwrap_or(Value::Int(0)).as_f64()?))),
            "floor" => Ok(Value::Float(a0.as_f64()?.floor())),
            "ceil" => Ok(Value::Float(a0.as_f64()?.ceil())),
            "round" => Ok(Value::Float(a0.as_f64()?.round())),
            "pow" => Ok(Value::Float(a0.as_f64()?.powf(args.get(1).cloned().unwrap_or(Value::Int(2)).as_f64()?))),
            "min" => {
                let b = args.get(1).cloned().unwrap_or(Value::Unit);
                if matches!(a0, Value::Int(_)) && matches!(b, Value::Int(_)) {
                    Ok(Value::Int(a0.as_int()?.min(b.as_int()?)))
                } else {
                    Ok(Value::Float(a0.as_f64()?.min(b.as_f64()?)))
                }
            }
            "max" => {
                let b = args.get(1).cloned().unwrap_or(Value::Unit);
                if matches!(a0, Value::Int(_)) && matches!(b, Value::Int(_)) {
                    Ok(Value::Int(a0.as_int()?.max(b.as_int()?)))
                } else {
                    Ok(Value::Float(a0.as_f64()?.max(b.as_f64()?)))
                }
            }
            "now_ms" => Ok(Value::Int(self.elapsed_ms() as i64)),
            // The three builtins a compiler component needs before it can be written in Karat:
            // read a source file, get the byte at an offset, and see the command line.
            "read_file" => {
                let Value::Str(path) = &a0 else {
                    return err(format!("`read_file` needs a path, found {}", a0.type_name()));
                };
                match std::fs::read_to_string(&**path) {
                    Ok(s) => Ok(Value::Str(Rc::new(s))),
                    Err(e) => err(format!("cannot read `{path}`: {e}")),
                }
            }
            // A file as bytes rather than as text. `read_file` answers a `str`, and a `str` is
            // measured with `strlen` in the `c` engine: a file containing a NUL would come back
            // shorter than it is. Anything binary — an image, an object file, a captured frame —
            // is read through this instead (`docs/01 § 19`).
            "read_bytes" => {
                let Value::Str(path) = &a0 else {
                    return err(format!("`read_bytes` needs a path, found {}", a0.type_name()));
                };
                match std::fs::read(&**path) {
                    Ok(v) => Ok(Value::Bytes(Rc::new(RefCell::new(v)))),
                    Err(e) => err(format!("cannot read `{path}`: {e}")),
                }
            }
            // The other half of `read_file`, and the last thing a compiler needs before it can put
            // its own output where it wants it instead of on stdout: `write_file(path, text)`
            // answers with the byte count, and 0 when the path cannot be written — the same
            // "failure is a value, not a trap" stance `kreadfile` takes in `12 § 8.11`.
            "write_file" => {
                let Value::Str(path) = &a0 else {
                    return err(format!("`write_file` needs a path, found {}", a0.type_name()));
                };
                let text = args.get(1).cloned().unwrap_or(Value::Unit).render();
                match std::fs::write(&**path, text.as_bytes()) {
                    Ok(_) => Ok(Value::Int(text.len() as i64)),
                    Err(_) => Ok(Value::Int(0)),
                }
            }
            // The same bytes `read_file` would give, from the pipe: what a compiler that is handed
            // its source on stdin needs, and the one builtin `bootstrap/karatn` could not be
            // written without (`12 § 8.11`).
            "read_stdin" => {
                use std::io::Read as _;
                let mut s = String::new();
                match std::io::stdin().read_to_string(&mut s) {
                    Ok(_) => Ok(Value::Str(Rc::new(s))),
                    Err(e) => err(format!("cannot read stdin: {e}")),
                }
            }
            "byte_at" => {
                let i = args.get(1).cloned().unwrap_or(Value::Int(0)).as_int()?;
                let b = match &a0 {
                    Value::Str(s) => s.as_bytes().get(i.max(0) as usize).copied(),
                    Value::Bytes(v) => v.borrow().get(i.max(0) as usize).copied(),
                    other => {
                        return err(format!("`byte_at` needs a string or bytes, found {}", other.type_name()))
                    }
                };
                // Out of range is 0 rather than a trap: it is the reader a lexer uses while it is
                // still deciding where the end of the file is (`12 § 3`).
                Ok(Value::Int(b.filter(|_| i >= 0).unwrap_or(0) as i64))
            }
            // A byte buffer, because a program that writes an executable writes bytes it computed
            // and `str` cannot hold them: `bytes(n)` is `n` zeroed bytes, `set_byte` is the only
            // way to change one, and an index outside the buffer is a trap, exactly like `a[i]`
            // (`docs/01 § 15`).
            "bytes" => {
                let n = a0.as_int()?;
                if n < 0 {
                    return err("`bytes` needs a non-negative length");
                }
                Ok(Value::Bytes(Rc::new(RefCell::new(vec![0u8; n as usize]))))
            }
            "set_byte" => {
                let Value::Bytes(v) = &a0 else {
                    return err(format!("`set_byte` needs bytes, found {}", a0.type_name()));
                };
                let i = args.get(1).cloned().unwrap_or(Value::Int(0)).as_int()?;
                let val = args.get(2).cloned().unwrap_or(Value::Int(0)).as_int()?;
                let len = v.borrow().len() as i64;
                if i < 0 || i >= len {
                    return coded("E-0700", format!("index {i} is out of bounds for length {len}"));
                }
                v.borrow_mut()[i as usize] = (val & 255) as u8;
                Ok(Value::Unit)
            }
            // `write_bytes(path, b, n)`: the first `n` bytes of `b` (clamped to `len(b)`), and the
            // answer is how many went out, or 0 when the path cannot be written. This is the half
            // of `write_file` that a compiler needs, and the reason it takes a count is that the
            // buffer is usually longer than the image inside it (`12 § 8.11`).
            "write_bytes" => {
                let buf = args.get(1).cloned().unwrap_or(Value::Unit);
                let Value::Bytes(v) = &buf else {
                    return err(format!("`write_bytes` needs bytes, found {}", buf.type_name()));
                };
                let Value::Str(path) = &a0 else {
                    return err(format!("`write_bytes` needs a path, found {}", a0.type_name()));
                };
                let buf = v.borrow();
                let n = args.get(2).cloned().unwrap_or(Value::Int(buf.len() as i64)).as_int()?;
                let n = n.clamp(0, buf.len() as i64) as usize;
                match std::fs::write(&**path, &buf[..n]) {
                    Ok(_) => Ok(Value::Int(n as i64)),
                    Err(_) => Ok(Value::Int(0)),
                }
            }
            // One raw byte to stdout. A `str` is text — `\xNN` is a code point, not a byte — so
            // this is the only way a program can produce bytes that are not UTF-8. A code
            // generator needs it: an executable image is not text (`docs/12 § 7.4`).
            // `exit(code)`: stop here, with this status, printing nothing. A program has values;
            // a *driver* has answers, and one of them is "no" — `karatn` needs to say so to the
            // build system that called it, and `return` cannot (`12 § 8.11`). stdout is flushed
            // first, because a compiler that printed a diagnostic and then failed still earned
            // the diagnostic.
            "exit" => {
                let code = a0.as_int()?;
                use std::io::Write as _;
                std::io::stdout().flush().ok();
                std::io::stderr().flush().ok();
                std::process::exit(code as i32);
            }
            "write_byte" => {
                let b = a0.as_int()?;
                use std::io::Write as _;
                let mut out = std::io::stdout();
                out.write_all(&[(b & 255) as u8]).ok();
                out.flush().ok();
                Ok(Value::Unit)
            }
            "substr" => {
                let Value::Str(s) = &a0 else {
                    return err(format!("`substr` needs a string, found {}", a0.type_name()));
                };
                let from = args.get(1).cloned().unwrap_or(Value::Int(0)).as_int()?;
                let to = args.get(2).cloned().unwrap_or(Value::Int(0)).as_int()?;
                let bytes = s.as_bytes();
                let n = bytes.len() as i64;
                let f = from.clamp(0, n);
                let t = to.clamp(f, n);
                let piece = &bytes[f as usize..t as usize];
                Ok(Value::Str(Rc::new(String::from_utf8_lossy(piece).into_owned())))
            }
            "args" => Ok(Value::Arr(Rc::new(RefCell::new(
                self.argv.iter().cloned().map(|a| Value::Str(Rc::new(a))).collect(),
            )))),
            "arg" => {
                let i = a0.as_int()?;
                let s = if i >= 0 {
                    self.argv.get(i as usize).cloned().unwrap_or_default()
                } else {
                    String::new()
                };
                Ok(Value::Str(Rc::new(s)))
            }
            "sleep_ms" => {
                std::thread::sleep(std::time::Duration::from_millis(a0.as_int()?.max(0) as u64));
                Ok(Value::Unit)
            }
            // The interpreter has no device of its own; it reports what it is. `par_run` and
            // `gpu_run` never reach here — `Expr::Call` resolves them, because their last
            // argument is a function *name* rather than a value (`12 § 9`).
            // `thread_join(h)`: the number the thread's function returned. A handle is never
            // reused, so a second join answers the same value instead of "no such thread"
            // (`12 § 8.83`).
            "thread_join" => {
                let h = a0.as_int()?;
                if h < 1 || h as usize > self.threads.len() {
                    return err(format!("unknown thread handle {h}"));
                }
                let idx = (h - 1) as usize;
                match std::mem::replace(&mut self.threads[idx], ThreadSlot::Done(0)) {
                    ThreadSlot::Done(v) => Ok(Value::Int(v)),
                    ThreadSlot::Running(body) => match body.join() {
                        Ok(Ok(v)) => {
                            self.threads[idx] = ThreadSlot::Done(v);
                            Ok(Value::Int(v))
                        }
                        Ok(Err(m)) => err(m),
                        Err(_) => err("a thread this program started panicked"),
                    },
                }
            }
            // ---- channels (`docs/12 § 8.84`) ------------------------------------------
            // `chan_new()` answers a handle; `chan_send(h, v)` appends a number to the queue the
            // handle names; `chan_recv(h)` waits for one and answers it. The queue is a
            // `VecDeque` under a `Mutex` with a `Condvar` — no bound, because a bound would be a
            // capacity a program cannot exceed (rule 10) — and the table lives in an `Arc` so
            // every thread this program starts sees the same channels.
            "chan_new" => {
                if !args.is_empty() {
                    return err("`chan_new` takes no arguments");
                }
                let mut t = self.chans.lock().unwrap();
                t.push(Arc::new(Chan {
                    q: Mutex::new(VecDeque::new()),
                    cv: Condvar::new(),
                }));
                Ok(Value::Int(t.len() as i64))
            }
            "chan_send" => {
                if args.len() != 2 {
                    return err("`chan_send` takes (handle, value)");
                }
                let h = a0.as_int()?;
                let v = args[1].as_int()?;
                let c = {
                    let t = self.chans.lock().unwrap();
                    if h < 1 || h as usize > t.len() {
                        return err(format!("unknown channel handle {h}"));
                    }
                    t[(h - 1) as usize].clone()
                };
                c.q.lock().unwrap().push_back(v);
                c.cv.notify_one();
                Ok(Value::Int(0))
            }
            "chan_recv" => {
                if args.len() != 1 {
                    return err("`chan_recv` takes (handle)");
                }
                let h = a0.as_int()?;
                let c = {
                    let t = self.chans.lock().unwrap();
                    if h < 1 || h as usize > t.len() {
                        return err(format!("unknown channel handle {h}"));
                    }
                    t[(h - 1) as usize].clone()
                };
                let mut q = c.q.lock().unwrap();
                while q.is_empty() {
                    q = match c.cv.wait(q) {
                        Ok(g) => g,
                        Err(_) => return err("a channel lock was poisoned"),
                    };
                }
                Ok(Value::Int(q.pop_front().unwrap()))
            }
            // ---- thread-local storage (`docs/12 § 8.85`) -------------------------------
            // A slot number is process-wide and never reused; the value in it is per OS thread,
            // which is what `TLS_VALS` is: one `Vec<i64>` per thread, grown to the slot it writes.
            "tls_new" => {
                if !args.is_empty() {
                    return err("`tls_new` takes no arguments");
                }
                Ok(Value::Int(self.tls_slots.fetch_add(1, Ordering::Relaxed) as i64 + 1))
            }
            "tls_set" => {
                if args.len() != 2 {
                    return err("`tls_set` takes (slot, value)");
                }
                let h = a0.as_int()?;
                let v = args[1].as_int()?;
                if h < 1 || h as usize > self.tls_slots.load(Ordering::Relaxed) {
                    return err(format!("unknown thread-local slot {h}"));
                }
                TLS_VALS.with(|c| {
                    let mut b = c.borrow_mut();
                    let i = h as usize - 1;
                    if b.len() <= i {
                        b.resize(i + 1, 0);
                    }
                    b[i] = v;
                });
                Ok(Value::Int(0))
            }
            "tls_get" => {
                if args.len() != 1 {
                    return err("`tls_get` takes (slot)");
                }
                let h = a0.as_int()?;
                if h < 1 || h as usize > self.tls_slots.load(Ordering::Relaxed) {
                    return err(format!("unknown thread-local slot {h}"));
                }
                Ok(Value::Int(
                    TLS_VALS.with(|c| c.borrow().get(h as usize - 1).copied().unwrap_or(0)),
                ))
            }
            // ---- a heap two threads can name (`docs/12 § 8.86`) -------------------------
            // One growable `Vec<i64>` behind an `Arc<Mutex<…>>` per handle. Both engines share the
            // block, so the length a thread reads is what the block holds rather than what the
            // thread put there — the difference `heap_len` after two pushes measured.
            "heap_new" => {
                if !args.is_empty() {
                    return err("`heap_new` takes no arguments");
                }
                let mut t = match self.heaps.lock() {
                    Ok(g) => g,
                    Err(_) => return err("a heap lock was poisoned"),
                };
                t.push(Arc::new(Mutex::new(Vec::new())));
                Ok(Value::Int(t.len() as i64))
            }
            "heap_push" => {
                if args.len() != 2 {
                    return err("`heap_push` takes (heap, value)");
                }
                let h = a0.as_int()?;
                let v = args[1].as_int()?;
                let b = self.heap_of(h)?;
                let mut g = match b.lock() {
                    Ok(g) => g,
                    Err(_) => return err("a heap lock was poisoned"),
                };
                g.push(v);
                Ok(Value::Int(g.len() as i64))
            }
            "heap_len" => {
                if args.len() != 1 {
                    return err("`heap_len` takes (heap)");
                }
                let b = self.heap_of(a0.as_int()?)?;
                let n = match b.lock() {
                    Ok(g) => g.len() as i64,
                    Err(_) => return err("a heap lock was poisoned"),
                };
                Ok(Value::Int(n))
            }
            "heap_at" => {
                if args.len() != 2 {
                    return err("`heap_at` takes (heap, index)");
                }
                let b = self.heap_of(a0.as_int()?)?;
                let i = args[1].as_int()?;
                let n = match b.lock() {
                    Ok(g) => g.len() as i64,
                    Err(_) => return err("a heap lock was poisoned"),
                };
                if i < 0 || i >= n {
                    return err(format!("heap index {i} is outside a block of {n}"));
                }
                let v = match b.lock() {
                    Ok(g) => g[i as usize],
                    Err(_) => return err("a heap lock was poisoned"),
                };
                Ok(Value::Int(v))
            }
            // ---- the machine (`docs/12 § 8.88`) -----------------------------------------
            // A program built with `--no-os` has no console, no file and no socket: it has an
            // address and it writes bytes there. The evaluator keeps that address space as a
            // buffer, so an address outside it is a diagnostic here and a fault there — and the
            // window is the one the gate maps the image into.
            "__store8" => {
                if args.len() != 2 {
                    return err("`__store8` takes (address, byte)");
                }
                let a = args[0].as_int()?;
                let v = args[1].as_int()?;
                let off = match a.checked_sub(MACH_BASE) {
                    Some(o) if o >= 0 && (o as usize) < MACH_SIZE => o as usize,
                    _ => return err(format!("`__store8` address {a} is outside the machine window at {}", MACH_BASE)),
                };
                self.machine[off] = (v as u64 & 0xff) as u8;
                Ok(Value::Unit)
            }
            "__load8" => {
                if args.len() != 1 {
                    return err("`__load8` takes (address)");
                }
                let a = args[0].as_int()?;
                let off = match a.checked_sub(MACH_BASE) {
                    Some(o) if o >= 0 && (o as usize) < MACH_SIZE => o as usize,
                    _ => return err(format!("`__load8` address {a} is outside the machine window at {}", MACH_BASE)),
                };
                Ok(Value::Int(self.machine[off] as i64))
            }            // ---- a scheduler (`docs/12 § 8.87`) -----------------------------------------
            // `sched_new` names a queue, `sched_submit` (special-cased above) appends a job,
            // `sched_wait` runs them on this thread and answers how many ran, and `sched_stop`
            // answers 0 because an evaluator has no workers to stop.
            "sched_new" => {
                if args.len() != 1 {
                    return err("`sched_new` takes (workers)");
                }
                let mut t = match self.scheds.lock() {
                    Ok(g) => g,
                    Err(_) => return err("a scheduler lock was poisoned"),
                };
                t.push(Arc::new(Sched { q: Mutex::new(VecDeque::new()) }));
                Ok(Value::Int(t.len() as i64))
            }
            "sched_wait" => {
                if args.len() != 1 {
                    return err("`sched_wait` takes (scheduler)");
                }
                let s = self.sched_of(a0.as_int()?)?;
                let mut jobs: Vec<(String, i64)> = Vec::new();
                {
                    let mut q = match s.q.lock() {
                        Ok(g) => g,
                        Err(_) => return err("a scheduler lock was poisoned"),
                    };
                    while let Some(j) = q.pop_front() {
                        jobs.push(j);
                    }
                }
                let mut n = 0;
                for (name, a) in jobs {
                    let Some(f) = self.fns.get(&name).cloned() else {
                        return err(format!("`sched_submit` named `{name}`, which this crate does not define"));
                    };
                    self.call_decl(&f, vec![Value::Int(a)], None)?;
                    n += 1;
                }
                Ok(Value::Int(n))
            }
            "sched_stop" => {
                if args.len() != 1 {
                    return err("`sched_stop` takes (scheduler)");
                }
                self.sched_of(a0.as_int()?)?;
                Ok(Value::Int(0))
            }
            "cores" => Ok(Value::Int(
                std::thread::available_parallelism().map(|n| n.get() as i64).unwrap_or(1),
            )),
            "gpu_device" => Ok(Value::Str(Rc::new("none (interpreter)".to_string()))),
            "rand" => {
                // xorshift64*: deterministic, so a demo looks the same twice.
                self.rng ^= self.rng >> 12;
                self.rng ^= self.rng << 25;
                self.rng ^= self.rng >> 27;
                let v = self.rng.wrapping_mul(0x2545F4914F6CDD1D);
                Ok(Value::Int((v >> 11) as i64))
            }
            // ---- sockets (`docs/12 § 8.81`) ------------------------------------------
            // `tcp_listen(port)` binds `127.0.0.1`, `tcp_listen6(port)` binds `::1`, and both
            // answer a handle or 0. Loopback on purpose: a test that can be run twice on the
            // same box, in any order, on a machine with no network at all.
            "tcp_listen" | "tcp_listen6" => {
                let port = a0.as_int()?;
                if !(0..=65535).contains(&port) {
                    return err(format!("port {port} is not in 0..=65535"));
                }
                let addr = if name == "tcp_listen6" {
                    format!("[::1]:{port}")
                } else {
                    format!("127.0.0.1:{port}")
                };
                match std::net::TcpListener::bind(&addr) {
                    Ok(l) => {
                        let h = self.net_store(NetSlot::Listener(l));
                        Ok(Value::Int(h))
                    }
                    Err(_) => Ok(Value::Int(0)),
                }
            }
            // `tcp_connect(port)` / `tcp_connect6(port)`: the other end, so that one program can
            // hold both halves of a conversation. The kernel completes the handshake into the
            // listener's backlog, so this returns before the `accept` that will collect it.
            "tcp_connect" | "tcp_connect6" => {
                let port = a0.as_int()?;
                if !(0..=65535).contains(&port) {
                    return err(format!("port {port} is not in 0..=65535"));
                }
                let addr = if name == "tcp_connect6" {
                    format!("[::1]:{port}")
                } else {
                    format!("127.0.0.1:{port}")
                };
                match std::net::TcpStream::connect(&addr) {
                    Ok(s) => {
                        let h = self.net_store(NetSlot::Stream(s));
                        Ok(Value::Int(h))
                    }
                    Err(_) => Ok(Value::Int(0)),
                }
            }
            // `tcp_accept(listener)`: block until one connection arrives, answer its handle.
            "tcp_accept" => {
                let h = a0.as_int()?;
                let got = match self.net.slots.get(&h) {
                    Some(NetSlot::Listener(l)) => Some(l.accept()),
                    None => None,
                    Some(NetSlot::Stream(_)) => None,
                };
                match got {
                    None => err(format!("`{h}` is not a listening socket")),
                    Some(Ok((s, _))) => {
                        let h = self.net_store(NetSlot::Stream(s));
                        Ok(Value::Int(h))
                    }
                    Some(Err(_)) => Ok(Value::Int(0)),
                }
            }
            // `tcp_read(conn, buf, n)`: one read — what one `recv` returned, never more than `n`
            // and never more than `len(buf)`. The answer is the count, 0 when the peer closed,
            // -1 on error. One read is *not* a whole message: framing is the protocol's business,
            // and a program that assumes otherwise is the bug `12 § 8.80` was written about.
            "tcp_read" => {
                let h = a0.as_int()?;
                let buf = args.get(1).cloned().unwrap_or(Value::Unit);
                let Value::Bytes(b) = &buf else {
                    return err(format!("`tcp_read` needs bytes to fill, found {}", buf.type_name()));
                };
                let len = b.borrow().len() as i64;
                let n = args.get(2).cloned().unwrap_or(Value::Int(len)).as_int()?.clamp(0, len);
                let mut tmp = vec![0u8; n as usize];
                let got = match self.net.slots.get_mut(&h) {
                    Some(NetSlot::Stream(s)) => Some(std::io::Read::read(&mut *s, &mut tmp)),
                    _ => None,
                };
                match got {
                    None => err(format!("`{h}` is not a connected socket")),
                    Some(Ok(k)) => {
                        b.borrow_mut()[..k].copy_from_slice(&tmp[..k]);
                        Ok(Value::Int(k as i64))
                    }
                    Some(Err(_)) => Ok(Value::Int(-1)),
                }
            }
            // `tcp_write(conn, s)`: every byte of `s` or an error — a partial send is a write
            // that finished, and the answer is the count, so a caller can check it against
            // `len(s)`. -1 when the socket is not one or the send failed.
            "tcp_write" => {
                let h = a0.as_int()?;
                let s = args.get(1).cloned().unwrap_or(Value::Unit);
                let Value::Str(s) = &s else {
                    return err(format!("`tcp_write` needs a string, found {}", s.type_name()));
                };
                let n = s.len() as i64;
                let sent = match self.net.slots.get_mut(&h) {
                    Some(NetSlot::Stream(t)) => Some(std::io::Write::write_all(&mut *t, s.as_bytes())),
                    _ => None,
                };
                match sent {
                    None => err(format!("`{h}` is not a connected socket")),
                    Some(Ok(())) => Ok(Value::Int(n)),
                    Some(Err(_)) => Ok(Value::Int(-1)),
                }
            }
            // `tcp_close(h)`: drop the handle, either kind. 0 when it was one, -1 when it was not
            // — the answer a `defer`-less language needs to close twice without caring.
            "tcp_close" => {
                let h = a0.as_int()?;
                Ok(Value::Int(if self.net.slots.remove(&h).is_some() { 0 } else { -1 }))
            }
            other => err(format!("unknown function `{other}`")),
        }
    }

    /// Hand a socket a number and remember which socket that number is. Handles are never
    /// reused, so a handle that has been closed is a runtime error instead of reaching whatever
    /// took its place — the smallest thing that can stand in for a lifetime (`12 § 8.81`).
    fn net_store(&mut self, slot: NetSlot) -> i64 {
        let h = self.net.next;
        self.net.next += 1;
        self.net.slots.insert(h, slot);
        h
    }

    /// `Type::name(..)` for the native `ui` types. `Ok(None)` means "not mine".
    fn native_assoc(&mut self, ty: &str, name: &str, args: &[Value]) -> R<Option<Value>> {
        let v = match (ty, name) {
            ("Color", "rgb") => {
                let (r, g, b) = (args.first(), args.get(1), args.get(2));
                match (r, g, b) {
                    (Some(r), Some(g), Some(b)) => Some(color_value(Color {
                        r: r.as_int()? as u8,
                        g: g.as_int()? as u8,
                        b: b.as_int()? as u8,
                    })),
                    _ => return err("`Color::rgb` needs three components"),
                }
            }
            ("Color", "rgb_u24") => match args.first() {
                Some(v) => {
                    let n = v.as_int()? as u32;
                    Some(color_value(Color { r: (n >> 16) as u8, g: (n >> 8) as u8, b: n as u8 }))
                }
                None => return err("`Color::rgb_u24` needs one value"),
            },
            ("Color", "gray") => match args.first() {
                Some(v) => {
                    let n = v.as_int()? as u8;
                    Some(color_value(Color { r: n, g: n, b: n }))
                }
                None => return err("`Color::gray` needs one value"),
            },
            ("Rect", "new") => {
                let mut n = [0i64; 4];
                for (i, slot) in n.iter_mut().enumerate() {
                    *slot = args.get(i).cloned().unwrap_or(Value::Int(0)).as_int()?;
                }
                Some(rect_value(Rect { x: n[0] as i32, y: n[1] as i32, w: n[2] as i32, h: n[3] as i32 }))
            }
            ("App", "new") => {
                let title = match args.first() {
                    Some(Value::Str(s)) => (**s).clone(),
                    Some(other) => other.render(),
                    None => "karat".to_string(),
                };
                let w = args.get(1).cloned().unwrap_or(Value::Int(720)).as_int()? as i32;
                let h = args.get(2).cloned().unwrap_or(Value::Int(470)).as_int()? as i32;
                Some(Value::Native(Native::App(Rc::new(RefCell::new(AppState {
                    title,
                    w,
                    h,
                    draw: None,
                })))))
            }
            ("Exit", _) => Some(Value::Unit),
            _ => None,
        };
        Ok(v)
    }

    // ---- statements ----------------------------------------------------------------

    fn block(&mut self, b: &Block, env: &Env) -> R<Value> {
        let n = b.stmts.len();
        for (i, st) in b.stmts.iter().enumerate() {
            let is_last = i + 1 == n;
            if let Stmt::Expr(e, false) = st {
                if is_last {
                    return self.eval(e, env);
                }
            }
            if let Some(v) = self.stmt(st, env)? {
                if is_last {
                    return Ok(v);
                }
            }
        }
        Ok(Value::Unit)
    }

    /// Runs one statement. `Some(v)` ends the block with that value.
    fn stmt(&mut self, st: &Stmt, env: &Env) -> R<Option<Value>> {
        match st {
            Stmt::Let(name, e) => {
                let v = self.eval(e, env)?;
                env_declare(env, name, v);
                Ok(None)
            }
            Stmt::Assign(target, op, e) => {
                let rhs = self.eval(e, env)?;
                match target {
                    Expr::Path(p) if p.len() == 1 => {
                        let slot = env_get(env, &p[0]);
                        let Some(slot) = slot else {
                            return err(format!("assignment to undeclared `{}`", p[0]));
                        };
                        let newv = match op {
                            Some(o) => {
                                let cur = slot.borrow().clone();
                                self.binop(o, cur, rhs)?
                            }
                            None => rhs,
                        };
                        *slot.borrow_mut() = newv;
                        Ok(None)
                    }
                    Expr::Field(obj, name) => {
                        let o = self.eval(obj, env)?;
                        if let Value::Obj(o) = o {
                            let newv = match op {
                                Some(o_) => {
                                    let cur = o.get(name).unwrap_or(Value::Unit);
                                    self.binop(o_, cur, rhs)?
                                }
                                None => rhs,
                            };
                            o.set(name, newv);
                            Ok(None)
                        } else {
                            err("field assignment needs a struct")
                        }
                    }
                    Expr::Index(arr, idx) => {
                        let a = self.eval(arr, env)?;
                        let i = self.eval(idx, env)?.as_int()?;
                        if let Value::Arr(a) = a {
                            // Every borrow of the cell is scoped to one statement here: reading the
                            // old value, computing the new one and writing it back must not overlap,
                            // or `RefCell` panics instead of the language reporting anything. The
                            // first version held `borrow_mut()` across the `op == None` branch and
                            // aborted the process on `a[i] = v` — a crash, and the one construct
                            // the `c` backend refuses by name.
                            let newv = {
                                let v = a.borrow();
                                if i < 0 || i as usize >= v.len() {
                                    return coded(
                                        "E-0700",
                                        format!("index {i} is out of bounds for length {}", v.len()),
                                    );
                                }
                                let cur = v[i as usize].clone();
                                drop(v);
                                match op {
                                    Some(o_) => self.binop(o_, cur, rhs)?,
                                    None => rhs,
                                }
                            };
                            let len = a.borrow().len();
                            if i < 0 || i as usize >= len {
                                return coded(
                                    "E-0700",
                                    format!("index {i} is out of bounds for length {len}"),
                                );
                            }
                            a.borrow_mut()[i as usize] = newv;
                            Ok(None)
                        } else {
                            err("index assignment needs an array")
                        }
                    }
                    _ => err("cannot assign to this expression"),
                }
            }
            Stmt::Expr(e, _) => {
                self.eval(e, env)?;
                Ok(None)
            }
            Stmt::Block(b) => {
                let scope = new_env(Some(env.clone()));
                Ok(Some(self.block(b, &scope)?))
            }
            Stmt::If(cond, then, els) => {
                if self.eval(cond, env)?.as_bool()? {
                    let scope = new_env(Some(env.clone()));
                    Ok(Some(self.block(then, &scope)?))
                } else if let Some(e) = els {
                    self.stmt(e, env)
                } else {
                    Ok(Some(Value::Unit))
                }
            }
            Stmt::While(cond, body, _inv) => {
                loop {
                    if !self.eval(cond, env)?.as_bool()? {
                        break;
                    }
                    match self.block(body, env) {
                        Ok(_) => {}
                        Err(Ctl::Brk) => break,
                        Err(Ctl::Cont) => continue,
                        Err(e) => return Err(e),
                    }
                }
                Ok(None)
            }
            Stmt::Loop(body, _inv) => {
                loop {
                    match self.block(body, env) {
                        Ok(_) => {}
                        Err(Ctl::Brk) => break,
                        Err(Ctl::Cont) => continue,
                        Err(e) => return Err(e),
                    }
                }
                Ok(None)
            }
            Stmt::For(name, iter, body) => {
                // One scope per loop, not per iteration: rebinding a cell is a write,
                // where a fresh scope would be an allocation on the hot path.
                let scope = new_env(Some(env.clone()));
                if let Expr::Range(a, b, inclusive) = iter {
                    let mut i = self.eval(a, env)?.as_int()?;
                    let end = self.eval(b, env)?.as_int()?;
                    while if *inclusive { i <= end } else { i < end } {
                        env_declare(&scope, name, Value::Int(i));
                        match self.block(body, &scope) {
                            Ok(_) => {}
                            Err(Ctl::Brk) => break,
                            Err(Ctl::Cont) => {}
                            Err(e) => return Err(e),
                        }
                        i += 1;
                    }
                    return Ok(None);
                }
                let v = self.eval(iter, env)?;
                let items: Vec<Value> = match &v {
                    Value::Arr(a) => a.borrow().clone(),
                    Value::Str(s) => s.chars().map(|c| Value::Str(Rc::new(c.to_string()))).collect(),
                    other => return err(format!("`for` needs an array or a range, found {}", other.type_name())),
                };
                for item in items {
                    env_declare(&scope, name, item);
                    match self.block(body, &scope) {
                        Ok(_) => {}
                        Err(Ctl::Brk) => break,
                        Err(Ctl::Cont) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(None)
            }
            Stmt::Return(e) => {
                let v = match e {
                    Some(e) => self.eval(e, env)?,
                    None => Value::Unit,
                };
                Err(Ctl::Ret(v))
            }
            Stmt::Break => Err(Ctl::Brk),
            Stmt::Continue => Err(Ctl::Cont),
            Stmt::Match(scrut, arms) => {
                let v = self.eval(scrut, env)?;
                for (pat, body) in arms {
                    let scope = new_env(Some(env.clone()));
                    let hit = match pat {
                        Pat::Wild => true,
                        Pat::Lit(e) => {
                            let lit = self.eval(e, env)?;
                            eqv(&v, &lit)
                        }
                        Pat::Name(n) => {
                            env_declare(&scope, n, v.clone());
                            true
                        }
                    };
                    if hit {
                        let v = self.block(body, &scope)?;
                        return Ok(Some(v));
                    }
                }
                err("no `match` arm matched")
            }
        }
    }

    // ---- expressions ---------------------------------------------------------------

    pub fn eval(&mut self, e: &Expr, env: &Env) -> R<Value> {
        match e {
            Expr::Unit => Ok(Value::Unit),
            Expr::Int(n) => Ok(Value::Int(*n)),
            Expr::Float(f) => Ok(Value::Float(*f)),
            Expr::Str(s) => Ok(Value::Str(Rc::new(s.clone()))),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Array(items) => {
                let mut v = Vec::with_capacity(items.len());
                for it in items {
                    v.push(self.eval(it, env)?);
                }
                Ok(Value::Arr(Rc::new(RefCell::new(v))))
            }
            Expr::Path(path) => {
                if path.len() == 1 {
                    if let Some(slot) = env_get(env, &path[0]) {
                        return Ok(slot.borrow().clone());
                    }
                    if let Some(v) = self.consts.get(&path[0]) {
                        return Ok(v.clone());
                    }
                    // A bare function name used as a value is not supported; say so clearly.
                    if self.fns.contains_key(&path[0]) {
                        return err(format!("`{}` is a function; call it with `()`", path[0]));
                    }
                    return err(format!("undefined name `{}`", path[0]));
                }
                let joined = path.join("::");
                if let Some(v) = self.consts.get(&joined) {
                    return Ok(v.clone());
                }
                match joined.as_str() {
                    "Color::WHITE" => Ok(color_value(Color { r: 255, g: 255, b: 255 })),
                    "Color::BLACK" => Ok(color_value(Color { r: 0, g: 0, b: 0 })),
                    "Color::GRAY" => Ok(color_value(Color { r: 128, g: 128, b: 128 })),
                    _ => err(format!("undefined name `{joined}`")),
                }
            }
            Expr::Closure(params, _ret, body) => Ok(Value::Closure(Rc::new(ClosureVal {
                // The evaluator calls a closure by binding names, so an annotation is text the
                // `c` backend needs and this engine does not (`12 § 8.116`).
                params: params.iter().map(|(n, _)| n.clone()).collect(),
                body: body.clone(),
                env: env.clone(),
            }))),
            Expr::Unary(op, x) => {
                let v = self.eval(x, env)?;
                match op.as_str() {
                    "-" => match v {
                        Value::Int(n) => Ok(Value::Int(-n)),
                        Value::Float(f) => Ok(Value::Float(-f)),
                        other => err(format!("cannot negate {}", other.type_name())),
                    },
                    "!" => Ok(Value::Bool(!v.as_bool()?)),
                    _ => Ok(v),
                }
            }
            Expr::Binary(op, a, b) => {
                if op == "&&" {
                    let l = self.eval(a, env)?.as_bool()?;
                    return if l { Ok(Value::Bool(self.eval(b, env)?.as_bool()?)) } else { Ok(Value::Bool(false)) };
                }
                if op == "||" {
                    let l = self.eval(a, env)?.as_bool()?;
                    return if l { Ok(Value::Bool(true)) } else { Ok(Value::Bool(self.eval(b, env)?.as_bool()?)) };
                }
                let l = self.eval(a, env)?;
                let r = self.eval(b, env)?;
                self.binop(op, l, r)
            }
            Expr::Cast(x, ty) => {
                let v = self.eval(x, env)?;
                cast(v, ty)
            }
            Expr::StructLit(name, fields) => {
                let mut fs = Vec::with_capacity(fields.len());
                for (n, e) in fields {
                    fs.push((n.clone(), self.eval(e, env)?));
                }
                Ok(Value::Obj(Rc::new(ObjVal { name: name.clone(), fields: RefCell::new(fs) })))
            }
            Expr::Field(x, name) => {
                let v = self.eval(x, env)?;
                match v {
                    Value::Obj(o) => o.get(name).ok_or_else(|| Ctl::Err(format!("`{}` has no field `{name}`", o.name))),
                    other => err(format!("{} has no fields", other.type_name())),
                }
            }
            Expr::Index(x, i) => {
                let v = self.eval(x, env)?;
                let idx = self.eval(i, env)?.as_int()?;
                match v {
                    Value::Arr(a) => {
                        let a = a.borrow();
                        if idx < 0 || idx as usize >= a.len() {
                            return coded("E-0700", format!("index {idx} is out of bounds for length {}", a.len()));
                        }
                        Ok(a[idx as usize].clone())
                    }
                    Value::Str(s) => {
                        let cs: Vec<char> = s.chars().collect();
                        if idx < 0 || idx as usize >= cs.len() {
                            return coded("E-0700", format!("index {idx} is out of bounds for length {}", cs.len()));
                        }
                        Ok(Value::Str(Rc::new(cs[idx as usize].to_string())))
                    }
                    other => err(format!("cannot index {}", other.type_name())),
                }
            }
            Expr::Call(f, args) => {
                if let Expr::Path(path) = &**f {
                    if path.len() == 1 && (path[0] == "par_run" || path[0] == "gpu_run") {
                        return self.accel(&path[0], args, env);
                    }
                    // `thread_start` takes a *path*, like `par_run`'s chunk function: the language
                    // still has no first-class functions (`12 § 8.83`).
                    if path.len() == 1 && path[0] == "thread_start" {
                        return self.thread_start(args, env);
                    }
                    // sched_submit takes a path for the same reason (12 § 8.87).
                    if path.len() == 1 && path[0] == "sched_submit" {
                        return self.sched_submit(args, env);
                    }
                }
                let mut argv = Vec::with_capacity(args.len());
                for a in args {
                    argv.push(self.eval(a, env)?);
                }
                match &**f {
                    Expr::Path(path) => self.call_path(path, argv, env),
                    other => {
                        let v = self.eval(other, env)?;
                        match v {
                            Value::Closure(c) => self.call_closure(&c, argv),
                            other => err(format!("{} is not callable", other.type_name())),
                        }
                    }
                }
            }
            Expr::Method(recv, name, args) => {
                let r = self.eval(recv, env)?;
                let mut argv = Vec::with_capacity(args.len());
                for a in args {
                    argv.push(self.eval(a, env)?);
                }
                self.method(r, name, argv)
            }
            Expr::Range(..) => err("a range is only valid in a `for` head"),
            Expr::If(cond, then, els) => {
                if self.eval(cond, env)?.as_bool()? {
                    self.block(then, env)
                } else {
                    self.block(els, env)
                }
            }
            Expr::Macro(name, args) => {
                let mut argv = Vec::with_capacity(args.len());
                for a in args {
                    argv.push(self.eval(a, env)?);
                }
                self.macro_call(name, argv, env)
            }
        }
    }

    fn get_indexed(&self, v: &Value, i: i64) -> R<Value> {
        match v {
            Value::Arr(a) => {
                let a = a.borrow();
                if i < 0 || i as usize >= a.len() {
                    return coded("E-0700", format!("index {i} is out of bounds for length {}", a.len()));
                }
                Ok(a[i as usize].clone())
            }
            _ => err("not indexable"),
        }
    }

    fn method(&mut self, recv: Value, name: &str, args: Vec<Value>) -> R<Value> {
        match recv {
            Value::Native(n) => self.native_method(n, name, args),
            Value::Obj(o) => {
                let key = (o.name.clone(), name.to_string());
                if let Some(f) = self.methods.get(&key).cloned() {
                    return self.call_decl(&f, args, Some(Value::Obj(o.clone())));
                }
                err(format!("`{}` has no method `{name}`", o.name))
            }
            Value::Arr(a) => match name {
                "len" => Ok(Value::Int(a.borrow().len() as i64)),
                "push" => {
                    a.borrow_mut().push(args.into_iter().next().unwrap_or(Value::Unit));
                    Ok(Value::Unit)
                }
                // `pop` on an empty array is a read at `n - 1`, so it is the same obligation an
                // index is and answers the same sentence (`12 § 8.110`): the element a program
                // asked for does not exist, and the two engines must say so alike rather than one
                // inventing `()`. `pop` is not a way to ask a question, it is a read.
                "pop" => {
                    let len = a.borrow().len() as i64;
                    if len == 0 {
                        return coded("E-0700", "index -1 is out of bounds for length 0");
                    }
                    Ok(a.borrow_mut().pop().unwrap())
                }
                "clear" => {
                    a.borrow_mut().clear();
                    Ok(Value::Unit)
                }
                // `insert` and `remove` edit the middle (`12 § 8.112`). Both bounds are one index
                // obligation with an upper end that differs by one — an insert at `n` is an append
                // — and both answer E-0700 with the numbers that actually apply, because a middle
                // edit is `a[i]`-shaped work and not a query.
                "insert" => {
                    let len = a.borrow().len() as i64;
                    let i = args.first().cloned().unwrap_or(Value::Int(len)).as_int()?;
                    if i < 0 || i > len {
                        return coded(
                            "E-0700",
                            &format!("index {i} is out of bounds for length {len}"),
                        );
                    }
                    let v = args.get(1).cloned().unwrap_or(Value::Unit);
                    a.borrow_mut().insert(i as usize, v);
                    Ok(Value::Unit)
                }
                "remove" => {
                    let len = a.borrow().len() as i64;
                    let i = args.first().cloned().unwrap_or(Value::Int(0)).as_int()?;
                    if i < 0 || i >= len {
                        return coded(
                            "E-0700",
                            &format!("index {i} is out of bounds for length {len}"),
                        );
                    }
                    Ok(a.borrow_mut().remove(i as usize))
                }
                "get" => {
                    let i = args.first().cloned().unwrap_or(Value::Int(0)).as_int()?;
                    self.get_indexed(&Value::Arr(a), i)
                }
                "join" => {
                    let sep = match args.first() {
                        Some(Value::Str(s)) => (**s).clone(),
                        _ => ", ".to_string(),
                    };
                    let parts: Vec<String> = a.borrow().iter().map(|v| v.render()).collect();
                    Ok(Value::Str(Rc::new(parts.join(&sep))))
                }
                other => err(format!("arrays have no method `{other}`")),
            },
            Value::Str(s) => match name {
                // Bytes, not chars: `12 § 2` says an offset computed from `len` indexes the
                // same byte in both runtimes, and the `c` backend has only `strlen`. The
                // interpreter was the outlier, and a front end written in Karat found it.
                "len" => Ok(Value::Int(s.len() as i64)),
                "to_string" => Ok(Value::Str(s.clone())),
                "to_upper" => Ok(Value::Str(Rc::new(s.to_uppercase()))),
                "to_lower" => Ok(Value::Str(Rc::new(s.to_lowercase()))),
                "trim" => Ok(Value::Str(Rc::new(s.trim().to_string()))),
                "repeat" => {
                    let n = args.first().cloned().unwrap_or(Value::Int(1)).as_int()?;
                    Ok(Value::Str(Rc::new(s.repeat(n.max(0) as usize))))
                }
                "contains" => {
                    let needle = args.first().map(|v| v.render()).unwrap_or_default();
                    Ok(Value::Bool(s.contains(&needle)))
                }
"starts_with" => Ok(Value::Bool(s.starts_with(&args.first().map(|v| v.render()).unwrap_or_default()))),
                // The three questions a text program asks and `str` did not answer (`12 § 8.115`).
                // `ends_with` was *typed* in the `c` backend's table since that table was written
                // and implemented in neither engine, so the table was a claim and not a fact.
                "ends_with" => Ok(Value::Bool(s.ends_with(&args.first().map(|v| v.render()).unwrap_or_default()))),
                // `find` answers a byte offset or -1, the same total answer `byte_at` gives for
                // out of range: `len` is bytes (`12 § 2`), so the offset indexes the byte the
                // `c` runtime's `strstr` found.
                "find" => {
                    let needle = args.first().map(|v| v.render()).unwrap_or_default();
                    Ok(Value::Int(match s.find(&needle) {
                        Some(i) => i as i64,
                        None => -1,
                    }))
                }
                // `str::replace`'s rule, including its empty needle: `to` before the first byte,
                // between every pair and after the last — Rust's own behaviour, so the two
                // engines' answers are the same text rather than two reasonable readings.
                "replace" => {
                    let from = args.first().map(|v| v.render()).unwrap_or_default();
                    let to = args.get(1).map(|v| v.render()).unwrap_or_default();
                    Ok(Value::Str(Rc::new(s.replace(&from, &to))))
                }
                "split" => {
                    let sep = args.first().map(|v| v.render()).unwrap_or_default();
                    let parts: Vec<Value> = s.split(&sep).map(|p| Value::Str(Rc::new(p.to_string()))).collect();
                    Ok(Value::Arr(Rc::new(RefCell::new(parts))))
                }
                "parse" => s
                    .trim()
                    .parse::<i64>()
                    .map(Value::Int)
                    .map_err(|_| Ctl::Err(format!("`{s}` is not an integer"))),
                other => err(format!("strings have no method `{other}`")),
            },
            Value::Bytes(b) => match name {
                // `.len()` is `len(b)` under another name: a byte buffer counts its own count
                // word, and the builtin has answered this since `01 § 19` was written. The
                // method spelling was the one gap — it is now three engines' answer, not two
                // (`12 § 8.62`).
                "len" => Ok(Value::Int(b.borrow().len() as i64)),
                other => err(format!("bytes has no method `{other}`")),
            },
            Value::Int(n) => match name {
                "to_string" => Ok(Value::Str(Rc::new(n.to_string()))),
                "abs" => Ok(Value::Int(n.abs())),
                other => err(format!("integers have no method `{other}`")),
            },
            Value::Float(f) => match name {
                "to_string" => Ok(Value::Str(Rc::new(fmt_float(f)))),
                "to_fixed" => {
                    let d = args.first().cloned().unwrap_or(Value::Int(2)).as_int()?.clamp(0, 10) as usize;
                    Ok(Value::Str(Rc::new(format!("{f:.d$}"))))
                }
                "abs" => Ok(Value::Float(f.abs())),
                "floor" => Ok(Value::Float(f.floor())),
                other => err(format!("floats have no method `{other}`")),
            },
            Value::Bool(b) => match name {
                "to_string" => Ok(Value::Str(Rc::new(b.to_string()))),
                other => err(format!("booleans have no method `{other}`")),
            },
            other => err(format!("{} has no method `{name}`", other.type_name())),
        }
    }

    fn macro_call(&mut self, name: &str, args: Vec<Value>, env: &Env) -> R<Value> {
        let short = name.rsplit("::").next().unwrap_or(name);
        match short {
            "println" => {
                let s = self.format_args(&args, env)?;
                // Write, ignore the error: `karat run … | head` closes the pipe, and panic-
                // ing on that would be a worse answer than a truncated program.
                let _ = writeln!(std::io::stdout(), "{s}");
                Ok(Value::Unit)
            }
            "print" => {
                let s = self.format_args(&args, env)?;
                let _ = write!(std::io::stdout(), "{s}");
                let _ = std::io::stdout().flush();
                Ok(Value::Unit)
            }
            "eprintln" => {
                let s = self.format_args(&args, env)?;
                let _ = writeln!(std::io::stderr(), "{s}");
                Ok(Value::Unit)
            }
            "format" => Ok(Value::Str(Rc::new(self.format_args(&args, env)?))),
            "vec" => Ok(Value::Arr(Rc::new(RefCell::new(args)))),
            "assert" => {
                let ok = args.first().map(|v| matches!(v, Value::Bool(true))).unwrap_or(false);
                if ok {
                    Ok(Value::Unit)
                } else {
                    let msg = args.get(1).map(|v| v.render()).unwrap_or_else(|| "assertion failed".to_string());
                    err(format!("assertion failed: {msg}"))
                }
            }
            "assert_eq" => {
                let a = args.first().cloned().unwrap_or(Value::Unit);
                let b = args.get(1).cloned().unwrap_or(Value::Unit);
                if eqv(&a, &b) {
                    Ok(Value::Unit)
                } else {
                    err(format!("assertion failed: {} != {}", a.render(), b.render()))
                }
            }
            "panic" => {
                let msg = args.first().map(|v| v.render()).unwrap_or_else(|| "panicked".to_string());
                err(format!("panic: {msg}"))
            }
            other => err(format!("unknown macro `{other}!`")),
        }
    }

    /// `{}` fills from the arguments in order; `{name}` reads a name from the caller's
    /// scope (Rust 2021-style captured identifiers, which is what a demo wants to write).
    /// A spec may carry a width and an alignment: `{:<12}`, `{:>8}`, `{:.3}`.
    fn format_args(&self, args: &[Value], env: &Env) -> R<String> {
        if args.is_empty() {
            return Ok(String::new());
        }
        let fmt = match &args[0] {
            Value::Str(s) => (**s).clone(),
            other => return err(format!("a format string is needed, found {}", other.type_name())),
        };
        let rest = &args[1..];
        let mut out = String::with_capacity(fmt.len() + 16);
        let chars: Vec<char> = fmt.chars().collect();
        let mut i = 0;
        let mut next = 0usize;
        while i < chars.len() {
            if chars[i] == '{' {
                if chars.get(i + 1) == Some(&'{') {
                    out.push('{');
                    i += 2;
                    continue;
                }
                let mut j = i + 1;
                let mut spec = String::new();
                while j < chars.len() && chars[j] != '}' {
                    spec.push(chars[j]);
                    j += 1;
                }
                if j >= chars.len() {
                    return err("unterminated `{` in a format string");
                }
                // `{:<12}` carries a Rust-style colon; the spec after it is what matters.
                let spec = spec.strip_prefix(':').map(|s| s.to_string()).unwrap_or(spec);
                let named = !spec.is_empty()
                    && spec.chars().all(|c| c.is_alphanumeric() || c == '_')
                    && !spec.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
                let v = if named {
                    match env_get(env, &spec) {
                        Some(cell) => cell.borrow().clone(),
                        None => self.consts.get(&spec).cloned().unwrap_or(Value::Unit),
                    }
                } else {
                    let v = rest.get(next).cloned().unwrap_or(Value::Unit);
                    next += 1;
                    v
                };
                let width = spec
                    .trim_start_matches(['>', '<', '^'])
                    .parse::<usize>()
                    .unwrap_or(0);
                let mut s = if let Some(prec) = spec.strip_prefix('.') {
                    let d = prec.parse::<usize>().unwrap_or(2);
                    let f = v.as_f64()?;
                    format!("{f:.d$}")
                } else {
                    v.render()
                };
                let vis = s.chars().count();
                if width > vis {
                    let pad = " ".repeat(width - vis);
                    if spec.starts_with('<') {
                        s.push_str(&pad);
                    } else if spec.starts_with('^') {
                        let half = pad.len() / 2;
                        s = format!("{}{}{}", &pad[..half], s, &pad[half..]);
                    } else {
                        s = format!("{pad}{s}");
                    }
                }
                out.push_str(&s);
                i = j + 1;
            } else if chars[i] == '}' && chars.get(i + 1) == Some(&'}') {
                out.push('}');
                i += 2;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        Ok(out)
    }

    fn binop(&mut self, op: &str, a: Value, b: Value) -> R<Value> {
        use Value::*;
        if op == "+" {
            if let Str(x) = &a {
                return Ok(Str(Rc::new(format!("{}{}", x, b.render()))));
            }
            if let Str(x) = &b {
                return Ok(Str(Rc::new(format!("{}{}", a.render(), x))));
            }
        }
        if op == "==" {
            return Ok(Bool(eqv(&a, &b)));
        }
        if op == "!=" {
            return Ok(Bool(!eqv(&a, &b)));
        }
        if matches!(op, "<" | ">" | "<=" | ">=") {
            if let (Str(x), Str(y)) = (&a, &b) {
                let ord = x.cmp(y);
                return Ok(Bool(match op {
                    "<" => ord.is_lt(),
                    ">" => ord.is_gt(),
                    "<=" => ord.is_le(),
                    _ => ord.is_ge(),
                }));
            }
        }
        // Numeric path.
        let both_int = matches!(a, Int(_)) && matches!(b, Int(_));
        if both_int {
            let (x, y) = (a.as_int()?, b.as_int()?);
            return match op {
                "+" => x.checked_add(y).map(Int).ok_or_else(|| Ctl::Err("integer overflow in `+`".into())),
                "-" => x.checked_sub(y).map(Int).ok_or_else(|| Ctl::Err("integer overflow in `-`".into())),
                "*" => x.checked_mul(y).map(Int).ok_or_else(|| Ctl::Err("integer overflow in `*`".into())),
                "/" => {
                    if y == 0 {
                        err("division by zero")
                    } else {
                        Ok(Int(x / y))
                    }
                }
                "%" => {
                    if y == 0 {
                        err("division by zero")
                    } else {
                        Ok(Int(x % y))
                    }
                }
                "&" => Ok(Int(x & y)),
                "^" => Ok(Int(x ^ y)),
                "|" => Ok(Int(x | y)),
                "<<" => Ok(Int(x.wrapping_shl(y as u32 & 63))),
                ">>" => Ok(Int(x.wrapping_shr(y as u32 & 63))),
                "<" => Ok(Bool(x < y)),
                ">" => Ok(Bool(x > y)),
                "<=" => Ok(Bool(x <= y)),
                ">=" => Ok(Bool(x >= y)),
                other => err(format!("unknown operator `{other}`")),
            };
        }
        let (x, y) = (a.as_f64()?, b.as_f64()?);
        match op {
            "+" => Ok(Float(x + y)),
            "-" => Ok(Float(x - y)),
            "*" => Ok(Float(x * y)),
            "/" => Ok(Float(x / y)),
            "%" => Ok(Float(x % y)),
            "<" => Ok(Bool(x < y)),
            ">" => Ok(Bool(x > y)),
            "<=" => Ok(Bool(x <= y)),
            ">=" => Ok(Bool(x >= y)),
            other => err(format!("unknown operator `{other}`")),
        }
    }

    // ---- native ui -----------------------------------------------------------------

    fn native_method(&mut self, n: Native, name: &str, args: Vec<Value>) -> R<Value> {
        // The method name is the one fact a runtime error about `fill_rect` is missing, so
        // it is added here rather than repeated at thirty `?` sites.
        let label = name.to_string();
        self.native_method_inner(n, name, args).map_err(|c| match c {
            Ctl::Err(m) => Ctl::Err(format!("in `{label}`: {m}")),
            other => other,
        })
    }

    fn native_method_inner(&mut self, n: Native, name: &str, args: Vec<Value>) -> R<Value> {
        match n {
            Native::App(app) => match name {
                "on_draw" => {
                    let f = match args.first() {
                        Some(Value::Closure(c)) => c.clone(),
                        Some(other) => return err(format!("`on_draw` needs a closure, found {}", other.type_name())),
                        None => return err("`on_draw` needs a closure"),
                    };
                    app.borrow_mut().draw = Some(f);
                    Ok(Value::Unit)
                }
                "size" => {
                    let a = app.borrow();
                    Ok(Value::Arr(Rc::new(RefCell::new(vec![Value::Int(a.w as i64), Value::Int(a.h as i64)]))))
                }
                "title" => Ok(Value::Str(Rc::new(app.borrow().title.clone()))),
                "run" => self.run_app(app.clone()),
                other => err(format!("App has no method `{other}`")),
            },
            Native::Canvas(cv) => {
                let (w, h) = {
                    let c = cv.borrow();
                    (c.rect.w, c.rect.h)
                };
                let mut c = cv.borrow_mut();
                match name {
                    "frame" => return Ok(Value::Int(c.frame as i64)),
                    "fps" => return Ok(Value::Float(c.fps)),
                    "width" => return Ok(Value::Int(w as i64)),
                    "height" => return Ok(Value::Int(h as i64)),
                    "bounds" => return Ok(rect_value(c.rect)),
                    _ => {}
                }
                let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Unit);
                match name {
                    "fill" => c.cmds.push(Cmd::Fill(color_of(&arg(0))?)),
                    "fill_rect" => c.cmds.push(Cmd::FillRect(rect_of(&arg(0))?, color_of(&arg(1))?)),
                    "clear" => c.cmds.push(Cmd::Fill(color_of(&arg(0))?)),
                    "vgrad" => c.cmds.push(Cmd::VGrad(rect_of(&arg(0))?, color_of(&arg(1))?, color_of(&arg(2))?)),
                    "round_rect" => c.cmds.push(Cmd::RoundRect(rect_of(&arg(0))?, arg(1).as_int()? as i32, color_of(&arg(2))?)),
                    "circle" => c.cmds.push(Cmd::Circle {
                        x: arg(0).as_int()? as i32,
                        y: arg(1).as_int()? as i32,
                        r: arg(2).as_int()? as i32,
                        c: color_of(&arg(3))?,
                    }),
                    "ring" => c.cmds.push(Cmd::Ring {
                        x: arg(0).as_int()? as i32,
                        y: arg(1).as_int()? as i32,
                        r: arg(2).as_int()? as i32,
                        w: arg(3).as_int()? as i32,
                        c: color_of(&arg(4))?,
                    }),
                    "line" => c.cmds.push(Cmd::Line {
                        x1: arg(0).as_int()? as i32,
                        y1: arg(1).as_int()? as i32,
                        x2: arg(2).as_int()? as i32,
                        y2: arg(3).as_int()? as i32,
                        w: args.get(5).map(|v| v.as_int()).transpose()?.unwrap_or(1) as i32,
                        c: color_of(&arg(4))?,
                    }),
                    "text" => c.cmds.push(Cmd::Text {
                        rect: rect_of(&arg(0))?,
                        s: arg(1).render(),
                        size: arg(2).as_int()? as i32,
                        c: color_of(&arg(3))?,
                        centered: false,
                    }),
                    "text_centered" => c.cmds.push(Cmd::Text {
                        rect: rect_of(&arg(0))?,
                        s: arg(1).render(),
                        size: arg(2).as_int()? as i32,
                        c: color_of(&arg(3))?,
                        centered: true,
                    }),
                    "text_at" => c.cmds.push(Cmd::Text {
                        rect: Rect {
                            x: arg(0).as_int()? as i32,
                            y: arg(1).as_int()? as i32,
                            w: 0,
                            h: 0,
                        },
                        s: arg(2).render(),
                        size: arg(3).as_int()? as i32,
                        c: color_of(&arg(4))?,
                        centered: false,
                    }),
                    other => return err(format!("Canvas has no method `{other}`")),
                }
                Ok(Value::Unit)
            }
        }
    }

    fn run_app(&mut self, app: Rc<RefCell<AppState>>) -> R<Value> {
        let (title, w, h, draw) = {
            let a = app.borrow();
            (a.title.clone(), a.w, a.h, a.draw.clone())
        };
        let opts = self.ui_opts.clone();
        let mut frame: u64 = 0;
        let me = self;
        let res = ui::run_window(&title, w, h, &opts, &mut |fps: f64| {
            let canvas = Rc::new(RefCell::new(CanvasState {
                cmds: Vec::new(),
                rect: Rect { x: 0, y: 0, w, h },
                frame,
                fps,
            }));
            if let Some(cl) = &draw {
                if let Err(c) = me.call_closure(cl, vec![Value::Native(Native::Canvas(canvas.clone()))]) {
                    eprintln!("error in `on_draw`: {}", me.describe(c));
                }
            }
            let out = canvas.borrow().cmds.clone();
            frame += 1;
            out
        });
        match res {
            Ok(()) => Ok(Value::Unit),
            Err(m) => err(m),
        }
    }
}

// ---- helpers -----------------------------------------------------------------------

pub fn color_value(c: Color) -> Value {
    Value::Obj(Rc::new(ObjVal {
        name: "Color".to_string(),
        fields: RefCell::new(vec![
            ("r".to_string(), Value::Int(c.r as i64)),
            ("g".to_string(), Value::Int(c.g as i64)),
            ("b".to_string(), Value::Int(c.b as i64)),
        ]),
    }))
}

pub fn rect_value(r: Rect) -> Value {
    Value::Obj(Rc::new(ObjVal {
        name: "Rect".to_string(),
        fields: RefCell::new(vec![
            ("x".to_string(), Value::Int(r.x as i64)),
            ("y".to_string(), Value::Int(r.y as i64)),
            ("w".to_string(), Value::Int(r.w as i64)),
            ("h".to_string(), Value::Int(r.h as i64)),
        ]),
    }))
}

fn color_of(v: &Value) -> R<Color> {
    match v {
        Value::Obj(o) => {
            let get = |n: &str| o.get(n).and_then(|x| if let Value::Int(i) = x { Some(i as u8) } else { None }).unwrap_or(0);
            Ok(Color { r: get("r"), g: get("g"), b: get("b") })
        }
        other => err(format!("expected a Color, found {}", other.type_name())),
    }
}

fn rect_of(v: &Value) -> R<Rect> {
    match v {
        Value::Obj(o) => {
            let get = |n: &str| o.get(n).and_then(|x| if let Value::Int(i) = x { Some(i as i32) } else { None }).unwrap_or(0);
            Ok(Rect { x: get("x"), y: get("y"), w: get("w"), h: get("h") })
        }
        other => err(format!("expected a Rect, found {}", other.type_name())),
    }
}

fn cast(v: Value, ty: &str) -> R<Value> {
    let signed = |bits: u32, x: i64| -> i64 {
        let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let u = (x as u64) & mask;
        let sign = 1u64 << (bits - 1);
        if bits < 64 && u & sign != 0 {
            (u | !mask) as i64
        } else {
            u as i64
        }
    };
    match ty {
        "f32" | "f64" => Ok(Value::Float(v.as_f64()?)),
        "bool" => Ok(Value::Bool(v.as_int()? != 0)),
        "str" | "String" => Ok(Value::Str(Rc::new(v.render()))),
        "i8" => Ok(Value::Int(signed(8, v.as_int()?))),
        "i16" => Ok(Value::Int(signed(16, v.as_int()?))),
        "i32" => Ok(Value::Int(signed(32, v.as_int()?))),
        "i64" | "isize" => Ok(Value::Int(v.as_int()?)),
        "u8" => Ok(Value::Int(v.as_int()? & 0xff)),
        "u16" => Ok(Value::Int(v.as_int()? & 0xffff)),
        "u32" => Ok(Value::Int(v.as_int()? & 0xffff_ffff)),
        "u64" | "u128" | "usize" => Ok(Value::Int(v.as_int()?)),
        other => err(format!("cannot cast to `{other}`")),
    }
}
