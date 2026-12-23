//! Formatting the files, in parallel, then reporting in a stable order.

use crate::Opts;
use crate::cache::{Cache, Entry, digest};
use pandablack::{Outcome, Profile, Rejection};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What happened to one file.
pub enum Out {
    Unchanged,
    Changed {
        old: String,
        new: String,
        by_checks: bool,
        metadata_kept: bool,
    },
    Rejected(Rejection),
    Failed(String),
}

pub struct FileResult {
    pub out: Out,
    pub hook_error: Option<String>,
    pub entry: Entry,
}

/// One file to do.
pub struct Job<'a> {
    /// Relative to the config's folder.
    pub rel: String,
    pub path: PathBuf,
    /// What it is called in reports.
    pub shown: String,
    pub profile: &'a Profile,
    pub cache: &'a Cache,
}

pub fn dry(opts: &Opts) -> bool {
    opts.check || opts.diff
}

/// Format the text of a file or of standard input.
fn format_text(raw: &[u8], profile: &Profile) -> Out {
    let Ok(text) = std::str::from_utf8(raw) else {
        return Out::Failed("not valid UTF-8".into());
    };
    match catch_unwind(AssertUnwindSafe(|| pandablack::format(text, profile))) {
        Ok(Outcome::Unchanged) => Out::Unchanged,
        Ok(Outcome::Formatted {
            text: new,
            by_checks,
            metadata_kept,
            ..
        }) => Out::Changed {
            old: text.to_owned(),
            new,
            by_checks,
            metadata_kept,
        },
        Ok(Outcome::Rejected(r)) => Out::Rejected(r),
        Err(_) => Out::Failed("internal error (a panic)".into()),
    }
}

fn one(opts: &Opts, root: &Path, job: &Job) -> FileResult {
    let failed = |e: String| FileResult {
        out: Out::Failed(e),
        hook_error: None,
        entry: Entry::Forget,
    };
    let bytes = match std::fs::read(&job.path) {
        Ok(b) => b,
        Err(e) => return failed(e.to_string()),
    };
    if job.cache.is_cached(&job.rel, &bytes) {
        return FileResult {
            out: Out::Unchanged,
            hook_error: None,
            entry: Entry::Keep,
        };
    }
    let out = format_text(&bytes, job.profile);
    let hooks = &job.profile.hooks;
    let dry = dry(opts);
    let mut final_bytes = bytes;
    if let Out::Changed { new, .. } = &out {
        final_bytes = new.as_bytes().to_vec();
        if !dry && let Err(e) = std::fs::write(&job.path, &final_bytes) {
            return failed(format!("cannot write: {e}"));
        }
    }
    let accepted = matches!(out, Out::Unchanged | Out::Changed { .. });
    let hook_error = if accepted && !dry {
        run_hooks(hooks, root, &job.rel)
    } else {
        None
    };
    // Recorded only if running again would change and report nothing:
    // hooks that change the file mean one more look first.
    let entry = if !accepted || hook_error.is_some() {
        Entry::Forget
    } else if dry {
        if matches!(out, Out::Unchanged) && hooks.is_empty() {
            Entry::Record(digest(&final_bytes))
        } else {
            Entry::Forget
        }
    } else if hooks.is_empty() || std::fs::read(&job.path).is_ok_and(|b| b == final_bytes) {
        Entry::Record(digest(&final_bytes))
    } else {
        Entry::Forget
    };
    FileResult {
        out,
        hook_error,
        entry,
    }
}

/// The hooks in order, in the config's folder, stopping at the first
/// that fails.
fn run_hooks(hooks: &[Vec<String>], root: &Path, rel: &str) -> Option<String> {
    for cmd in hooks {
        let argv: Vec<String> = cmd.iter().map(|a| a.replace("{path}", rel)).collect();
        let Some((exe, args)) = argv.split_first() else {
            continue;
        };
        let shown = argv.join(" ");
        let r = Command::new(exe)
            .args(args)
            .current_dir(root)
            .stdin(Stdio::null())
            .output();
        match r {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Some(format!("hook failed: {exe}: command not found"));
            }
            Err(e) => return Some(format!("hook failed: {shown}: {e}")),
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let mut msg = match o.status.code() {
                    Some(n) => format!("hook failed with exit code {n}: {shown}"),
                    None => format!("hook failed (killed by a signal): {shown}"),
                };
                let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&o.stderr));
                for l in text.lines() {
                    msg.push_str("\n  ");
                    msg.push_str(l);
                }
                return Some(msg);
            }
        }
    }
    None
}

/// A thread's stack: 8 MiB, a main thread's on Linux and macOS (pandadown
/// is tested to read its deepest nesting within 1 MiB optimized).
const STACK: usize = 8 << 20;

/// Run the jobs on `n` threads (big stacks: the parser recurses); the
/// results come back in the jobs' order.
pub fn run_all(opts: &Opts, root: &Path, jobs: &[Job], n: usize) -> Vec<FileResult> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<FileResult>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..n.max(1).min(jobs.len().max(1)) {
            let work = || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let r = one(opts, root, job);
                    *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                }
            };
            let spawned = std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(s, work);
            if spawned.is_err() {
                // no thread to be had: the rest is done below
                break;
            }
        }
    });
    slots
        .into_iter()
        .zip(jobs)
        .map(|(m, job)| {
            m.into_inner()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or_else(|| one(opts, root, job))
        })
        .collect()
}

