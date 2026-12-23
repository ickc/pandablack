//! Which files a configuration formats: for each profile's `paths`, a
//! listed file is always taken; in a folder, git decides (tracked, or
//! untracked and not ignored), else the folder is walked. Which of them a
//! profile covers (extensions, excludes) is the library's, afterwards.

use pandablack::Profile;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

/// The file system's name for a path, absolute, symbolic links resolved.
/// On Windows without the `\\?\` that `std::fs::canonicalize` writes
/// before a drive or a share: git and hooks do not take such a path for
/// their folder, and it compares unequal to the same path typed.
pub fn canonical(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let c = std::fs::canonicalize(path)?;
    if !cfg!(windows) {
        return Ok(c);
    }
    Ok(match c.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
            None => c,
        },
        None => c,
    })
}

/// `base` and `p` joined, `.` parts dropped.
pub fn join_clean(base: &Path, p: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for c in Path::new(p).components() {
        if c != Component::CurDir {
            out.push(c);
        }
    }
    out
}

/// A path relative to a folder (both absolute and lexically clean),
/// going up with `..` where needed; `.` if they are the same.
pub fn relative_to(dir: &Path, path: &Path) -> PathBuf {
    let d: Vec<_> = dir.components().collect();
    let p: Vec<_> = path.components().collect();
    let common = d.iter().zip(&p).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..d.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c);
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// A path below `root`, as the library wants it: `/` between folders.
pub fn rel(root: &Path, path: &Path) -> Option<String> {
    let r = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for c in r.components() {
        parts.push(c.as_os_str().to_str()?);
    }
    Some(parts.join("/"))
}

/// Every file the profiles' `paths` list or contain.
pub fn candidates(root: &Path, profiles: &[Profile]) -> Result<BTreeSet<PathBuf>, String> {
    let mut out = BTreeSet::new();
    for profile in profiles {
        for p in &profile.paths {
            // Windows: a drive or a share (`C:x`, `\\server\x`) is refused
            // before the file system is asked, which would connect to the
            // server a repository's configuration names
            if matches!(Path::new(p).components().next(), Some(Component::Prefix(_))) {
                return Err(format!(
                    "profile {}: {p}: a path is relative to the config's folder",
                    profile.number
                ));
            }
            let full = join_clean(root, p);
            let Ok(meta) = std::fs::metadata(&full) else {
                return Err(format!(
                    "profile {}: {p}: no such file or directory",
                    profile.number
                ));
            };
            if meta.is_file() {
                out.insert(full);
            } else if meta.is_dir() {
                let found = match git_files(&full) {
                    Some(files) => files,
                    None => {
                        let mut files = Vec::new();
                        walk(root, &full, profile, &mut files);
                        files
                    }
                };
                // a symbolic link in a listing is not followed: a
                // repository could point one anywhere
                out.extend(found.into_iter().filter(|f| {
                    std::fs::symlink_metadata(f).is_ok_and(|m| m.file_type().is_file())
                }));
            }
        }
    }
    Ok(out)
}

fn walk(root: &Path, dir: &Path, profile: &Profile, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for e in entries {
        let Ok(meta) = std::fs::symlink_metadata(&e) else {
            continue;
        };
        let Some(r) = rel(root, &e) else { continue };
        let parts: Vec<&str> = r.split('/').collect();
        let is_dir = meta.file_type().is_dir();
        if profile.excludes.iter().any(|x| x.excludes(&parts, is_dir)) {
            continue;
        }
        if is_dir {
            walk(root, &e, profile, out);
        } else {
            out.push(e);
        }
    }
}

/// The files git lists below a folder: tracked, or untracked and not
/// ignored. `None` if git is missing or the folder is not in a
/// repository. A fixed argument list; the repository's own configuration
/// is not allowed to start a program (`core.fsmonitor`).
fn git_files(dir: &Path) -> Option<Vec<PathBuf>> {
    let out = Command::new("git")
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
        .arg(dir)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut files: Vec<PathBuf> = text
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| dir.join(p))
        .collect();
    files.sort();
    files.dedup();
    Some(files)
}
