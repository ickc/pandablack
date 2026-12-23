//! `pandablack`: panblack's command line on pandadown (see the guide's
//! "Configuration and CLI" and this repository's DESIGN.md).

#![forbid(unsafe_code)]

mod cache;
mod discover;
mod run;

use cache::{Cache, digest};
use discover::{candidates, canonical, join_clean, rel, relative_to};
use pandablack::{Config, Profile, STARTER_CONFIG};
use run::Job;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

/// musl's own allocator is slow, above all with several threads (DESIGN.md,
/// "Linux").
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PANDADOWN_VERSION: &str = env!("PANDADOWN_VERSION");
const CONFIG_NAME: &str = ".panblack.yaml";

const USAGE: &str = "\
usage: pandablack [OPTION...] [PATH...]   format in place, using the config's profiles
       pandablack [OPTION...] -           format stdin to stdout
       pandablack init                    print a starter .panblack.yaml

      --check               write nothing; exit 1 if any file would change
      --diff                write nothing; print a unified diff of the changes
      --config FILE         config file (default: .panblack.yaml, searched upwards
                            to the repository root)
  -j, --jobs N              files formatted in parallel (default: number of CPUs)
      --stdin-filename PATH with -, choose the profile as if formatting PATH
      --no-cache            format every file, ignoring and not updating the cache
  -v, --verbose             report unchanged files, and show why a file was rejected
      --version             print the version and pandadown's
  -h, --help                print this help

Exit codes: 0 ok, 1 --check found changes, 2 a file was rejected by its checks,
3 usage, config or IO error, or a failed hook.
";

#[derive(Default)]
pub struct Opts {
    pub check: bool,
    pub diff: bool,
    pub config: Option<String>,
    pub jobs: Option<usize>,
    pub verbose: bool,
    pub no_cache: bool,
    pub stdin_filename: Option<String>,
    pub version: bool,
    pub help: bool,
    pub paths: Vec<String>,
}

fn parse_args(args: Vec<String>) -> Result<Opts, String> {
    let mut o = Opts::default();
    // `--name=value` as `--name value`, as pandoc takes them
    let mut it = args
        .into_iter()
        .flat_map(|a| match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => vec![k.to_owned(), v.to_owned()],
            _ => vec![a],
        })
        .peekable();
    let mut only_paths = false;
    while let Some(a) = it.next() {
        if only_paths || a == "-" || !a.starts_with('-') {
            o.paths.push(a);
            continue;
        }
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--" => only_paths = true,
            "--check" => o.check = true,
            "--diff" => o.diff = true,
            "--no-cache" => o.no_cache = true,
            "-v" | "--verbose" => o.verbose = true,
            "--version" => o.version = true,
            "-h" | "--help" => o.help = true,
            "--config" => o.config = Some(value("--config")?),
            "--stdin-filename" => o.stdin_filename = Some(value("--stdin-filename")?),
            "-j" | "--jobs" => o.jobs = Some(jobs(&value("-j")?)?),
            s if s.starts_with("-j") && !s.starts_with("--") => o.jobs = Some(jobs(&s[2..])?),
            s => return Err(format!("unknown option {s}")),
        }
    }
    Ok(o)
}

fn jobs(s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("-j: expected a positive number: {s}")),
    }
}

fn main() -> ExitCode {
    let mut args = Vec::new();
    for a in std::env::args_os().skip(1) {
        match a.into_string() {
            Ok(s) => args.push(s),
            Err(_) => return die("an argument is not valid UTF-8"),
        }
    }
    if args.first().is_some_and(|a| a == "init") {
        if args.len() > 1 {
            return die("init takes no arguments");
        }
        print!("{STARTER_CONFIG}");
        return ExitCode::SUCCESS;
    }
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => return die(&format!("{e}\n{USAGE}")),
    };
    if opts.help {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if opts.version {
        println!("pandablack {VERSION} (pandadown {PANDADOWN_VERSION})");
        return ExitCode::SUCCESS;
    }
    match run(&opts) {
        Ok(code) => ExitCode::from(code),
        Err(e) => die(&e),
    }
}

fn die(msg: &str) -> ExitCode {
    eprintln!("pandablack: {msg}");
    ExitCode::from(3)
}

