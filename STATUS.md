# Status

Last updated 2026-12-23. Why each thing is as it is: DESIGN.md.

## What works

| | state |
|---|---|
| configuration | `.panblack.yaml`: every key of panblack's guide, its defaults, unknown keys an error, `defaults:` through the caller's reader; refusals with panblack's pointer for what pandablack cannot honour |
| `profile_for` | paths, extensions, gitignore-style excludes; a path two profiles cover is an error |
| `format` | the guard (same AST, else every check; `source` and `html`), the five normalizations, `raw: native`, `attribute`, `auto`, `eol`, input read as pandoc's command reads it; pfm's tables keep their syntax (a grid table stays a grid table: pandadown's `table_syntax`, on in every pfm profile, 2026-12-15), and notes, reference links and examples their labels (`source_syntax`, likewise, 2026-12-22); pfm's default normalization is `div-bare-text` alone, and a YAML metadata block is kept as typed where writing it would lose a comment or a value's type (2026-12-22) |
| real documents | 974 of the author's (2026-12-22): none rejected, none changed by a second run (DESIGN.md) |
| edits | word by word, apart, applying them gives the formatted text; a unified diff for `--diff` |
| command | `pandablack` (`crates/pandablack-cli`): `[PATH...]`, `--check`, `--diff`, `--config`, `-j`, `--no-cache`, `-v`, `-`, `--stdin-filename`, `init`, `--version`; reports, exit codes 0 to 3, cache, hooks as panblack's guide says |
| tests | 25 unit, 8 configuration, 14 format, 1 corpus (67 inputs × 4 flavours × 2 wraps: 0 rejected, all fixed points); 22 command tests (processes on temporary folders); `scripts/ci-local` |
| CI and releases | GitHub runs `scripts/ci-local` on linux-64, linux-aarch64, osx-64, osx-arm64, win-64 and win-arm64, and checks that the library compiles for iOS and Android; on linux-64 and linux-aarch64 it builds the Linux binaries as released (glibc 2.28, and static musl with mimalloc), checks them and runs them in AlmaLinux 8 and 9, Debian 10 and 12, Ubuntu 20.04 and 24.04 and (musl) Alpine, and on linux-64 runs the tests with musl; a tag releases, with the command for the eight (RELEASING.md), nothing released yet |
| oracle | pandoc 3.14 on 399 accepted pairs (with pandadown's writer style): the same HTML but for one stated normalization (DESIGN.md) |

## Known limits

- `raw: auto` falls back to the attribute form for the whole file, not per
  element, when native raw content does not come back (pandadown's writer
  takes no per-element choice). Not reached on the test inputs.
- `markdown-headings`, `reference-links`, `reference-location`, `ascii`,
  `indented-code-classes` and `abbreviations` are refused unless they ask
  for what pandadown already does; added when the writer has them.
- The output is pandadown's writer's (pfm 1.2; pinned there); the tests
  here check fixed points and ASTs, not bytes.
- The place of a rejection is found by comparing top-level blocks' HTML:
  it may point to an earlier block when a difference only the guard sees
  (the AST, not the HTML) comes first.
- Not fuzzed yet.
- The command's cache is not locked: two runs at once may lose one's
  entries (never a wrong result). Reports name no checks for a file the
  checks accepted. A `-` input's git-ignore status is not asked.

## Next

- The pre-commit hook form.
- Fuzzing `format` (fixed points, edits, no panic).
