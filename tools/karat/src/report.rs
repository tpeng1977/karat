//! The trust report: what an artifact claims, what it assumes, and which
//! machine it is about. v0.1 measures source; it proves nothing, and the
//! verdict string says exactly that.

use crate::manifest::Manifest;
use crate::scan::Scan;

pub struct Found {
    pub file: String,
    pub line: usize,
    pub reason: String,
}

pub struct Report {
    pub name: String,
    pub version: String,
    pub mode: String,
    pub target: String,
    pub backend: String,
    pub model: String,
    pub files: usize,
    pub lines: usize,
    pub functions: usize,
    pub goals: usize,
    pub clauses: usize,
    pub unsafe_uses: Vec<Found>,
    pub spins: Vec<Found>,
    pub axioms: Vec<(String, String)>,
    pub deps: Vec<String>,
    pub verdict: String,
}

pub fn build(m: &Manifest, scans: &[(String, Scan)]) -> Report {
    let mut r = Report {
        name: m.name(),
        version: m.version(),
        mode: m.mode(),
        target: m.target_names().first().cloned().unwrap_or_else(|| "host".to_string()),
        backend: String::new(),
        model: String::new(),
        files: scans.len(),
        lines: 0,
        functions: 0,
        goals: 0,
        clauses: 0,
        unsafe_uses: Vec::new(),
        spins: Vec::new(),
        axioms: m
            .axioms
            .iter()
            .map(|a| {
                (
                    a.fields.get("name").and_then(|v| v.as_str()).unwrap_or("<unnamed>").to_string(),
                    a.fields.get("why").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                )
            })
            .collect(),
        deps: m.deps.iter().map(|d| d.name.clone()).collect(),
        verdict: String::new(),
    };

    if let Some(t) = m.targets.first() {
        r.backend = t.fields.get("backend").and_then(|v| v.as_str()).unwrap_or("llvm").to_string();
        r.model = t
            .fields
            .get("model")
            .and_then(|v| v.as_table())
            .and_then(|t| t.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(match r.target.split('-').next() {
                Some("x86_64") => "x86-64",
                Some("aarch64") => "aarch64",
                Some("riscv64gc") => "riscv64",
                Some("spirv") => "spirv",
                Some("nvptx64") => "nvptx",
                _ => "unknown",
            })
            .to_string();
    } else {
        r.backend = "llvm".to_string();
        r.model = "host".to_string();
    }

    for (file, scan) in scans {
        r.lines += scan.lines;
        r.functions += scan.items.len();
        for item in &scan.items {
            r.goals += item.reqs + item.enss + item.loops.len();
            r.clauses += item.reqs + item.enss;
            for u in &item.unsafe_blocks {
                r.unsafe_uses.push(Found {
                    file: file.clone(),
                    line: u.line,
                    reason: u.reason.clone().unwrap_or_else(|| "<none>".to_string()),
                });
            }
            if item.spin {
                r.spins.push(Found {
                    file: file.clone(),
                    line: item.line,
                    reason: format!(
                        "`{}` spins: {} loop(s) assumed to make progress by the hardware",
                        item.name,
                        item.loops.len()
                    ),
                });
            }
        }
    }

    // The verdict is deliberately the weakest true statement. A goal that no
    // solver has seen is `inventory`, and saying so is the whole point.
    r.verdict = format!(
        "inventory: {} goals and {} contract clauses across {} functions, {} unsafe blocks, {} axioms; \
         v0.1 does not typecheck, prove or emit code, so nothing here is a theorem",
        r.goals,
        r.clauses,
        r.functions,
        r.unsafe_uses.len(),
        r.axioms.len()
    );
    if !r.spins.is_empty() {
        r.verdict.push_str(&format!(
            "; {} function(s) marked `#[spin]` assume hardware progress",
            r.spins.len()
        ));
    }
    r
}

pub fn text(r: &Report) -> String {
    let mut s = String::new();
    s.push_str(&format!("trust report — {} {}\n", r.name, r.version));
    s.push_str(&format!("  mode      {}\n", r.mode));
    s.push_str(&format!("  target    {}  (backend {}, model {})\n", r.target, r.backend, r.model));
    s.push_str(&format!("  source    {} files, {} lines, {} functions\n", r.files, r.lines, r.functions));
    s.push_str(&format!("  goals     {} ({} contract clauses)\n", r.goals, r.clauses));
    if r.deps.is_empty() {
        s.push_str("  deps      none\n");
    } else {
        s.push_str(&format!("  deps      {}\n", r.deps.join(", ")));
    }
    if r.axioms.is_empty() {
        s.push_str("  axioms    none\n");
    } else {
        s.push_str("  axioms\n");
        for (name, why) in &r.axioms {
            s.push_str(&format!("    - {name}: {why}\n"));
        }
    }
    if r.unsafe_uses.is_empty() {
        s.push_str("  unsafe    none\n");
    } else {
        s.push_str("  unsafe\n");
        for u in &r.unsafe_uses {
            s.push_str(&format!("    - {}:{}  {}\n", u.file, u.line, u.reason));
        }
    }
    if !r.spins.is_empty() {
        s.push_str("  assumed\n");
        for x in &r.spins {
            s.push_str(&format!("    - {}:{}  {}\n", x.file, x.line, x.reason));
        }
    }
    s.push_str(&format!("  verdict   {}\n", r.verdict));
    s
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn json(r: &Report) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("  \"crate\": \"{}\",\n", esc(&r.name)));
    s.push_str(&format!("  \"version\": \"{}\",\n", esc(&r.version)));
    s.push_str(&format!("  \"mode\": \"{}\",\n", esc(&r.mode)));
    s.push_str(&format!("  \"target\": \"{}\",\n", esc(&r.target)));
    s.push_str(&format!("  \"backend\": \"{}\",\n", esc(&r.backend)));
    s.push_str(&format!("  \"platform_model\": \"{}\",\n", esc(&r.model)));
    s.push_str(&format!(
        "  \"counts\": {{ \"files\": {}, \"lines\": {}, \"functions\": {}, \"goals\": {}, \"clauses\": {}, \"unsafe\": {} }},\n",
        r.files,
        r.lines,
        r.functions,
        r.goals,
        r.clauses,
        r.unsafe_uses.len()
    ));
    s.push_str("  \"axioms\": [");
    for (i, (name, why)) in r.axioms.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\n    {{ \"name\": \"{}\", \"why\": \"{}\" }}", esc(name), esc(why)));
    }
    s.push_str(if r.axioms.is_empty() { "],\n" } else { "\n  ],\n" });
    s.push_str("  \"unsafe\": [");
    for (i, u) in r.unsafe_uses.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "\n    {{ \"file\": \"{}\", \"line\": {}, \"reason\": \"{}\", \"proved\": false }}",
            esc(&u.file),
            u.line,
            esc(&u.reason)
        ));
    }
    s.push_str(if r.unsafe_uses.is_empty() { "],\n" } else { "\n  ],\n" });
    s.push_str("  \"assumed_progress\": [");
    for (i, x) in r.spins.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "\n    {{ \"file\": \"{}\", \"line\": {}, \"reason\": \"{}\" }}",
            esc(&x.file),
            x.line,
            esc(&x.reason)
        ));
    }
    s.push_str(if r.spins.is_empty() { "],\n" } else { "\n  ],\n" });
    s.push_str(&format!("  \"verdict\": \"{}\"\n", esc(&r.verdict)));
    s.push_str("}\n");
    s
}
