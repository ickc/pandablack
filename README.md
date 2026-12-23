# pandablack

A black-like Markdown formatter on [pandadown](https://github.com/ickc/pandadown),
in safe Rust: [panblack](https://github.com/ickc/panblack)'s configuration
(`.panblack.yaml`), command line and guarantee, for the formats pandadown
reads as pandoc does (`commonmark`, `commonmark_x`, `gfm`) and for `pfm`.
Any other format (pandoc's `markdown`, notebooks, ...) is refused, with a
pointer to panblack, which runs pandoc.

In pfm, what pandoc's AST has no place for is kept: the names of notes,
`[text][ref]` links with their definitions (at the end), example labels,
an identifier typed, and a grid table (pandadown's `source_syntax` and
`table_syntax`, on in every pfm profile). A note is defined after the
paragraph that refers to it, or at the end if it was there. A definition
that nothing refers to is dropped, and `1. 1. 1.` is numbered `1. 2. 3.`.

One library does the formatting (no input or output of its own); the
`pandablack` command and editors call it, so the same profile gives the
same bytes everywhere.

## The library

```rust
use pandablack::{Config, Outcome};

let text = std::fs::read_to_string(".panblack.yaml")?;
let config = Config::parse(&text, ".panblack.yaml", &mut |path| {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
})?; // a refused profile: the error says why, and points to panblack
if let Some(profile) = config.profile_for("docs/intro.md")? {
    let source = std::fs::read_to_string("docs/intro.md")?;
    match pandablack::format(&source, profile) {
        Outcome::Unchanged => {}
        Outcome::Formatted { text, edits, .. } => {
            // `edits`: the changes word by word, for an editor;
            // pandablack::unified_diff for --diff
            std::fs::write("docs/intro.md", text)?;
        }
        Outcome::Rejected(r) => eprintln!("rejected at line {}", r.line),
    }
}
```

`scripts/ci-local` runs the formatting check, clippy and the tests;
`python3 -I scripts/oracle.py --pandoc PANDOC` checks the guarantee against
pandoc. pandadown must be checked out beside this repository. How it works
and why: [DESIGN.md](DESIGN.md); what works: [STATUS.md](STATUS.md).

## The command

```
pandablack [PATH...]        # format in place, using .panblack.yaml's profiles
  --check                   # write nothing; exit 1 if any file would change
  --diff                    # write nothing; print a unified diff
  --config FILE
  -j N                      # files formatted in parallel (default: CPUs)
  --no-cache                # neither read nor update the cache
  -v                        # list unchanged files; show the check renders that differ
pandablack - [--stdin-filename PATH]   # stdin to stdout
pandablack init             # print a starter .panblack.yaml
pandablack --version
```

It is a drop-in for [panblack](https://github.com/ickc/panblack)'s command
on the formats pandablack supports: the config is found from the working
directory up to the repository root; git decides which files a folder
has; reports and the summary go to standard error, diffs to standard
output; exit codes: 0 ok, 1 `--check` found changes, 2 a file was
rejected, 3 an error or a failed hook (the highest wins). With `-` a
rejected input is written back unchanged. Accepted files are cached
(`$XDG_CACHE_HOME/pandablack/`); hooks run on accepted files. Without a
config, `pandablack PATH...` uses the recommended `pfm-smart` settings.
A YAML metadata block with comments, or whose numbers and dates writing
would turn into text, is kept as typed (`-v` says so).
The guide's "Configuration and CLI" chapter is the reference; what
differs is in DESIGN.md.

`cargo build --release -p pandablack-cli` builds it.

## Install

A release's archives on GitHub hold the command
(`pandablack-VERSION-PLATFORM.tar.gz`, checksums in `SHA256SUMS`):

| platform | runs on |
|---|---|
| `linux-64`, `linux-aarch64` | Linux with glibc 2.28 or later: RHEL 8 (and AlmaLinux, Rocky), Debian 10, Ubuntu 20.04, or later |
| `linux-64-musl`, `linux-aarch64-musl` | any Linux, Alpine and older systems included: one static file that needs no library |
| `osx-64`, `osx-arm64` | macOS, Intel and Apple silicon |
| `win-64`, `win-arm64` | Windows, x86_64 and ARM |

The Windows command is one file and needs nothing installed: the C runtime
is linked into it.

On Linux take the first; the static one is for Alpine, for a system older
than those, or for a container with no libc. Both write the same output. git,
where it is used, is the system's.

An alpha (0.x). A release is the crates `pandablack` and `pandablack-cli` on
crates.io, and the command for Linux, macOS and Windows on GitHub
([RELEASING.md](RELEASING.md); [CHANGELOG.md](CHANGELOG.md)).

Licensed under GPL-2.0-or-later; see [LICENSE.md](LICENSE.md).