fn err_line(s: &str) {
    let _ = writeln!(std::io::stderr(), "{s}");
}

/// The report of one outcome, on standard error, and its diff.
fn report(opts: &Opts, name: &str, out: &Out, verbose: bool) {
    let dry = dry(opts);
    match out {
        Out::Unchanged => {
            if verbose {
                err_line(&format!("unchanged {name}"));
            }
        }
        Out::Changed {
            by_checks,
            metadata_kept,
            ..
        } => {
            err_line(&format!(
                "{} {name}",
                if dry { "would reformat" } else { "reformatted" }
            ));
            if *by_checks && verbose {
                err_line(
                    "  the formatted text parses differently, but every check renders it the same",
                );
            }
            if *metadata_kept && verbose {
                err_line(
                    "  the YAML metadata block is kept as typed (formatting would lose a comment or a value's type)",
                );
            }
        }
        Out::Rejected(r) => {
            let checks: Vec<&str> = r.failed.iter().map(|f| f.check.name()).collect();
            err_line(&format!(
                "rejected {name}: it would read differently after formatting (failed checks: {}; first difference near line {})",
                checks.join(", "),
                r.line
            ));
            if verbose {
                for f in &r.failed {
                    let c = f.check.name();
                    let d = pandablack::unified_diff(
                        &format!("check {c}: original"),
                        &format!("check {c}: formatted"),
                        &f.before,
                        &f.after,
                    );
                    let _ = write!(std::io::stderr(), "{d}");
                }
            }
        }
        Out::Failed(e) => err_line(&format!("error: {name}: {e}")),
    }
}

pub fn exit_code(opts: &Opts, out: &Out) -> u8 {
    match out {
        Out::Unchanged => 0,
        Out::Changed { .. } => u8::from(opts.check),
        Out::Rejected(_) => 2,
        Out::Failed(_) => 3,
    }
}

fn summary(opts: &Opts, results: &[FileResult]) {
    let dry = dry(opts);
    let n = |f: &dyn Fn(&FileResult) -> bool| results.iter().filter(|r| f(r)).count();
    let mut parts = Vec::new();
    let mut add = |n: usize, what: &str| {
        if n > 0 {
            parts.push(format!(
                "{n} {} {what}",
                if n == 1 { "file" } else { "files" }
            ));
        }
    };
    add(
        n(&|r| matches!(r.out, Out::Changed { .. })),
        if dry {
            "would be reformatted"
        } else {
            "reformatted"
        },
    );
    add(
        n(&|r| matches!(r.out, Out::Unchanged)),
        if dry {
            "would be left unchanged"
        } else {
            "left unchanged"
        },
    );
    add(n(&|r| matches!(r.out, Out::Rejected(_))), "rejected");
    add(n(&|r| matches!(r.out, Out::Failed(_))), "failed");
    add(n(&|r| r.hook_error.is_some()), "failed a hook");
    if results.is_empty() {
        parts.push("no files to format".into());
    }
    err_line(&parts.join(", "));
}

/// Report every result in order, print the diffs, and give the exit code.
pub fn finish(opts: &Opts, jobs: &[Job], results: &[FileResult]) -> u8 {
    let mut code = 0;
    let mut stdout = std::io::stdout().lock();
    for (job, r) in jobs.iter().zip(results) {
        report(opts, &job.shown, &r.out, opts.verbose);
        if let Some(e) = &r.hook_error {
            err_line(&format!("error: {}: {e}", job.shown));
        }
        if opts.diff
            && let Out::Changed { old, new, .. } = &r.out
        {
            let d = pandablack::unified_diff(&job.shown, &job.shown, old, new);
            let _ = stdout.write_all(d.as_bytes());
        }
        code = code
            .max(exit_code(opts, &r.out))
            .max(if r.hook_error.is_some() { 3 } else { 0 });
    }
    let _ = stdout.flush();
    summary(opts, results);
    code
}

/// `-`: standard input to standard output, the input back unchanged
/// unless it was formatted.
pub fn stdin(opts: &Opts, name: &str, profile: &Profile) -> u8 {
    use std::io::Read;
    let mut raw = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut raw) {
        err_line(&format!("pandablack: stdin: {e}"));
        return 3;
    }
    // on a thread with the workers' stack (Windows gives the main thread
    // 1 MiB); on this one if there is no thread to be had
    let out = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(s, || format_text(&raw, profile))
            .ok()
            .and_then(|t| t.join().ok())
    })
    .unwrap_or_else(|| format_text(&raw, profile));
    let quiet = dry(opts);
    report(opts, name, &out, opts.verbose && quiet);
    let mut stdout = std::io::stdout().lock();
    match &out {
        Out::Changed { old, new, .. } if opts.diff => {
            let _ = stdout.write_all(pandablack::unified_diff(name, name, old, new).as_bytes());
        }
        Out::Changed { new, .. } if !quiet => {
            let _ = stdout.write_all(new.as_bytes());
        }
        _ if !quiet => {
            let _ = stdout.write_all(&raw);
        }
        _ => {}
    }
    let _ = stdout.flush();
    exit_code(opts, &out)
}
