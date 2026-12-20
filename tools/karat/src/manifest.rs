//! A TOML subset in 364 lines: tables, `[[arrays]]`, `key = value`, strings,
//! integers, booleans, inline tables and inline arrays. Everything else is a
//! diagnostic, because a manifest that silently ignores a key is a manifest
//! that lies about the build.
//!
//! Two rules this file learned from `tests/fixtures`: a diagnostic names the line
//! that caused it whenever there is one (an error without a line is a scavenger
//! hunt), and one problem produces one diagnostic unless the second message adds
//! information.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// `Str`/`Bool` payloads are read by the key table at M1 (`04 §5`); v0.1 only proves the
// shape of a manifest, so a few value payloads are carried and not yet inspected.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Val {
    Str(String),
    Int(i64),
    Bool(bool),
    Table(BTreeMap<String, Val>),
    Array(Vec<Val>),
}

impl Val {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_table(&self) -> Option<&BTreeMap<String, Val>> {
        match self {
            Val::Table(t) => Some(t),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub fields: BTreeMap<String, Val>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Manifest {
    pub path: PathBuf,
    pub package: BTreeMap<String, Val>,
    pub lib: BTreeMap<String, Val>,
    pub deps: Vec<Entry>,
    pub targets: Vec<Entry>,
    pub axioms: Vec<Entry>,
}

#[derive(Debug, Clone)]
pub struct Diag {
    pub code: &'static str,
    pub warn: bool,
    pub msg: String,
    pub place: String,
    pub help: String,
}

impl Diag {
    pub fn err(code: &'static str, place: impl Into<String>, msg: impl Into<String>) -> Diag {
        Diag { code, warn: false, msg: msg.into(), place: place.into(), help: String::new() }
    }
    pub fn warn(code: &'static str, place: impl Into<String>, msg: impl Into<String>) -> Diag {
        Diag { code, warn: true, msg: msg.into(), place: place.into(), help: String::new() }
    }
    pub fn help(mut self, h: impl Into<String>) -> Diag {
        self.help = h.into();
        self
    }
}

pub fn load(dir: &Path) -> Result<Manifest, Vec<Diag>> {
    let path = dir.join("Karat.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            return Err(vec![Diag::err("E-0101", path.display().to_string(), format!("cannot read manifest: {e}"))])
        }
    };
    parse(dir, &path, &text)
}

fn parse(dir: &Path, path: &Path, text: &str) -> Result<Manifest, Vec<Diag>> {
    let mut diags = Vec::new();
    let mut package = BTreeMap::new();
    let mut lib = BTreeMap::new();
    let mut deps: Vec<Entry> = Vec::new();
    let mut targets: Vec<Entry> = Vec::new();
    let mut axioms: Vec<Entry> = Vec::new();

    // Where the next `key = value` goes.
    enum At {
        Package,
        Lib,
        Dep,
        Target(usize),
        Axiom(usize),
        Ignored,
    }
    let mut at = At::Ignored;
    // Set while reading a table we already rejected: its keys are not worth a
    // second diagnostic each. One bad header, one error.
    let mut ignored_table = false;
    let mut mode_line: Option<usize> = None;

    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("[[") {
            let name = line.trim_start_matches("[[").trim_end_matches("]]").trim().to_string();
            match name.as_str() {
                "axiom" => {
                    axioms.push(Entry { name: String::new(), fields: BTreeMap::new(), line: n + 1 });
                    at = At::Axiom(axioms.len() - 1);
                }
                "target" => {
                    targets.push(Entry { name: String::new(), fields: BTreeMap::new(), line: n + 1 });
                    at = At::Target(targets.len() - 1);
                }
                other => {
                    diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), format!("unknown array table `[[{other}]]`")));
                    at = At::Ignored;
                }
            }
            continue;
        }
        if line.starts_with('[') {
            let name = line.trim_start_matches('[').trim_end_matches(']').trim().to_string();
            ignored_table = false;
            if name == "package" {
                at = At::Package;
            } else if name == "lib" || name == "bin" {
                at = At::Lib;
            } else if name == "deps" || name == "dependencies" {
                at = At::Dep;
            } else if let Some(rest) = name.strip_prefix("target.") {
                targets.push(Entry { name: rest.to_string(), fields: BTreeMap::new(), line: n + 1 });
                at = At::Target(targets.len() - 1);
            } else {
                diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), format!("unknown table `[{name}]`")));
                at = At::Ignored;
                ignored_table = true;
            }
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), "expected `key = value`"));
            continue;
        };
        let key = key.trim().to_string();
        let val = match parse_value(val.trim()) {
            Some(v) => v,
            None => {
                diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), format!("cannot parse value for `{key}`")));
                continue;
            }
        };

        let ok = match &at {
            At::Package => {
                let allowed = matches!(key.as_str(), "name" | "version" | "edition" | "mode" | "description" | "authors");
                if allowed {
                    if key == "mode" {
                        mode_line = Some(n + 1);
                    }
                    package.insert(key.clone(), val);
                }
                allowed
            }
            At::Lib => {
                let allowed = matches!(key.as_str(), "crate-type" | "name");
                if allowed {
                    lib.insert(key.clone(), val);
                }
                allowed
            }
            At::Dep => match val {
                Val::Table(t) => {
                    let allowed = t
                        .keys()
                        .all(|k| matches!(k.as_str(), "path" | "git" | "rev" | "version" | "registry"));
                    deps.push(Entry { name: key.clone(), fields: t, line: n + 1 });
                    allowed
                }
                _ => false,
            },
            At::Target(i) => {
                let allowed = matches!(key.as_str(), "backend" | "model" | "features" | "profile");
                if allowed {
                    targets[*i].fields.insert(key.clone(), val);
                }
                allowed
            }
            At::Axiom(i) => {
                let allowed = matches!(key.as_str(), "name" | "why");
                if allowed {
                    axioms[*i].fields.insert(key.clone(), val);
                }
                allowed
            }
            At::Ignored => {
                // A key inside a table we already rejected: the header error covers it.
                if !ignored_table {
                    diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), format!("stray key `{key}` outside a table")));
                }
                true
            }
        };
        if !ok {
            diags.push(Diag::err("E-0101", format!("{}:{}", path.display(), n + 1), format!("unknown key `{key}` in this table")));
        }
    }

    deps.retain(|d| !d.name.is_empty());

    // Required fields, and the enums we actually accept.
    let name = package.get("name").and_then(|v| v.as_str()).unwrap_or("");
    if name.is_empty() {
        diags.push(Diag::err("E-0101", path.display().to_string(), "`[package] name` is required"));
    }
    if !package.contains_key("version") {
        diags.push(Diag::err("E-0101", path.display().to_string(), "`[package] version` is required"));
    }
    match package.get("mode").and_then(|v| v.as_str()) {
        Some("safety") | Some("proved") | None => {}
        Some(other) => diags.push(Diag::err(
            "E-0102",
            format!("{}:{}", path.display(), mode_line.unwrap_or(1)),
            format!("mode `{other}` is not `safety` or `proved`"),
        )),
    }
    for t in &targets {
        match t.fields.get("backend").and_then(|v| v.as_str()) {
            Some("llvm") | Some("karatver") | Some("cranelift") | Some("spirv") | Some("ptx") => {}
            Some(other) => diags.push(Diag::err(
                "E-0102",
                format!("{}:{}", path.display(), t.line),
                format!("target `{}` names unknown backend `{other}`", t.name),
            )),
            None => diags.push(Diag::err(
                "E-0102",
                format!("{}:{}", path.display(), t.line),
                format!("target `{}` has no backend", t.name),
            )),
        }
    }
    for d in &deps {
        if let Some(p) = d.fields.get("path").and_then(|v| v.as_str()) {
            let dep_dir = dir.join(p);
            if !dep_dir.exists() {
                diags.push(
                    Diag::err("E-0601", path.display().to_string(), format!("dependency `{}` path `{p}` does not exist", d.name))
                        .help("vendored dependencies must be on disk; there is no network fetch in v0.1"),
                );
            }
        }
    }

    if diags.iter().any(|d| !d.warn) {
        return Err(diags);
    }

    Ok(Manifest { path: path.to_path_buf(), package, lib, deps, targets, axioms })
}

