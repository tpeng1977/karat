//! `karat` — the front end, the obligation inventory and the trust report.
//!
//! Deliberately std-only: it must be vendorable into an air-gapped build and
//! auditable in one sitting. See docs/04-tooling.md.

mod cgen;
mod interp;
mod lex;
mod manifest;
mod native;
mod parse;
mod png;
mod report;
mod scan;
mod ui;

use manifest::{Diag, Manifest};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
karat — systems language toolchain (v0.3: front end, inventory, trust report, evaluator, `c` backend)

  karat new <path> [--kind bin|lib|os|kernel|service|net|gui|gpu] [--mode safety|proved]
  karat check [path..] [--json] [--deny-warnings] [--allow-admit]
  karat run [path] [--frames N] [--shot DIR] [--every N] [--ast] [--time]
  karat prove [path..] [--json]
  karat trust [path] [--json]
  karat census <file.krt>
  karat shape <file.krt>
  karat target list
  karat build [path] [--emit c] [--out FILE] [--cc PATH] [--run]
  karat native [path] [--out FILE] [--run]
  karat --version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print!("{USAGE}");
        return ExitCode::from(4);
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    let flags = Flags::parse(rest);
    let paths = flags.paths.clone();

    match cmd {
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("karat {VERSION}");
            ExitCode::SUCCESS
        }
        "new" => cmd_new(&paths, &flags),
        "check" => cmd_check(&paths, &flags),
        "run" => cmd_run(&paths, &flags),
        "prove" => cmd_prove(&paths, &flags),
        "trust" => cmd_trust(&paths, &flags),
        "target" => cmd_target(&paths),
        "build" => {
            if let Some(p) = &flags.emit_runtime {
                let body = cgen::runtime_header();
                match std::fs::write(p, &body) {
                    Ok(()) => {
                        println!("wrote {} ({} lines)", p, body.lines().count());
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("error: cannot write {}: {e}", p);
                        ExitCode::from(1)
                    }
                }
            } else {
                cmd_build(&paths, &flags)
            }
        }
        "native" => cmd_native(&paths, &flags),
        "tokens" => cmd_tokens(&paths),
        "shape" => cmd_shape(&paths),
        "census" => cmd_census(&paths),
        "fmt" | "doc" | "tree" | "add" | "remove" | "diff" | "vendor" | "publish" => {
            eprintln!("error[E-0001]: `{cmd}` is not in v0.1 (M1/M5)");
            ExitCode::from(3)
        }
        other => {
            eprintln!("error: unknown command `{other}`");
            print!("{USAGE}");
            ExitCode::from(4)
        }
    }
}

#[derive(Default)]
struct Flags {
    paths: Vec<String>,
    json: bool,
    deny_warnings: bool,
    allow_admit: bool,
    kind: Option<String>,
    mode: Option<String>,
    jobs: Option<usize>,
    frames: Option<u64>,
    shot: Option<String>,
    every: Option<u64>,
    ast: bool,
    time: bool,
    emit_c: bool,
    /// `--emit-runtime [FILE]`: write the `c` backend's runtime preamble as a header.
    emit_runtime: Option<String>,
    out: Option<String>,
    cc: Option<String>,
    native: bool,
    /// `--no-os`: the image imports nothing and returns to the machine that mapped it.
    no_os: bool,
    run_after: bool,
    /// Arguments after --, handed to the crate.
    rest: Vec<String>,
}

/// The user's job budget. Default is what the host reports — never a constant, because a
/// compiled-in cap is the development box's quota leaking into the product (AGENTS.md rule 10).
fn host_jobs() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

impl Flags {
    fn parse(args: &[String]) -> Flags {
        let mut f = Flags::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            match a.as_str() {
                "--" => {
                    // Everything after `--` belongs to the program, not to `karat`; `args()`
                    // inside the crate is the only thing that reads it.
                    f.rest = args[i + 1..].to_vec();
                    break;
                }
                "--json" => f.json = true,
                "--deny-warnings" => f.deny_warnings = true,
                "--allow-admit" => f.allow_admit = true,
                "--ast" => f.ast = true,
                "--time" => f.time = true,
                "--emit-c" | "--emit=c" | "--emit" => {
                    // `--emit c` and `--emit=c` both mean "write the C and stop".
                    if a == "--emit" {
                        i += 1;
                    }
                    f.emit_c = true;
                }
                "--emit-runtime" | "--emit-runtime=" => {
                    // `--emit-runtime` and `--emit-runtime=FILE` write the runtime preamble that
                    // every `c` output is prefixed with, so a program that emits C itself (the
                    // compiler in `bootstrap/karatc`) can `#include` the same runtime instead of
                    // copying it. One source of truth: this constant (`12 § 7.3`).
                    let p = if let Some(v) = a.strip_prefix("--emit-runtime=") {
                        v.to_string()
                    } else if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                        i += 1;
                        args[i].clone()
                    } else {
                        "krt_runtime.h".to_string()
                    };
                    f.emit_runtime = Some(p);
                }
                "--native" => f.native = true,
        "--no-os" => f.no_os = true,
                "--run" => f.run_after = true,
                "--out" | "-o" => {
                    i += 1;
                    f.out = args.get(i).cloned();
                }
                "--cc" => {
                    i += 1;
                    f.cc = args.get(i).cloned();
                }
                "--frames" | "--every" => {
                    i += 1;
                    let n = args.get(i).and_then(|v| v.parse::<u64>().ok());
                    if a == "--frames" {
                        f.frames = n;
                    } else {
                        f.every = n;
                    }
                }
                "--shot" => {
                    i += 1;
                    f.shot = args.get(i).cloned();
                }
                "--jobs" | "-j" => {
                    i += 1;
                    match args.get(i).and_then(|v| v.parse::<usize>().ok()) {
                        Some(n) if n > 0 => f.jobs = Some(n),
                        _ => eprintln!("warning: `-j` needs a positive integer; using the host default"),
                    }
                }
                "--kind" | "--mode" | "-k" | "-m" => {
                    i += 1;
                    if let Some(v) = args.get(i) {
                        match a.as_str() {
                            "--kind" | "-k" => f.kind = Some(v.clone()),
                            _ => f.mode = Some(v.clone()),
                        }
                    }
                }
                s if s.starts_with("--kind=") => f.kind = Some(s[7..].to_string()),
                s if s.starts_with("--mode=") => f.mode = Some(s[7..].to_string()),
                s if s.starts_with("-j") && s.len() > 2 => match s[2..].parse::<usize>() {
                    Ok(n) if n > 0 => f.jobs = Some(n),
                    _ => eprintln!("warning: `{s}` is not a job count; using the host default"),
                },
                s if s.starts_with('-') => eprintln!("warning: ignoring unknown flag `{s}`"),
                s => f.paths.push(s.to_string()),
            }
            i += 1;
        }
        if let Some(n) = f.jobs {
            let host = host_jobs();
            if n > host {
                eprintln!("note: -j{n} exceeds this host's {host} thread(s); clamping to {host}");
                f.jobs = Some(host);
            }
        }
        f
    }

    /// Effective parallelism: the user's cap, bounded by the host. v0.1 does its work on one
    /// thread, so this is accepted, recorded and reported, but not yet spent.
    fn effective_jobs(&self) -> usize {
        self.jobs.unwrap_or_else(host_jobs)
    }
}

