//! The cache of accepted files (panblack's, as black has one): one file
//! per key under `$XDG_CACHE_HOME/pandablack/` (else `~/.cache/pandablack/`,
//! on Windows `%LOCALAPPDATA%\pandablack\`), mapping a path (relative
//! to the config's folder) to the SHA-256 of its content when it was
//! last accepted. Only an optimization: reading or writing it never
//! fails a run.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

const HEADER: &str = "pandablack-cache 1";

pub fn digest(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// What to do with a file's entry after a run.
#[derive(Clone)]
pub enum Entry {
    Keep,
    Record(String),
    Forget,
}

pub struct Cache {
    /// `None`: caching is off.
    file: Option<PathBuf>,
    entries: BTreeMap<String, String>,
}

fn dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(x) = var("XDG_CACHE_HOME") {
        let p = PathBuf::from(x);
        if p.is_absolute() {
            return Some(p.join("pandablack"));
        }
    }
    if cfg!(windows) {
        let local = PathBuf::from(var("LOCALAPPDATA")?);
        return local.is_absolute().then(|| local.join("pandablack"));
    }
    let home = PathBuf::from(var("HOME")?);
    home.is_absolute()
        .then(|| home.join(".cache").join("pandablack"))
}

impl Cache {
    pub fn off() -> Cache {
        Cache {
            file: None,
            entries: BTreeMap::new(),
        }
    }

    /// The cache for a key (a hex digest); empty if it cannot be read.
    pub fn load(key: &str) -> Cache {
        let Some(d) = dir() else {
            return Cache::off();
        };
        let file = d.join(format!("{key}.txt"));
        let mut entries = BTreeMap::new();
        if let Ok(text) = std::fs::read_to_string(&file) {
            let mut lines = text.lines();
            if lines.next() == Some(HEADER) {
                for l in lines {
                    if let Some((h, path)) = l.split_once(' ')
                        && h.len() == 64
                    {
                        entries.insert(path.to_owned(), h.to_owned());
                    }
                }
            }
        }
        Cache {
            file: Some(file),
            entries,
        }
    }

    pub fn is_cached(&self, rel: &str, bytes: &[u8]) -> bool {
        self.file.is_some() && self.entries.get(rel).is_some_and(|d| *d == digest(bytes))
    }

    /// Apply a run's entries and write the file back, atomically, if
    /// anything changed.
    pub fn save(&self, updates: Vec<(String, Entry)>) {
        let Some(file) = &self.file else { return };
        let mut new = self.entries.clone();
        for (path, e) in updates {
            match e {
                Entry::Keep => {}
                // a name with a line break cannot be written on a line
                Entry::Record(d) if !path.contains('\n') => {
                    new.insert(path, d);
                }
                Entry::Record(_) | Entry::Forget => {
                    new.remove(&path);
                }
            }
        }
        if new == self.entries {
            return;
        }
        let mut text = String::from(HEADER);
        text.push('\n');
        for (path, d) in &new {
            text.push_str(&format!("{d} {path}\n"));
        }
        let _ = (|| -> std::io::Result<()> {
            let dir = file.parent().unwrap_or(file);
            std::fs::create_dir_all(dir)?;
            let tmp = dir.join(format!(".tmp-{}", std::process::id()));
            std::fs::write(&tmp, text)?;
            std::fs::rename(&tmp, file).inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
        })();
    }
}
