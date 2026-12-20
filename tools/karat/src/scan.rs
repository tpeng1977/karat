//! Front end for one file: tokenize (string- and comment-aware), check
//! delimiters, extract items, and inventory what each item claims.
//!
//! This is a *measurement* pass. It does not typecheck, borrow-check or prove
//! anything, and every status it produces is `inventory` for that reason.

use crate::manifest::Diag;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Punct(char),
    Str(String),
    Num(String),
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
}

// `proved` is filled by the obligation pass at M2 and read by the receipt; until then the
// field is recorded and unread, which is why the allow sits here and not at crate level.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct UnsafeUse {
    pub line: usize,
    pub reason: Option<String>,
    pub proved: bool,
}

// Same story: `kind`, `invariant` and `decreases` are the loop obligation's inputs at M2.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct LoopInfo {
    pub line: usize,
    pub kind: String,
    pub invariant: bool,
    pub decreases: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub name: String,
    pub line: usize,
    pub reqs: usize,
    pub enss: usize,
    pub effects: Vec<String>,
    pub unsafe_blocks: Vec<UnsafeUse>,
    pub loops: Vec<LoopInfo>,
    /// Return type is `!`: termination is not an obligation, divergence is the
    /// contract.
    pub diverges: bool,
    /// `#[spin]`: the loop's progress is a hardware fact, not a program one.
    pub spin: bool,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub items: Vec<Item>,
    pub diags: Vec<Diag>,
    pub unsafe_total: usize,
    pub admits: usize,
    pub lines: usize,
}

const KNOWN_ATTRS: &[&str] = &[
    "total", "no_panic", "no_alloc", "no_block", "irq_safe", "thread_safe", "unconfined",
    "no_return", "entry", "panic_handler", "logic", "kernel", "monomorphize", "repr", "derive",
    "no_mangle", "link_section", "global_allocator", "alloc_error_handler", "trusted",
    "unsafe_budget", "inline", "cold", "must_use", "doc", "allow", "deny", "cfg", "pin", "test",
    "should_panic", "no_std", "no_main", "no_unsafe", "dialect", "feature", "link", "spin",
];

const EFFECTS: &[&str] = &[
    "total", "no_panic", "no_alloc", "no_block", "irq_safe", "thread_safe", "unconfined", "no_return",
];