fn slash(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

fn discover(paths: &[String]) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.iter().map(PathBuf::from).collect()
    };
    let mut found = Vec::new();
    for root in roots {
        if root.join("Karat.toml").is_file() {
            found.push(root);
        } else if root.is_dir() {
            walk(&root, &mut found);
        } else {
            eprintln!("warning: {} is not a crate or a directory, skipping", root.display());
        }
    }
    found.sort();
    found.dedup();
    found
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if matches!(name, "target" | ".git" | "vendor" | "node_modules") {
                continue;
            }
            if p.join("Karat.toml").is_file() {
                out.push(p.clone());
            }
            walk(&p, out);
        }
    }
}

/// The crate's own sources followed by every path dependency's, recursively, all into the
/// one flat namespace the parser and both engines work in. `[deps]` is validated by
/// `manifest::load` (`E-0601`), so a missing path is already a diagnostic before this runs;
/// a cycle is broken by the visited set, not by a depth limit. Dependencies come first
/// because a library's `const`s are only usable after they exist — the evaluator resolves
/// them lazily, the `c` backend emits them in source order.
///
/// `check` deliberately keeps using `Manifest::sources`: it walks the tree and reports each
/// crate on its own line, and folding a dependency's goals into its dependent would double
/// count them (`docs/00 § Canonical numbers`).
fn source_closure(dir: &Path) -> Vec<PathBuf> {
    fn go(dir: &Path, seen: &mut Vec<PathBuf>, out: &mut Vec<PathBuf>) {
        let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        if seen.contains(&key) {
            return;
        }
        seen.push(key);
        let Ok(m) = manifest::load(dir) else { return };
        for dep in &m.deps {
            if let Some(p) = dep.fields.get("path").and_then(|v| v.as_str()) {
                go(&dir.join(p), seen, out);
            }
        }
        out.extend(m.sources());
    }
    let mut out = Vec::new();
    go(dir, &mut Vec::new(), &mut out);
    out
}

fn print_diag(d: &Diag) {
    let level = if d.warn { "warning" } else { "error" };
    println!("{level}[{}]: {}", d.code, d.msg);
    println!("  --> {}", d.place);
    if !d.help.is_empty() {
        println!("  help: {}", d.help);
    }
}

/// Loads a crate and scans its sources. Returns diagnostics, not a Result,
/// because one broken file should not hide the rest.
fn analyze(dir: &Path, allow_admit: bool) -> (Option<Manifest>, Vec<(String, scan::Scan)>, Vec<Diag>) {
    let mut diags = Vec::new();
    let m = match manifest::load(dir) {
        Ok(m) => m,
        Err(mut ds) => {
            diags.append(&mut ds);
            return (None, Vec::new(), diags);
        }
    };
    let mut scans = Vec::new();
    let sources = m.sources();
    if sources.is_empty() {
        diags.push(
            Diag::err("E-0101", slash(&m.path), "no sources: expected src/main.krt or src/lib.krt")
                .help("`karat new <path> --kind bin` writes a starter crate"),
        );
    }
    for src in sources {
        let text = match std::fs::read_to_string(&src) {
            Ok(t) => t,
            Err(e) => {
                diags.push(Diag::err("E-0101", slash(&src), format!("cannot read: {e}")));
                continue;
            }
        };
        let scan = scan::scan_file(&src, &text, allow_admit);
        scans.push((slash(&src), scan));
    }
    (Some(m), scans, diags)
}

