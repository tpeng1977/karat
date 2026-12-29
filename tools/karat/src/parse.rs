//! Parser for the executable subset of Karat (`karat run`).
//!
//! The parser is deliberately tolerant in the places `scan.rs` is authoritative: it
//! skips attributes, contract clauses, `where` bounds and item kinds the runtime does
//! not evaluate, and it keeps the parts it can run. That split is the point — `karat
//! check` owns "is this well-formed Karat", `karat run` owns "what does it compute".

use crate::lex::{lex, K, Tok};

#[derive(Debug, Clone, Default)]
pub struct Block {
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let(String, Expr),
    Assign(Expr, Option<String>, Expr),
    Expr(Expr, bool),
    Block(Block),
    If(Expr, Block, Option<Box<Stmt>>),
    /// The third field is the `invariant { .. }` clauses, parsed as expressions so the backend
    /// can use them as assumptions. The evaluator ignores them (they are `check`'s contract).
    While(Expr, Block, Vec<Expr>),
    Loop(Block, Vec<Expr>),
    For(String, Expr, Block),
    Return(Option<Expr>),
    Break,
    Continue,
    Match(Expr, Vec<(Pat, Block)>),
}

#[derive(Debug, Clone)]
pub enum Pat {
    Wild,
    Lit(Expr),
    Name(String),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Unit,
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Path(Vec<String>),
    Call(Box<Expr>, Vec<Expr>),
    Method(Box<Expr>, String, Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    StructLit(String, Vec<(String, Expr)>),
    Array(Vec<Expr>),
    /// `|a: i64, b: i64| -> i64 { .. }`: the parameters keep the annotations the source wrote,
    /// because a closure that becomes a function pointer has to have a parameter list in C and
    /// the annotation is the only place that list can come from (`12 § 8.116`).
    Closure(Vec<(String, Option<String>)>, Option<String>, Block),
    Cast(Box<Expr>, String),
    Range(Box<Expr>, Box<Expr>, bool),
    Macro(String, Vec<Expr>),
    /// `if c { a } else { b }` in expression position.
    If(Box<Expr>, Block, Block),
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<String>,
    /// Declared parameter types, as written. The evaluator ignores them; `cgen` cannot.
    #[allow(dead_code)]
    pub param_types: Vec<String>,
    /// `-> T`, as written; `None` for a function that returns `()`.
    #[allow(dead_code)]
    pub ret: Option<String>,
    pub self_param: bool,
    /// `req { .. }` and `ens { .. }`, parsed as expressions. They are contracts to `check` and
    /// `prove`; the `c` backend reads `req` as a range assumption (`12 § 8`), and the evaluator
    /// ignores both.
    pub req: Vec<Expr>,
    /// `ens` is read by `prove`, not by the backend; kept on the node so a later pass (and the
    /// trust report) can reach it without re-parsing the file.
    #[allow(dead_code)]
    pub ens: Vec<Expr>,
    pub body: Block,
    /// Source line, kept so a runtime error can name the function's declaration.
    #[allow(dead_code)]
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    /// The evaluator builds structs from literals — the declaration is inventory there. It is
    /// the whole layout to `cgen`, which is why the field types are kept.
    #[allow(dead_code)]
    pub name: String,
    pub fields: Vec<String>,
    #[allow(dead_code)]
    pub field_types: Vec<String>,
    #[allow(dead_code)]
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct ImplBlock {
    pub ty: String,
    pub fns: Vec<FnDecl>,
    /// `pub const WHITE: Color = Color { r: 255, g: 255, b: 255 };` — an associated constant,
    /// evaluated once into `Interp::consts` under the key `Type::NAME` (`12 § 8.64`). Its name is
    /// an item of the `impl`, not a variable of the crate.
    pub consts: Vec<(String, Expr)>,
    #[allow(dead_code)]
    pub line: u32,
}

/// One top-level item, as the item grammar sees it. This is what `karat shape` prints and what
/// `bootstrap/lexer --shape` must reproduce: the second stage of self-hosting, gated on every
/// file in the repository (`12 § 7`, `bootstrap/shape.ps1`).
#[derive(Debug, Clone)]
pub struct Item {
    pub kind: &'static str,
    pub name: String,
    pub line: u32,
}

#[derive(Debug, Default)]
pub struct Program {
    pub fns: Vec<FnDecl>,
    pub structs: Vec<StructDecl>,
    pub impls: Vec<ImplBlock>,
    pub consts: Vec<(String, Expr)>,
    /// Source order is recovered by sorting on `line`, because the four vectors above are
    /// per-category and an item census is not.
    pub items: Vec<Item>,
}

impl Program {
    pub fn merge(&mut self, other: Program) {
        self.fns.extend(other.fns);
        self.structs.extend(other.structs);
        self.impls.extend(other.impls);
        self.consts.extend(other.consts);
        self.items.extend(other.items);
    }

    /// The item census, in source order, as `kind\tname\tline`. Two items on one line keep
    /// their parse order, which is why this is a stable sort and not `sort_by_key`.
    pub fn shape(&self) -> Vec<Item> {
        let mut out = self.items.clone();
        out.sort_by_key(|i| i.line);
        out
    }
}

#[derive(Debug)]
pub struct ParseError {
    pub line: u32,
    pub msg: String,
}

pub fn parse_program(src: &str) -> Result<Program, ParseError> {
    let toks = lex(src).map_err(|e| ParseError { line: e.line, msg: e.msg })?;
    let mut p = Parser { t: toks, i: 0, no_struct: false };
    let mut prog = Program::default();
    while !p.at_eof() {
        while p.at_p("#") {
            p.skip_attr()?;
        }
        while p.at_id("pub") {
            p.bump();
        }
        if p.at_eof() {
            break;
        }
        if p.at_id("fn") {
            let d = p.parse_fn()?;
            prog.items.push(Item { kind: "fn", name: d.name.clone(), line: d.line });
            prog.fns.push(d);
        } else if p.at_id("struct") {
            let d = p.parse_struct()?;
            prog.items.push(Item { kind: "struct", name: d.name.clone(), line: d.line });
            prog.structs.push(d);
        } else if p.at_id("impl") {
            let d = p.parse_impl()?;
            prog.items.push(Item { kind: "impl", name: d.ty.clone(), line: d.line });
            prog.impls.push(d);
        } else if p.at_id("const") {
            if let Some((name, e, line)) = p.parse_const()? {
                prog.items.push(Item { kind: "const", name: name.clone(), line });
                prog.consts.push((name, e));
            }
        } else if p.at_id("use") || p.at_id("mod") || p.at_id("type") || p.at_id("static") {
            p.skip_to_semi()?;
        } else {
            // Trait, enum, extern, macro, or a construct the runtime does not evaluate:
            // skip its body whole. `check` is where its shape is judged.
            p.skip_decl()?;
        }
    }
    Ok(prog)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
    /// Inside an `if`/`while`/`for` head, `Name { .. }` is a block, not a struct literal.
    no_struct: bool,
}

impl Parser {
    fn peek(&self) -> &K {
        &self.t[self.i].k
    }
    fn peek_at(&self, n: usize) -> Option<&K> {
        self.t.get(self.i + n).map(|t| &t.k)
    }
    fn line(&self) -> u32 {
        self.t[self.i].line
    }
    fn at_eof(&self) -> bool {
        matches!(self.peek(), K::Eof)
    }
    fn bump(&mut self) -> K {
        let k = self.t[self.i].k.clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        } else {
            self.i = self.t.len().saturating_sub(1);
        }
        k
    }
    fn err<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        Err(ParseError { line: self.line(), msg: msg.into() })
    }
    fn at_p(&self, s: &str) -> bool {
        self.t[self.i].is_p(s)
    }
    fn at_id(&self, s: &str) -> bool {
        self.t[self.i].is_id(s)
    }
    fn eat_p(&mut self, s: &str) -> bool {
        if self.at_p(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_id(&mut self, s: &str) -> bool {
        if self.at_id(s) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn expect_p(&mut self, s: &str) -> Result<(), ParseError> {
        if self.eat_p(s) {
            Ok(())
        } else {
            self.err(format!("expected `{s}`, found `{}`", self.show()))
        }
    }
    fn show(&self) -> String {
        match self.peek() {
            K::Id(s) => s.clone(),
            K::Int(n) => n.to_string(),
            K::Float(f) => f.to_string(),
            K::Str(_) => "string".to_string(),
            K::P(s) => s.clone(),
            K::Eof => "end of file".to_string(),
        }
    }
    fn ident(&mut self) -> Result<String, ParseError> {
        match self.peek().clone() {
            K::Id(s) => {
                self.bump();
                Ok(s)
            }
            _ => self.err(format!("expected a name, found `{}`", self.show())),
        }
    }

    // ---- skipping -------------------------------------------------------------------

    fn skip_to_semi(&mut self) -> Result<(), ParseError> {
        while !self.at_eof() && !self.at_p(";") {
            self.bump();
        }
        self.eat_p(";");
        Ok(())
    }

    fn skip_decl(&mut self) -> Result<(), ParseError> {
        while !self.at_eof() {
            if self.at_p("{") {
                return self.skip_block();
            }
            if self.at_p(";") {
                self.bump();
                return Ok(());
            }
            self.bump();
        }
        Ok(())
    }

    fn skip_block(&mut self) -> Result<(), ParseError> {
        self.expect_p("{")?;
        let mut depth = 1;
        while !self.at_eof() && depth > 0 {
            if self.at_p("{") {
                depth += 1;
            } else if self.at_p("}") {
                depth -= 1;
            }
            self.bump();
        }
        Ok(())
    }

    fn skip_attr(&mut self) -> Result<(), ParseError> {
        self.expect_p("#")?;
        self.eat_p("!");
        self.expect_p("[")?;
        let mut depth = 1;
        while !self.at_eof() && depth > 0 {
            if self.at_p("[") {
                depth += 1;
            } else if self.at_p("]") {
                depth -= 1;
            }
            self.bump();
        }
        Ok(())
    }

    /// Consume tokens up to the matching `>` of an already-open `<`.
    fn skip_angle(&mut self) -> Result<(), ParseError> {
        self.expect_p("<")?;
        let mut depth = 1;
        while !self.at_eof() && depth > 0 {
            if self.at_p("<") {
                depth += 1;
            } else if self.at_p(">") {
                depth -= 1;
                if depth == 0 {
                    self.bump();
                    return Ok(());
                }
            }
            self.bump();
        }
        Ok(())
    }

    /// Skip a type annotation, stopping at the token that ends it in its context.
    fn skip_type(&mut self) -> Result<(), ParseError> {
        self.take_type().map(|_| ())
    }

    /// Like `skip_type`, but keeps the text: the `c` backend needs the declared type of every
    /// parameter, field and return value, and `01 § 4` writes types as text anyway.
    fn take_type(&mut self) -> Result<String, ParseError> {
        let (mut angle, mut par, mut brk) = (0i32, 0i32, 0i32);
        let mut out = String::new();
        while !self.at_eof() {
            let at_outer = angle == 0 && par == 0 && brk == 0;
            match self.peek() {
                K::P(p) if p == "<" => angle += 1,
                K::P(p) if p == ">" => angle = (angle - 1).max(0),
                K::P(p) if p == "(" => par += 1,
                K::P(p) if p == ")" && at_outer => return Ok(out),
                K::P(p) if p == ")" => par -= 1,
                K::P(p) if p == "[" => brk += 1,
                K::P(p) if p == "]" => brk -= 1,
                K::P(p) if at_outer && (p == "," || p == "{" || p == "}" || p == ";" || p == "=" || p == "|") => {
                    return Ok(out)
                }
                // `fn f() -> T req { .. }` — the clause keywords end the type, not just
                // `{`; skipping `req` here is what once turned a contract into a body.
                K::Id(w) if at_outer && (w == "where" || w == "req" || w == "ens") => return Ok(out),
                _ => {}
            }
            out.push_str(&self.tok_text());
            self.bump();
        }
        Ok(out)
    }

    fn tok_text(&self) -> String {
        match self.peek() {
            K::Id(s) => s.clone(),
            K::P(s) => s.clone(),
            K::Int(v) => v.to_string(),
            K::Float(v) => v.to_string(),
            K::Str(s) => format!("{s:?}"),
            K::Eof => String::new(),
        }
    }

    // ---- items ----------------------------------------------------------------------

    fn parse_fn(&mut self) -> Result<FnDecl, ParseError> {
        let line = self.line();
        self.eat_id("fn");
        let name = match self.peek().clone() {
            K::Id(s) => {
                self.bump();
                s
            }
            K::P(s) => {
                // `fn ==(..)` operators are not part of the runtime subset.
                return self.err(format!("expected a function name, found `{s}`"));
            }
            _ => return self.err("expected a function name"),
        };
        if self.at_p("<") {
            self.skip_angle()?;
        }
        self.expect_p("(")?;
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        let mut self_param = false;
        while !self.at_p(")") && !self.at_eof() {
            if self.eat_p("&") {
                self.eat_id("mut");
                if self.eat_id("self") {
                    self_param = true;
                } else {
                    self.skip_type()?;
                }
            } else if self.at_id("self") {
                self.bump();
                self_param = true;
            } else {
                self.eat_id("mut");
                if self.at_p("_") {
                    self.bump();
                } else {
                    params.push(self.ident()?);
                    param_types.push(if self.eat_p(":") { self.take_type()? } else { "i64".to_string() });
                }
                if self.eat_p(":") {
                    self.skip_type()?;
                }
            }
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")")?;
        let mut ret = None;
        if self.eat_p("->") {
            ret = Some(self.take_type()?);
        }
        if self.at_id("where") {
            while !self.at_p("{") && !self.at_p(";") && !self.at_eof() {
                self.bump();
            }
        }
        let mut req = Vec::new();
        let mut ens = Vec::new();
        while self.at_id("req") || self.at_id("ens") {
            let is_req = self.at_id("req");
            self.bump();
            let clause = self.clause_block()?;
            if is_req { req.extend(clause) } else { ens.extend(clause) }
        }
        if self.eat_p(";") {
            return Ok(FnDecl {
                name, params, param_types, ret, self_param, req, ens,
                body: Block::default(), line,
            });
        }
        let body = self.block()?;
        Ok(FnDecl { name, params, param_types, ret, self_param, req, ens, body, line })
    }

    /// A contract or invariant clause: `{ expr }`, `{ a && b }`, or several expressions on
    /// several lines. Parsed by the real expression parser, not skipped — that is what lets the
    /// backend read `req { n < 1000 }` as a bound instead of as text.
    fn clause_block(&mut self) -> Result<Vec<Expr>, ParseError> {
        let b = self.block()?;
        let mut out = Vec::new();
        for s in b.stmts {
            if let Stmt::Expr(e, _) = s {
                out.push(e);
            }
        }
        Ok(out)
    }

    fn parse_struct(&mut self) -> Result<StructDecl, ParseError> {
        let line = self.line();
        self.eat_id("struct");
        let name = self.ident()?;
        if self.at_p("<") {
            self.skip_angle()?;
        }
        let mut fields = Vec::new();
        let mut field_types = Vec::new();
        if self.eat_p("{") {
            while !self.at_p("}") && !self.at_eof() {
                while self.at_p("#") {
                    self.skip_attr()?;
                }
                self.eat_id("pub");
                if self.at_p("}") {
                    break;
                }
                if let Ok(f) = self.ident() {
                    fields.push(f);
                    field_types.push(if self.eat_p(":") { self.take_type()? } else { "i64".to_string() });
                }
                if self.eat_p(":") {
                    self.skip_type()?;
                }
                if !self.eat_p(",") {
                    break;
                }
            }
            self.expect_p("}")?;
        } else {
            // Tuple struct: `struct Foo(i64);`
            self.skip_to_semi()?;
        }
        Ok(StructDecl { name, fields, field_types, line })
    }

    fn parse_impl(&mut self) -> Result<ImplBlock, ParseError> {
        let line = self.line();
        self.eat_id("impl");
        if self.at_p("<") {
            self.skip_angle()?;
        }
        let ty = self.ident()?;
        if self.at_p("<") {
            self.skip_angle()?;
        }
        if self.eat_id("as") {
            self.ident()?;
        }
        self.expect_p("{")?;
        let mut fns = Vec::new();
        let mut consts = Vec::new();
        while !self.at_p("}") && !self.at_eof() {
            while self.at_p("#") {
                self.skip_attr()?;
            }
            while self.at_id("pub") {
                self.bump();
            }
            if self.at_id("fn") {
                fns.push(self.parse_fn()?);
            } else if self.at_id("const") {
                // An associated constant is the same item a crate-level `const` is, with the type
                // name in front of the key. `parse_const` eats the keyword itself.
                if let Some((name, e, _)) = self.parse_const()? {
                    consts.push((name, e));
                }
            } else if self.at_p("}") {
                break;
            } else {
                self.skip_decl()?;
            }
        }
        self.expect_p("}")?;
        Ok(ImplBlock { ty, fns, consts, line })
    }

    fn parse_const(&mut self) -> Result<Option<(String, Expr, u32)>, ParseError> {
        let line = self.line();
        self.eat_id("const");
        let name = self.ident()?;
        if self.at_p("<") {
            self.skip_angle()?;
        }
        if self.eat_p(":") {
            self.skip_type()?;
        }
        if !self.eat_p("=") {
            self.skip_to_semi()?;
            return Ok(None);
        }
        let e = self.expr()?;
        self.expect_p(";")?;
        Ok(Some((name, e, line)))
    }

    // ---- statements -----------------------------------------------------------------

    fn block(&mut self) -> Result<Block, ParseError> {
        self.expect_p("{")?;
        let mut stmts = Vec::new();
        while !self.at_p("}") && !self.at_eof() {
            stmts.push(self.stmt()?);
        }
        self.expect_p("}")?;
        Ok(Block { stmts })
    }

    fn stmt(&mut self) -> Result<Stmt, ParseError> {
        while self.at_p("#") {
            self.skip_attr()?;
        }
        if self.at_id("unsafe") {
            // `unsafe(reason: "…") { … }` — the reason is mandatory in the language
            // (`01 § 7`) and is checked by `check`, not by `run`; here it is read and dropped.
            self.bump();
            if self.eat_p("(") {
                while !self.at_p(")") && !self.at_eof() {
                    self.bump();
                }
                self.expect_p(")")?;
            }
            return Ok(Stmt::Block(self.block()?));
        }
        if self.at_id("let") {
            self.bump();
            self.eat_id("mut");
            let name = self.ident()?;
            if self.eat_p(":") {
                self.skip_type()?;
            }
            if self.eat_p("=") {
                let e = self.expr()?;
                self.expect_p(";")?;
                return Ok(Stmt::Let(name, e));
            }
            self.expect_p(";")?;
            return Ok(Stmt::Let(name, Expr::Unit));
        }
        if self.at_id("if") {
            self.bump();
            let saved = self.no_struct;
            self.no_struct = true;
            let cond = self.expr()?;
            self.no_struct = saved;
            let then = self.block()?;
            let els = if self.eat_id("else") {
                if self.at_id("if") {
                    Some(Box::new(self.stmt()?))
                } else {
                    Some(Box::new(Stmt::Block(self.block()?)))
                }
            } else {
                None
            };
            return Ok(Stmt::If(cond, then, els));
        }
        if self.at_id("while") {
            self.bump();
            let saved = self.no_struct;
            self.no_struct = true;
            let cond = self.expr()?;
            self.no_struct = saved;
            let mut inv = Vec::new();
            while self.at_id("invariant") || self.at_id("decreases") {
                let is_inv = self.at_id("invariant");
                self.bump();
                let clause = self.clause_block()?;
                if is_inv {
                    inv.extend(clause);
                }
            }
            let body = self.block()?;
            return Ok(Stmt::While(cond, body, inv));
        }
        if self.at_id("loop") {
            self.bump();
            let mut inv = Vec::new();
            while self.at_id("invariant") || self.at_id("decreases") {
                let is_inv = self.at_id("invariant");
                self.bump();
                let clause = self.clause_block()?;
                if is_inv {
                    inv.extend(clause);
                }
            }
            return Ok(Stmt::Loop(self.block()?, inv));
        }
        if self.at_id("for") {
            self.bump();
            let name = self.ident()?;
            if !self.eat_id("in") {
                return self.err("expected `in` after the `for` pattern");
            }
            let saved = self.no_struct;
            self.no_struct = true;
            let iter = self.expr()?;
            self.no_struct = saved;
            while self.at_id("invariant") || self.at_id("decreases") {
                self.bump();
                self.skip_block()?;
            }
            let body = self.block()?;
            return Ok(Stmt::For(name, iter, body));
        }
        if self.at_id("match") {
            self.bump();
            let saved = self.no_struct;
            self.no_struct = true;
            let scrut = self.expr()?;
            self.no_struct = saved;
            self.expect_p("{")?;
            let mut arms = Vec::new();
            while !self.at_p("}") && !self.at_eof() {
                let pat = self.pat()?;
                self.expect_p("=>")?;
                let was_block = self.at_p("{");
                let body = if was_block {
                    self.block()?
                } else {
                    let e = self.expr()?;
                    Block { stmts: vec![Stmt::Expr(e, false)] }
                };
                if !self.eat_p(",") && !self.at_p("}") && !was_block {
                    return self.err("expected `,` or `}` after a match arm");
                }
                arms.push((pat, body));
            }
            self.expect_p("}")?;
            return Ok(Stmt::Match(scrut, arms));
        }
        if self.eat_id("return") {
            if self.at_p(";") {
                self.bump();
                return Ok(Stmt::Return(None));
            }
            if self.at_p("}") {
                return Ok(Stmt::Return(None));
            }
            let e = self.expr()?;
            self.expect_p(";")?;
            return Ok(Stmt::Return(Some(e)));
        }
        if self.eat_id("break") {
            self.eat_p(";");
            return Ok(Stmt::Break);
        }
        if self.eat_id("continue") {
            self.eat_p(";");
            return Ok(Stmt::Continue);
        }
        if self.at_p("{") {
            return Ok(Stmt::Block(self.block()?));
        }

        let e = self.expr()?;
        for (op, name) in [("+=", "+"), ("-=", "-"), ("*=", "*"), ("/=", "/"), ("%=", "%")] {
            if self.at_p(op) {
                self.bump();
                let rhs = self.expr()?;
                self.expect_p(";")?;
                return Ok(Stmt::Assign(e, Some(name.to_string()), rhs));
            }
        }
        if self.eat_p("=") {
            let rhs = self.expr()?;
            self.expect_p(";")?;
            return Ok(Stmt::Assign(e, None, rhs));
        }
        let semi = self.eat_p(";");
        Ok(Stmt::Expr(e, semi))
    }

    fn pat(&mut self) -> Result<Pat, ParseError> {
        let e = match self.peek().clone() {
            K::Int(n) => {
                self.bump();
                Expr::Int(n)
            }
            K::Str(s) => {
                self.bump();
                Expr::Str(s)
            }
            K::P(ref s) if s == "-" => {
                self.bump();
                match self.peek().clone() {
                    K::Int(n) => {
                        self.bump();
                        Expr::Int(-n)
                    }
                    _ => return self.err("expected a number after `-`"),
                }
            }
            K::Id(w) if w == "true" || w == "false" => {
                self.bump();
                Expr::Bool(w == "true")
            }
            K::Id(w) if w == "_" => {
                self.bump();
                return Ok(Pat::Wild);
            }
            K::Id(w) => {
                self.bump();
                return Ok(Pat::Name(w));
            }
            _ => return self.err("expected a pattern"),
        };
        Ok(Pat::Lit(e))
    }

    // ---- expressions ----------------------------------------------------------------

    pub fn expr(&mut self) -> Result<Expr, ParseError> {
        self.expr_bp(0)
    }

    fn expr_bp(&mut self, min_bp: u8) -> Result<Expr, ParseError> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                K::P(s) => s.clone(),
                _ => break,
            };
            let (lbp, rbp) = match op.as_str() {
                // `a -> b` is the contract implication (`01 § 12`): lowest precedence, right
                // associated, and it never reaches the `c` backend because a contract is not a
                // statement.
                "->" => (1, 2),
                "||" => (1, 2),
                "&&" => (2, 3),
                "==" | "!=" | "<" | ">" | "<=" | ">=" => (3, 4),
                ".." | "..=" => (4, 5),
                "|" => (5, 6),
                "^" => (6, 7),
                "&" => (7, 8),
                "<<" | ">>" => (8, 9),
                "+" | "-" => (9, 10),
                "*" | "/" | "%" => (10, 11),
                _ => break,
            };
            if lbp < min_bp {
                break;
            }
            self.bump();
            let rhs = self.expr_bp(rbp)?;
            lhs = if op == ".." || op == "..=" {
                Expr::Range(Box::new(lhs), Box::new(rhs), op == "..=")
            } else {
                Expr::Binary(op, Box::new(lhs), Box::new(rhs))
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.at_p("-") || self.at_p("!") {
            let op = match self.bump() {
                K::P(s) => s,
                _ => unreachable!(),
            };
            let e = self.unary()?;
            return Ok(Expr::Unary(op, Box::new(e)));
        }
        if self.at_p("&") {
            // Borrows are not observable in the runtime: `&x` and `x` are the same cell.
            self.bump();
            self.eat_id("mut");
            return self.unary();
        }
        if self.at_p("*") {
            self.bump();
            return self.unary();
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.primary()?;
        loop {
            if self.at_p("(") {
                self.bump();
                let args = self.call_args()?;
                e = Expr::Call(Box::new(e), args);
            } else if self.at_p(".") {
                self.bump();
                let name = match self.peek().clone() {
                    K::Id(s) => {
                        self.bump();
                        s
                    }
                    K::Int(n) => {
                        self.bump();
                        n.to_string()
                    }
                    _ => return self.err("expected a field name after `.`"),
                };
                if self.at_p("(") {
                    self.bump();
                    let args = self.call_args()?;
                    e = Expr::Method(Box::new(e), name, args);
                } else {
                    e = Expr::Field(Box::new(e), name);
                }
            } else if self.at_p("[") {
                self.bump();
                let idx = self.expr()?;
                self.expect_p("]")?;
                e = Expr::Index(Box::new(e), Box::new(idx));
            } else if self.at_id("as") {
                self.bump();
                let ty = self.type_name()?;
                e = Expr::Cast(Box::new(e), ty);
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn type_name(&mut self) -> Result<String, ParseError> {
        let mut s = String::new();
        if self.eat_p("&") {
            self.eat_id("mut");
        }
        s.push_str(&self.ident()?);
        while self.at_p("::") {
            self.bump();
            s.push_str("::");
            s.push_str(&self.ident()?);
        }
        if self.at_p("<") {
            self.skip_angle()?;
        }
        Ok(s)
    }

    fn call_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        while !self.at_p(")") && !self.at_eof() {
            args.push(self.expr()?);
            if !self.eat_p(",") {
                break;
            }
        }
        self.expect_p(")")?;
        Ok(args)
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        match self.peek().clone() {
            K::Int(n) => {
                self.bump();
                Ok(Expr::Int(n))
            }
            K::Float(f) => {
                self.bump();
                Ok(Expr::Float(f))
            }
            K::Str(s) => {
                self.bump();
                Ok(Expr::Str(s))
            }
            K::P(p) if p == "(" => {
                self.bump();
                if self.eat_p(")") {
                    return Ok(Expr::Unit);
                }
                let e = self.expr()?;
                self.expect_p(")")?;
                Ok(e)
            }
            K::P(p) if p == "[" => {
                self.bump();
                let mut items = Vec::new();
                if !self.at_p("]") {
                    let first = self.expr()?;
                    // `[v; n]` is the repeat form: `n` fixed copies of `v`. It exists because a
                    // table with a capacity the compiler states is the shape a front end or a
                    // backend is written in (`12 § 7.3`), and writing 4,096 zeros by hand is not a
                    // program. It is expanded here into the array literal it means, so every
                    // consumer — interpreter, range analysis, `c` backend — sees one form.
                    if self.eat_p(";") {
                        let n = match self.expr()? {
                            Expr::Int(n) if n >= 0 => n as usize,
                            _ => {
                                return self.err(
                                    "`[v; n]` needs a non-negative integer count, not an expression",
                                )
                            }
                        };
                        self.expect_p("]")?;
                        for _ in 0..n {
                            items.push(first.clone());
                        }
                        return Ok(Expr::Array(items));
                    }
                    items.push(first);
                    while self.eat_p(",") {
                        if self.at_p("]") {
                            break;
                        }
                        items.push(self.expr()?);
                    }
                }
                self.expect_p("]")?;
                Ok(Expr::Array(items))
            }
            K::P(p) if p == "||" => {
                self.bump();
                let body = self.block()?;
                Ok(Expr::Closure(Vec::new(), None, body))
            }
            K::P(p) if p == "|" => {
                self.bump();
                let mut params = Vec::new();
                while !self.at_p("|") && !self.at_eof() {
                    self.eat_id("mut");
                    let name = self.ident()?;
                    let ty = if self.eat_p(":") { Some(self.take_type()?) } else { None };
                    params.push((name, ty));
                    if !self.eat_p(",") {
                        break;
                    }
                }
                self.expect_p("|")?;
                let ret = if self.eat_p("->") { Some(self.take_type()?) } else { None };
                let body = self.block()?;
                Ok(Expr::Closure(params, ret, body))
            }
            K::Id(w) => {
                if w == "if" {
                    self.bump();
                    let saved = self.no_struct;
                    self.no_struct = true;
                    let cond = self.expr()?;
                    self.no_struct = saved;
                    let then = self.block()?;
                    if !self.eat_id("else") {
                        return self.err("an `if` used as a value needs an `else` branch");
                    }
                    let els = if self.at_id("if") { Block { stmts: vec![Stmt::Expr(self.primary()?, false)] } } else { self.block()? };
                    return Ok(Expr::If(Box::new(cond), then, els));
                }
                if w == "true" {
                    self.bump();
                    return Ok(Expr::Bool(true));
                }
                if w == "false" {
                    self.bump();
                    return Ok(Expr::Bool(false));
                }
                self.bump();
                let mut path = vec![w.clone()];
                while self.at_p("::") {
                    self.bump();
                    match self.peek().clone() {
                        K::Id(seg) => {
                            self.bump();
                            path.push(seg);
                        }
                        K::Int(n) => {
                            self.bump();
                            path.push(n.to_string());
                        }
                        _ => return self.err("expected a path segment after `::`"),
                    }
                }
                // `println!("…", x)` — a macro call the runtime implements as a builtin.
                if self.at_p("!") && matches!(self.peek_at(1), Some(K::P(p)) if p == "(") {
                    self.bump();
                    self.bump();
                    let args = self.call_args()?;
                    return Ok(Expr::Macro(path.join("::"), args));
                }
                let upper = path
                    .last()
                    .map(|s| s.chars().next().map(|c| c.is_uppercase()).unwrap_or(false))
                    .unwrap_or(false);
                if self.at_p("{") && upper && !self.no_struct {
                    self.bump();
                    let mut fields = Vec::new();
                    while !self.at_p("}") && !self.at_eof() {
                        let fname = self.ident()?;
                        let val = if self.eat_p(":") {
                            self.expr()?
                        } else {
                            Expr::Path(vec![fname.clone()])
                        };
                        fields.push((fname, val));
                        if !self.eat_p(",") {
                            break;
                        }
                    }
                    self.expect_p("}")?;
                    return Ok(Expr::StructLit(path.join("::"), fields));
                }
                Ok(Expr::Path(path))
            }
            _ => self.err(format!("unexpected `{}` in an expression", self.show())),
        }
    }
}

/// A statement census: one count per statement class, filled by walking a `Block`. It is what
/// `karat census <file>` prints, and what `bootstrap/lexer --census` must reproduce: stage 2 of
/// self-hosting is a statement grammar, and the only honest way to compare two of them without
/// sharing an AST is to compare what they *found*, class by class (`12 § 7.2`).
///
/// Expressions are not descended into on either side. A closure's body, an `if` in expression
/// position, a `match` inside a `let` — all of them are one expression to this census, because
/// both sides skip expressions wholesale rather than tag them.
#[derive(Default)]
pub struct StC {
    pub stmts: usize,
    pub lets: usize,
    pub ifs: usize,
    pub whiles: usize,
    pub fors: usize,
    pub loops: usize,
    pub matches: usize,
    pub returns: usize,
    pub blocks: usize,
    pub assigns: usize,
    pub exprs: usize,
}

impl StC {
    pub fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    /// One `Stmt` node. `Stmt::If`'s `else` arm is a statement in this AST, so an `else if`
    /// chain is one `if` per link and a plain `else { }` is one block — counted the way the
    /// tree is shaped, not the way the source reads.
    pub fn stmt(&mut self, s: &Stmt) {
        self.stmts += 1;
        match s {
            Stmt::Let(..) => self.lets += 1,
            Stmt::Assign(..) => self.assigns += 1,
            Stmt::Expr(..) => self.exprs += 1,
            Stmt::Block(b) => {
                self.blocks += 1;
                self.block(b);
            }
            Stmt::If(_, t, e) => {
                self.ifs += 1;
                self.block(t);
                if let Some(x) = e {
                    self.stmt(x);
                }
            }
            Stmt::While(_, b, _) => {
                self.whiles += 1;
                self.block(b);
            }
            Stmt::Loop(b, _) => {
                self.loops += 1;
                self.block(b);
            }
            Stmt::For(_, _, b) => {
                self.fors += 1;
                self.block(b);
            }
            Stmt::Return(_) => self.returns += 1,
            Stmt::Break | Stmt::Continue => {}
            // Arm blocks are `Block`s reached from a statement, not statements: their *inner*
            // statements count, the block itself does not. `else { }` is the other way round.
            Stmt::Match(_, arms) => {
                self.matches += 1;
                for (_, b) in arms {
                    self.block(b);
                }
            }
        }
    }
}

/// Every function of one file — crate-level and inside `impl` blocks — in source order, with its
/// statement census. Bodies are what stage 2 is about; a function's contracts are `check`'s.
pub fn census_of(prog: &Program) -> Vec<(String, u32, StC)> {
    let mut out: Vec<(String, u32, StC)> = Vec::new();
    for f in &prog.fns {
        let mut c = StC::default();
        c.block(&f.body);
        out.push((f.name.clone(), f.line, c));
    }
    for im in &prog.impls {
        for f in &im.fns {
            let mut c = StC::default();
            c.block(&f.body);
            out.push((f.name.clone(), f.line, c));
        }
    }
    out.sort_by_key(|(_, line, _)| *line);
    out
}