/// The config file: from a folder upwards, stopping at the repository's
/// root (a folder with `.git`).
fn find_config(start: &Path) -> Option<PathBuf> {
    let mut dir = start;
    loop {
        let f = dir.join(CONFIG_NAME);
        if f.is_file() {
            return Some(f);
        }
        if dir.join(".git").exists() {
            return None;
        }
        dir = dir.parent()?;
    }
}

/// A path made absolute and clean, lexically (it need not exist).
fn lexical(cwd: &Path, p: &str) -> PathBuf {
    let mut out = cwd.to_path_buf();
    for c in Path::new(p).components() {
        match c {
            Component::Prefix(_) => out = PathBuf::from(c.as_os_str()),
            // (pushing a root keeps Windows' drive)
            Component::RootDir => out.push(c),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
        }
    }
    out
}

/// A file or folder named on the command line: absolute, and a symbolic
/// link keeps its own name (so that it is the link that is named).
fn named(p: &str) -> Result<PathBuf, String> {
    let gone = || format!("{p}: no such file or directory");
    let canon = canonical(p).map_err(|_| gone())?;
    let is_link = std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    match Path::new(p).file_name() {
        Some(name) if is_link => {
            let parent = Path::new(p).parent().filter(|d| !d.as_os_str().is_empty());
            let parent = canonical(parent.unwrap_or(Path::new("."))).map_err(|_| gone())?;
            Ok(parent.join(name))
        }
        _ => Ok(canon),
    }
}

/// A `defaults:` file's text: relative to the config's folder, and not
/// out of it.
fn read_defaults(root: &Path, path: &str) -> Result<String, String> {
    let outside = || format!("{path}: a defaults file must be inside the config's folder");
    // by its parts, before the file system is asked: on Windows `\x` and
    // `C:x` are not "absolute", and asking for `\\server\x` connects to it
    let leaves = Path::new(path).components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    });
    if leaves {
        return Err(outside());
    }
    let full = join_clean(root, path);
    let inside = canonical(&full).is_ok_and(|c| c.starts_with(root));
    if full.exists() && !inside {
        return Err(outside());
    }
    std::fs::read_to_string(&full).map_err(|e| format!("{path}: {e}"))
}

fn run(opts: &Opts) -> Result<u8, String> {
    let cwd = std::env::current_dir()
        .and_then(canonical)
        .map_err(|e| format!("the working directory: {e}"))?;
    let config_file = match &opts.config {
        Some(f) => {
            if !Path::new(f).is_file() {
                return Err(format!("{f}: no such file"));
            }
            Some(canonical(f).map_err(|e| format!("{f}: {e}"))?)
        }
        None => find_config(&cwd),
    };
    let stdin_mode = opts.paths == ["-"];
    if opts.paths.iter().any(|p| p == "-") && !stdin_mode {
        return Err("- can't be combined with other paths".into());
    }
    let (root, config) = match &config_file {
        Some(f) => {
            let root = f.parent().unwrap_or(&cwd).to_path_buf();
            let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("{}: not valid UTF-8", f.display()))?;
            let name = relative_to(&cwd, f).display().to_string();
            let config = Config::parse(&text, &name, &mut |p| read_defaults(&root, p))
                .map_err(|e| e.to_string())?;
            (root, config)
        }
        None if opts.paths.is_empty() => {
            return Err(format!(
                "no {CONFIG_NAME} found and no paths given; see pandablack init"
            ));
        }
        // the recommended settings on the given paths
        None => {
            let p = Profile::recommended("pfm-smart").map_err(|e| e.to_string())?;
            (cwd.clone(), Config { profiles: vec![p] })
        }
    };
    if stdin_mode {
        let profile = stdin_profile(opts, &cwd, &root, &config, config_file.is_none())?;
        return Ok(run::stdin(
            opts,
            opts.stdin_filename.as_deref().unwrap_or("-"),
            profile,
        ));
    }
    files(opts, &cwd, &root, &config)
}