pub fn scan_file(path: &Path, text: &str, allow_admit: bool) -> Scan {
    let mut out = Scan { lines: text.lines().count(), ..Scan::default() };
    let (toks, mut diags) = tokenize(path, text);
    out.diags.append(&mut diags);
    if out.diags.iter().any(|d| !d.warn) {
        return out;
    }

    let mut no_unsafe = false;
    let mut i = 0usize;
    while i < toks.len() {
        // Inner attributes: `#![no_std]`, `#![no_unsafe]`.
        if matches!(toks[i].tok, Tok::Punct('#')) && peek_punct(&toks, i + 1, '!') && peek_punct(&toks, i + 2, '[') {
            if let Some(close) = skip_bracket(&toks, i + 2) {
                for t in &toks[i..close] {
                    if let Tok::Ident(name) = &t.tok {
                        if name == "no_unsafe" {
                            no_unsafe = true;
                        }
                    }
                }
                i = close;
                continue;
            }
        }

        if let Tok::Ident(word) = &toks[i].tok {
            match word.as_str() {
                "fn" => {
                    let (item, next) = scan_item(path, &toks, i, allow_admit, no_unsafe, &mut out.diags);
                    out.unsafe_total += item.unsafe_blocks.len();
                    out.items.push(item);
                    i = next;
                    continue;
                }
                // `unsafe(reason: "..") fn ..` — the reason is validated here, and the
                // `fn` that follows is scanned as an ordinary item.
                "unsafe" => {
                    let mut m = i + 1;
                    let mut reason = false;
                    if peek_punct(&toks, m, '(') {
                        m += 1;
                        if peek_ident(&toks, m, "reason") {
                            m += 1;
                        }
                        if peek_punct(&toks, m, ':') {
                            m += 1;
                            reason = matches!(toks.get(m).map(|t| &t.tok), Some(Tok::Str(_)));
                        }
                    }
                    if !reason {
                        out.diags.push(
                            Diag::err("E-0301", place(path, toks[i].line), "`unsafe` requires a reason")
                                .help("write `unsafe(reason: \"why this is sound\") { .. }`"),
                        );
                    } else if no_unsafe {
                        out.diags.push(Diag::err(
                            "E-0302",
                            place(path, toks[i].line),
                            "`unsafe` in a `#![no_unsafe]` crate",
                        ));
                    }
                }
                "admit" => {
                    out.admits += 1;
                    if !allow_admit {
                        out.diags.push(
                            Diag::err("E-0401", place(path, toks[i].line), "`admit` leaves a goal open")
                                .help("prove it, or pass `--allow-admit` and accept `assumed` in the report"),
                        );
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    out
}

fn place(path: &Path, line: usize) -> String {
    format!("{}:{line}", path.display())
}

/// Attribute names directly above position `i`. Only the first ident of each
/// `#[..]` group counts, so `#[kernel(block = 256)]` is the attribute `kernel`.
fn attrs_before(toks: &[Token], i: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = i;
    loop {
        if pos == 0 || !matches!(toks[pos - 1].tok, Tok::Punct(']')) {
            break;
        }
        let mut depth = 0i32;
        let mut k = pos - 1;
        let mut open = None;
        loop {
            match toks[k].tok {
                Tok::Punct(']') => depth += 1,
                Tok::Punct('[') => {
                    depth -= 1;
                    if depth == 0 {
                        open = Some(k);
                        break;
                    }
                }
                _ => {}
            }
            if k == 0 {
                break;
            }
            k -= 1;
        }
        let Some(open) = open else { break };
        let hash = if open >= 2 && matches!(toks[open - 1].tok, Tok::Punct('!')) { open - 2 } else { open - 1 };
        if !matches!(toks.get(hash).map(|t| &t.tok), Some(Tok::Punct('#'))) {
            break;
        }
        if let Some(Tok::Ident(name)) = toks[open..pos].iter().find(|t| matches!(t.tok, Tok::Ident(_))).map(|t| &t.tok) {
            out.push(name.clone());
        }
        pos = hash;
    }
    out
}

fn scan_item(
    path: &Path,
    toks: &[Token],
    i: usize,
    allow_admit: bool,
    no_unsafe: bool,
    diags: &mut Vec<Diag>,
) -> (Item, usize) {
    let mut item = Item { line: toks[i].line, ..Item::default() };

    for a in attrs_before(toks, i) {
        if EFFECTS.contains(&a.as_str()) {
            item.effects.push(a.clone());
        }
        if a == "spin" {
            item.spin = true;
        }
        if !KNOWN_ATTRS.contains(&a.as_str()) {
            diags.push(
                Diag::err("E-0303", place(path, toks[i].line), format!("unknown attribute `#[{a}]`"))
                    .help("see docs/01-language.md § 4 for the effect attributes"),
            );
        }
    }

    // Name.
    item.name = match toks.get(i + 1).map(|t| &t.tok) {
        Some(Tok::Ident(name)) => name.clone(),
        _ => "<anonymous>".to_string(),
    };

    // Signature: skip generics and params, collect clauses, stop at the body.
    let mut n = i + 2;
    let mut paren = 0i32;
    let mut body_start = None;
    while n < toks.len() {
        match &toks[n].tok {
            Tok::Punct('(') | Tok::Punct('[') => paren += 1,
            Tok::Punct(')') | Tok::Punct(']') => paren -= 1,
            Tok::Ident(w) if paren == 0 && (w == "req" || w == "ens") => {
                if w == "req" {
                    item.reqs += 1;
                } else {
                    item.enss += 1;
                }
                n = skip_block_after(toks, n + 1).unwrap_or(n + 1);
                continue;
            }
            Tok::Punct('{') if paren == 0 => {
                body_start = Some(n);
                break;
            }
            Tok::Punct('!') if paren == 0 => item.diverges = true,
            Tok::Punct(';') if paren == 0 => break,
            _ => {}
        }
        n += 1;
    }

    let Some(open) = body_start else {
        return (item, n.min(toks.len()));
    };
    let close = skip_block(toks, open).unwrap_or(toks.len());

    let mut j = open + 1;
    while j < close {
        match &toks[j].tok {
            Tok::Ident(w) if w == "unsafe" => {
                let mut reason = None;
                let mut proved = false;
                let mut m = j + 1;
                if peek_punct(toks, m, '(') {
                    m += 1;
                    if peek_ident(toks, m, "reason") {
                        m += 1;
                    }
                    if peek_punct(toks, m, ':') {
                        m += 1;
                        if let Some(Tok::Str(s)) = toks.get(m).map(|t| &t.tok) {
                            reason = Some(s.clone());
                            m += 1;
                        }
                    }
                    if peek_punct(toks, m, ')') {
                        m += 1;
                    }
                }
                if peek_ident(toks, m, "by") && peek_ident(toks, m + 1, "proof") {
                    proved = true;
                }
                if reason.is_none() {
                    diags.push(
                        Diag::err("E-0301", place(path, toks[j].line), "`unsafe` requires a reason")
                            .help("write `unsafe(reason: \"why this is sound\") { .. }`"),
                    );
                } else if no_unsafe {
                    diags.push(
                        Diag::err("E-0302", place(path, toks[j].line), "`unsafe` in a `#![no_unsafe]` crate")
                            .help("remove the escape, or remove `#![no_unsafe]` and justify it"),
                    );
                }
                item.unsafe_blocks.push(UnsafeUse { line: toks[j].line, reason, proved });
                j = m;
                continue;
            }
            Tok::Ident(w) if w == "while" || w == "loop" => {
                let kind = w.clone();
                let mut invariant = false;
                let mut decreases = false;
                let mut m = j + 1;
                let mut p = 0i32;
                while m < close {
                    match &toks[m].tok {
                        Tok::Punct('(') | Tok::Punct('[') => {
                            p += 1;
                            m += 1;
                        }
                        Tok::Punct(')') | Tok::Punct(']') => {
                            p -= 1;
                            m += 1;
                        }
                        Tok::Ident(x) if p == 0 && x == "invariant" => {
                            invariant = true;
                            m = skip_block_after(toks, m + 1).unwrap_or(m + 1);
                        }
                        Tok::Ident(x) if p == 0 && x == "decreases" => {
                            decreases = true;
                            m = skip_block_after(toks, m + 1).unwrap_or(m + 1);
                        }
                        Tok::Punct('{') if p == 0 => break,
                        _ => m += 1,
                    }
                }
                if !invariant && !item.diverges && !item.spin {
                    diags.push(
                        Diag::warn("W-0501", place(path, toks[j].line), "loop without an `invariant`")
                            .help("state what stays true each iteration; a `for` over a slice gets it for free"),
                    );
                }
                if !decreases && kind == "while" && !item.diverges && !item.spin {
                    diags.push(
                        Diag::warn("W-0502", place(path, toks[j].line), "loop without a `decreases` measure")
                            .help("a `#[total]` function must show that the loop terminates"),
                    );
                }
                item.loops.push(LoopInfo { line: toks[j].line, kind, invariant, decreases });
                j += 1;
                continue;
            }
            Tok::Ident(w) if w == "admit" && !allow_admit => {
                diags.push(Diag::err("E-0401", place(path, toks[j].line), "`admit` leaves a goal open"));
            }
            _ => {}
        }
        j += 1;
    }

    (item, close + 1)
}

fn peek_punct(toks: &[Token], i: usize, c: char) -> bool {
    matches!(toks.get(i).map(|t| &t.tok), Some(Tok::Punct(x)) if *x == c)
}

fn peek_ident(toks: &[Token], i: usize, s: &str) -> bool {
    matches!(toks.get(i).map(|t| &t.tok), Some(Tok::Ident(x)) if x == s)
}

fn skip_bracket(toks: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = open;
    while i < toks.len() {
        match toks[i].tok {
            Tok::Punct('[') => depth += 1,
            Tok::Punct(']') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn skip_block(toks: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = open;
    while i < toks.len() {
        match toks[i].tok {
            Tok::Punct('{') => depth += 1,
            Tok::Punct('}') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// From `i`, skip to the next `{` and past its block.
fn skip_block_after(toks: &[Token], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        match toks[i].tok {
            Tok::Punct('{') => return skip_block(toks, i).map(|c| c + 1),
            Tok::Punct(';') => return Some(i),
            _ => i += 1,
        }
    }
    None
}

fn tokenize(path: &Path, text: &str) -> (Vec<Token>, Vec<Diag>) {
    let mut toks = Vec::new();
    let mut diags = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut line = 1;

    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let start_line = line;
            i += 2;
            let mut depth = 1;
            while i < chars.len() && depth > 0 {
                if chars[i] == '\n' {
                    line += 1;
                }
                if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                    continue;
                }
                if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                    continue;
                }
                i += 1;
            }
            if depth > 0 {
                diags.push(Diag::err("E-0202", format!("{}:{start_line}", path.display()), "unterminated block comment"));
            }
            continue;
        }
        if c == '"' {
            let start_line = line;
            let mut s = String::new();
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                match chars[i] {
                    '\\' if i + 1 < chars.len() => {
                        s.push(chars[i]);
                        s.push(chars[i + 1]);
                        i += 2;
                    }
                    '"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    '\n' => break,
                    ch => {
                        s.push(ch);
                        i += 1;
                    }
                }
            }
            if !closed {
                diags.push(Diag::err("E-0202", format!("{}:{start_line}", path.display()), "unterminated string"));
            }
            toks.push(Token { tok: Tok::Str(s), line: start_line });
            continue;
        }
        if c.is_ascii_digit() {
            let mut s = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                s.push(chars[i]);
                i += 1;
            }
            toks.push(Token { tok: Tok::Num(s), line });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut s = String::new();
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                s.push(chars[i]);
                i += 1;
            }
            toks.push(Token { tok: Tok::Ident(s), line });
            continue;
        }
        toks.push(Token { tok: Tok::Punct(c), line });
        i += 1;
    }

    // Delimiters, on the token stream, so strings and comments cannot confuse it.
    let mut stack: Vec<(char, usize)> = Vec::new();
    for t in &toks {
        if let Tok::Punct(c) = t.tok {
            match c {
                '(' | '[' | '{' => stack.push((c, t.line)),
                ')' | ']' | '}' => {
                    let want = match c {
                        ')' => '(',
                        ']' => '[',
                        _ => '{',
                    };
                    match stack.pop() {
                        Some((open, _)) if open == want => {}
                        Some((open, open_line)) => diags.push(Diag::err(
                            "E-0201",
                            format!("{}:{}", path.display(), t.line),
                            format!("`{c}` closes `{open}` opened at line {open_line}"),
                        )),
                        None => diags.push(Diag::err(
                            "E-0201",
                            format!("{}:{}", path.display(), t.line),
                            format!("`{c}` with nothing open"),
                        )),
                    }
                }
                _ => {}
            }
        }
    }
    if let Some((open, open_line)) = stack.pop() {
        diags.push(Diag::err(
            "E-0201",
            format!("{}:{open_line}", path.display()),
            format!("`{open}` is never closed"),
        ));
    }

    (toks, diags)
}
