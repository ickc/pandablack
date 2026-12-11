# pandablack

A black-like Markdown formatter on [pandadown](https://github.com/ickc/pandadown),
in safe Rust: [panblack](https://github.com/ickc/panblack)'s configuration
(`.panblack.yaml`), command line and guarantee, for the formats pandadown
reads as pandoc does (`commonmark`, `commonmark_x`, `gfm`) and for `pfm`.
Any other format (pandoc's `markdown`, notebooks, ...) is refused, with a
pointer to panblack, which runs pandoc.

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

Work in progress: nothing is released; the command is next.

Licensed under GPL-2.0-or-later; see [LICENSE.md](LICENSE.md).