/// Split a `place` string (`path`, `path:line`, `path:line:col`) into its parts. The
/// machine form of a diagnostic needs the numbers as numbers (`docs/08 § 2`) — a consumer
/// must never have to parse the location back out of a string.
///
/// Only *trailing numeric* segments are stripped, because on Windows the path itself
/// contains a colon (`E:/…`). Splitting on the last two colons unconditionally turns an
/// absolute path into a file name with a line number glued to it, which is what the
/// fixture gate caught the first time it ran with absolute paths.
fn place_parts(place: &str) -> (String, Option<usize>, Option<usize>) {
    fn split_num(s: &str) -> Option<(&str, usize)> {
        let (head, tail) = s.rsplit_once(':')?;
        let n = tail.parse::<usize>().ok()?;
        Some((head, n))
    }
    if let Some((head, n)) = split_num(place) {
        if let Some((file, l)) = split_num(head) {
            return (file.to_string(), Some(l), Some(n));
        }
        return (head.to_string(), Some(n), None);
    }
    (place.to_string(), None, None)
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// One diagnostic as the documented machine object: absent fields are omitted, never null.
fn json_diag(d: &Diag) -> String {
    let (file, line, col) = place_parts(&d.place);
    let file = file.replace('\\', "/");
    let mut s = format!(
        "{{\"code\": \"{}\", \"severity\": \"{}\", \"message\": \"{}\", \"file\": \"{}\"",
        d.code,
        if d.warn { "warning" } else { "error" },
        json_escape(&d.msg),
        json_escape(&file)
    );
    if let Some(l) = line {
        s.push_str(&format!(", \"line\": {l}"));
    }
    if let Some(c) = col {
        s.push_str(&format!(", \"col\": {c}"));
    }
    if !d.help.is_empty() {
        s.push_str(&format!(", \"help\": \"{}\"", json_escape(&d.help)));
    }
    s.push('}');
    s
}

fn cmd_check(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);
    if crates.is_empty() {
        eprintln!("error: no crate found (no Karat.toml under the given paths)");
        return ExitCode::from(4);
    }
    let mut errors = 0usize;
    let mut warnings = 0usize;
    let mut files = 0usize;
    let mut functions = 0usize;
    let mut goals = 0usize;
    let mut rows: Vec<(String, usize, usize, usize, usize, usize)> = Vec::new();
    let mut all_diags: Vec<Diag> = Vec::new();

    for dir in &crates {
        let (m, scans, diags) = analyze(dir, flags.allow_admit);
        let name = m.as_ref().map(|m| m.name()).unwrap_or_else(|| dir.display().to_string());
        let mut e = 0;
        let mut w = 0;
        for d in &diags {
            if d.warn {
                w += 1;
            } else {
                e += 1;
            }
            if !flags.json {
                print_diag(d);
            }
            all_diags.push(d.clone());
        }
        let mut fns = 0;
        let mut gl = 0;
        for (file, scan) in &scans {
            files += 1;
            fns += scan.items.len();
            for item in &scan.items {
                gl += item.reqs + item.enss + item.loops.len();
            }
            for d in &scan.diags {
                if d.warn {
                    w += 1;
                } else {
                    e += 1;
                }
                if !flags.json {
                    print_diag(d);
                }
                all_diags.push(d.clone());
            }
            if !flags.json {
                let _ = file;
            }
        }
        errors += e;
        warnings += w;
        functions += fns;
        goals += gl;
        rows.push((name, scans.len(), fns, gl, e, w));
    }

    if flags.json {
        println!("{{");
        println!("  \"crates\": [");
        for (i, (name, files, fns, goals, e, w)) in rows.iter().enumerate() {
            let comma = if i + 1 == rows.len() { "" } else { "," };
            println!(
                "    {{ \"name\": \"{}\", \"files\": {files}, \"functions\": {fns}, \"goals\": {goals}, \"errors\": {e}, \"warnings\": {w} }}{comma}",
                json_escape(name)
            );
        }
        println!("  ],");
        println!("  \"jobs\": {},", flags.effective_jobs());
        // Deterministic order is part of the contract (`docs/08 § 1`): file, line, col, code.
        all_diags.sort_by(|a, b| {
            let (fa, la, ca) = place_parts(&a.place);
            let (fb, lb, cb) = place_parts(&b.place);
            fa.cmp(&fb)
                .then(la.cmp(&lb))
                .then(ca.cmp(&cb))
                .then(a.code.cmp(b.code))
                .then(a.msg.cmp(&b.msg))
        });
        if all_diags.is_empty() {
            println!("  \"diagnostics\": [],");
        } else {
            println!("  \"diagnostics\": [");
            for (i, d) in all_diags.iter().enumerate() {
                let comma = if i + 1 == all_diags.len() { "" } else { "," };
                println!("    {}{comma}", json_diag(d));
            }
            println!("  ],");
        }
        println!("  \"total\": {{ \"crates\": {}, \"files\": {files}, \"functions\": {functions}, \"goals\": {goals}, \"errors\": {errors}, \"warnings\": {warnings} }}", rows.len());
        println!("}}");
    } else {
        for (name, files, fns, goals, e, w) in &rows {
            println!("  {name:<24} {files} file(s)  {fns} fn  {goals} goal(s)  {e} error(s)  {w} warning(s)");
        }
        println!(
            "checked {} crate(s), {files} file(s): {errors} error(s), {warnings} warning(s)",
            rows.len()
        );
    }

    if errors > 0 {
        ExitCode::from(1)
    } else if flags.deny_warnings && warnings > 0 {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}

/// `karat run` — the executable core. Parses the crate and evaluates `fn main()`
/// with a tree-walking interpreter. See `docs/11-runtime.md` for what is real here.
fn cmd_run(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);
    let Some(dir) = crates.first() else {
        eprintln!("error: no crate found (no Karat.toml under the given paths)");
        return ExitCode::from(4);
    };
    // Load once for its diagnostics (`E-0601` on a missing dependency path, `E-0102` on a
    // bad mode); the sources themselves come from the closure below.
    if let Err(ds) = manifest::load(dir) {
        for d in &ds {
            print_diag(d);
        }
        return ExitCode::from(1);
    }
    let sources = source_closure(dir);
    if sources.is_empty() {
        eprintln!("error[E-0101]: {} has no src/main.krt", slash(dir));
        return ExitCode::from(1);
    }
    let t0 = std::time::Instant::now();
    let mut prog = parse::Program::default();
    for src in &sources {
        let text = match std::fs::read_to_string(src) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", slash(src));
                return ExitCode::from(1);
            }
        };
        match parse::parse_program(&text) {
            Ok(p) => prog.merge(p),
            Err(e) => {
                println!("error: {}:{}: {}", slash(src), e.line, e.msg);
                println!("help: `karat run` evaluates the subset in docs/11; use `karat check` for this crate");
                return ExitCode::from(1);
            }
        }
    }
    let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if flags.ast {
        println!("{prog:#?}");
        return ExitCode::SUCCESS;
    }
    let opts = ui::UiOpts {
        frames: flags.frames,
        shot_dir: flags.shot.clone().map(PathBuf::from),
        every: flags.every.unwrap_or(30),
    };
    // The program goes in an `Arc`: `par_run` hands each worker its own evaluator over the same
    // tree, and a worker thread cannot borrow `prog` from this stack (`docs/12 § 9`).
    let prog = std::sync::Arc::new(prog);
    let mut it = interp::Interp::new(prog.clone(), opts);
    it.argv = flags.rest.clone();
    let r = it.run(&prog);
    if flags.time {
        eprintln!("parsed in {parse_ms:.2} ms, ran in {:.2} ms", it.elapsed_ms());
    }
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // A fault that carries a published code prints that code and exits with the status
            // the emitted binary uses for it, so a trap is not confusable with a usage error in
            // either engine. The table grows with the runtime-code registry (`docs/08`), and a
            // code with no entry exits 1.
            match e.split_once(": ") {
                Some((code, rest)) if code.starts_with("E-0") && code.len() == 6 => {
                    let status = match code {
                        "E-0700" => 70, // bounds check: `krt_get_i64` exits 70
                        _ => 1,
                    };
                    eprintln!("error[{code}]: {rest}");
                    ExitCode::from(status)
                }
                _ => {
                    eprintln!("error: runtime: {e}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

/// `karat build` — the `c` backend. Lowers the crate to C and hands it to the system C
/// compiler, which is playing the linker's role: see `docs/12-backend.md`.
fn cmd_build(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);
    if crates.is_empty() {
        eprintln!("error: no crate found (no Karat.toml under the given paths)");
        return ExitCode::from(4);
    }
    if crates.len() > 1 {
        eprintln!("error: `build` takes one crate, found {}; pass a single path", crates.len());
        return ExitCode::from(4);
    }
    let dir = &crates[0];
    let m = match manifest::load(dir) {
        Ok(m) => m,
        Err(ds) => {
            for d in &ds {
                print_diag(d);
            }
            return ExitCode::from(1);
        }
    };
    let sources = source_closure(dir);
    if sources.is_empty() {
        eprintln!("error[E-0101]: {} has no src/main.krt", slash(dir));
        return ExitCode::from(1);
    }
    let name = match m.package.get("name") {
        Some(manifest::Val::Str(s)) => s.clone(),
        _ => dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "main".into()),
    };

    let t0 = std::time::Instant::now();
    let mut prog = parse::Program::default();
    let mut uses_ui = false;
    for src in &sources {
        let text = match std::fs::read_to_string(src) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", slash(src));
                return ExitCode::from(1);
            }
        };
        if text.contains("use ui") || text.contains("ui::") {
            uses_ui = true;
        }
        match parse::parse_program(&text) {
            Ok(p) => prog.merge(p),
            Err(e) => {
                println!("error: {}:{}: {}", slash(src), e.line, e.msg);
                println!("help: `karat build` parses the subset in docs/12; use `karat check` for this crate");
                return ExitCode::from(1);
            }
        }
    }
    let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let (c, stats) = match cgen::emit(&prog, &name, uses_ui) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error[E-0001]: `c` backend: {}", e.msg);
            eprintln!("  help: docs/12 § 4 lists what the backend covers today");
            return ExitCode::from(3);
        }
    };

    let outdir = dir.join("target").join("c");
    if let Err(e) = std::fs::create_dir_all(&outdir) {
        eprintln!("error: cannot create {}: {e}", slash(&outdir));
        return ExitCode::from(1);
    }
    let cpath = outdir.join(format!("{name}.c"));
    if let Err(e) = std::fs::write(&cpath, &c) {
        eprintln!("error: cannot write {}: {e}", slash(&cpath));
        return ExitCode::from(1);
    }
    let arith = format!(
        "{} op(s) proved in range, {} check(s) kept · index: {} proved, {} kept, {} assumed",
        stats.proved, stats.kept, stats.idx_proved, stats.idx_kept, stats.assumed
    );
    if flags.emit_c {
        println!("wrote {} ({} lines)", slash(&cpath), c.lines().count());
        println!("arithmetic: {arith} (docs/12 § 8, § 8.7)");
        return ExitCode::SUCCESS;
    }

    let exe = match &flags.out {
        Some(o) => PathBuf::from(o),
        None => outdir.join(format!("{name}.exe")),
    };
    let Some(cc) = find_cc(flags.cc.clone()) else {
        println!("wrote {}", slash(&cpath));
        eprintln!("error[E-0001]: no C compiler found on PATH (looked for `cc`, `gcc`, `clang`)");
        eprintln!("  help: pass --cc <path>, set KARAT_CC, or use `karat build --emit c` and compile it yourself");
        return ExitCode::from(3);
    };

    let t1 = std::time::Instant::now();
    let mut cc_cmd = std::process::Command::new(&cc);
    cc_cmd.arg("-std=c11");
    if flags.native {
        // `--native`: let the host compiler use the vector units this machine actually has.
        // Not the default, because the default has to produce a binary that runs anywhere —
        // `-march=native` is a promise about *this* CPU (`12 § 9`).
        cc_cmd.arg("-O3").arg("-march=native").arg("-fno-math-errno");
    } else {
        cc_cmd.arg("-O2");
    }
    cc_cmd.arg("-o").arg(&exe).arg(&cpath);
    if uses_ui {
        // The window host is GDI and the window itself is user32, so a crate that draws links
        // two libraries no other crate names (`12 § 8.23`) — after the source file, because a
        // linker reads its libraries left to right and only keeps symbols it has already missed.
        cc_cmd.arg("-lgdi32").arg("-luser32");
    }
    if cfg!(windows) {
        // The socket runtime is emitted with every crate, so its two imports are `ws2_32`'s
        // (`12 § 8.81`). Named unconditionally rather than behind a "this crate uses sockets"
        // test: the test would be a second opinion about what the emitted C contains.
        cc_cmd.arg("-lws2_32");
    }
    let out = cc_cmd.output();
    let cc_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let out = match out {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: cannot run {}: {e}", cc);
            return ExitCode::from(1);
        }
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        println!("error: {} rejected the generated C:", cc);
        print!("{stderr}");
        println!("help: this is a bug in the backend, not in your program; the C is at {}", slash(&cpath));
        return ExitCode::from(1);
    }
    let size = std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
    println!(
        "built {} — {} ({} KB) · parsed in {:.1} ms, C emitted and linked in {:.0} ms",
        name,
        slash(&exe),
        size / 1024,
        parse_ms,
        cc_ms
    );
    println!("arithmetic: {arith} (docs/12 § 8, § 8.7)");
    if flags.run_after {
        return match std::process::Command::new(&exe).args(&flags.rest).status() {
            Ok(s) if s.success() => ExitCode::SUCCESS,
            Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
            Err(e) => {
                eprintln!("error: cannot run {}: {e}", slash(&exe));
                ExitCode::from(1)
            }
        };
    }
    ExitCode::SUCCESS
}

