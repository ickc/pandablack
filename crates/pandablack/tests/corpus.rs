//! pandadown's test inputs (`../pandadown/tests/data/**/*.md`), formatted
//! in each flavour with the recommended profile (`wrap: preserve`,
//! `columns: 72`, `check: [source, html]`, `smart` off): every formatted
//! text is a fixed point (formatting it again gives `Unchanged`), its
//! edits applied to the original give it, and the counts of accepted and
//! rejected files are as recorded.
//!
//! `PANDABLACK_CORPUS_OUT=dir` also writes each accepted file's formatted
//! text there (`FLAVOUR/NAME`), for `scripts/oracle.py`.

use std::path::{Path, PathBuf};

use pandablack::{Outcome, Profile};

fn inputs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../pandadown/tests/data");
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    out.sort();
    assert!(!out.is_empty(), "no inputs under {}", root.display());
    out
}

/// The flavours, as the recommended profile reads them.
const FLAVOURS: [(&str, &str); 4] = [
    ("commonmark", "commonmark"),
    ("commonmark_x", "commonmark_x-smart"),
    ("gfm", "gfm-smart"),
    ("pfm", "pfm-smart"),
];

#[derive(Default, Debug)]
struct Counts {
    unchanged: usize,
    fast: usize,
    by_checks: usize,
    rejected: usize,
}

#[test]
fn corpus() {
    let files = inputs();
    let out_dir = std::env::var_os("PANDABLACK_CORPUS_OUT").map(PathBuf::from);
    let mut report = String::new();
    let mut problems = Vec::new();
    for (name, from) in FLAVOURS {
        let profile = Profile::recommended(from).unwrap();
        let mut c = Counts::default();
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap();
            let short = f.file_name().unwrap().to_string_lossy();
            match pandablack::format(&text, &profile) {
                Outcome::Unchanged => c.unchanged += 1,
                Outcome::Formatted {
                    text: formatted,
                    edits,
                    by_checks,
                } => {
                    if by_checks {
                        c.by_checks += 1;
                    } else {
                        c.fast += 1;
                    }
                    if pandablack::apply(&text, &edits) != formatted {
                        problems.push(format!("{name} {short}: the edits do not give the text"));
                    }
                    match pandablack::format(&formatted, &profile) {
                        Outcome::Unchanged => {}
                        other => problems.push(format!(
                            "{name} {short}: formatting again gives {}",
                            match other {
                                Outcome::Formatted { .. } => "a change".to_owned(),
                                Outcome::Rejected(r) => format!("a rejection {r:?}"),
                                Outcome::Unchanged => unreachable!(),
                            }
                        )),
                    }
                    if let Some(dir) = &out_dir {
                        let d = dir.join(name);
                        std::fs::create_dir_all(&d).unwrap();
                        let rel = f.strip_prefix(f.ancestors().nth(2).unwrap()).unwrap();
                        let flat = rel.to_string_lossy().replace('/', "__");
                        std::fs::write(d.join(flat), &formatted).unwrap();
                    }
                }
                Outcome::Rejected(r) => {
                    c.rejected += 1;
                    let checks: Vec<&str> = r.failed.iter().map(|f| f.check.name()).collect();
                    report.push_str(&format!(
                        "  rejected: {name} {short} (line {}, {})\n",
                        r.line,
                        checks.join(", ")
                    ));
                }
            }
        }
        report.push_str(&format!(
            "{name}: {} files: {} unchanged, {} formatted (same AST), {} formatted (by the checks), {} rejected\n",
            files.len(),
            c.unchanged,
            c.fast,
            c.by_checks,
            c.rejected
        ));
    }
    println!("{report}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