fn stdin_profile<'a>(
    opts: &Opts,
    cwd: &Path,
    root: &Path,
    config: &'a Config,
    no_config: bool,
) -> Result<&'a Profile, String> {
    match (&opts.stdin_filename, config.profiles.as_slice()) {
        (_, [one, ..]) if no_config => Ok(one),
        (None, [one]) => Ok(one),
        (None, _) => {
            Err("the config has several profiles; choose one with --stdin-filename".into())
        }
        (Some(name), _) => {
            let file = lexical(cwd, name);
            let shown = relative_to(cwd, &file).display().to_string();
            let r = rel(root, &file).ok_or_else(|| format!("{shown}: no profile matches"))?;
            match config.profile_for(&r).map_err(|e| e.to_string())? {
                Some(p) => Ok(p),
                None => Err(format!("{shown}: no profile matches")),
            }
        }
    }
}

fn files(opts: &Opts, cwd: &Path, root: &Path, config: &Config) -> Result<u8, String> {
    let mut found = candidates(root, &config.profiles)?;
    // Paths on the command line select among the configured files.
    let only: Vec<PathBuf> = opts
        .paths
        .iter()
        .map(|p| named(p))
        .collect::<Result<_, _>>()?;
    let mut selected: Vec<PathBuf>;
    if opts.paths.is_empty() {
        selected = found.into_iter().collect();
    } else {
        for (arg, abs) in opts.paths.iter().zip(&only) {
            if !abs.is_file() {
                continue;
            }
            // a named link is taken if a profile covers it
            let covered =
                rel(root, abs).is_some_and(|r| matches!(config.profile_for(&r), Ok(Some(_))));
            if covered {
                found.insert(abs.clone());
            } else {
                eprintln!("pandablack: {arg}: no profile matches; skipped");
            }
        }
        selected = found
            .into_iter()
            .filter(|f| only.iter().any(|o| f.starts_with(o)))
            .collect();
    }
    selected.sort();
    // each file's profile; a file two profiles cover is an error
    let mut by_file: BTreeMap<PathBuf, &Profile> = BTreeMap::new();
    for f in &selected {
        let Some(r) = rel(root, f) else { continue };
        if let Some(p) = config.profile_for(&r).map_err(|e| e.to_string())? {
            by_file.insert(f.clone(), p);
        }
    }
    // the cache: one per profile (its key), none with --no-cache
    let n_jobs = opts
        .jobs
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    let mut caches: BTreeMap<String, Cache> = BTreeMap::new();
    let mut key_of: BTreeMap<usize, String> = BTreeMap::new();
    if !opts.no_cache && !by_file.is_empty() {
        let build = build_id();
        for p in config
            .profiles
            .iter()
            .filter(|p| by_file.values().any(|q| q.number == p.number))
        {
            if let Some(build) = &build {
                let key = cache_key(root, p, build);
                caches
                    .entry(key.clone())
                    .or_insert_with(|| Cache::load(&key));
                key_of.insert(p.number, key);
            }
        }
    }
    let off = Cache::off();
    let jobs: Vec<Job> = by_file
        .iter()
        .filter_map(|(path, profile)| {
            Some(Job {
                rel: rel(root, path)?,
                path: path.clone(),
                shown: relative_to(cwd, path).display().to_string(),
                profile,
                cache: key_of
                    .get(&profile.number)
                    .and_then(|k| caches.get(k))
                    .unwrap_or(&off),
            })
        })
        .collect();
    let results = run::run_all(opts, root, &jobs, n_jobs);
    for (key, cache) in &caches {
        let updates = jobs
            .iter()
            .zip(&results)
            .filter(|(j, _)| key_of.get(&j.profile.number) == Some(key))
            .map(|(j, r)| (j.rel.clone(), r.entry.clone()))
            .collect();
        cache.save(updates);
    }
    Ok(run::finish(opts, &jobs, &results))
}

/// A digest of this program, so that a new build never trusts the
/// cache of another (its versions are in the key as well, for people).
fn build_id() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(digest(&std::fs::read(exe).ok()?))
}

/// Everything a result depends on besides a file's content: the
/// versions, this build, the config's folder, and the profile as
/// resolved (a `defaults:` file's text is in it), without the paths it
/// lists.
fn cache_key(root: &Path, profile: &Profile, build: &str) -> String {
    let mut p = profile.clone();
    p.paths = Vec::new();
    p.number = 0;
    digest(
        format!(
            "pandablack {VERSION}\npandadown {PANDADOWN_VERSION}\nbuild {build}\nroot {}\nprofile {p:?}",
            root.display()
        )
        .as_bytes(),
    )
}