/// The C toolchain that finishes the last mile: an explicit `--cc`, then `KARAT_CC`, then the
/// first of `cc`/`gcc`/`clang` on `PATH`. No path is compiled in — this is the linker slot.
fn find_cc(explicit: Option<String>) -> Option<String> {
    if let Some(c) = explicit {
        return Some(c);
    }
    if let Ok(c) = std::env::var("KARAT_CC") {
        if !c.is_empty() {
            return Some(c);
        }
    }
    let exts: &[&str] = if cfg!(windows) { &["", ".exe"] } else { &[""] };
    for name in ["cc", "gcc", "clang"] {
        for ext in exts {
            for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
                let cand = dir.join(format!("{name}{ext}"));
                if cand.is_file() {
                    return Some(cand.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

fn cmd_prove(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);

    if crates.is_empty() {
        eprintln!("error: no crate found");
        return ExitCode::from(4);
    }
    let mut total = 0usize;
    let mut ids: Vec<String> = Vec::new();
    for dir in &crates {
        let (maybe_m, scans, diags) = analyze(dir, true);
        let Some(m) = maybe_m else {
            for d in &diags {
                print_diag(d);
            }
            continue;
        };
        let errors = diags.iter().filter(|d| !d.warn).count()
            + scans.iter().flat_map(|(_, s)| s.diags.iter()).filter(|d| !d.warn).count();
        if errors > 0 {
            if !flags.json {
                println!("{}: not usable, fix `karat check` first", m.name());
            }
            continue;
        }
        if !flags.json {
            println!("{} {} [{}]", m.name(), m.version(), m.mode());
        }
        for (file, scan) in &scans {
            for item in &scan.items {
                if item.reqs + item.enss + item.loops.len() == 0 {
                    continue;
                }
                for k in 1..=item.reqs {
                    total += 1;
                    ids.push(format!("{}::{}::req#{k}", m.ident(), item.name));
                }
                for k in 1..=item.enss {
                    total += 1;
                    ids.push(format!("{}::{}::ens#{k}", m.ident(), item.name));
                }
                for (n, l) in item.loops.iter().enumerate() {
                    total += 1;
                    let _ = (l, file);
                    ids.push(format!("{}::{}::loop#{}/invariant", m.ident(), item.name, n + 1));
                }
            }
        }
    }
    if flags.json {
        println!("{{ \"goals\": [");
        for (i, id) in ids.iter().enumerate() {
            let comma = if i + 1 == ids.len() { "" } else { "," };
            println!("  {{ \"id\": \"{id}\", \"status\": \"inventory\" }}{comma}");
        }
        println!("], \"total\": {total}, \"proved\": 0 }}");
    } else {
        for id in &ids {
            println!("  inventory  {id}");
        }
        println!("\n{total} goal(s), all `inventory`: v0.1 has no solver, so none of these is proved.");
    }
    ExitCode::SUCCESS
}

fn cmd_trust(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);
    let Some(dir) = crates.first() else {
        eprintln!("error: no crate found");
        return ExitCode::from(4);
    };
    let (maybe_m, scans, diags) = analyze(dir, true);
    let Some(m) = maybe_m else {
        for d in &diags {
            print_diag(d);
        }
        return ExitCode::from(1);
    };
    let rep = report::build(&m, &scans);
    let out_dir = dir.join("target").join(&rep.target).join(&rep.mode);
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        eprintln!("warning: cannot create {}: {e}", out_dir.display());
    } else {
        let path = out_dir.join("trust-report.json");
        if std::fs::write(&path, report::json(&rep)).is_ok() {
            if !flags.json {
                eprintln!("wrote {}", slash(&path));
            }
        }
    }
    if flags.json {
        print!("{}", report::json(&rep));
    } else {
        print!("{}", report::text(&rep));
    }
    if diags.iter().any(|d| !d.warn) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

const TARGETS: &[(&str, &str, &str, &str)] = &[
    ("x86_64-unknown-linux", "llvm, karatver", "x86-64 + Linux 6.18", "services, GUI, general"),
    ("x86_64-pc-windows-msvc", "llvm", "x86-64 + Win32/NT", "GUI, services"),
    ("aarch64-unknown-linux", "llvm", "aarch64 + Linux", "servers, phones"),
    ("aarch64-apple-darwin", "llvm", "aarch64 + Mach", "GUI"),
    ("x86_64-unknown-none", "karatver", "x86-64 + our ABI", "our OS"),
    ("aarch64-none-elf", "karatver", "aarch64 + our ABI", "our OS, boot"),
    ("riscv64gc-unknown-none-elf", "karatver", "riscv64 + our ABI", "our OS, no_mmu"),
    ("spirv-unknown-vulkan", "spirv", "SPIR-V 1.6", "GPU compute"),
    ("nvptx64-nvidia-cuda", "ptx", "PTX ISA", "GPU compute"),
];

/// `karat tokens <file>` — the front end's own token census, printed as the line a
/// Karat-written lexer also prints, so the two can be diffed (`12 § 7`).
/// `karat native` — the direct backend (`docs/12 § 8.9`). Karat AST to x86-64 to a PE image:
/// no C in between, nothing on `PATH` to find, and the only thing asked of the OS is three
/// kernel32 imports. The subset it accepts is `docs/12 § 8.8`'s third column, and everything
/// outside it is refused by name rather than miscompiled.
fn cmd_native(paths: &[String], flags: &Flags) -> ExitCode {
    let crates = discover(paths);
    if crates.is_empty() {
        eprintln!("error: no crate found (no Karat.toml under the given paths)");
        return ExitCode::from(4);
    }
    if crates.len() > 1 {
        eprintln!("error: `native` takes one crate, found {}; pass a single path", crates.len());
        return ExitCode::from(4);
    }
    let dir = &crates[0];
    let m = match manifest::load(dir) {
        Ok(m) => m,
        Err(ds) => {
            for d in &ds {
                print_diag(d);
            }
            return ExitCode::from(1);
        }
    };
    let sources = source_closure(dir);
    if sources.is_empty() {
        eprintln!("error[E-0101]: {} has no src/main.krt", slash(dir));
        return ExitCode::from(1);
    }
    let name = match m.package.get("name") {
        Some(manifest::Val::Str(s)) => s.clone(),
        _ => dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "main".into()),
    };

    let t0 = std::time::Instant::now();
    let mut prog = parse::Program::default();
    for src in &sources {
        let text = match std::fs::read_to_string(src) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", slash(src));
                return ExitCode::from(1);
            }
        };
        // The window host is refused by name — but by name *in the token stream*, not in the
        // text: a comment that says `use ui::{…}` is documentation, and v0.43 shipped exactly
        // that sentence in `bootstrap/karatc` and turned this check into a false refusal of the
        // compiler the ladder builds.
        let mut draws = false;
        if let Ok(toks) = lex::lex(&text) {
            for (i, t) in toks.iter().enumerate() {
                if !t.is_id("ui") {
                    continue;
                }
                let next = toks.get(i + 1);
                let code = match next {
                    Some(n) => n.is_p("::") || n.is_p(";"),
                    None => false,
                };
                if code {
                    draws = true;
                }
            }
        }
        if draws {
            eprintln!("error[E-0001]: direct backend: this crate draws with `ui`, which needs the window host");
            eprintln!("  help: `karat run {}` runs it a frame at a time (docs/12 § 4)", slash(dir));
            return ExitCode::from(3);
        }
        match parse::parse_program(&text) {
            Ok(p) => prog.merge(p),
            Err(e) => {
                println!("error: {}:{}: {}", slash(src), e.line, e.msg);
                println!("help: the direct backend parses the same subset as `run`; use `karat check` for this crate");
                return ExitCode::from(1);
            }
        }
    }
    let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // The exit status is `karat run`'s, not C's: 0 on success. `fn main() -> i64` returns a
    // value in both engines and neither puts it in the process exit status today — see
    // `docs/12 § 8.9` for why this backend follows the interpreter here.
    let t1 = std::time::Instant::now();
    let (bytes, stats) = match native::emit(&prog, flags.no_os) {
        Ok(x) => x,
        Err(msg) => {
            eprintln!("error[E-0001]: direct backend: {msg}");
            eprintln!(
                "  help: `karat build {}` lowers the same crate through C; docs/12 § 8.8 is the column-by-column list",
                slash(dir)
            );
            return ExitCode::from(3);
        }
    };
    let emit_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let outdir = dir.join("target").join("exe");
    if let Err(e) = std::fs::create_dir_all(&outdir) {
        eprintln!("error: cannot create {}: {e}", slash(&outdir));
        return ExitCode::from(1);
    }
    let exe = match &flags.out {
        Some(o) => PathBuf::from(o),
        None => outdir.join(format!("{name}.exe")),
    };
    if let Err(e) = std::fs::write(&exe, &bytes) {
        eprintln!("error: cannot write {}: {e}", slash(&exe));
        return ExitCode::from(1);
    }
    println!(
        "built {} — {} ({} B) · {} fns, {} B of x86-64, {} strings · no C, no cc",
        name,
        slash(&exe),
        bytes.len(),
        stats.fns,
        stats.code,
        stats.strings
    );
    println!(
        "direct: parsed in {parse_ms:.1} ms, encoded and linked in {emit_ms:.1} ms (docs/12 § 8.9)"
    );
    if flags.run_after {
        return match std::process::Command::new(&exe).args(&flags.rest).status() {
            Ok(s) if s.success() => ExitCode::SUCCESS,
            Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
            Err(e) => {
                eprintln!("error: cannot run {}: {e}", slash(&exe));
                ExitCode::from(1)
            }
        };
    }
    ExitCode::SUCCESS
}

