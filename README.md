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

Work in progress: nothing is released.

Licensed under GPL-2.0-or-later; see [LICENSE.md](LICENSE.md).