fn parse_value(s: &str) -> Option<Val> {
    let s = s.trim();
    if s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        return Some(Val::Str(s[1..s.len() - 1].replace("\\\"", "\"")));
    }
    if s == "true" {
        return Some(Val::Bool(true));
    }
    if s == "false" {
        return Some(Val::Bool(false));
    }
    if s.starts_with('{') && s.ends_with('}') {
        let mut t = BTreeMap::new();
        for part in split_top(s[1..s.len() - 1].trim(), ',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (k, v) = part.split_once('=')?;
            t.insert(k.trim().to_string(), parse_value(v.trim())?);
        }
        return Some(Val::Table(t));
    }
    if s.starts_with('[') && s.ends_with(']') {
        let mut items = Vec::new();
        for part in split_top(s[1..s.len() - 1].trim(), ',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            items.push(parse_value(part)?);
        }
        return Some(Val::Array(items));
    }
    if let Ok(i) = s.parse::<i64>() {
        return Some(Val::Int(i));
    }
    None
}

/// Splits on `sep` at bracket depth zero, so `{ a = 1, b = [1, 2] }` survives.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            '{' | '[' | '(' if !in_str => {
                depth += 1;
                cur.push(c);
            }
            '}' | ']' | ')' if !in_str => {
                depth -= 1;
                cur.push(c);
            }
            c if c == sep && depth == 0 && !in_str => {
                out.push(cur.clone());
                cur.clear();
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

impl Manifest {
    pub fn name(&self) -> String {
        self.package.get("name").and_then(|v| v.as_str()).unwrap_or("unnamed").to_string()
    }
    /// The identifier the language uses for the crate: `-` is not an ident char.
    pub fn ident(&self) -> String {
        self.name().replace('-', "_")
    }
    pub fn version(&self) -> String {
        self.package.get("version").and_then(|v| v.as_str()).unwrap_or("0.0.0").to_string()
    }
    pub fn mode(&self) -> String {
        self.package.get("mode").and_then(|v| v.as_str()).unwrap_or("safety").to_string()
    }
    pub fn target_names(&self) -> Vec<String> {
        self.targets.iter().map(|t| t.name.clone()).collect()
    }
    pub fn crate_type(&self) -> String {
        match self.lib.get("crate-type") {
            Some(Val::Array(items)) => items.first().and_then(|v| v.as_str()).unwrap_or("lib").to_string(),
            _ => "lib".to_string(),
        }
    }
    pub fn sources(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let root = self.path.parent().unwrap_or(Path::new("."));
        let kind = self.crate_type();
        let want = if kind == "bin" { "main.krt" } else { "lib.krt" };
        let primary = root.join("src").join(want);
        if primary.exists() {
            out.push(primary);
        }
        // Sibling modules in src/ are part of the crate too.
        if let Ok(rd) = std::fs::read_dir(root.join("src")) {
            let mut extra: Vec<PathBuf> = rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x == "krt").unwrap_or(false))
                .filter(|p| p.file_name().map(|n| n != want).unwrap_or(false))
                .collect();
            extra.sort();
            out.extend(extra);
        }
        out
    }
}