fn cmd_tokens(paths: &[String]) -> ExitCode {
    let Some(path) = paths.first() else {
        eprintln!("error: `karat tokens <file.krt>` needs one file");
        return ExitCode::from(4);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path);
            return ExitCode::from(1);
        }
    };
    match lex::lex(&text) {
        Ok(toks) => {
            let (mut idents, mut ints, mut floats, mut strs, mut puncts) = (0, 0, 0, 0, 0);
            for t in &toks {
                match &t.k {
                    lex::K::Id(_) => idents += 1,
                    lex::K::Int(_) => ints += 1,
                    lex::K::Float(_) => floats += 1,
                    lex::K::Str(_) => strs += 1,
                    lex::K::P(_) => puncts += 1,
                    lex::K::Eof => {}
                }
            }
            let total = idents + ints + floats + strs + puncts;
            println!(
                "tokens  {total}  idents  {idents}  ints  {ints}  floats  {floats}  strings  {strs}  punct  {puncts}"
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("error: {}:{}: {}", path, e.line, e.msg);
            ExitCode::from(1)
        }
    }
}

/// `karat shape <file.krt>` — the item census of one file, in source order, one line per
/// top-level item: `kind\tname\tline`.
///
/// This exists for stage 2 of self-hosting (`12 § 7`): `bootstrap/lexer --shape` builds the
/// same census with the Karat-written front end, and `bootstrap/shape.ps1` diffs the two on
/// every `.krt` file in the repository. Only the four item classes the runtime front end keeps
/// are reported — `fn`, `struct`, `impl`, `const`. A skipped declaration form (trait, enum,
/// extern, macro) is invisible to both sides until stage 2 learns to lower it, which is why
/// the gate counts those forms in a separate line rather than pretending they do not exist.
fn cmd_shape(paths: &[String]) -> ExitCode {
    let Some(path) = paths.first() else {
        eprintln!("error: `karat shape <file.krt>` needs one file");
        return ExitCode::from(4);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path);
            return ExitCode::from(1);
        }
    };
    match parse::parse_program(&text) {
        Ok(prog) => {
            let items = prog.shape();
            for it in &items {
                println!("{} {} {}", it.kind, it.name, it.line);
            }
            println!("items {}", items.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("error: {}:{}: {}", path, e.line, e.msg);
            ExitCode::from(1)
        }
    }
}

