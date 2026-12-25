//! The `pandablack` command, run as a process on temporary folders.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Unformatted: a setext heading.
const BAD: &str = "Some *text*\n===\n";
/// Rejected: an example list in a footnote's definition, inside another list, which
/// pandadown's pfm writer cannot write (its closed list, entry 25); the HTML check sees it.
const REJECTED: &str = "x\n\n- (@) a\n\n  [^1]: (@) n\n\n- (@) b\n\nT[^1].\n";
const CONFIG: &str = "- paths: [docs]\n  check: [source, html]\n  pandoc:\n    from: pfm-smart\n    wrap: preserve\n";

/// A path as the command reports it: with the platform's separator.
fn p(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// The folder's name without the `\\?\` Windows' `canonicalize` puts before
/// it, which git does not take.
fn canonical(dir: PathBuf) -> PathBuf {
    let c = std::fs::canonicalize(&dir).unwrap();
    match c.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) => PathBuf::from(rest),
        None => c,
    }
}

struct Env {
    dir: PathBuf,
    cache: PathBuf,
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

impl Env {
    fn new(name: &str, git: bool) -> Env {
        // outside the repository: a build folder inside it (`target/`) is
        // git-ignored, and the command skips ignored files
        let dir =
            std::env::temp_dir().join(format!("pandablack-cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // fails if the folder is there: it must be this run's own
        std::fs::create_dir(&dir).unwrap();
        let dir = dir.join("work");
        std::fs::create_dir(&dir).unwrap();
        let cache = dir.parent().unwrap().join("cache");
        let dir = canonical(dir);
        let e = Env { dir, cache };
        if git {
            let ok = e.git(&["init", "-q"]);
            assert!(ok, "git init");
        }
        e
    }

    fn git(&self, args: &[&str]) -> bool {
        Command::new("git")
            .args(args)
            .current_dir(&self.dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .is_ok_and(|s| s.success())
    }

    fn write(&self, path: &str, text: &str) {
        let p = self.dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.join(path)).unwrap()
    }

    fn run(&self, args: &[&str]) -> Run {
        self.run_in(".", args, None)
    }

    fn run_in(&self, sub: &str, args: &[&str], stdin: Option<&str>) -> Run {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pandablack"))
            .args(args)
            .current_dir(self.dir.join(sub))
            .env("XDG_CACHE_HOME", &self.cache)
            .env("HOME", &self.dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            // (no repository above the test's folder is the test's)
            .env("GIT_CEILING_DIRECTORIES", self.dir.parent().unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        let input = stdin.unwrap_or("").to_owned();
        let writer = std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
        let o = child.wait_with_output().unwrap();
        writer.join().unwrap();
        Run {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.dir.parent().unwrap());
    }
}

/// A config, `docs/` with a bad file.
fn basic(name: &str, git: bool) -> Env {
    let e = Env::new(name, git);
    e.write(".panblack.yaml", CONFIG);
    e.write("docs/a.md", BAD);
    e
}

fn exists(e: &Env, p: &str) -> bool {
    Path::new(&e.dir).join(p).exists()
}

#[test]
fn formats_in_place_and_reports() {
    for git in [false, true] {
        let e = basic(&format!("format-{git}"), git);
        e.write("docs/ok.md", "Fine text\n");
        let r = e.run(&["docs"]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(r.err.contains(&p("reformatted docs/a.md\n")), "{}", r.err);
        assert!(
            r.err
                .ends_with("1 file reformatted, 1 file left unchanged\n"),
            "{}",
            r.err
        );
        assert!(
            !r.err.contains(&p("docs/ok.md")),
            "unchanged files are quiet: {}",
            r.err
        );
        assert_ne!(e.read("docs/a.md"), BAD);
        let r = e.run(&["-v"]);
        assert_eq!(r.code, 0);
        assert!(r.err.contains(&p("unchanged docs/a.md\n")), "{}", r.err);
        assert!(r.err.ends_with("2 files left unchanged\n"), "{}", r.err);
    }
}

#[test]
fn check_and_diff_write_nothing() {
    let e = basic("check", true);
    let r = e.run(&["--check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains(&p("would reformat docs/a.md\n")),
        "{}",
        r.err
    );
    assert!(
        r.err.ends_with("1 file would be reformatted\n"),
        "{}",
        r.err
    );
    assert_eq!(e.read("docs/a.md"), BAD);
    let r = e.run(&["--diff"]);
    assert_eq!(r.code, 0, "--diff alone does not fail");
    assert!(
        r.out.starts_with(&p("--- docs/a.md\n+++ docs/a.md\n")),
        "{}",
        r.out
    );
    assert!(r.out.contains("-Some *text*\n"), "{}", r.out);
    assert_eq!(e.read("docs/a.md"), BAD);
    let r = e.run(&["--check", "--diff"]);
    assert_eq!(r.code, 1);
    assert!(r.out.contains(&p("+++ docs/a.md")));
    e.run(&["docs"]);
    let r = e.run(&["--check"]);
    assert_eq!(r.code, 0);
    assert!(
        r.err.ends_with("1 file would be left unchanged\n"),
        "{}",
        r.err
    );
}

#[test]
fn rejection_is_exit_2_and_never_downgraded() {
    let e = basic("reject", false);
    e.write("docs/r.md", REJECTED);
    let r = e.run(&[]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains(&p("rejected docs/r.md: ")), "{}", r.err);
    assert!(r.err.contains("failed checks: html"), "{}", r.err);
    assert_eq!(e.read("docs/r.md"), REJECTED);
    assert_ne!(e.read("docs/a.md"), BAD, "the others are formatted");
    assert!(
        r.err.ends_with("1 file reformatted, 1 file rejected\n"),
        "{}",
        r.err
    );
    // --check: 2 beats 1
    e.write("docs/a.md", BAD);
    let r = e.run(&["--check"]);
    assert_eq!(r.code, 2);
    // -v shows the renders that differ
    let r = e.run(&["-v"]);
    assert!(r.err.contains("--- check html: original"), "{}", r.err);
}

#[test]
fn errors_are_exit_3_and_win() {
    let e = basic("errors", false);
    e.write("docs/bad.md", REJECTED);
    std::fs::write(e.dir.join("docs/latin.md"), b"caf\xe9\n").unwrap();
    let r = e.run(&[]);
    assert_eq!(r.code, 3);
    assert!(
        r.err
            .contains(&p("error: docs/latin.md: not valid UTF-8\n")),
        "{}",
        r.err
    );
    assert!(r.err.contains("1 file failed"), "{}", r.err);
    for args in [
        &["--nonsense"][..],
        &["-j", "0"],
        &["-", "docs"],
        &["--config", "nope.yaml"],
        &["nope.md"],
    ] {
        let r = e.run(args);
        assert_eq!(r.code, 3, "{args:?}: {}", r.err);
        assert!(r.err.starts_with("pandablack: "), "{}", r.err);
    }
    // no config, no paths
    let bare = Env::new("errors-bare", false);
    let r = bare.run(&[]);
    assert_eq!(r.code, 3);
    assert!(
        r.err.contains("no .panblack.yaml found and no paths given"),
        "{}",
        r.err
    );
}

#[test]
fn unsupported_config_is_refused_and_nothing_is_touched() {
    let e = Env::new("refused", false);
    e.write(
        ".panblack.yaml",
        "- paths: [docs]\n  pandoc:\n    from: markdown\n",
    );
    e.write("docs/a.md", BAD);
    let r = e.run(&[]);
    assert_eq!(r.code, 3);
    assert!(
        r.err.contains("panblack"),
        "the message points to panblack: {}",
        r.err
    );
    assert!(r.err.contains(".panblack.yaml"), "{}", r.err);
    assert_eq!(e.read("docs/a.md"), BAD);
    // a notebook profile as well
    e.write(
        ".panblack.yaml",
        "- paths: [docs]\n  exts: [ipynb]\n  pandoc: {from: gfm}\n",
    );
    let r = e.run(&[]);
    assert_eq!(r.code, 3);
    assert_eq!(e.read("docs/a.md"), BAD);
}

#[test]
fn stdin() {
    let e = basic("stdin", false);
    // one profile: no name needed
    let r = e.run_in(".", &["-"], Some(BAD));
    assert_eq!(r.code, 0, "{}", r.err);
    assert_ne!(r.out, BAD);
    let r = e.run_in(".", &["-", "--stdin-filename", "docs/x.md"], Some(BAD));
    assert_eq!(r.code, 0, "{}", r.err);
    assert_ne!(r.out, BAD);
    assert_eq!(r.err, "reformatted docs/x.md\n", "no summary in stdin mode");
    // a rejection passes the input through
    let r = e.run_in(".", &["-", "--stdin-filename", "docs/x.md"], Some(REJECTED));
    assert_eq!(r.code, 2);
    assert_eq!(r.out, REJECTED);
    assert!(r.err.starts_with("rejected docs/x.md: "), "{}", r.err);
    // a name no profile covers
    let r = e.run_in(".", &["-", "--stdin-filename", "other/x.md"], Some(BAD));
    assert_eq!(r.code, 3);
    assert!(r.err.contains("no profile matches"), "{}", r.err);
    // --check and --diff
    let r = e.run_in(
        ".",
        &["-", "--check", "--stdin-filename", "docs/x.md"],
        Some(BAD),
    );
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let r = e.run_in(
        ".",
        &["-", "--diff", "--stdin-filename", "docs/x.md"],
        Some(BAD),
    );
    assert!(r.out.starts_with("--- docs/x.md\n"), "{}", r.out);
    // not UTF-8: passed through, exit 3
    let mut child = Command::new(env!("CARGO_BIN_EXE_pandablack"))
        .args(["-", "--stdin-filename", "docs/x.md"])
        .current_dir(&e.dir)
        .env("XDG_CACHE_HOME", &e.cache)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"caf\xe9\n").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(o.stdout, b"caf\xe9\n");
    // with several profiles, a name is needed
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}- paths: [other]\n  pandoc: {{from: gfm}}\n"),
    );
    let r = e.run_in(".", &["-"], Some(BAD));
    assert_eq!(r.code, 3);
    assert!(r.err.contains("--stdin-filename"), "{}", r.err);
    let r = e.run_in(
        ".",
        &["-", "--stdin-filename", "other/y.md"],
        Some("Some *text*\n===\n"),
    );
    assert_eq!(r.out, "# Some *text*\n");
}

#[test]
fn stdin_without_a_config_uses_the_recommended_settings() {
    let e = Env::new("stdin-bare", false);
    let r = e.run_in(".", &["-"], Some(BAD));
    assert_eq!(r.code, 0, "{}", r.err);
    assert_ne!(r.out, BAD);
}

#[test]
fn init_prints_the_starter_config() {
    let e = Env::new("init", false);
    let r = e.run(&["init"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.out, pandablack::STARTER_CONFIG);
    assert_eq!(e.run(&["init", "x"]).code, 3);
    let r = e.run(&["--version"]);
    assert!(
        r.out.starts_with("pandablack ") && r.out.contains("(pandadown "),
        "{}",
        r.out
    );
    assert!(e.run(&["-h"]).out.starts_with("usage: pandablack"));
    // the starter is a configuration the command takes
    e.write(".panblack.yaml", &r_init(&e));
    e.write("a.md", BAD);
    assert_eq!(e.run(&[]).code, 0);
}

fn r_init(e: &Env) -> String {
    e.run(&["init"]).out
}

#[test]
fn which_files_git_decides() {
    let e = basic("git-files", true);
    e.write(".gitignore", "docs/ignored.md\n");
    e.write("docs/ignored.md", BAD);
    e.write("docs/sub/deep.md", BAD);
    e.write("docs/notes.txt", BAD);
    let r = e.run(&["docs"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(e.read("docs/ignored.md"), BAD, "git ignores it");
    assert_eq!(
        e.read("docs/notes.txt"),
        BAD,
        "not an extension of the profile"
    );
    assert_ne!(e.read("docs/sub/deep.md"), BAD);
    assert!(r.err.contains("2 files reformatted"), "{}", r.err);
}

#[test]
fn which_files_a_walk_and_excludes() {
    let e = basic("walk", false);
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}  excludes: [.git/, drafts/, 'skip-*.md']\n"),
    );
    e.write("docs/drafts/d.md", BAD);
    e.write("docs/skip-me.md", BAD);
    e.write("docs/.git/x.md", BAD);
    let r = e.run(&[]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("1 file reformatted"), "{}", r.err);
    for p in ["docs/drafts/d.md", "docs/skip-me.md", "docs/.git/x.md"] {
        assert_eq!(e.read(p), BAD, "{p}");
    }
}

#[test]
fn paths_select_and_uncovered_files_are_skipped() {
    let e = basic("select", true);
    e.write("docs/b.md", BAD);
    e.write("elsewhere/c.md", BAD);
    let r = e.run(&["docs/b.md"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(e.read("docs/a.md"), BAD, "only the named file");
    assert_ne!(e.read("docs/b.md"), BAD);
    // a named file no profile covers: a note, no error
    let r = e.run(&["elsewhere/c.md", "docs/a.md"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.err
            .contains("pandablack: elsewhere/c.md: no profile matches; skipped\n"),
        "{}",
        r.err
    );
    assert_eq!(e.read("elsewhere/c.md"), BAD);
    assert_ne!(e.read("docs/a.md"), BAD);
    // only skipped files: nothing to format
    let r = e.run(&["elsewhere/c.md"]);
    assert_eq!(r.code, 0);
    assert!(r.err.ends_with("no files to format\n"), "{}", r.err);
    // a notebook is not pandablack's: skipped like any uncovered file
    e.write("docs/n.ipynb", "{}");
    let r = e.run(&["docs/n.ipynb"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("no profile matches; skipped"), "{}", r.err);
}

#[test]
fn the_config_is_found_upwards_to_the_repository_root() {
    let e = basic("upwards", true);
    e.write("docs/deep/x.md", "x text\n");
    // from a subfolder: paths in reports are relative to it
    let r = e.run_in("docs/deep", &["--check", "../a.md"], None);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(r.err.contains(&p("would reformat ../a.md\n")), "{}", r.err);
    // a config above the repository's root is not used
    let outer = Env::new("upwards-outer", false);
    outer.write(".panblack.yaml", &CONFIG.replace("[docs]", "[repo/docs]"));
    outer.write("repo/docs/a.md", BAD);
    assert!(outer.git(&["-C", "repo", "init", "-q"]));
    let r = outer.run_in("repo", &[], None);
    assert_eq!(r.code, 3);
    assert!(r.err.contains("no .panblack.yaml found"), "{}", r.err);
    // --config names it
    let r = outer.run_in("repo", &["--config", "../.panblack.yaml", "docs"], None);
    assert_eq!(r.code, 0, "{}", r.err);
}

#[test]
fn two_profiles_on_one_file_is_an_error() {
    let e = basic("overlap", false);
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}- paths: [docs/a.md]\n  pandoc: {{from: gfm}}\n"),
    );
    let r = e.run(&[]);
    assert_eq!(r.code, 3);
    assert!(
        r.err.contains("docs/a.md") && r.err.contains("profiles 1 and 2"),
        "{}",
        r.err
    );
    assert_eq!(e.read("docs/a.md"), BAD);
}

#[test]
fn without_a_config_the_paths_are_formatted_with_the_defaults() {
    let e = Env::new("noconfig", true);
    e.write("x/a.md", BAD);
    e.write("x/b.txt", BAD);
    let r = e.run(&["x"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_ne!(e.read("x/a.md"), BAD);
    assert_eq!(e.read("x/b.txt"), BAD);
}

#[test]
fn jobs_give_the_same_output_in_a_stable_order() {
    let e = basic("jobs", false);
    for i in 0..12 {
        e.write(&format!("docs/f{i:02}.md"), BAD);
    }
    let one = e.run(&["--check", "-j", "1"]);
    let many = e.run(&["--check", "-j4"]);
    let again = e.run(&["--check", "--jobs=8"]);
    assert_eq!(one.err, many.err);
    assert_eq!(one.err, again.err);
    let names: Vec<&str> = one
        .err
        .lines()
        .filter_map(|l| l.strip_prefix("would reformat "))
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    assert_eq!(names.len(), 13);
}

#[test]
fn the_cache() {
    let e = basic("cache", false);
    // a hook that leaves a mark shows when a file is processed
    let config = |columns: u32| {
        format!(
            "{CONFIG}    columns: {columns}\n  hooks:\n    - [sh, -c, 'echo {{path}} >> hooklog.txt']\n"
        )
    };
    e.write(".panblack.yaml", &config(72));
    let marks = |e: &Env| e.read("hooklog.txt").lines().count();
    assert_eq!(e.run(&[]).code, 0);
    assert_eq!(marks(&e), 1, "formatted, hook run");
    // a second run: the file is unchanged by the cache, no hook
    let r = e.run(&["-v"]);
    assert!(r.err.contains(&p("unchanged docs/a.md")), "{}", r.err);
    assert_eq!(marks(&e), 1, "cached");
    // --no-cache: formatted again, and the cache is not updated
    e.run(&["--no-cache"]);
    assert_eq!(marks(&e), 2);
    // a changed file is processed
    e.write("docs/a.md", BAD);
    e.run(&[]);
    assert_eq!(marks(&e), 3);
    e.run(&[]);
    assert_eq!(marks(&e), 3);
    // a changed profile starts afresh
    e.write(".panblack.yaml", &config(80));
    e.run(&[]);
    assert_eq!(marks(&e), 4);
    e.run(&[]);
    assert_eq!(marks(&e), 4);
    // --check reads the cache, and does not run hooks
    assert_eq!(e.run(&["--check"]).code, 0);
    assert_eq!(marks(&e), 4);
    // a rejected file is never recorded
    e.write("docs/r.md", REJECTED);
    assert_eq!(e.run(&[]).code, 2);
    assert_eq!(e.run(&[]).code, 2);
    // a cache that cannot be written does not fail the run
    let blocked = e.dir.join("blocked");
    std::fs::write(&blocked, "a file, not a folder").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_pandablack"))
        .arg("--check")
        .current_dir(&e.dir)
        .env("XDG_CACHE_HOME", blocked.join("x"))
        .env("GIT_CEILING_DIRECTORIES", e.dir.parent().unwrap())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn a_defaults_file_is_in_the_cache_key_and_stays_in_the_folder() {
    let e = Env::new("defaults", false);
    e.write("docs/a.md", "a text\n");
    e.write(
        ".panblack.yaml",
        "- paths: [docs]\n  defaults: d.yaml\n  hooks:\n    - [sh, -c, 'echo {path} >> hooklog.txt']\n",
    );
    e.write("d.yaml", "from: pfm-smart\nwrap: preserve\n");
    assert_eq!(e.run(&[]).code, 0);
    e.run(&[]);
    assert_eq!(e.read("hooklog.txt").lines().count(), 1);
    e.write("d.yaml", "from: pfm-smart\nwrap: none\n");
    e.run(&[]);
    assert_eq!(
        e.read("hooklog.txt").lines().count(),
        2,
        "the defaults file's text counts"
    );
    let windows: &[&str] = if cfg!(windows) {
        // (in YAML's plain style, `\` is itself)
        &[
            r"..\d.yaml",
            r"\d.yaml",
            "C:d.yaml",
            r"\\server\share\d.yaml",
        ]
    } else {
        &[]
    };
    for bad in ["../d.yaml", "/etc/hostname"].iter().chain(windows) {
        e.write(
            ".panblack.yaml",
            &format!("- paths: [docs]\n  defaults: {bad}\n"),
        );
        let r = e.run(&[]);
        assert_eq!(r.code, 3, "{bad}");
        assert!(r.err.contains("inside the config's folder"), "{}", r.err);
    }
}

#[test]
fn hooks() {
    let e = Env::new("hooks", false);
    e.write("docs/a.md", BAD);
    e.write("docs/b.md", "b text\n");
    e.write("docs/r.md", REJECTED);
    let hooks = "  hooks:\n    - [sh, -c, 'echo one {path} >> hooklog.txt']\n    - [sh, -c, 'echo two {path} >> hooklog.txt']\n";
    e.write(".panblack.yaml", &format!("{CONFIG}{hooks}"));
    let r = e.run(&["--no-cache", "-j1"]);
    assert_eq!(r.code, 2, "{}", r.err);
    // in order, on every accepted file (changed or not), not the rejected one
    assert_eq!(
        e.read("hooklog.txt"),
        "one docs/a.md\ntwo docs/a.md\none docs/b.md\ntwo docs/b.md\n"
    );
    // not with --check, --diff or -
    let _ = std::fs::remove_file(e.dir.join("hooklog.txt"));
    e.run(&["--check", "--no-cache"]);
    e.run(&["--diff", "--no-cache"]);
    e.run_in(".", &["-", "--stdin-filename", "docs/a.md"], Some(BAD));
    assert!(!exists(&e, "hooklog.txt"));
    // a failing hook: exit 3, its output, the rest stopped
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}  hooks:\n    - [sh, -c, 'echo out; echo oops >&2; exit 5']\n    - [sh, -c, 'echo no >> hooklog.txt']\n"),
    );
    let r = e.run(&["--no-cache", "docs/b.md"]);
    assert_eq!(r.code, 3);
    assert!(r.err.contains(&format!("error: {}: hook failed with exit code 5: sh -c echo out; echo oops >&2; exit 5\n  out\n  oops\n", p("docs/b.md"))), "{}", r.err);
    assert!(
        r.err
            .contains("1 file left unchanged, 1 file failed a hook"),
        "{}",
        r.err
    );
    assert!(!exists(&e, "hooklog.txt"));
    // a missing program
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}  hooks:\n    - [no-such-program-pandablack, '{{path}}']\n"),
    );
    let r = e.run(&["--no-cache", "docs/b.md"]);
    assert_eq!(r.code, 3);
    assert!(
        r.err
            .contains("hook failed: no-such-program-pandablack: command not found"),
        "{}",
        r.err
    );
    // a failed hook is not recorded: it runs again
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}  hooks:\n    - [sh, -c, 'test -f ok-marker']\n"),
    );
    assert_eq!(e.run(&["docs/b.md"]).code, 3);
    e.write("ok-marker", "");
    assert_eq!(e.run(&["docs/b.md"]).code, 0);
}

/// A symbolic link to a file; `false` where making one is a privilege
/// (Windows without developer mode or elevation).
fn link_file(target: &str, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(p(target), link);
    match made {
        // ERROR_PRIVILEGE_NOT_HELD
        Err(e) if cfg!(windows) && e.raw_os_error() == Some(1314) => false,
        r => {
            r.unwrap();
            true
        }
    }
}

#[test]
fn a_link_in_a_listing_is_not_followed() {
    for git in [false, true] {
        let e = basic(&format!("link-{git}"), git);
        e.write("outside.md", BAD);
        if !link_file("../outside.md", &e.dir.join("docs").join("link.md")) {
            eprintln!("no privilege to make a symbolic link: not tested");
            return;
        }
        let r = e.run(&[]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(e.read("outside.md"), BAD, "git {git}");
        assert!(r.err.contains("1 file reformatted"), "{}", r.err);
    }
}

#[test]
fn a_crlf_file_is_formatted_alike_on_every_platform() {
    let e = basic("crlf", true);
    e.write("docs/a.md", &BAD.replace('\n', "\r\n"));
    assert_eq!(e.run(&[]).code, 0);
    assert_eq!(e.read("docs/a.md"), "# Some *text*\n");
    // standard input and output are not translated
    let r = e.run_in(".", &["-"], Some(&BAD.replace('\n', "\r\n")));
    assert_eq!(r.out, "# Some *text*\n");
    let r = e.run_in(".", &["-"], Some("text\r\n"));
    assert_eq!(r.out, "text\n");
}

#[test]
fn excludes_are_written_with_slashes() {
    let e = basic("slashes", true);
    e.write(
        ".panblack.yaml",
        &format!("{CONFIG}  excludes: [docs/sub/*.md]\n"),
    );
    e.write("docs/sub/x.md", BAD);
    let r = e.run(&[]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.contains("1 file reformatted"), "{}", r.err);
    assert_eq!(e.read("docs/sub/x.md"), BAD);
    // a path typed the platform's way, and standard input's name
    let r = e.run(&["--check", &p("docs/a.md")]);
    assert_eq!(r.code, 0, "{}", r.err);
    let full = e.dir.join("docs").join("y.md");
    let name = full.to_str().unwrap();
    let r = e.run_in(".", &["-", "--stdin-filename", name], Some(BAD));
    assert_eq!(r.code, 0, "{}", r.err);
}

#[test]
fn verbose_says_that_metadata_is_kept() {
    let e = basic("kept", false);
    e.write("docs/b.md", "---\ntitle: a # why\n---\n\n* b\n");
    let r = e.run(&["-v", "--check", "--no-cache", "docs/b.md"]);
    assert!(
        r.err.contains(&p(
            "would reformat docs/b.md\n  the YAML metadata block is kept as typed"
        )),
        "{}",
        r.err
    );
    let r = e.run(&["--check", "--no-cache", "docs/b.md"]);
    assert!(!r.err.contains("kept as typed"), "{}", r.err);
}
