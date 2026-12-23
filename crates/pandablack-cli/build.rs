//! Finds pandadown's version in the workspace's `Cargo.lock`, for
//! `--version` and the cache key.

use std::path::Path;

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    // a published crate has its own lock file; in the repository it is the
    // workspace's
    let own = Path::new(&dir).join("Cargo.lock");
    let lock = if own.is_file() {
        own
    } else {
        Path::new(&dir).join("../../Cargo.lock")
    };
    println!("cargo:rerun-if-changed={}", lock.display());
    let text = std::fs::read_to_string(&lock).unwrap_or_default();
    let mut version = "unknown".to_owned();
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if l == "name = \"pandadown\"" {
            if let Some(v) = lines.next().and_then(|l| l.strip_prefix("version = \"")) {
                version = v.trim_end_matches('"').to_owned();
            }
            break;
        }
    }
    println!("cargo:rustc-env=PANDADOWN_VERSION={version}");
}