/// `karat census <file.krt>` — the statement census of one file, one line per function:
/// `fn name line stmts lets ifs whiles fors loops matches returns blocks assigns exprs`.
///
/// This is the oracle for stage 2 of self-hosting (`12 § 7.2`): `bootstrap/lexer --census`
/// builds the same numbers from a statement grammar written in Karat, and
/// `bootstrap/census.ps1` diffs the two on every `.krt` file in the repository. Two parsers
/// that disagree about *what statements a function contains* disagree about the language; the
/// per-class counts are the smallest fingerprint that still proves they walked the same tree.
fn cmd_census(paths: &[String]) -> ExitCode {
    let Some(path) = paths.first() else {
        eprintln!("error: `karat census <file.krt>` needs one file");
        return ExitCode::from(4);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path);
            return ExitCode::from(1);
        }
    };
    match parse::parse_program(&text) {
        Ok(prog) => {
            let rows = parse::census_of(&prog);
            let mut total = 0;
            for (name, line, c) in &rows {
                total += c.stmts;
                println!(
                    "fn {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    name,
                    line,
                    c.stmts,
                    c.lets,
                    c.ifs,
                    c.whiles,
                    c.fors,
                    c.loops,
                    c.matches,
                    c.returns,
                    c.blocks,
                    c.assigns,
                    c.exprs
                );
            }
            println!("stmts {}", total);
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("error: {}:{}: {}", path, e.line, e.msg);
            ExitCode::from(1)
        }
    }
}

