# Changelog

## 0.1.0 (2026-12-23)

The first release: the crates `pandablack` (the library) and `pandablack-cli`
(the `pandablack` command) on crates.io, and the command for Linux and macOS
on GitHub. An alpha: the library's API and the command's options may change
in a new minor version.

- Formats `commonmark`, `commonmark_x`, `gfm` and `pfm` 1.2 with
  [pandadown](https://github.com/ickc/pandadown) 0.1.0, under
  [panblack](https://github.com/ickc/panblack)'s configuration
  (`.panblack.yaml`), command line and guarantee.
- A file is changed only if the checks accept the result; anything else is
  left as it was.
- Not tested on Windows.
