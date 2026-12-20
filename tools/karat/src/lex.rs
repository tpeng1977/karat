//! The lexer for the executable core (`karat run`).
//!
//! `scan.rs` only needs to know where delimiters are, so it can afford to keep string
//! bodies raw. A parser cannot: it needs decoded escapes, folded numeric suffixes and
//! whole multi-character operators, in one pass, at a cost small enough to stay out of
//! the way of the interpreter's own speed. See `docs/11-runtime.md`.

#[derive(Clone, Debug, PartialEq)]
pub enum K {
    Id(String),
    Int(i64),
    Float(f64),
    Str(String),
    P(String),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub k: K,
    pub line: u32,
}

impl Tok {
    pub fn is_p(&self, s: &str) -> bool {
        matches!(&self.k, K::P(s2) if s2 == s)
    }
    pub fn is_id(&self, s: &str) -> bool {
        matches!(&self.k, K::Id(s2) if s2 == s)
    }
}

#[derive(Debug)]
pub struct LexError {
    pub line: u32,
    pub msg: String,
}

pub fn lex(src: &str) -> Result<Vec<Tok>, LexError> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::with_capacity(c.len() / 3 + 8);
    let mut i = 0usize;
    let mut line = 1u32;

    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // Comments. `///` and `//!` are doc comments and are dropped like any other; the
        // runtime has no use for them, and `karat doc` (M9) reads them from source.
        if ch == '/' && i + 1 < c.len() && c[i + 1] == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < c.len() && c[i + 1] == '*' {
            let start = line;
            i += 2;
            let mut depth = 1;
            while i < c.len() && depth > 0 {
                if c[i] == '\n' {
                    line += 1;
                }
                if c[i] == '/' && i + 1 < c.len() && c[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if c[i] == '*' && i + 1 < c.len() && c[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                return Err(LexError { line: start, msg: "unterminated block comment".into() });
            }
            continue;
        }
        if ch == '"' {
            let start = line;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < c.len() {
                match c[i] {
                    '"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    '\\' => {
                        i += 1;
                        let Some(&e) = c.get(i) else { break };
                        i += 1;
                        match e {
                            'n' => s.push('\n'),
                            'r' => s.push('\r'),
                            't' => s.push('\t'),
                            '0' => s.push('\0'),
                            '\\' => s.push('\\'),
                            '"' => s.push('"'),
                            '\'' => s.push('\''),
                            'x' => {
                                let mut v = 0u32;
                                for _ in 0..2 {
                                    let Some(d) = c.get(i).and_then(|x| x.to_digit(16)) else {
                                        return Err(LexError { line, msg: "bad `\\xNN` escape".into() });
                                    };
                                    v = v * 16 + d;
                                    i += 1;
                                }
                                s.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                            }
                            'u' => {
                                if c.get(i) != Some(&'{') {
                                    return Err(LexError { line, msg: "bad `\\u{..}` escape".into() });
                                }
                                i += 1;
                                let mut v = 0u32;
                                while i < c.len() && c[i] != '}' {
                                    let Some(d) = c[i].to_digit(16) else {
                                        return Err(LexError { line, msg: "bad `\\u{..}` escape".into() });
                                    };
                                    v = v * 16 + d;
                                    i += 1;
                                }
                                i += 1;
                                s.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                            }
                            other => {
                                s.push('\\');
                                s.push(other);
                            }
                        }
                    }
                    '\n' => break,
                    x => {
                        s.push(x);
                        i += 1;
                    }
                }
            }
            if !closed {
                return Err(LexError { line: start, msg: "unterminated string".into() });
            }
            out.push(Tok { k: K::Str(s), line: start });
            continue;
        }
        if ch.is_ascii_digit() {
            let (tok, next) = number(&c, i, line)?;
            out.push(tok);
            i = next;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok { k: K::Id(c[start..i].iter().collect()), line });
            continue;
        }
        // Operators, longest first: `..=` before `..=`'s prefixes, `::` before `:`.
        const OPS: &[&str] = &[
            "..=", "<<=", ">>=", "->", "=>", "::", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=",
            "*=", "/=", "%=", "..", "<<", ">>", "&=", "|=", "^=",
        ];
        let mut matched = None;
        for op in OPS {
            let n = op.chars().count();
            if i + n <= c.len() && c[i..i + n].iter().copied().eq(op.chars()) {
                matched = Some(*op);
                break;
            }
        }
        if let Some(op) = matched {
            out.push(Tok { k: K::P(op.to_string()), line });
            i += op.chars().count();
            continue;
        }
        out.push(Tok { k: K::P(ch.to_string()), line });
        i += 1;
    }

    out.push(Tok { k: K::Eof, line });
    Ok(out)
}

/// Numeric literal: radix prefixes, `_` separators, a fractional part and a suffix.
/// A suffix only chooses the representation here; the type checker (M1) is what enforces
/// `u8` range, which is why `E-0701` is an obligation and not a lexer error.
fn number(c: &[char], start: usize, line: u32) -> Result<(Tok, usize), LexError> {
    let mut i = start;
    let mut radix = 10u32;
    if c[i] == '0' && i + 1 < c.len() && matches!(c[i + 1], 'x' | 'X' | 'b' | 'B' | 'o' | 'O') {
        radix = match c[i + 1] {
            'x' | 'X' => 16,
            'b' | 'B' => 2,
            _ => 8,
        };
        i += 2;
    }
    let mut body = String::new();
    let digits = |ch: char, radix: u32| ch == '_' || ch.is_digit(radix);
    while i < c.len() && digits(c[i], radix) {
        body.push(c[i]);
        i += 1;
    }
    if radix == 10 {
        // `1..2` is a range, so a `.` only joins the literal when a digit follows it.
        if c.get(i) == Some(&'.') && c.get(i + 1).map(|x| x.is_ascii_digit()).unwrap_or(false) {
            body.push('.');
            i += 1;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '_') {
                body.push(c[i]);
                i += 1;
            }
        }
        if matches!(c.get(i), Some('e') | Some('E')) {
            body.push('e');
            i += 1;
            if matches!(c.get(i), Some('+') | Some('-')) {
                body.push(c[i]);
                i += 1;
            }
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '_') {
                body.push(c[i]);
                i += 1;
            }
        }
    }
    if body.is_empty() {
        return Err(LexError { line, msg: "expected digits after the radix prefix".into() });
    }
    let mut suffix = String::new();
    while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
        suffix.push(c[i]);
        i += 1;
    }
    let clean: String = body.chars().filter(|x| *x != '_').collect();
    // `e` is a hex digit, not an exponent: only base-10 literals can be floats.
    let is_float = radix == 10
        && (matches!(suffix.as_str(), "f32" | "f64") || clean.contains('.') || clean.contains('e'));

    if is_float {
        let v: f64 = clean
            .parse()
            .map_err(|_| LexError { line, msg: format!("cannot parse float `{body}{suffix}`") })?;
        return Ok((Tok { k: K::Float(v), line }, i));
    }
    let v = i64::from_str_radix(&clean, radix)
        .map_err(|_| LexError { line, msg: format!("cannot parse integer `{body}{suffix}`") })?;
    Ok((Tok { k: K::Int(v), line }, i))
}