fn cmd_target(args: &[String]) -> ExitCode {    match args.first().map(|s| s.as_str()) {
        None | Some("list") => {
            println!("{:<30} {:<16} {:<22} {}", "target", "backend", "model", "use");
            for (t, b, m, u) in TARGETS {
                println!("{t:<30} {b:<16} {m:<22} {u}");
            }
            println!("\n9 targets, 4 ISAs, 5 backends. Cross-compilation is the default.");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("error: `karat target {other}` needs a registry; v0.1 lists only built-in targets");
            ExitCode::from(3)
        }
    }
}

fn cmd_new(paths: &[String], flags: &Flags) -> ExitCode {
    let Some(target) = paths.first() else {
        eprintln!("error: `karat new` needs a path");
        return ExitCode::from(4);
    };
    let dir = PathBuf::from(target);
    let kind = flags.kind.clone().unwrap_or_else(|| "bin".to_string());
    let mode = flags.mode.clone().unwrap_or_else(|| match kind.as_str() {
        "net" | "service" | "kernel" | "gpu" | "os" => "proved".to_string(),
        _ => "safety".to_string(),
    });
    if !matches!(kind.as_str(), "bin" | "lib" | "os" | "kernel" | "service" | "net" | "gui" | "gpu") {
        eprintln!("error: unknown --kind `{kind}` (bin|lib|os|kernel|service|net|gui|gpu)");
        return ExitCode::from(4);
    }
    if !matches!(mode.as_str(), "safety" | "proved") {
        eprintln!("error: unknown --mode `{mode}` (safety|proved)");
        return ExitCode::from(4);
    }
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("crate")
        .to_string();

    let (crate_type, target_block, template) = match kind.as_str() {
        "lib" => ("lib", "", LIB_TEMPLATE),
        "os" | "kernel" => ("bin", FREESTANDING, OS_TEMPLATE),
        "gpu" => ("bin", GPU, GPU_TEMPLATE),
        "gui" => ("bin", GUI, GUI_TEMPLATE),
        "net" | "service" => ("bin", HOST, NET_TEMPLATE),
        _ => ("bin", HOST, BIN_TEMPLATE),
    };

    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\nmode = \"{mode}\"\n\n[lib]\ncrate-type = [\"{crate_type}\"]\n\n[deps]\n# Vendored only: there is no network fetch in v0.1.\n# core = {{ path = \"../../vendor/core\" }}\n{target_block}"
    );

    if dir.exists() && dir.join("Karat.toml").exists() {
        eprintln!("error: {} already has a Karat.toml", dir.display());
        return ExitCode::from(1);
    }
    if let Err(e) = std::fs::create_dir_all(dir.join("src")) {
        eprintln!("error: cannot create {}: {e}", dir.display());
        return ExitCode::from(1);
    }
    let main = if crate_type == "bin" { "main.krt" } else { "lib.krt" };
    let body = template.replace("{name}", &name.replace('-', "_"));
    for (rel, text) in [("Karat.toml", manifest), (&*format!("src/{main}"), body)] {
        let p = dir.join(rel);
        if let Err(e) = std::fs::write(&p, text) {
            eprintln!("error: cannot write {}: {e}", p.display());
            return ExitCode::from(1);
        }
        println!("created {}", slash(&p));
    }
    println!("\nnext: karat check {target}   then   karat trust {target}");
    ExitCode::SUCCESS
}

const HOST: &str = "
[target.x86_64-unknown-linux]
backend = \"llvm\"
";
const FREESTANDING: &str = "
[target.x86_64-unknown-none]
backend = \"karatver\"
profile = \"freestanding\"

[target.aarch64-none-elf]
backend = \"karatver\"
profile = \"freestanding\"
";
const GPU: &str = "
[target.x86_64-unknown-linux]
backend = \"llvm\"

[target.spirv-unknown-vulkan]
backend = \"spirv\"
";
const GUI: &str = "
[target.x86_64-unknown-linux]
backend = \"llvm\"

[target.x86_64-pc-windows-msvc]
backend = \"llvm\"
";

const BIN_TEMPLATE: &str = r#"//! {name}

fn main() {
    println!("hello from {name}");
}
"#;

const LIB_TEMPLATE: &str = r#"//! {name}

#[total]
pub fn double(x: u64) -> u64
    ens { result == x * 2 }
{
    x * 2
}
"#;

const NET_TEMPLATE: &str = r#"//! {name}: a request handler whose hot path is proved allocation-free.

use net::{Conn, Error, Request};

#[no_alloc]
#[no_panic]
pub fn serve(conn: &mut Conn, buf: &mut [u8]) -> Result<Request<'static>, Error>
    req { len(buf) >= 1024 }
    ens { result.is_ok() -> len(result.unwrap().body) <= len(buf) }
{
    let n = conn.read(buf)?;
    Request::parse(&buf[..n])
}
"#;

const OS_TEMPLATE: &str = r#"//! {name}: freestanding, no libc, no runtime.

#![no_std]
#![no_main]

use core::arch::x86_64::hlt;

#[entry]
fn _start() -> ! {
    // Every escape names the hardware fact that makes it sound.
    unsafe(reason: "COM1 is the 16550 UART at 0x3F8 on every x86-64 PC")
    {
        core::arch::x86_64::outb(0x3F8, b'!' as u8);
    }
    loop {
        hlt()
    }
}
"#;

const GUI_TEMPLATE: &str = r#"//! {name}: one window, no per-platform code.

use ui::{App, Canvas, Color, Exit};

fn main() -> Exit {
    let app = App::new("{name}", 720, 470);
    app.on_draw(|canvas: &mut Canvas| {
        canvas.fill(Color::rgb(0x1b, 0x1d, 0x21));
        canvas.text_centered(canvas.bounds(), "Hello, World!", 44.0, Color::WHITE);
    });
    app.run()
}
"#;

const GPU_TEMPLATE: &str = r#"//! {name}: a kernel and a host side whose only obligation is the launch contract.

use gpu::{block_id, thread_id, Device};

#[kernel(block = 256, grid = |n| (n + 255) / 256)]
pub fn scale(n: usize, a: f32, x: &Device<f32>, y: &mut Device<f32>)
    req { len(x) >= n }
    req { len(y) >= n }
{
    let i = block_id() * 256 + thread_id();
    if i < n {
        y[i] = a * x[i];
    }
}
"#;


